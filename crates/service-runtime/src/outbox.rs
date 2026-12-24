//! The transactional outbox: messages that commit together with the state that they describe.

use std::time::Duration;

use ratatoskr_event_envelope::{CommandEnvelope, EventEnvelope};
use sqlx::postgres::PgArguments;
use sqlx::query::Query;
use sqlx::{AssertSqlSafe, PgConnection, PgPool, Postgres, Row as _};
use uuid::Uuid;

use crate::relay::RelaySettings;
use crate::schema::SchemaName;

/// One message for the bus, with its identity and its subject.
#[derive(Debug, Clone, PartialEq)]
pub struct OutboxMessage {
    message_id: Uuid,
    subject: String,
    payload: serde_json::Value,
}

impl OutboxMessage {
    /// A message with an explicit subject, for an envelope that this repository does not define or
    /// a subject that differs from the message type.
    ///
    /// `message_id` becomes the `Nats-Msg-Id` header. `subject` starts with `evt.` or `cmd.`.
    #[must_use]
    pub fn new(message_id: Uuid, subject: impl Into<String>, payload: serde_json::Value) -> Self {
        Self {
            message_id,
            subject: subject.into(),
            payload,
        }
    }

    /// An event on `evt.<event_type>`, with its `event_id` as the message identity.
    ///
    /// # Errors
    ///
    /// `serde_json::Error` when the envelope cannot be serialized.
    pub fn event(envelope: &EventEnvelope) -> Result<Self, serde_json::Error> {
        Ok(Self {
            message_id: envelope.event_id.0,
            subject: format!("evt.{}", envelope.event_type.to_wire()),
            payload: serde_json::to_value(envelope)?,
        })
    }

    /// A command on `cmd.<command_type>`, with its `command_id` as the message identity.
    ///
    /// # Errors
    ///
    /// `serde_json::Error` when the envelope cannot be serialized.
    pub fn command(envelope: &CommandEnvelope) -> Result<Self, serde_json::Error> {
        Ok(Self {
            message_id: envelope.command_id.0,
            subject: format!("cmd.{}", envelope.command_type.to_wire()),
            payload: serde_json::to_value(envelope)?,
        })
    }
}

/// The `outbox` table of one service.
#[derive(Debug, Clone)]
pub struct Outbox {
    schema: SchemaName,
}

/// What the outbox holds, for the metrics of the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct OutboxStats {
    /// Messages that still have to be published.
    pub pending: i64,
    /// Messages that will never be published.
    pub undeliverable: i64,
    /// Age of the oldest pending message in whole seconds.
    pub oldest_pending_seconds: Option<i64>,
}

/// A row that this relay holds the lease of.
#[derive(Debug)]
pub(crate) struct Claimed {
    pub(crate) position: i64,
    pub(crate) message_id: Uuid,
    pub(crate) subject: String,
    pub(crate) payload: serde_json::Value,
    pub(crate) attempt_count: i32,
}

/// The oldest message that still has to be published.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Oldest {
    pub(crate) attempt_count: i32,
    pub(crate) age_seconds: i64,
}

/// The order in which a relay publishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayOrder {
    /// A message that fails waits alone. Later messages are still published.
    Independent,
    /// A message that fails keeps every later message waiting. A message that becomes
    /// undeliverable does not.
    ///
    /// The order is the order of the inserts, not of the commits.
    Strict,
}

impl Outbox {
    /// The outbox in the schema of a service.
    #[must_use]
    pub const fn new(schema: SchemaName) -> Self {
        Self { schema }
    }

    /// Queues a message in the caller's transaction. Returns `false` when it is already queued.
    ///
    /// # Errors
    ///
    /// `sqlx::Error` when the insert fails.
    pub async fn enqueue(
        &self,
        connection: &mut PgConnection,
        message: &OutboxMessage,
    ) -> Result<bool, sqlx::Error> {
        let inserted = self
            .statement(
                "insert into {schema}.outbox (message_id, subject, payload)
                 values ($1, $2, $3) on conflict (message_id) do nothing",
            )
            .bind(message.message_id)
            .bind(&message.subject)
            .bind(&message.payload)
            .execute(connection)
            .await?;
        Ok(inserted.rows_affected() == 1)
    }

