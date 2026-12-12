---
name: kyorin-thermal
description: Investigate Kyorin Android heat, thermal throttling and idle frame pacing from diagnostics, then validate changes to the frame guard.
---

# Trace a thermal response

Start with `manifest.json` → `source_commit` and the matching source. A ZIP can include older logs and rolling captures from other launches. Check the session boundaries before attributing a transition to a build. Keep the ZIP and player data out of Git.

1. Match `thermal guard status=` in `latest.log` to the player's limit. The line logs a **change in ceiling**, not achieved FPS. No line does not imply a cool device. `perf-sessions.json` accumulates per-setup maxima across runs; don't add overlapping exports or infer a timeline from those maxima.
2. In `sunrise-performance-*.jsonl`, compare `frames.avg_fps`, `window_wall_ms`, and `context.thermal.status` for like-for-like windows. Separate paused, interactive menu and active gameplay. The rolling `context.fps` can stay high while a paused window already runs at the idle cap. Missing temperatures are unknown; sensor labels and maxima vary by device. A truncated capture cannot establish time spent hot across the whole run.
3. Trace `thermal_fps_cap` in `crates/sunrise-client/src/android.rs` through `mobile_performance.rs` and `framerate_limit_and_cap` in `crates/sunrise-client-gameplay/src/game/interface/options.rs`. Check the battery setting and native hooks after the guard. A display refresh vote is not a measured refresh rate.

Run the Android workflow's host check from the repo root:

```sh
out=$(mktemp -d)
rustc --edition 2024 --test crates/sunrise-client/src/mobile_performance.rs -o "$out/mobile-tests" && "$out/mobile-tests"
```

On the same phone, compare two builds using the same world, route, settings, brightness, charging state and starting temperature. Capture a steady gameplay interval, a hands-off pause and a return to play. Check that the cap lowers actual demand under thermal pressure, stays below any stricter player limit and recovers when cool. Compare time at severe or higher, battery temperature change, frame-time p99 and input responsiveness. Keep Android's protections enabled; do not force overheating. Report policy tests separately from measured changes on hardware.
