# Service runtime

The crate `ratatoskr-service-runtime` moves messages between the database of a service and the bus, and keeps the tasks that do so
alive. It knows nothing about what a message means. [ADR-0012](../adr/0012-service-runtime-crate.md) has the reasons, the boundary
and the comparison of the services.

## Outbox

- `Outbox::enqueue` writes a message in the transaction of the caller. A second message with the same identity changes nothing.
- `OutboxMessage::event` and `OutboxMessage::command` take the identity and the subject from the envelope. `OutboxMessage::new` takes both
  from the caller.
- The identity goes out as the `Nats-Msg-Id` header. `published_at` and `stream_sequence` are set after the acknowledgement of JetStream.

## Relay

- A pass takes up to 50 due messages for a lease of 30 seconds and publishes them in the order of their insertion. It stops starting
  publishes after half of the lease, and gives the rest back. Several relays can share one table.
- A failed message waits 2 seconds, then twice as long after each failure, up to 300 seconds. It is never given up, unless the service sets
  `max_attempts`. `last_error` holds the class `publish_failed`.
- With `RelayOrder::Independent`, later messages are still published. With `RelayOrder::Strict`, they wait. The strict order is the order of
  the inserts: a transaction that inserts first and commits last can be overtaken.
- `RelaySettings::strict` sets the strict order and stops the delay at 30 seconds, because the whole queue waits. The independent order keeps
  300 seconds: a message that the bus does not answer takes up to 5 seconds of a pass, so frequent retries of a few would hold up the others.
- Before the first connection to the bus, each attempt fails at once and the message stays pending. No message is judged by its size, because
  only the broker knows its limit. These attempts count for the delay, for readiness and for `max_attempts`.
- A message larger than `max_payload` minus 1 KiB is undeliverable at once, with the class `payload_too_large`. It does not block the
  strict order.
- An undeliverable message is lost work that only a person can repair. The relay logs it as an error when it gives it up, and a failed attempt
  as a warning. Readiness does not change, because a restart repairs nothing.
- Each service exports the count of undeliverable messages from `Outbox::stats` as a metric. The crate names no metric.
- Delivery is at least once. If the process dies between the acknowledgement and the update, the message goes out again, and JetStream drops
  it only within its duplicate window.
- The relay deletes the rows that it published more than 7 days ago, at its start and then once an hour. It deletes up to 100 rows after a pass,
  and goes on after the next pass while old rows are left. Pending and undeliverable rows stay. A failed deletion is a warning, is tried again
  after an hour, and changes neither readiness nor the publishing.
- 7 days are the time for which the streams keep a message. A service that derives the identity of a message from the message that caused it
  needs the row for that long: it stops a redelivery of the cause from publishing again. After that, the same identity is queued as a new message.
- `RelaySettings::keep_published` changes the time. `None` keeps every row. A service that sends published rows again until it gets an answer, or
  whose tables refer to outbox rows, sets `None` and calls `Outbox::delete_published` for the rows that it no longer needs.

## Inbox

- `InboxProcessor` records `(consumer, message identity)` in the transaction of the handler. A duplicate does not reach the handler.
- The identity is the `event_id` or `command_id` of the payload. A message without one is rejected.
- A handler returns `Applied`, `Skipped` or `Rejected`, and all three commit. After `Rejected` the bus stops the delivery. An error rolls
  back, and the bus delivers the message again.
- A panic also rolls back, but the bus gets no answer. The consumer restarts, and the message returns after its acknowledgement wait. Only
  a delivery limit of the durable ends this. A handler must return `Rejected` for a message that it can never process.
- `Handler::settled` runs after the commit or the rollback, for an effect outside the database. It does not run after a panic or for a
  duplicate, and it cannot fail. An effect that must succeed goes into a `Processor` of the service that wraps an `InboxProcessor`: it calls
  the inner one, performs the effect after `Done`, and returns `Retry` when the effect fails. The effect also runs for a duplicate, so it
  must be safe to repeat.
- A handler holds its transaction open. A service that does slow work first, such as an HTTP request, implements `Processor` itself, does the
  work, and then opens the transaction and calls `Inbox::record` in it.
- `InboxProcessor` deletes the rows of every consumer that are older than 8 days, one day more than the streams keep a message. It
  does so after its first message and then after the first message of each hour, up to 1000 rows at a time, and goes on after the next message while old rows are left.
  A failed deletion is a warning. A message that is published again with the same identity after that time is applied again.
- A service that has only processors of its own calls `inbox.clean_up(&pool).await` in them, after the transaction and on one `Inbox` that it
  keeps. The call returns at once when no deletion is due, and it cannot fail.
- No table of the service may refer to an inbox row, because the reference would stop the deletion.

## Consumers

