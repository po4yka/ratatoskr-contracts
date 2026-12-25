//! Browser-originated social capture command contract.

#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "assertions in a test binary"
)]

use ratatoskr_event_envelope::{CommandEnvelope, CommandPayload};
use ratatoskr_identifiers::{ContentDigest, Extensions, OperationId, WireTimestamp};
use ratatoskr_social_contracts::{
    AcquisitionMethod, PostPermalink, PostText, SavedAuthority, SocialCaptureProvider,
    SocialCaptureRequested,
};

const COMMAND: &str = r#"{
  "command_id": "018f0000-0000-7000-8000-000000000001",
  "command_type": "social.capture.requested.v1",
  "issued_at": "2026-08-27T10:00:00Z",
  "producer": "ratatoskr-platform",
  "aggregate_id": "operation:018f0000-0000-7000-8000-000000000002",
  "correlation_id": "operation:018f0000-0000-7000-8000-000000000002",
  "tenant_id": "user:018f0000-0000-7000-8000-000000000003",
  "schema_version": 1,
  "payload": {
    "operation_id": "018f0000-0000-7000-8000-000000000002",
    "idempotency_key": {
      "algorithm": "sha256",
      "hex": "0000000000000000000000000000000000000000000000000000000000000000"
    },
    "original_permalink": "https://x.com/ratatoskr/status/1",
    "captured_at": "2026-08-27T10:00:00Z",
    "provider": "x",
    "acquisition": "browser_extension",
    "saved_authority": "explicit_user_capture"
  }
}
"#;

#[test]
fn round_trips_closed_provenance() {
    for (provider, expected) in [
        ("x", SocialCaptureProvider::X),
        ("instagram", SocialCaptureProvider::Instagram),
        ("threads", SocialCaptureProvider::Threads),
    ] {
        let command = CommandEnvelope::from_json(
            COMMAND
                .replace(
                    "\"provider\": \"x\"",
                    &format!("\"provider\": \"{provider}\""),
                )
                .replace(
                    "https://x.com/ratatoskr/status/1",
                    &format!("https://{provider}.example/ratatoskr/1"),
                )
                .as_bytes(),
        )
        .expect("a canonical command envelope must parse");
        let capture = command
            .payload_as::<SocialCaptureRequested>()
            .expect("the social capture payload must parse");

        assert_eq!(
            SocialCaptureRequested::COMMAND_TYPE,
            "social.capture.requested.v1"
        );
        assert_eq!(capture.provider, expected);
        assert_eq!(capture.acquisition, AcquisitionMethod::BrowserExtension);
        assert_eq!(capture.saved_authority, SavedAuthority::ExplicitUserCapture);

        let serialized = serde_json::to_value(&capture).expect("the payload must serialize");
        for forbidden in [
            "credentials",
            "cookies",
            "browser_session",
            "page_content",
            "saved",
        ] {
            assert!(
                serialized.get(forbidden).is_none(),
                "{forbidden} is not permitted in a browser social-capture payload"
            );
        }
    }
}

#[test]
fn refuses_an_unknown_social_provider() {
    let command = CommandEnvelope::from_json(
        COMMAND
            .replace("\"provider\": \"x\"", "\"provider\": \"mastodon\"")
            .as_bytes(),
    )
    .expect("the outer command envelope does not classify provider names");

    assert!(
        command.payload_as::<SocialCaptureRequested>().is_err(),
        "a provider outside the closed social routing vocabulary must be refused"
    );
}

#[test]
fn maps_each_social_owner_to_its_own_command_subject() {
    assert_eq!(
        SocialCaptureProvider::X.command_subject(),
        "x.capture.requested.v1"
    );
    assert_eq!(
        SocialCaptureProvider::Instagram.command_subject(),
        "instagram.capture.requested.v1"
    );
    assert_eq!(
        SocialCaptureProvider::Threads.command_subject(),
        "threads.capture.requested.v1"
    );
}

/// Platform routes a link by its address, whatever channel the user sent it through.
#[test]
fn a_sent_link_is_an_acquisition_of_its_own() {
    let capture: SocialCaptureRequested = serde_json::from_str(include_str!(
        "../../../fixtures/commands/social.capture.requested.v1/valid/threads-sent-link.json"
    ))
    .expect("the fixture decodes");
    assert_eq!(capture.acquisition, AcquisitionMethod::SentLink);
    assert_eq!(capture.saved_authority, SavedAuthority::ExplicitUserCapture);
}

const WITH_TEXT: &str = include_str!(
    "../../../fixtures/commands/social.capture.requested.v1/valid/instagram-browser-capture-with-text.json"
);
const WITHOUT_TEXT: &str = include_str!(
    "../../../fixtures/commands/social.capture.requested.v1/valid/x-browser-capture.json"
);

fn json(fixture: &str) -> serde_json::Value {
    serde_json::from_str(fixture).expect("the fixture is JSON")
}

/// A text that `PostText` refuses makes the whole command unreadable.
#[test]
fn refuses_a_text_that_is_no_post_text() {
    let decode = |text: &str| {
        let mut wire = json(WITH_TEXT);
        wire.as_object_mut()
            .expect("an object")
            .insert("text".to_owned(), text.into());
        serde_json::from_value::<SocialCaptureRequested>(wire)
    };
    // The limit counts UTF-8 bytes, not characters.
    for refused in [
        "",
        "escape\u{1b}[2J",
        "nul\0",
        &"a".repeat(65_537),
        &"\u{43f}".repeat(32_769),
    ] {
        assert!(decode(refused).is_err(), "{} bytes", refused.len());
    }
    assert!(decode(&"\u{43f}".repeat(32_768)).is_ok());
    // The type does not look for visible characters. Platform leaves such a text out.
    assert!(decode(" \n\t").is_ok());
}

/// A service that has the type from before the member keeps the text and does not fail.
#[test]
fn a_reader_of_the_old_type_keeps_the_text_in_extensions() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct OldCapture {
        operation_id: OperationId,
        idempotency_key: ContentDigest,
        original_permalink: PostPermalink,
        captured_at: WireTimestamp,
        provider: SocialCaptureProvider,
        acquisition: AcquisitionMethod,
        saved_authority: SavedAuthority,
        #[serde(flatten)]
        extensions: Extensions,
    }
    let old: OldCapture = serde_json::from_str(WITH_TEXT).expect("the old type decodes");
    let written = serde_json::to_value(&old).expect("serializes");
    assert_eq!(written, json(WITH_TEXT), "nothing is lost");
    assert_eq!(
        serde_json::to_value(&old.extensions).expect("serializes"),
        serde_json::json!({ "text": json(WITH_TEXT).get("text") })
    );
}

/// The text survives, and a capture without one has no member instead of a `null`.
#[test]
fn a_browser_capture_carries_the_text_of_the_post() {
    let capture: SocialCaptureRequested = serde_json::from_str(WITH_TEXT).expect("decodes");
    assert_eq!(
        capture.text.as_ref().map(PostText::as_str),
        Some("A synthetic caption.\n\nIts second paragraph.")
    );
    assert!(capture.extensions.is_empty());
    assert_eq!(
        serde_json::to_value(&capture).expect("serializes"),
        json(WITH_TEXT)
    );

    let old: SocialCaptureRequested = serde_json::from_str(WITHOUT_TEXT).expect("decodes");
    assert_eq!(old.text, None);
    assert_eq!(
        serde_json::to_value(&old).expect("serializes"),
        json(WITHOUT_TEXT)
    );
}
