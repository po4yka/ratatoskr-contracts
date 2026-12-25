//! The owner read-API views (XR-021 CONTRACTS.md S08).

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "assertions in a test binary; indexes run on values the test itself decoded"
)]

use ratatoskr_channel_digest_contracts::{
    ChannelDigestFailureClass, ChannelDigestOutcome, ChannelDigestPageCursor,
    ChannelDigestResultPage, ChannelDigestResultSummary, ChannelDigestResultView,
    ChannelDigestRunTriggerKind, ChannelDigestSubscriptionPage, ChannelDigestSubscriptionView,
};
use serde_json::json;

const RESULT: &str = "018f0000-0000-7000-8000-000000000d01";
const RUN: &str = "018f0000-0000-7000-8000-000000000a02";
const RECAP: &str = "018f0000-0000-7000-8000-000000000e01";
const DIGEST: &str = "4c8b8766da59c453385cb50e5677bde62fcc7994f89418e79bb6d153e5438089";

fn recap() -> serde_json::Value {
    json!({
        "output_language": "en",
        "headline": "Morning digest",
        "overview": "A quiet night.",
        "topics": [{
            "label": "News",
            "summary": "One post.",
            "citations": ["channel-post-revision:018f0000-0000-7000-8000-000000000b01"]
        }],
        "notable_items": [],
        "coverage": {
            "selected_count": 1, "included_count": 1, "omitted_count": 0, "channel_count": 1
        },
        "warnings": []
    })
}

fn sources() -> serde_json::Value {
    json!([{
        "citation": "channel-post-revision:018f0000-0000-7000-8000-000000000b01",
        "channel_username": "rust_weekly",
        "published_at": "2026-08-27T05:00:00Z",
        "public_link": "https://t.me/rust_weekly/11"
    }])
}

/// The two shapes `GET /v1/results/{result_id}` answers.
#[test]
fn result_view_round_trips_todays_completed_and_failed_json() {
    let completed = json!({
        "result_id": RESULT,
        "run_id": RUN,
        "outcome": "completed",
        "window": { "start_at": "2026-08-26T06:00:00Z", "end_at": "2026-08-27T06:00:00Z" },
        "output_language": "ru",
        "trigger": "scheduled",
        "created_at": "2026-08-27T06:00:00Z",
        "recap_id": RECAP,
        "citation_count": 2,
        "result_digest": { "algorithm": "sha256", "hex": DIGEST },
        "recap": recap(),
        "sources": sources()
    });
    let view: ChannelDigestResultView =
        serde_json::from_value(completed.clone()).expect("the completed shape decodes");
    assert_eq!(view.outcome, ChannelDigestOutcome::Completed);
    assert_eq!(
        view.recap_id.map(|id| id.to_string()).as_deref(),
        Some(RECAP)
    );
    assert_eq!(view.citation_count, Some(2));
    assert_eq!(
        view.result_digest
            .as_ref()
            .map(|digest| digest.hex.as_str()),
        Some(DIGEST)
    );
    assert!(view.recap.is_some());
    assert!(view.safe_failure_class.is_none());
    assert_eq!(
        serde_json::to_value(&view).expect("serializes"),
        completed,
        "the completed shape is reproduced exactly"
    );

    let failed = json!({
        "result_id": RESULT,
        "run_id": RUN,
        "outcome": "failed",
        "window": { "start_at": "2026-08-26T06:00:00Z", "end_at": "2026-08-27T06:00:00Z" },
        "output_language": "ru",
        "trigger": "scheduled",
        "created_at": "2026-08-27T06:00:00Z",
        "safe_failure_class": "provider_unavailable"
    });
    let view: ChannelDigestResultView =
        serde_json::from_value(failed.clone()).expect("the failed shape decodes");
    assert_eq!(view.outcome, ChannelDigestOutcome::Failed);
    assert!(view.recap_id.is_none() && view.citation_count.is_none());
    assert!(view.result_digest.is_none() && view.recap.is_none());
    assert_eq!(
        view.safe_failure_class
            .as_ref()
            .map(ChannelDigestFailureClass::as_str),
        Some("provider_unavailable")
    );
    assert_eq!(
        serde_json::to_value(&view).expect("serializes"),
        failed,
        "absent optionals are skipped, not serialized as null"
    );

    let partial = json!({
        "result_id": RESULT,
        "run_id": RUN,
        "outcome": "partial",
        "window": { "start_at": "2026-08-26T06:00:00Z", "end_at": "2026-08-27T06:00:00Z" },
        "output_language": "ru",
        "trigger": "scheduled",
        "created_at": "2026-08-27T06:00:00Z",
        "recap_id": RECAP,
        "citation_count": 1,
        "result_digest": { "algorithm": "sha256", "hex": DIGEST },
        "recap": recap(),
        "sources": sources()
    });
    let view: ChannelDigestResultView =
        serde_json::from_value(partial).expect("the partial shape decodes");
    assert_eq!(view.outcome, ChannelDigestOutcome::Partial);
}

