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
    #[cfg(target_os = "android")]
    jade: sunrise_client::android_controls::hud_motion::Jade,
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
        {
            self.draw_kyorin_hud(batch);
            let first = batch.vertices.len();
            if !self.client.debug
                && self.client.screen == Screen::Playing
                && self.client.settings.touch.block_info_hud
                && !self.common.spectator()
            {
                let mut jade = std::mem::take(&mut self.client.extras.jade);
                self.draw_jade_hud(batch, &mut jade);
                if batch.vertices.len() > first {
                    self.client.extras.jade = jade;
                }
            } else {
                self.client.extras.jade = Default::default();
            }
        }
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
        // Clear the top-left Control Hub button `H` ([3, 3, 33, 20]) when visible.
        let hud_x = if touch.show_control_hub {
            40.0_f32
        } else {
            4.0_f32
        };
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
            let px = hud_x;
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
            let mut slot_x = hud_x;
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

    /// Jade-inspired vanilla top-center HUD card for blocks (icon, title, block state properties,
    /// effective tool + harvestability check, mining progress bar, mod namespace) and mobs (name,
    /// health bar + HP, armor, baby/tamed/sitting badges).
    #[cfg(target_os = "android")]
    fn draw_jade_hud(
        &self,
        batch: &mut HudBatch,
        jade: &mut sunrise_client::android_controls::hud_motion::Jade,
    ) {
        let now = std::time::Instant::now();
        let reduced = sunrise_client::android_control_theme::motion::game_animations_disabled();
        let first = batch.vertices.len();
        use sunrise_client::hud::rgba;
        use sunrise_gameplay_common::game::block_items::BlockItemsGameExt1 as _;
        use sunrise_gameplay_common::game::pick_entity_common::CrosshairDecision;

        let atlas = &self.client.gui.atlas;
        let has_boss = !self
            .client
            .boss_overlay
            .bars(sunrise_client::boss_overlay::now_millis())
            .is_empty();
        let top_y = if has_boss { 28.0_f32 } else { 5.0_f32 };

        match self.compute_crosshair_decision() {
            CrosshairDecision::Entity(hit) => {
                let Some(mob) = self
                    .common
                    .entities
                    .mobs
                    .iter()
                    .find(|m| !m.removed && m.core.id == hit.id)
                else {
                    return;
                };
                let title = mob
                    .custom_name
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| jade_pretty_id(&mob.kind.id));
                let hp = mob.health.max(0.0);
                let max_hp = mob.kind.max_health.max(hp).max(1.0);
                let hp_frac = (hp / max_hp).clamp(0.0, 1.0);
                let (alpha, shown_hp) = jade.show(now, reduced, Some((hit.id, hp_frac)));
                let hp_text = if (hp - hp.round()).abs() < 0.05 && (max_hp - max_hp.round()).abs() < 0.05 {
                    format!("HP: {} / {}", hp.round() as u32, max_hp.round() as u32)
                } else {
                    format!("HP: {hp:.1} / {max_hp:.1}")
                };
                let mut tags = Vec::new();
                if mob.kind.armor > 0.0 {
                    tags.push(format!("Armor: {}", mob.kind.armor.round() as u32));
                }
                if mob.is_baby() {
                    tags.push("Baby".into());
                }
                if mob.extra.tame {
                    tags.push("Tamed".into());
                }
                if mob.extra.sitting_pose {
                    tags.push("Sitting".into());
                }
                let tag_line = tags.join(" • ");
                let mod_name = jade_namespace(&mob.kind.id);

                let bar_w = 88.0_f32;
                let w_title = HudBatch::text_width(atlas, &title);
                let w_hp = HudBatch::text_width(atlas, &hp_text);
                let w_tags = if tag_line.is_empty() {
                    0.0
                } else {
                    HudBatch::text_width(atlas, &tag_line)
                };
                let w_mod = HudBatch::text_width(atlas, &mod_name);
                let content_w = w_title.max(w_hp).max(w_tags).max(w_mod).max(bar_w);
                let pad_x = 7.0_f32;
                let card_w = (content_w + pad_x * 2.0).ceil();
                let mut card_h = 4.0 + 10.0 + 10.0 + 6.0 + 10.0 + 3.0;
                if !tag_line.is_empty() {
                    card_h += 10.0;
                }
                let px = ((batch.width - card_w) * 0.5).floor();
                let py = top_y;
                draw_jade_frame(batch, atlas, px, py, card_w, card_h);

                let tx = px + pad_x;
                let mut cy = py + 4.0;
                batch.text(atlas, &title, tx, cy, rgba(255, 255, 255, 255), true);
                cy += 10.0;
                let hp_col = if hp_frac > 0.5 {
                    rgba(255, 110, 110, 255)
                } else if hp_frac > 0.25 {
                    rgba(255, 185, 85, 255)
                } else {
                    rgba(255, 75, 75, 255)
                };
                batch.text(atlas, &hp_text, tx, cy, hp_col, true);
                cy += 10.0;
                let bw = (card_w - pad_x * 2.0).max(40.0);
                batch.fill(atlas, tx, cy, bw, 3.0, rgba(35, 16, 16, 235));
                batch.fill(
                    atlas,
                    tx,
                    cy,
                    (bw * shown_hp).max(if hp > 0.0 { 1.0 } else { 0.0 }),
                    3.0,
                    rgba(225, 65, 65, 255),
                );
                cy += 6.0;
                if !tag_line.is_empty() {
                    batch.text(atlas, &tag_line, tx, cy, rgba(195, 205, 215, 255), true);
                    cy += 10.0;
                }
                batch.text(atlas, &mod_name, tx, cy, rgba(115, 175, 255, 255), true);
                batch.alpha_since(first, alpha);
            }
            CrosshairDecision::Block(hit) => {
                let pos = hit.pos;
                let state = self.common.world.block(pos[0], pos[1], pos[2]);
                let facts = self.common.res.facts().get(state);
                if state.0 == 0
                    || matches!(
                        &*facts.name,
                        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                    )
                {
                    return;
                }
                let title = self
                    .common
                    .block_name_plain((pos[0], pos[1], pos[2]))
                    .unwrap_or_else(|| jade_pretty_id(&facts.name));
                let icon = self.clone_stack(pos, false);
                let items = self.common.res.items();
                let tool = self.common.stack_in(self.common.selected);
                let can_harvest =
                    !facts.requires_tool || items.correct_for_drops(tool, &facts.name);

                let effective_tool = if items.block_in_tag("minecraft:mineable/pickaxe", &facts.name) {
                    Some("Pickaxe")
                } else if items.block_in_tag("minecraft:mineable/axe", &facts.name) {
                    Some("Axe")
                } else if items.block_in_tag("minecraft:mineable/shovel", &facts.name) {
                    Some("Shovel")
                } else if items.block_in_tag("minecraft:mineable/hoe", &facts.name) {
                    Some("Hoe")
                } else {
                    None
                };

                let prop_line = self
                    .common
                    .pack
                    .assets
                    .registry
                    .state(state)
                    .and_then(|bs| jade_block_property(&facts.name, |k| bs.properties.get(k).map(|s| s.as_str())));

                let tool_line = match (effective_tool, facts.requires_tool) {
                    (Some(t), _) => Some((
                        if can_harvest { "[OK] " } else { "[!] " },
                        t.to_owned(),
                        if can_harvest {
                            rgba(85, 255, 85, 255)
                        } else {
                            rgba(255, 95, 95, 255)
                        },
                    )),
                    (None, true) => Some((
                        if can_harvest { "[OK] " } else { "[!] " },
                        "Tool required".into(),
                        if can_harvest {
                            rgba(85, 255, 85, 255)
                        } else {
                            rgba(255, 95, 95, 255)
                        },
                    )),
                    (None, false) => None,
                };

                let breaking = self.touch_mining_progress().clamp(0.0, 1.0);
                let show_break = breaking > 0.01;
                let break_pct = if show_break {
                    format!(" {}%", (breaking * 100.0).round() as u32)
                } else {
                    String::new()
                };
                let mod_name = jade_namespace(&facts.name);

                let w_title = HudBatch::text_width(atlas, &title)
                    + if show_break {
                        HudBatch::text_width(atlas, &break_pct)
                    } else {
                        0.0
                    };
                let w_prop = prop_line
                    .as_ref()
                    .map_or(0.0, |(s, _)| HudBatch::text_width(atlas, s));
                let w_tool = tool_line.as_ref().map_or(0.0, |(m, t, _)| {
                    HudBatch::text_width(atlas, m) + HudBatch::text_width(atlas, t)
                });
                let w_mod = HudBatch::text_width(atlas, &mod_name);
                let text_w = w_title.max(w_prop).max(w_tool).max(w_mod).max(52.0);

                let icon_col = if icon.is_some() { 22.0_f32 } else { 0.0_f32 };
                let pad_x = 6.0_f32;
                let card_w = (pad_x * 2.0 + icon_col + text_w).ceil();
                let mut rows = 2usize; // title + namespace
                if prop_line.is_some() {
                    rows += 1;
                }
                if tool_line.is_some() {
                    rows += 1;
                }
                let mut card_h = (8.0 + rows as f32 * 10.0).max(if icon.is_some() { 26.0 } else { 22.0 });
                if show_break {
                    card_h += 5.0;
                }
                let px = ((batch.width - card_w) * 0.5).floor();
                let py = top_y;
                draw_jade_frame(batch, atlas, px, py, card_w, card_h);

                if let Some(stack) = &icon {
                    let iy = (py + (card_h - 16.0 - if show_break { 4.0 } else { 0.0 }) * 0.5).floor();
                    self.draw_item(batch, stack, px + pad_x, iy);
                }

                let tx = px + pad_x + icon_col;
                let mut cy = py + 4.0;
                batch.text(atlas, &title, tx, cy, rgba(255, 255, 255, 255), true);
                if show_break {
                    let wt = HudBatch::text_width(atlas, &title);
                    batch.text(atlas, &break_pct, tx + wt, cy, rgba(155, 255, 155, 255), true);
                }
                cy += 10.0;
                if let Some((text, col)) = &prop_line {
                    batch.text(atlas, text, tx, cy, *col, true);
                    cy += 10.0;
                }
                if let Some((mark, tool_name, col)) = &tool_line {
                    let wm = HudBatch::text_width(atlas, mark);
                    batch.text(atlas, mark, tx, cy, *col, true);
                    batch.text(atlas, tool_name, tx + wm, cy, rgba(205, 210, 218, 255), true);
                    cy += 10.0;
                }
                batch.text(atlas, &mod_name, tx, cy, rgba(115, 175, 255, 255), true);

                if show_break {
                    let bw = (card_w - 8.0).max(16.0);
                    let by = py + card_h - 4.0;
                    batch.fill(atlas, px + 4.0, by, bw, 2.0, rgba(35, 38, 46, 230));
                    batch.fill(
                        atlas,
                        px + 4.0,
                        by,
                        (bw * breaking).max(1.0),
                        2.0,
                        rgba(85, 255, 85, 255),
                    );
                }
                batch.alpha_since(first, jade.show(now, reduced, None).0);
            }
            CrosshairDecision::Miss => {}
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

#[cfg(target_os = "android")]
fn draw_jade_frame(
    batch: &mut HudBatch,
    atlas: &sunrise_client::hud::HudAtlas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    use sunrise_client::hud::rgba;
    let bg = rgba(14, 17, 23, 198);
    let outer = rgba(0, 0, 0, 235);
    let inner = rgba(123, 167, 194, 115);
    // Clipped 1px dark outer frame + 1px soft slate inner border (vanilla Jade look).
    batch.fill(atlas, x + 1.0, y, w - 2.0, 1.0, outer);
    batch.fill(atlas, x + 1.0, y + h - 1.0, w - 2.0, 1.0, outer);
    batch.fill(atlas, x, y + 1.0, 1.0, h - 2.0, outer);
    batch.fill(atlas, x + w - 1.0, y + 1.0, 1.0, h - 2.0, outer);
    batch.fill(atlas, x + 1.0, y + 1.0, w - 2.0, h - 2.0, bg);
    batch.fill(atlas, x + 1.0, y + 1.0, w - 2.0, 1.0, inner);
    batch.fill(atlas, x + 1.0, y + h - 2.0, w - 2.0, 1.0, inner);
    batch.fill(atlas, x + 1.0, y + 2.0, 1.0, h - 4.0, inner);
    batch.fill(atlas, x + w - 2.0, y + 2.0, 1.0, h - 4.0, inner);
}

#[cfg(target_os = "android")]
fn jade_pretty_id(id: &str) -> String {
    let raw = id.split(':').next_back().unwrap_or(id);
    raw.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => {
                    let mut s = first.to_uppercase().to_string();
                    s.push_str(chars.as_str());
                    s
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(target_os = "android")]
fn jade_namespace(id: &str) -> String {
    let ns = id.split(':').next().unwrap_or("minecraft");
    if ns == "minecraft" {
        "Minecraft".into()
    } else {
        jade_pretty_id(ns)
    }
}

#[cfg(target_os = "android")]
fn jade_block_property<'a>(
    block_name: &str,
    get: impl Fn(&str) -> Option<&'a str>,
) -> Option<(String, u32)> {
    use sunrise_client::hud::rgba;
    if let Some(age_s) = get("age")
        && let Ok(age) = age_s.parse::<u32>()
    {
        let max_age = match block_name {
            "minecraft:wheat"
            | "minecraft:carrots"
            | "minecraft:potatoes"
            | "minecraft:melon_stem"
            | "minecraft:pumpkin_stem" => Some(7),
            "minecraft:beetroots"
            | "minecraft:nether_wart"
            | "minecraft:sweet_berry_bush" => Some(3),
            "minecraft:cocoa" => Some(2),
            "minecraft:pitcher_crop" => Some(4),
            _ => None,
        };
        if let Some(max) = max_age {
            return if age >= max {
                Some(("Growth: Mature".into(), rgba(85, 255, 85, 255)))
            } else {
                let pct = ((age as f32 / max as f32) * 100.0).round() as u32;
                Some((format!("Growth: {pct}%"), rgba(235, 235, 165, 255)))
            };
        }
    }
    if let Some(honey) = get("honey_level") {
        let col = if honey == "5" {
            rgba(255, 210, 85, 255)
        } else {
            rgba(215, 215, 200, 255)
        };
        return Some((format!("Honey: {honey}/5"), col));
    }
    if let Some(power) = get("power") {
        let col = if power != "0" {
            rgba(255, 95, 85, 255)
        } else {
            rgba(175, 175, 175, 255)
        };
        return Some((format!("Redstone: {power}"), col));
    }
    if block_name == "minecraft:composter"
        && let Some(level) = get("level")
    {
        return Some((format!("Compost: {level}/8"), rgba(205, 195, 155, 255)));
    }
    if block_name == "minecraft:respawn_anchor"
        && let Some(charges) = get("charges")
    {
        return Some((format!("Charges: {charges}/4"), rgba(200, 145, 255, 255)));
    }
    if block_name == "minecraft:note_block"
        && let Some(note) = get("note")
    {
        let inst = get("instrument").unwrap_or("harp");
        return Some((format!("Note: {note} ({inst})"), rgba(195, 225, 255, 255)));
    }
    if let Some(lit) = get("lit")
        && matches!(
            block_name,
            "minecraft:furnace"
                | "minecraft:blast_furnace"
                | "minecraft:smoker"
                | "minecraft:campfire"
                | "minecraft:soul_campfire"
        )
    {
        return if lit == "true" {
            Some(("State: Lit".into(), rgba(255, 175, 85, 255)))
        } else {
            Some(("State: Idle".into(), rgba(170, 175, 180, 255)))
        };
    }
    if get("waterlogged") == Some("true") {
        return Some(("Waterlogged".into(), rgba(110, 195, 255, 255)));
    }
    None
}
