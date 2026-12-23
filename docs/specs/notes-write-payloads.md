# Notes write payloads

The payload types of `notes.file.write_requested.v1`, `notes.conflict.raised.v1` and `notes.conflict.resolved.v1`, and
what they refuse. What the messages mean between repositories is in `docs/specs/notes-write-command.md` of
`ratatoskr-workspace`.

## Write request

Serde and the JSON Schema both refuse a request that breaks one of these rules:

- It carries exactly one operation: `create`, `update`, `rename`, `move`, `delete`, `set_property` or
  `resolve_conflict`.
- The origin is `platform` or `site:<site id>`.
- `update`, `rename`, `move`, `delete` and `set_property` need a `base_hash`.
- A resolution carries a blob exactly when its choice is `custom`.
- A path stays inside the vault and never names `.obsidian/`, in any letter case. It has at most 1024 bytes, no colon,
  and no segment that ends in a dot or a space.
- Content travels only as a `BlobRef`. A property value is one with media type `application/json`.

The Rust type also refuses a blob whose owner is not `ratatoskr-notes`.

## Conflict

`ConflictRaised::validate` runs on every decode. It refuses a `merge_proposal` unless `media_type` is `text/markdown`
or `text/plain` and the base, current and writer hashes are all present.

Tests: `crates/notes-contracts/tests/write_request.rs`, `crates/notes-contracts/tests/conflict.rs`,
`tools/contractsc/tests/notes_contracts.rs`.
