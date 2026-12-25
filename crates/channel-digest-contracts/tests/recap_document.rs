//! The recap that Knowledge stores, and the sources that the digest service adds to it.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "assertions in a test binary; indexes run on values the test itself built"
)]

use ratatoskr_channel_digest_contracts::{
    ChannelDigestContractError, ChannelDigestRecapDocument, ChannelDigestResultView, OutputLanguage,
};
use serde_json::{Value, json};

const FIRST: &str = "channel-post-revision:018f0000-0000-7000-8000-000000000b01";
const SECOND: &str = "channel-post-revision:018f0000-0000-7000-8000-000000000b02";
const DIGEST: &str = "4c8b8766da59c453385cb50e5677bde62fcc7994f89418e79bb6d153e5438089";

/// Every member that `ChannelDigestRecap` of ratatoskr-knowledge serializes, in its order.
fn stored_recap() -> Value {
    json!({
        "contract_version": "channel_digest_recap.v1",
        "prompt_version": "channel_digest_recap_prompt.v1",
        "context_version": "channel_digest_recap_context.v1",
        "output_language": "en",
        "manifest_digest": { "algorithm": "sha256", "hex": DIGEST },
        "headline": "A quiet morning",
        "overview": "Two channels wrote about one release.",
        "topics": [{
            "label": "Release",
            "summary": "The release is out.",
            "citations": [FIRST, SECOND]
        }],
        "notable_items": [{
            "title": "A correction",
            "summary": "The date was wrong.",
            "citations": [SECOND]
        }],
        "coverage": {
            "selected_count": 3,
            "included_count": 2,
            "omitted_count": 1,
            "channel_count": 2
        },
        "warnings": ["context_omitted_sources", "limited_evidence"]
    })
}

fn source(citation: &str, message: u32) -> Value {
    json!({
        "citation": citation,
        "channel_username": "rust_weekly",
        "published_at": "2026-08-27T05:00:00Z",
        "public_link": format!("https://t.me/rust_weekly/{message}")
    })
}

fn view(sources: &[Value]) -> Value {
    json!({
        "result_id": "018f0000-0000-7000-8000-000000000d01",
        "run_id": "018f0000-0000-7000-8000-000000000a02",
        "outcome": "partial",
        "window": { "start_at": "2026-08-26T06:00:00Z", "end_at": "2026-08-27T06:00:00Z" },
        "output_language": "en",
        "trigger": "scheduled",
        "created_at": "2026-08-27T06:00:00Z",
        "recap_id": "018f0000-0000-7000-8000-000000000e01",
        "citation_count": 2,
        "result_digest": { "algorithm": "sha256", "hex": DIGEST },
        "recap": stored_recap(),
        "sources": sources
    })
}

#[test]
fn the_recap_of_knowledge_is_typed_and_loses_nothing() {
    let stored = stored_recap();
    let recap: ChannelDigestRecapDocument =
        serde_json::from_value(stored.clone()).expect("the stored recap decodes");
    assert_eq!(recap.output_language, OutputLanguage::En);
    assert_eq!(recap.headline, "A quiet morning");
    assert_eq!(recap.topics[0].citations[1].as_str(), SECOND);
    assert_eq!(recap.notable_items[0].title, "A correction");
    assert_eq!(recap.coverage.omitted_count, 1);
    assert_eq!(recap.warnings[0].as_str(), "context_omitted_sources");
    assert_eq!(recap.extensions.len(), 4, "the three versions and a digest");
    assert_eq!(serde_json::to_value(&recap).expect("serializes"), stored);
}

#[test]
fn a_warning_of_a_later_knowledge_is_kept() {
    let mut stored = stored_recap();
    stored["warnings"] = json!(["translated_sources"]);
    let recap: ChannelDigestRecapDocument =
        serde_json::from_value(stored.clone()).expect("an unknown warning decodes");
    assert_eq!(serde_json::to_value(&recap).expect("serializes"), stored);
}

