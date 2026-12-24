//! `JetStream` consumers that never stop in silence.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_nats::jetstream::consumer::{AckPolicy, pull};
use async_nats::jetstream::{self, AckKind};
use futures_util::StreamExt as _;
use tokio::time::{Instant, MissedTickBehavior};

use crate::backoff::Backoff;
use crate::supervisor::{Attempt, BoxError};

/// One delivered message.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Incoming {
    /// The subject on which the message arrived.
    pub subject: String,
    /// The bytes of the message.
    pub payload: Vec<u8>,
    /// How often the bus delivered this message, counted from one.
    pub delivered: u32,
}

impl Incoming {
    /// A first delivery, for the tests of a service.
    #[must_use]
    pub fn new(subject: impl Into<String>, payload: impl Into<Vec<u8>>) -> Self {
        Self {
            subject: subject.into(),
            payload: payload.into(),
            delivered: 1,
        }
    }
}

/// What happens to a message after it was processed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    /// The message is finished.
    Done,
    /// The bus delivers the message again after the redelivery delay of the consumer.
    Retry,
    /// The message can never succeed. The bus stops delivering it. The reason is a fixed class
    /// for the log.
    Reject(&'static str),
}

/// Processes the messages of one durable, one at a time.
pub trait Processor: Send + Sync + 'static {
    /// Processes a message to its end. The consumer never drops this future at a shutdown, except
    /// when the drain deadline passes.
    fn process(&self, message: &Incoming) -> impl Future<Output = Disposition> + Send;
}

/// The durable that a consumer reads, as Edge provisions it.
#[derive(Debug, Clone)]
pub struct ConsumerSpec {
    stream: String,
    durable: String,
    filters: Vec<String>,
    ack_wait: Duration,
    max_deliver: i64,
    redelivery: Backoff,
    overdue: Duration,
}

impl ConsumerSpec {
    /// A durable with explicit acknowledgement and unlimited deliveries.
    ///
    /// A failed message returns after 2 seconds, and a message in process for more than 10
    /// minutes withdraws readiness.
    #[must_use]
    pub fn new(
        stream: impl Into<String>,
        durable: impl Into<String>,
        filters: impl IntoIterator<Item = impl Into<String>>,
        ack_wait: Duration,
    ) -> Self {
        Self {
            stream: stream.into(),
            durable: durable.into(),
            filters: filters.into_iter().map(Into::into).collect(),
            ack_wait,
            max_deliver: -1,
            redelivery: Backoff::fixed(Duration::from_secs(2)),
            overdue: Duration::from_mins(10),
        }
    }

    /// The delivery limit of the durable.
    #[must_use]
    pub const fn max_deliver(mut self, deliveries: i64) -> Self {
        self.max_deliver = deliveries;
        self
    }

    /// The delay before a message returns after [`Disposition::Retry`].
    #[must_use]
    pub const fn redelivery(mut self, delay: Backoff) -> Self {
        self.redelivery = delay;
        self
    }

    /// The processing time after which readiness is withdrawn. The message is not interrupted.
    #[must_use]
    pub const fn overdue(mut self, limit: Duration) -> Self {
        self.overdue = limit;
        self
    }

    /// The name of the durable.
    #[must_use]
    pub fn durable(&self) -> &str {
        &self.durable
    }
}

/// Why a consumer stopped.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ConsumerError {
    /// The durable cannot be read. Edge has not created it yet, or the bus is unreachable.
    #[error("the durable {durable} cannot be read; ratatoskr-edge provisions it")]
    Lookup {
        /// The durable.
        durable: String,
        /// The failure of the bus request.
        #[source]
        source: BoxError,
    },
    /// The durable differs from the specification of this service.
    #[error("the durable {durable} differs from its specification in {field}")]
    Mismatch {
        /// The durable.
        durable: String,
        /// The first field that differs.
        field: &'static str,
    },
    /// The bus stopped the delivery.
    #[error("the bus stopped the delivery")]
    Delivery(#[source] BoxError),
    /// The message stream ended without an error.
    #[error("the message stream ended")]
    Ended,
    /// The connection to the bus is lost.
    #[error("the connection to the bus is lost")]
    Disconnected,
}

/// How often a consumer looks at the connection.
const CONNECTION_CHECK: Duration = Duration::from_secs(1);

/// How long one pull request waits for a message.
const PULL_EXPIRY: Duration = Duration::from_secs(30);

/// How often the bus confirms a waiting pull request. The consumer stops after two missed ones.
const PULL_HEARTBEAT: Duration = Duration::from_secs(5);

/// The shortest time between two progress acknowledgements.
const MIN_PROGRESS_PERIOD: Duration = Duration::from_millis(100);

/// How long a stopping consumer waits until its last acknowledgement left the process.
const FLUSH_LIMIT: Duration = Duration::from_secs(2);

