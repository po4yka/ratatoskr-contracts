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

## Reading the lists

`GET /v1/subscriptions` and `GET /v1/results` of the digest service list the newest first.

- Both pages may have `next_cursor`, an opaque token of 1 to 512 characters from `A-Z a-z 0-9 _ -`. The reader sends it
  back as `cursor`. The last page has none.
- A subscription has `read_state`, what Telegram last answered about its channel:

| `read_state` | Meaning |
|---|---|
| `not_read_yet` | No run of the owner has asked Telegram yet |
| `available` | Telegram resolved the name to a public channel. Its posts can still have failed to load |
| `not_found` | Telegram knows no public channel with this username |
| `unavailable` | Every request failed or was delayed, and Telegram has never answered for this subscription |

- A failure or a delay of Telegram keeps an earlier answer. Without a Telegram session the state stays `not_read_yet`.
- `read_state_at` is the instant of the stored state. A later failure does not move the instant of an answer. It is
  absent exactly for `not_read_yet`; anything else fails to decode. The JSON Schema cannot say this rule.
- The state belongs to the subscription. Only the runs of its owner count.
- A result summary has the `window`, the `output_language` and the `trigger` of its run, `on_demand` or `scheduled`, and
  `created_at`, also when the result failed. It has no recap text.
- The page of subscriptions says nothing about the schedule. Platform answers that from its own schedules.

## Reading a result

`GET /v1/results/{result_id}` of the digest service answers a `ChannelDigestResultView`.

- It has the `window`, `output_language`, `trigger` and `created_at` of a summary, also when the result failed.
- `citation_count` is the number of sources that went into the context of the recap, the same as
  `coverage.included_count`. It is not the number of citations.
- `recap` is the recap that Knowledge stored: `output_language`, `headline`, `overview`, `topics`, `notable_items`,
  `coverage` and `warnings`. Further members, such as the versions and the manifest digest, are kept.
- Decoding refuses a recap outside these bounds. A length counts characters.

| Member | Bound |
|---|---|
| `headline` | 1 to 160 |
| `overview` | 1 to 1600 |
| `topics` | 1 to 5, each with a `label` of 1 to 80, a `summary` of 1 to 400 and 1 to 10 citations |
| `notable_items` | 0 to 5, each with a `title` of 1 to 160, a `summary` of 1 to 320 and 1 to 10 citations |
| `warnings` | 0 to 10 |

- A warning is `partial_acquisition`, `context_omitted_sources`, `conflicting_sources`, `edited_sources` or
  `limited_evidence`. The list can grow: a reader keeps an unknown warning and shows it in a generic way.
- A citation is `channel-post-revision:<uuid>`.
- `sources` has the origin of the cited revisions: `citation`, `channel_username`, `published_at` and `public_link`,
  which is `https://t.me/<username>/<message_id>`. It never has the text of a post.
- Each cited revision that the digest service still knows has one entry. A reader must accept a citation without an
  entry. The order has no meaning. The digest service refuses a repeated or uncited source with `validate` before it
  answers; decoding does not.
- A failed result has neither `recap` nor `sources`.

The manifest itself is described in [`../CHANNEL_DIGEST_MANIFEST.md`](../CHANNEL_DIGEST_MANIFEST.md).

Tests: `crates/channel-digest-contracts/tests/values.rs`, `crates/channel-digest-contracts/tests/commands.rs`,
`crates/channel-digest-contracts/tests/recap.rs`, `crates/channel-digest-contracts/tests/recap_document.rs`,
`crates/channel-digest-contracts/tests/views.rs`, `tools/contractsc/tests/channel_digest.rs`.
