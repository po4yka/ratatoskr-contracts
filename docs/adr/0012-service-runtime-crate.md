# ADR-0012: A service runtime crate in this repository

> Status: Accepted  
> Last reviewed: 2026-12-24

## Context

Every service that speaks to the bus has its own copy of the same machinery, or of a part of it: an outbox relay, an inbox, a consumer loop, a readiness flag and a shutdown. The copies differ, and some of the differences are defects:

- The consumer of Platform ends with `Ok` when its message stream ends, and counts a stream error as a malformed message without logging it (`ratatoskr-platform/crates/eventing/src/consumer.rs`).
- In sites, a consumer that is down does not change readiness. In notes and sites, a panic of the relay is noticed only at the shutdown.
- In notes, sites, vault and threads, a message that is larger than the bus accepts is tried again forever. In notes and sites it also blocks every later message.
- The capture consumer of Instagram asks again without a pause after a stream error.
- No service reads `platform.operation.cancel_requested.v1`.

The owner decided on 2026-12-24 that the machinery is written once (program "Close the product gaps" in `ratatoskr-workspace`).

`AGENTS.md` excluded storage adapters, shared state and general helpers from this repository.

## Drivers

1. A consumer that stops must be visible at once and must recover without a person.
2. The code works on `EventEnvelope`, `CommandEnvelope` and the payload of the cancel command. Cargo treats the envelope types of two revisions of this repository as different types.
3. A service with 30 lines of domain logic must not become a user of a framework.

## Options

- **A repository of its own.** Refused. It would pin one revision of this repository and each service another, so the envelope types would not unify until both pins move together, in every service.
- **A crate in Platform.** Refused. Every service would depend on the repository of one service.
- **A crate here.** Chosen. The services already pin this repository, so one pin covers both.
- **Copy the best variant into each service.** Refused. That is the present state.

## Decision

1. **The crate.** `crates/service-runtime` holds the outbox and its relay, the inbox, supervised consumers, a readiness handle and the cancel listener. `docs/specs/service-runtime.md` describes how it behaves.

2. **The boundary.** This crate, and no other, may hold a storage adapter and process state. It stays free of domain logic:
   - it knows no message type except the cancel command;
   - it reads no configuration and no environment variable, opens no connection and no listener, and holds no credential;
   - it names no service, no durable and no metric;
   - it applies no schema. It ships the text of two tables, and the service owns them.

   A contract crate never depends on it. A helper that only one service needs stays in that service.

3. **A stopped task restarts inside the process.** Telegram, notes and sites do that today. The other services exit and rely on systemd. An exit also ends the HTTP API and every other consumer, and says nothing about the reason in the readiness answer. A service that prefers the exit can still watch the readiness handle.

4. **Restart is not a substitute for the check of the durable.** A consumer compares the durable with its specification at every start, and never creates or changes one. Edge owns the topology.

5. **No public-API baseline.** `cargo contracts api-check` freezes wire crates. The API of this crate exposes types of `sqlx` and `async-nats`, and a service adapts to a change when it raises its pin.

## What the variants do, and who owns the difference

