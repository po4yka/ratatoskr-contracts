//! The command with which Platform's scheduler starts a synchronization of GitHub accounts.

#![allow(clippy::unwrap_used, reason = "assertions in a test binary")]

use ratatoskr_event_envelope::CommandEnvelope;
use ratatoskr_github_contracts::{GitHubSyncMode, GitHubSyncRequested};
use serde_json::json;

fn message(payload: &serde_json::Value) -> Vec<u8> {
    json!({
        "command_id": "018f0000-0000-7000-8000-000000000d01",
        "command_type": "github.sync.requested.v1",
        "issued_at": "2026-12-24T10:15:00Z",
        "producer": "ratatoskr-platform",
        "aggregate_id": "operation:018f0000-0000-7000-8000-000000000d02",
        "correlation_id": "operation:018f0000-0000-7000-8000-000000000d02",
        "tenant_id": "user:018f0000-0000-7000-8000-000000000005",
        "schema_version": 1,
        "payload": payload
    })
    .to_string()
    .into_bytes()
}

fn read(payload: &serde_json::Value) -> Result<GitHubSyncRequested, String> {
    CommandEnvelope::from_json(&message(payload))
        .unwrap()
        .payload_as()
        .map_err(|error| format!("{error:?}"))
}

#[test]
fn both_modes_travel_in_the_common_command_envelope() {
    for (wire, mode) in [
        ("incremental", GitHubSyncMode::Incremental),
        ("full", GitHubSyncMode::Full),
    ] {
        let payload = json!({ "mode": wire });
        let command = read(&payload).unwrap();
        assert_eq!(command, GitHubSyncRequested { mode });
        assert_eq!(serde_json::to_value(command).unwrap(), payload);
    }
}

#[test]
fn a_payload_without_a_mode_is_refused() {
    assert!(read(&json!({})).unwrap_err().contains("mode"));
}

/// Ignoring the member would synchronize every account when the sender named one.
#[test]
fn a_payload_that_names_one_account_is_refused() {
    let error = read(&json!({ "mode": "full", "account": "example-login" })).unwrap_err();
    assert!(error.contains("account"), "{error}");
}
