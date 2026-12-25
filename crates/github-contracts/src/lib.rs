//! Repository-analysis requests and terminal facts exchanged by GitHub Catalog and Knowledge, the
//! repository interactions of Telegram, and the synchronization command of Platform's scheduler.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod events;
mod interactions;
mod sync;
mod values;

pub use crate::events::{
    RepositoryAnalysisCompleted, RepositoryAnalysisFailed, RepositoryAnalysisRequested,
};
pub use crate::interactions::{
    ConfirmationEvidenceRef, GitHubAccountRef, GitHubRepositoryNumericId, GitHubRepositoryUrl,
    RepositoryActionAggregate, RepositoryActionCapability, RepositoryActionFailureReason,
    RepositoryActionIdempotencyKey, RepositoryActionRefusalReason, RepositoryActionRequest,
    RepositoryActionResult, RepositoryActionSkipReason, RepositoryDesiredBackupOutcome,
    RepositoryInteractionContractError, RepositoryMetadataOutcome, RepositoryPreviewRequest,
    RepositoryPreviewResponse, RepositoryPreviewTarget, RepositoryProviderStarOutcome,
    RepositoryWatchOutcome,
};
pub use crate::sync::{GitHubSyncMode, GitHubSyncRequested};
pub use crate::values::{
    AnalysisFailureCode, ReadmeAbsenceReason, ReadmeRevision, RepositoryAnalysisAttributes,
    RepositoryAnalysisContract, RepositoryAnalysisRevision, RepositoryDescription,
    RepositoryFullName, RepositoryLanguage,
};
