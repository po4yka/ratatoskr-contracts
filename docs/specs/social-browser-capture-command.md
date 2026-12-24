# Social capture command

The command envelope, the command `social.capture.requested.v1` with which Platform asks a social service to capture a
post, and the outcome codes. The user chose the post in the browser extension or sent its link.

## Command envelope

- Every command between services uses it. It carries `command_id`, `command_type`, `issued_at`, `producer`,
  `aggregate_id`, `correlation_id`, optional `causation_id` and `tenant_id`, `schema_version`, an object `payload` and
  unknown additive members.
- A payload type belongs to exactly one command type. Reading a payload of another type fails with a typed mismatch
  error.
- An unknown major version of the envelope is refused. Unknown members of a supported one are kept.

## Registration

- Every published command payload is registered in `contracts.toml` in the `commands` family with its command type and
  payload type. Generation refuses an entry that differs from the `CommandPayload` implementation.
- The JSON Schema and the TypeScript declaration come from that type. The envelope has its own root schema.

## Capture command

- The payload carries `operation_id`, `idempotency_key`, the original public permalink, `captured_at`, and `provider`:
  `x`, `instagram` or `threads`. Owner and command id are in the envelope.
- The authority is `explicit_user_capture`. An unknown provider, acquisition or authority is refused.
- The acquisition says how the user sent the post. No other value belongs in this command, and the payload type does not
  check that: the social service does.

| `acquisition` | The user | `captured_at` |
|---|---|---|
| `browser_extension` | Captured the open post in the browser extension | By the clock of the extension |
| `sent_link` | Sent the link itself through the bot, the web client or the share menu of a phone, and Platform routed it by its address | When Platform accepted it, by its clock |

- The command does not say through which channel a sent link came.
- It never carries provider credentials, cookies, a browser session, page content, or saved or bookmark state of the
  provider.

## Outcome codes

`SocialCaptureOutcomeCode` is closed, and each member maps to the shared `ErrorCode`. An unknown spelling is refused.
Consumers use the code, never the message text.

| Code | Meaning |
|---|---|
| `social.source.unavailable` | Terminal: the source cannot be read |
| `social.source.deleted` | Terminal: the source was deleted |
| `social.linked_article.extraction_failed` | A warning, not terminal: a linked article failed |

A terminal code never comes with a preserved `social.post` result. The linked-article warning may, as a separate value.

Tests: `crates/social-contracts/tests/browser_capture_command.rs`,
`crates/social-contracts/tests/social_capture_outcomes.rs`, `crates/event-envelope/tests/command_serde.rs`,
`tools/contractsc/tests/metadata_commands.rs`.
