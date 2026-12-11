//! Frame pacing decisions shared by the Android client and host-side tests.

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
