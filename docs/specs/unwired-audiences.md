# Unwired audiences

How the registry test tells a producer or consumer that is really connected from one that is only declared.

- Every producer and consumer that `contracts.toml` declares on a pinned message is either in the wired list of the
  test or in its `UNWIRED` table, with a reason. Otherwise the test fails and names the message type.
- An `UNWIRED` entry for a service that the registry does not declare on that side fails too, naming the contract and the
  service.
- The `transfer.*` rows describe HTTP bodies. The test fails when one is registered as a command or an event.

Tests: `tools/contractsc/tests/live_message_types.rs`.
