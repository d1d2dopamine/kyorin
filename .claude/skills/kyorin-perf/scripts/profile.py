"""Read Kyorin's windowed captures without extracting a diagnostics archive."""
import argparse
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


def benchmark(archive):
    info = archive.getinfo("benchmark-summary.json")
    if info.file_size > 128 * 1024:
        raise ValueError("summary budget exceeded")
    doc = json.loads(archive.read(info))
    stages = doc["stages"]
    if (doc["schema"], doc["route"], len(stages)) != (1, 1, 5):
        raise ValueError("unknown benchmark route")
    commit = doc.get("source_commit") or ""
    print("benchmark route 1, commit", commit if re.fullmatch("[0-9a-f]{7,64}", commit) else "unknown")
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
    windows = {t: [] for t in (15, 30, 255, 270)}
    last = -1
    n = 0
    with archive.open(trace) as stream:
        while line := stream.readline(4097):
            n += 1
            if len(line) > 4096 or n > 100_000:
                raise ValueError("frame budget exceeded")
            frame = json.loads(line)
            t = count(frame["t_ms"])
            ms = frame["frame_ms"]
            if not last <= t < 285_000 or frame["stage"] != 1 + t // 60_000 or not math.isfinite(ms) or ms <= 0:
                raise ValueError("invalid frame")
            last = t
            for turn, times in windows.items():
                if turn * 1000 <= t < turn * 1000 + 2000:
                    times.append(ms)
    if n != sum(stage["frames"] for stage in stages):
        raise ValueError("truncated trace")
    print("after_turn_s frames p99_ms worst_ms (next 2 s)")
    for turn, times in windows.items():
        times.sort()
        print(turn, len(times), fmt(times[math.ceil(0.99 * len(times)) - 1] if times else None),
              fmt(max(times, default=None)))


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
