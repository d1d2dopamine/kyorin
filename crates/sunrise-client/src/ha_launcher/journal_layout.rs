//! The page viewport excludes the portrait navigation strip. Dialogs use the full surface.
#[derive(Debug)]
pub struct Frame {
    pub margin: f32,
    pub bottom: f32,
    pub nav: [f32; 4],
    pub compact: bool,
    pub portrait: bool,
}

impl Frame {
    pub fn new(w: f32, h: f32) -> Self {
        let portrait = h > w || w < 440.;
        let compact = !portrait && w < 650.;
        let margin = (w * 0.045).clamp(16., 44.);
        let bottom = if portrait { h - 56. } else { h };
        let nav = if portrait {
            [0., bottom, w, 56.]
        } else if compact {
            [8., 0., (w - 72.).min(404.), 52.]
        } else {
            let width = (w - 310.).min(424.);
            [(w - width) / 2. - 16., 0., width, 52.]
        };
        Self {
            margin,
            bottom,
            nav,
            compact,
            portrait,
        }
    }
}

pub struct Spread {
    pub artwork: [f32; 4],
    pub panel: [f32; 4],
    pub notice_y: f32,
    pub short: bool,
}

impl Spread {
    pub fn new(w: f32, bottom: f32, inset: f32, notice: bool) -> Self {
        let wide = w >= 460. && w > bottom;
        let short = bottom < 352.;
        let notice_y = bottom - 44. - if notice { 48. } else { 0. };
        let (artwork, panel) = if wide {
            let side = (w * 0.45).clamp(245., 462.);
            let left = w - side;
            let pad = (side * 0.104).clamp(14., 48.);
            let art_bottom = notice_y;
            let h = (if short && notice {
                bottom - 44.
            } else {
                notice_y
            } - 52.)
                .min(354.);
            let y = 52. + ((notice_y - 52. - h) * 0.5).clamp(0., 80.);
            (
                [0., 52., left, art_bottom - 52.],
                [left + pad, y, side - 2. * pad, h],
            )
        } else {
            let art_h = ((notice_y - 52.) * 0.48).min((notice_y - 52. - 224.).max(0.));
            (
                [0., 52., w, art_h],
                [inset, 52. + art_h, w - 2. * inset, notice_y - 52. - art_h],
            )
        };
        Self {
            artwork,
            panel,
            notice_y,
            short,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_labeled_targets_and_home_fit() {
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
            let frame = Frame::new(w, h);
            let [x, y, width, height] = frame.nav;
            assert!(
                x >= 0. && x + width <= w && y + height <= h && width / 4. >= 78. && height >= 44.
            );
            assert!(y >= frame.bottom || y + height <= 52.);
            for notice in [true, false] {
                let s = Spread::new(w, frame.bottom, frame.margin, notice);
                let [a, b, c, d] = s.artwork;
                let [l, t, r, f] = s.panel;
                assert!(a + c <= l || b + d <= t + 0.01);
                assert!(l + r <= w && r >= 188. && t >= 52. && f >= 160.);
                assert!(t + f <= frame.bottom - 44. + 0.01);
                assert!(s.notice_y + if notice { 48. } else { 0. } <= frame.bottom - 44.);
            }
        }
    }
}
