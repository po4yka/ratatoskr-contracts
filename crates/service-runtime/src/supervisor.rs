//! Tasks that restart after a failure and withdraw readiness while they are down.

use std::error::Error;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use tokio::task::JoinSet;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::backoff::Backoff;
use crate::error_text::{describe, one_line};
use crate::readiness::{Component, Readiness};

/// The error of a task attempt.
pub type BoxError = Box<dyn Error + Send + Sync>;

/// What one attempt of a supervised task works with.
#[derive(Debug, Clone)]
pub struct Attempt {
    /// The attempt reports ready here once it works. The supervisor reports down when it ends.
    pub component: Component,
    /// Cancelled when the service shuts down. The attempt then finishes its unit of work and
    /// returns `Ok`.
    pub shutdown: CancellationToken,
}

/// Runs the long-lived tasks of a service.
///
/// A task that ends before the shutdown is logged at once with its error, makes its readiness
/// component `down`, and starts again after a delay. That holds for an error, for a return
/// without an error and for a panic.
#[derive(Debug)]
pub struct Supervisor {
    readiness: Readiness,
    shutdown: CancellationToken,
    restart: Backoff,
    tasks: JoinSet<()>,
}

/// Tasks that were still running at the drain deadline and were aborted.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("{unfinished} supervised tasks did not finish before the drain deadline")]
pub struct DrainError {
    /// How many tasks were aborted.
    pub unfinished: usize,
}

impl Supervisor {
    /// A supervisor whose tasks report to `readiness` and stop when `shutdown` is cancelled.
    ///
    /// The restart delay starts at 1 second and doubles up to 30 seconds.
    #[must_use]
    pub fn new(readiness: Readiness, shutdown: CancellationToken) -> Self {
        Self {
            readiness,
            shutdown,
            restart: Backoff::new(Duration::from_secs(1), Duration::from_secs(30)),
            tasks: JoinSet::new(),
        }
    }

    /// Replaces the restart delay of the tasks that are spawned later.
    #[must_use]
    pub const fn with_restart(mut self, restart: Backoff) -> Self {
        self.restart = restart;
        self
    }

    /// Supervises a task. `attempt` is called for the start and for every restart.
    ///
    /// The restart delay returns to its first value after an attempt that lasted longer than the
    /// longest delay.
    pub fn spawn<F, R>(&mut self, name: impl Into<String>, mut attempt: F)
    where
        F: FnMut(Attempt) -> R + Send + 'static,
        R: Future<Output = Result<(), BoxError>> + Send + 'static,
    {
        let name = name.into();
        let context = Attempt {
            component: self.readiness.component(name.clone()),
            shutdown: self.shutdown.clone(),
        };
        let restart = self.restart;
        self.tasks.spawn(async move {
            let mut failures = 0_u32;
            while !context.shutdown.is_cancelled() {
                let started = Instant::now();
                let end = run_once(attempt(context.clone())).await;
                if context.shutdown.is_cancelled() && end.is_ok() {
                    break;
                }
                context.component.down("restarting");
                failures = if started.elapsed() > restart.cap() {
                    1
                } else {
                    failures.saturating_add(1)
                };
                let delay = restart.delay(failures);
                let error = end.err().unwrap_or_else(|| "it returned".to_owned());
                tracing::error!(task = %name, %error, ?delay, "a supervised task stopped");
                tokio::select! {
                    () = context.shutdown.cancelled() => {}
                    () = tokio::time::sleep(delay) => {}
                }
            }
            context.component.down("stopped");
        });
    }

    /// Cancels the shutdown token and waits until every task finished its unit of work.
    ///
    /// # Errors
    ///
    /// [`DrainError`] when a task is still running after `deadline`. The task is aborted, so its
    /// open transaction rolls back and its message is delivered again.
    pub async fn drain(mut self, deadline: Duration) -> Result<(), DrainError> {
        self.shutdown.cancel();
        let all_done = async { while self.tasks.join_next().await.is_some() {} };
        if tokio::time::timeout(deadline, all_done).await.is_ok() {
            return Ok(());
        }
        let unfinished = self.tasks.len();
        self.tasks.shutdown().await;
        Err(DrainError { unfinished })
    }
}

impl Supervisor {
    /// Supervises a relay under the readiness component `outbox`.
    pub fn spawn_relay<P: crate::Publisher>(&mut self, relay: crate::Relay<P>) {
        let relay = Arc::new(relay);
        self.spawn("outbox", move |attempt| {
            let relay = Arc::clone(&relay);
            async move { relay.run(attempt).await }
        });
    }

    /// Supervises a consumer under a readiness component with the name of its durable.
    pub fn spawn_consumer<P: crate::Processor>(
        &mut self,
        client: async_nats::Client,
        spec: crate::ConsumerSpec,
        processor: P,
    ) {
        let name = spec.durable().to_owned();
        let spec = Arc::new(spec);
        let processor = Arc::new(processor);
        self.spawn(name, move |attempt| {
            crate::consumer::consume(
                client.clone(),
                Arc::clone(&spec),
                Arc::clone(&processor),
                attempt,
            )
        });
    }
}

/// Runs one attempt in a task of its own, so that a panic ends only the attempt.
///
/// Dropping this future aborts the attempt.
async fn run_once<R>(attempt: R) -> Result<(), String>
where
    R: Future<Output = Result<(), BoxError>> + Send + 'static,
{
    let mut running = JoinSet::new();
    running.spawn(attempt);
    match running.join_next().await {
        Some(Ok(Err(error))) => Err(describe(&*error)),
        Some(Err(panic)) => Err(one_line(&panic.to_string())),
        Some(Ok(Ok(()))) | None => Ok(()),
    }
}
