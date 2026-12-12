//! Android winit polls immediately for a queued redraw, regardless of WaitUntil.
//! Only queue timer-driven frames when due; input and completed work are urgent.
use std::time::{Duration, Instant};

pub(super) const HIGHLIGHT: Duration = Duration::from_millis(160);
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
const IDLE: Duration = Duration::from_millis(250);

/// Keep the old deadline while hidden: a stale line refreshes on the first
/// focused pass, not three seconds after the player returns.
pub(super) fn health_due(focused: bool, status: &str, last: Option<Instant>, now: Instant) -> bool {
    focused
        && status.is_empty()
        && last.is_none_or(|at| now.duration_since(at) >= Duration::from_secs(3))
}

#[derive(Default)]
pub(super) struct FrameClock {
    last_draw: Option<Instant>,
    animating: bool,
    missed: u8,
    retry_at: Option<Instant>,
}

impl FrameClock {
    pub(super) fn drawn(&mut self, now: Instant) {
        self.last_draw = Some(now);
    }

    // A redraw callback is not proof of presentation. A reconfigured surface
    // needs another frame even when the last animation has already stopped.
    pub(super) fn surface_result(&mut self, presented: bool) {
        if presented {
            self.retry_at = None;
            self.missed = 0;
        } else {
            let delay = (FRAME * (1 << self.missed)).min(IDLE);
            self.missed = (self.missed + 1).min(4);
            self.retry_at = self.last_draw.map(|start| start + delay);
        }
    }

    pub(super) fn schedule(
        &mut self,
        now: Instant,
        animating: bool,
        dirty: bool,
        focused: bool,
    ) -> (bool, Instant) {
        let animating = animating && focused;
        if !focused {
            self.retry_at = None;
            self.missed = 0;
        }
        // The last poll can consume a result that removes the very reason
        // to animate (atlas ready, download finished). Paint it once.
        let finished = self.animating && !animating;
        self.animating = animating;
        if let Some(retry) = self.retry_at {
            if dirty || now >= retry {
                // A delivered callback sets a fresh deadline or clears the
                // retry. Until then, unrelated wakes must not queue copies.
                self.retry_at = Some(now + IDLE);
                return (true, now + IDLE);
            }
            return (false, retry);
        }
        if !animating {
            return (dirty || finished, now + IDLE);
        }
        let due = self.last_draw.map_or(now, |last| last + FRAME);
        if dirty || now >= due {
            // A real draw will re-anchor the deadline. Don't spin if the
            // compositor is temporarily unable to deliver it.
            (true, now + FRAME)
        } else {
            (false, due)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_health_line_does_not_poll_or_delay_the_first_visible_update() {
        let start = Instant::now();
        let last = Some(start);
        for tick in 1..=240 {
            let now = start + IDLE * tick;
            assert!(!health_due(false, "", last, now));
            assert!(!health_due(true, "Downloading", last, now));
        }
        let returned = start + Duration::from_secs(60);
        assert!(health_due(true, "", last, returned));
        assert!(!health_due(
            true,
            "",
            Some(returned),
            returned + Duration::from_millis(2999)
        ));
        assert!(health_due(
            true,
            "",
            Some(returned),
            returned + Duration::from_secs(3)
        ));
    }

    #[test]
    fn pending_redraw_is_not_a_sleep_on_android() {
        let start = Instant::now();
        let mut now = start;
        let mut clock = FrameClock::default();
        for _ in 0..60 {
            assert!(clock.schedule(now, true, false, true).0);
            clock.drawn(now);
            let (request, next) = clock.schedule(now + Duration::from_millis(2), true, false, true);
            assert!(!request);
            assert_eq!(next, now + FRAME);
            now = next;
        }
        assert_eq!(now - start, FRAME * 60);
    }

    #[test]
    fn input_and_final_result_bypass_wait_and_idle_stays_quiet() {
        let now = Instant::now();
        let mut clock = FrameClock::default();
        clock.drawn(now);
        assert!(clock.schedule(now, true, true, true).0);
        assert!(clock.schedule(now, false, false, true).0);
        assert_eq!(clock.schedule(now, false, false, true), (false, now + IDLE));
        assert!(clock.schedule(now, false, true, true).0);
    }

    #[test]
    fn a_missed_redraw_gets_a_future_poll_not_a_catch_up_burst() {
        let now = Instant::now();
        let mut clock = FrameClock::default();
        clock.drawn(now - Duration::from_secs(2));
        assert_eq!(clock.schedule(now, true, false, true), (true, now + FRAME));
        clock.drawn(now);
        assert_eq!(clock.schedule(now, true, false, true), (false, now + FRAME));
    }

    #[test]
    fn lost_last_frame_retries_once_and_stops_after_present() {
        let now = Instant::now();
        for active in [true, false] {
            let mut clock = FrameClock::default();
            assert!(clock.schedule(now, active, true, true).0);
            clock.drawn(now);
            clock.surface_result(false);
            assert_eq!(
                clock.schedule(now, false, false, true),
                (false, now + FRAME)
            );
            let due = now + FRAME;
            assert!(clock.schedule(due, false, false, true).0);
            assert!(!clock.schedule(due, false, false, true).0);
            clock.drawn(due);
            clock.surface_result(true);
            assert_eq!(clock.schedule(due, false, false, true), (false, due + IDLE));
        }
    }

    #[test]
    fn unavailable_surface_backs_off_but_input_and_focus_still_win() {
        let mut now = Instant::now();
        let mut clock = FrameClock::default();
        for delay in [FRAME, FRAME * 2, FRAME * 4, FRAME * 8, IDLE, IDLE] {
            clock.drawn(now);
            clock.surface_result(false);
            assert_eq!(clock.schedule(now, true, false, true), (false, now + delay));
            now += delay;
            assert!(clock.schedule(now, true, false, true).0);
        }
        clock.drawn(now);
        clock.surface_result(false);
        assert!(clock.schedule(now, true, true, true).0);
        clock.drawn(now);
        clock.surface_result(false);
        clock.schedule(now, false, true, false);
        assert!(!clock.schedule(now + IDLE, true, false, false).0);
        assert!(clock.schedule(now + IDLE, false, true, true).0);
    }
}
