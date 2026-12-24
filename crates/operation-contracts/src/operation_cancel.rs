//! The command with which Platform asks the service that runs an operation to stop it.

use ratatoskr_event_envelope::CommandPayload;
use ratatoskr_identifiers::{Extensions, OperationId};

/// Payload of `platform.operation.cancel_requested.v1`: stop one operation.
///
/// The `CommandEnvelope` around it carries the rest: `issued_at` is the instant at which Platform
/// recorded the request, `tenant_id` is the owner of the operation, and `aggregate_id` and
/// `correlation_id` are `operation:<uuid>` of the operation to stop.
///
/// Platform queues one command for the first cancel of a pending operation and none for a repeat
/// or for a finished operation. Delivery is at least once. The command does not say which service
/// runs the operation, so every consumer reads every cancel and ignores an operation that it does
/// not run.
///
/// The receiver stops on its own terms and reports the result with `platform.operation.reported.v1`.
/// The operation becomes `cancelled` only through that report.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct PlatformOperationCancelRequested {
    /// The operation to stop.
    pub operation_id: OperationId,

    /// Unknown-but-preserved additive payload members.
    #[serde(flatten)]
    pub extensions: Extensions,
}

impl CommandPayload for PlatformOperationCancelRequested {
    const COMMAND_TYPE: &'static str = "platform.operation.cancel_requested.v1";
}
