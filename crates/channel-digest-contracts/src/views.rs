//! Owner read-API views served by `ratatoskr-channel-digests` and consumed by Platform's typed
//! loopback client (XR-021 CONTRACTS.md S08).
//!
//! The routes are `GET /v1/subscriptions`, `GET /v1/results` and `GET /v1/results/{result_id}`
//! on the digest service's API listener; every request carries the service bearer and the owner
//! header documented in `docs/CHANNEL_DIGEST_MANIFEST.md`. Listings take `page_size` from 1 to
//! 100 (default 50) and the `cursor` of the page before, are scoped to the caller, and list the
//! newest first. Summaries never carry recap content: a recap is fetched through [`ChannelDigestResultView`] only.

use std::collections::BTreeSet;

use ratatoskr_identifiers::{ContentDigest, Extensions, WireTimestamp, wire_string_newtype};

use crate::{
    ChannelDigestCitation, ChannelDigestCitedSource, ChannelDigestContractError,
    ChannelDigestRecapDocument, ChannelDigestResultId, ChannelDigestRunId,
    ChannelDigestSubscriptionId, ChannelUsername, DigestWindow, OutputLanguage,
};

wire_string_newtype! {
    /// Content-free operational class explaining why a digest run or result failed, such as
    /// `provider_unavailable` or `manifest_invalid`.
    ///
    /// Open on purpose: the digest service owns the vocabulary and a consumer treats an
    /// unrecognized class as opaque display text.
    pub struct ChannelDigestFailureClass {
        pattern  = r"^[a-z][a-z0-9_.-]{0,63}$",
        max_len  = 64,
        examples = ["provider_unavailable", "manifest_invalid"],
    }
}

wire_string_newtype! {
    /// Opaque continuation of a listing. Only the digest service reads what is inside.
    pub struct ChannelDigestPageCursor {
        pattern  = r"^[A-Za-z0-9_-]{1,512}$",
        max_len  = 512,
        examples = ["MjAyNi0wOC0yNlQwNjowMDowMFo"],
    }
}

/// What started a digest run. The words are the `kind` of
/// [`ChannelDigestRunTrigger`](crate::ChannelDigestRunTrigger).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ChannelDigestRunTriggerKind {
    /// The user asked for the digest.
    OnDemand,
    /// The schedule of the digests was due.
    Scheduled,
}

/// What Telegram last answered about the channel of a subscription.
///
/// It is a state of the subscription and not of the channel: only the runs of its owner count. A
/// failure or a delay of Telegram keeps an earlier answer. Closed on purpose: a client branches on
/// it to tell the user whether the username has to be corrected.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ChannelReadState {
    /// No run of the owner has asked Telegram yet.
    NotReadYet,
    /// Telegram resolved the name to a public channel. Its posts can still have failed to load.
    Available,
    /// Telegram knows no public channel with this username.
    NotFound,
    /// Every request failed or was delayed, and Telegram has never answered for this subscription.
    Unavailable,
}

/// How a digest result ended.
///
/// Closed on purpose: a client branches on it to decide whether a recap exists, and an
/// unrecognized outcome must stop processing instead of being read as a success.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ChannelDigestOutcome {
    /// Every selected source entered the recap.
    Completed,
    /// A recap exists, but some selected sources were omitted from it.
    Partial,
    /// No recap exists; `safe_failure_class` says why.
    Failed,
}

/// One owner subscription to a public channel.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct ChannelDigestSubscriptionView {
    /// Identity of the subscription.
    pub subscription_id: ChannelDigestSubscriptionId,

    /// Canonical public channel username the owner subscribed to.
    pub channel_username: ChannelUsername,

    /// Whether the subscription currently feeds digest runs.
    pub enabled: bool,

    /// What Telegram last answered about the channel.
    pub read_state: ChannelReadState,

    /// Instant of the stored state, by the clock of the digest service. A later failure does not
    /// move the instant of an answer. Absent exactly for `not_read_yet`; decoding refuses any other
    /// combination.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_state_at: Option<WireTimestamp>,

    /// Unknown-but-preserved additive fields.
    #[serde(flatten)]
    pub extensions: Extensions,
}

impl ChannelDigestSubscriptionView {
    /// Checks that `read_state_at` is absent exactly for `not_read_yet`. Decoding runs it.
    ///
    /// # Errors
    ///
    /// Returns [`ChannelDigestContractError::ReadStateMismatch`] for any other combination.
    pub fn validate(&self) -> Result<(), ChannelDigestContractError> {
        if (self.read_state == ChannelReadState::NotReadYet) == self.read_state_at.is_none() {
            Ok(())
        } else {
            Err(ChannelDigestContractError::ReadStateMismatch)
        }
    }
}

#[derive(serde::Deserialize)]
struct ChannelDigestSubscriptionViewWire {
    subscription_id: ChannelDigestSubscriptionId,
    channel_username: ChannelUsername,
    enabled: bool,
    read_state: ChannelReadState,
    #[serde(default)]
    read_state_at: Option<WireTimestamp>,
    #[serde(flatten)]
    extensions: Extensions,
}

