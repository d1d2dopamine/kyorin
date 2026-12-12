//! Optional launch confirmation. Navigation, back and ordinary taps are silent.
use std::sync::{Arc, OnceLock};

pub const RATE: u32 = 24_000;

pub fn launch_samples() -> Arc<Vec<f32>> {
    static CACHE: OnceLock<Arc<Vec<f32>>> = OnceLock::new();
    CACHE.get_or_init(|| Arc::new(synthesize())).clone()
}

fn synthesize() -> Vec<f32> {
    use std::f32::consts::TAU;

    // A single damped pulse with a smooth attack, not a notification melody.
    let len = RATE as usize * 48 / 1000;
    (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let attack = (t / 0.003).min(1.0);
            let release = ((len - 1 - i) as f32 / (RATE as f32 * 0.010)).min(1.0);
            let envelope = attack * attack * release * release * (-85.0 * t).exp();
            let tone = (TAU * 410.0 * t).sin() + 0.16 * (TAU * 690.0 * t).sin();
            0.052 * tone * envelope
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_quiet_and_cached_without_a_click_at_the_edges() {
        let pcm = launch_samples();
        assert!(Arc::ptr_eq(&pcm, &launch_samples()));
        assert!(pcm.len() <= RATE as usize / 20);
        assert!(pcm.iter().all(|v| v.is_finite() && v.abs() < 0.05));
        assert!(pcm.iter().any(|v| v.abs() > 0.02));
        assert_eq!(pcm.first(), Some(&0.0));
        assert_eq!(pcm.last(), Some(&0.0));
    }

    #[test]
    fn launch_pulse_fades_without_a_second_attack() {
        let pcm = launch_samples();
        let peaks: Vec<f32> = pcm
            .chunks_exact(RATE as usize / 125)
            .map(|frame| frame.iter().map(|x| x.abs()).fold(0.0, f32::max))
            .collect();
        assert!(peaks.len() >= 4);
        assert!(peaks.windows(2).all(|p| p[0] > p[1]));
        assert!(peaks.last().unwrap() < &(peaks[0] * 0.05));
    }
}
