# Fleet message contracts

Validators, builders and constants that several services share, so that each rule has one implementation.

## Operation reports

`OperationReported::validate` refuses:

- `failed` without an error (`FailedWithoutError`);
- `succeeded` with an error (`SucceededWithError`);
- `partially_succeeded` with neither a warning nor an error (`PartialWithoutDiagnostic`).

### A capture that Platform issued

Two services report one operation. It lasts until the analysis ends.

| Report | Producer | Status | Result |
|---|---|---|---|
| The document is extracted | `ratatoskr-extractor` | `running`, stage `analysis` | `content.document`, `document:<uuid>` |
| The analysis ended | `ratatoskr-knowledge` | `succeeded` | `knowledge.analysis`, `analysis:<uuid>` |

- The second report does not repeat the document.
- An analysis that fails ends the operation with `failed` and an error, or `partially_succeeded` with a warning.
- The optional `operation_id` of `content.document.extracted.v1` hands the operation over. Present: the consumer that
  analyzes the document ends this operation. Absent: Extractor has ended it already, and the consumer reports nothing.
- Only the presence of `operation_id` decides. A consumer does not take an operation from the correlation or the
  causation of the envelope.
- For a capture that `ratatoskr-x` issued, Extractor leaves `operation_id` out and reports `succeeded`, because X waits
  for that report.
- `result_kind` and `stage` are open vocabularies, and this repository checks only their grammar.

Planned: today Extractor ends every capture itself and sets no `operation_id`, and Knowledge sends no report.

## AI archive receipt

The `platform_receipt` module of `ratatoskr-ai-archive-contracts` exports the receipt path, the media type, the
header names, the capability path and name, and the incomplete-import warning. It accepts a capability document only
for the named service, and only when it lists the receipt capability. A document of `claude` is not one of
`chatgpt`.

## Conversation digest

`AiConversation::verify_content_digest` fails with `ContentDigestMismatch` when the messages changed after the digest
was computed. `AiConversationAdded::validate` and `AiConversationUpdated::validate` call it.

## Channel digest manifest

`ChannelDigestManifest::to_canonical_bytes` emits compact JSON with sorted keys. `from_canonical_bytes` refuses bytes
that are not the canonical form of their value, for example reordered keys, with `ManifestIntegrity`.

## Content capture

`ContentCaptureRequested` needs exactly one source: an `http` or `https` `url` of at most 2048 bytes, or a `blob`
with a SHA-256. Both or neither fails to decode.

## Social capture reports

One set of builders makes the reports, and `report_envelope` wraps them in the event envelope.

| Report | Status | Code | Retryable |
|---|---|---|---|
| Queued | `queued` | None | - |
| Preserved | `succeeded` | None, with a `social.post` result | - |
| Unavailable, `Deleted` | `failed` | `social.source.deleted` | No |
| Unavailable, `Inaccessible` | `failed` | `social.source.unavailable` | No |
| Unavailable, `Transient` | `failed` | `social.source.unavailable` | Yes |

## Live message registry

`contracts.toml` lists the producers and consumers of each live message, and a test compares them with the bus table
of the fleet. The bus table is in
`docs/specs/fleet-bus-topology.md` of `ratatoskr-workspace`; how declared-only audiences are marked is in
[unwired audiences](unwired-audiences.md).

Tests: `crates/operation-contracts/tests/reported.rs`, `crates/ai-archive-contracts/tests/platform_receipt.rs`,
`crates/ai-archive-contracts/tests/events.rs`, `crates/channel-digest-contracts/tests/manifest.rs`,
`crates/document-contracts/tests/capture_command.rs`, `crates/document-contracts/tests/events.rs`,
`crates/social-contracts/tests/capture_report.rs`, `tools/contractsc/tests/live_message_types.rs`.
