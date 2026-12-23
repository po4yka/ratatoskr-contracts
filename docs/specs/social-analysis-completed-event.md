# Social analysis completed event

`knowledge.analysis.completed.v1`, the fact that Knowledge finished analysing one revision of a social source. Its
payload is `SocialSourceAnalysisCompleted` from `ratatoskr-social-contracts`.

- It carries `owner`, `social_source_id`, `content_digest`, `completed_at` and preserved extensions.
- A source service matches it to its own record by `social_source_id` and `content_digest`, and stores no Knowledge
  identifier.
- It never carries model output, prompt text, a raw response or a private Knowledge run id.

Tests: `crates/social-contracts/tests/events.rs`.
