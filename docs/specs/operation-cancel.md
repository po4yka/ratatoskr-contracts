# Operation cancel command

`platform.operation.cancel_requested.v1`, with which Platform asks the service that runs an operation to stop it. It travels in a
`CommandEnvelope` on `cmd.platform.operation.cancel_requested.v1`.

| Member | Value |
|---|---|
| `payload.operation_id` | The operation to stop, as a bare UUID. An unknown payload member is kept |
| `aggregate_id`, `correlation_id` | `operation:<uuid>` of the same operation |
| `tenant_id` | The owner of the operation, `user:<uuid>`. Always present |
| `issued_at` | When Platform recorded the request, on Platform's clock |
| `command_id` | A UUIDv7 of this command, also sent as the `Nats-Msg-Id` header |

The payload type does not see the envelope, so it does not compare the two spellings of the operation. A consumer uses
`payload.operation_id`.

Planned: Platform still writes this command with its older envelope, which has no `issued_at`, `producer`, `aggregate_id` or
`schema_version`. `CommandEnvelope` refuses that message.

## What a consumer can rely on

- One operation gets at most one command: for the first cancel while it is pending. A repeat and a cancel of a finished operation send
  nothing. Delivery is at least once.
- The command does not name the service that runs the operation. A consumer ignores an operation that it does not run.
- The operation becomes `cancelled` only when its service reports it with `platform.operation.reported.v1`. The cancel may
  arrive after the work has finished; then the reported result stands.

The registry declares Extractor, Knowledge, ChatGPT and Claude as consumers. None of them reads the command yet, and
the test of the [unwired audiences](unwired-audiences.md) lists them with that reason.

Tests: `crates/operation-contracts/tests/operation_cancel.rs`, `tools/contractsc/tests/live_message_types.rs`.