impl<'de> serde::Deserialize<'de> for ChannelDigestSubscriptionView {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = ChannelDigestSubscriptionViewWire::deserialize(deserializer)?;
        let view = Self {
            subscription_id: wire.subscription_id,
            channel_username: wire.channel_username,
            enabled: wire.enabled,
            read_state: wire.read_state,
            read_state_at: wire.read_state_at,
            extensions: wire.extensions,
        };
        view.validate().map_err(serde::de::Error::custom)?;
        Ok(view)
    }
}

/// Response of `GET /v1/subscriptions`: the owner's subscriptions, newest first.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct ChannelDigestSubscriptionPage {
    /// The subscriptions in this page.
    pub subscriptions: Vec<ChannelDigestSubscriptionView>,

    /// Cursor of the next page, sent back as `cursor`. Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<ChannelDigestPageCursor>,

    /// Unknown-but-preserved additive fields.
    #[serde(flatten)]
    pub extensions: Extensions,
}

/// One entry of the result listing: linkage and outcome only, never recap content.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct ChannelDigestResultSummary {
    /// Identity of the result.
    pub result_id: ChannelDigestResultId,

    /// The digest run the result belongs to.
    pub run_id: ChannelDigestRunId,

    /// How the result ended.
    pub outcome: ChannelDigestOutcome,

    /// Why a failed result failed. Present exactly for failed results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safe_failure_class: Option<ChannelDigestFailureClass>,

    /// Closed-open publication window that the run covered.
    pub window: DigestWindow,

    /// Language that the run asked for, also when the result failed.
    pub output_language: OutputLanguage,

    /// What started the run.
    pub trigger: ChannelDigestRunTriggerKind,

    /// Instant the digest service recorded the result, on its own clock.
    pub created_at: WireTimestamp,

    /// Unknown-but-preserved additive fields.
    #[serde(flatten)]
    pub extensions: Extensions,
}

/// Response of `GET /v1/results`: the owner's results, newest first, summaries only.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct ChannelDigestResultPage {
    /// The result summaries in this page.
    pub results: Vec<ChannelDigestResultSummary>,

    /// Cursor of the next page, sent back as `cursor`. Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<ChannelDigestPageCursor>,

    /// Unknown-but-preserved additive fields.
    #[serde(flatten)]
    pub extensions: Extensions,
}

/// Response of `GET /v1/results/{result_id}`.
///
/// A completed or partial result carries the local linkage and the Knowledge-owned recap, which
/// the digest service returns only after the analysis identity and digest match the stored
/// completion fact. A failed result is local and has none of it: only the members of a
/// summary, with `safe_failure_class`. Absent optionals are not serialized.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct ChannelDigestResultView {
    /// Identity of the result.
    pub result_id: ChannelDigestResultId,

    /// The digest run the result belongs to.
    pub run_id: ChannelDigestRunId,

    /// How the result ended.
    pub outcome: ChannelDigestOutcome,

    /// Closed-open publication window that the run covered.
    pub window: DigestWindow,

    /// Language that the run asked for, also when the result failed.
    pub output_language: OutputLanguage,

    /// What started the run.
    pub trigger: ChannelDigestRunTriggerKind,

    /// Instant the digest service recorded the result, on its own clock.
    pub created_at: WireTimestamp,

    /// Knowledge's analysis identity of the recap, a bare canonical UUID. Absent for a failed
    /// result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recap_id: Option<uuid::Uuid>,

    /// Number of sources that went into the context of the recap, the same as
    /// `coverage.included_count`. It is not the number of citations. Absent for a failed result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub citation_count: Option<u16>,

    /// SHA-256 identity of the stored recap result. Absent for a failed result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_digest: Option<ContentDigest>,

    /// The recap itself, written by Knowledge. Absent for a failed result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recap: Option<ChannelDigestRecapDocument>,

    /// One entry for each cited revision that the digest service still knows, however often the recap
    /// cites it. A reader must accept a citation without an entry. The order has no meaning. Absent
    /// for a failed result.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 100))]
    pub sources: Vec<ChannelDigestCitedSource>,

    /// Why a failed result failed. Present exactly for failed results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safe_failure_class: Option<ChannelDigestFailureClass>,

    /// Unknown-but-preserved additive fields.
    #[serde(flatten)]
    pub extensions: Extensions,
}

impl ChannelDigestResultView {
    /// Checks that each entry of `sources` explains a cited revision, and that none is repeated. The
    /// digest service runs it before it answers; decoding does not. A cited revision without a
    /// source is no error.
    ///
    /// # Errors
    ///
    /// Returns [`ChannelDigestContractError::SourcesMismatch`] when a source is repeated or not
    /// cited.
    pub fn validate(&self) -> Result<(), ChannelDigestContractError> {
        let citations = self
            .recap
            .iter()
            .flat_map(ChannelDigestRecapDocument::citations);
        let mut unexplained: BTreeSet<&str> =
            citations.map(ChannelDigestCitation::as_str).collect();
        // Each source takes its citation out, so a second one for the same revision finds none.
        if self
            .sources
            .iter()
            .all(|source| unexplained.remove(source.citation.as_str()))
        {
            Ok(())
        } else {
            Err(ChannelDigestContractError::SourcesMismatch)
        }
    }
}
