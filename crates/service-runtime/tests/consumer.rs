//! Supervised consumers and the inbox against a real `PostgreSQL` and a real NATS server.
#![allow(
    dead_code,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a failed expectation is a failed test, and no test file uses every helper"
)]

mod support;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ratatoskr_identifiers::OperationId;
use ratatoskr_service_runtime::{
    Backoff, BoxError, CancelListener, CancelRegistry, ComponentState, ConsumerSpec, Disposition,
    Handler, Inbox, InboxProcessor, Incoming, Outcome, Processor, Readiness, Supervisor,
};
use sqlx::{PgPool, PgTransaction};
use support::{
    ACK_WAIT, Bus, DURABLE, client_before_its_broker, database, event_json, eventually, proxy,
    schema, state,
};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Writes the number of each message. The number decides how it fails.
#[derive(Debug, Clone, Default)]
struct Notes {
    calls: Arc<AtomicU32>,
    settled: Arc<Mutex<Vec<bool>>>,
}

const FAILS_ONCE: u64 = 100;
const PANICS_ONCE: u64 = 200;
const INVALID: u64 = 300;
const SLOW: u64 = 400;

impl Handler for Notes {
    async fn handle(
        &self,
        transaction: &mut PgTransaction<'_>,
        message: &Incoming,
    ) -> Result<Outcome, BoxError> {
        let body: serde_json::Value = serde_json::from_slice(&message.payload)?;
        let number = body["number"].as_u64().unwrap();
        self.calls.fetch_add(1, Ordering::SeqCst);
        if number == INVALID {
            return Ok(Outcome::Rejected);
        }
        sqlx::query("insert into some_service.notes values ($1)")
            .bind(number.to_string())
            .execute(&mut **transaction)
            .await?;
        assert!(number != PANICS_ONCE || message.delivered > 1, "a bug");
        if number == FAILS_ONCE && message.delivered == 1 {
            return Err("the database is busy".into());
        }
        if number == SLOW {
            tokio::time::sleep(Duration::from_millis(1500)).await;
        }
        Ok(Outcome::Applied)
    }

    fn settled(&self, _: &Incoming, committed: bool) {
        self.settled.lock().unwrap().push(committed);
    }
}

fn processor(pool: &PgPool, notes: &Notes) -> InboxProcessor<Notes> {
    InboxProcessor::new(pool.clone(), Inbox::new(schema()), DURABLE, notes.clone())
}

fn spec(bus: &Bus, ack_wait: Duration) -> ConsumerSpec {
    ConsumerSpec::new(&bus.stream, DURABLE, [&bus.subject], ack_wait)
        .redelivery(Backoff::fixed(Duration::from_millis(50)))
}

fn supervisor(readiness: &Readiness) -> Supervisor {
    Supervisor::new(readiness.clone(), CancellationToken::new())
        .with_restart(Backoff::fixed(Duration::from_millis(200)))
}