    /// Counts the pending and the undeliverable messages.
    ///
    /// # Errors
    ///
    /// `sqlx::Error` when the query fails.
    pub async fn stats(&self, connection: &mut PgConnection) -> Result<OutboxStats, sqlx::Error> {
        let row = self
            .statement(
                "select count(*) filter (where undeliverable_at is null) as pending,
                        count(*) filter (where undeliverable_at is not null) as undeliverable,
                        floor(extract(epoch from clock_timestamp() - min(enqueued_at)
                            filter (where undeliverable_at is null)))::bigint as age
                   from {schema}.outbox where published_at is null",
            )
            .fetch_one(connection)
            .await?;
        Ok(OutboxStats {
            pending: row.try_get("pending")?,
            undeliverable: row.try_get("undeliverable")?,
            oldest_pending_seconds: row.try_get("age")?,
        })
    }

    /// Deletes up to `limit` messages that were published more than `age` ago, and returns how many.
    ///
    /// The relay does this by itself, unless [`RelaySettings::keep_published`] is `None`.
    ///
    /// # Errors
    ///
    /// `sqlx::Error` when the delete fails.
    pub async fn delete_published(
        &self,
        connection: &mut PgConnection,
        age: Duration,
        limit: u32,
    ) -> Result<u64, sqlx::Error> {
        // Only a materialized query is certain to run once and so to keep the limit.
        let deleted = self
            .statement(
                "with old as materialized (
                     select message_id from {schema}.outbox
                      where published_at < clock_timestamp() - $1 * interval '1 millisecond'
                      limit $2 for update skip locked)
                 delete from {schema}.outbox as gone using old
                  where gone.message_id = old.message_id",
            )
            .bind(milliseconds(age))
            .bind(i64::from(limit))
            .execute(connection)
            .await?;
        Ok(deleted.rows_affected())
    }

    /// Takes a lease on the due messages, oldest first.
    pub(crate) async fn claim(
        &self,
        pool: &PgPool,
        worker: Uuid,
        settings: &RelaySettings,
    ) -> Result<Vec<Claimed>, sqlx::Error> {
        let mut transaction = pool.begin().await?;
        if settings.order == RelayOrder::Strict {
            // One claim at a time: two claims that run together would split the head of the queue
            // between two relays.
            self.statement("select pg_advisory_xact_lock(hashtextextended('{schema}.outbox', 0))")
                .execute(&mut *transaction)
                .await?;
        }
        let rows = self
            .statement(match settings.order {
                RelayOrder::Independent => CLAIM_INDEPENDENT,
                RelayOrder::Strict => CLAIM_STRICT,
            })
            .bind(worker)
            .bind(milliseconds(settings.lease))
            .bind(i64::from(settings.batch))
            .fetch_all(&mut *transaction)
            .await?;
        transaction.commit().await?;

        let mut claimed = rows
            .iter()
            .map(|row| {
                Ok(Claimed {
                    position: row.try_get("position")?,
                    message_id: row.try_get("message_id")?,
                    subject: row.try_get("subject")?,
                    payload: row.try_get("payload")?,
                    attempt_count: row.try_get("attempt_count")?,
                })
            })
            .collect::<Result<Vec<_>, sqlx::Error>>()?;
        claimed.sort_unstable_by_key(|row| row.position);
        Ok(claimed)
    }

    /// Records the end of one attempt and gives the lease back. Returns `false` when this relay
    /// no longer holds the message, because the lease ended or the service deleted the row.
    pub(crate) async fn finish(
        &self,
        pool: &PgPool,
        worker: Uuid,
        message_id: Uuid,
        end: AttemptEnd,
    ) -> Result<bool, sqlx::Error> {
        let query = match end {
            AttemptEnd::Published { sequence } => self
                .statement(
                    "update {schema}.outbox
                        set published_at = clock_timestamp(), stream_sequence = $3,
                            last_error = null, claimed_by = null, claimed_until = null
                      where message_id = $1 and claimed_by = $2",
                )
                .bind(message_id)
                .bind(worker)
                .bind(i64::try_from(sequence).ok()),
            AttemptEnd::Failed { class, delay } => self
                .statement(
                    "update {schema}.outbox
                        set attempt_count = attempt_count + 1, last_error = $3,
                            next_attempt_at = clock_timestamp() + $4 * interval '1 millisecond',
                            claimed_by = null, claimed_until = null
                      where message_id = $1 and claimed_by = $2",
                )
                .bind(message_id)
                .bind(worker)
                .bind(class)
                .bind(milliseconds(delay)),
            AttemptEnd::Undeliverable { class } => self
                .statement(
                    "update {schema}.outbox
                        set attempt_count = attempt_count + 1, last_error = $3,
                            undeliverable_at = clock_timestamp(),
                            claimed_by = null, claimed_until = null
                      where message_id = $1 and claimed_by = $2",
                )
                .bind(message_id)
                .bind(worker)
                .bind(class),
        };
        Ok(query.execute(pool).await?.rows_affected() == 1)
    }

    /// Gives back every message that `worker` still holds.
    pub(crate) async fn release(&self, pool: &PgPool, worker: Uuid) -> Result<(), sqlx::Error> {
        self.statement(
            "update {schema}.outbox set claimed_by = null, claimed_until = null
              where claimed_by = $1 and published_at is null and undeliverable_at is null",
        )
        .bind(worker)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// The oldest message that still has to be published.
    pub(crate) async fn oldest(&self, pool: &PgPool) -> Result<Option<Oldest>, sqlx::Error> {
        let row = self
            .statement(
                "select attempt_count,
                        extract(epoch from clock_timestamp() - enqueued_at)::bigint as age
                   from {schema}.outbox
                  where published_at is null and undeliverable_at is null
                  order by position limit 1",
            )
            .fetch_optional(pool)
            .await?;
        row.map(|row| {
            Ok(Oldest {
                attempt_count: row.try_get("attempt_count")?,
                age_seconds: row.try_get("age")?,
            })
        })
        .transpose()
    }

    /// A statement of this crate for the schema of the service.
    fn statement(&self, text: &str) -> Query<'static, Postgres, PgArguments> {
        sqlx::query(AssertSqlSafe(self.schema.in_sql(text)))
    }
}

