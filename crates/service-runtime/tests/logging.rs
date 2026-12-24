//! What the crate logs when something needs a person.
//!
//! These tests have a binary of their own: `tracing` caches for the whole process whether a log line
//! has a reader, so a test on another thread without a reader could silence the line.
#![allow(
    dead_code,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a failed expectation is a failed test, and no test file uses every helper"
)]

mod support;

use std::sync::Arc;
use std::time::Duration;

use ratatoskr_service_runtime::{
    Outbox, PublishError, Publisher, Readiness, Relay, RelaySettings, Supervisor,
};
use support::{database, message, schema};
use tokio_util::sync::CancellationToken;

/// Collects the log lines of one test.
#[derive(Debug, Clone, Default)]
struct Log(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Log {
    /// Collects the lines of this thread until the guard is dropped.
    fn start(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_writer(move || writer.clone())
                .finish(),
        )
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

#[derive(Debug, thiserror::Error)]
#[error("the durable cannot be read")]
struct Outer(#[source] std::io::Error);

#[tokio::test(start_paused = true)]
async fn a_task_that_stops_is_logged_at_once_with_its_cause() {
    let log = Log::default();
    let _logging = log.start();
    let mut supervisor = Supervisor::new(Readiness::new(), CancellationToken::new());
    supervisor.spawn("documents", |_| async {
        Err(Outer(std::io::Error::other("timed\nout")).into())
    });
    tokio::time::sleep(Duration::from_millis(1)).await;
    let text = log.text();
    assert_eq!(text.lines().count(), 1, "{text}");
    for part in [
        "ERROR",
        "documents",
        "the durable cannot be read: timed out",
    ] {
        assert!(text.contains(part), "{part} is missing in {text}");
    }
}

/// Refuses the subject `evt.too.large.v1` for ever and every other subject for now.
#[derive(Debug)]
struct Refusing;

impl Publisher for Refusing {
    fn publish(
        &self,
        subject: &str,
        _: &str,
        _: Vec<u8>,
    ) -> impl Future<Output = Result<u64, PublishError>> + Send {
        std::future::ready(Err(if subject == "evt.too.large.v1" {
            PublishError::TooLarge
        } else {
            PublishError::Unacknowledged("no answer".into())
        }))
    }
}

#[tokio::test]
async fn an_undeliverable_message_is_an_error_and_a_failed_attempt_a_warning() {
    let pool = database().await;
    let mut connection = pool.acquire().await.unwrap();
    for subject in ["evt.too.large.v1", "evt.not.answered.v1"] {
        let outbox = Outbox::new(schema());
        let queued = outbox.enqueue(&mut connection, &message(subject, 1)).await;
        assert!(queued.unwrap());
    }
    drop(connection);

    let log = Log::default();
    let _logging = log.start();
    let outbox = Outbox::new(schema());
    let relay = Relay::new(pool, outbox, Refusing, RelaySettings::default());
    for _ in 0..2 {
        relay.pass(&CancellationToken::new()).await.unwrap();
    }

    let text = log.text();
    let lines: Vec<&str> = text.lines().filter(|line| line.contains("evt.")).collect();
    assert_eq!(lines.len(), 2, "one line for each message: {text}");
    assert!(lines[0].contains("ERROR") && lines[0].contains("evt.too.large.v1"));
    assert!(lines[1].contains("WARN") && lines[1].contains("evt.not.answered.v1"));
}
