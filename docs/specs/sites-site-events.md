# Site events

The types `sites/site-event.v1`, which a site's visitors receive, and `sites.draft.changed.v1`. What they mean between
repositories is in `docs/specs/site-live-events.md` and `docs/specs/site-owner-editing.md` of `ratatoskr-workspace`.

- A `release.published` site event carries only `release_id` and `published_at`. Serde and the JSON Schema refuse any
  other member, for example a list of slugs. So a public event has no page list and no source reference.
- `ratatoskr-sites` produces `sites.draft.changed.v1` and `ratatoskr-platform` consumes it. Its schema has no `content`
  and no `path` property.

Tests: `crates/sites-contracts/tests/site_event.rs`, `tools/contractsc/tests/live_message_types.rs`.
