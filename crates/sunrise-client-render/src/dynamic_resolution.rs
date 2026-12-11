//! Dynamic Resolution: the world's resolution scale follows the GPU's frame time toward a target
//! frame rate, between the Resolution Scale setting (the floor) and 100%.
//!
//! The setting is the lowest scale the player accepts; where the GPU has room for more, the
//! scale rises toward 100% a step at a time, and falls back toward the floor where frames take
//! longer than the target allows. A verdict is the median GPU time of a window of frames, which
//! a few slow frames (a chunk load) don't move, and a step up is taken only when the frame would
//! still fit if its cost grew with the pixels: most of a frame doesn't, so it errs toward
//! staying.
//!
//! Each change has a price: new render targets, and history that starts over (TAA, and a
//! shader pack's own: its denoised light, reflections and accumulation). So a shader pack gets
//! the gentle pace (long windows, big steps, a long rest after each change): walking from a
//! heavy scene to a light one changes the scale once, not every few frames. Without a pack the
//! quick pace follows the scene within a second.
//!
//! Nothing here draws or reads the GPU: the caller feeds it the frames and applies the scale it
//! answers.

/// How fast the scale follows the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// A shader pack: its history is expensive to start over.
    Gentle,
    /// Sunrise's own renderer.
    Quick,
}

impl Pace {
    /// Milliseconds of frames in one verdict.
    fn window_ms(self) -> f64 {
        match self {
            Pace::Gentle => 3_000.0,
            Pace::Quick => 500.0,
        }
    }
    /// Milliseconds of frames after a change before the next verdict counts, while the new
    /// targets and the restarted history settle.
    fn settle_ms(self) -> f64 {
        match self {
            Pace::Gentle => 8_000.0,
            Pace::Quick => 1_000.0,
        }
    }
    /// Percentage points per change.
    fn step(self) -> u32 {
        match self {
            Pace::Gentle => 10,
            Pace::Quick => 5,
        }
    }
}

/// The frame is too slow when its GPU time passes the target's frame time by this share.
const DOWN_ABOVE: f32 = 1.05;
/// A step up is taken when the frame, its cost grown with the pixels, stays under this share.
const UP_BELOW: f32 = 0.95;
/// Timed frames a window needs for a verdict (a GPU without timestamps gives none).
const MIN_TIMED: usize = 8;

/// The scale in use and what it has measured since the last verdict.
#[derive(Clone, Debug, Default)]
pub struct DynamicResolution {
    gpu: Vec<f32>,
    // Android devices without reliable GPU timestamps use whole-frame and CPU samples.
    frames: Vec<f32>,
    cpu: Vec<f32>,
    mobile_profile: Option<(u32, u32, Pace)>,
    stable_ms: f64,
    window_ms: f64,
    since_change_ms: f64,
    /// The scale in use, in percent; `None` until the first change (the floor).
    scale: Option<u32>,
}

impl DynamicResolution {
    pub fn new() -> Self {
        Self::default()
    }

    /// Back to the floor, with nothing measured (turned off, or the world changed).
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// The scale in use, in percent, for a Resolution Scale of `floor`: never below it, never
    /// above 100% unless the floor itself is (then it is the floor).
    pub fn scale(&self, floor: u32) -> u32 {
        self.scale.unwrap_or(floor).clamp(floor, floor.max(100))
    }

    /// On Android the usual 100% setting means native with a 70% safety floor.
    /// A specific lower setting remains the player's floor. Supersampling stays fixed.
    pub fn mobile_scale(&self, configured: u32) -> u32 {
        if configured > 100 {
            return configured;
        }
        let floor = if configured == 100 {
            70
        } else {
            configured.max(1)
        };
        self.scale.unwrap_or(configured).clamp(floor, 100)
    }

