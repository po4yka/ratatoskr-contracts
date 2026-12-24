//! What every Ratatoskr service needs around its messages, and nothing about what they mean.
//!
//! - [`Outbox`] and [`Relay`] publish messages that commit together with the state of the service.
//! - [`Inbox`] and [`InboxProcessor`] apply a delivered message once.
//! - [`Supervisor`] restarts a consumer or a relay that stopped, logs why, and withdraws
//!   [`Readiness`] while it is down.
//! - [`connect_when_up`] waits for a bus that is down when the service starts.
//! - [`CancelRegistry`] and [`CancelListener`] turn `platform.operation.cancel_requested.v1` into
//!   the cancellation of a token.
//!
//! The boundary of this crate is in `docs/adr/0012-service-runtime-crate.md`, and
//! `docs/specs/service-runtime.md` describes its behaviour and how a service adopts it.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod backoff;
mod cancel;
mod cleanup;
mod connect;
mod consumer;
mod error_text;
mod inbox;
mod outbox;
mod readiness;
mod relay;
mod schema;
mod supervisor;

pub use crate::backoff::Backoff;
pub use crate::cancel::{CancelListener, CancelRegistry, RunningOperation};
pub use crate::connect::connect_when_up;
pub use crate::consumer::{ConsumerError, ConsumerSpec, Disposition, Incoming, Processor};
pub use crate::inbox::{Handler, Inbox, InboxProcessor, Outcome};
pub use crate::outbox::{Outbox, OutboxMessage, OutboxStats, RelayOrder};
pub use crate::readiness::{Component, ComponentState, Readiness};
pub use crate::relay::{NatsPublisher, PassReport, PublishError, Publisher, Relay, RelaySettings};
pub use crate::schema::{SchemaName, SchemaNameError};
pub use crate::supervisor::{Attempt, BoxError, DrainError, Supervisor};
