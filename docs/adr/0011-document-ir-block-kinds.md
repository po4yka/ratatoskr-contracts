# ADR-0011: Document IR block kinds: list, code, quote and table

> Status: Accepted  
> Last reviewed: 2026-12-24  
> Supersedes: ADR-0010

## Context

ADR-0010 fixed how the Document IR gets a new block kind, and shipped no kind. Its decision 6 refused "table and image deep structures", and its decision 7 allows a change only through a superseding ADR.

Today a document has two kinds, `heading` and `paragraph`. The extractor flattens everything else into paragraphs, so the reader and the model see a table as loose words, a list without its order, and code without its line breaks. The owner decided on 2026-12-24 that the IR gets four more kinds: `list`, `code`, `quote` and a plain `table` (program "Close the product gaps" in `ratatoskr-workspace`).

## Drivers

1. The owner reads the whole text in Telegram, the web client and the mobile client. Lost structure is visible there.
2. `AGENTS.md`: one version only. The kinds extend major 1.
3. Readers reject an unknown kind and an unknown field. The order of adoption is therefore part of the decision.

## Options

- **Markdown inside `paragraph`.** Refused: a second format inside the text needs a parser in every reader, and `ARCHITECTURE.md` section 6.1 calls Markdown a derived form.
- **Nested blocks** (a list item holds blocks, a cell holds blocks). Refused: every reader becomes recursive, and no reader needs it.
- **Four flat kinds with plain text.** Chosen.

## Decision

1. **The kinds.** Each has a `block_id`, and `kind` tells them apart.

   | Kind | Fields | Rules |
   |---|---|---|
   | `list` | `ordered`, `items` of `{ depth, text }` | At least one item. `depth` is 0 for the top level, at most 255. `ordered` describes the top level |
   | `code` | `language`, `text` | `language` is the string that the source declares, absent when there is none. `text` keeps all its whitespace |
   | `quote` | `text` | |
   | `table` | `header`, `rows` | `header` may be empty. At least one cell. Every row is as wide as the header, or as the first row when the header is empty |

2. **A table is plain.** Cells are text. There are no spans, no nested blocks, no images and no caption. The rows have one width because, without spans, a short row does not say which column its cells belong to. A producer pads it with empty strings, and expands a spanned cell as it sees fit.

3. **No size limit in the contract.** `heading` and `paragraph` have none either. The parser budgets of the extractor and the payload limit of NATS bound a document.

4. **The procedure of ADR-0010 stays**, with these rules:
   - The extractor proposes a kind or a field, through a workspace changeset. Knowledge accepts it by naming the code that will read it. The owner may decide instead of both, as here.
   - A proposal brings the conversion code of the producer, the reading code of the consumer, valid fixtures, invalid fixtures with the layer that refuses them, the output of the compatibility classifier with the new API baseline, and a statement on the digest.
   - Only additive moves are allowed in major 1: a new variant, or an optional field.
   - The order is **contracts, then every consumer, then the producer**. The extractor emits a kind only after every consumer runs a build that knows it.
   - Still refused without demand from both sides: a layout or visual IR, images inside blocks, spans, nested blocks and shapes of one provider. A need of one service stays in that service.

5. **Amendment.** This ADR changes only through a superseding ADR.

## Evidence

- **Consumer.** Three places in `ratatoskr-knowledge` match on the kind, and each drops a kind that it does not know:
  - `crates/knowledge/src/context.rs:123` renders the context of the model;
  - `crates/knowledge/src/search.rs:47` builds the search text;
  - `crates/knowledge/src/user_content.rs:418` checks the anchor of a highlight. An anchor is a range in one text. `code` and `quote` have one text. Knowledge has to decide what an anchor in a `list` or a `table` means, or refuse it.
- **Producer.** The conversion is prepared on the branch `claude/gaps-document-blocks-draft` of `ratatoskr-extractor`, and is not emitted yet.
- **Compatibility.** `cargo contracts compat-tree` reports `needs-review` for `content/document.v1` and `content.document.extracted.v1`, because the classifier models no new branch of a tagged union. `AGENTS.md` principle 14 decides it: a new variant is breaking for an exhaustive reader, and these readers are exhaustive. The order in decision 4 makes it safe. `compat/accepted-breaks.toml` records both schemas.
- **Digest.** `content_digest` covers the canonical JSON of `blocks` without the identifiers, so the new kinds are inside the hashed bytes. An absent `language` is left out of them. Stored documents keep their digest. A page that the extractor converts again after it emits the kinds gets another digest, and with it another `document_id`, because the extractor derives the identifier from the digest.

## Consequences

- A reader that is one revision behind refuses the whole document, not only the block. An early producer therefore loses documents instead of paragraphs.
- A page captured before and after the change is two documents in the library.
- `DocumentValidationError` is now `#[non_exhaustive]`, so the next invariant does not break a match on it.

## Security / privacy

The new fields hold text of the source, like a paragraph. The contract keeps the class `user_content`. `language` comes from the source unchecked: a renderer that puts it into a CSS class or a file name must escape it.

## Compatibility / migration

Nothing is migrated. To roll back, the producer stops first, then the consumers, then this repository. Documents that already hold a new kind stop decoding in a build without it.

## Validation

- `fixtures/content/document/valid/structured-blocks.json` holds every kind and must survive a round trip byte for byte.
- Seven invalid fixtures name the layer that refuses them, and `unknown-kind.json` still proves that an unknown kind is refused.
- `crates/document-contracts/tests/structured_blocks.rs` proves the whitespace of code, the width of a table and the check of duplicate identifiers.

## Follow-up

1. Knowledge reads the four kinds in the three places above.
2. The extractor raises its pin and emits them.
3. Transcript timing remains a candidate from ADR-0010. It needs a named reader first.
