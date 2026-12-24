//! The first connection to a broker that may be down.
#![allow(
    dead_code,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a failed expectation is a failed test, and no test file uses every helper"
)]

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ratatoskr_service_runtime::{ComponentState, Readiness, connect_when_up};
use support::{closed_port, eventually, proxy, state};
use tokio::net::TcpListener;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn a_service_waits_for_a_broker_that_starts_later() {
    let address = closed_port().await;
    let readiness = Readiness::new();
    let component = readiness.component("bus");
    let waiting = tokio::spawn(async move {
        connect_when_up(&component, &CancellationToken::new(), || {
            async_nats::connect(address.to_string())
        })
        .await
    });
    eventually("the component is down", || async {
        state(&readiness) == ComponentState::Down("disconnected")
    })
    .await;

    let broker = tokio::spawn(proxy(TcpListener::bind(address).await.unwrap()));
    let client = waiting.await.unwrap().expect("nothing was shut down");
    client.flush().await.unwrap();
    assert!(readiness.is_ready());
    broker.abort();
}

#[tokio::test(start_paused = true)]
async fn the_attempts_slow_down_and_end_at_the_shutdown() {
    let readiness = Readiness::new();
    let component = readiness.component("bus");
    let shutdown = CancellationToken::new();
    let started = Instant::now();
    let attempts = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&attempts);
    let token = shutdown.clone();
    let waiting = tokio::spawn(async move {
        connect_when_up(&component, &token, || {
            seen.lock().unwrap().push(started.elapsed().as_secs());
            async { Err::<async_nats::Client, _>("no broker") }
        })
        .await
    });
    tokio::time::sleep(Duration::from_secs(100)).await;
    assert_eq!(*attempts.lock().unwrap(), [0, 1, 3, 7, 15, 31, 61, 91]);

    shutdown.cancel();
    assert!(waiting.await.unwrap().is_none());
    assert_eq!(started.elapsed().as_secs(), 100, "it does not wait");
    assert!(!readiness.is_ready());
}

#[tokio::test]
async fn a_shutdown_ends_an_attempt_that_hangs() {
    let shutdown = CancellationToken::new();
    let component = Readiness::new().component("bus");
    shutdown.cancel();
    let hanging = connect_when_up(&component, &shutdown, || {
        std::future::pending::<Result<async_nats::Client, async_nats::ConnectError>>()
    });
    let ended = tokio::time::timeout(Duration::from_secs(5), hanging).await;
    assert!(ended.expect("the attempt ends").is_none());
}
