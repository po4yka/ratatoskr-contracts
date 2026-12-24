//! The command with which Platform asks the service that runs an operation to stop it.
//!
//! # Not a `CommandEnvelope`
//!
//! Platform writes this command with its own older envelope, `Command::envelope` of
//! `ratatoskr-platform/crates/eventing`: it has `requested_at`, `operation_id` and
//! `idempotency_key` where `CommandEnvelope` has `issued_at`, `producer`, `aggregate_id` and
//! `schema_version`. A consumer that decodes the message as a `CommandEnvelope` therefore refuses
//! every cancel. [`PlatformOperationCancelRequested`] is the whole message as it is on the bus.

use ratatoskr_event_envelope::{CommandPayload, CommandType};
use ratatoskr_identifiers::{
    CommandId, EntityRef, Extensions, OperationId, TenantRef, WireTimestamp,
};

use crate::error::OperationContractError;

/// The whole message on `cmd.platform.operation.cancel_requested.v1`: stop one operation.
///
/// Platform queues one message for the first cancel of a pending operation and none for a repeat
/// or for a finished operation. Delivery is at least once. The message does not say which service
/// runs the operation, so every consumer reads every cancel and ignores an operation that it does
/// not run.
///
/// The receiver stops on its own terms and reports the result with `platform.operation.reported.v1`.
/// The operation becomes `cancelled` only through that report.
///
/// `validate()` runs on every deserialization.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct PlatformOperationCancelRequested {
    /// Identity of this command. It differs from the `Nats-Msg-Id` header, which carries the
    /// identity of Platform's outbox message.
    pub command_id: CommandId,

    /// Always `platform.operation.cancel_requested.v1`.
    pub command_type: CommandType,

    /// Instant at which Platform recorded the request, according to Platform's clock.
    pub requested_at: WireTimestamp,

    /// The operation to stop.
    pub operation_id: OperationId,

    /// The owner of the operation, who is also the user that asked for the stop.
    pub tenant_id: TenantRef,

    /// The correlation of the operation's original acceptance, not of the cancel request.
    pub correlation_id: EntityRef,

    /// Equal to `operation_id`: one operation has one stop request.
    pub idempotency_key: OperationId,

    /// The typed body.
    pub payload: PlatformOperationCancelRequestedPayload,

    /// Unknown-but-preserved additive members.
    #[serde(flatten)]
    pub extensions: Extensions,
}

/// The `payload` member of [`PlatformOperationCancelRequested`].
///
/// It does not name the operation. The operation is in the enclosing message.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct PlatformOperationCancelRequestedPayload {
    /// The same instant as `requested_at` of the enclosing message.
    pub requested_at: WireTimestamp,

    /// Unknown-but-preserved additive payload members.
    #[serde(flatten)]
    pub extensions: Extensions,
}

impl PlatformOperationCancelRequested {
    /// Checks the command type and that the idempotency key names the operation.
    ///
    /// # Errors
    ///
    /// [`OperationContractError::CancelCommandType`] for another command type and
    /// [`OperationContractError::CancelIdempotencyKey`] when `idempotency_key` differs from
    /// `operation_id`.
    pub fn validate(&self) -> Result<(), OperationContractError> {
        let actual = self.command_type.to_wire();
        if actual != PlatformOperationCancelRequestedPayload::COMMAND_TYPE {
            return Err(OperationContractError::CancelCommandType {
                expected: PlatformOperationCancelRequestedPayload::COMMAND_TYPE,
                actual,
            });
        }
        if self.idempotency_key != self.operation_id {
            return Err(OperationContractError::CancelIdempotencyKey);
        }
        Ok(())
    }
}

#[derive(serde::Deserialize)]
struct Wire {
    command_id: CommandId,
    command_type: CommandType,
    requested_at: WireTimestamp,
    operation_id: OperationId,
    tenant_id: TenantRef,
    correlation_id: EntityRef,
    idempotency_key: OperationId,
    payload: PlatformOperationCancelRequestedPayload,
    #[serde(flatten)]
    extensions: Extensions,
}

impl<'de> serde::Deserialize<'de> for PlatformOperationCancelRequested {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = Wire::deserialize(deserializer)?;
        let command = Self {
            command_id: wire.command_id,
            command_type: wire.command_type,
            requested_at: wire.requested_at,
            operation_id: wire.operation_id,
            tenant_id: wire.tenant_id,
            correlation_id: wire.correlation_id,
            idempotency_key: wire.idempotency_key,
            payload: wire.payload,
            extensions: wire.extensions,
        };
        command.validate().map_err(serde::de::Error::custom)?;
        Ok(command)
    }
}

impl CommandPayload for PlatformOperationCancelRequestedPayload {
    const COMMAND_TYPE: &'static str = "platform.operation.cancel_requested.v1";
}
