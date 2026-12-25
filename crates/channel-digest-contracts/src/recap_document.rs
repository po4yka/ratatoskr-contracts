//! The recap document that Knowledge stores and `ratatoskr-channel-digests` relays inside
//! [`ChannelDigestResultView`](crate::ChannelDigestResultView), and the cited sources beside it.

use ratatoskr_identifiers::{Extensions, WireTimestamp, wire_string_newtype};

use crate::{
    ChannelDigestContractError, ChannelDigestRecapCoverage, ChannelUsername, OutputLanguage,
};

wire_string_newtype! {
    /// Reference of one immutable post revision that a recap cites,
    /// `channel-post-revision:<uuid>`. The manifest calls the same value `revision_ref`.
    pub struct ChannelDigestCitation {
        pattern  = r"^channel-post-revision:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$",
        max_len  = 58,
        examples = ["channel-post-revision:018f0000-0000-7000-8000-000000000b01"],
    }
}

wire_string_newtype! {
    /// Public address of one post, `https://t.me/<username>/<message_id>`, without a query or a
    /// fragment. The post can be gone from Telegram.
    pub struct ChannelPostLink {
        pattern  = r"^https://t\.me/[a-z][a-z0-9_]{4,31}/[1-9][0-9]{0,18}$",
        max_len  = 65,
        examples = ["https://t.me/example_channel/1234"],
    }
}

wire_string_newtype! {
    /// Something that a reader of a recap should know, without content.
    ///
    /// Knowledge writes `partial_acquisition`, `context_omitted_sources`, `conflicting_sources`,
    /// `edited_sources` and `limited_evidence`.
    ///
    /// Open on purpose: Knowledge owns the vocabulary, and a consumer shows an unrecognized
    /// warning in a generic way.
    pub struct ChannelDigestRecapWarning {
        pattern  = r"^[a-z][a-z0-9_]{0,63}$",
        max_len  = 64,
        examples = ["partial_acquisition", "limited_evidence"],
    }
}

/// One topic of a recap.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct ChannelDigestRecapTopic {
    /// Name of the topic, 1 to 80 characters.
    #[schemars(length(min = 1, max = 80))]
    pub label: String,

    /// What the cited posts say about it, 1 to 400 characters.
    #[schemars(length(min = 1, max = 400))]
    pub summary: String,

    /// The 1 to 10 revisions that the summary rests on.
    #[schemars(length(min = 1, max = 10))]
    pub citations: Vec<ChannelDigestCitation>,

    /// Unknown-but-preserved additive fields.
    #[serde(flatten)]
    pub extensions: Extensions,
}

/// One item of a recap that stands out.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct ChannelDigestRecapNotableItem {
    /// Title of the item, 1 to 160 characters.
    #[schemars(length(min = 1, max = 160))]
    pub title: String,

    /// What the cited posts say about it, 1 to 320 characters.
    #[schemars(length(min = 1, max = 320))]
    pub summary: String,

    /// The 1 to 10 revisions that the summary rests on.
    #[schemars(length(min = 1, max = 10))]
    pub citations: Vec<ChannelDigestCitation>,

    /// Unknown-but-preserved additive fields.
    #[serde(flatten)]
    pub extensions: Extensions,
}

/// The recap of a digest result, written by Knowledge.
///
/// The digest service relays it after checking its identity and digest against the stored
/// completion fact. The texts are generated from public posts and are untrusted. The further
/// members that Knowledge stores, such as its contract, prompt and context versions and the
/// manifest digest, stay in `extensions`. A length counts characters, not bytes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct ChannelDigestRecapDocument {
    /// Language of the texts, the one that the run asked for.
    pub output_language: OutputLanguage,

    /// Headline, 1 to 160 characters.
    #[schemars(length(min = 1, max = 160))]
    pub headline: String,

    /// Overview of the whole window, 1 to 1600 characters.
    #[schemars(length(min = 1, max = 1_600))]
    pub overview: String,

    /// The 1 to 5 topics.
    #[schemars(length(min = 1, max = 5))]
    pub topics: Vec<ChannelDigestRecapTopic>,

    /// At most 5 items that stand out. Can be empty.
    #[schemars(length(max = 5))]
    pub notable_items: Vec<ChannelDigestRecapNotableItem>,

    /// How many of the selected posts the recap is based on.
    pub coverage: ChannelDigestRecapCoverage,

    /// At most 10 warnings. Can be empty.
    #[schemars(length(max = 10))]
    pub warnings: Vec<ChannelDigestRecapWarning>,

    /// Unknown-but-preserved additive fields.
    #[serde(flatten)]
    pub extensions: Extensions,
}

impl ChannelDigestRecapDocument {
    /// Checks the documented bounds of every text and every list. Decoding runs it.
    ///
    /// # Errors
    ///
    /// Returns [`ChannelDigestContractError::RecapBounds`] for a text or a list outside them.
    pub fn validate(&self) -> Result<(), ChannelDigestContractError> {
        let text = |value: &str, max: usize| (1..=max).contains(&value.chars().count());
        let cited = |citations: &[ChannelDigestCitation]| (1..=10).contains(&citations.len());
        let within = text(&self.headline, 160)
            && text(&self.overview, 1_600)
            && (1..=5).contains(&self.topics.len())
            && self.notable_items.len() <= 5
            && self.warnings.len() <= 10
            && self.topics.iter().all(|topic| {
                text(&topic.label, 80) && text(&topic.summary, 400) && cited(&topic.citations)
            })
            && self.notable_items.iter().all(|item| {
                text(&item.title, 160) && text(&item.summary, 320) && cited(&item.citations)
            });
        if within {
            Ok(())
        } else {
            Err(ChannelDigestContractError::RecapBounds)
        }
    }

    /// Every citation of the topics and then of the notable items, with repetitions.
    pub fn citations(&self) -> impl Iterator<Item = &ChannelDigestCitation> {
        let topics = self.topics.iter().flat_map(|topic| &topic.citations);
        let items = self.notable_items.iter().flat_map(|item| &item.citations);
        topics.chain(items)
    }
}

#[derive(serde::Deserialize)]
struct ChannelDigestRecapDocumentWire {
    output_language: OutputLanguage,
    headline: String,
    overview: String,
    topics: Vec<ChannelDigestRecapTopic>,
    notable_items: Vec<ChannelDigestRecapNotableItem>,
    coverage: ChannelDigestRecapCoverage,
    warnings: Vec<ChannelDigestRecapWarning>,
    #[serde(flatten)]
    extensions: Extensions,
}

impl<'de> serde::Deserialize<'de> for ChannelDigestRecapDocument {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = ChannelDigestRecapDocumentWire::deserialize(deserializer)?;
        let recap = Self {
            output_language: wire.output_language,
            headline: wire.headline,
            overview: wire.overview,
            topics: wire.topics,
            notable_items: wire.notable_items,
            coverage: wire.coverage,
            warnings: wire.warnings,
            extensions: wire.extensions,
        };
        recap.validate().map_err(serde::de::Error::custom)?;
        Ok(recap)
    }
}

/// Where one cited post revision comes from. It never carries the text of the post.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct ChannelDigestCitedSource {
    /// The cited revision, spelled as in the recap.
    pub citation: ChannelDigestCitation,

    /// Public username of the channel that published the post.
    pub channel_username: ChannelUsername,

    /// Instant of publication according to Telegram.
    pub published_at: WireTimestamp,

    /// Public address of the post.
    pub public_link: ChannelPostLink,

    /// Unknown-but-preserved additive fields.
    #[serde(flatten)]
    pub extensions: Extensions,
}
