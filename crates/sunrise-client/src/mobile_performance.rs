//! Frame pacing decisions shared by the Android client and host-side tests.

/// Android reports SEVERE even on phones already running at 60 FPS. Lower the
/// ceiling there, and wait for LIGHT or NONE before removing the cap. A failed
/// status read is not evidence that the phone cooled down.
#[cfg(any(target_os = "android", test))]
pub(crate) fn thermal_cap(status: i32, previous: Option<i32>) -> Option<i32> {
    match status {
        0 | 1 => None,
        3 => Some(45),
        4.. => Some(30),
        _ => previous, // MODERATE or an unavailable reading.
    }
}

/// Keep the last confirmed ceiling through suspension and failed probes. A
/// restored surface needs a fresh reading even if the old deadline is close.
#[cfg(any(target_os = "android", test))]
pub(crate) struct ThermalGuard {
    pub(crate) last_poll: Option<std::time::Instant>,
    pub(crate) status: Option<i32>,
    pub(crate) cap: Option<i32>,
    suspended: bool,
}

#[cfg(any(target_os = "android", test))]
impl ThermalGuard {
    pub(crate) const fn new() -> Self {
        Self {
            last_poll: None,
            status: None,
            cap: None,
            suspended: false,
        }
    }

    pub(crate) fn suspend(&mut self) {
        self.suspended = true;
    }

    pub(crate) fn resume(&mut self) {
        if self.suspended {
            self.last_poll = None;
            self.status = None;
            self.suspended = false;
        }
    }

    pub(crate) fn poll(
        &mut self,
        now: std::time::Instant,
        probe: impl FnOnce() -> Option<i32>,
    ) -> Option<i32> {
        if self.suspended
            || self
                .last_poll
                .is_some_and(|at| now.duration_since(at) < std::time::Duration::from_secs(4))
        {
            return self.cap;
        }
        self.last_poll = Some(now);
        self.status = probe().filter(|s| *s >= 0);
        if let Some(status) = self.status {
            self.cap = thermal_cap(status, self.cap);
        }
        self.cap
    }
}

/// Stats and mesh pacing ask for the same 10-second forecast. The Android NDK
/// warns that polling faster than once per second can produce NaN. Share the
/// result (including a failed read) without waiting on another thread's probe.
#[cfg(any(target_os = "android", test))]
#[derive(Default)]
pub(crate) struct HeadroomCache {
    last: std::sync::Mutex<Option<(std::time::Instant, Option<f32>)>>,
}

#[cfg(any(target_os = "android", test))]
impl HeadroomCache {
    pub(crate) fn read(
        &self,
        now: std::time::Instant,
        probe: impl FnOnce() -> Option<f32>,
    ) -> Option<f32> {
        let mut last = self.last.try_lock().ok()?;
        if let Some((at, value)) = *last
            && now.saturating_duration_since(at) < std::time::Duration::from_secs(1)
        {
            return value;
        }
        let value = probe().filter(|v| v.is_finite() && *v >= 0.);
        *last = Some((now, value));
        value
    }
}

/// Keep the player's lower cap, including while cooling down in a menu.
pub fn frame_limit(limit: i32, menu: bool, idle_ms: i64, thermal: Option<i32>) -> i32 {
    let limit = if menu {
        limit.min(if idle_ms > 700 { 24 } else { 60 })
    } else {
        limit
    };
    thermal.map_or(limit, |cap| limit.min(cap))
}

