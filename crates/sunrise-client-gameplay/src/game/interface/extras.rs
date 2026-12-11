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
        // A three-slot preview above the thumb. No extra item draws on an ordinary tap.
        if let Some(hb) = &self.client.mobile.hotbar_hold
            && !hb.dropped
            && hb.slot < 9
            && hb.slot == self.common.selected
            && !self.common.spectator()
        {
            use sunrise_client::android_controls::gestures::{DROP_MS, PREVIEW_MS};
            let elapsed = hb.started.elapsed().as_millis() as u64;
            if hb.swiped || elapsed >= PREVIEW_MS {
                let center = (batch.width / 2.0 - 80.0 + hb.slot as f32 * 20.0).floor();
                let top = (batch.height - 89.0).max(3.0).floor();
                let cx = center.clamp(34.0, (batch.width - 34.0).max(34.0));
                for slot in hb.slot.saturating_sub(1)..=(hb.slot + 1).min(8) {
                    let active = slot == hb.slot;
                    let x = cx + (slot as f32 - hb.slot as f32) * 22.0;
                    let y = if active { top } else { top + 3.0 };
                    let edge = if active {
                        rgba(255, 255, 255, 240)
                    } else {
                        rgba(0, 0, 0, 145)
                    };
                    batch.fill(atlas, x - 11.0, y, 22.0, 22.0, edge);
                    batch.fill(atlas, x - 10.0, y + 1.0, 20.0, 20.0, rgba(28, 28, 30, 245));
                    if let Some(stack) = self.common.inventory[slot].as_ref() {
                        self.draw_item(batch, stack, x - 8.0, y + 3.0);
                    }
                }
                // Follow the same cancellation and timing rules as remote_drop.
                if !hb.swiped
                    && self.common.inventory[hb.slot].is_some()
                    && self.client.remote.is_some()
                {
                    let progress = (elapsed.saturating_sub(PREVIEW_MS) as f32
                        / (DROP_MS - PREVIEW_MS) as f32)
                        .min(1.0);
                    batch.fill(
                        atlas,
                        cx - 11.0,
                        top + 23.0,
                        22.0,
                        3.0,
                        rgba(25, 20, 20, 225),
                    );
                    batch.fill(
                        atlas,
                        cx - 11.0,
                        top + 23.0,
                        22.0 * progress,
                        3.0,
                        rgba(255, 100, 75, 255),
                    );
                }
            }
        }
        // Kyorin built-in mod: Mini-Block Info (mini-WAILA) pill centered at the top of the HUD.
        if touch.block_info_hud && !self.common.spectator() {
            use sunrise_gameplay_common::game::pick_ray::PickRayGameExt1 as _;
            if let Some(hit) = self.pick() {
                let pos = hit.pos;
                let state = self.common.world.block(pos[0], pos[1], pos[2]);
                let facts = self.common.res.facts().get(state);
                if state.0 != 0
                    && !matches!(
                        &*facts.name,
                        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                    )
                {
                    let name = self
                        .common
                        .block_name_plain((pos[0], pos[1], pos[2]))
                        .unwrap_or_else(|| {
                            facts
                                .name
                                .strip_prefix("minecraft:")
                                .unwrap_or(&facts.name)
                                .replace('_', " ")
                        });
                    let tool = self.common.stack_in(self.common.selected);
                    let can_harvest = !facts.requires_tool
                        || self.common.res.items().correct_for_drops(tool, &facts.name);
                    let mark = if can_harvest { "[OK] " } else { "[!] " };
                    let mark_col = if can_harvest {
                        rgba(85, 255, 85, 255)
                    } else {
                        rgba(255, 95, 95, 255)
                    };
                    let breaking = self.touch_mining_progress().clamp(0.0, 1.0);
                    let pct = if breaking > 0.01 {
                        format!(" {}%", (breaking * 100.0).round() as u32)
                    } else {
                        String::new()
                    };
                    let w_mark = HudBatch::text_width(atlas, mark);
                    let w_name = HudBatch::text_width(atlas, &name);
                    let w_pct = HudBatch::text_width(atlas, &pct);
                    let pad_x = 5.0_f32;
                    let pill_w = (w_mark + w_name + w_pct + pad_x * 2.0).ceil();
                    let pill_h = if breaking > 0.01 { 16.0 } else { 13.0 };
                    let has_boss = !self
                        .client
                        .boss_overlay
                        .bars(sunrise_client::boss_overlay::now_millis())
                        .is_empty();
                    let px = ((batch.width - pill_w) * 0.5).floor();
                    let py = if has_boss { 28.0 } else { 4.0 };
                    batch.fill(atlas, px, py, pill_w, pill_h, rgba(0, 0, 0, 130));
                    batch.fill(atlas, px, py, pill_w, 1.0, rgba(255, 255, 255, 40));
                    let tx = px + pad_x;
                    let ty = py + 3.0;
                    batch.text(atlas, mark, tx, ty, mark_col, true);
                    batch.text(atlas, &name, tx + w_mark, ty, rgba(255, 255, 255, 255), true);
                    if !pct.is_empty() {
                        batch.text(
                            atlas,
                            &pct,
                            tx + w_mark + w_name,
                            ty,
                            rgba(170, 255, 170, 255),
                            true,
                        );
                        let bw = (pill_w - 6.0).max(4.0);
                        batch.fill(atlas, px + 3.0, py + 13.0, bw, 2.0, rgba(40, 40, 40, 220));
                        batch.fill(
                            atlas,
                            px + 3.0,
                            py + 13.0,
                            (bw * breaking).max(1.0),
                            2.0,
                            rgba(85, 255, 85, 255),
                        );
                    }
                }
            }
        }
        // Kyorin built-in mod: Durability Guard warning pill centered above hotbar.
        if touch.durability_guard
            && let Some((ref label, rem, at)) = self.client.mobile.durability_warn
            && at.elapsed() < Duration::from_millis(3200)
        {
            let msg = format!("Low Durability: {label} ({rem})");
            let tw = HudBatch::text_width(atlas, &msg);
            let pill_w = (tw + 10.0).ceil();
            let px = ((batch.width - pill_w) * 0.5).floor();
            let py = (batch.height - 54.0).floor();
            batch.fill(atlas, px, py, pill_w, 13.0, rgba(32, 10, 10, 175));
            batch.fill(atlas, px, py, pill_w, 1.0, rgba(255, 100, 80, 220));
            batch.fill(atlas, px, py + 12.0, pill_w, 1.0, rgba(255, 100, 80, 220));
            batch.text(atlas, &msg, px + 5.0, py + 3.0, rgba(255, 170, 85, 255), true);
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
