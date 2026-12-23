# Contracts implementation plan

> Status: Proposed  
> Last reviewed: 2026-12-23

## Milestones

1. Define directories and machine-readable contract metadata. **Implemented.**
2. Choose canonical schema source format and generator architecture. **Implemented.**
3. Implement shared identifiers and event envelope. **Implemented.**
4. Implement operation and error contracts. **Implemented.**
5. Implement Document IR and provenance. **Implemented.**
6. Implement social-source contracts. **Implemented.**
7. Implement AI archive graph/content contracts. **Implemented.**
8. Add deterministic TypeScript generation from the Rust types. **Implemented.**
9. Add fixture, compatibility, and package CI. **Implemented.**
10. Publish first tagged artifacts and integrate them in one vertical slice.

## Definition of Done

Schemas, fixtures, generation, compatibility, packages, security scanning, and consumer compilation pass. Contract changes include rollout/rollback and update all affected documentation.

Deferred: generic shared domain utilities, runtime services, and provider-specific internal payload mirrors.
