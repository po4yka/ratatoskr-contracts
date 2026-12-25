//! Content-free channel-digest contract errors.

/// A stable reason a channel-digest wire value or payload is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ChannelDigestContractError {
    /// A public channel username does not match the canonical wire grammar.
    #[error("channel username is not canonical")]
    InvalidChannelUsername,
    /// A channel-digest record identity is not a canonical UUID.
    #[error("channel-digest identifier is not canonical")]
    InvalidIdentifier,
    /// A digest window is empty or ordered backwards.
    #[error("digest window must have an exclusive end after its start")]
    InvalidWindowOrder,
    /// A digest window exceeds the first-version seven-day bound.
    #[error("digest window exceeds seven days")]
    WindowTooLong,
    /// A recap source count is outside the inclusive first-version bound 1 through 100.
    #[error("digest source count must be between 1 and 100")]
    InvalidSourceCount,
    /// A recap channel count is outside the inclusive first-version bound 1 through 20.
    #[error("digest channel count must be between 1 and 20")]
    InvalidChannelCount,
    /// A run trigger's authoritative instant differs from the requested window end.
    #[error("digest run trigger instant must equal the window end")]
    TriggerWindowMismatch,
    /// A producer attempted to author an untyped additive member.
    #[error("producer-authored channel-digest extensions must be empty")]
    ProducerExtensionsNotEmpty,
    /// A request names more channels than selected source records.
    #[error("digest channel count cannot exceed source count")]
    ChannelCountExceedsSourceCount,
    /// Completion coverage does not add up to the selected source count.
    #[error("digest coverage counts are inconsistent")]
    InconsistentCoverage,
    /// A completion contains no complete included source record.
    #[error("digest completion must include at least one source")]
    EmptyIncludedCoverage,
    /// A result pointer does not name the declared result identity.
    #[error("digest result reference contradicts result identity")]
    ResultReferenceMismatch,
    /// Manifest bytes are not JSON of the closed canonical manifest shape.
    #[error("the digest manifest encoding is invalid")]
    ManifestEncoding,
    /// Manifest bytes decode, but are not the canonical rendering of the value they contain.
    #[error("the digest manifest is not in canonical form")]
    ManifestIntegrity,
    /// A manifest breaks one of its cross-field rules.
    #[error("the digest manifest breaks a cross-field rule")]
    ManifestInvalid,
    /// A text or a list of a recap document is outside its documented bounds.
    #[error("the digest recap has a text or a list outside its bounds")]
    RecapBounds,
    /// A source of a result view is repeated, not cited or out of order.
    #[error("the digest result sources do not follow the cited revisions")]
    SourcesMismatch,
    /// A subscription has a read instant without a read, or a read without its instant.
    #[error("the digest subscription read state contradicts its instant")]
    ReadStateMismatch,
}
