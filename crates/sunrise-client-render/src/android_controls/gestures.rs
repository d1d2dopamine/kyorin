//! Touch geometry in HUD units. A drag keeps its original owner until lift.
pub const DROP_MS: u64 = 550;
pub const PREVIEW_MS: u64 = 130;

pub fn hotbar_slot(width: f32, height: f32, point: [f32; 2]) -> Option<usize> {
    let x = point[0] - (width / 2.0 - 90.0);
    (point[1] >= height - 30.0 && point[1] < height && (0.0..180.0).contains(&x))
        .then(|| (x / 20.0) as usize)
}

/// The extra strip above the bar lets the thumb uncover a slot while scrubbing.
/// Crossing the ordinary hitbox cancels dropping even if the finger comes back.
pub fn scrub(width: f32, height: f32, point: [f32; 2], slot: usize) -> (usize, bool) {
    let x = point[0] - (width / 2.0 - 90.0);
    let cancel = hotbar_slot(width, height, point) != Some(slot);
    if !(height - 58.0..height).contains(&point[1]) || !(0.0..180.0).contains(&x) {
        return (slot, true);
    }
    // Require two GUI units past the edge to switch. Jitter cannot toggle adjacent slots.
    let center = slot as f32 * 20.0 + 10.0;
    let next = if (x - center).abs() < 12.0 {
        slot
    } else {
        (x / 20.0) as usize
    };
    (next, cancel)
}

/// The thumb must travel from its actual touchdown, even on a fixed joystick
/// touched above its center. The guide and activation share the same line.
pub fn lock_line(center: f32, start: f32, radius: f32) -> f32 {
    (center - 1.90 * radius)
        .min(start - (1.45 * radius).max(0.16))
        .max(0.035)
}

/// Starting near the upper rim of a fixed stick must not count as a push.
pub fn sprint_push(forward: f32, travel: f32, radius: f32) -> bool {
    forward > 1.05 && travel >= (radius * 0.65).max(0.075)
}

pub fn lock_direction(dx: f32, dy: f32) -> bool {
    dy > 0.0 && dx.abs() <= dy * 0.45
}

/// Tap controls need a larger slop than a dedicated camera surface.
pub fn look_slop(camera_only: bool) -> f32 {
    if camera_only { 0.0025 } else { 0.010 }
}

/// Keep the touchdown as the anchor until there's enough motion to look.
pub(super) fn look_drag_delta(
    previous: &mut [f32; 2],
    point: [f32; 2],
    aspect: f32,
    camera_only: bool,
    dragged: &mut bool,
) -> [f32; 2] {
    let mut delta = [point[0] - previous[0], point[1] - previous[1]];
    if !*dragged {
        let distance = (delta[0] * aspect).hypot(delta[1]);
        let slop = look_slop(camera_only);
        if distance <= slop {
            return [0.; 2];
        }
        // Don't turn for the distance we already ignored as part of the tap.
        delta = delta.map(|d| d * ((distance - slop) / distance));
        *dragged = true;
    }
    *previous = point;
    delta
}

/// Cancel the tap as soon as the thumb starts steering, even if it later returns.
pub fn stop_tap(start: [f32; 2], point: [f32; 2], aspect: f32, held: std::time::Duration) -> bool {
    held <= std::time::Duration::from_millis(220)
        && ((point[0] - start[0]) * aspect).hypot(point[1] - start[1]) <= 0.020
}

