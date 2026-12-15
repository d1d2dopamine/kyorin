# Android diagnostics

- **Compare two builds:** run [Benchmark](#run-benchmark). It follows the same
  route in a temporary world each time.
- **Catch a stutter in your own world:** [record your play](#record-a-problem-during-play).
  Start before the problem happens, then stop and save the ZIP in the game.

These produce separate ZIPs. Kyorin does not upload either archive automatically.

## Run Benchmark

Finish installing the game first. The launcher checks for a Microsoft account
that owns Minecraft: Java Edition. If you're playing, return to the title
screen. The test uses a fixed seed and leaves your saves alone.

- **Launcher:** choose **Home → Benchmark**, or **Settings → Diagnostics**
  and tap **Run test** beside **Benchmark**.
- **Title screen:** open **Options → Diagnostics → Run Benchmark**.

For extra detail, open **Details** under **Diagnostics** before starting and
turn on **Detailed benchmark**. This adds snapshots of camera changes, terrain
loading and temperature readings where available. It doesn't record your own
world or turn on GPU profiling.

Keep Kyorin in the foreground. The timer starts when the world is ready.
The route takes 4 minutes 45 seconds, plus loading and cleanup. Each of the
first four stages lasts a minute: flight, TNT, a crowd of mobs, then a forest.
The last 45 seconds repeat the first 45 seconds of flight.

Tap **Cancel** to stop. Losing focus, suspending the app or reaching Android
thermal status 4 (critical) or higher also cancels the test. A cancelled run
does not produce a report. A run missing a stage or a 15-second leg of either
control flight cannot produce a complete report.

## Read or share a result

**Saved benchmarks** opens when a run finishes. To return later, use
**Options → Diagnostics → Saved benchmarks** on the title screen, or open
**Settings → Diagnostics** in the launcher and tap **Results** beside
**Saved tests**. Select a run, then **Save ZIP**, **Share ZIP** or **Delete**.
Review the device details and graphics settings before sharing.

- `benchmark-summary.json` contains settings, stage results and the comparison
  between flights. `duration_ms` is elapsed time at the finish;
  `planned_duration_ms` is 285000.
- `frames.jsonl` contains one row per recorded frame. A missing GPU time means
  the measurement was unavailable, not that the GPU did no work.
- `latest.log` in this ZIP contains only benchmark stage times and frame counts.
  The separate diagnostic ZIP can include text from your game logs.

Compare builds on the same phone with the same graphics settings, frame cap,
power mode and charging state. Start at similar battery temperatures. Compare
the first 45 seconds of flight with the last 45, not the whole opening minute.
A negative `thermal_comparison.warm_minus_cold_fps` means the return flight
was slower. Check frame times and Android's thermal status too: the second
flight can reuse terrain, and a slowdown alone doesn't prove overheating.

`warm_minus_cold_battery_c` compares the **peak battery temperature** in each
of those two windows, not the first and last readings of the run. The battery
sensor doesn't measure the CPU or the phone's surface. Several frames can
share one reading. Missing readings are unknown, not zero.

### Check a stutter

Check `source_commit` and `source_dirty` in each summary first. A ZIP can
come from a different build than the one currently installed. From the
repository root, compare two saved benchmark ZIPs without unpacking them:

```sh
python3 .claude/skills/kyorin-perf/scripts/profile.py before.zip after.zip
```

The `after_turn_s` rows compare frame intervals in the two seconds after
each scheduled flight turn. Compare 15 with 255 and 30 with 270. A steady
frame rate doesn't tell you whether the terrain came back.

The next table checks `section_draw_calls` at startup and at every route
change, including the move to the arena at 60 seconds. It starts at the
recorded `camera_ms` and matching frame in detailed reports. Ordinary and
older reports use the scheduled time instead. The table stops at five
seconds or the next leg, whichever comes first.

- `zero_span_ms` measures from the first zero to the next nonzero sample.
  The other times are milliseconds from the start of the run. Compare
  `first_at_ms` with `sustained_at_ms`: the latter marks the start of the
  first run of nonzero samples lasting at least 100 ms after a zero.
- `no_zero` means the sampled window had no zero. Missing counters or
  transitions, gaps of 100 ms or more and traces that end before a return
  can be confirmed give `inconclusive` instead.
- A draw call can cover multiple sections and the counter can lag. This
  is **not** a count of lost chunks or proof of what appeared on screen.
  Check `forest_peak` separately: it reports the longest frame interval in
  the forest stage, its sample time and the counter on that row.

For a closer look, turn on **Detailed benchmark** before the run:

- In `scene_transitions`, compare `camera_ms` with `scheduled_ms`. The
  camera moves **after** that frame's world update. Check `terrain_loading`
  and `pending_uploads` again in `after_500ms`, the first sample at least
  half a second later in the same leg. A missing sample isn't a zero.
- For scene changes such as the forest at 185 seconds and water at 186,
  check `scene_batches`. This field is in
  [`c2e6684f`](https://github.com/d1d2dopamine/kyorin/actions/runs/48954974788)
  but not `c905d15b`
  ([source change](https://github.com/d1d2dopamine/kyorin/commit/5b0b8d2f8e692538f52a1012211a71b3033bc393)).
  `dispatch_tick_ms` and `replies_tick_ms` are the ticks when Kyorin sent
  the batch and noticed its last successful reply. Neither is the first
  frame that showed the change. `pending_uploads` counts waiting meshes
  at dispatch, not every chunk the game still needs to load.

In either mode, `slow_intervals` keeps up to 16 intervals over 33.33 ms.
Use `frame_index` to find the row in `frames.jsonl`, counting from zero.
`frame_ms` ends at the start of that redraw, while `t_ms` is recorded
after rendering. Look at `previous` for the preceding redraw in the same
stage and at the next few rows for the effect of a camera cut. Don't add
thread CPU time to wall time or count the renderer wait phases twice.

## Record a problem during play

1. Open **Options → Diagnostics** in the game. Tap **Start recording** and
   check that **Recording** shows elapsed time. If the timer is already
   running, you're recording.
2. Return to your world. Play for a few seconds, then repeat the movement
   that triggers the stutter, such as a fast turn while flying.
3. Go back to **Options → Diagnostics** and tap **Stop and save ZIP** once.
   Wait for **Exporting report…** to finish. Kyorin writes the last samples
   before opening Android's share sheet. You can dismiss it without sending
   anything. To share later, choose **Details → Share latest diagnostic ZIP**.

To start at launch, turn on **Settings → Diagnostics → Record on Play** in
the launcher. **Recording on next Play** means the recorder is scheduled,
not running. Start the game and check the timer there. **GPU profiling** in
**Settings → Experimental** can also start a recording on launch. **Export ZIP**
in the launcher collects logs and available recordings; it doesn't start a
recording or include Benchmark results.

For extra GPU timings, use **Details → Toggle detailed GPU profiling** in
the game. This can start recording if it isn't already running. It adds
overhead and requires GPU timestamp support. Leave it off for a baseline.

From the [`c2e6684f` test APK](https://github.com/d1d2dopamine/kyorin/actions/runs/48954974788),
Kyorin stops requesting detailed GPU timings even if the recorder reaches
the 8 MiB limit or fails to write before you tap Stop. To start a new
capture, turn detailed GPU profiling on once and check that the timer runs.
This applies to a performance recording, not to the benchmark timer.

The `sunrise-performance-*.jsonl` files contain roughly one-second summaries
of frame times, CPU and GPU work, memory and available thermal readings.
For a fair comparison, repeat the same route and camera turns in the same
world with the same profiling options.

If the timer has stopped, **Details → Export logs and available recordings**
creates a fresh ZIP. It may include older recordings. In `manifest.json`,
check `performance_recording.last_attempt_this_process.sample_rows` for the
latest attempt in this game process. A positive count means the ZIP contains
samples from that attempt. After a restart, the exporter can't identify the
previous attempt this way. `perf-sessions.json` summarizes multiple
launches and may cover other profiles. It is not a timeline of this session.

## Startup and crash reports

Diagnostic ZIPs can include excerpts from game logs, crash reports, Android
exit history and retained performance recordings. Review them before sharing.

The session checkpoint records startup/menu/world-loading/in-world phases and
memory. A missing clean-exit marker indicates an interrupted process, which can
also be an Android kill or a force stop. It does not by itself prove a crash.
Fatal errors returned through the normal entry point keep that marker unset.

If the game will not start, long-press the app icon and choose **Diagnostics**
to open the Android recovery window. You can preview the latest log, export
and share a diagnostic ZIP, or retry startup without first reaching the title
screen.

The startup marker is written before loading the game library and cleared after
its first presented frame. The recovery process leaves the original session and
logs in place; it does not rotate them or start the game to export them. The
window itself does not load the native library; preview/export loads it lazily.
If that library cannot load, the window still opens and displays the error, but
native ZIP export is unavailable.

On Android 11 and newer, `ApplicationExitInfo` can distinguish native/Java crashes,
ANRs, low-memory and other exits. Availability depends on the OS. Up to eight
system traces, at most 1 MiB each, stay in private app storage. Binary native
traces contribute only a bounded crashed-thread summary to the ZIP; register and
memory dumps remain private. No replacement signal handler is installed.

The game library carries a Build ID. The release workflow can upload
`kyorin-symbols-arm64-v8a` (30 days). The per-commit test workflow uploads the
APK only. To read `libsunrise_android.so` frames in a tombstone summary, use
the symbol artifact from the build whose BuildId matches and run, with the NDK's tools:

```sh
llvm-readelf -n libsunrise_android-symbols.so        # its Build ID, to match the summary's
llvm-addr2line -f -C -e libsunrise_android-symbols.so 0x312e71c 0x30b30c4
```

The addresses are the summary's `pc` values. Release libraries have no line
tables, so this names functions, not lines.

Performance JSONL files in private `performance/` are capped at 8 MiB and 30
minutes, with three retained reports and an eight-sample writer queue. Diagnostic
ZIP payloads are capped at 4 MiB, 32 source files and 256 KiB per ordinary input;
three ZIPs are retained. Long JSONL exports retain a complete header and trailing
complete rows; the manifest identifies truncated or omitted inputs.

The exporter excludes account files, worlds and configuration and redacts known
credential/address patterns. Review the resulting archive before sharing because
arbitrary third-party log text cannot be guaranteed free of private data. CPU spans
nest, worker totals overlap and GPU timings arrive late: these numbers identify
correlations, not proof of lock contention.

Kyorin adapts the diagnostics, exit history, tombstone parser and performance
recorder from Sunrise Android.

Run `python tools/test_android_diagnostics.py` to test the production writers,
exporter, tombstone parser, frame summaries and span aggregation on the host.
Build an ARM64 APK with `python packaging/android/build_apk.py` for device tests.

## Resource installation

Android uses an exclusive kernel file lock for preparation: the Rust standard
library's file locking is unavailable on some Android toolchains. Concurrent
preparation still waits for the same folder; the lock is not skipped.

The installer checks the prepared schema, tables and auxiliary assets, including
sounds, before activating resources. It keeps the previous resource folder until
the new folder is published and restores it if publication fails. Retrying after
a failed load resets the loader generation so the finished installation can reach
the title screen.

Kyorin generates its resource tables with Java exporters on the device. The
older Android fork downloaded pre-generated engine tables instead, so their
preparation times are not directly comparable. Download concurrency alone does
not remove the exporter work. Public source trees and APKs do not contain
Minecraft jars or prepared Minecraft resources.