| Subject | Variants today | In the crate | In the service |
|---|---|---|---|
| Table names and columns | `outbox` or `outbox_events`; four names for the key; `payload` or `envelope`; `attempts` or `attempt_count` | One shape, in the schema of the service | Its own columns, constraints and the closed list of subjects |
| Claim | Lease (extractor, Platform); row lock during the publish (ChatGPT, Claude); no lock (the others) | Lease | Waiting for the relay before an erasure, see below |
| Order | Independent; strict (notes, sites); a failure ends the pass (X) | Independent or strict | |
| Backoff | First delay 1, 2 or 20 s up to 256 or 300 s; constant 60 s (Instagram); the whole pass (notes, sites) | First delay and cap are settings | |
| Dead letter | After 12 attempts (Platform); never (the others) | Never by default, a limit is a setting | |
| Too large a message | Undeliverable at once (extractor, GitHub, X, Instagram, ChatGPT, Claude); no check (notes, sites, vault, threads) | Undeliverable at once | A smaller message, where that is possible |
| Subject | `evt.` or `cmd.` and the type; `evt.ai-archive.<provider>.operation.reported.v1` | From the envelope, or given by the service | |
| Work in the relay tick | Domain dispatch (GitHub), wake signal (vault), flush before the acknowledgement (threads) | | All of it |
| Inbox key | Message (extractor, GitHub, Telegram, sites, X, Platform); consumer and message (Instagram, threads, Claude); source and derived id (vault); none (notes) | Consumer and message | Keys of the domain, such as the idempotency key of notes |
| Inbox content | Outcome in several vocabularies; the payload (GitHub, X) | `applied`, `skipped`, `rejected` | Finer outcomes and copies of a payload |
| Failed message | Redelivery after 2 s, 5 s or a growing delay; after the acknowledgement wait (extractor) | First delay and cap are settings | |
| Invalid message | Terminated; acknowledged (extractor, X reports); evidence row first (Telegram); a report first (X, Instagram, threads) | Terminated. The handler can commit rows with the rejection | The evidence row and the report |
| Work longer than the acknowledgement wait | Progress acknowledgements (Knowledge recap); redelivery (the others) | Progress acknowledgements | |
| Check of the durable | All fields, or the wait left out (X, Instagram and threads captures) | Filters, policy, wait and delivery limit | The names, as literals that the workspace harness reads |
| Stopped consumer | Restart after 1 or 30 s; exit; retry only before the first start (ChatGPT, Claude) | Restart from 1 s up to 30 s | |
| Lost connection | Exit at once (GitHub, vault); 5 s of grace (threads); left to the client | Noticed within 1 s, then as a stopped consumer | Opening the connection, with its nkey and inbox prefix. `connect_when_up` only repeats it |
| Relay health | 3 attempts or 300 s (extractor, GitHub, vault, X, Instagram); last pass (ChatGPT, Claude); none (notes, sites, threads) | 3 attempts, or a failure and 300 s, of the oldest message. Later messages that go out do not clear it | |
| Readiness route | `/ready` or `/health/ready`, with several bodies | The state | The route and the body |
| Shutdown | Token, watch channel, oneshot or abort; 5 to 25 s, or no limit | Token and a drain deadline | The order of HTTP and bus |
| Metrics | A prefix and labels for each service | Counts from `Outbox::stats` | Names and labels |

These stay in the service, because one or two services need them:

- **Stream erasure and the sequences of every copy** (ChatGPT, Claude). The table keeps the sequence of the last publish only. Their erasure also has to wait until the relay has let go of the row. They need both before they can replace their relay; the consumer, readiness and cancel parts are open to them now.
- **Resending until Knowledge acknowledges** (ChatGPT, Claude, X, Instagram, threads). The service resets `published_at` of the row, and the relay publishes it again.
- **The consumer without acknowledgement and the key-value deduplication** of the extractor.
- **The Bot API queue** of Telegram.
- **The second look at the durable every 30 seconds** of notes. A deleted durable stops the consumer. A changed one is noticed at the next restart.

## Consequences

- The tests of this repository need PostgreSQL and NATS. `compose.yaml` starts both, and the gate job of CI does too.
- A service that depends on a contract crate only does not build `sqlx` or `async-nats`.
- `sqlx`, `async-nats` and `tokio` follow the versions of the fleet. A service with another `sqlx` or `async-nats` minor version cannot pass its pool or client to the crate, so an upgrade goes through this repository first.
- A defect in this crate reaches every service that adopted it.

## Security / privacy

- The schema name is the only text that the crate writes into SQL. Its grammar allows `a-z`, `0-9` and `_`.
- The logs hold identities, subjects, fixed classes and the text of errors, and never a payload. A handler must keep private content out of its error text.
- The crate asks the bus only for its own durable, its next message and the acknowledgement, so the narrow permissions of the fleet stay as they are.

## Compatibility / migration

No service adopts the crate with this change, and no contract changes. A service that adopts it edits its schema in place. To roll back, a service returns to its former code; the crate leaves nothing on the bus.

## Validation

`crates/service-runtime/tests/` runs against a real PostgreSQL and a real NATS server.

## Follow-up

1. Each service adopts the crate in a changeset of its own.
2. Edge provisions one durable for each service that reads the cancel command.
