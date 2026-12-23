# Blob transfer

One resumable upload protocol for every client that delivers bytes to a service's blob store. The contract fixes
messages, chunks, tokens, the final check and the errors. The receiving service owns storage placement and
receipts. How a stored blob is addressed is in `docs/specs/blob-references.md` of `ratatoskr-workspace`.

## Opening a session

- Before any byte, the client declares the total size, the media type, the SHA-256 of the whole payload as 64
  lowercase hexadecimal characters, and the chunk size. `sha256` is the only algorithm.
- The receiver may refuse on the declaration alone. A malformed digest is refused by every layer.
- The answer carries a resumption token, the chunk size and an expiry instant.

## Chunks

- Chunks are numbered from zero. Each has the declared size, except the last, which is the remainder. The count
  follows from the declared size.
- The declared size is above zero, a chunk is 65536 to 16777216 bytes, and a transfer has at most 10000 chunks.
- An index at or above the count is refused and changes nothing.
- The same bytes for a recorded index succeed again and change nothing. Different bytes are a conflict: the
  recorded chunk stays and the session stays usable.

## Resuming

- The token is opaque and issued by the server. The client presents it on every chunk, status and finalize call. A
  token outside the published grammar is refused.
- The status answer lists exactly the recorded indices and the number of missing chunks.

## Finalizing

- It needs every chunk. Before that it is refused with `blob_transfer.finalize_incomplete`, and the session stays
  open.
- The receiver computes the digest over the streamed bytes itself. Equal to the declared digest, the outcome is
  `stored` with the `BlobRef`, and the session is `finalized`. Otherwise the outcome is `digest_mismatch` with both
  digests, and the session is `failed`. Both are terminal.

## Errors

Clients branch on the code in the shared error envelope, never on the message.

| Code | Retryable |
|---|---|
| `blob_transfer.session_unknown` | No |
| `blob_transfer.session_expired` | No |
| `blob_transfer.media_type_rejected` | No |
| `blob_transfer.chunk_index_out_of_range` | No |
| `blob_transfer.chunk_length_invalid` | No |
| `blob_transfer.chunk_conflict` | No |
| `blob_transfer.finalize_incomplete` | Yes |

A digest mismatch is a normal outcome, not an error.

## Transport

No wire type names an HTTP method, status, header or URL, so the messages work over another transport. The one
HTTP binding is documented in `crates/blob-transfer-contracts/src/lib.rs`. Platform Edge proxies these calls
under the `transfer` route class.

Tests: `crates/blob-transfer-contracts/tests/wire.rs`,
`crates/blob-transfer-contracts/tests/state_machine.rs`.