#[test]
fn result_summary_rejects_unknown_outcome() {
    let summary = |outcome: &str| {
        json!({
            "result_id": RESULT,
            "run_id": RUN,
            "outcome": outcome,
            "window": { "start_at": "2026-08-26T06:00:00Z", "end_at": "2026-08-27T06:00:00Z" },
            "output_language": "ru",
            "trigger": "scheduled",
            "created_at": "2026-08-27T06:00:00Z"
        })
    };
    let decoded: ChannelDigestResultSummary =
        serde_json::from_value(summary("partial")).expect("a documented outcome decodes");
    assert_eq!(decoded.outcome, ChannelDigestOutcome::Partial);
    assert_eq!(
        serde_json::to_value(&decoded).expect("serializes"),
        summary("partial")
    );

    for unknown in ["cancelled", "Completed", "COMPLETED", ""] {
        let error = serde_json::from_value::<ChannelDigestResultSummary>(summary(unknown))
            .expect_err("an unknown outcome must stop processing");
        assert!(error.to_string().contains("unknown variant"), "{error}");
        assert!(
            serde_json::from_value::<ChannelDigestResultView>(summary(unknown)).is_err(),
            "the full view must refuse {unknown:?} too"
        );
    }

    for member in ["window", "output_language", "trigger", "created_at"] {
        let mut missing = summary("failed");
        missing.as_object_mut().expect("an object").remove(member);
        assert!(
            serde_json::from_value::<ChannelDigestResultSummary>(missing.clone()).is_err(),
            "{member} is required"
        );
        assert!(
            serde_json::from_value::<ChannelDigestResultView>(missing).is_err(),
            "{member} is required in the detail view too"
        );
    }
}

#[test]
fn subscription_page_round_trips() {
    let page = json!({
        "subscriptions": [
            {
                "subscription_id": "018f0000-0000-7000-8000-000000000f01",
                "channel_username": "rust_weekly",
                "enabled": true,
                "read_state": "available",
                "read_state_at": "2026-08-27T06:00:00Z"
            },
            {
                "subscription_id": "018f0000-0000-7000-8000-000000000f02",
                "channel_username": "daily_news_ru",
                "enabled": false,
                "read_state": "not_read_yet"
            }
        ],
        "next_cursor": "MjAyNi0wOC0yNlQwNjowMDowMFo"
    });
    let decoded: ChannelDigestSubscriptionPage =
        serde_json::from_value(page.clone()).expect("the page decodes");
    assert_eq!(decoded.subscriptions.len(), 2);
    assert_eq!(
        decoded.subscriptions[0].channel_username.as_str(),
        "rust_weekly"
    );
    assert!(decoded.subscriptions[0].enabled && !decoded.subscriptions[1].enabled);
    assert_eq!(serde_json::to_value(&decoded).expect("serializes"), page);

    let empty = json!({ "subscriptions": [] });
    let decoded: ChannelDigestSubscriptionPage =
        serde_json::from_value(empty.clone()).expect("an empty page decodes");
    assert_eq!(serde_json::to_value(&decoded).expect("serializes"), empty);

    let mixed_case = json!({
        "subscriptions": [{
            "subscription_id": "018f0000-0000-7000-8000-000000000f01",
            "channel_username": "Rust_Weekly",
            "enabled": true,
            "read_state": "not_read_yet"
        }]
    });
    assert!(
        serde_json::from_value::<ChannelDigestSubscriptionPage>(mixed_case).is_err(),
        "usernames stay canonical lowercase"
    );
}

#[test]
fn result_page_round_trips() {
    let page = json!({
        "results": [
            {
                "result_id": RESULT,
                "run_id": RUN,
                "outcome": "completed",
                "window": {
                    "start_at": "2026-08-26T06:00:00Z", "end_at": "2026-08-27T06:00:00Z"
                },
                "output_language": "ru",
                "trigger": "scheduled",
                "created_at": "2026-08-27T06:00:00Z"
            },
            {
                "result_id": "018f0000-0000-7000-8000-000000000d02",
                "run_id": "018f0000-0000-7000-8000-000000000a03",
                "outcome": "failed",
                "safe_failure_class": "manifest_invalid",
                "window": {
                    "start_at": "2026-08-25T06:00:00Z", "end_at": "2026-08-26T06:00:00Z"
                },
                "output_language": "en",
                "trigger": "on_demand",
                "created_at": "2026-08-26T06:00:00Z"
            }
        ],
        "next_cursor": "MjAyNi0wOC0yNlQwNjowMDowMFo"
    });
    let decoded: ChannelDigestResultPage =
        serde_json::from_value(page.clone()).expect("the page decodes");
    assert_eq!(decoded.results.len(), 2);
    assert_eq!(
        decoded.results[1].trigger,
        ChannelDigestRunTriggerKind::OnDemand
    );
    assert!(decoded.next_cursor.is_some());
    assert_eq!(serde_json::to_value(&decoded).expect("serializes"), page);
}

#[test]
fn a_read_state_has_an_instant_exactly_when_the_channel_was_read() {
    let subscription = |state: &str, at: Option<&str>| {
        let mut wire = json!({
            "subscription_id": "018f0000-0000-7000-8000-000000000f01",
            "channel_username": "rust_weekly",
            "enabled": true,
            "read_state": state
        });
        if let Some(at) = at {
            wire["read_state_at"] = json!(at);
        }
        wire
    };
    let at = Some("2026-08-27T06:00:00Z");
    for (state, at) in [
        ("not_read_yet", None),
        ("available", at),
        ("not_found", at),
        ("unavailable", at),
    ] {
        let wire = subscription(state, at);
        let view: ChannelDigestSubscriptionView =
            serde_json::from_value(wire.clone()).expect(state);
        assert_eq!(serde_json::to_value(view).expect("serializes"), wire);
    }

    for (state, at) in [
        ("not_read_yet", at),
        ("available", None),
        ("not_found", None),
        ("unavailable", None),
        ("private", at),
    ] {
        let wire = subscription(state, at);
        assert!(
            serde_json::from_value::<ChannelDigestSubscriptionView>(wire.clone()).is_err(),
            "{wire}"
        );
    }
}

#[test]
fn a_page_cursor_is_one_opaque_url_safe_token() {
    ChannelDigestPageCursor::parse(&"a".repeat(512)).expect("the longest cursor");
    for wrong in ["", "a b", "a=b", "a&b", &"a".repeat(513)] {
        assert!(ChannelDigestPageCursor::parse(wrong).is_err(), "{wrong:?}");
    }
}