/// How one attempt to publish a message ended.
#[derive(Debug, Clone, Copy)]
pub(crate) enum AttemptEnd {
    Published {
        sequence: u64,
    },
    Failed {
        class: &'static str,
        delay: Duration,
    },
    Undeliverable {
        class: &'static str,
    },
}

const CLAIM_INDEPENDENT: &str = "
update {schema}.outbox as taken
   set claimed_by = $1, claimed_until = clock_timestamp() + $2 * interval '1 millisecond'
  from (select message_id from {schema}.outbox
         where published_at is null and undeliverable_at is null
           and next_attempt_at <= clock_timestamp()
           and (claimed_until is null or claimed_until <= clock_timestamp())
         order by position limit $3
           for update skip locked) as due
 where taken.message_id = due.message_id
returning taken.position, taken.message_id, taken.subject, taken.payload, taken.attempt_count";

const CLAIM_STRICT: &str = "
update {schema}.outbox as taken
   set claimed_by = $1, claimed_until = clock_timestamp() + $2 * interval '1 millisecond'
  from (select message_id from {schema}.outbox
         where published_at is null and undeliverable_at is null
           and not exists (
               select from {schema}.outbox
                where published_at is null and undeliverable_at is null
                  and (next_attempt_at > clock_timestamp() or claimed_until > clock_timestamp()))
         order by position limit $3) as due
 where taken.message_id = due.message_id
returning taken.position, taken.message_id, taken.subject, taken.payload, taken.attempt_count";

/// A duration as a bind value for `$n * interval '1 millisecond'`.
pub(crate) fn milliseconds(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}
