//! The parts that need neither a database nor a bus.
#![allow(
    dead_code,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a failed expectation is a failed test, and no test file uses every helper"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use ratatoskr_identifiers::OperationId;
use ratatoskr_service_runtime::{
    Backoff, CancelRegistry, ComponentState, DrainError, Readiness, RelayOrder, RelaySettings,
    SchemaName, Supervisor,
};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

#[test]
fn a_schema_name_cannot_change_a_statement() {
    for good in ["x_archive", "_a", "notes", &"a".repeat(63)] {
        assert!(SchemaName::parse(good).is_ok(), "{good}");
    }
    for bad in [
        "",
        "1a",
        "A",
        "a-b",
        "a b",
        "a;drop",
        "a\"",
        "é",
        &"a".repeat(64),
    ] {
        assert!(SchemaName::parse(bad).is_err(), "{bad}");
    }
    let tables = SchemaName::parse("notes").unwrap().table_definitions();
    assert!(tables.contains("create table notes.outbox"));
    assert!(!tables.contains("{schema}"));
}

#[test]
fn a_delay_doubles_up_to_its_cap() {
    let delay = Backoff::new(Duration::from_secs(1), Duration::from_secs(30));
    let seconds: Vec<u64> = [0, 1, 2, 3, 5, 6, 7, u32::MAX]
        .map(|failures| delay.delay(failures).as_secs())
        .to_vec();
    assert_eq!(seconds, [1, 1, 2, 4, 16, 30, 30, 30]);
}

#[test]
fn a_strict_relay_holds_its_queue_back_for_at_most_30_seconds() {
    let settings = RelaySettings::strict();
    assert_eq!(settings.order, RelayOrder::Strict);
    assert_eq!(settings.retry.delay(1), Duration::from_secs(2));
    assert_eq!(settings.retry.delay(5000), Duration::from_secs(30));
}

#[test]
fn a_service_is_ready_only_while_every_component_is() {
    let readiness = Readiness::new();
    assert!(!readiness.is_ready(), "nothing reported yet");
    let (first, second) = (readiness.component("same"), readiness.component("same"));
    first.ready();
    assert!(!readiness.is_ready());
    second.ready();
    assert!(readiness.is_ready());
    second.down("disconnected");
    assert!(!readiness.is_ready());
    assert_eq!(
        readiness.components(),
        [
            ("same".to_owned(), ComponentState::Ready),
            ("same".to_owned(), ComponentState::Down("disconnected")),
        ]
    );
}

#[test]
fn a_cancel_reaches_the_operation_before_and_after_its_start() {
    let registry = CancelRegistry::new();
    let operation = OperationId::new_v7();

    // The cancel overtakes the command that starts the work.
    assert!(!registry.cancel(operation));
    let early = registry.register(operation);
    assert!(early.token().is_cancelled());
    drop(early);

    // The remembered cancel is used once.
    let running = registry.register(operation);
    assert!(!running.token().is_cancelled());
    let redelivered = registry.register(operation);
    drop(redelivered);
    assert!(
        registry.cancel(operation),
        "the first registration still runs"
    );
    assert!(running.token().is_cancelled());
    drop(running);
    assert!(
        !registry.cancel(operation),
        "a finished operation does not run"
    );
}

#[test]
fn the_registry_remembers_a_bounded_number_of_cancels() {
    let registry = CancelRegistry::new();
    let first = OperationId::new_v7();
    let _ = registry.cancel(first);
    let last = OperationId::new_v7();
    for _ in 0..1023 {
        let _ = registry.cancel(OperationId::new_v7());
    }
    let _ = registry.cancel(last);
    let _ = registry.cancel(last);
    assert!(!registry.register(first).token().is_cancelled());
    assert!(registry.register(last).token().is_cancelled());
}

#[tokio::test(start_paused = true)]
async fn a_task_restarts_after_an_error_a_return_and_a_panic() {
    let readiness = Readiness::new();
    let mut supervisor = Supervisor::new(readiness.clone(), CancellationToken::new());
    let calls = Arc::new(AtomicU32::new(0));
    let started = Instant::now();
    let starts = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (counter, times) = (calls.clone(), starts.clone());
    supervisor.spawn("worker", move |attempt| {
        let call = counter.fetch_add(1, Ordering::SeqCst);
        times.lock().unwrap().push(started.elapsed().as_secs());
        async move {
            attempt.component.ready();
            match call {
                0 => Err("the first failure".into()),
                1 => Ok(()),
                2 => panic!("a bug"),
                3 => {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    Err("after a long time".into())
                }
                _ => {
                    attempt.shutdown.cancelled().await;
                    Ok(())
                }
            }
        }
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        readiness.components(),
        [("worker".to_owned(), ComponentState::Down("restarting"))]
    );
    tokio::time::sleep(Duration::from_secs(100)).await;
    // 1, 2 and 4 seconds of delay, then 60 seconds of work, which resets the delay to 1 second.
    assert_eq!(*starts.lock().unwrap(), [0, 1, 3, 7, 68]);
    assert!(readiness.is_ready());

    supervisor.drain(Duration::from_secs(1)).await.unwrap();
    assert_eq!(
        readiness.components(),
        [("worker".to_owned(), ComponentState::Down("stopped"))]
    );
}

#[tokio::test(start_paused = true)]
async fn a_shutdown_does_not_wait_for_a_restart_delay() {
    let mut supervisor = Supervisor::new(Readiness::new(), CancellationToken::new())
        .with_restart(Backoff::fixed(Duration::from_hours(1)));
    supervisor.spawn("worker", |_| async { Err("always".into()) });
    tokio::time::sleep(Duration::from_secs(1)).await;
    let asked = Instant::now();
    supervisor.drain(Duration::from_secs(30)).await.unwrap();
    assert!(asked.elapsed() < Duration::from_secs(1));
}

#[tokio::test(start_paused = true)]
async fn a_task_that_ignores_the_shutdown_is_aborted_at_the_deadline() {
    let mut supervisor = Supervisor::new(Readiness::new(), CancellationToken::new());
    let alive = Arc::new(());
    let held = alive.clone();
    supervisor.spawn("deaf", move |_| {
        let held = held.clone();
        async move {
            std::future::pending::<()>().await;
            drop(held);
            Ok(())
        }
    });
    tokio::time::sleep(Duration::from_secs(1)).await;
    let asked = Instant::now();
    let result = supervisor.drain(Duration::from_secs(5)).await;
    assert_eq!(result, Err(DrainError { unfinished: 1 }));
    assert_eq!(asked.elapsed().as_secs(), 5);
    assert_eq!(Arc::strong_count(&alive), 1, "the attempt is gone");
}
