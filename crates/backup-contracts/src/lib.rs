//! Desired-backup-policy contracts: what `ratatoskr-github` publishes to state which
//! repositories must be preserved and at what depth, what `ratatoskr-vault` answers through the
//! canonical event envelope, and the drift rules that decide what a policy version covers when
//! the repository catalog changes between versions.
//!
//! # What is on the wire
//!
//! - [`DesiredBackupPolicy`] — the versioned policy document: a monotonic `policy_version`,
//!   per-repository entries carrying a repository reference, the current GitHub name, the users who
//!   have the repository in their catalog, a mirror cadence class, priority and size hints, and
//!   explicit exclusions.
//! - [`GitHubRepositorySource`] — the owner and the name of a repository on github.com, never a
//!   URL.
//! - [`VaultBackupPolicyApplyRequested`] — payload of `vault.backup_policy.apply_requested.v1`:
//!   the command that carries one policy version from GitHub to Vault.
//! - [`PolicyAcknowledged`] — payload of `vault.backup_policy.acknowledged.v1`: an accepted or
//!   rejected outcome with stable, machine-actionable reason codes.
//! - [`MirrorCadence`] / [`BackupPriorityHint`] / [`BackupExclusionScope`] /
//!   [`PolicyRejectionCode`] — closed vocabularies: an unrecognized value stops processing
//!   rather than being guessed at, because misreading one silently changes backup frequency,
//!   ordering or scope.
//! - [`validate_policy_succession`], [`uncovered_catalog_repositories`],
//!   [`entries_absent_from_catalog`], [`apply_exclusions`] — drift semantics as pure functions
//!   over borrowed slices, testable without I/O.
//!
//! # What is deliberately absent
//!
//! No retention or tombstone vocabulary, no scheduler mechanics, no concrete cadence intervals,
//! no clone URL and no credential. The publication transport is the services' choice and is not
//! modeled here.
//!
//! A policy has no tenant, because it covers the catalogs of all users. The `user_ids` of an entry
//! only say who may see its mirror. They do not say who owns the repository on GitHub.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod commands;
mod error;
mod events;
mod policy;
mod source;

pub use crate::commands::VaultBackupPolicyApplyRequested;
pub use crate::error::BackupContractError;
pub use crate::events::{
    PolicyAcknowledged, PolicyOutcome, PolicyRejectionCode, PolicyRejectionReason,
};
pub use crate::policy::{
    BackupExclusion, BackupExclusionScope, BackupPriorityHint, DesiredBackupPolicy,
    ExclusionExpression, MirrorCadence, RepositoryBackupEntry, apply_exclusions,
    entries_absent_from_catalog, uncovered_catalog_repositories, validate_policy_succession,
};
pub use crate::source::{GitHubOwnerLogin, GitHubRepositoryName, GitHubRepositorySource};
