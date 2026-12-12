//! Only split the intervals already counted by Renderer::last_wait. In
//! particular, do not read the clock again or drain the queue's counter twice.
use std::time::Duration;

#[derive(Clone, Copy, serde::Serialize)]
pub struct WaitPhases {
    landing_wall_ms: f32,
    queue_wait_ms: f32,
    acquire_wall_ms: f32,
    pub async_submit: bool,
    present_wall_ms: Option<f32>,
}

#[derive(Default)]
pub struct BenchmarkWait {
    enabled: bool,
    acquired: Option<(Duration, Duration, Duration)>,
    completed: Option<WaitPhases>,
}

impl BenchmarkWait {
    pub fn begin(&mut self, enabled: bool) {
        if !enabled && !self.enabled {
            return;
        }
        self.enabled = enabled;
        self.acquired = None;
        self.completed = None;
    }

    pub(super) fn acquire(&mut self, landing: Duration, queue: Duration, acquire: Duration) {
        if self.enabled {
            self.acquired = Some((landing, queue, acquire));
            self.completed = None;
        }
    }

    // None means submit_later accepted the job, not a zero-length present.
    pub(super) fn finish(&mut self, queue: Duration, present: Option<Duration>) {
        if self.enabled
            && let Some((landing, queued, acquire)) = self.acquired.take()
        {
            let ms = |d: Duration| d.as_secs_f32() * 1000.;
            self.completed = Some(WaitPhases {
                landing_wall_ms: ms(landing),
                queue_wait_ms: ms(queued + queue),
                acquire_wall_ms: ms(acquire),
                async_submit: present.is_none(),
                present_wall_ms: present.map(ms),
            });
        }
    }

    pub fn phases(&self) -> Option<WaitPhases> {
        self.completed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_skipped_and_deferred_frames_never_reuse_a_present() {
        let t = Duration::from_millis;
        let mut b = BenchmarkWait::default();
        for enabled in [false, true] {
            b.begin(enabled);
            b.acquire(t(1), t(2), t(3));
            b.finish(t(4), Some(t(5)));
            assert_eq!(b.phases().is_some(), enabled);
        }
        let sync = b.phases().unwrap();
        assert_eq!(
            (
                sync.landing_wall_ms,
                sync.queue_wait_ms,
                sync.acquire_wall_ms
            ),
            (1., 6., 3.)
        );
        assert_eq!(sync.present_wall_ms, Some(5.));
        assert!(!sync.async_submit);
        b.begin(true);
        assert!(b.phases().is_none());
        b.acquire(t(9), t(8), t(7));
        assert!(b.phases().is_none());
        b.begin(true);
        b.finish(t(3), None);
        assert!(b.phases().is_none());
        b.acquire(t(2), t(0), t(3));
        b.finish(t(0), None);
        let deferred = b.phases().unwrap();
        assert_eq!(deferred.queue_wait_ms, 0.);
        assert!(deferred.async_submit);
        assert!(deferred.present_wall_ms.is_none());
    }
}
