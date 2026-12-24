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

use std::time::Duration;

use ratatoskr_service_runtime::{
    Outbox, PublishError, Publisher, Readiness, Relay, RelaySettings, Supervisor,
};
use sqlx::Executor as _;
use support::{Log, database, eventually, message, schema};
use tokio_util::sync::CancellationToken;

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

/// Accepts every message.
#[derive(Debug)]
struct Accepting;

impl Publisher for Accepting {
    fn publish(
        &self,
        _: &str,
        _: &str,
        _: Vec<u8>,
    ) -> impl Future<Output = Result<u64, PublishError>> + Send {
        std::future::ready(Ok(1))
    }
}

#[tokio::test]
async fn a_failed_deletion_is_one_warning_and_the_relay_still_publishes() {
    let pool = database().await;
    pool.execute(
        "insert into some_service.outbox (message_id, subject, payload, published_at)
             values (gen_random_uuid(), 'evt.some.thing.happened.v1', '{}', now() - interval '8 days');
         create function some_service.refuse() returns trigger language plpgsql
             as $$ begin raise 'refused by the test'; end $$;
         create trigger refuse before delete on some_service.outbox
             for each row execute function some_service.refuse()",
    )
    .await
    .unwrap();

    let log = Log::default();
    let _logging = log.start();
    let readiness = Readiness::new();
    let mut supervisor = Supervisor::new(readiness.clone(), CancellationToken::new());
    let settings = RelaySettings {
        poll: Duration::from_millis(10),
        ..RelaySettings::default()
    };
    let outbox = Outbox::new(schema());
    supervisor.spawn_relay(Relay::new(pool.clone(), outbox, Accepting, settings));
    eventually("the deletion failed", || async {
        log.text().contains("refused by the test")
    })
    .await;

    let mut connection = pool.acquire().await.unwrap();
    let later = message("evt.some.thing.happened.v1", 1);
    let queued = Outbox::new(schema()).enqueue(&mut connection, &later).await;
    assert!(queued.unwrap());
    eventually("the message is published", || async {
        let mut connection = pool.acquire().await.unwrap();
        let outbox = Outbox::new(schema());
        outbox.stats(&mut connection).await.unwrap().pending == 0
    })
    .await;
    assert!(readiness.is_ready());
    supervisor.drain(Duration::from_secs(5)).await.unwrap();

    let text = log.text();
    assert_eq!(text.lines().count(), 1, "not one for each pass: {text}");
    assert!(text.contains("WARN"), "{text}");
}
