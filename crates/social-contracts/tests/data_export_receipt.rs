//! The wire on which Platform delivers a Data Export to Instagram or Threads.

#![allow(clippy::expect_used, reason = "assertions in a test binary")]

use ratatoskr_ai_archive_contracts::platform_receipt;
use ratatoskr_identifiers::EntityRef;
use ratatoskr_operation_contracts::OperationResultKind;
use ratatoskr_social_contracts::data_export_receipt::{
    ARCHIVE_MEDIA_TYPE, CAPABILITIES_PATH, DATA_EXPORT_KIND, HEADER_ARCHIVE_BYTE_SIZE,
    HEADER_ARCHIVE_SHA256, HEADER_CORRELATION_ID, HEADER_OPERATION_ID, HEADER_USER_ID,
    IMPORT_OPERATION_KIND, IMPORT_RESULT_KIND, MAX_ARCHIVE_BYTES, RECEIPT_CAPABILITY, RECEIPT_PATH,
    is_receipt_capability_document, receipt_capability_document,
};
use serde_json::json;

#[test]
fn the_binding_has_the_documented_literals() {
    assert_eq!(RECEIPT_PATH, "/v1/data-exports");
    assert_eq!(ARCHIVE_MEDIA_TYPE, "application/zip");
    assert_eq!(CAPABILITIES_PATH, "/v1/capabilities");
    assert_eq!(RECEIPT_CAPABILITY, "social_export.receipt");
    assert_eq!(IMPORT_OPERATION_KIND, "social_export.import");
    assert_eq!(IMPORT_RESULT_KIND, "social_export.import");
    assert_eq!(DATA_EXPORT_KIND, "data_export");
    assert_eq!(MAX_ARCHIVE_BYTES, 536_870_912);
    assert_eq!(HEADER_USER_ID, "x-ratatoskr-user-id");
    assert_eq!(HEADER_OPERATION_ID, "x-ratatoskr-operation-id");
    assert_eq!(HEADER_ARCHIVE_SHA256, "x-ratatoskr-archive-sha256");
    assert_eq!(HEADER_ARCHIVE_BYTE_SIZE, "x-ratatoskr-archive-byte-size");
    assert_eq!(HEADER_CORRELATION_ID, "x-correlation-id");
}

/// The report of an import must be able to carry both values.
#[test]
fn the_result_satisfies_the_grammar_of_a_report() {
    OperationResultKind::parse(IMPORT_RESULT_KIND).expect("a result kind");
    EntityRef::parse(&format!(
        "{DATA_EXPORT_KIND}:018f0000-0000-7000-8000-000000000901"
    ))
    .expect("a target");
}

#[test]
fn a_capability_document_counts_only_for_its_service_and_its_lane() {
    for (service, other) in [("instagram", "threads"), ("threads", "instagram")] {
        let document = receipt_capability_document(service);
        assert_eq!(
            document,
            json!({"service": service, "capabilities": ["social_export.receipt"]})
        );
        assert!(is_receipt_capability_document(&document, service));
        assert!(!is_receipt_capability_document(&document, other));
    }

    // An importer of AI archives is no receiver of a Data Export, and the other way round.
    let ai_archive = platform_receipt::receipt_capability_document("threads");
    assert!(!is_receipt_capability_document(&ai_archive, "threads"));
    let data_export = receipt_capability_document("threads");
    assert!(!platform_receipt::is_receipt_capability_document(
        &data_export,
        "threads"
    ));

    let wider = json!({"service": "threads", "capabilities": ["other", "social_export.receipt"]});
    assert!(is_receipt_capability_document(&wider, "threads"));
    assert!(!is_receipt_capability_document(
        &json!({"service": "threads", "capabilities": "social_export.receipt"}),
        "threads"
    ));
}
