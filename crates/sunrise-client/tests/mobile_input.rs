//! Replay HUD and menu contacts through the input APIs, without a window.
//! This does not inject OS events or open a real screen. Run with:
//! cargo test --locked --no-default-features -p sunrise-client-lib --test mobile_input
use sunrise_client_lib::{
    android_control_ui::{Gesture, TouchUi},
    android_controls::{Control, Mode, TouchControls, camera_delta_with_mouse},
    gamepad::{Button, Edges, PadState},
    mouse::{LookOptions, MouseLook},
    widgets,
};
use winit::event::TouchPhase::{Cancelled, Ended, Moved, Started};

const SIZES: [(u32, u32); 3] = [(480, 270), (1280, 720), (2400, 1080)];

fn surface(w: u32, h: u32, control: Control) -> (TouchControls, [f32; 2]) {
    let mut pad = TouchControls::default();
    pad.viewport(w, h);
    let at = pad.placement(control).center;
    assert_eq!(pad.control_at(at), Some(control), "{w}x{h}");
    (pad, at)
}

#[test]
fn one_menu_press_for_short_or_held_contact_then_first_jump_after_return() {
    for (w, h) in SIZES {
        for (control, key) in [
            (Control::Pause, Button::Start),
            (Control::Inventory, Button::North),
        ] {
            for held_ticks in [0, 3] {
                let (mut pad, p) = surface(w, h, control);
                let mut edges = Edges::default();
                let mut seen = Vec::new();
                pad.update(11, p, true, false);
                for _ in 0..held_ticks {
                    seen.extend(edges.update(&pad.poll_state(), 0.5));
                }
                pad.update(11, p, false, true);
                for _ in 0..2 {
                    seen.extend(edges.update(&pad.poll_state(), 0.5));
                }
                assert_eq!(seen, [(key, true), (key, false)], "{control:?} {w}x{h}");
                pad.clear();
                let jump = pad.placement(Control::Jump).center;
                pad.update(11, jump, true, false);
                pad.update(11, jump, false, true);
                assert_eq!(
                    edges.update(&pad.poll_state(), 0.5),
                    [(Button::South, true)]
                );
                assert_eq!(
                    edges.update(&pad.poll_state(), 0.5),
                    [(Button::South, false)]
                );
            }
        }
    }
}

#[test]
fn cancelling_before_or_after_poll_discards_pending_jump_and_world_tap() {
    for (w, h) in SIZES {
        for polled in [false, true] {
            let (mut pad, j) = surface(w, h, Control::Jump);
            let mut edges = Edges::default();
            pad.settings.crosshair_gestures = true;
            let world = [0.6, 0.4];
            assert_eq!(pad.control_at(world), None);
            pad.update(1, j, true, false);
            if polled {
                assert_eq!(
                    edges.update(&pad.poll_state(), 0.5),
                    [(Button::South, true)]
                );
            }
            pad.update(2, world, true, false);
            pad.update(2, world, false, true);
            // A reset must flush both a pending button and a pending world tap.
            pad.clear();
            let state = pad.poll_state();
            assert_eq!(state, PadState::default());
            assert_eq!(pad.take_tap(), None);
            let released = edges.update(&state, 0.5);
            if polled {
                assert_eq!(released, [(Button::South, false)]);
            } else {
                assert!(released.is_empty());
            }
            assert_eq!(pad.update(1, [0.7, 0.3], false, false), [0.; 2]);
            pad.update(1, j, false, true);
            assert_eq!(pad.poll_state(), PadState::default());
            assert_eq!(pad.take_tap(), None);
            pad.update(1, world, true, false);
            pad.update(1, world, false, true);
            assert!(pad.take_tap().is_some());
            assert_eq!(pad.take_tap(), None);
        }
    }
}

#[test]
fn jump_wobble_is_quiet_but_deliberate_drag_and_another_finger_turn() {
    for (w, h) in SIZES {
        let (mut pad, p) = surface(w, h, Control::Jump);
        pad.settings.attack_button_look = true;
        pad.update(5, p, true, false);
        let turn = |pad: &mut TouchControls, id, point| {
            let d = pad.update(id, point, false, false);
            camera_delta_with_mouse(d, w, h, &pad.settings, 0.5, false, false, 1.)
        };
        // The same small finger motion on all three screens, not a held drag.
        let drift = [p[0], p[1] + 0.006];
        assert_eq!(turn(&mut pad, 5, drift), [0.; 2], "{w}x{h}");
        assert!(pad.poll_state().held(Button::South));
        pad.update(7, [0.6, 0.4], true, false);
        assert!(turn(&mut pad, 7, [0.65, 0.4])[0] > 0.);
        assert_eq!(turn(&mut pad, 5, p), [0.; 2]);
        pad.update(7, [0.65, 0.4], false, true);
        assert!(pad.poll_state().held(Button::South));
        assert!(turn(&mut pad, 5, [p[0], p[1] + 0.09])[1] > 0.);
        assert!(pad.poll_state().held(Button::South));
        pad.update(5, p, false, true);
        assert_eq!(pad.poll_state(), PadState::default());
        assert_eq!(pad.take_tap(), None);
    }
}

