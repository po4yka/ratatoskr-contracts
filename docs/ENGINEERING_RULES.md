# Contracts engineering rules

> Owner: `ratatoskr-contracts`  
> Last reviewed: 2026-12-23

This file holds the detailed rules that `AGENTS.md` points to. Read the section that matches your
change. The shapes themselves are described in [ARCHITECTURE.md](ARCHITECTURE.md).

## Compatibility

A change is additive when an existing consumer keeps working without an edit. It generally:

- adds an optional field with documented behaviour;
- adds a new event type or endpoint;
- adds an enum variant that consumers preserve or handle safely as unknown;
- relaxes a validation without changing an existing meaning.

A contract with `unknown_policy = "reject"` is the exception: its deployed readers refuse a new field,
so every consumer adopts the field before a producer emits it.

A change is breaking when it:

- removes or renames a field;
- changes a field's meaning, unit, authority, or nullability;
- changes identifier semantics, or the required ordering or deduplication;
- reuses an event name for a different fact;
- makes an optional field required;
- changes enum handling when consumers are exhaustive;
- changes canonicalization or hashing.

`cargo contracts compat <OLD.json> <NEW.json>` classifies the structure only. It cannot see a change
of meaning, and it reports a new optional field as compatible even in a contract that rejects unknown
fields, so a green result is not proof of compatibility.
[ADR-0002](adr/0002-event-naming-and-major-version-strategy.md) lists what the classifier checks.

The default order is expand, migrate, contract: add the new form, move the consumers and then the
producers while both forms are readable, and remove the old form only when the changeset shows that
nothing uses it. This order holds inside major 1, because [Development status](../AGENTS.md#development-status)
rules out a second major. A removal that a consumer still depends on is not possible under that status
without a decision of the repository owner.

A breaking change also needs:

- a workspace changeset that lists every producer and consumer, with rollout and rollback;
- fixtures for the old and the new form while both are readable;
- a stated condition for the removal of the old form;
- a consumer path that already accepts the new form before the producer change merges.

Keep one contract change in a pull request, and keep a generator refactor out of it, so that a reader
can tell a changed contract from a changed renderer. Include the regenerated files and the `compat`
result, and list the affected producers and consumers.

Each root type in `contracts.toml` has one `privacy` class. State in the documentation of a field when
it holds user content, a provider identifier or audit data, so that retention and redaction can be
designed.

## Envelope and message names

[ARCHITECTURE.md](ARCHITECTURE.md) sections 5.2, 5.3 and 9 describe the envelopes and the name
grammar. The points that are easy to get wrong:

- The `.v<major>` suffix of a message type versions the payload. `schema_version` versions the
  envelope. Neither mirrors the other, and no other contract may name a property `schema_version`.
- The envelope carries the message identity, type, envelope version, time, producer, aggregate,
  correlation, optional causation, tenant where one exists, and the payload. Those fields must be
  enough for deduplication, tracing, replay and audit, and must never hold a secret.
- The action segment of a registered event is in the past tense, and a gate rule checks it. A command
  names a request.
- An error reaches the wire through `ErrorEnvelope`, which has no untyped `details` member
  ([ADR-0008](adr/0008-error-envelope-structured-detail.md)).

## Generation

The Rust type is the source of a contract's shape. `cargo contracts generate` writes everything under
`schemas/` and `generated/typescript/`.

- Never correct a generated file by hand. Change the Rust type or the generator, and generate again.
- The output is deterministic for the same input and tool version, and its header records the
  generator version and digests. Exact dependency pins in `Cargo.toml` protect this, so a change to
  such a pin is a change to every generated file.
- The JSON Schema is a lower bound on validity. It accepts payloads that the Rust type rejects,
  because it cannot express every cross-field rule or the single spelling of an instant. Each invalid
  fixture names the layer that must reject it in `fixtures/invalid-expectations.toml`.
- A contract change commits its regenerated output in the same pull request.
- ADR-0001 does not decide the canonical source of OpenAPI. That needs its own ADR before the first
  OpenAPI file.

Each repository stays buildable alone. A consumer pins a full commit of this repository and never
commits a relative path to it.

## Document IR

The document contract keeps structure and provenance. Markdown, HTML and plain text are derived forms
and never the only representation.

- Preserve the order of blocks, and define the required fields of each kind.
- Keep every provenance entry addressable from its block to the stored source.
- Document each normalization and hashing rule. A change to one is breaking.
- Keep details of one extraction engine out of the contract.
- Do not add summaries or embeddings. They are Knowledge outputs, linked by a stable source identifier
  and content hash.
- The set of block kinds is closed. Readers reject an unknown kind or field, so a new kind follows
  [ADR-0010](adr/0010-document-ir-block-kind-extension-procedure.md) and reaches every consumer before
  a producer emits it.

## Social contracts

[ARCHITECTURE.md](ARCHITECTURE.md) section 7 holds the shape. A social contract keeps these facts
apart, because merging two of them turns an observation into a false claim:

- platform, provider external identifier and canonical URL;
- how the source was acquired, and what its saved state is worth;
- the time the provider published it, and the time the user captured it;
- the observed upstream status;
- collections native to the provider, and collections made in Ratatoskr;
- the raw blob reference, and the normalized content.

An Instagram or Threads explicit capture is only ever `explicit_user_capture`. An X bookmark may claim
the provider's authority when it came through the supported API, but its exact bookmark time is never
fabricated.

## AI-archive contracts

[ARCHITECTURE.md](ARCHITECTURE.md) section 8 holds the shape. An archive contract supports:

- immutable snapshots of the provider's export;
- projects and their sources;
- conversations as graphs, with parents, branches, revisions and regenerated answers;
- mixed content parts, files, artifacts, canvas-like assets and citations;
- unknown provider records, kept as they arrived;
- an explicit completeness report with warnings;
- a conservative upstream deletion state: absence from an export does not prove a deletion.

Do not treat ChatGPT product history as OpenAI API Conversations, or a Claude product archive as
Anthropic inference Messages. They are different products with different identity and lifetime.

## Testing

[TESTING.md](TESTING.md) lists the required tests. For a contract change, cover:

- valid and invalid fixtures, and a serialization round trip;
- an old consumer with a new producer, and the reverse;
- unknown fields and unknown variants, for the declared `unknown_policy`;
- canonical bytes and digests, when the contract defines them.

Use property-based tests for identifiers, canonicalization, parsers and serialization invariants,
because their failures sit in inputs nobody writes by hand.

A successful build of this repository does not prove compatibility. Validate representative producers
and consumers through the workspace changeset.

Fixtures are synthetic.
