# Document blocks

The blocks of `content.document` v1, in reading order. The set of kinds is closed: a reader refuses the whole document
for an unknown kind or an unknown field. ADR-0011 states how the set grows.

| Kind | Fields besides `block_id` |
|---|---|
| `heading` | `level`, `text` |
| `paragraph` | `text` |
| `list` | `ordered`, `items`: each `depth` (0 to 255, 0 is the top level) and `text` |
| `code` | `language` (optional), `text` |
| `quote` | `text` |
| `table` | `header`, `rows` |

- Every text is plain text. No kind holds another block.
- `ordered` describes the top level of the list. The text of an item has no marker and no number.
- `language` is the string that the source declares, neither normalized nor guessed. It is absent when the source
  declares none.
- The `text` of a code block keeps every space, tab and line break.
- A table row has as many cells as the header, or as the first row when the header is empty. An empty cell is an empty
  string.

`Document::validate` runs on every decoding and refuses:

| Error | Cause |
|---|---|
| `DuplicateBlockIdentifier` | Two blocks have the same `block_id` |
| `EmptyList` | A list has no item |
| `EmptyTable` | A table has neither a header cell nor a row cell |
| `RaggedTable` | A row has another width than the table |

The contract sets no size limit. `content_digest` covers the canonical JSON of the blocks without their identifiers. An
absent `language` is not part of these bytes.

The extractor emits only `heading` and `paragraph` today, and Knowledge reads only these two.

Tests: `crates/document-contracts/tests/structured_blocks.rs`, `crates/document-contracts/tests/document_roundtrip.rs`.
