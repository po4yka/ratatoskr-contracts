# AI archive contracts

The wire shapes of a normalized AI provider archive. `ratatoskr-chatgpt` and `ratatoskr-claude` publish them and
`ratatoskr-knowledge` reads them. Two rules hold everywhere: bytes travel only as a `BlobRef`, never as base64 or
a byte array, and what a parser did not recognize is kept.

## Import

- An import carries `ai_archive_id` (a bare canonical lowercase UUID), `provider`, the `owner` as a tenant
  reference, `source_export` (the raw export as a `BlobRef`), `imported_at`, and parser name and version. Every
  fact of one import carries the same `ai_archive_id`.
- The raw export is the immutable evidence of every node in the import.
- Only canonical UTC instants parse. `2026-08-17T12:00:00+02:00` is refused.

## Nodes

- Projects, conversations and messages carry parser name and version. The stamps are bounded opaque tokens: a
  consumer may compare them for staleness, never parse them. One import may hold nodes with different stamps.
- Projects and conversations carry the `provider` token and, when the export has one, the provider's own id. It is
  opaque and keeps its case. `provider` plus the external conversation id deduplicates conversations without
  calling a provider.
- A message carries its provider id and no `provider` member; its conversation names the provider.
- The provider vocabulary is open. An unknown well-formed token is kept as it is, never refused.
- Messages travel in the provider's order. An optional `parent_message_id` names another message of the same
  conversation, so branches, regenerated answers and edits survive. A linear conversation needs none.
- A conversation may reference its project.

## Content parts

One grammar serves every provider: `text`, `markdown`, `image`, `asset`, `citation`, `tool_call`, `tool_result`.
There is no provider-specific schema.

- An image is a `BlobRef`. An asset is an asset kind token plus a `BlobRef`.
- A tool call and its result carry the same tool call id.
- A part with an unknown `part_kind` is kept as its original JSON value, and its members are emitted again exactly.
- A part with a known `part_kind` and a wrong body, for example `text` without its text, fails with a named error.
  It never becomes an unknown part or a dropped field.

## Completeness

The report states `complete`, `conversations_complete`, `structurally_partial`, `assets_partial`, `unknown` or
`failed_validation`, the counts of conversations, messages, assets and gaps, and the gaps.

- Any state except `complete` needs at least one gap that says what is missing.
- In an archive snapshot the declared conversation and gap counts equal the conversations and gaps it carries. A
  mismatch is refused.
- A complete import may still carry warnings.
- An unknown state is refused by the schema and by the Rust type.
- `complete` never follows merely from every known file having parsed.

## Events

| Type | Meaning |
|---|---|
| `ai_archive.archive.imported.v1` | One export finished importing. The payload is the import head |
| `ai_archive.conversation.added.v1`, `ai_archive.conversation.updated.v1` | A conversation entered the index or changed |
| `ai_archive.project.added.v1`, `ai_archive.project.updated.v1` | A project entered the index or changed |
| `ai_archive.artifact.added.v1`, `ai_archive.artifact.updated.v1` | An Artifact entered the index or changed |
| `ai_archive.subject.tombstoned.v1` | An archive, conversation, project or Artifact was deleted |
| `knowledge.ai_archive_analysis.completed.v1` | Knowledge analysed one revision of a record |

- A conversation event carries the whole conversation graph and the identity of its import. So a redelivery is
  idempotent, and no earlier event is needed to read a later one. Project and Artifact events carry their whole
  record in the same way.
- A payload travels only in an envelope whose `event_type` matches it. `payload_as` for another type fails with a
  payload-type error.

## Tombstone reasons

`AiArchiveTombstoneReason` is closed: `provider_deletion_event`, `compliance_event`, `reconciliation_policy` and
`user_requested`. Anything else is refused. `user_requested` means that the authenticated owner asked Ratatoskr to
delete what it holds. It claims neither a deletion at the provider nor a revoked grant.

## Evolution

An unknown additive member is kept and emitted again. The minimal shape without any optional member is valid.

Tests: `crates/ai-archive-contracts/tests/snapshot_roundtrip.rs`,
`crates/ai-archive-contracts/tests/graph_nodes.rs`, `crates/ai-archive-contracts/tests/content_parts.rs`,
`crates/ai-archive-contracts/tests/completeness.rs`, `crates/ai-archive-contracts/tests/events.rs`,
`crates/ai-archive-contracts/tests/compat_fixtures.rs`.
