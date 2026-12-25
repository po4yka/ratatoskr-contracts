# Unwired audiences

How the registry test tells a producer or consumer that is really connected from one that is only declared.

- Every producer and consumer that `contracts.toml` declares on a pinned message is either in the wired list of the
  test or in its `UNWIRED` table, with a reason. Otherwise the test fails and names the message type.
- An `UNWIRED` entry for a service that the registry does not declare on that side fails too, naming the contract and the
  service.
- The metadata rule R7 refuses an empty list of producers or consumers, so a contract that nobody publishes or reads keeps
  a declared service. Three contracts have one today:

| Contract | Declared, and not connected |
|---|---|
| `knowledge.analysis.completed.v1` | the consumer `ratatoskr-instagram` |
| `knowledge.ai_archive_analysis.completed.v1` | the consumers `ratatoskr-chatgpt` and `ratatoskr-claude` |
| `platform.operation.progressed.v1` | the producer `ratatoskr-platform` and the consumer `ratatoskr-knowledge` |

- The `transfer.*` rows describe HTTP bodies. The test fails when one is registered as a command or an event.

Tests: `tools/contractsc/tests/live_message_types.rs`.
