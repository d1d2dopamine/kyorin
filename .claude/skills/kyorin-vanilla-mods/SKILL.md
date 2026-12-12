---
name: kyorin-vanilla-mods
description: Use when adding or modifying Kyorin built-in fair mods, the Kyorin Mods settings page, Jade-style target HUD, Dynamic Lights, Bridge Mode, or in-game HUD overlays.
---

# Kyorin built-in fair mods and HUD

## File map

- Jade-style target HUD, Compact HUD, Armor HUD, Durability Guard, AppleSkin-Lite, potion timers: `crates/sunrise-client-gameplay/src/game/interface/extras.rs`
- `Page::KyorinMods` & `Opt::Kyorin*` toggles: `crates/sunrise-client-render/src/options_ui.rs` and `crates/sunrise-client-gameplay/src/game/interface/options.rs`
- Dynamic Lights & world helpers: `crates/sunrise-client-gameplay/src/game/starling/` and `crates/sunrise-client-render/src/gfx/`
- Translations: `crates/sunrise-client/assets/sunrise/lang/` and `crates/starling-platform/assets/lang/`

## Hard invariants

- **100% vanilla in-game aesthetic.** Every in-game overlay, settings page, tooltip, and indicator must match vanilla Minecraft pixel styling and stay compatible with player resource packs. Reserve the `Kyorin Slate` visual style for the launcher only.
- **Fair QoL only.** Built-in mods must never grant unfair multiplayer advantages (no x-ray, entity radar through walls, hitbox expansion, or automated combat).
- **Exact symbol paths in `extras.rs`.**
  - Crosshair targeting uses `sunrise_gameplay_common::game::pick_entity_common::CrosshairDecision` (not under an `entities::` submodule).
  - Effective tool / block tag checks use `items.block_in_tag(...)` (not `has_block_tag`).
  - Block icon previews use `clone_stack` + `draw_item` so resource packs apply automatically.
- **Exhaustive settings wiring.** Whenever adding or renaming an `Opt::Kyorin*` or `Page::*` variant in `options_ui.rs`, update every exhaustive `match` arm including `Page::screen_id`, serialization, and localization keys.
- **Hot-path discipline.** Do not allocate strings, clone collections, or scan full entity/block lists every frame. Pre-filter by squared distance (`distance_squared` — `Vec3` does not implement `Sub` in gameplay math helpers) and gate expensive visual updates to game ticks where possible.
- **No HUD overlap.** Keep top-center Jade tooltips clear of top-bar buttons and Boss Bar, and shift top-left `Compact HUD` / `Armor HUD` right when `show_control_hub` (`H`) is visible.
- **No hardcoded user-facing strings.** Use translation keys (`Text::tr` / `lang::get`) and never mark machine translations as human-reviewed.

## Verification

- Check all `Page::` and `Opt::` match arms across `sunrise-client-render`, `sunrise-client-gameplay`, and `sunrise-client`.
- Verify zero-light, torch-lit, block-target, mob-target, and resource-pack cases separately from host compilation checks.
