//! Sunrise's extras in the game (`docs/extras.md`).
//! Each hook does nothing while its extra is off and no mod uses it.

use super::Screen;
use std::time::Duration;
use sunrise_client::{
    extras::Corner,
    extras_hud::{self, Corners},
    hud::HudBatch,
};

#[derive(Default)]
pub(in crate::game) struct ExtrasState {
    /// Captured before pre listeners; shared by the draw and post listeners.
    pub(in crate::game) frame_partial_ticks: Option<(f32, f32)>,
}

impl crate::game::ClientGame<'_> {
    /// Once per frame: capture frame timing and dispatch frame preparation.
    pub fn extras_frame(&mut self, elapsed: Duration) {
        let (world_partial_tick, partial_tick) = self.frame_partial_ticks();
        self.client.extras.frame_partial_ticks = Some((world_partial_tick, partial_tick));
        self.native_render_frame_pre(elapsed, world_partial_tick, partial_tick);
        // A clear a mod asked for (in this frame's `RenderFrameEvent.Pre`, or after the last
        // frame was drawn) lands before this frame's particles are drawn, paused or not.
        self.apply_mod_particle_clear();
        self.recipes_received_now();
    }
    /// The Sunrise hook layers (hidden with F1 by the caller).
    pub(in crate::game::client_side) fn draw_extras(&mut self, batch: &mut HudBatch) {
        let mut corners = Corners::new(batch.width, batch.height, self.effect_rows_height());
        // The layers crates registered (`sunrise_hooks::hud`): none, no canvas.
        let layers = sunrise_hooks::hud::engine::all();
        if !layers.is_empty() {
            let shown = Corner::ALL.map(|corner| !(self.client.debug && corner == Corner::TopLeft));
            extras_hud::draw_layers(layers, batch, &self.client.gui.atlas, &mut corners, shown);
        }
        #[cfg(target_os = "android")]
        self.draw_kyorin_hud(batch);
    }
    /// Kyorin's vanilla-styled mobile HUD helpers: compact Bedrock-style XYZ + FPS pill
    /// and mini worn-armor icons with native durability bars. Auto-hidden under F1 and F3.
    #[cfg(target_os = "android")]
    fn draw_kyorin_hud(&self, batch: &mut HudBatch) {
        use sunrise_client::hud::rgba;
        if self.client.debug || self.client.screen != Screen::Playing {
            return;
        }
        let touch = &self.client.settings.touch;
        let atlas = &self.client.gui.atlas;
        let mut next_y = 4.0_f32;
        if touch.compact_hud
            && let Some(p) = &self.common.player
        {
            let x = p.position.x.floor() as i32;
            let y = p.position.y.floor() as i32;
            let z = p.position.z.floor() as i32;
            let fps = self.client.fps.round().max(0.0) as u32;
            let coords = format!("XYZ: {x}, {y}, {z}");
            let sep = " | ";
            let fps_str = format!("{fps} FPS");
            let w_coords = HudBatch::text_width(atlas, &coords);
            let w_sep = HudBatch::text_width(atlas, sep);
            let w_fps = HudBatch::text_width(atlas, &fps_str);
            let pad_x = 4.0_f32;
            let pill_w = (w_coords + w_sep + w_fps + pad_x * 2.0).ceil();
            let pill_h = 13.0_f32;
            let px = 4.0_f32;
            let py = next_y;
            batch.fill(atlas, px, py, pill_w, pill_h, rgba(0, 0, 0, 125));
            let tx = px + pad_x;
            let ty = py + 3.0;
            batch.text(atlas, &coords, tx, ty, rgba(255, 255, 255, 255), true);
            batch.text(
                atlas,
                sep,
                tx + w_coords,
                ty,
                rgba(170, 170, 170, 255),
                true,
            );
            let fps_color = if fps >= 50 {
                rgba(85, 255, 85, 255)
            } else if fps >= 30 {
                rgba(255, 255, 85, 255)
            } else {
                rgba(255, 85, 85, 255)
            };
            batch.text(atlas, &fps_str, tx + w_coords + w_sep, ty, fps_color, true);
            next_y = py + pill_h + 3.0;
        }
        if touch.armor_hud && !self.common.spectator() {
            let items = self.common.res.items();
            let mut slot_x = 4.0_f32;
            for piece in &self.common.armor {
                let Some(stack) = piece.as_ref() else {
                    continue;
                };
                let info = items.get(&stack.item);
                let low_durability = sunrise_items::properties::stack_bar(items, stack, info)
                    .is_some_and(|bar| bar.width <= 3);
                let cell = 18.0_f32;
                batch.fill(atlas, slot_x, next_y, cell, cell, rgba(0, 0, 0, 115));
                let border = if low_durability {
                    rgba(255, 85, 85, 225)
                } else {
                    rgba(255, 255, 255, 45)
                };
                batch.fill(atlas, slot_x, next_y, cell, 1.0, border);
                batch.fill(atlas, slot_x, next_y + cell - 1.0, cell, 1.0, border);
                batch.fill(atlas, slot_x, next_y, 1.0, cell, border);
                batch.fill(atlas, slot_x + cell - 1.0, next_y, 1.0, cell, border);
                self.draw_item(batch, stack, slot_x + 1.0, next_y + 1.0);
                slot_x += cell + 2.0;
            }
        }
        // Bedrock-style green progress bar inside a held hotbar slot before dropping the stack.
        if let Some(hb) = self.client.mobile.hotbar_hold
            && !hb.dropped
            && !hb.swiped
            && hb.slot < 9
            && self.common.inventory.get(hb.slot).and_then(|s| s.as_ref()).is_some()
        {
            let elapsed_ms = hb.started.elapsed().as_secs_f32() * 1000.0;
            if elapsed_ms >= 130.0 {
                let frac = ((elapsed_ms - 130.0) / 420.0).clamp(0.0, 1.0);
                let sx = (batch.width / 2.0 - 90.0 + hb.slot as f32 * 20.0).floor();
                let sy = (batch.height - 20.0).floor();
                let bar_w = (14.0 * frac).clamp(1.0, 14.0);
                batch.fill(atlas, sx + 2.0, sy + 1.0, 14.0, 2.0, rgba(40, 40, 40, 230));
                batch.fill(atlas, sx + 2.0, sy + 1.0, bar_w, 2.0, rgba(85, 255, 85, 255));
            }
        }
    }
    /// The height the status effect icons take at the top right
    /// (`Hud.extractEffects`: beneficial at y 1, harmful at y 26).
    pub(in crate::game::client_side) fn effect_rows_height(&self) -> f32 {
        let effects = &self.common.potions.effects.list;
        if effects.is_empty() || self.client.screen != Screen::Playing {
            return 0.0;
        }
        let harmful = effects.iter().any(|e| {
            sunrise_level::brewing::effect(e.id)
                .is_some_and(|d| d.category != sunrise_level::brewing::Category::Beneficial)
        });
        if harmful { 50.0 } else { 25.0 }
    }
}
