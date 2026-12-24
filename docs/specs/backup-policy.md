# Backup policy

How GitHub tells Vault which repositories to keep and how, and how Vault answers.

## The policy

- `policy_version` is an integer above zero. Each new policy has a strictly higher version than the one it
  replaces. `validate_policy_succession` refuses an equal or lower version with its own error.
- The document names the producing service and `produced_at`, the producer's own claim, in canonical UTC. A spelling
  such as `...:00.000Z` is refused by the Rust type.
- Each entry has `repository_ref` (`repository:<uuid>`), a cadence, a priority hint, an optional size hint in bytes
  and its exclusions. No repository appears twice.
- An entry may have `source`, the current name of the repository on github.com, and `user_ids`, see below.
- Cadence is `eager`, `daily` or `weekly`. Priority is `critical`, `standard` or `bulk`. Any other value is refused
  by the schema and by the Rust type.
- An exclusion has the scope `refs_matching` or `paths_matching` and an expression: not empty, at most 256 bytes, no
  control character.

### The source

`source` is `{ "owner": "...", "name": "..." }`.

- `owner` has 1 to 39 characters: letters, digits, `_` and `-`, and it starts with a letter or a digit. `name` has 1 to
  100 characters: letters, digits, `.`, `_` and `-`, and it is never `.` or `..`. Anything else is refused by both
  layers.
- The policy has no URL. The consumer builds `https://github.com/<owner>/<name>.git` itself, so a message cannot point
  Git at another host.
- Absent means that the producer does not know the name. The consumer then clones nothing and says so.
- The identity stays `repository_ref`. A new name with the same reference is a rename, and the mirror is kept.

### The users

`user_ids` holds the users in whose catalog the repository is: bare UUIDs in ascending order without repetition.

- Only these users may see the mirror. An empty or absent list means that the users are unknown, and then no user sees
  it. The producer leaves an empty list out.
- The Rust type refuses a repeated or unsorted list.
- The number of entries and of users is not limited by the contract. The message must fit the limit of the broker.

## The acknowledgement

Vault answers a policy version with one `vault.backup_policy.acknowledged.v1` event, whose envelope aggregate is
`backup_policy:<version>`. It states `acknowledged_policy_version`, `outcome`, `reasons` and
`last_applied_policy_version`, the last version Vault had fully applied before this decision.

- The acknowledged version is above zero.
- `rejected` needs at least one reason. `accepted` allows none, and its version is above the last applied one.
- The reason `repository_unknown_in_catalog` names its repository. The reason `policy_version_not_monotonic` must
  not name one.
- A late answer to an old version is valid: `rejected` with `policy_version_not_monotonic`, while the last applied
  version is higher.

## Policy and catalog drift

- A catalog repository that the current policy does not name is out of scope until a later version names it.
  `uncovered_catalog_repositories` lists these.
- An entry that names a repository missing from the catalog is reported, never skipped silently.
  `entries_absent_from_catalog` lists these.
- An exclusion only narrows the mirrored set.

## Schema and Rust type

The JSON Schema is a lower bound. It accepts a zero version, a duplicated repository, users out of order and a
control character in an expression; the Rust type refuses them.

Tests: `crates/backup-contracts/tests/policy.rs`, `crates/backup-contracts/tests/events.rs`,
`crates/backup-contracts/tests/commands.rs`.
