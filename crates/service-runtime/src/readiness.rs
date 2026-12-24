//! The readiness of a service, as a handle that the service puts behind its own listener.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The state of one component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ComponentState {
    /// The component works.
    Ready,
    /// The component does not work. The reason is a fixed class without content of a message.
    Down(&'static str),
}

/// The readiness of a service: ready only while every registered component is ready.
///
/// Clones share one state. The service answers its own readiness route from
/// [`Readiness::is_ready`] and [`Readiness::components`]. The crate opens no listener.
#[derive(Debug, Clone, Default)]
pub struct Readiness {
    components: Arc<Mutex<Vec<(String, ComponentState)>>>,
}

impl Readiness {
    /// A readiness without components. It is not ready until the first component is.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a component. It is down with the reason `starting` until it reports.
    #[must_use]
    pub fn component(&self, name: impl Into<String>) -> Component {
        let mut components = self.lock();
        components.push((name.into(), ComponentState::Down("starting")));
        Component {
            readiness: self.clone(),
            index: components.len() - 1,
        }
    }

    /// Whether at least one component is registered and all of them are ready.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        let components = self.lock();
        !components.is_empty()
            && components
                .iter()
                .all(|(_, state)| *state == ComponentState::Ready)
    }

    /// Every component with its state, in the order of registration.
    #[must_use]
    pub fn components(&self) -> Vec<(String, ComponentState)> {
        self.lock().clone()
    }

    /// The state is one assignment, so a panic in another thread cannot leave it half written.
    fn lock(&self) -> MutexGuard<'_, Vec<(String, ComponentState)>> {
        self.components
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// One component of a [`Readiness`]. Clones report for the same component.
#[derive(Debug, Clone)]
pub struct Component {
    readiness: Readiness,
    index: usize,
}

impl Component {
    /// Reports that the component works.
    pub fn ready(&self) {
        self.set(ComponentState::Ready);
    }

    /// Reports that the component does not work. `reason` is a fixed class such as
    /// `disconnected`, never text from a message or an error.
    pub fn down(&self, reason: &'static str) {
        self.set(ComponentState::Down(reason));
    }

    fn set(&self, state: ComponentState) {
        if let Some((_, current)) = self.readiness.lock().get_mut(self.index) {
            *current = state;
        }
    }
}
