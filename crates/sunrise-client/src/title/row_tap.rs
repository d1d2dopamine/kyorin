//! A touch opens a playable list entry; the trailing menu selects it
//! for the existing Edit/Delete buttons, even if it is already selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowPress {
    #[default]
    Pointer,
    Tap,
    Hold,
}

/// A list can change without opening a new screen (filtering or LAN discovery).
/// The target follows the save folder or server address, not the visible index.
#[derive(Debug, PartialEq, Eq)]
pub enum RowTarget {
    World(String),
    Server { address: String, name: String },
    Lan(String),
    Empty,
}

const MENU_WIDTH: f32 = 28.0;
pub(crate) const MENU_INSET: f32 = if cfg!(target_os = "android") {
    MENU_WIDTH
} else {
    0.0
};

impl RowPress {
    pub fn from_hold(elapsed: std::time::Duration) -> Self {
        if elapsed.as_millis() >= 500 {
            Self::Hold
        } else {
            Self::Tap
        }
    }

    pub(crate) fn opens(self, desktop: bool, relative_x: f32, width: f32, menu: bool) -> bool {
        match self {
            Self::Pointer => desktop,
            Self::Hold => false,
            Self::Tap => !menu || relative_x < width - MENU_WIDTH,
        }
    }
}

#[cfg(target_os = "android")]
pub(crate) fn draw_menu(
    batch: &mut crate::hud::HudBatch,
    atlas: &crate::hud::HudAtlas,
    text_start: usize,
    left: f32,
    row_top: f32,
    width: f32,
) {
    let x = left + width - MENU_WIDTH;
    // Reserve the entire trailing column. Long names and status text must
    // neither cover the control nor look like they are part of its target.
    batch.clip_since(text_start, left, row_top, x - 2.0, row_top + 36.0);
    let y = row_top + 2.0;
    batch.sprite_scaled(
        atlas,
        "widget/button",
        x,
        y,
        MENU_WIDTH - 2.0,
        32.0,
        u32::MAX,
    );
    for dx in [7.0, 12.0, 17.0] {
        batch.fill(atlas, x + dx, y + 15.0, 2.0, 2.0, u32::MAX);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn touch_opens_the_body_but_the_menu_and_hold_only_select() {
        for width in [270.0, 305.0] {
            for selected in [false, true] {
                assert!(RowPress::Tap.opens(selected, 90.0, width, true));
                assert!(RowPress::Tap.opens(selected, width - MENU_WIDTH - 0.01, width, true));
                assert!(!RowPress::Tap.opens(selected, width - MENU_WIDTH, width, true));
                assert!(!RowPress::Tap.opens(selected, width - 0.01, width, true));
                assert!(!RowPress::Hold.opens(selected, 90.0, width, true));
                assert_eq!(
                    RowPress::Pointer.opens(selected, 90.0, width, true),
                    selected
                );
            }
        }
        assert!(RowPress::Tap.opens(false, 300.0, 305.0, false));
        assert_eq!(
            RowPress::from_hold(std::time::Duration::from_millis(499)),
            RowPress::Tap
        );
        assert_eq!(
            RowPress::from_hold(std::time::Duration::from_millis(500)),
            RowPress::Hold
        );
    }
}
