# Channel digest contracts

The messages with which Platform, `ratatoskr-channel-digests` and `ratatoskr-knowledge` manage subscriptions to
public channels and produce grounded recaps.

## Values

- Subscription, run and result each have their own UUID type. A provider numeric id, a Telegram user or chat id, a
  database sequence id, a raw URL or a session value never stands in for one.
- `ChannelUsername` is 5 to 32 lowercase ASCII letters, digits or underscores and starts with a letter.
  `Example_Channel` is refused, not normalized.
- `DigestWindow` has RFC 3339 UTC instants with `start_at` before the exclusive `end_at`, at most seven days apart.
- `OutputLanguage` is `ru` or `en`.
- Decoding applies the same rules as the constructors, and the schema states those that it can express.
- The producer leaves the extension map empty: `validate_for_publish` refuses an authored extension, such as a
  `posts`, `text`, model or provider member.

## Messages

| Type | From | To |
|---|---|---|
| `channel_digest.subscription.set_requested.v1` | Platform | Digest service |
| `channel_digest.run.requested.v1` | Platform | Digest service |
| `channel_digest.schedule.occurrence_requested.v1` | Platform | Digest service |
| `knowledge.channel_digest_recap.requested.v1` | Digest service | Knowledge |
| `knowledge.channel_digest_recap.completed.v1` | Knowledge | Digest service |
| `knowledge.channel_digest_recap.failed.v1` | Knowledge | Digest service |

## Setting a subscription

- Carries `operation_id`, the authenticated `owner`, `idempotency_key`, `channel_username` and `desired_state`,
  `active` or `inactive`. The envelope names the Platform operation as correlation and aggregate.
- It never carries a Telegram chat or user id, an MTProto session, an invite hash, a provider credential, a
  display title, post content or a claimed current state.
- The same key with the same owner, operation, username and state is one mutation, even under another command id.
  The same key with a different owner, username or state is a conflict, not a replay.

## Requesting a run

- Carries `operation_id`, `owner`, `digest_run_id`, `idempotency_key`, `window`, `output_language` and `trigger`.
- The trigger is `on_demand` with `accepted_at`, or `scheduled` with schedule reference, occurrence reference and
  `due_at`. That instant equals the end of the window; otherwise decoding fails.
- It never carries a model or provider choice, a prompt, a source body, a tenant selector, an MTProto credential,
  a Telegram destination or a claimed result.
- An exact replay keeps run, operation, trigger, window and language.

## Schedule occurrence

- Carries only the schedule reference, the occurrence reference, `previous_due_at` and `due_at`. The previous
  instant is earlier, by at most seven days.
- It has no owner, owner window, language or model choice, provider state, post content or Telegram destination.
  The digest service uses the occurrence as its replay key and computes each owner's window from its own
  subscriptions.

## Requesting a recap

- Carries `operation_id`, `owner`, `digest_run_id`, `window`, `output_language`, `source_count` (1 to 100),
  `channel_count` (1 to 20, never above `source_count`), an owner-scoped `manifest_ref`, the manifest's SHA-256,
  and the fixed analysis family and contract of the channel recap.
- It never carries channel or post bodies, usernames, display titles, public links, provider ids, MTProto or Bot
  API credentials, prompts, a model choice or raw errors.
- Manifest reference and digest are stable for a replay. A change of either under the same run is a conflict.

## Completion

- Carries `owner`, `operation_id`, `digest_run_id`, the manifest digest, an analysis reference, a result reference,
  the SHA-256 of the result, `completed_at` and coverage.
- Coverage counts selected, included, omitted and channels. Included is above zero, included plus omitted equals
  selected, and channels are 1 to the included count. Anything else fails to decode.
- It carries no headline, overview, topic text, post body or credential. Authorized consumers read the result by
  its reference.
- A completion is not the result of a run when its owner, run, manifest digest or counts contradict the request:
  selected equals the requested source count, and channels never exceed the requested channel count.

## Failure

Carries the same owner, operation, run and manifest digest, `failed_at` and one code: `manifest_unavailable`,
`manifest_integrity`, `unsupported_language`, `context_budget`, `provider_unavailable`, `provider_timeout`,
`invalid_output`, `cost_budget` or `cancelled`. It never carries provider response text, a prompt or source
excerpt, a stack trace, a URL, a credential or a result reference.

The manifest itself is described in [`../CHANNEL_DIGEST_MANIFEST.md`](../CHANNEL_DIGEST_MANIFEST.md).

Tests: `crates/channel-digest-contracts/tests/values.rs`, `crates/channel-digest-contracts/tests/commands.rs`,
`crates/channel-digest-contracts/tests/recap.rs`, `tools/contractsc/tests/channel_digest.rs`.
