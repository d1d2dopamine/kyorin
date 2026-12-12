//! Android focus and surface notifications arrive independently and may repeat.

#[derive(Default)]
pub(super) struct OutputState {
    pub(super) surface_suspended: bool,
    pub(super) focus_paused: bool,
    stream_paused: bool,
}

impl OutputState {
    /// A newly opened CPAL stream has already started, even if its predecessor was paused.
    pub(super) fn opened(&mut self) {
        self.stream_paused = false;
    }

    pub(super) fn sync(&mut self, set_paused: impl FnOnce(bool) -> bool) {
        let pause = self.surface_suspended || self.focus_paused;
        if self.stream_paused != pause && set_paused(pause) {
            self.stream_paused = pause;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OutputState;

    #[test]
    fn focus_and_surface_must_both_allow_playback() {
        for focus_first in [false, true] {
            let mut state = OutputState::default();
            let mut calls = Vec::new();
            let mut apply = |pause| {
                calls.push(pause);
                true
            };
            state.sync(&mut apply); // Already playing when opened.
            state.focus_paused = focus_first;
            state.surface_suspended = !focus_first;
            state.sync(&mut apply);
            state.focus_paused = true;
            state.surface_suspended = true;
            state.sync(&mut apply);
            state.focus_paused = !focus_first;
            state.surface_suspended = focus_first;
            state.sync(&mut apply);
            state.surface_suspended = false;
            state.focus_paused = false;
            state.sync(&mut apply);
            state.sync(&mut apply);
            assert_eq!(calls, [true, false]);
        }
    }

    #[test]
    fn a_failed_transition_can_be_retried() {
        let mut state = OutputState::default();
        for pause in [true, false] {
            state.focus_paused = pause;
            let mut attempts = 0;
            for success in [false, true, true] {
                state.sync(|requested| {
                    assert_eq!(requested, pause);
                    attempts += 1;
                    success
                });
            }
            assert_eq!(attempts, 2);
        }
    }

    #[test]
    fn a_replacement_stream_honors_the_existing_pause() {
        let mut state = OutputState {
            surface_suspended: true,
            ..Default::default()
        };
        let mut pauses = 0;
        for _ in 0..2 {
            state.opened();
            state.sync(|pause| {
                assert!(pause);
                pauses += 1;
                true
            });
        }
        assert_eq!(pauses, 2);
    }
}
