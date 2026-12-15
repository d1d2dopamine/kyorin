---
name: kyorin-perf
description: Diagnose Kyorin Android frame-pacing and far-terrain CPU problems from Kyorin diagnostics or benchmark ZIPs. Use for slow frames, LOD worker spikes or before/after checks of render changes.
---

# Kyorin frame triage

Run `python3 .claude/skills/kyorin-perf/scripts/profile.py before.zip after.zip` from the repository root. Read only the counters needed for diagnosis. Do not copy a player's logs, identifiers, world data or archives into the repository.

## Five-stage Android benchmark

After installation, choose Benchmark on the launcher home page or Options → Diagnostics → Run Benchmark on the title screen. Use Saved benchmarks → Save ZIP for each run. Compare two exported ZIPs with the command above, not the separate Quick diagnostics archive. The reader never needs the log. Compare matching builds/settings on one phone, account for frame caps and battery mode, and report unknown GPU samples as unavailable. The target duration is 285 seconds after world entry. Check `duration_ms` for the actual finish. Verify cancellation leaves no report and never modifies a player world.

The first 45 seconds repeat at 240 s. Compare the two seconds after each camera cut (15 vs 255, 30 vs 270) separately from sustained flight. If tails shrink on repetition while draw counts match, check cold chunk work in a windowed capture; if not, check CPU/GPU pacing. A warm-minus-cold delta alone cannot distinguish throttling from cached terrain, weather transitions or changed rendering scale.

For terrain gaps, read the [terrain table](../../../docs/android-diagnostics.md#check-a-stutter) separately from frame times. Use the actual camera clock when recorded. A nonzero draw call is not proof of a visible chunk. Check `forest_peak` separately from camera changes.

## Identify comparable windows

- Use each JSONL header's `source_commit` and dirty flag, not the APK named by the enclosing archive. An export can contain older captures. `perf-sessions.json` is cumulative and may overlap across exports; never sum the exports.
- Read `frames.avg_fps` and `frames.p95_ms` per window, not the last `context.fps` snapshot. Separate active play, pauses, loading and warm-up. Flag partial rows, dropped samples and size-limited captures. A missing GPU measurement is not zero. Do not average percentiles.
- `lod_cpu_ms / wall_ms` estimates CPU cores occupied by this worker stage, not frame delay. Nested CPU spans overlap. GPU timestamps can arrive late. Compare worker load with render-thread `lod_results` and `lod_reduce` and visible frame tails before assigning cause.

## Check a terrain change

Trace `Lod::request_detail`, `Lod::observe`, `ReducedColumns::warm`, `Lod::apply_detail` and `ReducedColumns::get` in `crates/sunrise-client-render/src/lod.rs`. Neighboring chunks can arrive unrequested via `crates/sunrise-sim/src/save/lod.rs`. Preserve negative-coordinate floor division, stale-result handling and lazy width misses.

Run `cargo test --locked -p sunrise-client-render --lib lod::tests` and compare the same world route, render and LOD distances, resolution, FPS cap, build profile and starting temperature on the same phone. Include a cold traversal, returning to cached terrain and crossing a tile boundary. Check for holes and delayed detail. Lower worker time is not a win if render-thread stalls or terrain quality regress. Report phone results separately from host tests.
