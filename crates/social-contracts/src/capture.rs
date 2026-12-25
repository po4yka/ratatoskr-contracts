//! The explicit social-capture command payload.

use ratatoskr_event_envelope::CommandPayload;
use ratatoskr_identifiers::{ContentDigest, Extensions, OperationId, WireTimestamp};

use crate::{AcquisitionMethod, PostPermalink, PostText, SavedAuthority};

/// The social owner to which Platform routes an explicit capture.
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
pub enum SocialCaptureProvider {
    /// X owns the permalink.
    X,
    /// Instagram owns the permalink.
    Instagram,
    /// Threads owns the permalink.
    Threads,
}

impl SocialCaptureProvider {
    /// The provider-specific command subject suffix used for broker routing.
    #[must_use]
    pub const fn command_subject(self) -> &'static str {
        match self {
            Self::X => "x.capture.requested.v1",
            Self::Instagram => "instagram.capture.requested.v1",
            Self::Threads => "threads.capture.requested.v1",
        }
    }
}

/// Payload for a Platform-to-social-owner explicit public-permalink capture.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct SocialCaptureRequested {
    /// Long-running operation Platform created for this user action.
    pub operation_id: OperationId,
    /// Stable digest of the user intent for domain-level idempotency.
    pub idempotency_key: ContentDigest,
    /// The original public HTTPS permalink the user captured.
    pub original_permalink: PostPermalink,
    /// Instant the user captured the permalink: by the clock of the browser extension for
    /// `browser_extension`, and by the clock of Platform when it accepted a `sent_link`.
    pub captured_at: WireTimestamp,
    /// The service that owns acquisition for this social provider.
    pub provider: SocialCaptureProvider,
    /// How the user sent the permalink: `browser_extension` or `sent_link`. The owner refuses every
    /// other method on this lane.
    pub acquisition: AcquisitionMethod,
    /// This lane never claims native provider Saved/bookmark authority.
    pub saved_authority: SavedAuthority,
    /// Plain text of the captured post, as the browser of the user showed it at `captured_at`.
    /// Omitted when there is none.
    ///
    /// The device of the user states it, not the provider. It holds no comments, no markup and
    /// nothing else of the page. Only a `browser_extension` capture carries it. The type does not
    /// check that; the owner does. Platform sends it only to Instagram and Threads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<PostText>,
    /// Unknown-but-preserved additive payload members.
    #[serde(flatten)]
    pub extensions: Extensions,
}

impl CommandPayload for SocialCaptureRequested {
    const COMMAND_TYPE: &'static str = "social.capture.requested.v1";
}
