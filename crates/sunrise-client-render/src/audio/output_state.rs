//! Android focus and surface notifications arrive independently and may repeat.

use std::time::{Duration, Instant};

const RESUME_DELAYS: [Duration; 2] = [Duration::from_millis(125), Duration::from_millis(375)];

#[derive(Default)]
pub(super) struct OutputState {
    pub(super) surface_suspended: bool,
    pub(super) focus_paused: bool,
    pub(super) stream_paused: bool,
    resume_at: Option<Instant>,
    resume_failures: usize,
}

impl OutputState {
    /// A newly opened CPAL stream has already started, even if its predecessor was paused.
    pub(super) fn opened(&mut self) {
        self.stream_paused = false;
        self.reset_retry();
    }

    fn reset_retry(&mut self) {
        self.resume_at = None;
        self.resume_failures = 0;
    }

    pub(super) fn resume_due(&self) -> bool {
        self.resume_at.is_some_and(|at| Instant::now() >= at)
    }

    pub(super) fn sync(&mut self, set_paused: impl FnOnce(bool) -> bool) {
        self.sync_at(Instant::now(), set_paused);
    }

    fn sync_at(&mut self, now: Instant, set_paused: impl FnOnce(bool) -> bool) {
        if self.surface_suspended || self.focus_paused {
            self.reset_retry();
            if !self.stream_paused && set_paused(true) {
                self.stream_paused = true;
            }
        } else if self.stream_paused
            && self.resume_failures <= RESUME_DELAYS.len()
            && self.resume_at.is_none_or(|at| now >= at)
        {
            if set_paused(false) {
                self.stream_paused = false;
                self.reset_retry();
            } else {
                // Android may still be restoring the output route on the first play().
                self.resume_at = RESUME_DELAYS.get(self.resume_failures).map(|d| now + *d);
                self.resume_failures += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OutputState;

    #[test]
    fn focus_and_surface_must_both_allow_playback() {
        for focus_first in [false, true] {
            let mut state = OutputState::default();
            let mut calls = Vec::new();
            let mut apply = |pause| {
                calls.push(pause);
                true
            };
            state.sync(&mut apply); // Already playing when opened.
            state.focus_paused = focus_first;
            state.surface_suspended = !focus_first;
            state.sync(&mut apply);
            state.focus_paused = true;
            state.surface_suspended = true;
            state.sync(&mut apply);
            state.focus_paused = !focus_first;
            state.surface_suspended = focus_first;
            state.sync(&mut apply);
            state.surface_suspended = false;
            state.focus_paused = false;
            state.sync(&mut apply);
            state.sync(&mut apply);
            assert_eq!(calls, [true, false]);
        }
    }

    #[test]
    fn failed_pause_can_be_retried_on_another_lifecycle_event() {
        let mut state = OutputState {
            focus_paused: true,
            ..Default::default()
        };
        state.sync(|pause| {
            assert!(pause);
            false
        });
        assert!(!state.stream_paused);
        state.sync(|pause| {
            assert!(pause);
            true
        });
        assert!(state.stream_paused);
        assert!(!state.resume_due());
    }

    #[test]
    fn transient_resume_recovers_without_another_lifecycle_event() {
        let mut state = OutputState {
            stream_paused: true,
            ..Default::default()
        };
        let now = std::time::Instant::now();
        state.sync_at(now, |pause| {
            assert!(!pause);
            false
        });
        let due = state.resume_at.unwrap();
        assert!(due > now);
        state.sync_at(now, |_| panic!("premature retry"));
        state.sync_at(due, |paused| {
            assert!(!paused);
            true
        });
        assert!(!state.stream_paused);
        assert_eq!(state.resume_at, None);
        state.sync_at(due, |_| panic!("already playing"));
    }

    #[test]
    fn persistent_failure_stops_until_a_new_pause_cycle() {
        let mut state = OutputState {
            stream_paused: true,
            ..Default::default()
        };
        let now = std::time::Instant::now();
        let mut calls = 0;
        for i in 0..20 {
            state.sync_at(now + std::time::Duration::from_secs(i), |pause| {
                assert!(!pause);
                calls += 1;
                false
            });
        }
        assert_eq!(calls, 3);
        assert_eq!(state.resume_at, None);
        state.focus_paused = true;
        state.sync(|_| panic!("already paused"));
        state.focus_paused = false;
        state.sync(|_| true);
        assert!(!state.stream_paused);
    }

    #[test]
    fn either_gate_and_replacement_cancel_pending_retry() {
        for focus in [true, false] {
            let mut state = OutputState {
                stream_paused: true,
                ..Default::default()
            };
            state.sync(|_| false);
            assert!(state.resume_at.is_some());
            state.surface_suspended = !focus;
            state.focus_paused = focus;
            state.sync(|_| panic!("must stay paused"));
            assert_eq!(state.resume_at, None);
            state.surface_suspended = false;
            state.focus_paused = false;
            state.sync(|_| false);
            assert!(state.resume_at.is_some());
            state.opened();
            assert_eq!(state.resume_at, None);
        }
    }

    #[test]
    fn a_replacement_stream_honors_the_existing_pause() {
        let mut state = OutputState {
            surface_suspended: true,
            ..Default::default()
        };
        let mut pauses = 0;
        for _ in 0..2 {
            state.opened();
            state.sync(|pause| {
                assert!(pause);
                pauses += 1;
                true
            });
        }
        assert_eq!(pauses, 2);
    }
}
