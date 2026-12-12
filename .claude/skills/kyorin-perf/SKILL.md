---
name: kyorin-perf
description: Diagnose Kyorin Android frame-pacing and far-terrain CPU problems from Starling or Kyorin diagnostics ZIPs. Use for slow frames, LOD worker spikes or before/after checks of render changes.
---

# Kyorin frame triage

Run `python3 .claude/skills/kyorin-perf/scripts/profile.py before.zip after.zip` from the repository root. Read only the counters needed for diagnosis. Do not copy a player's logs, identifiers, world data or archives into the repository.

## Identify comparable windows

- Use each JSONL header's `source_commit` and dirty flag, not the APK named by the enclosing archive. An export can contain older captures. `perf-sessions.json` is cumulative and may overlap across exports; never sum the exports.
- Read `frames.avg_fps` and `frames.p95_ms` per window, not the last `context.fps` snapshot. Separate active play, pauses, loading and warm-up. Flag partial rows, dropped samples and size-limited captures. A missing GPU measurement is not zero. Do not average percentiles.
- `lod_cpu_ms / wall_ms` estimates CPU cores occupied by this worker stage, not frame delay. Nested CPU spans overlap. GPU timestamps can arrive late. Compare worker load with render-thread `lod_results` and `lod_reduce` and visible frame tails before assigning cause.

## Check a terrain change

Trace `Lod::request_detail`, `Lod::observe`, `ReducedColumns::warm`, `Lod::apply_detail` and `ReducedColumns::get` in `crates/sunrise-client-render/src/lod.rs`. Neighboring chunks can arrive unrequested via `crates/sunrise-sim/src/save/lod.rs`. Preserve negative-coordinate floor division, stale-result handling and lazy width misses.

Run `cargo test --locked -p sunrise-client-render --lib lod::tests` and compare the same world route, render and LOD distances, resolution, FPS cap, build profile and starting temperature on the same phone. Include a cold traversal, returning to cached terrain and crossing a tile boundary. Check for holes and delayed detail. Lower worker time is not a win if render-thread stalls or terrain quality regress. Report phone results separately from host tests.
