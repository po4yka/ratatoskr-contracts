# AI archive operation result

The short summary of an AI archive import inside an operation result. Clients of an operation use it to show
completeness truthfully.

- `ai_archive_import_summary` may appear only in a result whose `result_kind` is `ai_archive.import`.
- It carries the archive id, the provider, the completeness state, and the counts of conversations, messages,
  assets, gaps and warnings. It never carries archive content, a title, a path, a provider account id, a detailed
  diagnostic or a credential.
- `target` is the `ai_archive` reference of the same archive id. A different target is refused.
- The field is optional. A missing summary is valid and says nothing about completeness; a consumer must not read
  it as complete or free of gaps.

Tests: `crates/operation-contracts/tests/snapshot_roundtrip.rs`, `tools/contractsc/tests/fixtures.rs`.
