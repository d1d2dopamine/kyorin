"""Route 1 ZIPs: a smooth frame interval need not mean terrain was drawn."""
import io
import json
import runpy
import unittest
import zipfile
from contextlib import redirect_stdout
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
profile = runpy.run_path(ROOT / ".claude/skills/kyorin-perf/scripts/profile.py")


def report(samples, **summary):
    # Other stages have only one sample: never infer recovery across legs.
    rows = []
    for t, calls in sorted([(0, 0), (120000, 1), (185150, 223), (240000, 1)] + samples):
        row = dict(t_ms=t, stage=1 + t // 60000, frame_ms=43 if t == 185150 else 16)
        if calls is not None:
            row["section_draw_calls"] = calls
        rows.append(row)
    stages = [dict(stage=i, frames=sum(r["stage"] == i for r in rows)) for i in range(1, 6)]
    doc = dict(schema=1, route=1, stages=stages, thermal_comparison={}, **summary)
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w") as archive:
        archive.writestr("benchmark-summary.json", json.dumps(doc))
        archive.writestr("frames.jsonl", "".join(json.dumps(r) + "\n" for r in rows))
    with zipfile.ZipFile(buf) as archive, redirect_stdout(io.StringIO()) as out:
        profile["benchmark"](archive)
    return out.getvalue().splitlines()


class TerrainTiming(unittest.TestCase):
    def test_smooth_frames_hide_long_gap_and_one_early_flash(self):
        samples = [(60000, 12)] + [(t, 0) for t in range(60020, 62620, 20)]
        samples += [(62620, 1), (62640, 0)] + [(t, 2) for t in range(62660, 62780, 20)]
        output = report(samples)
        self.assertIn("60000 scheduled 60000 60020 2600 62620 62660 observed", output)
        self.assertIn("forest_peak 185150 43.00 223", output)
        self.assertIn("0 scheduled 0 0 - - - inconclusive", output)

    def test_delayed_camera_and_post_render_index_skip_old_samples(self):
        samples = [(60000, 0), (60030, 0), (60030, 7), (60055, 0)]
        samples += [(t, 5) for t in range(60080, 60200, 20)]
        cut = dict(scheduled_ms=60000, camera_ms=60030, frame_index=3, t_ms=60030)
        output = report(samples, scene_transitions=[cut])
        self.assertIn("60000 camera 60030 60055 25 60080 60080 observed", output)
        self.assertIn("45000 missing - - - - - inconclusive", output)

    def test_gap_missing_counter_and_short_trace_do_not_confirm_a_return(self):
        for end in [[(60120, 1)], [(60050, None), (60080, 1), (60120, 1)], [(60090, 1)]]:
            with self.subTest(end=end):
                output = report([(60000, 0), (60020, 1)] + end)
                self.assertIn("60000 scheduled 60000 60000 20 60020 - inconclusive", output)

    def test_no_zero_requires_coverage(self):
        output = report([(t, 5) for t in range(60000, 65000, 20)])
        self.assertIn("60000 scheduled 60000 - - - - no_zero", output)
        self.assertIn("120000 scheduled 120000 - - - - inconclusive", output)

    def test_unmatched_cut_or_late_missing_counter_is_not_no_zero(self):
        cut = dict(scheduled_ms=60000, camera_ms=60030, frame_index=None, t_ms=None)
        samples = [(t, 5) for t in range(60000, 64980, 20)]
        self.assertIn("60000 camera 60030 - - - - inconclusive", report(samples, scene_transitions=[cut]))
        output = report(samples + [(64980, None)])
        self.assertIn("60000 scheduled 60000 - - - - inconclusive", output)

    def test_counter_does_not_cross_a_leg_boundary_or_outlive_the_window(self):
        late = dict(scheduled_ms=60000, camera_ms=119950, frame_index=1, t_ms=119950)
        samples = [(119950, 0), (119970, 1), (120030, 1), (120070, 1)]
        output = report(samples, scene_transitions=[late])
        self.assertIn("60000 camera 119950 119950 20 119970 - inconclusive", output)
        samples = [(t, 0) for t in range(60000, 65000, 20)]
        output = report(samples + [(t, 1) for t in range(65000, 65200, 20)])
        self.assertIn("60000 scheduled 60000 60000 - - - inconclusive", output)

    def test_invalid_cut_and_counter_are_rejected(self):
        for bad in [dict(scheduled_ms=60000, camera_ms=120000),
                    dict(scheduled_ms=60000, camera_ms=60000, frame_index=1, t_ms=60001)]:
            with self.subTest(cut=bad), self.assertRaises(ValueError):
                report([(60000, 0)], scene_transitions=[bad])
        for bad in [False, -1, 1.5]:
            with self.subTest(calls=bad), self.assertRaises(ValueError):
                report([(60000, bad)])


if __name__ == "__main__":
    unittest.main()
