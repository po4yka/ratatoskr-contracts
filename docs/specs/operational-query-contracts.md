# Operational query contracts

The shapes for the public status page and the owner's operational inspection. Platform produces them and the web
client reads them. They expose no service topology, request payload, credential or user content. All are strict: an
unknown member or value is refused.

## Public status

- A document has `generated_at`, an overall state and exactly four components in this order: `api`, `storage`,
  `command_delivery`, `connected_services`.
- The overall state is `operational`, `degraded` or `unavailable`. A component may also be `unknown`. Each component
  has a `stale` flag and an optional `observed_at`.
- An operational component is never stale, and an unknown one has no `observed_at`.
- The overall state follows from the components: `unavailable` when `api` or `storage` is unavailable, `operational`
  when all four are operational, else `degraded`. A document that contradicts this is refused.
- An internal address, a service name, a diagnostic or an unknown component is refused.

## Inspection pages

- Operation, schedule and audit pages have at most 100 rows and an optional opaque cursor of at most 512
  characters.
- Rows hold only identifiers, closed states, bounded labels or stable codes, timestamps and documented optional
  attribution. Arbitrary JSON, a request payload, a credential, a private URL and a diagnostic are refused.

## Authorization names

The exported constants are the grant `platform.owner` and the capabilities `platform.operations.inspect`,
`platform.schedules.inspect` and `platform.audit.inspect`. Producers and consumers use them and invent no aliases.

Tests: `crates/operational-contracts/tests/public_status.rs`,
`crates/operational-contracts/tests/inspection.rs`.
