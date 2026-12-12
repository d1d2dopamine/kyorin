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

## Verify Android culling and draw order

- Use disposable profiles. Load an unmarked legacy pair of Off entity and particle choices, then check for Async and `kyorinCullingV1:true` in `sunrise-graphics.txt`. A deliberate old Off/Off pair is indistinguishable from that default. Change both back to Off, restart twice, and confirm the choices persist. Mixed or synchronous values must never be replaced.
- Distinguish the saved Auto preference from the live offer and actual GPU-culled frames. Direct draws hide the offer. Toggle Fast Multi-Draw only on a device with the required indirect-count features. A failed driver probe must stay refused after toggling. In a fault-injection build confirm only a lost GPU-culled Auto frame persists Off; ordinary surface loss must not change preferences.
- On both Adreno and Mali compare matched runs with one change at a time: indirect draws, late sky, then section occlusion. Keep identical camera paths, starting temperature, resolution, render distances and cap. Inspect fast turns around caves and chunk boundaries for missing terrain before comparing GPU p95, 1% lows, stalls and temperature. An Adreno 740 missing-chunk report in renderer construction is why Android occlusion remains opt-in.
- In a GPU capture check near opaque depth writes before distant LOD in `gfx/draw_frame.rs`. Compare terrain, exact-light items and unlit overlays at zero lights and with a torch. Confirm image parity before attributing any gain to early exits: the old zero-count light loop already did zero iterations.
- Pair suspend and trim logs. A second trim can correctly free zero after suspension evicted the tracked caches. Cache bytes are not process RSS or proof the GPU finished retiring resources.
