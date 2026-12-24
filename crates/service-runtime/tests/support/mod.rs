//! A disposable database and a disposable stream for each test.

use std::net::SocketAddr;
use std::time::Duration;

use async_nats::jetstream::{self, consumer::AckPolicy, consumer::pull};
use ratatoskr_service_runtime::{ComponentState, OutboxMessage, Readiness, SchemaName};
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use sqlx::{AssertSqlSafe, Executor as _};
use tokio::net::{TcpListener, TcpStream};
use uuid::Uuid;

/// The defaults match `compose.yaml`.
fn setting(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

pub(crate) fn schema() -> SchemaName {
    SchemaName::parse("some_service").unwrap()
}

/// A new database that holds only the tables of the crate.
pub(crate) async fn database() -> PgPool {
    let admin = setting(
        "RUNTIME_TEST_DATABASE_URL",
        "postgres://contracts:contracts@127.0.0.1:5439/contracts",
    );
    let name = format!("runtime_test_{}", Uuid::now_v7().simple());
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&admin)
        .await
        .expect("the test database must be running (RUNTIME_TEST_DATABASE_URL)");
    pool.execute(AssertSqlSafe(format!("create database {name}")))
        .await
        .unwrap();
    pool.close().await;

    let options = admin.parse::<PgConnectOptions>().unwrap().database(&name);
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .unwrap();
    pool.execute(AssertSqlSafe(format!(
        "create schema {}; {} create table some_service.notes (body text not null);",
        schema(),
        schema().table_definitions()
    )))
    .await
    .unwrap();
    pool
}

pub(crate) fn nats_url() -> String {
    setting("RUNTIME_TEST_NATS_URL", "nats://127.0.0.1:4229")
}

/// Forwards one TCP port to the broker until it is aborted, like a broker that goes away.
pub(crate) async fn proxy(listener: TcpListener) {
    let target = nats_url().replace("nats://", "");
    let mut connections = tokio::task::JoinSet::new();
    while let Ok((mut inbound, _)) = listener.accept().await {
        let mut outbound = TcpStream::connect(&target).await.unwrap();
        connections.spawn(async move {
            let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
        });
    }
}

/// A free port on which nothing listens. A test starts the broker there later with [`proxy`].
pub(crate) async fn closed_port() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap()
}

/// A client that retries its first connection, and the port of its broker.
pub(crate) async fn client_before_its_broker() -> (async_nats::Client, SocketAddr) {
    let address = closed_port().await;
    let client = async_nats::ConnectOptions::new()
        .retry_on_initial_connect()
        .connect(address.to_string())
        .await
        .unwrap();
    (client, address)
}

/// A stream of its own subjects, so that tests can share one broker.
pub(crate) struct Bus {
    pub(crate) client: async_nats::Client,
    pub(crate) context: jetstream::Context,
    pub(crate) stream: String,
    pub(crate) subject: String,
}

pub(crate) const DURABLE: &str = "worker";
pub(crate) const ACK_WAIT: Duration = Duration::from_secs(30);

impl Bus {
    pub(crate) async fn create() -> Self {
        // An event type segment has at most 32 characters.
        let mut id = Uuid::now_v7().simple().to_string();
        let token = format!("t{}", id.split_off(8));
        Self::with_subject(&token, format!("evt.{token}.thing.happened.v1")).await
    }

    pub(crate) async fn with_subject(stream: &str, subject: String) -> Self {
        let client = async_nats::connect(nats_url())
            .await
            .expect("the test broker must be running (RUNTIME_TEST_NATS_URL)");
        let context = jetstream::new(client.clone());
        let _ = context.delete_stream(stream).await;
        context
            .create_stream(jetstream::stream::Config {
                name: stream.to_owned(),
                subjects: vec![subject.clone()],
                ..Default::default()
            })
            .await
            .unwrap();
        Self {
            client,
            context,
            stream: stream.to_owned(),
            subject,
        }
    }

    /// Does what Edge does: creates the durable.
    pub(crate) async fn provision(&self, ack_wait: Duration) {
        self.context
            .create_consumer_on_stream(
                pull::Config {
                    durable_name: Some(DURABLE.to_owned()),
                    filter_subject: self.subject.clone(),
                    ack_policy: AckPolicy::Explicit,
                    ack_wait,
                    ..Default::default()
                },
                &self.stream,
            )
            .await
            .unwrap();
    }

    pub(crate) async fn publish(&self, payload: &serde_json::Value) {
        self.context
            .publish(self.subject.clone(), payload.to_string().into())
            .await
            .unwrap()
            .await
            .unwrap();
    }

    /// Messages that were delivered and not acknowledged, and messages that wait.
    pub(crate) async fn outstanding(&self) -> (usize, u64) {
        let info = self
            .context
            .get_consumer_from_stream::<pull::Config, _, _>(DURABLE, &self.stream)
            .await
            .unwrap();
        let info = info.cached_info();
        (info.num_ack_pending, info.num_pending)
    }

    pub(crate) async fn remove(self) {
        self.context.delete_stream(&self.stream).await.unwrap();
    }
}

/// A message on `subject` with a number in its body.
pub(crate) fn message(subject: &str, number: u64) -> OutboxMessage {
    let id = Uuid::now_v7();
    OutboxMessage::new(id, subject, event_json(id, number))
}

pub(crate) fn event_json(id: Uuid, number: u64) -> serde_json::Value {
    serde_json::json!({ "event_id": id, "number": number })
}

/// Waits until `condition` holds and fails after 20 seconds.
pub(crate) async fn eventually<F, R>(what: &str, mut condition: F)
where
    F: FnMut() -> R,
    R: Future<Output = bool>,
{
    let end = tokio::time::Instant::now() + Duration::from_secs(20);
    while !condition().await {
        assert!(tokio::time::Instant::now() < end, "never happened: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The state of the only component.
pub(crate) fn state(readiness: &Readiness) -> ComponentState {
    readiness.components()[0].1
}

/// Collects the log lines of one test.
#[derive(Debug, Clone, Default)]
pub(crate) struct Log(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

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
    pub(crate) fn start(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_writer(move || writer.clone())
                .finish(),
        )
    }

    pub(crate) fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}
