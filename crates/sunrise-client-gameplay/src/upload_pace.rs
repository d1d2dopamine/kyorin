//! How long a frame spends uploading finished chunk meshes when the player set
//! no Chunk Updates or Upload Budget.
//!
//! A fixed `AUTO_UPLOAD_TIME` (2 ms) is a small part of a 60 FPS frame but
//! three times a frame at 1,000+ FPS: while flying, every frame that took a
//! burst of meshes stood out as a 3 ms hitch, which set the 1% lows (the ocean
//! at render distance 32 most of all: its water sections are many and all
//! meshed). The budget follows the frame instead: a quarter of the recent
//! frame time, at least `AUTO_UPLOAD_MIN`, growing with the backlog so a
//! teleport's or a world's terrain still arrives at the full 2 ms a frame.
use std::time::Duration;

/// The most a frame spends uploading meshes, and what it spends while a
/// level loads.
pub const AUTO_UPLOAD_TIME: Duration = Duration::from_millis(2);
/// `AUTO_UPLOAD_TIME` while the view's terrain is still arriving (a world's
/// open, a teleport).
pub const AUTO_UPLOAD_TIME_ARRIVING: Duration = Duration::from_millis(6);
/// The least: at least one mesh goes every frame in any case.
pub const AUTO_UPLOAD_MIN: Duration = Duration::from_micros(250);
/// Waiting meshes that double the budget: past a few of these, the frame
/// takes the whole `AUTO_UPLOAD_TIME`.
const BACKLOG_STEP: usize = 256;

/// The recent frame time, smoothed so one slow frame doesn't change the
/// budget of the next ones much.
#[derive(Default)]
pub struct UploadPace {
    frame: Option<Duration>,
    recovery_frames: u8,
}

impl UploadPace {
    /// One frame's interval (start to start).
    pub fn frame(&mut self, elapsed: Duration) {
        // A frame longer than a tick (a hitch, the window hidden) says nothing of the pace.
        // A spike should not increase the next frame's mobile upload allowance.
        // Leave two frames for the queue to settle, without starving terrain arrival.
        self.recovery_frames = if self.frame.is_some_and(|avg| {
            elapsed >= Duration::from_millis(12) && elapsed > avg.saturating_mul(2)
        }) {
            2
        } else {
            self.recovery_frames.saturating_sub(1)
        };
        let elapsed = elapsed.min(Duration::from_millis(50));
        self.frame = Some(match self.frame {
            None => elapsed,
            Some(average) => (average * 15 + elapsed) / 16,
        });
    }

    /// This frame's upload time, with `backlog` meshes waiting; `arriving`: terrain arriving
    /// (world join, teleport) where uploads are prioritised.
    pub fn budget(&self, backlog: usize, arriving: bool) -> Duration {
        if arriving {
            return AUTO_UPLOAD_TIME_ARRIVING;
        }
        let Some(frame) = self.frame else {
            return AUTO_UPLOAD_TIME;
        };
        let scale = 1 + (backlog / BACKLOG_STEP) as u32;
        (frame / 4)
            .saturating_mul(scale)
            .clamp(AUTO_UPLOAD_MIN, AUTO_UPLOAD_TIME)
    }
    /// On phones even a low byte count can mean many individual GPU submissions.
    /// Keep a time ceiling alongside the player's byte and section limits.
    pub fn mobile_budget(&self, backlog: usize, arriving: bool, thermal: f32) -> Duration {
        let frame = self.frame.unwrap_or(Duration::from_micros(16_667));
        let target = if self.recovery_frames > 0 && !arriving {
            (frame / 16).min(Duration::from_micros(750))
        } else if arriving {
            (frame / 4).min(Duration::from_millis(4))
        } else if backlog >= 64 {
            (frame / 5).min(Duration::from_millis(3))
        } else {
            (frame / 8).min(AUTO_UPLOAD_TIME)
        };
        target
            .mul_f32(thermal.clamp(0.35, 1.0))
            .max(AUTO_UPLOAD_MIN)
    }

