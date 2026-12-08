//! A stop on following windows that are shown over and over.
//!
//! When a window that komorebi has hidden is shown, as one on another workspace or
//! under the top of a stack is when the user alt-tabs to it, komorebi brings up its
//! workspace or its place in the stack. Doing that hides other windows, and if
//! anything shows one of those again, komorebi follows it back, and the two can take
//! turns too fast for the user to do anything, taking the focus with them each time.
//!
//! Nobody goes to hidden windows several times a second for seconds on end, so when
//! that is what komorebi is asked to do, it stops following them until they settle.

use std::collections::VecDeque;
use std::time::Duration;
use std::time::Instant;

/// How many times hidden windows are followed within [`WITHIN`] before it stops
const LIMIT: usize = 8;

/// The time over which [`LIMIT`] is counted
const WITHIN: Duration = Duration::from_secs(2);

/// How long hidden windows have to be left alone after it has stopped for it to
/// follow them again
const SETTLE: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub struct ReconciliationBreaker {
    /// When hidden windows were followed, within [`WITHIN`]
    followed: VecDeque<Instant>,
    /// While it has stopped, the last time it was asked to follow one
    stopped_since: Option<Instant>,
}

impl ReconciliationBreaker {
    /// Whether a hidden window that was shown at `now` is to be followed
    pub fn allow(&mut self, now: Instant) -> bool {
        if let Some(last) = self.stopped_since {
            if now.saturating_duration_since(last) < SETTLE {
                // still being asked, which is what keeps it stopped
                self.stopped_since = Some(now);
                return false;
            }

            tracing::info!("hidden windows have settled; following them again");
            self.stopped_since = None;
            self.followed.clear();
        }

        while self
            .followed
            .front()
            .is_some_and(|then| now.saturating_duration_since(*then) > WITHIN)
        {
            self.followed.pop_front();
        }

        if self.followed.len() >= LIMIT {
            tracing::warn!(
                "hidden windows were shown {} times in {}s, which is a loop and not the user; \
                 no longer following them until they have been left alone for {}s",
                self.followed.len() + 1,
                WITHIN.as_secs(),
                SETTLE.as_secs()
            );
            self.stopped_since = Some(now);
            return false;
        }

        self.followed.push_back(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn follows_windows_that_are_gone_to_by_hand() {
        let mut breaker = ReconciliationBreaker::default();
        let start = Instant::now();

        // an alt-tab to a hidden window about three times a second, for a minute,
        // is quicker than anyone keeps up
        for i in 0..170 {
            assert!(
                breaker.allow(ms(start, i * 350)),
                "alt-tab {i} was not followed"
            );
        }
    }

    #[test]
    fn follows_a_burst_up_to_the_limit() {
        let mut breaker = ReconciliationBreaker::default();
        let start = Instant::now();

        for i in 0..LIMIT as u64 {
            assert!(breaker.allow(ms(start, i * 10)));
        }
    }

    #[test]
    fn stops_following_windows_that_take_turns() {
        let mut breaker = ReconciliationBreaker::default();
        let start = Instant::now();

        // ten times a second, as was seen
        let followed = (0..30)
            .filter(|i| breaker.allow(ms(start, i * 100)))
            .count();

        assert_eq!(followed, LIMIT);
    }

    #[test]
    fn stays_stopped_while_it_is_still_being_asked() {
        let mut breaker = ReconciliationBreaker::default();
        let start = Instant::now();

        for i in 0..=LIMIT as u64 {
            breaker.allow(ms(start, i * 100));
        }

        // a loop that is no longer followed is slower, but it is not over
        let mut at = LIMIT as u64 * 100;
        for _ in 0..20 {
            at += 1500;
            assert!(!breaker.allow(ms(start, at)));
        }
    }

    #[test]
    fn follows_windows_again_once_they_have_settled() {
        let mut breaker = ReconciliationBreaker::default();
        let start = Instant::now();

        for i in 0..=LIMIT as u64 {
            breaker.allow(ms(start, i * 100));
        }

        let quiet = LIMIT as u64 * 100 + SETTLE.as_millis() as u64;
        assert!(breaker.allow(ms(start, quiet)));
        assert!(breaker.allow(ms(start, quiet + 500)));
    }

    #[test]
    fn a_followed_window_is_forgotten_after_a_while() {
        let mut breaker = ReconciliationBreaker::default();
        let start = Instant::now();

        for i in 0..LIMIT as u64 {
            assert!(breaker.allow(ms(start, i * 10)));
        }

        let later = WITHIN.as_millis() as u64 + 100;
        assert!(breaker.allow(ms(start, later)));
    }
}
