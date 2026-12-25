# Notification contracts

The one event with which a service raises a notification for a user. Declared producers are `ratatoskr-knowledge`,
`ratatoskr-github`, `ratatoskr-vault`, `ratatoskr-x`, `ratatoskr-instagram`, `ratatoskr-threads`,
`ratatoskr-platform`, `ratatoskr-sites` and `ratatoskr-channel-digests`; `ratatoskr-telegram` consumes it. Knowledge, Platform and
Sites publish it. The others do not yet, see [unwired audiences](unwired-audiences.md).

## Payload

- Every notification is a `platform.notification.raised.v1` payload in the event envelope. The envelope aggregate is
  `notification:<uuid>`.
- Required: `notification_id` (a bare UUID), `class_registry_version`, `class`, `recipient` and `title`. Optional:
  `message`, `operation_ref`, `analysis_ref`, `priority_hint` and `quiet_hours`. An absent optional member stays
  absent.
- `title` and `message` are carrier-safe text.
- `recipient` is `user:<uuid>`. Another owner kind or spelling is refused by both layers.
- `operation_ref` and `analysis_ref` are opaque `<kind>:<id>` pointers. The contract does not interpret their kind.
- A typed read of an envelope with another event type fails and names the expected type.

## Classes

- Version 1 of the registry knows `operation_completed`, `operation_failed`, `analysis_ready`, `backup_outcome`,
  `watch_triggered`, `archive_imported`, `budget_reached` and `site_published`.
- `operation_failed` is also the class when a provider refuses the stored token of an account and the user has to connect
  it again. There is no `operation_ref` then, and the text says which account it is and what to do. It never holds the
  token or the answer of the provider.
- `budget_reached`: a spending limit was reached, for AI work or for the paid API of a provider, and the work that needs
  more waits for the next budget period. The title says which limit it is.
- `site_published`: a new release of a site became current. A build that failed is `operation_failed`.
- An unknown well-formed class is kept as it is and reported as unrecognized, never refused.
- A class starts with a lowercase letter and has at most 32 characters: lowercase letters, digits, `_` and `-`.
  Anything else is refused by both layers.
- `class_registry_version` is above zero, and it is 1 today. A new class joins version 1, so a consumer recognizes a
  class by its token and not by this number.

## Delivery hints

The hints are advisory. Without them the consumer applies its own defaults, and this contract enforces nothing.

- `priority_hint` is `low`, `normal` or `high`.
- `quiet_hours` has two offsets from UTC midnight in seconds, each 0 to 86399 and not equal. A start after the end
  crosses midnight. An offset out of range is refused by both layers.

## Extensions

A producer leaves `extensions` empty: what a consumer should read is a typed field. An unknown member from a later
producer is kept and emitted again unchanged.

The JSON Schema accepts a registry version of 0 and equal quiet-hour offsets; the Rust type refuses both.

Tests: `crates/notification-contracts/tests/payload.rs`, `crates/notification-contracts/tests/taxonomy.rs`,
`crates/notification-contracts/tests/hints.rs`, `crates/notification-contracts/tests/envelope.rs`.
