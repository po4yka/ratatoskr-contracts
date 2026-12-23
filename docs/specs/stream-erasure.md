# Stream erasure

`platform.stream_erasure.requested.v1`, with which a producer asks Platform Edge to erase messages it published
from the events stream.

- `stream_sequences` holds 1 to 500 sequences, each from 1 to 2^53 - 1, strictly ascending. The upper bound keeps
  a sequence exact in a JavaScript consumer.
- `request_ref` is of kind `privacy_request`.
- `validate()` and decoding refuse a payload that breaks a rule:

| Error | Cause |
|---|---|
| `EmptyStreamSequences` | The list is empty |
| `TooManyStreamSequences` | More than 500 entries |
| `ZeroStreamSequence` | An entry is 0 |
| `StreamSequenceAboveJsonSafeRange` | An entry is above 2^53 - 1 |
| `StreamSequencesNotAscending` | An entry repeats, or the order is not ascending |
| `StreamErasureRequestKind` | `request_ref` is of another kind |

Which messages Edge agrees to erase is in
[`../DELETION_ACK_AND_STREAM_ERASURE.md`](../DELETION_ACK_AND_STREAM_ERASURE.md).

Tests: `crates/operation-contracts/tests/stream_erasure.rs`.
