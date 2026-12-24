# Contract assurance in CI

The checks beyond the local gate that stop a change visible to consumers from landing unnoticed. The three jobs
run in `.github/workflows/contracts.yml` on pushes to `main` and on pull requests.

## Public Rust API

- `compat/api/` holds one committed baseline per contract crate.
- `cargo contracts api-check` regenerates each crate's public API and compares. Any difference exits non-zero, and
  the report names the crate and the items: a removed or changed item is breaking, a new one is additive.
- `cargo contracts api-write` rewrites the baselines for an approved change. After that the check passes.

## Schema compatibility

- The `compatibility` job runs `cargo contracts compat-tree` with the schemas of the first parent commit as the base:
  the tip of the base branch for a pull request, and the previous commit for a push to `main`.
- Each schema that differs is printed with its classified changes. A breaking change, a change that no rule models
  and a removed schema fail the job. A new schema passes.
- An entry of `compat/accepted-breaks.toml` accepts one schema by path and by the SHA-256 of the new file, or by
  `removed`, and needs a reason. An entry whose digest is not the one of the current file fails as stale.
- A base without a `schemas/` directory is an error.

## Deterministic generation

CI runs `cargo contracts generate` on a fresh checkout. Any change in the tree fails the job, in a tracked file or
as a new untracked one: `git diff --exit-code` succeeds and `git status --porcelain` prints nothing.

## Fixtures

The gate in `.github/workflows/ci.yml` validates every fixture on every push to `main` and every pull request:
`cargo contracts check` refuses a fixture that is not refused for its declared reason and never rewrites a file, and
`cargo test --workspace --locked` checks the JSON Schema layer. There is no second fixture job.

## TypeScript archive

CI packs `generated/typescript/` into a tarball named for the commit and uploads it as a workflow artifact. It
holds every tracked `.ts` file at its original path. Planned: publishing to a registry, which nothing does today.

Tests: `tools/contractsc/tests/api_compat.rs`, `tools/contractsc/tests/compat_tree.rs`, `tools/contractsc/tests/fixtures.rs`,
`tools/contractsc/tests/determinism.rs`.
