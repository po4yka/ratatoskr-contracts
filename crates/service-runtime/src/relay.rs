//! The relay that publishes the outbox.

use std::future::Future;
use std::time::Duration;

use async_nats::jetstream;
use sqlx::PgPool;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::backoff::Backoff;
use crate::cleanup::Cleanup;
use crate::error_text::describe;
use crate::outbox::{AttemptEnd, Claimed, Outbox, RelayOrder};
use crate::supervisor::{Attempt, BoxError};

/// Bytes below the server's `max_payload` that stay free for the subject and the headers.
const PAYLOAD_HEADROOM_BYTES: usize = 1024;

/// The error class of a message that the bus did not acknowledge.
const PUBLISH_FAILED: &str = "publish_failed";

/// Failed attempts of the oldest message at which the relay is not ready.
const STUCK_ATTEMPTS: i32 = 3;

/// Age of a failed oldest message above which the relay is not ready.
const STUCK_AGE_SECONDS: i64 = 300;

/// Old rows that one turn deletes. A payload can have several megabytes.
const CLEANUP_BATCH: u32 = 100;

/// Why a message was not published.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PublishError {
    /// The bus did not acknowledge the message. A later attempt can succeed.
    ///
    /// A denied subject looks the same to a client, so the text names where the difference shows.
    #[error(
        "the bus did not acknowledge the message; look for a Publish Violation in the NATS log"
    )]
    Unacknowledged(#[source] BoxError),
    /// The message is larger than the server accepts. No attempt can succeed.
    #[error("the message is larger than the bus accepts")]
    TooLarge,
}

/// Publishes one message and waits until the bus stored it.
pub trait Publisher: Send + Sync + 'static {
    /// Returns the sequence of the message in its stream.
    ///
    /// The relay gives up after half of the lease and counts that as a failed attempt.
    fn publish(
        &self,
        subject: &str,
        message_id: &str,
        payload: Vec<u8>,
    ) -> impl Future<Output = Result<u64, PublishError>> + Send;
}

/// A `JetStream` publisher on a connection that the service opened.
#[derive(Debug, Clone)]
pub struct NatsPublisher {
    client: async_nats::Client,
    context: jetstream::Context,
}

impl NatsPublisher {
    /// Publishes over `client`. The service sets its credentials and its inbox prefix.
    #[must_use]
    pub fn new(client: async_nats::Client) -> Self {
        Self {
            context: jetstream::new(client.clone()),
            client,
        }
    }
}

impl Publisher for NatsPublisher {
    async fn publish(
        &self,
        subject: &str,
        message_id: &str,
        payload: Vec<u8>,
    ) -> Result<u64, PublishError> {
        // Only the broker knows its limit, and `TooLarge` is final. A client that retries its first
        // connection has no limit from the broker yet.
        let Some(info) = self.client.try_server_info() else {
            return Err(PublishError::Unacknowledged(
                "the client has not connected to the bus yet".into(),
            ));
        };
        if payload.len() > info.max_payload.saturating_sub(PAYLOAD_HEADROOM_BYTES) {
            return Err(PublishError::TooLarge);
        }
        let mut headers = async_nats::HeaderMap::new();
        headers.insert(async_nats::header::NATS_MESSAGE_ID, message_id);
        let stored = self
            .context
            .publish_with_headers(subject.to_owned(), headers, payload.into())
            .await
            .map_err(|error| PublishError::Unacknowledged(error.into()))?
            .await
            .map_err(|error| PublishError::Unacknowledged(error.into()))?;
        Ok(stored.sequence)
    }
}