    /// Keep the HUD native. Change the world's targets only after sustained pressure,
    /// with a slower recovery so the renderer does not repeatedly rebuild its history.
    pub fn observe_mobile(
        &mut self,
        gpu_ms: Option<f32>,
        cpu_ms: f32,
        frame_ms: f32,
        configured: u32,
        target_fps: u32,
        pace: Pace,
    ) -> Option<u32> {
        let profile = (configured, target_fps, pace);
        if self.mobile_profile != Some(profile) {
            self.discard_window();
            self.mobile_profile = Some(profile);
            self.since_change_ms = 0.0;
        }
        if !(1..=100).contains(&configured)
            || !(0.1..=250.0).contains(&frame_ms)
            || !cpu_ms.is_finite()
            || cpu_ms < 0.0
        {
            self.discard_window();
            return None;
        }
        self.window_ms += f64::from(frame_ms);
        self.since_change_ms += f64::from(frame_ms);
        self.frames.push(frame_ms);
        self.cpu.push(cpu_ms);
        if let Some(gpu) = gpu_ms.filter(|ms| ms.is_finite() && *ms > 0.0) {
            self.gpu.push(gpu);
        }
        if self.window_ms < pace.window_ms() || self.frames.len() < MIN_TIMED {
            return None;
        }
        let elapsed = self.window_ms;
        self.window_ms = 0.0;
        let frame = median(&mut self.frames);
        let cpu = median(&mut self.cpu);
        let timed = self.gpu.len() >= MIN_TIMED;
        let gpu = if timed {
            median(&mut self.gpu)
        } else {
            self.gpu.clear();
            frame
        };
        let target = 1000.0 / target_fps.max(1) as f32;
        let floor = if configured == 100 { 70 } else { configured };
        let now = self.mobile_scale(configured);
        let up = (now + pace.step()).min(100);
        let down = if timed {
            gpu > target * DOWN_ABOVE
        } else {
            // Missing timestamps: don't mistake slow simulation ticks for GPU pressure.
            frame > target * 1.12 && cpu < target * 0.90
        };
        let room = if timed {
            gpu * (up as f32 / now as f32).powi(2) < target * 0.90
        } else {
            frame <= target * 1.03 && cpu < target * 0.80
        };
        if !down && room {
            self.stable_ms += elapsed;
        } else {
            self.stable_ms = 0.0;
        }
        if self.since_change_ms < pace.settle_ms() {
            return None;
        }
        let next = if down {
            let step = if timed && gpu > target * 1.4 {
                10
            } else {
                pace.step()
            };
            now.saturating_sub(step).max(floor)
        } else if self.stable_ms >= if timed { 2000.0 } else { 5000.0 } {
            up
        } else {
            now
        };
        if next == now {
            return None;
        }
        self.scale = Some(next);
        self.stable_ms = 0.0;
        self.since_change_ms = 0.0;
        Some(next)
    }

    /// Do not mix menu, loading, or old target measurements into the next window.
    pub fn discard_window(&mut self) {
        self.gpu.clear();
        self.cpu.clear();
        self.frames.clear();
        self.window_ms = 0.0;
        self.stable_ms = 0.0;
    }

