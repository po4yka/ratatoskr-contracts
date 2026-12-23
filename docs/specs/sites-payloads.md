# Site payloads

The types behind site publication: `sites/site-manifest.v1`, `sites/release.v1`, `sites/page.v1`,
`sites.release.build_requested.v1`, `sites.release.published.v1` and `platform.site_approval.changed.v1`. What they mean
between repositories is in `docs/specs/site-publications.md` and `docs/specs/site-manifest.md` of
`ratatoskr-workspace`.

## Site manifest

- Serde and the JSON Schema both refuse an unknown key, an unknown capability, a second hostname, and a site id
  outside 3 to 40 lowercase ASCII letters, digits and `-`.
- The JSON Schema error points at the refused key.
- In `fixtures/sites/site-manifest/`, each `valid-*` file passes both layers and each `invalid-*` file fails both on the
  key that its name states.

## Release and page

Every valid release and page fixture decodes and encodes back to the same canonical JSON.

## Producers and consumers

| Message | Producer | Consumer |
|---|---|---|
| `sites.release.build_requested.v1` | `ratatoskr-platform` | `ratatoskr-sites` |
| `platform.site_approval.changed.v1` | `ratatoskr-platform` | `ratatoskr-sites` |
| `sites.release.published.v1` | `ratatoskr-sites` | `ratatoskr-platform` |

- `ratatoskr-sites` also consumes `notes.file.changed.v1` and `notes.vault.disconnected.v1`.
- The schema of `sites.release.published.v1` has no title, slug or path property.

Tests: `tools/contractsc/tests/sites_fixtures.rs`, `tools/contractsc/tests/live_message_types.rs`.
