//! Quick runs these production modules and their own tests without winit or a GPU.
//! The full client integration test (mobile_input) also exercises finger ownership,
//! cancellation, button-to-camera routing and desktop mouse motion in workspace CI.
#[path = "../../crates/sunrise-client-input/src/focus_nav.rs"]
mod focus_nav;
#[path = "../../crates/sunrise-client-render/src/android_controls/gestures.rs"]
mod gestures;
#[path = "../../crates/sunrise-client-render/src/android_controls/hud_motion.rs"]
mod hud_motion;
#[path = "../../crates/sunrise-client/src/ha_launcher/launcher_gesture.rs"]
mod launcher_gesture;

#[test]
fn a_scrub_on_a_narrow_hotbar_cannot_drop_the_neighbouring_item() {
    // All coordinates here are GUI units, not the physical display resolution.
    for (w, h) in [(240., 135.), (320., 180.), (480., 216.)] {
        let middle = w / 2.;
        let y = h - 15.;
        let slot = gestures::hotbar_slot(w, h, [middle, y]).unwrap();
        assert_eq!(slot, 4);
        assert_eq!(gestures::scrub(w, h, [middle, y], slot), (4, false));
        // A little wobble over the edge cancels dropping before it changes slot.
        for (offset, next) in [(-1., 3), (1., 5)] {
            let wobble = [middle + offset * 11., y];
            assert_eq!(gestures::scrub(w, h, wobble, slot), (4, true));
            let drag = [middle + offset * 20., h - 40.];
            assert_eq!(gestures::scrub(w, h, drag, slot), (next, true));
        }
    }
}

#[test]
fn a_launcher_swipe_returning_to_its_origin_does_not_become_a_tap() {
    for density in [1., 1.5, 3.] {
        let mut drag = launcher_gesture::Drag::new(100., 80.);
        assert_eq!(drag.update(100. + 2. * density, 80., density), 0.);
        assert!(!drag.moved);
        // A horizontal swipe has no vertical scroll delta but must cancel a click.
        assert_eq!(drag.update(100. + 24. * density, 80., density), 0.);
        assert!(drag.moved);
        assert_eq!(drag.update(100., 80., density), 0.);
        assert!(drag.moved);
    }
}