/// Reads one durable until the shutdown or until something stops the delivery.
pub(crate) async fn consume<P: Processor>(
    client: async_nats::Client,
    spec: Arc<ConsumerSpec>,
    processor: Arc<P>,
    attempt: Attempt,
) -> Result<(), BoxError> {
    let consumer = lookup(&jetstream::new(client.clone()), &spec).await?;
    // One message for each request: a message that waits in this process would use up its
    // acknowledgement wait, and a shutdown would leave it unanswered.
    let mut messages = consumer
        .stream()
        .max_messages_per_batch(1)
        .expires(PULL_EXPIRY)
        .heartbeat(PULL_HEARTBEAT)
        .messages()
        .await
        .map_err(|error| ConsumerError::Delivery(error.into()))?;
    attempt.component.ready();

    let mut check = tokio::time::interval(CONNECTION_CHECK);
    check.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let next = tokio::select! {
            biased;
            () = attempt.shutdown.cancelled() => break,
            _ = check.tick() => {
                if client.connection_state() != async_nats::connection::State::Connected {
                    return Err(ConsumerError::Disconnected.into());
                }
                continue;
            }
            next = messages.next() => next,
        };
        let message = next
            .ok_or(ConsumerError::Ended)?
            .map_err(|error| ConsumerError::Delivery(error.into()))?;
        settle(&message, &spec, &*processor, &attempt).await;
    }
    // An acknowledgement is only written to the buffer of the client.
    if !matches!(
        tokio::time::timeout(FLUSH_LIMIT, client.flush()).await,
        Ok(Ok(()))
    ) {
        tracing::warn!(durable = %spec.durable, "the last acknowledgements may be lost");
    }
    Ok(())
}

/// Finds the durable and compares it with the specification. It never creates or changes one.
///
/// It asks only for the consumer and not for the stream, because a service has no right to more.
async fn lookup(
    context: &jetstream::Context,
    spec: &ConsumerSpec,
) -> Result<jetstream::consumer::Consumer<pull::Config>, ConsumerError> {
    let consumer = context
        .get_consumer_from_stream::<pull::Config, _, _>(&spec.durable, &spec.stream)
        .await
        .map_err(|error| ConsumerError::Lookup {
            durable: spec.durable.clone(),
            source: error.into(),
        })?;
    let actual = &consumer.cached_info().config;
    let mut filters = actual.filter_subjects.clone();
    if !actual.filter_subject.is_empty() {
        filters.push(actual.filter_subject.clone());
    }
    filters.sort_unstable();
    let mut wanted = spec.filters.clone();
    wanted.sort_unstable();
    let checks = [
        ("filter_subjects", filters == wanted),
        ("ack_policy", actual.ack_policy == AckPolicy::Explicit),
        ("ack_wait", actual.ack_wait == spec.ack_wait),
        ("max_deliver", actual.max_deliver == spec.max_deliver),
    ];
    match checks.iter().find(|(_, equal)| !equal) {
        Some((field, _)) => Err(ConsumerError::Mismatch {
            durable: spec.durable.clone(),
            field,
        }),
        None => Ok(consumer),
    }
}

/// Processes one message to its end and answers the bus.
async fn settle<P: Processor>(
    message: &jetstream::Message,
    spec: &ConsumerSpec,
    processor: &P,
    attempt: &Attempt,
) {
    let delivered = message
        .info()
        .ok()
        .and_then(|info| u32::try_from(info.delivered).ok())
        .unwrap_or(1);
    let incoming = Incoming {
        subject: message.subject.to_string(),
        payload: message.payload.to_vec(),
        delivered,
    };
    let work = processor.process(&incoming);
    let answer = match with_progress(message, spec, attempt, work).await {
        Disposition::Done => AckKind::Ack,
        Disposition::Retry => AckKind::Nak(Some(spec.redelivery.delay(delivered))),
        Disposition::Reject(reason) => {
            tracing::warn!(
                durable = %spec.durable,
                subject = %incoming.subject,
                reason,
                "a message was rejected"
            );
            AckKind::Term
        }
    };
    if let Err(error) = message.ack_with(answer).await {
        // The bus delivers the message again, and the inbox drops the duplicate.
        tracing::warn!(durable = %spec.durable, %error, "a message was not acknowledged");
    }
}

/// Runs `work` to its end and tells the bus that the message is still in process.
///
/// Work that takes longer than the limit of the specification withdraws readiness until it ends.
async fn with_progress<T>(
    message: &jetstream::Message,
    spec: &ConsumerSpec,
    attempt: &Attempt,
    work: impl Future<Output = T>,
) -> T {
    let period = (spec.ack_wait / 3).max(MIN_PROGRESS_PERIOD);
    let mut progress = tokio::time::interval_at(Instant::now() + period, period);
    progress.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let overdue = tokio::time::sleep(spec.overdue);
    let mut is_overdue = false;
    tokio::pin!(work, overdue);
    loop {
        tokio::select! {
            output = &mut work => {
                if is_overdue {
                    attempt.component.ready();
                }
                return output;
            }
            _ = progress.tick() => {
                if let Err(error) = message.ack_with(AckKind::Progress).await {
                    tracing::warn!(durable = %spec.durable, %error, "progress was not reported");
                }
            }
            () = &mut overdue, if !is_overdue => {
                is_overdue = true;
                attempt.component.down("message_overdue");
                tracing::error!(
                    durable = %spec.durable,
                    limit = ?spec.overdue,
                    "a message is in process for too long"
                );
            }
        }
    }
}
