//! Document IR version one.

use std::collections::BTreeSet;
use std::fmt;

use ratatoskr_identifiers::{BlobRef, BlockId, ContentDigest, DocumentId, wire_string_newtype};

wire_string_newtype! {
    /// URI from which the document was extracted.
    pub struct DocumentAddress {
        pattern  = r"^[a-z][a-z0-9+.-]{1,31}:[^ \x09-\x0d]{1,2015}$",
        max_len  = 2048,
        examples = ["document:fixture-source"],
    }
}

wire_string_newtype! {
    /// BCP 47 language tag asserted for the document.
    pub struct LanguageTag {
        pattern  = r"^[A-Za-z]{2,8}(-[A-Za-z0-9]{1,8})*$",
        max_len  = 63,
        examples = ["en", "en-US"],
    }
}

wire_string_newtype! {
    /// Extraction strategy that produced the normalized blocks.
    pub struct ExtractionStrategy {
        pattern  = r"^[a-z][a-z0-9_]{0,63}$",
        max_len  = 64,
        examples = ["semantic_article", "readability"],
    }
}

/// Canonical Document IR version one.
///
/// The shape is the shared intersection between Extractor and Knowledge. Rendered Markdown,
/// quality-scoring diagnostics and service-private storage fields are deliberately absent.
///
/// # Content hashing
///
/// `content_digest` is SHA-256 over the UTF-8 bytes of the repository's canonical JSON rendering
/// of blocks with their identifiers omitted. Block order, discriminants and text are significant;
/// identity, source address, title, language, block identifiers and provenance are not. A producer
/// does not rewrite extracted text after it enters a block.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Document {
    /// Stable identity assigned to the normalized document.
    pub document_id: DocumentId,

    /// URI from which the source was acquired.
    pub source_address: DocumentAddress,

    /// Digest of the normalized document content.
    pub content_digest: ContentDigest,

    /// Extracted title. Absent when the source provides no usable title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,

    /// Document language. Absent when it cannot be determined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<LanguageTag>,

    /// Typed content blocks in reading order.
    pub blocks: Vec<DocumentBlock>,

    /// Block-addressable evidence that identifies the stored source and extraction strategy.
    pub provenance: Vec<DocumentProvenance>,
}

impl Document {
    /// Verifies cross-block invariants of this immutable Document IR revision.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentValidationError::DuplicateBlockIdentifier`] when two blocks use the same
    /// stable identifier, [`DocumentValidationError::EmptyList`] for a list without an item,
    /// [`DocumentValidationError::EmptyTable`] for a table without a cell, and
    /// [`DocumentValidationError::RaggedTable`] for a row whose width differs from the table's.
    pub fn validate(&self) -> Result<(), DocumentValidationError> {
        let mut identifiers = BTreeSet::new();
        for block in &self.blocks {
            let block_id = match block {
                DocumentBlock::Heading { block_id, .. }
                | DocumentBlock::Paragraph { block_id, .. }
                | DocumentBlock::Code { block_id, .. }
                | DocumentBlock::Quote { block_id, .. } => *block_id,
                DocumentBlock::List {
                    block_id, items, ..
                } => {
                    if items.is_empty() {
                        return Err(DocumentValidationError::EmptyList(*block_id));
                    }
                    *block_id
                }
                DocumentBlock::Table {
                    block_id,
                    header,
                    rows,
                } => {
                    validate_table(*block_id, header, rows)?;
                    *block_id
                }
            };
            if !identifiers.insert(block_id) {
                return Err(DocumentValidationError::DuplicateBlockIdentifier(block_id));
            }
        }
        Ok(())
    }
}

/// Checks that a table has a cell and that every row is as wide as the header, or as the first row
/// when the header is empty.
fn validate_table(
    block_id: BlockId,
    header: &[String],
    rows: &[Vec<String>],
) -> Result<(), DocumentValidationError> {
    let expected = if header.is_empty() {
        rows.first().map_or(0, Vec::len)
    } else {
        header.len()
    };
    if expected == 0 {
        return Err(DocumentValidationError::EmptyTable(block_id));
    }
    for (row_index, row) in rows.iter().enumerate() {
        if row.len() != expected {
            return Err(DocumentValidationError::RaggedTable {
                block_id,
                row_index,
                expected,
                actual: row.len(),
            });
        }
    }
    Ok(())
}

impl<'de> serde::Deserialize<'de> for Document {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let document: Self = DocumentWire::deserialize(deserializer).map(Into::into)?;
        document.validate().map_err(serde::de::Error::custom)?;
        Ok(document)
    }
}