#[test]
fn a_recap_outside_the_bounds_is_refused() {
    let citations = |count: usize| vec![json!(FIRST); count];
    let topic = |label: &str, summary: &str, count: usize| json!({ "label": label, "summary": summary, "citations": citations(count) });
    let item = |title: &str, summary: &str, count: usize| json!({ "title": title, "summary": summary, "citations": citations(count) });
    // Characters count, not bytes: the longest texts here have two bytes for each character.
    let text = |length: usize| "ж".repeat(length);
    for (member, accepted, refused) in [
        ("headline", json!(text(160)), json!(text(161))),
        ("headline", json!("h"), json!("")),
        ("overview", json!(text(1_600)), json!(text(1_601))),
        (
            "topics",
            json!(vec![topic("a", "b", 1); 5]),
            json!(vec![topic("a", "b", 1); 6]),
        ),
        ("topics", json!([topic("a", "b", 10)]), json!([])),
        (
            "topics",
            json!([topic(&text(80), &text(400), 1)]),
            json!([topic(&text(81), "b", 1)]),
        ),
        (
            "topics",
            json!([topic("a", "b", 1)]),
            json!([topic("a", &text(401), 1)]),
        ),
        (
            "topics",
            json!([topic("a", "b", 1)]),
            json!([topic("a", "b", 0)]),
        ),
        (
            "topics",
            json!([topic("a", "b", 1)]),
            json!([topic("a", "b", 11)]),
        ),
        (
            "notable_items",
            json!([]),
            json!(vec![item("a", "b", 1); 6]),
        ),
        (
            "notable_items",
            json!([item(&text(160), &text(320), 10)]),
            json!([item(&text(161), "b", 1)]),
        ),
        (
            "notable_items",
            json!([]),
            json!([item("a", &text(321), 1)]),
        ),
        ("notable_items", json!([]), json!([item("a", "b", 0)])),
        ("warnings", json!([]), json!(vec!["limited_evidence"; 11])),
    ] {
        let mut stored = stored_recap();
        stored[member] = accepted;
        serde_json::from_value::<ChannelDigestRecapDocument>(stored.clone())
            .unwrap_or_else(|error| unreachable!("{member} at its bound is refused: {error}"));
        stored[member] = refused;
        let error = serde_json::from_value::<ChannelDigestRecapDocument>(stored)
            .expect_err("a value past the bound");
        assert_eq!(
            error.to_string(),
            ChannelDigestContractError::RecapBounds.to_string(),
            "{member}"
        );
    }
}

#[test]
fn a_view_explains_a_cited_revision_at_most_once() {
    let decode = |sources: &[Value]| {
        serde_json::from_value::<ChannelDigestResultView>(view(sources)).expect("decodes")
    };
    let complete = [source(FIRST, 11), source(SECOND, 12)];
    let decoded = decode(&complete);
    decoded.validate().expect("both cited revisions are there");
    assert_eq!(
        serde_json::to_value(&decoded).expect("serializes"),
        view(&complete)
    );

    decode(&[source(SECOND, 12), source(FIRST, 11)])
        .validate()
        .expect("the order has no meaning");
    // A revision that the service no longer has leaves a citation without a source.
    for gap in [
        vec![source(FIRST, 11)],
        vec![source(SECOND, 12)],
        Vec::new(),
    ] {
        decode(&gap).validate().expect("a gap is allowed");
    }

    let uncited = "channel-post-revision:018f0000-0000-7000-8000-000000000b03";
    for wrong in [
        vec![source(FIRST, 11), source(SECOND, 12), source(uncited, 13)],
        vec![source(FIRST, 11), source(SECOND, 12), source(SECOND, 12)],
    ] {
        assert_eq!(
            decode(&wrong).validate(),
            Err(ChannelDigestContractError::SourcesMismatch)
        );
    }

    let mut without = view(&complete);
    without
        .as_object_mut()
        .expect("an object")
        .remove("sources");
    let without: ChannelDigestResultView = serde_json::from_value(without).expect("decodes");
    without.validate().expect("no source at all is a gap too");

    let failed: ChannelDigestResultView = serde_json::from_value(json!({
        "result_id": "018f0000-0000-7000-8000-000000000d02",
        "run_id": "018f0000-0000-7000-8000-000000000a03",
        "outcome": "failed",
        "window": { "start_at": "2026-08-26T06:00:00Z", "end_at": "2026-08-27T06:00:00Z" },
        "output_language": "en",
        "trigger": "scheduled",
        "created_at": "2026-08-27T06:00:00Z",
        "safe_failure_class": "provider_unavailable"
    }))
    .expect("decodes");
    failed.validate().expect("a failed result has no source");
}

#[test]
fn a_source_has_a_plain_public_link_and_a_revision_reference() {
    for (member, wrong) in [
        ("public_link", "https://t.me/rust_weekly/11?single"),
        ("public_link", "https://t.me/c/1234567/11"),
        ("public_link", "http://t.me/rust_weekly/11"),
        ("citation", "018f0000-0000-7000-8000-000000000b01"),
    ] {
        let mut wrong_source = source(FIRST, 11);
        wrong_source[member] = json!(wrong);
        assert!(
            serde_json::from_value::<ChannelDigestResultView>(view(&[wrong_source])).is_err(),
            "{wrong}"
        );
    }
}
