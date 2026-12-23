# Account erasure messages

The two secret-free messages with which Platform and every service that holds user data carry out the erasure
of an account.

## Command

`identity.account.erasure_requested.v1` names one durable erasure operation in `operation_id`. The command
envelope names exactly one internal owner. The payload holds nothing else, and neither it nor its generated
schemas have a member for a confirmation phrase, an idempotency key, a provider account id, source content, a
credential or a secret.

## Acknowledgement

`identity.account.erasure_acknowledged.v1` is a terminal event for the same operation, with the same owner in its
envelope. Its `outcome` is one of:

- `verified`: the owner's local Ratatoskr data is erased, and that was verified.
- `incomplete_external_grant_revocation`: local data and credentials are gone, but an external provider grant
  could not be revoked. This is terminal and never counts as verified.

It never carries a provider account id, a provider response body or a credential.

## Evolution

Both payloads keep unknown additive members and emit them unchanged; the known outcome stays readable. Each has
valid, invalid and forward-compatibility fixtures.

Tests: `crates/operation-contracts/tests/account_erasure.rs`.