    /// The player may have selected a smaller limit than the default thermal floor.
    pub fn mobile_bytes(bytes: u64, thermal: f32) -> u64 {
        ((bytes as f32 * thermal) as u64).max(256 * 1024).min(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paced(frame_us: u64) -> UploadPace {
        let mut pace = UploadPace::default();
        for _ in 0..64 {
            pace.frame(Duration::from_micros(frame_us));
        }
        pace
    }

    #[test]
    fn mobile_spike_limits_two_frames_and_join_still_progresses() {
        let mut pace = paced(8_000);
        pace.frame(Duration::from_millis(39));
        assert!(pace.mobile_budget(80, false, 1.0) <= Duration::from_micros(750));
        assert!(pace.mobile_budget(80, true, 1.0) > Duration::from_millis(2));
        pace.frame(Duration::from_millis(8));
        assert!(pace.mobile_budget(80, false, 1.0) <= Duration::from_micros(750));
        pace.frame(Duration::from_millis(8));
        assert!(pace.mobile_budget(80, false, 1.0) > Duration::from_millis(1));
    }

    #[test]
    fn mobile_pace_accounts_for_refresh_heat_and_arrival() {
        let pace = paced(8_000);
        assert_eq!(pace.mobile_budget(2, false, 1.0), Duration::from_millis(1));
        assert_eq!(
            pace.mobile_budget(64, false, 1.0),
            Duration::from_micros(1600)
        );
        assert_eq!(pace.mobile_budget(2, true, 1.0), Duration::from_millis(2));
        assert_eq!(
            pace.mobile_budget(2, false, 0.35),
            Duration::from_micros(350)
        );
        assert_eq!(paced(1000).mobile_budget(2, false, 0.35), AUTO_UPLOAD_MIN);
        assert_eq!(
            paced(50_000).mobile_budget(2, true, 1.0),
            Duration::from_millis(4)
        );
    }

    #[test]
    fn heat_never_raises_a_manual_limit_or_creates_one_from_zero() {
        for bytes in [0, 64 * 1024, 256 * 1024] {
            assert_eq!(UploadPace::mobile_bytes(bytes, 0.35), bytes);
        }
        assert_eq!(UploadPace::mobile_bytes(2 << 20, 0.5), 1 << 20);
    }

    #[test]
    fn slow_frame_rates_keep_the_fixed_budget() {
        // 60 FPS: a quarter of the frame is past the 2 ms cap.
        assert_eq!(paced(16_667).budget(0, false), AUTO_UPLOAD_TIME);
        // Before any frame was timed, and on an arriving screen at any rate.
        assert_eq!(UploadPace::default().budget(0, false), AUTO_UPLOAD_TIME);
        assert_eq!(paced(800).budget(0, true), AUTO_UPLOAD_TIME_ARRIVING);
    }

    #[test]
    fn fast_frames_upload_a_quarter_of_a_frame_at_least_the_floor() {
        // 250 FPS: 1 ms of a 4 ms frame.
        assert_eq!(paced(4_000).budget(0, false), Duration::from_millis(1));
        // 1,250 FPS: a quarter would be 0.2 ms, under the floor.
        assert_eq!(paced(800).budget(10, false), AUTO_UPLOAD_MIN);
    }

    #[test]
    fn a_backlog_raises_the_budget_up_to_the_cap() {
        let pace = paced(2_000);
        assert_eq!(pace.budget(0, false), Duration::from_micros(500));
        assert_eq!(pace.budget(BACKLOG_STEP, false), Duration::from_millis(1));
        assert_eq!(
            pace.budget(2 * BACKLOG_STEP, false),
            Duration::from_micros(1500)
        );
        assert_eq!(pace.budget(100 * BACKLOG_STEP, false), AUTO_UPLOAD_TIME);
    }

    #[test]
    fn one_hitch_moves_the_pace_a_little() {
        let mut pace = paced(1_000);
        pace.frame(Duration::from_millis(40));
        // (15 x 1 ms + 40 ms) / 16 = 3.4375 ms: a quarter is 0.86 ms, not 10.
        assert_eq!(pace.budget(0, false), Duration::from_nanos(859_375));
    }
}
