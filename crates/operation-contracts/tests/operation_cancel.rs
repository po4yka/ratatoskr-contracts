//! The command with which Platform asks a service to stop an operation.

#![allow(clippy::unwrap_used, reason = "assertions in a test binary")]

use ratatoskr_event_envelope::CommandEnvelope;
use ratatoskr_operation_contracts::PlatformOperationCancelRequested;
use serde_json::json;

const OPERATION: &str = "018f0000-0000-7000-8000-000000000c02";

#[test]
fn a_cancel_travels_in_the_common_command_envelope() {
    let message = json!({
        "command_id": "018f0000-0000-7000-8000-000000000c01",
        "command_type": "platform.operation.cancel_requested.v1",
        "issued_at": "2026-12-24T10:15:30Z",
        "producer": "ratatoskr-platform",
        "aggregate_id": format!("operation:{OPERATION}"),
        "correlation_id": format!("operation:{OPERATION}"),
        "tenant_id": "user:018f0000-0000-7000-8000-000000000005",
        "schema_version": 1,
        "payload": { "operation_id": OPERATION }
    });
    let envelope = CommandEnvelope::from_json(message.to_string().as_bytes()).unwrap();
    let cancel: PlatformOperationCancelRequested = envelope.payload_as().unwrap();

    assert_eq!(cancel.operation_id.to_string(), OPERATION);
    assert!(cancel.extensions.is_empty());
    assert_eq!(cancel.operation_id.as_entity_ref(), envelope.aggregate_id);

    let mut written = envelope.clone();
    written.set_payload(&cancel).unwrap();
    assert_eq!(serde_json::to_value(written).unwrap(), message);
}

#[test]
fn an_unknown_member_survives_a_relay() {
    let payload = json!({ "operation_id": OPERATION, "future_member": "kept" });
    let cancel: PlatformOperationCancelRequested = serde_json::from_value(payload.clone()).unwrap();
    assert_eq!(serde_json::to_value(cancel).unwrap(), payload);
}
