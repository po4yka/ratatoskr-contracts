//! The outbox and its relay against a real `PostgreSQL` and a real NATS server.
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

use ratatoskr_event_envelope::EventEnvelope;
use ratatoskr_service_runtime::{
    Backoff, ComponentState, NatsPublisher, Outbox, OutboxMessage, PublishError, Publisher,
    Readiness, Relay, RelayOrder, RelaySettings, Supervisor,
};
use sqlx::{AssertSqlSafe, PgPool, Row as _};
use support::{Bus, client_before_its_broker, database, eventually, message, proxy, schema, state};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

const SUBJECT: &str = "evt.some.thing.happened.v1";

/// Records what was published and refuses the numbers that a test names.
#[derive(Debug, Clone, Default)]
struct FakeBus {
    published: Arc<Mutex<Vec<u64>>>,
    refused: Arc<Mutex<Vec<u64>>>,
    hangs: bool,
}

impl FakeBus {
    fn published(&self) -> Vec<u64> {
        self.published.lock().unwrap().clone()
    }

    fn refuse(&self, numbers: &[u64]) {
        *self.refused.lock().unwrap() = numbers.to_vec();
    }
}

impl Publisher for FakeBus {
    async fn publish(&self, _: &str, _: &str, payload: Vec<u8>) -> Result<u64, PublishError> {
        if self.hangs {
            std::future::pending::<()>().await;
        }
        let body: serde_json::Value = serde_json::from_slice(&payload).unwrap();
        let number = body["number"].as_u64().unwrap();
        if self.refused.lock().unwrap().contains(&number) {
            return Err(PublishError::Unacknowledged("refused by the test".into()));
        }
        let mut published = self.published.lock().unwrap();
        published.push(number);
        Ok(published.len() as u64)
    }
}

fn relay<P: Publisher>(pool: &PgPool, publisher: P, settings: RelaySettings) -> Relay<P> {
    Relay::new(pool.clone(), Outbox::new(schema()), publisher, settings)
}

async fn enqueue(pool: &PgPool, messages: &[OutboxMessage]) {
    let mut connection = pool.acquire().await.unwrap();
    for message in messages {
        let outbox = Outbox::new(schema());
        assert!(outbox.enqueue(&mut connection, message).await.unwrap());
    }
}

async fn execute(pool: &PgPool, statement: &str) {
    sqlx::query(AssertSqlSafe(statement.to_owned()))
        .execute(pool)
        .await
        .unwrap();
}

fn running() -> CancellationToken {
    CancellationToken::new()
}

#[tokio::test]
async fn a_message_exists_only_when_the_transaction_commits() {
    let pool = database().await;
    let outbox = Outbox::new(schema());

    let mut transaction = pool.begin().await.unwrap();
    outbox
        .enqueue(&mut transaction, &message(SUBJECT, 1))
        .await
        .unwrap();
    transaction.rollback().await.unwrap();

    let mut connection = pool.acquire().await.unwrap();
    assert_eq!(outbox.stats(&mut connection).await.unwrap().pending, 0);

    let kept = message(SUBJECT, 2);
    assert!(outbox.enqueue(&mut connection, &kept).await.unwrap());
    assert!(!outbox.enqueue(&mut connection, &kept).await.unwrap());
    let stats = outbox.stats(&mut connection).await.unwrap();
    assert_eq!((stats.pending, stats.undeliverable), (1, 0));
    assert_eq!(stats.oldest_pending_seconds, Some(0));
}

