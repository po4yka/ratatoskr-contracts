# Deletion acknowledgement

`knowledge.deletion.acknowledged.v1`, with which Knowledge answers an AI archive tombstone or a removed social
source.

- `acknowledged_event_id` is the event id of the answered fact, and `owner` is `user:<uuid>`. A malformed value
  fails to decode.
- `family` is `ai_archive` or `social`. `outcome` is `applied` or `refused`. The only `refusal` is
  `foreign_subject`. All three vocabularies are closed.
- `refusal` is present exactly when `outcome` is `refused`. `validate()` returns
  `DeletionAckRefusedWithoutRefusal` or `DeletionAckAppliedWithRefusal`, and decoding applies the same rule.
- An unknown member is kept in `extensions` and emitted again unchanged.

Who sends it, who reads it and the envelope rules are in
[`../DELETION_ACK_AND_STREAM_ERASURE.md`](../DELETION_ACK_AND_STREAM_ERASURE.md).

Tests: `crates/operation-contracts/tests/deletion_ack.rs`.
