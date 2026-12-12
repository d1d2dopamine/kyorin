# Android diagnostics

Use **Benchmark** to repeat a fixed workload. Use **Quick diagnostics (logs +
hardware)** to investigate a problem in your own game. These are separate ZIPs.
Neither action sends a report to anyone.

## Run Benchmark

Finish installing the game first. The launcher checks for a Microsoft account
that owns Minecraft: Java Edition. If you are playing, return to the title
screen. The test creates a temporary world with a fixed seed, not a copy of
your save.

- **Launcher:** tap **Benchmark** on the home page, or open **Settings →
  Diagnostics** and tap **Benchmark**.
- **Title screen:** open **Options → Diagnostics → Run Benchmark**.

Keep Kyorin in the foreground. The timer starts when the world is ready.
The route takes 4 minutes 45 seconds, plus loading and cleanup. Each of the
first four stages lasts a minute: flight, TNT, a crowd of mobs, then a forest.
The last 45 seconds repeat the opening flight.

Tap **Cancel** to stop. Losing focus, suspending the app or reaching Android
thermal status 4 (critical) or higher also cancels the test. A cancelled run
does not produce a report. A run missing a stage or a 15-second leg of either
control flight cannot produce a complete report.

## Read or share a result

Open **Saved benchmarks** under **Options → Diagnostics** on the title screen,
or use the **ZIP** button beside **Saved benchmarks** in launcher settings.
Select a run to **Save ZIP**, **Share ZIP** or **Delete** it. Review the device
details and graphics settings before sharing.

- `benchmark-summary.json` contains settings, stage results and the comparison
  between flights. `duration_ms` is elapsed time at the finish;
  `planned_duration_ms` is 285000.
- `frames.jsonl` contains one row per recorded frame. A missing GPU time means
  the measurement was unavailable, not that the GPU did no work.
- `latest.log` in this ZIP contains only benchmark stage times and frame counts.
  The separate diagnostic ZIP can include text from your game logs.

Compare runs on the same phone with the same frame cap, graphics settings,
power mode and similar starting battery temperature. A negative
`thermal_comparison.warm_minus_cold_fps` means the final flight ran more slowly.
It does not prove thermal throttling. Check the Android thermal status and
frame times too. Battery temperature is not CPU temperature, and the second
flight can reuse terrain that the first flight had to load.

## Record a problem during play

Open **Options → Diagnostics**. To export from the launcher instead, use
**Settings → Diagnostics → Export ZIP** for the selected instance.

- **Start / stop performance recording** records one-second summaries of frame,
  CPU and GPU durations, frame phases, slow frames and named CPU/worker stages.
  Samples include memory, thermal data when available, streaming queues, rendering
  counters and the current graphics adapter. Stop recording when you have reproduced the problem.
- **Toggle detailed GPU profiling** enables the existing renderer's pass timers.
  The report includes p50/p95/p99/max and completed sample counts from their
  rolling 15-sample window. It adds overhead and requires GPU timestamp support;
  absent timings mean unavailable data, not zero cost. Readback is asynchronous.
- **Quick diagnostics (logs + hardware)** includes bounded excerpts from
  `logs/latest.log`, `logs/previous.log` and crash reports, session checkpoints,
  Android exit history and retained performance reports. It uses the same logger
  and panic reporter as the game.
- **Share latest diagnostic ZIP** opens Android's share chooser for that ZIP only.
  It grants read access to that file, never to the app's data folder.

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
arbitrary third-party log text cannot be guaranteed free of private data. Nothing
is uploaded automatically. CPU spans nest, worker totals overlap and GPU timings
arrive late: these numbers identify correlations, not proof of lock contention.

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
