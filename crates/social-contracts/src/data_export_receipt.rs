//! The loopback receipt on which Platform's Edge delivers a Data Export of the user to
//! `ratatoskr-instagram` or `ratatoskr-threads`.
//!
//! Not a registered wire message: these are the literals that both sides of an HTTP hop must spell
//! alike. `contracts.toml` and `schemas/` do not describe this module. The rules of the wire are in
//! `docs/specs/social-data-export-receipt.md`.
//!
//! The claim headers, the media type and the probe path are those of the AI archives, so they come
//! from [`platform_receipt`]. There is no device claim here.

use ratatoskr_ai_archive_contracts::platform_receipt;
pub use ratatoskr_ai_archive_contracts::platform_receipt::{
    ARCHIVE_MEDIA_TYPE, CAPABILITIES_PATH, HEADER_ARCHIVE_BYTE_SIZE, HEADER_ARCHIVE_SHA256,
    HEADER_CORRELATION_ID, HEADER_OPERATION_ID, HEADER_USER_ID,
};

/// Path of the receipt route on the listener of the receiver.
pub const RECEIPT_PATH: &str = "/v1/data-exports";

/// The capability that a receiver advertises while the receipt route is mounted.
pub const RECEIPT_CAPABILITY: &str = "social_export.receipt";

/// Kind of the operation that Platform creates for one upload.
pub const IMPORT_OPERATION_KIND: &str = "social_export.import";

/// Result kind of a finished import. Its target is `data_export:<uuid>`; see [`DATA_EXPORT_KIND`].
pub const IMPORT_RESULT_KIND: &str = "social_export.import";

/// Entity kind of the target of an import result. The UUID is the identity of the data export at
/// the receiver.
pub const DATA_EXPORT_KIND: &str = "data_export";

/// Largest archive that Platform delivers, in bytes (512 MiB).
pub const MAX_ARCHIVE_BYTES: u64 = 536_870_912;

/// The capability document of a receiver:
/// `{"service": <service>, "capabilities": ["social_export.receipt"]}`.
///
/// `service` is the Edge route name, `instagram` or `threads`.
#[must_use]
pub fn receipt_capability_document(service: &str) -> serde_json::Value {
    platform_receipt::capability_document(service, RECEIPT_CAPABILITY)
}

/// Whether `document` says that `service` receives Data Exports now. Further capabilities and
/// unknown members are tolerated.
#[must_use]
pub fn is_receipt_capability_document(document: &serde_json::Value, service: &str) -> bool {
    platform_receipt::is_capability_document(document, service, RECEIPT_CAPABILITY)
}