/// Once below 10%, repeat only at meaningful remaining-use milestones.
pub fn warn_durability(previous: Option<(usize, u32)>, key: usize, left: u32) -> bool {
    previous
        .is_none_or(|(old, rem)| key != old || [10, 3, 1].iter().any(|&at| rem > at && left <= at))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_forward_pushes_and_high_touchdowns_do_not_lock() {
        assert!(!sprint_push(1.2, 0.02, 0.15));
        assert!(sprint_push(1.2, 0.18, 0.15));
        let line = lock_line(0.76, 0.76, 0.15);
        assert!(0.76 - 1.32 * 0.15 > line);
        assert!(0.76 - 1.91 * 0.15 < line);
        assert!(0.58 - 0.15 > lock_line(0.76, 0.58, 0.15));
        assert!(0.70 - 0.14 > lock_line(0.70, 0.70, 0.05));
        assert!(lock_line(0.25, 0.25, 0.20) > 0.0);
    }

    #[test]
    fn early_camera_response_preserves_tap_slop() {
        assert!(look_slop(true) < 0.003);
        assert_eq!(look_slop(false), 0.010);
    }

    #[test]
    fn camera_drag_starts_without_returning_the_ignored_motion() {
        for aspect in [0.5, 1., 16. / 9., 20. / 9.] {
            for camera_only in [false, true] {
                let slop = look_slop(camera_only);
                for direction in [[1. / aspect, 0.], [0., -1.], [0.6 / aspect, 0.8]] {
                    let point = |distance| direction.map(|d| 0.5 + d * distance);
                    let mut previous = point(0.);
                    let mut dragged = false;
                    assert_eq!(
                        look_drag_delta(
                            &mut previous,
                            point(0.9 * slop),
                            aspect,
                            camera_only,
                            &mut dragged
                        ),
                        [0.; 2]
                    );
                    assert_eq!(previous, point(0.));
                    assert!(!dragged);
                    let first = look_drag_delta(
                        &mut previous,
                        point(1.05 * slop),
                        aspect,
                        camera_only,
                        &mut dragged,
                    );
                    assert!(dragged);
                    for i in 0..2 {
                        assert!((first[i] - direction[i] * 0.05 * slop).abs() < 1e-6);
                    }
                    // Fine motion keeps working and returning to the origin never re-arms a tap.
                    let fine = look_drag_delta(
                        &mut previous,
                        point(1.10 * slop),
                        aspect,
                        camera_only,
                        &mut dragged,
                    );
                    for i in 0..2 {
                        assert!((fine[i] - first[i]).abs() < 1e-6);
                    }
                    let back = look_drag_delta(
                        &mut previous,
                        point(0.),
                        aspect,
                        camera_only,
                        &mut dragged,
                    );
                    assert_ne!(back, [0.; 2]);
                    assert!(dragged);
                }
            }
        }
    }

    #[test]
    fn drag_above_bar_can_select_but_never_drop() {
        assert_eq!(hotbar_slot(360., 200., [180., 155.]), None);
        assert_eq!(scrub(360., 200., [180., 155.], 2), (4, true));
        assert_eq!(scrub(360., 200., [220., 100.], 4), (4, true));
        assert_eq!(scrub(360., 200., [180., 199.], 4), (4, false));
        assert_eq!(scrub(360., 200., [90., 170.], 4), (0, true));
        assert_eq!(scrub(360., 200., [269., 170.], 4), (8, true));
        assert_eq!(scrub(360., 200., [270., 170.], 4), (4, true));
    }
    #[test]
    fn slot_boundary_has_a_dead_band() {
        assert_eq!(scrub(360., 200., [190.5, 190.], 4), (4, true));
        assert_eq!(scrub(360., 200., [192., 190.], 4), (5, true));
        assert_eq!(scrub(360., 200., [189., 190.], 5), (5, true));
        assert_eq!(scrub(360., 200., [188., 190.], 5), (4, true));
    }
    #[test]
    fn warnings_skip_repeated_contacts_but_catch_multi_point_damage() {
        assert!(warn_durability(None, 0, 40));
        assert!(!warn_durability(Some((0, 40)), 0, 39));
        assert!(warn_durability(Some((0, 11)), 0, 8));
        assert!(!warn_durability(Some((0, 3)), 0, 2));
        assert!(warn_durability(Some((0, 2)), 0, 1));
        assert!(warn_durability(Some((0, 2)), 101, 2));
    }

    #[test]
    fn a_stop_tap_cannot_be_a_steering_drag_or_long_hold() {
        use std::time::Duration;
        let start = [0.2, 0.8];
        let quick = Duration::from_millis(100);
        assert!(stop_tap(start, [0.205, 0.805], 2., quick));
        assert!(!stop_tap(start, [0.22, 0.8], 2., quick));
        assert!(!stop_tap(start, start, 2., Duration::from_millis(221)));
    }

    #[test]
    fn diagonal_movement_does_not_lock() {
        assert!(lock_direction(-0.2, 1.4));
        assert!(!lock_direction(1.4, 1.4));
        assert!(!lock_direction(-1.4, 1.4));
        assert!(!lock_direction(0.8, 1.4));
        assert!(!lock_direction(0., -2.));
    }
}
