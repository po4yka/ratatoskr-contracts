//! The first connection to the bus.

use std::future::Future;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use crate::backoff::Backoff;
use crate::error_text::describe;
use crate::readiness::Component;
use crate::supervisor::BoxError;

/// The wait between two attempts.
const RETRY: Backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(30));

/// Calls `connect` until it returns a client, for a service that also serves while the bus is down.
///
/// `connect` opens the connection of the service, with its credentials, its inbox prefix and its
/// timeout. It is called again for every attempt, so it can read a credential that changed. Its
/// error is logged, so the text must not hold a credential.
///
/// `component` is `disconnected` after a failed attempt and ready after the first connection. It
/// does not follow the connection afterwards: the client connects again by itself, and the
/// consumers and the relay report what does not work.
///
/// Returns `None` when `shutdown` is cancelled first.
pub async fn connect_when_up<F, R, E>(
    component: &Component,
    shutdown: &CancellationToken,
    mut connect: F,
) -> Option<async_nats::Client>
where
    F: FnMut() -> R + Send,
    R: Future<Output = Result<async_nats::Client, E>> + Send,
    E: Into<BoxError> + Send,
{
    let connected = async {
        let mut failures = 0_u32;
        loop {
            let error: BoxError = match connect().await {
                Ok(client) => return client,
                Err(error) => error.into(),
            };
            component.down("disconnected");
            failures = failures.saturating_add(1);
            let delay = RETRY.delay(failures);
            tracing::warn!(error = %describe(&*error), ?delay, "the bus is not connected");
            tokio::time::sleep(delay).await;
        }
    };
    let client = shutdown.run_until_cancelled(connected).await;
    if client.is_some() {
        component.ready();
    } else {
        component.down("stopped");
    }
    client
}