- A consumer finds the durable by its name and compares the filters, the explicit acknowledgement, the wait and the delivery limit. It
  never creates or changes a durable.
- It asks for one message at a time and processes it to the end. While it works, it reports progress every third of the wait.
- A message that is in process for more than 10 minutes makes the component `message_overdue` until it ends. It is not interrupted.
- `Retry` asks for the message again after 2 seconds, or after the delay that the service sets.

## First connection

- `connect_when_up` is for a service that also serves while the bus is down. It calls the connect function of the service until it succeeds,
  and waits 1 second after the first failure, then twice as long each time, up to 30 seconds. It returns nothing when the shutdown comes first.
- The crate opens no connection itself. The function of the service sets the nkey, the inbox prefix and the timeout, and runs again for each
  attempt, so it can read a changed seed.
- The component is `disconnected` until the first connection, and ready from then on. It does not follow the connection later.
- With this helper a service does not need `retry_on_initial_connect` of `async-nats`.

## Supervision and readiness

- A task that returns, fails or panics is logged at once as an error with its cause. Its component is `restarting`, and it starts again after
  1 second, then after twice as long each time, up to 30 seconds. An attempt that lasted longer than 30 seconds resets the delay.
- A consumer also stops when the bus ends the delivery, when two heartbeats of the bus are missing, or when the connection is lost, which
  it checks every second. It does not check while a message is in process, so a lost connection then withdraws readiness only after the
  message ends or is overdue.
- `Readiness::is_ready` is true only when at least one component is registered and all are ready. A component starts as `starting` and ends
  as `stopped`.
- A consumer that starts before the first connection to the bus is not ready. It becomes ready when it has found its durable.
- The relay is ready after its first pass, also without a connection to the bus when no message waits. It is `publish_failed` while the
  oldest pending message has 3 failed attempts, or has failed and is older than 300 seconds. Later messages that go out do not make it ready.
- `Supervisor::drain` cancels the token and waits. A relay finishes the publish in flight and a consumer finishes its message and its
  acknowledgement. A task that is still running at the deadline is aborted, and `drain` returns an error with the number of such tasks.

## Cancellation

- `CancelRegistry::register` gives a token for an operation and forgets the operation when the returned value is dropped.
- `CancelListener` reads the [cancel command](operation-cancel.md) and cancels the token. A cancel of an operation that does not run is
  acknowledged and remembered, because it can overtake the command that starts the work. The registry keeps the latest 1024 of them.
- The registry is in memory. A service that queues accepted operations in its database must record the cancel there itself, with a handler of its own.
- One durable gives a cancel to one process. A service that runs in several processes needs a durable for each.
- The token only asks. The service stops the work, and reports `cancelled` with `platform.operation.reported.v1`.

## How a service adopts it

1. Add the crate at the same revision as the other contract crates. The versions of `sqlx`, `async-nats` and `tokio` must match the ones in
   `Cargo.toml` of this repository.
2. Copy `crates/service-runtime/sql/messaging.sql` into `schema.sql`, with the schema name in place of `{schema}`. Add a check that lists the
   subjects of the service. An added column must accept null or have a default.
3. Queue messages with `Outbox::enqueue` in the transaction that changes the state.
4. Open the NATS connection as today, with the nkey and the inbox prefix, or inside `connect_when_up`. Then start the tasks:

   ```rust
   let readiness = Readiness::new();
   let shutdown = CancellationToken::new();
   let mut tasks = Supervisor::new(readiness.clone(), shutdown.clone());

   let outbox = Outbox::new(schema.clone());
   let publisher = NatsPublisher::new(client.clone());
   tasks.spawn_relay(Relay::new(pool.clone(), outbox, publisher, RelaySettings::default()));

   let durable = "ratatoskr_sites_approvals";
   let spec = ConsumerSpec::new(
       "ratatoskr_events",
       durable,
       ["evt.platform.site_approval.changed.v1"],
       Duration::from_secs(30),
   );
   let approvals = InboxProcessor::new(pool, Inbox::new(schema), durable, ApprovalHandler);
   tasks.spawn_consumer(client, spec, approvals);
   ```

5. Answer the readiness route from `readiness.is_ready()` and `readiness.components()`.
6. At the shutdown, stop the HTTP server first and then call `tasks.drain(limit)`. Exit with an error when it fails.
7. To read cancels, ask for a durable in Platform's table, with the filter `cmd.platform.operation.cancel_requested.v1` and the permissions
   of its owner. Then spawn a `CancelListener` on it.

The binary of the service chooses the TLS and nkey features of `sqlx` and `async-nats`.

Tests: `crates/service-runtime/tests/outbox.rs`, `consumer.rs`, `connect.rs`, `units.rs`, `cleanup.rs` and `logging.rs`.
