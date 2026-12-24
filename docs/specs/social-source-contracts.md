# Social source contracts

The wire shapes of a saved social post. `ratatoskr-x`, `ratatoskr-instagram` and `ratatoskr-threads` publish them and
`ratatoskr-knowledge` reads them.

## Identity

- A snapshot carries `social_source_id` (a bare canonical lowercase UUID), a `platform` token and the provider's
  `external_post_id`, opaque and unchanged. Every event about one source carries the same `social_source_id`.
- `platform` plus `external_post_id` deduplicates without calling a provider.
- The permalink, when present, is an absolute HTTPS URL.
- `author` is optional. Its absence means that no author could be observed, never that the source has none. It stays
  absent when emitted again, without a placeholder.

## How it was saved

- `acquisition` and `saved_authority` are closed. An unknown value is refused by both layers.
- `acquisition` is `official_api`, `share_extension`, `browser_extension`, `sent_link`, `public_resolution`,
  `data_export` or `legacy_import`. `sent_link` means that the user sent the link itself and Platform routed it by its
  address. `share_extension` means a share target that hands the post to the social service itself.
- An explicit capture from Instagram or Threads is only ever `explicit_user_capture`, and nothing in the payload claims
  membership in a saved list of the provider. `authoritative_platform_state` is only for a platform that exposes its
  saved state through a supported channel.
- `folders` lists provider folders by id, with an optional name. It implies no authority, and an empty list is valid.

## Content

- A media item has a kind token, a `BlobRef` and optional alt text. No payload carries media bytes. An unknown kind is
  kept.
- A relation names its kind (quote, reply or repost) and the provider id of the target post on the same platform. A
  snapshot may have none.

## Completeness and availability

- `completeness` is `complete` or `partial`. A partial capture has at least one warning that says what is missing;
  otherwise the Rust type refuses it. A complete capture may have warnings.
- `upstream_availability` is `available`, `unavailable` or `deleted_upstream`, as observed. Another value is refused by
  both layers. A post deleted later may still be a complete capture with its text and media.

## Checkpoint

A snapshot may carry one sync cursor: 1 to 1024 printable ASCII characters, so no control character. Consumers never
interpret or rewrite it.

## Events

| Type | Meaning |
|---|---|
| `social.source.captured.v1` | A source entered the user's library |
| `social.source.updated.v1` | The record of a source changed |
| `social.source.removed.v1` | The library no longer holds the source |

- Captured and updated events carry the whole snapshot, so no earlier event is needed.
- Captured and updated events may carry `operation_id`, a bare UUID. Present: a user waits for the post, the producer
  left the operation `running`, and the consumer that analyzes the post must report its terminal status, also when it
  analyzes nothing. Absent, as for bookmarks and exports: the consumer reports nothing. Only its presence decides, never
  the `correlation_id` or the `causation_id` of the envelope.
- A removed event carries the source id, the owner, the instant by the producer's clock, and a reason:
  `user_requested` or `retention_policy`. Another reason is refused by both layers. It says nothing about availability
  at the provider.
- A payload travels only in an envelope whose `event_type` matches it. `payload_as` for another type fails with a
  payload-type error.

## Evolution

An unknown additive member is kept and emitted again. The minimal shape without any optional member is valid.

Tests: `crates/social-contracts/tests/snapshot_roundtrip.rs`,
`crates/social-contracts/tests/snapshot_invariants.rs`, `crates/social-contracts/tests/vocabularies.rs`,
`crates/social-contracts/tests/value_types.rs`, `crates/social-contracts/tests/events.rs`,
`crates/social-contracts/tests/compat_fixtures.rs`.
