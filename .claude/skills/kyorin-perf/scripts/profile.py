"""Read Kyorin's windowed captures without extracting a diagnostics archive."""
import argparse
from bisect import bisect_left
import json
import math
import re
import sys
import zipfile


def fmt(value):
    return f"{value:.2f}" if isinstance(value, (int, float)) and math.isfinite(value) else "-"


def count(value):
    if type(value) is not int or value < 0:
        raise ValueError("invalid counter")
    return value


# Route 1: benchmark/details.rs::CUTS, then the end of the last leg.
BOUNDARIES = (0, 15000, 30000, 45000, 60000, 120000, 180000, 240000, 255000, 270000, 285000)
WINDOW_MS = 5000
SUSTAIN_MS = 100


def cut_samples(doc, frames):
    """Use a scheduled clock only for reports that did not record camera applications."""
    if "scene_transitions" not in doc:
        for start, end in zip(BOUNDARIES, BOUNDARIES[1:]):
            yield start, end, "scheduled", start, bisect_left(frames, (start,))
        return
    cuts = {}
    for cut in doc["scene_transitions"]:
        start = count(cut["scheduled_ms"])
        if start not in BOUNDARIES[:-1] or start in cuts:
            raise ValueError("invalid scene transition")
        cuts[start] = cut
    for start, end in zip(BOUNDARIES, BOUNDARIES[1:]):
        if start not in cuts:
            yield start, end, "missing", None, None
            continue
        cut = cuts[start]
        clock = count(cut["camera_ms"])
        if not start <= clock < end:
            raise ValueError("camera outside route leg")
        # A previous redraw can have the same millisecond stamp.
        index = cut["frame_index"]
        if index is not None:
            index = count(index)
            if index >= len(frames) or frames[index][0] != count(cut["t_ms"]) or frames[index][0] < clock:
                raise ValueError("invalid camera sample")
        elif cut["t_ms"] is not None:
            raise ValueError("missing camera frame")
        yield start, end, "camera", clock, index


def terrain_return(frames, clock, end, index):
    # Ignore possible old nonzero counts before the first zero. A single
    # nonzero sample can also be followed by more zeros during loading.
    if index is None:
        return None, None, None, None, "inconclusive"
    until = min(end, clock + WINDOW_MS)
    zero = first = run = None
    previous = clock
    stop = bisect_left(frames, (until,), lo=index)
    for i in range(index, stop):
        t, _, calls = frames[i]
        if calls is None or t - previous >= SUSTAIN_MS:
            break
        previous = t
        if calls == 0:
            if zero is None:
                zero = t
            run = None
        elif zero is not None:
            if first is None:
                first = t
            if run is None:
                run = t
            if t - run >= SUSTAIN_MS:
                return zero, first - zero, first, run, "observed"
    else:
        if zero is None and until == clock + WINDOW_MS and until - previous < SUSTAIN_MS:
            return None, None, None, None, "no_zero"
    span = first - zero if first is not None else None
    return zero, span, first, None, "inconclusive"


