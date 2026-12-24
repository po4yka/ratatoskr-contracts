//! The command with which Platform asks a service to stop an operation.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "assertions in a test binary; the index writes into a value the test built"
)]

use ratatoskr_event_envelope::CommandPayload as _;
use ratatoskr_operation_contracts::{
    PlatformOperationCancelRequested, PlatformOperationCancelRequestedPayload,
};
use serde_json::json;

const OPERATION: &str = "018f0000-0000-7000-8000-000000000c02";

/// The members `Command::envelope` of `ratatoskr-platform/crates/eventing` writes for a cancel, in
/// the order in which a `jsonb` outbox column returns them: by key length, then by key.
fn published() -> serde_json::Value {
    json!({
        "payload": { "requested_at": "2026-12-24T10:15:30.123456789Z" },
        "tenant_id": "user:018f0000-0000-7000-8000-000000000005",
        "command_id": "018f0000-0000-7000-8000-000000000c01",
        "command_type": "platform.operation.cancel_requested.v1",
        "operation_id": OPERATION,
        "requested_at": "2026-12-24T10:15:30.123456789Z",
        "correlation_id": "correlation:018f0000-0000-7000-8000-000000000c03",
        "idempotency_key": OPERATION
    })
}

fn decode(value: serde_json::Value) -> Result<PlatformOperationCancelRequested, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

#[test]
fn the_published_message_decodes_and_loses_nothing() {
    let command = decode(published()).expect("Platform's message decodes");

    assert_eq!(command.operation_id.to_string(), OPERATION);
    assert_eq!(
        command.tenant_id.to_string(),
        "user:018f0000-0000-7000-8000-000000000005"
    );
    assert!(command.extensions.is_empty() && command.payload.extensions.is_empty());
    assert_eq!(serde_json::to_value(&command).unwrap(), published());
    assert_eq!(
        PlatformOperationCancelRequestedPayload::COMMAND_TYPE,
        "platform.operation.cancel_requested.v1"
    );
}

#[test]
fn a_message_that_is_not_a_cancel_of_its_own_operation_is_refused() {
    let with = |member: &str, value: serde_json::Value| {
        let mut message = published();
        message[member] = value;
        decode(message).expect_err("the message must be refused")
    };

    assert!(
        with("command_type", json!("content.capture.requested.v1"))
            .contains("expected command type `platform.operation.cancel_requested.v1`")
    );
    assert!(
        with(
            "idempotency_key",
            json!("018f0000-0000-7000-8000-000000000c09")
        )
        .contains("idempotency_key must equal operation_id")
    );
}

#[test]
fn every_member_platform_writes_is_required() {
    for member in published().as_object().unwrap().keys() {
        let mut message = published();
        message.as_object_mut().unwrap().remove(member);
        let error = decode(message).expect_err("a missing member must be refused");
        assert!(error.contains(member.as_str()), "{member}: {error}");
    }
}

#[test]
fn an_unknown_member_survives_a_relay() {
    let mut message = published();
    message["future_member"] = json!("kept");
    let command = decode(message.clone()).expect("an additive member is accepted");
    assert_eq!(serde_json::to_value(&command).unwrap(), message);
}
