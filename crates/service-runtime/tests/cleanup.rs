//! The relay and the inbox processor delete their old rows without a call of the service.
//!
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
    BoxError, ConsumerSpec, Handler, Inbox, InboxProcessor, Incoming, Outbox, Outcome,
    PublishError, Publisher, Readiness, Relay, RelaySettings, Supervisor,
};
use sqlx::{AssertSqlSafe, PgPool, PgTransaction};
use support::{ACK_WAIT, Bus, DURABLE, database, event_json, eventually, message, schema};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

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

async fn execute(pool: &PgPool, statement: &str) {
    sqlx::query(AssertSqlSafe(statement.to_owned()))
        .execute(pool)
        .await
        .unwrap();
}

async fn count(pool: &PgPool, table_and_filter: &str) -> i64 {
    let statement = format!("select count(*) from some_service.{table_and_filter}");
    sqlx::query_scalar(AssertSqlSafe(statement))
        .fetch_one(pool)
        .await
        .unwrap()
}

/// `count` messages that got the state of `column` a little more than `days` days ago.
async fn insert_outbox(pool: &PgPool, count: u32, column: &str, days: u32) {
    execute(
        pool,
        &format!(
            "insert into some_service.outbox (message_id, subject, payload, {column})
             select gen_random_uuid(), 'evt.some.thing.happened.v1', '{{}}',
                    now() - interval '{days} days 1 minute'
               from generate_series(1, {count})"
        ),
    )
    .await;
}

async fn insert_inbox(pool: &PgPool, count: u32, days: u32) {
    execute(
        pool,
        &format!(
            "insert into some_service.inbox (consumer, message_id, subject, outcome, consumed_at)
             select 'other', gen_random_uuid(), 'evt.some.thing.happened.v1', 'applied',
                    now() - interval '{days} days 1 minute'
               from generate_series(1, {count})"
        ),
    )
    .await;
}

fn start(pool: &PgPool, readiness: &Readiness, settings: RelaySettings) -> Supervisor {
    let mut supervisor = Supervisor::new(readiness.clone(), CancellationToken::new());
    let settings = RelaySettings {
        poll: Duration::from_millis(10),
        ..settings
    };
    let outbox = Outbox::new(schema());
    supervisor.spawn_relay(Relay::new(pool.clone(), outbox, Accepting, settings));
    supervisor
}

#[tokio::test]
async fn a_relay_deletes_what_it_published_more_than_seven_days_ago() {
    let pool = database().await;
    insert_outbox(&pool, 250, "published_at", 7).await;
    insert_outbox(&pool, 3, "published_at", 6).await;
    insert_outbox(&pool, 2, "undeliverable_at", 30).await;

    let supervisor = start(&pool, &Readiness::new(), RelaySettings::default());
    eventually("the old rows are gone", || async {
        count(&pool, "outbox").await == 5
    })
    .await;
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
    assert_eq!(
        count(&pool, "outbox where published_at is not null").await,
        3
    );
    assert_eq!(
        count(&pool, "outbox where undeliverable_at is not null").await,
        2
    );
}

#[tokio::test]
async fn a_relay_keeps_every_row_when_the_service_says_so() {
    let pool = database().await;
    insert_outbox(&pool, 1, "published_at", 30).await;
    let settings = RelaySettings {
        keep_published: None,
        ..RelaySettings::default()
    };
    let supervisor = start(&pool, &Readiness::new(), settings);
    // The relay deletes after each pass, so the second message shows that a turn went by.
    for published in [2, 3] {
        let mut connection = pool.acquire().await.unwrap();
        Outbox::new(schema())
            .enqueue(&mut connection, &message("evt.some.thing.happened.v1", 1))
            .await
            .unwrap();
        eventually("the message is published", || async {
            count(&pool, "outbox where published_at is not null").await == published
        })
        .await;
    }
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
}

/// Does nothing with a message.
#[derive(Debug)]
struct Skipping;

impl Handler for Skipping {
    fn handle(
        &self,
        _: &mut PgTransaction<'_>,
        _: &Incoming,
    ) -> impl Future<Output = Result<Outcome, BoxError>> + Send {
        std::future::ready(Ok(Outcome::Skipped))
    }
}

/// Sends one message and waits until the consumer has settled it.
async fn deliver(bus: &Bus) {
    bus.publish(&event_json(Uuid::now_v7(), 1)).await;
    eventually("the message is settled", || async {
        bus.outstanding().await == (0, 0)
    })
    .await;
}

#[tokio::test]
async fn an_inbox_processor_deletes_what_was_consumed_more_than_eight_days_ago() {
    let (pool, bus) = tokio::join!(database(), Bus::create());
    bus.provision(ACK_WAIT).await;
    insert_inbox(&pool, 2500, 8).await;
    insert_inbox(&pool, 4, 7).await;

    let mut supervisor = Supervisor::new(Readiness::new(), CancellationToken::new());
    supervisor.spawn_consumer(
        bus.client.clone(),
        ConsumerSpec::new(&bus.stream, DURABLE, [&bus.subject], ACK_WAIT),
        InboxProcessor::new(pool.clone(), Inbox::new(schema()), DURABLE, Skipping),
    );
    for _ in 0..3 {
        deliver(&bus).await;
    }
    // The three messages stay, and so do the rows of messages that a stream may still hold.
    assert_eq!(count(&pool, "inbox").await, 3 + 4);

    // Every old row is gone, so the next deletion is an hour away.
    insert_inbox(&pool, 1, 9).await;
    deliver(&bus).await;
    assert_eq!(count(&pool, "inbox").await, 4 + 4 + 1);
    supervisor.drain(Duration::from_secs(5)).await.unwrap();
    bus.remove().await;
}