async fn notes(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("select body from some_service.notes order by body")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_message_changes_the_state_once() {
    let (pool, bus) = tokio::join!(database(), Bus::create());
    bus.provision(ACK_WAIT).await;
    let body = event_json(Uuid::now_v7(), 1);
    bus.publish(&body).await;
    bus.publish(&body).await;
    bus.publish(&event_json(Uuid::now_v7(), FAILS_ONCE)).await;
    bus.publish(&event_json(Uuid::now_v7(), INVALID)).await;
    bus.publish(&serde_json::json!({ "no": "identity" })).await;
    bus.publish(&event_json(Uuid::now_v7(), 2)).await;

    let handler = Notes::default();
    let readiness = Readiness::new();
    let mut supervisor = supervisor(&readiness);
    supervisor.spawn_consumer(
        bus.client.clone(),
        spec(&bus, ACK_WAIT),
        processor(&pool, &handler),
    );
    eventually("every message is settled", || async {
        bus.outstanding().await == (0, 0)
    })
    .await;
    assert!(readiness.is_ready());

    assert_eq!(notes(&pool).await, ["1", "100", "2"]);
    // 1, 100 twice, 300 and 2. The duplicate and the message without an identity do not count.
    assert_eq!(handler.calls.load(Ordering::SeqCst), 5);
    let mut settled = handler.settled.lock().unwrap().clone();
    settled.sort_unstable();
    assert_eq!(settled, [false, true, true, true, true]);
    let outcomes: Vec<String> =
        sqlx::query_scalar("select outcome from some_service.inbox order by outcome")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(outcomes, ["applied", "applied", "applied", "rejected"]);
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
    bus.remove().await;
}

#[tokio::test]
async fn two_consumers_of_one_service_each_see_the_message() {
    let pool = database().await;
    let inbox = Inbox::new(schema());
    let id = Uuid::now_v7();
    let mut connection = pool.acquire().await.unwrap();
    for (consumer, expected) in [("a", true), ("b", true), ("a", false)] {
        let first = inbox
            .record(&mut connection, consumer, id, "evt.some.thing.happened.v1")
            .await;
        assert_eq!(first.unwrap(), expected, "{consumer}");
    }
    for expected in [1, 1, 0] {
        let deleted = inbox.delete_consumed(&mut connection, Duration::ZERO, 1);
        assert_eq!(deleted.await.unwrap(), expected, "the limit is one row");
    }
}

#[tokio::test]
async fn a_consumer_whose_durable_disappears_is_down_and_comes_back() {
    let (pool, bus) = tokio::join!(database(), Bus::create());
    let readiness = Readiness::new();
    let mut supervisor = supervisor(&readiness);
    supervisor.spawn_consumer(
        bus.client.clone(),
        spec(&bus, ACK_WAIT),
        processor(&pool, &Notes::default()),
    );
    // Edge has not created the durable yet.
    eventually("the consumer is down", || async {
        state(&readiness) == ComponentState::Down("restarting")
    })
    .await;
    bus.provision(ACK_WAIT).await;
    eventually("the consumer is ready", || async { readiness.is_ready() }).await;

    let stream = bus.context.get_stream(&bus.stream).await.unwrap();
    stream.delete_consumer(DURABLE).await.unwrap();
    eventually("the consumer is down again", || async {
        state(&readiness) == ComponentState::Down("restarting")
    })
    .await;

    bus.provision(ACK_WAIT).await;
    bus.publish(&event_json(Uuid::now_v7(), 7)).await;
    eventually("the message arrives", || async {
        notes(&pool).await == ["7"]
    })
    .await;
    assert!(readiness.is_ready());
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
    bus.remove().await;
}

#[tokio::test]
async fn a_durable_that_differs_is_never_read() {
    let (pool, bus) = tokio::join!(database(), Bus::create());
    bus.provision(Duration::from_secs(5)).await;
    bus.publish(&event_json(Uuid::now_v7(), 1)).await;
    let readiness = Readiness::new();
    let mut supervisor = supervisor(&readiness);
    supervisor.spawn_consumer(
        bus.client.clone(),
        spec(&bus, ACK_WAIT),
        processor(&pool, &Notes::default()),
    );
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(state(&readiness), ComponentState::Down("restarting"));
    assert_eq!(bus.outstanding().await, (0, 1));
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
    bus.remove().await;
}

#[tokio::test]
async fn a_panic_does_not_stop_the_consumer() {
    let (pool, bus) = tokio::join!(database(), Bus::create());
    let ack_wait = Duration::from_secs(1);
    bus.provision(ack_wait).await;
    bus.publish(&event_json(Uuid::now_v7(), PANICS_ONCE)).await;
    bus.publish(&event_json(Uuid::now_v7(), 1)).await;
    let readiness = Readiness::new();
    let mut supervisor = supervisor(&readiness);
    supervisor.spawn_consumer(
        bus.client.clone(),
        spec(&bus, ack_wait),
        processor(&pool, &Notes::default()),
    );
    eventually("both messages are applied", || async {
        notes(&pool).await == ["1", "200"]
    })
    .await;
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
    bus.remove().await;
}

#[tokio::test]
async fn a_message_in_process_survives_the_shutdown() {
    let (pool, bus) = tokio::join!(database(), Bus::create());
    let ack_wait = Duration::from_secs(1);
    bus.provision(ack_wait).await;
    bus.publish(&event_json(Uuid::now_v7(), SLOW)).await;
    let handler = Notes::default();
    let readiness = Readiness::new();
    let mut supervisor = supervisor(&readiness);
    supervisor.spawn_consumer(
        bus.client.clone(),
        spec(&bus, ack_wait).overdue(Duration::from_millis(300)),
        processor(&pool, &handler),
    );
    eventually("the message is in process", || async {
        handler.calls.load(Ordering::SeqCst) == 1
    })
    .await;
    eventually(
        "a message that takes too long withdraws readiness",
        || async { state(&readiness) == ComponentState::Down("message_overdue") },
    )
    .await;
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
    assert_eq!(notes(&pool).await, ["400"]);
    assert_eq!(handler.calls.load(Ordering::SeqCst), 1);
    assert_eq!(bus.outstanding().await, (0, 0));
    bus.remove().await;
}

#[tokio::test]
async fn a_slow_message_stays_with_its_process() {
    let (pool, bus) = tokio::join!(database(), Bus::create());
    let ack_wait = Duration::from_secs(1);
    bus.provision(ack_wait).await;
    let handler = Notes::default();
    let mut supervisor = supervisor(&Readiness::new());
    // Two processes read one durable, as during a deployment.
    for consumer in ["one", "two"] {
        let inbox = Inbox::new(schema());
        supervisor.spawn_consumer(
            bus.client.clone(),
            spec(&bus, ack_wait),
            InboxProcessor::new(pool.clone(), inbox, consumer, handler.clone()),
        );
    }
    bus.publish(&event_json(Uuid::now_v7(), SLOW)).await;
    eventually("the message is applied", || async {
        notes(&pool).await == ["400"]
    })
    .await;
    assert_eq!(handler.calls.load(Ordering::SeqCst), 1);
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
    bus.remove().await;
}

#[tokio::test]
async fn a_consumer_that_starts_before_the_broker_becomes_ready_later() {
    let (pool, bus) = tokio::join!(database(), Bus::create());
    bus.provision(ACK_WAIT).await;
    let (client, address) = client_before_its_broker().await;
    let readiness = Readiness::new();
    let mut supervisor = supervisor(&readiness);
    supervisor.spawn_consumer(
        client,
        spec(&bus, ACK_WAIT),
        processor(&pool, &Notes::default()),
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!readiness.is_ready());

    let broker = tokio::spawn(proxy(TcpListener::bind(address).await.unwrap()));
    bus.publish(&event_json(Uuid::now_v7(), 9)).await;
    eventually("the message arrives", || async {
        notes(&pool).await == ["9"]
    })
    .await;
    assert!(readiness.is_ready());
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
    broker.abort();
    bus.remove().await;
}

#[tokio::test]
async fn a_lost_connection_withdraws_readiness_until_it_is_back() {
    let (pool, bus) = tokio::join!(database(), Bus::create());
    bus.provision(ACK_WAIT).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let broker = tokio::spawn(proxy(listener));
    let client = async_nats::connect(address.to_string()).await.unwrap();
    let readiness = Readiness::new();
    let mut supervisor = supervisor(&readiness);
    supervisor.spawn_consumer(
        client,
        spec(&bus, ACK_WAIT),
        processor(&pool, &Notes::default()),
    );
    eventually("the consumer is ready", || async { readiness.is_ready() }).await;

    broker.abort();
    let _ = broker.await;
    let lost = tokio::time::Instant::now();
    eventually("the consumer is down", || async { !readiness.is_ready() }).await;
    assert!(lost.elapsed() < Duration::from_secs(5));

    let broker = tokio::spawn(proxy(TcpListener::bind(address).await.unwrap()));
    bus.publish(&event_json(Uuid::now_v7(), 9)).await;
    eventually("the message arrives", || async {
        notes(&pool).await == ["9"]
    })
    .await;
    assert!(readiness.is_ready());
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
    broker.abort();
    bus.remove().await;
}

/// The payload of a cancel in a command envelope of the given type.
fn cancel_json(operation: OperationId, command_type: &str) -> serde_json::Value {
    serde_json::json!({
        "command_id": Uuid::now_v7(),
        "command_type": command_type,
        "issued_at": "2026-12-24T10:15:30Z",
        "producer": "ratatoskr-platform",
        "aggregate_id": operation.as_entity_ref(),
        "correlation_id": operation.as_entity_ref(),
        "tenant_id": "user:018f0000-0000-7000-8000-000000000005",
        "schema_version": 1,
        "payload": { "operation_id": operation }
    })
}

#[tokio::test]
async fn a_cancel_from_the_bus_cancels_the_running_operation() {
    let subject = "cmd.platform.operation.cancel_requested.v1";
    let bus = Bus::with_subject("runtime_test_cancel", subject.to_owned()).await;
    bus.provision(ACK_WAIT).await;
    let registry = CancelRegistry::new();
    let mut supervisor = supervisor(&Readiness::new());
    supervisor.spawn_consumer(
        bus.client.clone(),
        spec(&bus, ACK_WAIT),
        CancelListener::new(registry.clone()),
    );
    let id = OperationId::new_v7();
    let command = cancel_json(id, "platform.operation.cancel_requested.v1");
    let operation = registry.register(id);
    let other = registry.register(OperationId::new_v7());
    bus.publish(&command).await;
    tokio::time::timeout(Duration::from_secs(10), operation.token().cancelled())
        .await
        .unwrap();
    assert!(!other.token().is_cancelled());
    supervisor.drain(Duration::from_secs(5)).await.unwrap();

    let listener = CancelListener::new(registry);
    let payload_alone = command["payload"].to_string();
    let other_type = cancel_json(id, "content.capture.requested.v1").to_string();
    for refused in [payload_alone, other_type] {
        let disposition = listener.process(&Incoming::new(subject, refused)).await;
        assert_eq!(disposition, Disposition::Reject("not_a_cancel_command"));
    }
    bus.remove().await;
}