#[test]
fn a_world_swipe_is_not_a_tap_even_if_only_the_release_moves() {
    for (w, h) in SIZES {
        for mode in Mode::ALL {
            let mut pad = TouchControls::default();
            pad.viewport(w, h);
            pad.settings.mode = mode;
            pad.settings.crosshair_gestures = true;
            let start = [0.6, 0.4];
            assert_eq!(pad.control_at(start), None);
            // Android can report the final movement only on lift. Reuse the
            // finger id so the next genuine tap must still work after a swipe.
            for (end, tap) in [
                ([0.65, 0.4], false),
                ([0.6, 0.406], true),
                ([0.6, 0.46], false),
                (start, true),
            ] {
                for moved in [false, true] {
                    pad.update(11, start, true, false);
                    if moved {
                        pad.update(11, end, false, false);
                    }
                    pad.update(11, end, false, true);
                    assert_eq!(
                        pad.take_tap().is_some(),
                        tap,
                        "{w}x{h} {mode:?} to {end:?}, moved={moved}"
                    );
                    assert_eq!(pad.take_tap(), None);
                }
            }
        }
    }
}

#[test]
fn desktop_keeps_single_count_motion_and_drops_unfocused_delta() {
    let mut mouse = MouseLook::default();
    let options = LookOptions {
        sensitivity: 0.5,
        smooth_camera: false,
        scoping: false,
        invert_x: false,
        invert_y: false,
    };
    mouse.add_motion(1., -1.);
    let (dx, dy) = mouse
        .handle_accumulated_movement(1., true, true, options)
        .unwrap();
    assert!((dx - 1.).abs() < 1e-6 && (dy + 1.).abs() < 1e-6);
    mouse.add_motion(30., 45.);
    assert_eq!(
        mouse.handle_accumulated_movement(2., false, true, options),
        None
    );
    assert_eq!(
        mouse.handle_accumulated_movement(3., true, true, options),
        Some((0., 0.))
    );
}

#[test]
fn first_menu_tap_after_a_cancel_or_full_reset_works_once() {
    // A window can disappear with a finger down and no corresponding Ended.
    for full_reset in [false, true] {
        let mut ui = TouchUi::default();
        let old = [200., 200.];
        let fresh = [300., 200.];
        assert!(matches!(ui.gesture(9, old, Started), Gesture::None));
        assert!(ui.owns_gesture(9));
        if full_reset {
            ui.cancel();
        } else {
            assert!(matches!(ui.gesture(9, old, Cancelled), Gesture::None));
        }
        assert!(!ui.owns_gesture(9));
        assert!(matches!(ui.gesture(10, fresh, Started), Gesture::None));
        assert!(matches!(ui.gesture(9, old, Ended), Gesture::None));
        assert!(matches!(ui.gesture(10, fresh, Ended), Gesture::Tap));
        assert!(matches!(ui.gesture(10, fresh, Ended), Gesture::None));
    }
}

#[test]
fn menu_reset_discards_a_drag_before_its_deferred_press_is_taken() {
    let mut ui = TouchUi::default();
    widgets::target_as(
        [10., 50., 200., 20.],
        widgets::Kind::Slider {
            value: 0.5,
            track: [15., 190.],
        },
    );
    widgets::end_frame(widgets::generation() + 1);
    ui.defer_sliders = true;
    for reset in [false, true] {
        let origin = [100., 60.];
        assert!(!ui.direct_pointer(3, origin, Started, false));
        assert!(ui.direct_pointer(3, [120., 62.], Moved, false));
        if reset {
            ui.cancel();
            assert!(!ui.owns_gesture(3));
            assert_eq!(ui.take_slider_press(), None);
        } else {
            assert_eq!(ui.take_slider_press(), Some(origin));
            assert!(ui.direct_pointer(3, [125., 62.], Ended, false));
        }
    }
}
