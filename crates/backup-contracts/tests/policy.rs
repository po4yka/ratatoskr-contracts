//! Policy-document invariants, succession grammar and catalog-drift semantics.
//!
//! Fixture-level rejection is asserted by `cargo contracts check` against
//! `fixtures/invalid-expectations.toml`; this binary asserts the Rust-layer rules those
//! fixtures pin, plus the pure drift functions no fixture can reach.

#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "assertions in a test binary"
)]

use ratatoskr_backup_contracts::{
    BackupContractError, BackupPriorityHint, DesiredBackupPolicy, MirrorCadence,
    RepositoryBackupEntry, apply_exclusions, entries_absent_from_catalog,
    uncovered_catalog_repositories, validate_policy_succession,
};
use ratatoskr_identifiers::EntityRef;

/// A repository reference with a distinctive tail, so assertions name what they mean.
fn repo_ref(tail: &str) -> EntityRef {
    let raw = format!("repository:018f0000-0000-7000-8000-{tail}");
    EntityRef::parse(&raw).expect("a repository reference")
}

/// A minimal entry naming one repository with default hints.
fn entry(repository_ref: EntityRef) -> RepositoryBackupEntry {
    RepositoryBackupEntry {
        repository_ref,
        source: None,
        user_ids: Vec::new(),
        mirror_cadence: MirrorCadence::Daily,
        priority_hint: BackupPriorityHint::Standard,
        size_hint_bytes: None,
        exclusions: Vec::new(),
    }
}

/// Version zero cannot open a sequence, whatever came before.
#[test]
fn succession_validation_rejects_zero() {
    let error = validate_policy_succession(0, 5).expect_err("zero starts no sequence");
    assert!(
        matches!(error, BackupContractError::ZeroPolicyVersion),
        "expected ZeroPolicyVersion, got {error:?}"
    );

    let error = validate_policy_succession(0, 0).expect_err("zero starts no sequence");
    assert!(
        matches!(error, BackupContractError::ZeroPolicyVersion),
        "expected ZeroPolicyVersion, got {error:?}"
    );
}

/// A candidate that does not strictly exceed the applied version replays or rewinds state.
#[test]
fn succession_validation_rejects_non_increase() {
    let equal = validate_policy_succession(3, 3).expect_err("equal versions replay state");
    let behind = validate_policy_succession(2, 7).expect_err("a lower candidate rewinds state");

    assert!(
        matches!(equal, BackupContractError::SuccessionNotIncreasing { .. }),
        "expected SuccessionNotIncreasing, got {equal:?}"
    );
    assert!(
        matches!(behind, BackupContractError::SuccessionNotIncreasing { .. }),
        "expected SuccessionNotIncreasing, got {behind:?}"
    );
}

/// A catalog repository the policy does not name is uncovered: default-deny coverage.
#[test]
fn uncovered_catalog_repositories_lists_unnamed_catalog_entries() {
    let covered = repo_ref("000000000504");
    let unnamed = repo_ref("000000000505");
    let catalog = vec![covered.clone(), unnamed.clone()];
    let entries = vec![entry(covered)];

    assert_eq!(
        uncovered_catalog_repositories(&catalog, &entries),
        vec![unnamed],
        "the catalog repository no entry names must be reported as uncovered"
    );
}

/// An entry naming a repository outside the catalog is reportable drift, never a silent skip.
#[test]
fn entries_absent_from_catalog_reports_unknown_entry_references() {
    let known = repo_ref("000000000504");
    let unknown = repo_ref("000000000506");
    let catalog = vec![known.clone()];
    let entries = vec![entry(known), entry(unknown.clone())];

    assert_eq!(
        entries_absent_from_catalog(&catalog, &entries),
        vec![unknown],
        "the entry reference missing from the catalog must be reported"
    );
}

