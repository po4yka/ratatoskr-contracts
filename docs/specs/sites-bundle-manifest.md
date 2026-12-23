# Site bundle manifest

The type `sites/bundle-manifest.v1`: the list of files in an uploaded site bundle. What it means between repositories
is in `docs/specs/site-bundles.md` of `ratatoskr-workspace`.

Refused by serde and by the JSON Schema:

- a file without a SHA-256;
- a path with a `.` or `..` segment or a leading `/`;
- a path under `_r/`, which is the forwarding prefix.

A path under `.ratatoskr/`, such as `.ratatoskr/sign-in/index.html`, is accepted: the SDK pages live there. The Rust
type also refuses files that are not in strictly ascending path order, and an entry document that is not in the list.

Tests: `crates/sites-contracts/tests/bundle_manifest.rs`.
