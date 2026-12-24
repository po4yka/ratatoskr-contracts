//! When the crate deletes the old rows of its two tables.

use std::time::Duration;

use tokio::time::Instant;

/// The wait after a deletion that left no old row, or that failed.
const INTERVAL: Duration = Duration::from_hours(1);

/// Decides when the next batch of old rows is deleted.
///
/// One turn deletes one batch, so that a large table delays the messages only a little each time.
#[derive(Debug, Default)]
pub(crate) struct Cleanup {
    /// `None` until the first turn, which is due at once.
    next: Option<Instant>,
}

impl Cleanup {
    /// Takes the turn when one is due. The next one is then an hour away.
    pub(crate) fn take_turn(&mut self) -> bool {
        let now = Instant::now();
        let due = self.next.is_none_or(|next| next <= now);
        if due {
            self.next = Some(now + INTERVAL);
        }
        due
    }

    /// Notes the result of a turn. After a full batch more old rows can exist, so the next turn is
    /// due at once.
    pub(crate) fn turn_ended(
        &mut self,
        table: &'static str,
        batch: u32,
        deleted: Result<u64, sqlx::Error>,
    ) {
        match deleted {
            Ok(deleted) if deleted >= u64::from(batch) => self.next = None,
            Ok(_) => {}
            Err(error) => tracing::warn!(
                table,
                error = %crate::error_text::describe(&error),
                "old rows were not deleted; the next attempt is in an hour"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cleanup, INTERVAL};

    #[tokio::test(start_paused = true)]
    async fn a_turn_is_due_at_the_start_after_a_full_batch_and_after_an_hour() {
        let mut cleanup = Cleanup::default();
        assert!(cleanup.take_turn());
        assert!(!cleanup.take_turn(), "another task has the turn");
        cleanup.turn_ended("outbox", 10, Ok(10));
        assert!(cleanup.take_turn(), "a full batch can leave old rows");
        cleanup.turn_ended("outbox", 10, Ok(9));
        assert!(!cleanup.take_turn());

        for ended in [Ok(0), Err(sqlx::Error::PoolTimedOut)] {
            tokio::time::advance(INTERVAL).await;
            assert!(cleanup.take_turn());
            cleanup.turn_ended("outbox", 10, ended);
            assert!(!cleanup.take_turn());
        }
    }
}
