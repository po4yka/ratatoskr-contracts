//! The actions that undo a star or a track, and the answers that must not change with them.

#![allow(clippy::expect_used, reason = "assertions in a test binary")]

use ratatoskr_github_contracts::{
    ConfirmationEvidenceRef, GitHubAccountRef, RepositoryActionAggregate as Aggregate,
    RepositoryActionCapability as Mode, RepositoryActionFailureReason, RepositoryActionRequest,
    RepositoryActionResult, RepositoryActionSkipReason,
    RepositoryDesiredBackupOutcome as DesiredBackup,
    RepositoryInteractionContractError as ContractError, RepositoryMetadataOutcome as Metadata,
    RepositoryProviderStarOutcome as ProviderStar, RepositoryWatchOutcome as Watch,
};

const STAR: &str =
    include_str!("../../../fixtures/github/repository-action-request/valid/star.json");
const UNTRACK: &str =
    include_str!("../../../fixtures/github/repository-action-request/valid/untrack.json");
const PARTIAL: &str =
    include_str!("../../../fixtures/github/repository-action-result/valid/partial.json");
const STILL_HELD: &str =
    include_str!("../../../fixtures/github/repository-action-result/valid/untrack-still-held.json");

fn text(value: &impl serde::Serialize) -> String {
    serde_json::to_string_pretty(value).expect("serializes") + "\n"
}

/// Which mode needs or refuses the account and the confirmation.
#[test]
fn each_mode_has_its_own_account_and_confirmation_rule() {
    let star: RepositoryActionRequest = serde_json::from_str(STAR).expect("decodes");
    let check = |mode, account: bool, evidence: bool| {
        RepositoryActionRequest::new(
            mode,
            star.target.clone(),
            account.then(|| star.account_ref.clone()).flatten(),
            evidence
                .then(|| star.confirmation_evidence_ref.clone())
                .flatten(),
            star.idempotency_key.clone(),
        )
        .map(|_| ())
    };
    for (mode, account, evidence) in [
        (Mode::Metadata, false, true),
        (Mode::Track, false, true),
        (Mode::Star, true, true),
        (Mode::Unstar, true, true),
        (Mode::Untrack, false, false),
    ] {
        assert_eq!(check(mode, account, evidence), Ok(()), "{mode:?}");
        let wrong_account = if account {
            ContractError::MissingStarAccount
        } else {
            ContractError::UnexpectedAccount
        };
        assert_eq!(
            check(mode, !account, evidence),
            Err(wrong_account),
            "{mode:?}"
        );
        let wrong_evidence = if evidence {
            ContractError::MissingConfirmationEvidence
        } else {
            ContractError::UnexpectedConfirmationEvidence
        };
        assert_eq!(
            check(mode, account, !evidence),
            Err(wrong_evidence),
            "{mode:?}"
        );
    }
}

/// A request without a confirmation has no member for it.
#[test]
fn untrack_carries_neither_account_nor_confirmation() {
    let request: RepositoryActionRequest = serde_json::from_str(UNTRACK).expect("decodes");
    assert_eq!(request.account_ref, None::<GitHubAccountRef>);
    assert_eq!(
        request.confirmation_evidence_ref,
        None::<ConfirmationEvidenceRef>
    );
    assert_eq!(text(&request), UNTRACK);
}

/// The clients of today refuse an unknown member, so an old mode writes the same bytes as before.
#[test]
fn an_old_mode_is_written_as_before() {
    let star: RepositoryActionRequest = serde_json::from_str(STAR).expect("decodes");
    assert_eq!(text(&star), STAR);

    let result = RepositoryActionResult::new(
        Metadata::Succeeded,
        ProviderStar::Succeeded,
        DesiredBackup::Failed {
            reason: RepositoryActionFailureReason::DependencyUnavailable,
        },
    );
    assert_eq!(text(&result), PARTIAL);
}

/// The watch counts in the aggregate when it is there, and only then.
#[test]
fn a_watch_counts_in_the_aggregate() {
    let skipped = RepositoryActionSkipReason::NotApplicable;
    let without = |desired_backup| {
        RepositoryActionResult::new(
            Metadata::Skipped { reason: skipped },
            ProviderStar::Skipped { reason: skipped },
            desired_backup,
        )
    };
    let still_held = without(DesiredBackup::Skipped {
        reason: RepositoryActionSkipReason::StillHeld,
    });
    assert_eq!(still_held.aggregate, Aggregate::Failed, "nothing was done");

    let done = still_held.clone().with_watch(Watch::Succeeded);
    assert_eq!(done.aggregate, Aggregate::Succeeded);
    assert_eq!(text(&done), STILL_HELD);

    let failed = Watch::Failed {
        reason: RepositoryActionFailureReason::DependencyUnavailable,
    };
    for (result, watch, aggregate) in [
        (&still_held, Watch::AlreadyApplied, Aggregate::Succeeded),
        (&still_held, failed.clone(), Aggregate::Failed),
        (
            &without(DesiredBackup::Accepted),
            failed,
            Aggregate::Partial,
        ),
    ] {
        assert_eq!(result.clone().with_watch(watch).aggregate, aggregate);
    }
}
