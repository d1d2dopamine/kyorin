---
name: kyorin-mobile-ux
description: Use when editing Kyorin Android touch controls, mobile inventory interactions, HUD button layout, Bridge Mode, or mobile PvP ergonomics.
---

# Kyorin mobile UX and touch controls

## File map

- Inventory touch & Bedrock Drag & Drop: `crates/sunrise-client-gameplay/src/game/starling/touch/slots.rs`, `touch/mod.rs`, `touch/inventory_sort.rs`
- Android input routing & quick actions: `crates/sunrise-client-gameplay/src/game/starling/mobile_controls/mod.rs`
- Touch button layout, presets, fading & themes: `crates/sunrise-client-render/src/android_controls/layout.rs`, `android_controls.rs`, `android_controls/hud_motion.rs`
- In-game HUD styling: strictly vanilla Minecraft pixel UI (resource-pack compatible)

## Hard invariants

- **Universal Android design.** Never hardcode assumptions for a single phone brand, screen ratio, or chipset. Validate layouts across compact and wide phones.
- **Zero cheats.** Mobile PvP and Bridge Mode improve ergonomics only (clear target previews, reliable touch registration, fair camera feel). Never expand hitboxes, add auto-aim, reach extensions, or auto-clickers.
- **No desktop-mouse fallback in mobile inventory.** When `self.carried.is_some()` or tapping mobile inventory actions, keep interactions on the touch slot path (`slots.rs`). Do not fall through to desktop pointer emulation where items hover between slots.
- **Keep `Sneak` isolated from desktop Shift.** In `mobile_controls/mod.rs`, `inventory_shift` feeds `mobile_shift_down()` — only expose it for `virtual_mouse` so `SlotTouch` quick-move never pollutes `has_shift_down()`.
- **Preserve the `slot_touch_frame()` and tap-ordering contract.** Do not skip `slot_touch_frame()` with an early `return` on Android, and preserve the `slot_touch_event(events, id, t)` → `keyboard_after_tap(...)` sequence pinned by the host test in `touch/mod.rs`.
- **Server-safe paced transfers.** Inventory sorting (`Sort`, `Sort Bag`), `Take All`, and `Clear` must stay paced (`inventory_sort.rs`) and stop immediately when the active menu closes or changes.
- **Protected screen zones.** Keep top-center clear for Jade block/entity info and Boss Bar; keep top utility buttons grouped away from top-center; keep `Offhand (F)` clear of `Sneak` and right-thumb combat buttons; keep `Compact HUD` and `Armor HUD` clear of the control hub (`H`) toggle.
- **Respect player customizations.** Any default layout change must migrate only untouched factory coordinates and never overwrite custom user layouts.

## Verification

- Run `cargo test -p sunrise-client-gameplay --lib starling::touch` (when `cargo` is available) and verify `touch/mod.rs` host assertions pass.
- Check every modified button preset (`Default`, `ClawPvp`, `Minimalist`) for overlap across 16:9 and 20:9 aspect ratios and large GUI scales.
- Separate source/unit checks from real phone testing when reporting results.
