//! Short, original mono UI sounds; all samples are generated once in memory.
use std::sync::{Arc, OnceLock};

pub const RATE: u32 = 24_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Tap,
    Tab,
    Play,
    Cancel,
}

impl Cue {
    pub fn samples(self) -> Arc<Vec<f32>> {
        static CACHE: [OnceLock<Arc<Vec<f32>>>; 4] = [const { OnceLock::new() }; 4];
        CACHE[self as usize]
            .get_or_init(|| Arc::new(self.synthesize()))
            .clone()
    }

    fn synthesize(self) -> Vec<f32> {
        use std::f32::consts::TAU;
        let ms = match self {
            Self::Tap => 34,
            Self::Tab => 95,
            Self::Play => 148,
            Self::Cancel => 84,
        };
        let len = RATE as usize * ms / 1000;
        let mut seed = 0x7ab5_u32;
        let mut air = 0.0;
        (0..len)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let x = i as f32 / (len - 1) as f32;
                let note = |time: f32, hz: f32, decay: f32| {
                    let s = time.max(0.0);
                    (TAU * hz * s).sin() * (s * 700.0).min(1.0) * (-decay * s).exp()
                };
                let sample = match self {
                    Self::Tap => note(t, 780.0, 100.0) + 0.28 * note(t, 1220.0, 160.0),
                    Self::Tab => {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                        air += (noise - air) * (0.32 - 0.22 * x);
                        air * (4.0 * x * (1.0 - x))
                    }
                    Self::Play => note(t, 660.0, 40.0) + note(t - 0.052, 990.0, 33.0),
                    Self::Cancel => note(t, 315.0 - 65.0 * x, 41.0),
                };
                0.14 * sample * ((1.0 - x) * 10.0).min(1.0)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_bounded_and_cached_without_a_click_at_the_edges() {
        for cue in [Cue::Tap, Cue::Tab, Cue::Play, Cue::Cancel] {
            let pcm = cue.samples();
            assert!(Arc::ptr_eq(&pcm, &cue.samples()));
            assert!(pcm.len() <= RATE as usize * 150 / 1000);
            assert!(pcm.iter().all(|v| v.is_finite() && v.abs() < 0.20));
            assert!(pcm.iter().any(|v| v.abs() > 0.01));
            assert_eq!(pcm.first(), Some(&0.0));
            assert_eq!(pcm.last(), Some(&0.0));
        }
    }

    #[test]
    fn play_has_two_separate_attacks() {
        let pcm = Cue::Play.samples();
        let peak = |a: usize, b: usize| {
            pcm[a * 24..b * 24]
                .iter()
                .map(|x| x.abs())
                .fold(0.0, f32::max)
        };
        assert!(peak(0, 10) > 0.09);
        assert!(peak(45, 52) < 0.03);
        assert!(peak(52, 65) > 0.09);
    }
}