/// How a relay works.
#[derive(Debug, Clone, Copy)]
pub struct RelaySettings {
    /// The order of publication. The default is [`RelayOrder::Independent`].
    pub order: RelayOrder,
    /// The wait between two passes when nothing is due. The default is 1 second.
    pub poll: Duration,
    /// How many messages one pass takes. The default is 50.
    pub batch: u32,
    /// How long a pass owns the messages that it took. The default is 30 seconds.
    pub lease: Duration,
    /// The wait after a failed attempt. The default starts at 2 seconds and stops at 300 seconds.
    pub retry: Backoff,
    /// Failed attempts after which a message becomes undeliverable. The default is `None`: a
    /// message that can be published later is never given up.
    pub max_attempts: Option<u32>,
    /// How long a published message stays in the table. The default is 7 days, for which the
    /// streams keep a message.
    ///
    /// A shorter time is safe only when each message has a random identity. When the identity comes
    /// from the message that caused it, the row is what stops a redelivery of the cause from
    /// publishing again.
    ///
    /// `None` keeps every row, for a service that sends a published message again or refers to
    /// its row. That service calls [`Outbox::delete_published`] itself.
    pub keep_published: Option<Duration>,
}

impl Default for RelaySettings {
    fn default() -> Self {
        Self {
            order: RelayOrder::Independent,
            poll: Duration::from_secs(1),
            batch: 50,
            lease: Duration::from_secs(30),
            retry: Backoff::new(Duration::from_secs(2), Duration::from_secs(300)),
            max_attempts: None,
            keep_published: Some(Duration::from_hours(7 * 24)),
        }
    }
}

impl RelaySettings {
    /// The settings for [`RelayOrder::Strict`]: the wait after a failed attempt stops at 30 seconds,
    /// because every later message waits too.
    ///
    /// The default waits longer. In [`RelayOrder::Independent`] each message that the bus does not
    /// answer takes seconds of a pass, so frequent retries of a few would hold up all the others.
    #[must_use]
    pub fn strict() -> Self {
        Self {
            order: RelayOrder::Strict,
            retry: Backoff::new(Duration::from_secs(2), Duration::from_secs(30)),
            ..Self::default()
        }
    }
}

/// What one pass did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PassReport {
    /// Messages that the bus stored.
    pub published: u32,
    /// Messages that wait for another attempt.
    pub failed: u32,
    /// Messages that became undeliverable.
    pub undeliverable: u32,
}

/// Publishes the outbox of one service.
#[derive(Debug)]
pub struct Relay<P> {
    pool: PgPool,
    outbox: Outbox,
    publisher: P,
    settings: RelaySettings,
    worker: uuid::Uuid,
}

impl<P: Publisher> Relay<P> {
    /// A relay for `outbox`.
    #[must_use]
    pub fn new(pool: PgPool, outbox: Outbox, publisher: P, settings: RelaySettings) -> Self {
        Self {
            pool,
            outbox,
            publisher,
            settings,
            worker: uuid::Uuid::now_v7(),
        }
    }

    /// Takes the due messages once and publishes them.
    ///
    /// After `shutdown` it finishes the message in flight and gives the others back.
    ///
    /// # Errors
    ///
    /// `sqlx::Error` when the database fails. Messages that were taken become free again when
    /// their lease ends.
    pub async fn pass(&self, shutdown: &CancellationToken) -> Result<PassReport, sqlx::Error> {
        let started = Instant::now();
        // Every publish ends in the first half of the lease. The second half is for the database,
        // so that no other relay takes a message on which this one still works.
        let half = self.settings.lease / 2;
        let claimed = self
            .outbox
            .claim(&self.pool, self.worker, &self.settings)
            .await?;
        let mut report = PassReport::default();
        for message in claimed {
            let blocked = self.settings.order == RelayOrder::Strict && report.failed > 0;
            if shutdown.is_cancelled() || blocked || started.elapsed() >= half {
                self.outbox.release(&self.pool, self.worker).await?;
                break;
            }
            let published = tokio::time::timeout_at(started + half, self.publish(&message))
                .await
                .unwrap_or_else(|elapsed| Err(PublishError::Unacknowledged(elapsed.into())));
            let end = self.judge(&message, published);
            let counter = match end {
                AttemptEnd::Published { .. } => &mut report.published,
                AttemptEnd::Failed { .. } => &mut report.failed,
                AttemptEnd::Undeliverable { .. } => &mut report.undeliverable,
            };
            *counter = counter.saturating_add(1);
            let id = message.message_id;
            if !self.outbox.finish(&self.pool, self.worker, id, end).await? {
                tracing::warn!(message_id = %id, ?end, "a message left the relay during its attempt");
            }
        }
        Ok(report)
    }

