# GitHub sync command

`github.sync.requested.v1`, with which Platform's scheduler starts a synchronization in `ratatoskr-github`. It travels in a
`CommandEnvelope` on `cmd.github.sync.requested.v1`.

| Member | Value |
|---|---|
| `payload.mode` | `incremental` reads only the stars newer than the last known one. `full` reads the complete list, and only it can show that a star was removed |
| `tenant_id` | The user whose accounts are synchronized, `user:<uuid>`. Always present |
| `aggregate_id`, `correlation_id` | `operation:<uuid>` of the operation that Platform minted for this occurrence |
| `command_id` | The id of the schedule occurrence, also sent as the `Nats-Msg-Id` header |

- The command covers every connected GitHub account of the tenant. It cannot name one.
- `mode` is required and has no default. A payload without it, with another mode or with any other member is refused, also
  one with the `account` member of older schedule rows.
- Delivery is at least once.

Planned: Platform still writes this command with its older envelope, which `CommandEnvelope` refuses, and
`ratatoskr-github` does not read the subject. The test of the [unwired audiences](unwired-audiences.md) lists it with that
reason.

Tests: `crates/github-contracts/tests/sync_requested.rs`, `tools/contractsc/tests/live_message_types.rs`.
