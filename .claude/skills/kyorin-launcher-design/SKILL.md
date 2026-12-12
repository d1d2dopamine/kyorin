---
name: kyorin-launcher-design
description: Use when changing Kyorin Android launcher layout, navigation, status copy, input hit regions, or localized Kyorin Settings entry points.
---

# Kyorin field journal

- Start in `crates/sunrise-client/src/ha_launcher/`: `launcher_pages.rs` draws the shell, registers hit regions and dispatches actions. `journal_layout.rs` owns the rail and Play spread; `journal.rs` draws its two pages. Use logical pixels from `Ui::mobile`, not framebuffer pixels.
- Put the real launch state, game version, current profile and one primary action on the first page. Keep file operations paired by purpose on the facing page. Compute status from the actual install, sign-in or transfer state. Never invent a last world, progress, health measurement or successful recovery.
- Preserve the chosen theme. On dark Slate, use pine for the binding, ivory for the title and brass for the state. Prefer thin dividers to nested panels. The survey is fixed geometry, not an animated backdrop. No extra redraw loop, network query, asset load or disk scan to decorate a frame.
- Keep one rectangle for drawing and activation. For scrolling rows, register full rectangles in `list_targets` and only clipped areas in `targets`; keep `list_view` aligned. Touch must not reach a slider, camera gesture or button under a modal. Reserve corners for focus and support reduced motion.
- Check fresh setup, sign-in, ready, failed launch, update and shader recovery, pause/resume/cancel, profile selection, appearance, diagnostics and benchmark. Include 480×270, 760×410 and 340×640 logical layouts, long account names and large interface scale. Check that the seventh page stays reachable and that controller focus follows scrolling. Verify idle redraw behavior separately.
- Retitle game settings through the three existing `sunrise.pages.open.sunrise_settings`, `sunrise.pages.settings` and `sunrise.pages.settings.tooltip` values in `crates/sunrise-client/assets/sunrise/lang`. Preserve the vanilla widgets, language keys, profile paths and credits. Do not mark a translation as human-reviewed.
- Run `rustc --edition 2024 --test crates/sunrise-client/src/ha_launcher/journal_layout.rs -o /tmp/kyorin-layout && /tmp/kyorin-layout` and `python3 packaging/android/build_apk.py --abi arm64-v8a --profile quick --check`. Report device screenshots and interaction checks separately from source or geometry tests.
