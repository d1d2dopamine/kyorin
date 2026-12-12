//! Android HUD transitions use elapsed time, not an assumed display refresh rate.
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct ProHud {
    idle: f32,
}

impl ProHud {
    pub fn touched(&mut self) {
        self.idle = 0.0;
    }

    pub fn target(&mut self, enabled: bool, held: bool, dt: f32) -> f32 {
        if enabled && !held {
            self.idle += dt;
        } else {
            self.touched();
        }
        if self.idle >= 3.5 { 0.23 } else { 1.0 }
    }
}

#[derive(Default)]
pub struct Jade {
    visible_since: Option<Instant>,
    health: Option<Health>,
}

struct Health {
    entity: u32,
    start: Instant,
    from: f32,
    to: f32,
}

fn progress(now: Instant, since: Instant, ms: u64) -> f32 {
    let t = (now.saturating_duration_since(since).as_secs_f32()
        / Duration::from_millis(ms).as_secs_f32())
    .min(1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Jade {
    /// Fade on acquisition, not every time the crosshair crosses a block boundary.
    pub fn show(&mut self, now: Instant, reduced: bool, mob: Option<(u32, f32)>) -> (f32, f32) {
        let start = *self.visible_since.get_or_insert(now);
        let alpha = if reduced {
            1.0
        } else {
            progress(now, start, 100)
        };
        let Some((entity, hp)) = mob else {
            self.health = None;
            return (alpha, 0.0);
        };
        let h = self.health.get_or_insert(Health {
            entity,
            start: now,
            from: hp,
            to: hp,
        });
        if h.entity != entity || reduced {
            *h = Health {
                entity,
                start: now,
                from: hp,
                to: hp,
            };
        }
        let shown = h.from + (h.to - h.from) * progress(now, h.start, 160);
        if hp != h.to {
            h.start = now;
            h.from = shown;
            h.to = hp;
        }
        (alpha, shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_controls_wake_on_contact_and_do_not_dim_while_held() {
        let mut fade = ProHud::default();
        assert_eq!(fade.target(true, false, 3.49), 1.0);
        assert_eq!(fade.target(true, false, 0.02), 0.23);
        fade.touched();
        assert_eq!(fade.target(true, false, 0.01), 1.0);
        assert_eq!(fade.target(true, true, 6.0), 1.0);
        assert_eq!(fade.target(false, false, 6.0), 1.0);
    }

    #[test]
    fn jade_fades_once_and_does_not_transfer_damage_between_mobs() {
        let mut jade = Jade::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(jade.show(at(0), false, None).0, 0.0);
        assert_eq!(jade.show(at(50), false, None).0, 0.5);
        assert_eq!(jade.show(at(100), false, Some((1, 1.0))), (1.0, 1.0));
        assert_eq!(jade.show(at(120), false, Some((1, 0.5))).1, 1.0);
        assert_eq!(jade.show(at(200), false, Some((1, 0.5))).1, 0.75);
        assert_eq!(jade.show(at(280), false, Some((1, 0.5))).1, 0.5);
        assert_eq!(jade.show(at(281), false, Some((2, 0.25))).1, 0.25);
        assert_eq!(jade.show(at(282), true, Some((2, 1.0))), (1.0, 1.0));
        assert_eq!(Jade::default().show(at(0), true, None).0, 1.0);
    }
}
