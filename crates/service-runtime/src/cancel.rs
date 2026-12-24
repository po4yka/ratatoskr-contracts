//! Cancellation of running operations.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ratatoskr_event_envelope::{CommandEnvelope, CommandError};
use ratatoskr_identifiers::OperationId;
use ratatoskr_operation_contracts::PlatformOperationCancelRequested;
use tokio_util::sync::CancellationToken;

use crate::consumer::{Disposition, Incoming, Processor};

/// How many cancels of operations that do not run here are remembered.
const REMEMBERED: usize = 1024;

/// The operations that this process runs, each with its cancellation token.
///
/// The registry is in memory. A service that queues accepted operations in its database must also
/// record the cancel there, or a restart between the cancel and the start of the work loses it.
#[derive(Debug, Clone, Default)]
pub struct CancelRegistry {
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    running: BTreeMap<uuid::Uuid, Running>,
    /// Operations that were cancelled while they did not run here, oldest first.
    early: VecDeque<uuid::Uuid>,
}

#[derive(Debug)]
struct Running {
    token: CancellationToken,
    guards: usize,
}

/// A running operation. Dropping it removes the operation from the registry.
#[derive(Debug)]
pub struct RunningOperation {
    registry: CancelRegistry,
    operation: uuid::Uuid,
    token: CancellationToken,
}

impl RunningOperation {
    /// Cancelled when a cancel of this operation arrives.
    #[must_use]
    pub const fn token(&self) -> &CancellationToken {
        &self.token
    }
}

impl CancelRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an operation for as long as the returned value lives.
    ///
    /// The token is already cancelled when the cancel arrived first. A second registration of a
    /// running operation shares its token.
    #[must_use]
    pub fn register(&self, operation: OperationId) -> RunningOperation {
        let operation = operation.0;
        let mut state = self.lock();
        let early = state.early.iter().position(|known| *known == operation);
        let running = state.running.entry(operation).or_insert_with(|| Running {
            token: CancellationToken::new(),
            guards: 0,
        });
        running.guards = running.guards.saturating_add(1);
        let token = running.token.clone();
        if let Some(index) = early {
            state.early.remove(index);
            token.cancel();
        }
        RunningOperation {
            registry: self.clone(),
            operation,
            token,
        }
    }

    /// Cancels an operation. Returns whether it runs here.
    ///
    /// A cancel of an operation that does not run here is remembered for a later
    /// [`CancelRegistry::register`]. The registry keeps the latest 1024 of them.
    #[must_use]
    pub fn cancel(&self, operation: OperationId) -> bool {
        let mut state = self.lock();
        if let Some(running) = state.running.get(&operation.0) {
            running.token.cancel();
            return true;
        }
        if !state.early.contains(&operation.0) {
            if state.early.len() >= REMEMBERED {
                state.early.pop_front();
            }
            state.early.push_back(operation.0);
        }
        false
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for RunningOperation {
    fn drop(&mut self) {
        let mut state = self.registry.lock();
        if let Some(running) = state.running.get_mut(&self.operation) {
            running.guards = running.guards.saturating_sub(1);
            if running.guards == 0 {
                state.running.remove(&self.operation);
            }
        }
    }
}

/// Reads `platform.operation.cancel_requested.v1` and cancels the operation in the registry.
///
/// Platform sends every cancel to every service that reads the command, so an operation that does
/// not run here is acknowledged and ignored.
#[derive(Debug, Clone)]
pub struct CancelListener {
    registry: CancelRegistry,
}

impl CancelListener {
    /// A listener that cancels operations of `registry`.
    #[must_use]
    pub const fn new(registry: CancelRegistry) -> Self {
        Self { registry }
    }
}

/// The cancel in a command envelope. An envelope with another command type is an error.
fn read(message: &[u8]) -> Result<PlatformOperationCancelRequested, CommandError> {
    CommandEnvelope::from_json(message)?.payload_as()
}

impl Processor for CancelListener {
    fn process(&self, message: &Incoming) -> impl Future<Output = Disposition> + Send {
        std::future::ready(match read(&message.payload) {
            Ok(command) => {
                let running = self.registry.cancel(command.operation_id);
                tracing::info!(operation_id = %command.operation_id.0, running, "a cancel arrived");
                Disposition::Done
            }
            Err(_) => Disposition::Reject("not_a_cancel_command"),
        })
    }
}
