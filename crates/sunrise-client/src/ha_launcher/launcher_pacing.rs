//! Android winit polls immediately for a queued redraw, regardless of WaitUntil.
//! Only queue timer-driven frames when due; input and completed work are urgent.
use std::time::{Duration, Instant};

pub(super) const HIGHLIGHT: Duration = Duration::from_millis(160);
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
const IDLE: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(super) struct FrameClock {
    last_draw: Option<Instant>,
    animating: bool,
}

impl FrameClock {
    pub(super) fn drawn(&mut self, now: Instant) {
        self.last_draw = Some(now);
    }

    pub(super) fn schedule(
        &mut self,
        now: Instant,
        animating: bool,
        dirty: bool,
    ) -> (bool, Instant) {
        // The last poll can consume a result that removes the very reason
        // to animate (atlas ready, download finished). Paint it once.
        let finished = self.animating && !animating;
        self.animating = animating;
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
    fn pending_redraw_is_not_a_sleep_on_android() {
        let start = Instant::now();
        let mut now = start;
        let mut clock = FrameClock::default();
        for _ in 0..60 {
            assert!(clock.schedule(now, true, false).0);
            clock.drawn(now);
            let (request, next) = clock.schedule(now + Duration::from_millis(2), true, false);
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
        assert!(clock.schedule(now, true, true).0);
        assert!(clock.schedule(now, false, false).0);
        assert_eq!(clock.schedule(now, false, false), (false, now + IDLE));
        assert!(clock.schedule(now, false, true).0);
    }

    #[test]
    fn a_missed_redraw_gets_a_future_poll_not_a_catch_up_burst() {
        let now = Instant::now();
        let mut clock = FrameClock::default();
        clock.drawn(now - Duration::from_secs(2));
        assert_eq!(clock.schedule(now, true, false), (true, now + FRAME));
        clock.drawn(now);
        assert_eq!(clock.schedule(now, true, false), (false, now + FRAME));
    }
}
