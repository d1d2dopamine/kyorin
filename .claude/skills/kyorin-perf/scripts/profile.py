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


def summarize(path):
    with zipfile.ZipFile(path) as archive:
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
