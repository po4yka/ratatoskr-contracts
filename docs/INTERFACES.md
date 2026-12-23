# Contracts interfaces

> Status: Proposed  
> Last reviewed: 2026-08-17

## Inputs

Canonical schema source, metadata, fixtures, OpenAPI owned by API producers, and workspace producer/consumer inventory.

## Outputs

Versioned Rust crates, TypeScript packages, JSON Schema, OpenAPI artifacts, event catalogs, fixtures, and compatibility reports.

## Rules

- Contract metadata includes owner, version, classification, canonical source, and generated targets.
- Commands are requests; events are past-tense facts.
- Error envelopes expose a stable code, a safe message, `retryable`, field violations, and optional correlation and trace IDs.
- Blob references expose the owning service, digest, media type and byte length, not raw storage paths.
- Public IDs are stable, and are never a database sequence ID. "Namespaced" means the `<kind>:<local_id>` wire form of a **pointer** at another record (ADR-0007); a field carrying a record's own identity is a bare UUID and is not kind-prefixed.
- Packages are tagged/versioned; production repositories do not use committed sibling path dependencies.
- Additive changes are default. Breaking changes require new major contract or coordinated migration.

Consumers must test unknown fields, duplicate events, and supported version ranges.