/// Exclusions only ever narrow: the kept set is an order-preserving subset of the candidates,
/// whatever predicate the caller supplies for matching.
#[test]
fn apply_exclusions_yields_a_subset_preserving_order() {
    use ratatoskr_backup_contracts::{BackupExclusion, BackupExclusionScope, ExclusionExpression};

    let values = [
        "refs/heads/main",
        "refs/heads/scratch/x",
        "refs/tags/v1",
        "refs/heads/scratch/y",
    ];
    let exclusions = vec![BackupExclusion {
        scope: BackupExclusionScope::RefsMatching,
        expression: ExclusionExpression::parse("scratch").expect("a legal expression"),
    }];

    let without_exclusions = apply_exclusions(&values, &[], |_value, _| false);
    assert_eq!(
        without_exclusions,
        vec![
            &"refs/heads/main",
            &"refs/heads/scratch/x",
            &"refs/tags/v1",
            &"refs/heads/scratch/y",
        ],
        "no exclusions keep every candidate in order"
    );

    let kept = apply_exclusions(&values, &exclusions, |value, exclusion| {
        value.contains(exclusion.expression.as_str())
    });
    assert_eq!(
        kept,
        vec![&"refs/heads/main", &"refs/tags/v1"],
        "matched candidates drop; everything else keeps its order"
    );
}

/// Decodes a policy whose one entry has `members` beside the required ones, and returns the entry
/// as it is written again.
fn decode_with(members: &serde_json::Value) -> Result<serde_json::Value, String> {
    let mut entry = serde_json::json!({
        "repository_ref": "repository:018f0000-0000-7000-8000-000000000501",
        "mirror_cadence": "daily",
        "priority_hint": "standard",
    });
    entry
        .as_object_mut()
        .expect("an object")
        .extend(members.as_object().expect("an object").clone());
    let policy: DesiredBackupPolicy = serde_json::from_value(serde_json::json!({
        "policy_version": 1,
        "producing_service": "ratatoskr-github",
        "produced_at": "2026-12-24T09:00:00Z",
        "repositories": [entry],
    }))
    .map_err(|error| error.to_string())?;
    let written = serde_json::to_value(policy).expect("serializes");
    Ok(written
        .pointer("/repositories/0")
        .expect("the entry")
        .clone())
}

/// The name of the repository survives, and every spelling that is no GitHub name is refused, so
/// that a consumer can put both parts into a URL and into a path.
#[test]
fn source_is_a_github_name_and_nothing_else() {
    let decode = |owner: &str, name: &str| {
        decode_with(&serde_json::json!({ "source": { "owner": owner, "name": name } }))
    };
    let owner_39 = "o".repeat(39);
    let name_100 = "n".repeat(100);
    for (owner, name) in [
        ("example-owner", "repository"),
        ("9lives_corp", ".github"),
        ("a", "..."),
        ("a", "..a"),
        ("a", "-_.x"),
        ("a", "_"),
        (owner_39.as_str(), name_100.as_str()),
    ] {
        let entry = decode(owner, name).expect("a GitHub name");
        assert_eq!(
            entry.get("source"),
            Some(&serde_json::json!({ "owner": owner, "name": name }))
        );
    }

    let owner_40 = "o".repeat(40);
    let name_101 = "n".repeat(101);
    for owner in [
        "", "-example", "_example", ".", "a.b", "a/b", "a@b", "a:b", "é", "a\n", &owner_40,
    ] {
        assert!(decode(owner, "repository").is_err(), "owner {owner:?}");
    }
    for name in [
        "", ".", "..", "a/b", "a\\b", "a?b", "a#b", "a%2fb", "a b", "a\n", "é", &name_101,
    ] {
        assert!(decode("example", name).is_err(), "name {name:?}");
    }
    assert!(decode_with(&serde_json::json!({ "source": { "owner": "example" } })).is_err());
}

/// The users are a set with one spelling, and unknown is written by leaving the member out.
#[test]
fn users_are_sorted_without_repetition() {
    let first = "018f0000-0000-7000-8000-000000000005";
    let second = "018f0000-0000-7000-8000-000000000006";
    let decode = |users: &[&str]| decode_with(&serde_json::json!({ "user_ids": users }));

    let entry = decode(&[first, second]).expect("a sorted list");
    assert_eq!(
        entry.get("user_ids"),
        Some(&serde_json::json!([first, second]))
    );
    for users in [&[first, first][..], &[second, first][..]] {
        let error = decode(users).expect_err("not a sorted set");
        assert!(error.contains("sorted without repetition"), "{error}");
    }
    assert!(
        decode(&["user:018f0000-0000-7000-8000-000000000005"]).is_err(),
        "the member holds bare ids, not references"
    );

    let unknown = decode(&[]).expect("an empty list decodes");
    assert_eq!(unknown.get("user_ids"), None);
    assert_eq!(
        decode_with(&serde_json::json!({})).expect("both members are optional"),
        unknown
    );
}