/// The wire shape validated before it becomes a [`Document`].
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DocumentWire {
    document_id: DocumentId,
    source_address: DocumentAddress,
    content_digest: ContentDigest,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    language: Option<LanguageTag>,
    blocks: Vec<DocumentBlock>,
    provenance: Vec<DocumentProvenance>,
}

impl From<DocumentWire> for Document {
    fn from(value: DocumentWire) -> Self {
        Self {
            document_id: value.document_id,
            source_address: value.source_address,
            content_digest: value.content_digest,
            title: value.title,
            language: value.language,
            blocks: value.blocks,
            provenance: value.provenance,
        }
    }
}

/// An invariant failure in immutable Document IR.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DocumentValidationError {
    /// Two blocks in one immutable document revision have the same identifier.
    DuplicateBlockIdentifier(BlockId),
    /// The list with this identifier has no item.
    EmptyList(BlockId),
    /// The table with this identifier has neither a header cell nor a row cell.
    EmptyTable(BlockId),
    /// A table row has another number of cells than the header, or than the first row when the
    /// header is empty.
    RaggedTable {
        /// The table.
        block_id: BlockId,
        /// Zero-based index of the row in `rows`.
        row_index: usize,
        /// The width of the table, in cells.
        expected: usize,
        /// The width of the row, in cells.
        actual: usize,
    },
}

impl fmt::Display for DocumentValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateBlockIdentifier(block_id) => {
                write!(formatter, "duplicate block identifier: {block_id}")
            }
            Self::EmptyList(block_id) => write!(formatter, "a list has no item: {block_id}"),
            Self::EmptyTable(block_id) => write!(formatter, "a table has no cell: {block_id}"),
            Self::RaggedTable {
                block_id,
                row_index,
                expected,
                actual,
            } => write!(
                formatter,
                "table row {row_index} has {actual} cells, expected {expected}: {block_id}"
            ),
        }
    }
}

impl std::error::Error for DocumentValidationError {}

/// One typed block in document reading order.
///
/// The variant set and its fields grow only through the block-kind extension procedure
/// recorded in ADR-0011 (`docs/adr/0011-document-ir-block-kinds.md`):
/// the producer proposes with a landed extraction path, the consumer accepts by naming a
/// consumption site, and readers reject kinds they do not know at both layers.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum DocumentBlock {
    /// A section heading.
    Heading {
        /// Stable typed identity within this immutable document revision.
        block_id: BlockId,
        /// Source heading level.
        level: u8,
        /// Heading text.
        text: String,
    },
    /// A paragraph of prose.
    Paragraph {
        /// Stable typed identity within this immutable document revision.
        block_id: BlockId,
        /// Paragraph text.
        text: String,
    },
    /// A list. Nesting is the `depth` of each item, never a block inside a block.
    List {
        /// Stable typed identity within this immutable document revision.
        block_id: BlockId,
        /// Whether the source numbers the top level of the list.
        ordered: bool,
        /// The items in reading order. At least one.
        #[schemars(length(min = 1))]
        items: Vec<DocumentListItem>,
    },
    /// Preformatted source code.
    Code {
        /// Stable typed identity within this immutable document revision.
        block_id: BlockId,
        /// Programming language exactly as the source declares it. It is neither normalized nor
        /// guessed, and it is absent when the source declares none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
        /// The code with every space, tab and line break of the source.
        text: String,
    },
    /// Text that the source quotes.
    Quote {
        /// Stable typed identity within this immutable document revision.
        block_id: BlockId,
        /// Quoted text.
        text: String,
    },
    /// A plain rectangular table: text cells only, without spans, nested blocks or images.
    ///
    /// Every row has as many cells as the header, or as the first row when the header is empty. A
    /// producer pads a short row with empty strings. JSON Schema cannot compare the lengths, so
    /// the Rust type alone enforces this.
    Table {
        /// Stable typed identity within this immutable document revision.
        block_id: BlockId,
        /// Column headings. Empty when the source declares none.
        header: Vec<String>,
        /// The body rows in reading order, each a list of cell texts. The header is not repeated.
        rows: Vec<Vec<String>>,
    },
}

/// One item of a [`DocumentBlock::List`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocumentListItem {
    /// Nesting level of the item: 0 for the top level, one more for each enclosing item.
    pub depth: u8,
    /// Item text, without the marker or the number.
    pub text: String,
}

/// Evidence for how and from which stored bytes a document was extracted.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocumentProvenance {
    /// Zero-based index of the block this evidence describes.
    pub block_index: u32,

    /// Strategy that produced the normalized blocks.
    pub extraction_strategy: ExtractionStrategy,

    /// Content-addressed raw source owned by the extracting service.
    pub source_blob: BlobRef,
}
