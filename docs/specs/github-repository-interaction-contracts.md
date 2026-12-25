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

A request carries a mode, the exact preview target and an opaque, bounded idempotency key. Another mode is refused. The
mode decides about two more members, and a missing or an unexpected one is refused:

| Mode | Meaning | `account_ref` | `confirmation_evidence_ref` |
|---|---|---|---|
| `metadata` | Bring the repository into the catalog | refused | needed |
| `track` | Also watch it and ask for its backup | refused | needed |
| `star` | Star it at GitHub and ask for its backup | needed | needed |
| `untrack` | Remove the watch of the user; the star stays | refused | refused |
| `unstar` | Remove the star at GitHub | needed | needed |

- `untrack` changes nothing outside Ratatoskr, so it needs no confirmation.
- The JSON Schema marks both members as optional. Only the Rust type knows the rule of the mode.
- The capability document and the preview do not announce `untrack` and `unstar`, because the released clients read both
  as closed lists and would refuse the whole answer. A client offers an undo when the read routes of `ratatoskr-github`
  say `tracked` or `starred`.
- It never carries a GitHub credential, a Telegram callback token payload, a provider error body or mutable policy
  JSON.

## Result

It reports three components: `metadata`, `provider_star` and `desired_backup`. The answer to `untrack` has a fourth,
`watch`. In the answer to every other mode `watch` is absent, because the released clients refuse an unknown member. The
result does not name its mode, so the type cannot check this.

| Status | Component |
|---|---|
| `succeeded` | `metadata`, `provider_star` and `watch` only |
| `accepted` | `desired_backup` only: the change of the policy will be published. It never means that Vault made a backup, or that a backup or a mirror ended |
| `already_applied` | Any |
| `refused`, `failed`, `skipped` | Any, with a closed safe reason code of that status |

- For `untrack` and `unstar`, `metadata` is `skipped` with `not_applicable`.
- For `unstar`, `provider_star` is `succeeded` when the star was removed and `already_applied` when there was none. For
  `untrack`, `watch` says the same about the watch.
- `desired_backup` is `skipped` with `still_held` when the user keeps the repository in another way, for example with a
  star after `untrack`. The policy then stays as it is.
- The aggregate follows from the components, and `watch` counts only when it is there. A success with a refusal or a failure is `partial`, a success without
  one is `succeeded`, and no success is `failed`. `already_applied` and `accepted` count as success; `skipped` counts
  as neither.
- A result whose aggregate contradicts its components is refused. The first three outcomes are always there.

Tests: `crates/github-contracts/tests/repository_interaction.rs`, `crates/github-contracts/tests/repository_undo.rs`.