    /// One frame: its GPU time where its timestamps have arrived, and its whole time, in
    /// milliseconds. Answers the new scale, in percent, when this frame completed a window that
    /// changed it.
    pub fn observe(
        &mut self,
        gpu_ms: Option<f32>,
        frame_ms: f32,
        floor: u32,
        target_fps: u32,
        pace: Pace,
    ) -> Option<u32> {
        self.window_ms += f64::from(frame_ms);
        self.since_change_ms += f64::from(frame_ms);
        if let Some(gpu) = gpu_ms {
            self.gpu.push(gpu);
        }
        // A window lasts its time and holds enough timed frames: a slow scene (or timestamps that
        // arrive with gaps) keeps gathering past the time rather than starting over with too few,
        // which would never judge the scenes that most need a lower scale. A GPU that can't be
        // timed gathers nothing and so leaves the scale alone.
        if self.window_ms < pace.window_ms() || self.gpu.len() < MIN_TIMED {
            return None;
        }
        self.window_ms = 0.0;
        let gpu = median(&mut self.gpu);
        // At or above 100% there is nothing to vary; a change still settling isn't judged yet.
        if floor >= 100 || self.since_change_ms < pace.settle_ms() {
            return None;
        }
        let target = 1000.0 / target_fps.max(1) as f32;
        let now = self.scale(floor);
        let next = if gpu > target * DOWN_ABOVE && now > floor {
            now.saturating_sub(pace.step()).max(floor)
        } else if now < 100 {
            let up = (now + pace.step()).min(100);
            let grown = (up as f32 / now as f32).powi(2);
            if gpu * grown < target * UP_BELOW {
                up
            } else {
                now
            }
        } else {
            now
        };
        if next == now {
            return None;
        }
        self.scale = Some(next);
        self.since_change_ms = 0.0;
        Some(next)
    }
}

