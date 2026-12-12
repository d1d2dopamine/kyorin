//! Logical pixels shared by drawing, hit testing and directional focus.
#[derive(Debug)]
pub struct Frame {
    pub rail: f32,
    pub step: f32,
    pub margin: f32,
    pub x: f32,
    pub width: f32,
}

impl Frame {
    pub fn new(w: f32, h: f32, pages: usize) -> Self {
        let rail = if w < 590.0 {
            50.0
        } else {
            (w * 0.21).clamp(132.0, 174.0)
        };
        let margin = ((w - rail) * 0.044).clamp(10.0, 36.0);
        Self {
            rail,
            step: ((h - 68.0) / pages as f32).min(55.0),
            margin,
            x: rail + margin,
            width: w - rail - 2.0 * margin,
        }
    }
}

pub struct Spread {
    pub hero: [f32; 4],
    pub tools: [f32; 4],
    pub notice_y: f32,
}

impl Spread {
    pub fn new(x: f32, w: f32, h: f32, notice: bool) -> Self {
        let notice_y = h - 46.0 - if notice { 48.0 } else { 0.0 };
        let available = (notice_y - 66.0).min(384.0);
        let y = 62.0 + (notice_y - 66.0 - available) * 0.32;
        let (hero, tools) = if w >= 460.0 || available < 290.0 {
            let gap = (w * 0.065).clamp(12.0, 60.0);
            let tool_w = ((w - gap) * 0.46).min(340.0);
            let hero_w = w - gap - tool_w;
            (
                [x, y, hero_w, available],
                [x + hero_w + gap, y, tool_w, available],
            )
        } else {
            let half = (available - 14.0) * 0.5;
            ([x, y, w, half], [x, y + half + 14.0, w, half])
        };
        Self {
            hero,
            tools,
            notice_y,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rail_and_spread_fit_short_landscape_and_large_type() {
        for (w, h) in [
            (320., 520.),
            (340., 640.),
            (410., 720.),
            (480., 270.),
            (540., 300.),
            (640., 320.),
            (760., 410.),
            (880., 440.),
            (1024., 600.),
            (1280., 720.),
        ] {
            let frame = Frame::new(w, h, 7);
            assert!(62.0 + 7.0 * frame.step <= h - 5.0);
            for notice in [true, false] {
                let s = Spread::new(frame.x, frame.width, h, notice);
                let [x, y, a, b] = s.hero;
                let [u, v, c, d] = s.tools;
                assert!(x > frame.rail && y >= 62.0 && u + c <= w - frame.margin + 0.01);
                assert!(x + a < u || y + b < v);
                assert!(
                    v + d <= s.notice_y && s.notice_y + if notice { 48.0 } else { 0.0 } <= h - 46.0
                );
                assert!(a >= 165.0 && c >= 152.0 && b >= 110.0 && d >= 110.0);
            }
        }
    }
}