def benchmark(archive):
    info = archive.getinfo("benchmark-summary.json")
    if info.file_size > 128 * 1024:
        raise ValueError("summary budget exceeded")
    doc = json.loads(archive.read(info))
    stages = doc["stages"]
    if (doc["schema"], doc["route"], len(stages)) != (1, 1, 5):
        raise ValueError("unknown benchmark route")
    commit = doc.get("source_commit") or ""
    dirty = str(doc.get("source_dirty")).lower()
    print("benchmark route 1, commit", commit if re.fullmatch("[0-9a-f]{7,64}", commit) else "unknown",
          "dirty", {"true": "yes", "false": "no"}.get(dirty, "unknown"))
    print("stage frames fps 1pct_low p99_ms worst_ms cpu_ms gpu_ms battery_max_c thermal_max")
    keys = "avg_fps low_1pct_fps p99_ms worst_ms cpu_ms gpu_ms battery_max_c thermal_max".split()
    for i, stage in enumerate(stages, 1):
        if stage["stage"] != i or not count(stage["frames"]):
            raise ValueError("invalid stage")
        print(i, stage["frames"], *(fmt(stage.get(key)) for key in keys))
    delta = doc["thermal_comparison"]
    print("warm minus cold (first 45 s) fps gpu_ms max_battery_c:",
          *(fmt(delta.get("warm_minus_cold_" + key)) for key in ("fps", "gpu_ms", "battery_c")))
    trace = archive.getinfo("frames.jsonl")
    if trace.file_size > 64 * 1024 * 1024:
        raise ValueError("frame budget exceeded")
    frames = []
    stage_counts = [0] * len(stages)
    last = -1
    with archive.open(trace) as stream:
        while line := stream.readline(4097):
            if len(line) > 4096 or len(frames) >= 100_000:
                raise ValueError("frame budget exceeded")
            frame = json.loads(line)
            t = count(frame["t_ms"])
            ms = frame["frame_ms"]
            if not last <= t < BOUNDARIES[-1] or frame["stage"] != 1 + t // 60_000 or not math.isfinite(ms) or ms <= 0:
                raise ValueError("invalid frame")
            last = t
            calls = frame.get("section_draw_calls")
            frames.append((t, ms, count(calls) if calls is not None else None))
            stage_counts[t // 60_000] += 1
    if stage_counts != [stage["frames"] for stage in stages]:
        raise ValueError("truncated trace")
    print("after_turn_s frames p99_ms worst_ms (next 2 s)")
    for turn in (15, 30, 255, 270):
        lo = bisect_left(frames, (turn * 1000,))
        hi = bisect_left(frames, (turn * 1000 + 2000,))
        times = sorted(ms for _, ms, _ in frames[lo:hi])
        print(turn, len(times), fmt(times[math.ceil(0.99 * len(times)) - 1] if times else None),
              fmt(max(times, default=None)))
    print(f"terrain proxy (first {WINDOW_MS // 1000} s; sustained for {SUSTAIN_MS} ms; not visible chunk counts)")
    print("scheduled_ms clock anchor_ms zero_at_ms zero_span_ms first_at_ms sustained_at_ms status")
    for start, end, source, clock, index in cut_samples(doc, frames):
        values = terrain_return(frames, clock, end, index)
        print(start, source, *("-" if x is None else x for x in (clock, *values)))
    peak = max((f for f in frames if 180000 <= f[0] < 240000), key=lambda f: f[1])
    print("stage t_ms frame_ms section_draw_calls")
    print("forest_peak", peak[0], fmt(peak[1]), peak[2] if peak[2] is not None else "-")


def summarize(path):
    with zipfile.ZipFile(path) as archive:
        if "benchmark-summary.json" in archive.namelist():
            return benchmark(archive)
        files = [f for f in archive.infolist() if re.fullmatch(r"sunrise-performance-\d+\.jsonl", f.filename)]
        if not files:
            print("No windowed capture; perf-sessions.json is cumulative, not a trace.")
            return
        if sum(f.file_size for f in files) > 64 * 1024 * 1024:
            raise ValueError("capture budget exceeded")
        for file in files:
            rows = [json.loads(line) for line in archive.read(file).splitlines() if line.strip()]
            if not rows or rows[0].get("type") != "header":
                raise ValueError("missing capture header")
            commit = rows[0].get("source_commit") or ""
            dirty = str(rows[0].get("source_dirty")).lower()
            print("commit", commit if re.fullmatch("[0-9a-f]{7,64}", commit) else "unknown",
                  "dirty", {"true": "yes", "false": "no"}.get(dirty, "unknown"))
            print("t_ms wall_ms frames fps p95_ms cpu95_ms gpu95_ms lod_calls lod_cpu_ms dropped partial")
            for row in rows:
                if row["type"] != "sample":
                    continue
                frames = row["frames"]
                lod = [t for t in row["timings"] if t["role"] == "worker" and t["stage"] == "lod_reduce"]
                print(count(row["t_ms"]), count(row["window_wall_ms"]), count(frames["frames"]),
                      fmt(frames["avg_fps"]), fmt(frames["p95_ms"]),
                      *(fmt((frames.get(k) or {}).get("p95_ms")) for k in ("cpu", "gpu")),
                      sum(count(t["calls"]) for t in lod),
                      fmt(sum(t["thread_cpu_ms"] for t in lod)) if lod and all(t.get("thread_cpu_ms") is not None for t in lod) else "-",
                      count(row["dropped_samples"]), bool(row.get("partial")))
            if rows[-1].get("type") != "end" or rows[-1].get("reason") == "size_limit":
                print("Capture incomplete or size-limited.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archives", nargs="+")
    failed = False
    for i, path in enumerate(parser.parse_args().archives, 1):
        print(f"Archive {i}")
        try:
            summarize(path)
        except (OSError, OverflowError, RuntimeError, ValueError, TypeError, KeyError, AttributeError, zipfile.BadZipFile) as error:
            print("Could not read capture:", type(error).__name__, file=sys.stderr)
            failed = True
    sys.exit(int(failed))
