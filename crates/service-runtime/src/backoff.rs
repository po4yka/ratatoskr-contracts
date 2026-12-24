//! Exponential delays with a cap.

use std::time::Duration;

/// A delay that doubles after every failure up to a cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backoff {
    first: Duration,
    cap: Duration,
}

impl Backoff {
    /// A delay that starts at `first` and never exceeds `cap`.
    #[must_use]
    pub const fn new(first: Duration, cap: Duration) -> Self {
        Self { first, cap }
    }

    /// The same delay after every failure.
    #[must_use]
    pub const fn fixed(delay: Duration) -> Self {
        Self::new(delay, delay)
    }

    /// The delay after `failures` failures in a row, counted from one.
    #[must_use]
    pub fn delay(self, failures: u32) -> Duration {
        let factor = 2_u32.saturating_pow(failures.saturating_sub(1));
        self.first.saturating_mul(factor).min(self.cap)
    }

    /// The longest delay.
    #[must_use]
    pub const fn cap(self) -> Duration {
        self.cap
    }
}
