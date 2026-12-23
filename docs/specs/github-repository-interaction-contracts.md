# GitHub repository interaction contracts

The requests and results with which `ratatoskr-telegram` previews a GitHub repository and asks `ratatoskr-github` to
act on it. All shapes are strict: an unknown member is refused.

## Preview

- The request carries one canonical `https://github.com/<owner>/<name>` URL.
- The response carries the positive numeric GitHub id, separately from the current `owner/name` and the canonical
  URL. It also has an optional description, the star count (not negative), an optional primary language, an
  optional account reference and the available actions.
- An invalid URL, id, count or over-long string is refused. An absent optional value stays absent.

## Action

- Modes are `metadata`, `track` and `star`. Another mode is refused.
- A request carries the exact preview target, a confirmation evidence reference and an idempotency key, both opaque
  and bounded.
- `star` needs an account reference. `metadata` and `track` must not have one.
- It never carries a GitHub credential, a Telegram callback token payload, a provider error body or mutable policy
  JSON.

## Result

It reports three components: `metadata`, `provider_star` and `desired_backup`.

| Status | Component |
|---|---|
| `succeeded` | `metadata` and `provider_star` only |
| `accepted` | `desired_backup` only: the policy will be published, Vault has verified nothing yet |
| `already_applied` | Any |
| `refused`, `failed`, `skipped` | Any, with a closed safe reason code of that status |

- The aggregate follows from the components. A success with a refusal or a failure is `partial`, a success without
  one is `succeeded`, and no success is `failed`. `already_applied` and `accepted` count as success; `skipped` counts
  as neither.
- A result whose aggregate contradicts its components is refused. The three outcomes are always kept.

Tests: `crates/github-contracts/tests/repository_interaction.rs`.
