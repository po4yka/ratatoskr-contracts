# Notes event payloads

The payload types of `notes.vault.connected.v1`, `notes.vault.disconnected.v1` and `notes.file.changed.v1`, and what
they refuse. What the events mean between repositories is in `docs/specs/notes-vault-connections.md` and
`docs/specs/notes-file-changes.md` of `ratatoskr-workspace`.

- An undeclared member is refused by serde and by the JSON Schema.
- `FileChanged::validate` runs on every decode and checks:
  - `connection_sequence` is at least 1;
  - `previous_path` is present exactly when `change_kind` is `renamed` (else `RenameWithoutPreviousPath` or
    `PreviousPathWithoutRename`);
  - `blob` is present exactly when `change_kind` is not `deleted` (else `BlobOnDeletedFile` or `MissingBlob`);
  - the blob belongs to `ratatoskr-notes`, its digest equals `revision` and its media type equals `media_type`.
- A path stays inside the vault. A `.` or `..` segment, a leading `/`, a backslash and a control character are
  refused.

Tests: `crates/notes-contracts/tests/file.rs`, `crates/notes-contracts/tests/vault.rs`,
`tools/contractsc/tests/fixtures.rs`.
