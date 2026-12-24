//! The inbox: each message changes the state of the service once.

use std::future::Future;
use std::time::Duration;

use sqlx::{AssertSqlSafe, PgConnection, PgPool, PgTransaction};
use uuid::Uuid;

use crate::consumer::{Disposition, Incoming, Processor};
use crate::error_text::describe;
use crate::outbox::milliseconds;
use crate::schema::SchemaName;
use crate::supervisor::BoxError;

/// The `inbox` table of one service.
#[derive(Debug, Clone)]
pub struct Inbox {
    schema: SchemaName,
}

/// What a handler did with a message. All three commit the handler's transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The message changed the state.
    Applied,
    /// The message is valid and does not concern this service or changes nothing.
    Skipped,
    /// The message is invalid and no redelivery can help. The bus stops delivering it.
    Rejected,
}

/// Applies a message inside a transaction.
pub trait Handler: Send + Sync + 'static {
    /// Applies `message` inside `transaction`, which also holds its inbox row.
    ///
    /// # Errors
    ///
    /// An error is transient: the transaction rolls back and the bus delivers the message again.
    /// Return [`Outcome::Rejected`] for a message that can never succeed. The error text is
    /// logged, so it must not hold private content.
    fn handle(
        &self,
        transaction: &mut PgTransaction<'_>,
        message: &Incoming,
    ) -> impl Future<Output = Result<Outcome, BoxError>> + Send;

    /// Called after the transaction of a handled message ended, for an effect outside the
    /// database. It is not called for a duplicate.
    fn settled(&self, _message: &Incoming, _committed: bool) {}
}

impl Inbox {
    /// The inbox in the schema of a service.
    #[must_use]
    pub const fn new(schema: SchemaName) -> Self {
        Self { schema }
    }

    /// Records a message as applied in the caller's transaction. Returns `false` when `consumer` already
    /// consumed it. It waits for another transaction that is consuming the same message.
    ///
    /// # Errors
    ///
    /// `sqlx::Error` when the insert fails.
    pub async fn record(
        &self,
        connection: &mut PgConnection,
        consumer: &str,
        message_id: Uuid,
        subject: &str,
    ) -> Result<bool, sqlx::Error> {
        let text = "insert into {schema}.inbox (consumer, message_id, subject, outcome)
                    values ($1, $2, $3, 'applied') on conflict do nothing";
        let inserted = sqlx::query(AssertSqlSafe(self.schema.in_sql(text)))
            .bind(consumer)
            .bind(message_id)
            .bind(subject)
            .execute(connection)
            .await?;
        Ok(inserted.rows_affected() == 1)
    }

    async fn set_outcome(
        &self,
        connection: &mut PgConnection,
        consumer: &str,
        message_id: Uuid,
        outcome: &'static str,
    ) -> Result<(), sqlx::Error> {
        let text = "update {schema}.inbox set outcome = $3
                     where consumer = $1 and message_id = $2";
        sqlx::query(AssertSqlSafe(self.schema.in_sql(text)))
            .bind(consumer)
            .bind(message_id)
            .bind(outcome)
            .execute(connection)
            .await?;
        Ok(())
    }

    /// Deletes rows that were consumed more than `age` ago and returns how many.
    ///
    /// `age` must exceed the 7 days for which the streams keep a message. A message that is
    /// delivered after its row is gone is applied again.
    ///
    /// # Errors
    ///
    /// `sqlx::Error` when the delete fails.
    pub async fn delete_consumed(
        &self,
        connection: &mut PgConnection,
        age: Duration,
    ) -> Result<u64, sqlx::Error> {
        let text = "delete from {schema}.inbox
                     where consumed_at < clock_timestamp() - $1 * interval '1 millisecond'";
        let deleted = sqlx::query(AssertSqlSafe(self.schema.in_sql(text)))
            .bind(milliseconds(age))
            .execute(connection)
            .await?;
        Ok(deleted.rows_affected())
    }
}

/// A [`Processor`] that applies each message once with a [`Handler`].
#[derive(Debug)]
pub struct InboxProcessor<H> {
    pool: PgPool,
    inbox: Inbox,
    consumer: String,
    handler: H,
}

impl<H: Handler> InboxProcessor<H> {
    /// Consumes as `consumer`. Two consumers of one service each see a message once.
    #[must_use]
    pub fn new(pool: PgPool, inbox: Inbox, consumer: impl Into<String>, handler: H) -> Self {
        Self {
            pool,
            inbox,
            consumer: consumer.into(),
            handler,
        }
    }

    /// Applies the message in one transaction. Returns `None` for a duplicate.
    async fn apply(
        &self,
        message: &Incoming,
        message_id: Uuid,
    ) -> Result<Option<Outcome>, BoxError> {
        let mut transaction = self.pool.begin().await?;
        let first = self
            .inbox
            .record(
                &mut transaction,
                &self.consumer,
                message_id,
                &message.subject,
            )
            .await?;
        if !first {
            transaction.rollback().await?;
            return Ok(None);
        }
        let result = self.finish(transaction, message, message_id).await;
        self.handler.settled(message, result.is_ok());
        result.map(Some)
    }

    async fn finish(
        &self,
        mut transaction: PgTransaction<'_>,
        message: &Incoming,
        message_id: Uuid,
    ) -> Result<Outcome, BoxError> {
        let outcome = self.handler.handle(&mut transaction, message).await?;
        let recorded = match outcome {
            Outcome::Applied => None,
            Outcome::Skipped => Some("skipped"),
            Outcome::Rejected => Some("rejected"),
        };
        if let Some(recorded) = recorded {
            self.inbox
                .set_outcome(&mut transaction, &self.consumer, message_id, recorded)
                .await?;
        }
        transaction.commit().await?;
        Ok(outcome)
    }
}

/// The `event_id` or the `command_id` of an envelope.
///
/// The payload carries the identity, not the `Nats-Msg-Id` header: the two differ for the cancel
/// command of Platform.
fn identity(payload: &[u8]) -> Option<Uuid> {
    #[derive(serde::Deserialize)]
    struct Envelope {
        event_id: Option<Uuid>,
        command_id: Option<Uuid>,
    }
    let envelope: Envelope = serde_json::from_slice(payload).ok()?;
    envelope.event_id.or(envelope.command_id)
}

impl<H: Handler> Processor for InboxProcessor<H> {
    async fn process(&self, message: &Incoming) -> Disposition {
        let Some(message_id) = identity(&message.payload) else {
            return Disposition::Reject("no_message_identity");
        };
        match self.apply(message, message_id).await {
            Ok(Some(Outcome::Rejected)) => Disposition::Reject("rejected_by_handler"),
            Ok(_) => Disposition::Done,
            Err(error) => {
                tracing::warn!(
                    consumer = %self.consumer,
                    %message_id,
                    delivered = message.delivered,
                    error = %describe(&*error),
                    "a message was not applied and will be delivered again"
                );
                Disposition::Retry
            }
        }
    }
}
