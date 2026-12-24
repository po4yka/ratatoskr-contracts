# Operation cancel command

`platform.operation.cancel_requested.v1`, with which Platform asks the service that runs an operation to stop it. The type
`PlatformOperationCancelRequested` describes the whole message on `cmd.platform.operation.cancel_requested.v1`, as
`POST /v1/operations/{operation_id}/cancel` of Platform publishes it.

## The message is not a `CommandEnvelope`

Platform writes it with its own older envelope. It has no `issued_at`, `producer`, `aggregate_id` or `schema_version`, so
decoding it as a `CommandEnvelope` fails.

| Member | Value |
|---|---|
| `command_id` | A UUIDv7 of this command. The `Nats-Msg-Id` header carries another UUIDv7, the one of the outbox message |
| `command_type` | `platform.operation.cancel_requested.v1` |
| `requested_at` | When Platform recorded the request, on Platform's clock |
| `operation_id` | The operation to stop, as a bare UUID |
| `tenant_id` | The owner of the operation, `user:<uuid>` |
| `correlation_id` | The correlation of the original acceptance |
| `idempotency_key` | Equal to `operation_id` |
| `payload.requested_at` | The same instant as `requested_at` |

- Every member is required. An unknown member is kept.
- Decoding refuses another command type (`CancelCommandType`) and a key that differs from the operation
  (`CancelIdempotencyKey`). It does not compare the two instants.

## What a consumer can rely on

- One pending operation gets at most one message. Delivery is at least once.
- The message does not name the service that runs the operation. A consumer ignores an operation that it does not run.
- The operation becomes `cancelled` only when its service reports it with `platform.operation.reported.v1`. The cancel may
  arrive after the work has finished; then the reported result stands.

The registry declares Extractor, Knowledge, ChatGPT and Claude as consumers. None of them reads the command yet, and
the test of the [unwired audiences](unwired-audiences.md) lists them with that reason.

Tests: `crates/operation-contracts/tests/operation_cancel.rs`, `tools/contractsc/tests/live_message_types.rs`.
