# TypeScript generation

`cargo contracts generate` writes a TypeScript declaration beside every published JSON Schema, so TypeScript consumers
need no hand-written copy.

## Output

- Each root type in `contracts.toml` has exactly one `.ts` file. Its path is the schema path with `schemas/` replaced
  by `generated/typescript/` and `.schema.json` by `.ts`.
- The file exports the root type, named after the last segment of the schema id, and then every embedded definition as
  a named type in sorted order.
- A file imports nothing and never uses `any`. All files compile under strict mode.
- The same input gives the same bytes. Order is stable, and a file holds no timestamp and nothing else that changes
  between runs.

## Provenance header

- A file starts with a block comment: the marker line `generated`, then canonical source, contract id, contract major
  version, generator and its version, schemars version, source digest and validation note. There is no timestamp.
- The digest is the SHA-256 of the body after the closing comment delimiter, so an edited body no longer matches.

## Unsupported schemas

When a schema has a construct that cannot be expressed soundly, generation stops with an error that names the schema id,
and that contract gets no file. It never emits an approximation.

## Checks

- `cargo contracts check` treats these files like the JSON Schemas and exits non-zero on each finding: `missing`,
  `stale` (differs from fresh output), `tampered` (the body does not match its digest) or `orphaned` (an unexpected
  `.ts` file).
- `cargo contracts check-typescript` compiles all files in a throwaway strict project. It exits non-zero with the
  compiler's diagnostic, or with instructions when it finds no compiler. It looks at the `CONTRACTSC_TSC` variable
  first, then at a local `tsc` through `npx`. It is not part of the gate.

Tests: `tools/contractsc/tests/determinism.rs`, `tools/contractsc/tests/provenance.rs`,
`tools/contractsc/tests/check_typescript.rs`.
