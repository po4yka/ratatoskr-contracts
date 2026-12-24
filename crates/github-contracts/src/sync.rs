//! The command that starts a synchronization of GitHub accounts.

use ratatoskr_event_envelope::CommandPayload;

/// Payload of `github.sync.requested.v1`: synchronize the starred repositories of one user.
///
/// Platform's scheduler publishes it once per due occurrence of a schedule, and `ratatoskr-github`
/// alone consumes it. The command covers every connected GitHub account of the `tenant_id`
/// of the enclosing `CommandEnvelope`, because one user can connect several. `aggregate_id` and
/// `correlation_id` are the `operation:<uuid>` that Platform minted for the occurrence.
///
/// Every other member is refused. A member that names one account would otherwise be ignored, and
/// the command would do more than its sender asked for.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct GitHubSyncRequested {
    /// How much of the starred list to read. Always present: there is no default.
    pub mode: GitHubSyncMode,
}

impl CommandPayload for GitHubSyncRequested {
    const COMMAND_TYPE: &'static str = "github.sync.requested.v1";
}

/// How much of the starred list of an account a synchronization reads.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum GitHubSyncMode {
    /// Only the stars that are newer than the last known one. It cannot show that a star was
    /// removed.
    Incremental,
    /// The complete list. Only this mode can show that a star was removed.
    Full,
}