/// A guided run must not buy average FPS with noticeably longer slow frames
/// or a worse Android thermal state. Missing sensor data is not a zero reading.
pub fn steady_enough(
    baseline_p99: f32,
    candidate_p99: f32,
    baseline_heat: Option<i32>,
    candidate_heat: Option<i32>,
) -> bool {
    baseline_p99 > 0.0
        && candidate_p99 > 0.0
        && candidate_p99 <= baseline_p99 * 1.10
        && !matches!((baseline_heat, candidate_heat), (Some(a), Some(b)) if b >= 3 && b > a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_real_resume_refreshes_the_guard_and_unknown_never_cools_it() {
        let start = std::time::Instant::now();
        let at = |ms| start + std::time::Duration::from_millis(ms);
        let mut guard = ThermalGuard::new();
        assert_eq!(guard.poll(start, || Some(0)), None);
        guard.resume();
        assert_eq!(guard.poll(at(100), || panic!()), None);
        for (ms, reading, cap) in [
            (500, Some(3), Some(45)),
            (750, None, Some(45)),
            (850, Some(4), Some(30)),
            (900, Some(-1), Some(30)),
            (1000, Some(2), Some(30)),
            (1100, Some(1), None),
        ] {
            let previous = guard.cap;
            guard.suspend();
            assert_eq!(guard.poll(at(ms), || panic!()), previous);
            guard.resume();
            assert_eq!(guard.poll(at(ms), || reading), cap);
            assert_eq!(guard.status, reading.filter(|v| *v >= 0));
            guard.resume();
            assert_eq!(guard.poll(at(ms + 1), || panic!()), cap);
        }
    }

    #[test]
    fn long_session_holds_through_threshold_noise_and_recovers_on_a_real_poll() {
        let start = std::time::Instant::now();
        let mut guard = ThermalGuard::new();
        for cycle in 0..450 {
            for (step, (reading, expected)) in [
                (Some(3), Some(45)),
                (Some(2), Some(45)),
                (Some(3), Some(45)),
                (None, Some(45)),
                (Some(4), Some(30)),
                (Some(2), Some(30)),
                (Some(-1), Some(30)),
                (Some(0), None),
            ]
            .into_iter()
            .enumerate()
            {
                let t = start + std::time::Duration::from_secs(cycle * 32 + step as u64 * 4);
                assert_eq!(guard.poll(t, || reading), expected);
                assert_eq!(
                    guard.poll(t + std::time::Duration::from_millis(3999), || panic!()),
                    expected
                );
            }
        }
        guard.suspend();
        assert_eq!(
            guard.poll(start + std::time::Duration::from_secs(20_000), || panic!()),
            None
        );
    }

    #[test]
    fn forecast_is_shared_across_readers_and_expires_after_idle() {
        let cache = HeadroomCache::default();
        let start = std::time::Instant::now();
        let at = |ms| start + std::time::Duration::from_millis(ms);
        let mut calls = 0;
        for ms in (0..60_000).step_by(500) {
            for interval in [1_000, 2_500] {
                if ms % interval == 0 {
                    assert_eq!(
                        cache.read(at(ms), || {
                            calls += 1;
                            Some(0.95)
                        }),
                        Some(0.95)
                    );
                }
            }
        }
        assert_eq!(calls, 60);
        assert_eq!(cache.read(at(120_000), || Some(0.)), Some(0.));
    }

    #[test]
    fn forecast_rate_limits_failures_and_never_waits_for_an_inflight_probe() {
        let cache = HeadroomCache::default();
        let start = std::time::Instant::now();
        for (i, unavailable) in [None, Some(f32::NAN), Some(-1.)].into_iter().enumerate() {
            let at = start + std::time::Duration::from_secs(i as u64);
            assert_eq!(
                cache.read(at, || {
                    assert_eq!(cache.read(at, || panic!()), None);
                    unavailable
                }),
                None
            );
            assert_eq!(
                cache.read(at + std::time::Duration::from_millis(999), || panic!()),
                None
            );
        }
        assert_eq!(
            cache.read(start + std::time::Duration::from_secs(3), || Some(1.2)),
            Some(1.2)
        );
    }

    #[test]
    fn severe_heat_reduces_a_sixty_fps_game_without_raising_lower_limits() {
        let cap = thermal_cap(3, None);
        assert_eq!(frame_limit(60, false, 0, cap), 45);
        assert_eq!(frame_limit(30, false, 0, cap), 30);
        assert_eq!(frame_limit(60, true, 701, cap), 24);
        assert_eq!(frame_limit(0, false, 0, cap), 0);
        for status in 4..=6 {
            assert_eq!(thermal_cap(status, cap), Some(30));
        }
    }

    #[test]
    fn thermal_guard_holds_at_moderate_and_on_read_errors_until_cool() {
        assert_eq!(thermal_cap(2, None), None);
        assert_eq!(thermal_cap(-1, None), None);
        for cap in [Some(45), Some(30)] {
            assert_eq!(thermal_cap(2, cap), cap);
            assert_eq!(thermal_cap(-1, cap), cap);
            assert_eq!(thermal_cap(1, cap), None);
            assert_eq!(thermal_cap(0, cap), None);
        }
    }

    #[test]
    fn idle_limit_only_applies_after_the_threshold_in_menus() {
        assert_eq!(frame_limit(120, true, 700, None), 60);
        assert_eq!(frame_limit(120, true, 701, None), 24);
        assert_eq!(frame_limit(120, false, 701, None), 120);
        assert_eq!(frame_limit(120, true, -1, None), 60);
    }

    #[test]
    fn user_and_thermal_limits_are_respected() {
        assert_eq!(frame_limit(20, true, 701, Some(30)), 20);
        assert_eq!(frame_limit(120, true, 701, Some(30)), 24);
        assert_eq!(frame_limit(120, true, 0, Some(45)), 45);
        assert_eq!(frame_limit(120, false, 0, Some(30)), 30);
        assert_eq!(frame_limit(0, false, 0, Some(30)), 0);
    }

    #[test]
    fn reject_stutters_and_new_severe_heat() {
        assert!(steady_enough(20.0, 22.0, None, None));
        assert!(!steady_enough(20.0, 22.5, None, None));
        assert!(!steady_enough(20.0, 18.0, Some(2), Some(3)));
        assert!(steady_enough(20.0, 18.0, Some(3), Some(2)));
        assert!(steady_enough(20.0, 18.0, None, Some(2)));
        assert!(!steady_enough(20.0, 0.0, None, None));
    }
}
