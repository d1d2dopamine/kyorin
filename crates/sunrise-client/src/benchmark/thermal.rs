//! Detailed local runs only. No sampling or policy decisions happen here.
use serde::Serialize;
use serde_json::{Value, json};
use std::time::Instant;

#[derive(Serialize)]
struct Sample {
    t_ms: u32,
    battery_c: Option<f32>,
    cpu_zone_max_c: Option<f32>,
    thermal_status: Option<i32>,
}

#[derive(Serialize)]
struct Decision {
    t_ms: u32,
    thermal_status: Option<i32>,
    guard_cap_fps: Option<i32>,
    inherited: bool,
}

#[derive(Default)]
pub struct ThermalTimeline {
    samples: Vec<Sample>,
    guard: Vec<Decision>,
    last_frame: Option<u32>,
    truncated: bool,
}

impl ThermalTimeline {
    /// Each source has its own clock. Deduplicate by poll time, never by value.
    #[allow(clippy::too_many_arguments)]
    pub fn observe(
        &mut self,
        start: Instant,
        t_ms: u32,
        sampled: Option<Instant>,
        battery: Option<f32>,
        cpu: Option<f32>,
        status: Option<i32>,
        guard: Option<(Instant, Option<i32>, Option<i32>)>,
    ) {
        self.last_frame = Some(t_ms);
        if let Some(at) = sampled.and_then(|at| at.checked_duration_since(start)) {
            let at = at.as_millis() as u32;
            if self.samples.last().is_none_or(|s| s.t_ms < at) {
                if self.samples.len() < (super::DURATION_MS / 1000 + 2) as usize {
                    self.samples.push(Sample {
                        t_ms: at,
                        battery_c: battery.filter(|v| v.is_finite() && *v > 0.),
                        cpu_zone_max_c: cpu.filter(|v| v.is_finite() && *v > 0.),
                        thermal_status: status.filter(|v| *v >= 0),
                    });
                } else {
                    self.truncated = true;
                }
            }
        }
        if let Some((at, status, cap)) = guard {
            let ms = at.saturating_duration_since(start).as_millis() as u32;
            if self.guard.last().is_none_or(|g| g.t_ms < ms) {
                if self.guard.len() < (super::DURATION_MS / 4000 + 3) as usize {
                    self.guard.push(Decision {
                        t_ms: ms,
                        thermal_status: status.filter(|v| *v >= 0),
                        guard_cap_fps: cap,
                        inherited: at < start,
                    });
                } else {
                    self.truncated = true;
                }
            }
        }
    }

    pub(super) fn report(&self) -> Option<Value> {
        let end = self.last_frame?;
        // A missing sensor and a missed sampler pass are different. Do not
        // infer permission failure, hardware absence, or an exact poll count.
        let longest_gap = self
            .samples
            .iter()
            .map(|s| s.t_ms)
            .chain([end])
            .scan(0u32, |last, t| {
                let gap = t.saturating_sub(*last);
                *last = t;
                Some(gap)
            })
            .max();
        let mut spans = Vec::new();
        let mut decisions = self.guard.iter().peekable();
        while let Some(first) = decisions.next() {
            while decisions
                .next_if(|next| next.guard_cap_fps == first.guard_cap_fps)
                .is_some()
            {}
            let until = decisions.peek().map_or(end, |g| g.t_ms);
            spans.push(
                json!({"t_ms":first.t_ms, "duration_ms":until.saturating_sub(first.t_ms),
                "guard_cap_fps":first.guard_cap_fps}),
            );
        }
        Some(json!({
            "samples":self.samples, "guard_polls":self.guard, "guard_intervals":spans,
            "last_frame_ms":end, "truncated":self.truncated,
            "longest_unsampled_ms":longest_gap,
            "battery_readings":self.samples.iter().filter(|s| s.battery_c.is_some()).count(),
            "cpu_zone_readings":self.samples.iter().filter(|s| s.cpu_zone_max_c.is_some()).count(),
            "status_readings":self.samples.iter().filter(|s| s.thermal_status.is_some()).count(),
            "note":"One row per observed sampler pass, not per frame. Pre-run samples excluded. Gaps are unobserved, not zero. CPU is the hottest readable CPU zone, not battery or chip junction. Null temperature/status means unavailable. Guard polls are independent; inherited means the last pre-run decision. Intervals end at the last observed frame; null cap means no thermal ceiling, not actual FPS. Empty guard list means no guard poll observed."
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn sampler_identity_not_number_of_frames_or_temperature_changes() {
        let mut log = ThermalTimeline::default();
        assert!(log.report().is_none());
        let start = Instant::now();
        log.observe(
            start,
            0,
            Some(start - Duration::from_secs(5)),
            Some(29.),
            None,
            None,
            None,
        );
        for ms in 0..2000 {
            let current = start + Duration::from_millis(ms / 1000 * 1000);
            log.observe(
                start,
                ms as u32,
                Some(current),
                Some(33.),
                Some(f32::NAN),
                Some(0),
                None,
            );
        }
        log.observe(
            start,
            6000,
            Some(start + Duration::from_secs(6)),
            None,
            Some(56.),
            Some(-1),
            None,
        );
        let report = log.report().unwrap();
        let samples = report["samples"].as_array().unwrap();
        assert_eq!(samples.len(), 3);
        assert_eq!(report["longest_unsampled_ms"], 5000);
        assert_eq!(report["battery_readings"], 2);
        assert_eq!(report["cpu_zone_readings"], 1);
        assert_eq!(report["status_readings"], 2);
        assert!(samples[0]["cpu_zone_max_c"].is_null());
        assert_eq!(samples[1]["thermal_status"], 0);
        assert_eq!(samples[2]["t_ms"], 6000);
        assert_eq!(samples[2]["cpu_zone_max_c"], 56.);
        assert!(samples[2]["battery_c"].is_null());
        assert!(samples[2]["thermal_status"].is_null());
        assert_eq!(report["guard_intervals"], json!([]));
    }

    #[test]
    fn guard_is_independent_of_sampler_and_holds_through_a_failed_poll() {
        let start = Instant::now();
        let mut log = ThermalTimeline::default();
        for (t, status, cap) in [
            (0, Some(3), Some(45)),
            (4000, None, Some(45)),
            (8000, Some(1), None),
        ] {
            let at = if t == 0 {
                start - Duration::from_secs(1)
            } else {
                start + Duration::from_millis(t)
            };
            for ms in [t, t + 3000] {
                log.observe(
                    start,
                    ms as u32,
                    None,
                    None,
                    None,
                    None,
                    Some((at, status, cap)),
                );
            }
        }
        let report = log.report().unwrap();
        assert_eq!(report["guard_polls"].as_array().unwrap().len(), 3);
        assert_eq!(report["guard_polls"][0]["inherited"], true);
        assert!(report["guard_polls"][1]["thermal_status"].is_null());
        assert_eq!(
            report["guard_intervals"],
            json!([
                {"t_ms":0,"duration_ms":8000,"guard_cap_fps":45},
                {"t_ms":8000,"duration_ms":3000,"guard_cap_fps":null}
            ])
        );
    }
}