#[tokio::test]
async fn an_envelope_travels_with_its_own_identity_and_subject() {
    let pool = database().await;
    let bus = Bus::create().await;
    let event_type = bus.subject.strip_prefix("evt.").unwrap();
    let envelope = EventEnvelope::from_json(
        serde_json::json!({
            "event_id": "018f0000-0000-7000-8000-000000000001",
            "event_type": event_type,
            "occurred_at": "2026-12-24T10:00:00Z",
            "producer": "ratatoskr-x",
            "aggregate_id": "document:018f0000-0000-7000-8000-000000000002",
            "correlation_id": "operation:018f0000-0000-7000-8000-000000000003",
            "schema_version": 1,
            "payload": {},
        })
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    enqueue(&pool, &[OutboxMessage::event(&envelope).unwrap()]).await;

    let relay = relay(
        &pool,
        NatsPublisher::new(bus.client.clone()),
        RelaySettings::default(),
    );
    assert_eq!(relay.pass(&running()).await.unwrap().published, 1);

    let mut stream = bus.context.get_stream(&bus.stream).await.unwrap();
    assert_eq!(stream.info().await.unwrap().state.messages, 1);
    let stored = stream.get_raw_message(1).await.unwrap();
    assert_eq!(EventEnvelope::from_json(&stored.payload).unwrap(), envelope);
    assert_eq!(
        stored.headers.get("Nats-Msg-Id").unwrap().as_str(),
        "018f0000-0000-7000-8000-000000000001"
    );
    let row = sqlx::query(
        "select stream_sequence, published_at is not null as done from some_service.outbox",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.get::<i64, _>("stream_sequence"), 1);
    assert!(row.get::<bool, _>("done"));
    bus.remove().await;
}

#[tokio::test]
async fn a_failed_message_waits_alone_and_is_never_given_up() {
    let pool = database().await;
    let bus = FakeBus::default();
    bus.refuse(&[1]);
    enqueue(&pool, &[message(SUBJECT, 1), message(SUBJECT, 2)]).await;
    let relay = relay(&pool, bus.clone(), RelaySettings::default());

    let report = relay.pass(&running()).await.unwrap();
    assert_eq!((report.published, report.failed), (1, 1));
    assert_eq!(bus.published(), [2]);

    // The message waits for its delay.
    assert_eq!(relay.pass(&running()).await.unwrap().failed, 0);

    // Even a long outage does not end the attempts.
    execute(
        &pool,
        "update some_service.outbox set attempt_count = 5000, next_attempt_at = now()
          where published_at is null",
    )
    .await;
    assert_eq!(relay.pass(&running()).await.unwrap().failed, 1);
    let row = sqlx::query(
        "select last_error, attempt_count,
                extract(epoch from next_attempt_at - clock_timestamp())::float8 as wait
           from some_service.outbox where published_at is null",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.get::<String, _>("last_error"), "publish_failed");
    assert_eq!(row.get::<i32, _>("attempt_count"), 5001);
    let wait = row.get::<f64, _>("wait");
    assert!(
        (290.0..=300.0).contains(&wait),
        "the delay is capped: {wait}"
    );

    bus.refuse(&[]);
    execute(
        &pool,
        "update some_service.outbox set next_attempt_at = now()",
    )
    .await;
    assert_eq!(relay.pass(&running()).await.unwrap().published, 1);
}

#[tokio::test]
async fn a_service_can_choose_an_attempt_limit() {
    let pool = database().await;
    let bus = FakeBus::default();
    bus.refuse(&[1]);
    enqueue(&pool, &[message(SUBJECT, 1)]).await;
    let relay = relay(
        &pool,
        bus,
        RelaySettings {
            max_attempts: Some(2),
            retry: Backoff::fixed(Duration::ZERO),
            ..RelaySettings::default()
        },
    );
    assert_eq!(relay.pass(&running()).await.unwrap().failed, 1);
    assert_eq!(relay.pass(&running()).await.unwrap().undeliverable, 1);
    let mut connection = pool.acquire().await.unwrap();
    let stats = Outbox::new(schema()).stats(&mut connection).await.unwrap();
    assert_eq!((stats.pending, stats.undeliverable), (0, 1));
}

#[tokio::test]
async fn a_message_that_is_too_large_is_undeliverable_at_once() {
    let pool = database().await;
    let bus = Bus::create().await;
    let id = uuid::Uuid::now_v7();
    let limit = bus.client.server_info().max_payload;
    let large = serde_json::json!({ "event_id": id, "text": "x".repeat(limit) });
    enqueue(
        &pool,
        &[
            OutboxMessage::new(id, bus.subject.clone(), large),
            message(&bus.subject, 2),
        ],
    )
    .await;
    let relay = relay(
        &pool,
        NatsPublisher::new(bus.client.clone()),
        RelaySettings::default(),
    );
    let report = relay.pass(&running()).await.unwrap();
    assert_eq!(
        (report.published, report.failed, report.undeliverable),
        (1, 0, 1)
    );
    bus.remove().await;
}

#[tokio::test]
async fn a_message_waits_for_the_first_connection() {
    let (pool, bus) = tokio::join!(database(), Bus::create());
    enqueue(&pool, &[message(&bus.subject, 1)]).await;
    let (client, address) = client_before_its_broker().await;
    let relay = relay(
        &pool,
        NatsPublisher::new(client),
        RelaySettings {
            retry: Backoff::fixed(Duration::ZERO),
            ..RelaySettings::default()
        },
    );
    let report = relay.pass(&running()).await.unwrap();
    assert_eq!((report.failed, report.undeliverable), (1, 0));

    let broker = tokio::spawn(proxy(TcpListener::bind(address).await.unwrap()));
    eventually("the message is published", || async {
        relay.pass(&running()).await.unwrap().published == 1
    })
    .await;
    broker.abort();
    bus.remove().await;
}

#[tokio::test]
async fn strict_order_keeps_later_messages_waiting() {
    let pool = database().await;
    let bus = FakeBus::default();
    bus.refuse(&[2]);
    let messages: Vec<_> = (1..=4).map(|number| message(SUBJECT, number)).collect();
    enqueue(&pool, &messages).await;
    let settings = RelaySettings {
        order: RelayOrder::Strict,
        ..RelaySettings::default()
    };
    let first = relay(&pool, bus.clone(), settings);

    let report = first.pass(&running()).await.unwrap();
    assert_eq!((report.published, report.failed), (1, 1));
    bus.refuse(&[]);
    // Message 2 waits for its delay, so 3 and 4 wait too, also for another process.
    let second = relay(&pool, bus.clone(), settings);
    assert_eq!(second.pass(&running()).await.unwrap().published, 0);
    assert_eq!(bus.published(), [1]);

    execute(
        &pool,
        "update some_service.outbox set next_attempt_at = now()",
    )
    .await;
    assert_eq!(first.pass(&running()).await.unwrap().published, 3);
    assert_eq!(bus.published(), [1, 2, 3, 4]);
}

#[tokio::test]
async fn two_relays_do_not_publish_one_message_twice() {
    let pool = database().await;
    let bus = FakeBus::default();
    let messages: Vec<_> = (0..40).map(|number| message(SUBJECT, number)).collect();
    enqueue(&pool, &messages).await;
    for order in [RelayOrder::Independent, RelayOrder::Strict] {
        execute(
            &pool,
            "update some_service.outbox set published_at = null, stream_sequence = null",
        )
        .await;
        bus.published.lock().unwrap().clear();
        let settings = RelaySettings {
            order,
            batch: 5,
            ..RelaySettings::default()
        };
        let work = |relay: Relay<FakeBus>, bus: FakeBus| async move {
            while bus.published().len() < 40 {
                relay.pass(&running()).await.unwrap();
            }
        };
        tokio::join!(
            work(relay(&pool, bus.clone(), settings), bus.clone()),
            work(relay(&pool, bus.clone(), settings), bus.clone()),
        );
        let mut published = bus.published();
        if order == RelayOrder::Independent {
            published.sort_unstable();
        }
        assert_eq!(published, (0..40).collect::<Vec<u64>>(), "{order:?}");
    }
}

#[tokio::test]
async fn a_message_of_a_dead_relay_returns_when_its_lease_ends() {
    let pool = database().await;
    let bus = FakeBus::default();
    enqueue(&pool, &[message(SUBJECT, 1)]).await;
    execute(
        &pool,
        "update some_service.outbox set claimed_by = gen_random_uuid(),
                claimed_until = now() + interval '1 minute'",
    )
    .await;
    let relay = relay(&pool, bus, RelaySettings::default());
    assert_eq!(relay.pass(&running()).await.unwrap().published, 0);
    execute(
        &pool,
        "update some_service.outbox set claimed_until = now()",
    )
    .await;
    assert_eq!(relay.pass(&running()).await.unwrap().published, 1);
}

#[tokio::test]
async fn a_publisher_that_hangs_ends_with_the_lease_and_not_after_it() {
    let pool = database().await;
    enqueue(&pool, &[message(SUBJECT, 1), message(SUBJECT, 2)]).await;
    let bus = FakeBus {
        hangs: true,
        ..FakeBus::default()
    };
    // The publish ends at half of the lease. The other half is for the database, which is slow on a
    // busy server.
    let lease = Duration::from_secs(4);
    let settings = RelaySettings {
        lease,
        ..RelaySettings::default()
    };
    let started = tokio::time::Instant::now();
    let report = relay(&pool, bus, settings).pass(&running()).await.unwrap();
    assert!(started.elapsed() < lease);
    assert_eq!(report.failed, 1);
    let free: i64 =
        sqlx::query_scalar("select count(*) from some_service.outbox where claimed_by is null")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(free, 2, "the message that was not tried is given back");
}

#[tokio::test]
async fn a_shutdown_gives_the_untried_messages_back() {
    let pool = database().await;
    let bus = FakeBus::default();
    enqueue(&pool, &[message(SUBJECT, 1)]).await;
    let shutdown = running();
    shutdown.cancel();
    let relay = relay(&pool, bus.clone(), RelaySettings::default());
    relay.pass(&shutdown).await.unwrap();
    assert_eq!(bus.published(), [0_u64; 0]);
    assert_eq!(relay.pass(&running()).await.unwrap().published, 1);
}

#[tokio::test]
async fn the_relay_is_not_ready_while_its_oldest_message_is_stuck() {
    let pool = database().await;
    let bus = FakeBus::default();
    bus.refuse(&[1]);
    enqueue(&pool, &[message(SUBJECT, 1)]).await;
    let readiness = Readiness::new();
    let mut supervisor = Supervisor::new(readiness.clone(), running());
    supervisor.spawn_relay(relay(
        &pool,
        bus.clone(),
        RelaySettings {
            poll: Duration::from_millis(10),
            retry: Backoff::fixed(Duration::from_millis(50)),
            ..RelaySettings::default()
        },
    ));
    eventually("the relay withdraws readiness", || async {
        state(&readiness) == ComponentState::Down("publish_failed")
    })
    .await;
    let attempts: i32 = sqlx::query_scalar("select attempt_count from some_service.outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(attempts >= 3, "one failure is not enough: {attempts}");

    // It stays down between two attempts, also while other messages go out.
    enqueue(&pool, &[message(SUBJECT, 2)]).await;
    eventually("the other message is published", || async {
        bus.published() == [2]
    })
    .await;
    for _ in 0..20 {
        assert!(!readiness.is_ready());
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    bus.refuse(&[]);
    eventually("the relay is ready again", || async {
        readiness.is_ready()
    })
    .await;
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
    assert!(!readiness.is_ready(), "a stopped service is not ready");
}

#[tokio::test]
async fn an_old_message_withdraws_readiness_after_its_first_failure() {
    let pool = database().await;
    let bus = FakeBus::default();
    bus.refuse(&[1]);
    enqueue(&pool, &[message(SUBJECT, 1)]).await;
    let age = "update some_service.outbox set enqueued_at = now() - interval '301 seconds'";
    execute(&pool, age).await;
    let readiness = Readiness::new();
    let mut supervisor = Supervisor::new(readiness.clone(), running());
    supervisor.spawn_relay(relay(&pool, bus, RelaySettings::default()));
    eventually("the relay withdraws readiness", || async {
        state(&readiness) == ComponentState::Down("publish_failed")
    })
    .await;
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
}

#[tokio::test]
async fn old_published_messages_can_be_deleted() {
    let pool = database().await;
    enqueue(
        &pool,
        &[
            message(SUBJECT, 1),
            message(SUBJECT, 2),
            message(SUBJECT, 3),
        ],
    )
    .await;
    execute(
        &pool,
        "update some_service.outbox set published_at = now() - position * interval '1 hour'
          where position < 3",
    )
    .await;
    let mut connection = pool.acquire().await.unwrap();
    let deleted = Outbox::new(schema())
        .delete_published(&mut connection, Duration::from_mins(90), 10)
        .await
        .unwrap();
    assert_eq!(deleted, 1);
}
