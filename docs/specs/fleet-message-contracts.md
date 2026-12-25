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

## AI archive receipt

The `platform_receipt` module of `ratatoskr-ai-archive-contracts` exports the receipt path, the media type, the
header names, the capability path and name, and the incomplete-import warning. It accepts a capability document only
for the named service, and only when it lists the receipt capability. A document of `claude` is not one of
`chatgpt`.

- Edge sends five claims on every request: the user, the correlation ID, the operation, and the SHA-256 and the size of
  the archive.
- The device claim is optional. Edge sends it when a paired device uploaded the archive, and leaves it out when the user
  did so in a browser session.
- A receiver accepts a request without the device claim and refuses a present value that is not a UUID. The owner of the
  archive is the user claim, never the device.

## Conversation digest

`AiConversation::verify_content_digest` fails with `ContentDigestMismatch` when the messages changed after the digest
was computed. `AiConversationAdded::validate` and `AiConversationUpdated::validate` call it.

## Channel digest manifest

`ChannelDigestManifest::to_canonical_bytes` emits compact JSON with sorted keys. `from_canonical_bytes` refuses bytes
that are not the canonical form of their value, for example reordered keys, with `ManifestIntegrity`.

- The content of a source has at most 16,384 bytes (`MAX_CONTENT_BYTES`). It is the complete post, or its beginning with
  `content_truncated: true`. It is never truncated without that mark.
- An absent `content_truncated` means false. The canonical form leaves a false out, so an explicit `false` fails with
  `ManifestIntegrity`, and a manifest without a truncated post keeps its bytes and its hash.
- `content_digest` covers the content as the manifest carries it, not the part that was cut off.
- The contract limits the sources (100), the channels (20) and the content of each source, but not the bytes of the whole
  manifest. The limits allow more than 1,638,400 bytes.

## Content capture

`ContentCaptureRequested` needs exactly one source: an `http` or `https` `url` of at most 2048 bytes, or a `blob`
with a SHA-256. Both or neither fails to decode.

## Social capture reports

One set of builders makes the reports, and `report_envelope` wraps them in the event envelope.

| Report | Status | Code | Retryable |
|---|---|---|---|
| Queued | `queued` | None | - |
| Preserved | `succeeded` | None, with a `social.post` result | - |
| Handed over | `running`, stage `analysis` | None, with a `social.post` result | - |
| Unavailable, `Deleted` | `failed` | `social.source.deleted` | No |
| Unavailable, `Inaccessible` | `failed` | `social.source.unavailable` | No |
| Unavailable, `Transient` | `failed` | `social.source.unavailable` | Yes |

- The handed-over report goes with a `social.source.captured.v1` or `social.source.updated.v1` that carries the same
  `operation_id`. The consumer of that fact then ends the operation, as it does for a document.
- A capture that publishes no such fact, for example because the post did not change, ends with the preserved report.
  Nobody else would end it.
- One operation gets one terminal report: preserved, unavailable, or the one of the consumer after a hand-over.

Planned: no service hands a post over yet. X, Instagram and Threads end every capture with the preserved report, and
Knowledge does not read `operation_id` of a social fact.

## Live message registry

`contracts.toml` lists the producers and consumers of each live message, and a test compares them with the bus table
of the fleet. The bus table is in
`docs/specs/fleet-bus-topology.md` of `ratatoskr-workspace`; how declared-only audiences are marked is in
[unwired audiences](unwired-audiences.md).

Tests: `crates/operation-contracts/tests/reported.rs`, `crates/ai-archive-contracts/tests/platform_receipt.rs`,
`crates/ai-archive-contracts/tests/events.rs`, `crates/channel-digest-contracts/tests/manifest.rs`,
`crates/document-contracts/tests/capture_command.rs`, `crates/document-contracts/tests/events.rs`,
`crates/social-contracts/tests/capture_report.rs`, `tools/contractsc/tests/live_message_types.rs`.