    async fn publish(&self, message: &Claimed) -> Result<u64, PublishError> {
        let id = message.message_id.to_string();
        let payload = message.payload.to_string().into_bytes();
        self.publisher.publish(&message.subject, &id, payload).await
    }

    /// Decides what follows from the result of one attempt, and logs a failure.
    fn judge(&self, message: &Claimed, published: Result<u64, PublishError>) -> AttemptEnd {
        let error = match published {
            Ok(sequence) => return AttemptEnd::Published { sequence },
            Err(error) => error,
        };
        let failures = u32::try_from(message.attempt_count)
            .unwrap_or(0)
            .saturating_add(1);
        let given_up = self
            .settings
            .max_attempts
            .is_some_and(|limit| failures >= limit);
        let end = match error {
            PublishError::TooLarge => AttemptEnd::Undeliverable {
                class: "payload_too_large",
            },
            PublishError::Unacknowledged(_) if given_up => AttemptEnd::Undeliverable {
                class: PUBLISH_FAILED,
            },
            PublishError::Unacknowledged(_) => AttemptEnd::Failed {
                class: PUBLISH_FAILED,
                delay: self.settings.retry.delay(failures),
            },
        };
        let (message_id, subject) = (&message.message_id, &message.subject);
        let error = describe(&error);
        if let AttemptEnd::Undeliverable { class } = end {
            // Lost work that only a person can repair.
            tracing::error!(%message_id, %subject, failures, class, %error, "a message is undeliverable");
        } else {
            tracing::warn!(%message_id, %subject, failures, %error, "a message was not published");
        }
        end
    }

    /// Whether the oldest message is stuck: it has three failed attempts, or it failed and is older
    /// than 300 seconds. A message that nobody tried yet only shows that the service was down.
    async fn is_stuck(&self) -> Result<bool, sqlx::Error> {
        let oldest = self.outbox.oldest(&self.pool).await?;
        Ok(oldest.is_some_and(|oldest| {
            oldest.attempt_count >= STUCK_ATTEMPTS
                || (oldest.attempt_count > 0 && oldest.age_seconds > STUCK_AGE_SECONDS)
        }))
    }

    /// Deletes a batch of old published messages when that is due.
    async fn clean_up(&self, cleanup: &mut Cleanup) {
        let Some(age) = self.settings.keep_published else {
            return;
        };
        if !cleanup.take_turn() {
            return;
        }
        let deleted = async {
            let mut connection = self.pool.acquire().await?;
            self.outbox
                .delete_published(&mut connection, age, CLEANUP_BATCH)
                .await
        }
        .await;
        cleanup.turn_ended("outbox", CLEANUP_BATCH, deleted);
    }

    /// Publishes until the shutdown. A database error ends the attempt.
    pub(crate) async fn run(&self, attempt: Attempt) -> Result<(), BoxError> {
        let mut was_stuck = false;
        let mut cleanup = Cleanup::default();
        while !attempt.shutdown.is_cancelled() {
            let report = self.pass(&attempt.shutdown).await?;
            let stuck = self.is_stuck().await?;
            if stuck {
                attempt.component.down(PUBLISH_FAILED);
            } else {
                attempt.component.ready();
            }
            if stuck && !was_stuck {
                tracing::error!("the outbox is stuck; readiness is withdrawn");
            }
            was_stuck = stuck;
            self.clean_up(&mut cleanup).await;
            if report.published > 0 && report.failed == 0 {
                continue;
            }
            tokio::select! {
                () = attempt.shutdown.cancelled() => {}
                () = tokio::time::sleep(self.settings.poll) => {}
            }
        }
        Ok(())
    }
}
