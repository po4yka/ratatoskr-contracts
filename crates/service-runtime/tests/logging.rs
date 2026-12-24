//! What a stopped task logs.
//!
//! This test has a binary of its own: `tracing` caches for the whole process whether a log line has
//! a reader, so a test on another thread without a reader could silence the line.
#![allow(clippy::unwrap_used, reason = "a failed expectation is a failed test")]

use std::sync::Arc;
use std::time::Duration;

use ratatoskr_service_runtime::{Readiness, Supervisor};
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

#[derive(Debug, thiserror::Error)]
#[error("the durable cannot be read")]
struct Outer(#[source] std::io::Error);

#[tokio::test(start_paused = true)]
async fn a_task_that_stops_is_logged_at_once_with_its_cause() {
    let log = Log::default();
    let writer = log.clone();
    let _logging = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish(),
    );
    let mut supervisor = Supervisor::new(Readiness::new(), CancellationToken::new());
    supervisor.spawn("documents", |_| async {
        Err(Outer(std::io::Error::other("timed\nout")).into())
    });
    tokio::time::sleep(Duration::from_millis(1)).await;
    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    for part in [
        "ERROR",
        "documents",
        "the durable cannot be read: timed out",
    ] {
        assert!(text.contains(part), "{part} is missing in {text}");
    }
}