fn median(values: &mut Vec<f32>) -> f32 {
    let mid = values.len() / 2;
    let value = *values.select_nth_unstable_by(mid, f32::total_cmp).1;
    values.clear();
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ms` milliseconds of frames, each `gpu` long on the GPU and `frame` long in all; the last
    /// answer.
    fn run(
        d: &mut DynamicResolution,
        ms: f64,
        gpu: f32,
        frame: f32,
        floor: u32,
        pace: Pace,
    ) -> Option<u32> {
        let mut answer = None;
        let mut t = 0.0;
        while t < ms {
            if let Some(scale) = d.observe(Some(gpu), frame, floor, 60, pace) {
                answer = Some(scale);
            }
            t += f64::from(frame);
        }
        answer
    }

    fn phone(
        d: &mut DynamicResolution,
        count: usize,
        gpu: Option<f32>,
        cpu: f32,
        frame: f32,
        setting: u32,
    ) -> u32 {
        for _ in 0..count {
            d.observe_mobile(gpu, cpu, frame, setting, 60, Pace::Quick);
        }
        d.mobile_scale(setting)
    }

    #[test]
    fn native_mobile_setting_has_a_floor_and_recovers_slowly() {
        let mut d = DynamicResolution::new();
        assert_eq!(d.mobile_scale(100), 100);
        assert_eq!(phone(&mut d, 40, Some(25.), 4., 25., 100), 90);
        assert_eq!(phone(&mut d, 400, Some(25.), 4., 25., 100), 70);
        assert_eq!(phone(&mut d, 100, Some(6.), 4., 16., 100), 70);
        assert_eq!(phone(&mut d, 1000, Some(6.), 4., 16., 100), 100);
        assert_eq!(phone(&mut d, 400, Some(25.), 4., 25., 85), 85);
        assert_eq!(phone(&mut d, 400, Some(25.), 4., 25., 120), 120);
    }

    #[test]
    fn fallback_ignores_cpu_bound_frames_and_isolated_spikes() {
        let mut d = DynamicResolution::new();
        assert_eq!(phone(&mut d, 400, None, 21., 25., 100), 100);
        for _ in 0..60 {
            phone(&mut d, 1, None, 4., 95., 100);
            phone(&mut d, 15, None, 4., 16., 100);
        }
        assert_eq!(d.mobile_scale(100), 100);
        assert!(phone(&mut d, 100, None, 5., 25., 100) < 100);
        assert_eq!(phone(&mut d, 2400, None, 4., 16., 100), 100);
    }

    #[test]
    fn refresh_target_and_pauses_do_not_reuse_stale_samples() {
        let mut d = DynamicResolution::new();
        for _ in 0..100 {
            d.observe_mobile(Some(12.), 4., 12., 100, 60, Pace::Quick);
        }
        assert_eq!(d.mobile_scale(100), 100);
        for _ in 0..100 {
            d.observe_mobile(Some(12.), 4., 12., 100, 120, Pace::Quick);
        }
        assert!(d.mobile_scale(100) < 100);
        let before = d.mobile_scale(100);
        d.discard_window();
        assert_eq!(
            d.observe_mobile(None, 0., 5000., 100, 120, Pace::Quick),
            None
        );
        assert_eq!(d.mobile_scale(100), before);
        d.reset();
        assert_eq!(d.mobile_scale(100), 100);
    }

    #[test]
    fn it_starts_at_the_floor_and_climbs_while_there_is_room() {
        let mut d = DynamicResolution::new();
        assert_eq!(d.scale(70), 70);
        // 8 ms of a 16.7 ms budget: room to grow, one step per window and settle.
        assert_eq!(run(&mut d, 1_200.0, 8.0, 8.0, 70, Pace::Quick), Some(75));
        assert_eq!(run(&mut d, 30_000.0, 8.0, 8.0, 70, Pace::Quick), Some(100));
        assert_eq!(d.scale(70), 100);
    }

    #[test]
    fn a_slow_frame_steps_down_but_never_below_the_floor() {
        let mut d = DynamicResolution::new();
        run(&mut d, 30_000.0, 8.0, 8.0, 70, Pace::Quick);
        assert_eq!(d.scale(70), 100);
        // 25 ms against 16.7: down a step at a time, to the floor and no further.
        run(&mut d, 60_000.0, 25.0, 25.0, 70, Pace::Quick);
        assert_eq!(d.scale(70), 70);
    }

    #[test]
    fn a_slow_scene_still_steps_down() {
        let mut d = DynamicResolution::new();
        run(&mut d, 30_000.0, 8.0, 8.0, 70, Pace::Quick);
        assert_eq!(d.scale(70), 100);
        // 10 FPS: five frames in a 500 ms window, fewer than a verdict needs; the window keeps
        // gathering until it has them.
        run(&mut d, 60_000.0, 100.0, 100.0, 70, Pace::Quick);
        assert_eq!(d.scale(70), 70);
    }

    #[test]
    fn a_frame_near_the_target_stays_put() {
        let mut d = DynamicResolution::new();
        // 15 ms: under the target, but a step up (75 -> 80%) would make it 17 ms.
        assert_eq!(run(&mut d, 60_000.0, 15.0, 16.0, 75, Pace::Quick), None);
        assert_eq!(d.scale(75), 75);
    }

    #[test]
    fn the_gentle_pace_takes_big_steps_and_long_rests() {
        let mut d = DynamicResolution::new();
        // The first window (3 s) can't count yet: a change rests 8 s, and the first counts
        // from the start.
        assert_eq!(run(&mut d, 7_000.0, 8.0, 8.0, 70, Pace::Gentle), None);
        assert_eq!(run(&mut d, 3_000.0, 8.0, 8.0, 70, Pace::Gentle), Some(80));
        // Then nothing for the 8 s rest.
        assert_eq!(run(&mut d, 7_000.0, 8.0, 8.0, 70, Pace::Gentle), None);
        assert_eq!(d.scale(70), 80);
    }

    #[test]
    fn nothing_changes_at_or_above_100_or_without_gpu_times() {
        let mut d = DynamicResolution::new();
        assert_eq!(run(&mut d, 30_000.0, 30.0, 30.0, 100, Pace::Quick), None);
        assert_eq!(d.scale(120), 120);
        let mut d = DynamicResolution::new();
        for _ in 0..1_000 {
            assert_eq!(d.observe(None, 8.0, 70, 60, Pace::Quick), None);
        }
        assert_eq!(d.scale(70), 70);
    }

    #[test]
    fn reset_goes_back_to_the_floor() {
        let mut d = DynamicResolution::new();
        run(&mut d, 30_000.0, 8.0, 8.0, 70, Pace::Quick);
        d.reset();
        assert_eq!(d.scale(70), 70);
    }
}
