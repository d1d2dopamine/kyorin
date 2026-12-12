//! Host-only test root for Kyorin's recorder, renderer timing and input modules.
//! No client, window, GPU or Android runtime is linked here.
#![allow(dead_code)]

extern crate self as sunrise_client_render;

mod kyorin_input;

#[path = "../../crates/sunrise-client-render/src/gfx/benchmark_wait.rs"]
mod benchmark_wait;
#[path = "../../crates/sunrise-client-render/src/system_stats.rs"]
mod system_stats;
mod gfx {
    pub use crate::benchmark_wait::WaitPhases;
}
#[path = "../../crates/sunrise-client/src/diagnostics.rs"]
mod diagnostics;
#[path = "../../crates/sunrise-client/src/ha_launcher/launcher_pacing.rs"]
mod launcher_pacing;
#[path = "../../crates/sunrise-client/src/benchmark/mobile.rs"]
mod mobile;

// Host wiring only: a fixture seed, an isolated output directory and a
// recovery process with no live recorder. No measurement or report code lives here.
const SEED: i64 = 1234;
mod logging {
    pub use std::env::temp_dir as private_home;
    pub use std::env::temp_dir as player_dir;
}
mod crash {
    pub fn version() -> &'static str {
        "fixture"
    }
}

// Recovery-process fixture: the recorder is not running. Test the actual
// exporter with saved input, not a second implementation of ZIP selection.
mod performance {
    pub struct Attempt {
        pub path: Option<std::path::PathBuf>,
        pub failure: Option<&'static str>,
        pub state: &'static str,
    }

    pub fn attempt() -> Attempt {
        Attempt {
            path: None,
            failure: None,
            state: "none",
        }
    }
    pub fn finish_pending() {}
}

#[test]
fn report_distinguishes_the_submit_paths_before_and_after_a_stall() {
    use mobile::{Capture, Frame, RedrawTiming};
    use serde_json::Value;
    use std::time::{Duration, Instant};

    let mut capture = Capture::default();
    let mut wait = benchmark_wait::BenchmarkWait::default();
    let base = Instant::now();
    for t_ms in [
        0u32, 40, 80, 120, 160, 15000, 30000, 60000, 120000, 180000, 240000, 255000, 270000,
    ] {
        let start = base + Duration::from_millis(t_ms.into());
        let timing = RedrawTiming {
            start,
            cpu_at_redraw: None,
            updated: start,
            ticked: start,
        };
        let frame = Frame {
            t_ms,
            stage: mobile::stage(t_ms).unwrap() + 1,
            frame_ms: if (40..=160).contains(&t_ms) { 40. } else { 16. },
            cpu_ms: 2.,
            gpu_ms: None,
            battery_c: None,
            thermal_status: None,
            rss_mib: None,
            section_draw_calls: 0,
            mobs: 0,
        };
        wait.begin(true);
        if t_ms != 120 {
            wait.acquire(Duration::ZERO, Duration::ZERO, Duration::ZERO);
            wait.finish(Duration::ZERO, (t_ms != 40).then_some(Duration::ZERO));
        }
        assert!(capture.record_redraw(frame, timing, Some(0.), wait.phases()));
    }
    let path = capture
        .save("fixture", &Value::Null, &Value::Null, 285000)
        .unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let report: Value =
        serde_json::from_reader(zip.by_name("benchmark-summary.json").unwrap()).unwrap();
    let rows = report["slow_intervals"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    for (row, (before, after)) in rows.iter().zip([
        (Some(false), Some(true)),
        (Some(true), Some(false)),
        (Some(false), None),
        (None, Some(false)),
    ]) {
        let prior = &row["previous"]["renderer_wait_phases"];
        assert_eq!(prior["async_submit"].as_bool(), before);
        assert_eq!(row.get("async_submit_after").unwrap().as_bool(), after);
        if before == Some(true) {
            assert!(prior.get("present_wall_ms").unwrap().is_null());
        }
    }
    drop(zip);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn benchmark_zip_exposes_only_requested_details_and_preserves_frame_data() {
    use serde_json::Value;
    use std::time::{Duration, Instant};
    let mut baseline = None;
    for detailed in [false, true] {
        let start = Instant::now();
        let mut run = mobile::Capture::with_details(detailed);
        for t in (0..mobile::DURATION_MS).step_by(500) {
            run.record_camera(t, || (7, true));
            if t == 185_500 {
                run.scene_dispatched(185_000, 185_017, 8);
                run.scene_replies_seen(185_049);
            } else if t == 187_000 {
                run.scene_dispatched(186_000, 186_006, 2);
                run.scene_replies_seen(186_025);
            }
            if let Some(thermal) = run.detailed_thermal() {
                let at = start + Duration::from_millis(t as u64);
                thermal.observe(
                    start,
                    t,
                    (t % 1000 == 0).then_some(at),
                    None,
                    None,
                    None,
                    (t % 4000 == 0).then_some((at, Some(0), None)),
                );
            }
            assert!(run.record(mobile::Frame {
                t_ms: t,
                stage: mobile::stage(t).unwrap() + 1,
                frame_ms: 16.,
                cpu_ms: 2.,
                gpu_ms: None,
                battery_c: None,
                thermal_status: None,
                rss_mib: None,
                section_draw_calls: 0,
                mobs: 0,
            }));
        }
        let path = run
            .save("zip-coverage", &Value::Null, &Value::Null, 285_000)
            .unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        assert_eq!(zip.len(), 3);
        // BenchmarkFiles.java refuses larger summaries.
        assert!(zip.by_name("benchmark-summary.json").unwrap().size() <= 131_072);
        let report: Value =
            serde_json::from_reader(zip.by_name("benchmark-summary.json").unwrap()).unwrap();
        let frames = std::io::read_to_string(zip.by_name("frames.jsonl").unwrap()).unwrap();
        assert_eq!(frames.lines().count(), 570);
        assert!(report["overall"].get("gpu_ms").unwrap().is_null());
        assert_eq!(report["overall"]["battery_frames"], 0);
        if detailed {
            assert_eq!(baseline.as_ref(), Some(&frames));
            assert_eq!(
                report["scene_batches"],
                serde_json::json!([
                    {"scheduled_ms":185_000,"dispatch_tick_ms":185_017,"pending_uploads":8,"replies_tick_ms":185_049},
                    {"scheduled_ms":186_000,"dispatch_tick_ms":186_006,"pending_uploads":2,"replies_tick_ms":186_025}
                ])
            );
            let cuts = report["scene_transitions"].as_array().unwrap();
            assert_eq!(cuts.len(), 10);
            assert!(
                cuts.iter()
                    .all(|c| c["after_500ms"]["pending_uploads"] == 7)
            );
            let thermal = &report["thermal_timeline"];
            let samples = thermal["samples"].as_array().unwrap();
            assert_eq!(samples.len(), 285);
            assert!(
                samples
                    .iter()
                    .all(|row| row.get("battery_c").unwrap().is_null())
            );
            assert_eq!(thermal["guard_polls"].as_array().unwrap().len(), 72);
        } else {
            assert!(report.get("scene_batches").is_none());
            assert!(report.get("scene_batch_note").is_none());
            assert!(report.get("scene_transitions").is_none());
            assert!(report.get("thermal_timeline").is_none());
            baseline = Some(frames);
        }
        drop(zip);
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn manual_zip_distinguishes_summary_only_from_retained_gpu_samples() {
    use serde_json::Value;
    let home = std::env::temp_dir().join(format!("manual-zip-{}", std::process::id()));
    let dir = home.join("performance");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("perf-sessions.json"), "{}").unwrap();
    for with_samples in [false, true] {
        let name = "sunrise-performance-123456.jsonl";
        if with_samples {
            std::fs::write(
                dir.join(name),
                concat!(
                    "{\"type\":\"header\",\"schema\":1}\n",
                    "{\"type\":\"sample\",\"t_ms\":1000,\"frames\":{\"gpu\":null}}\n",
                    "{\"type\":\"sample\",\"t_ms\":2000,\"frames\":{\"gpu\":{\"avg_ms\":2}}}\n",
                    "{\"type\":\"sample\",\"t_ms\":3000"
                ),
            )
            .unwrap();
        }
        let path = diagnostics::export_from(&home, &home).unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let report: Value = serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
        let info = &report["performance_recording"];
        assert_eq!(
            info["last_attempt_this_process"]["state_at_export_start"],
            "none"
        );
        if with_samples {
            let text = std::io::read_to_string(zip.by_name(name).unwrap()).unwrap();
            assert_eq!(text.lines().count(), 3);
            assert_eq!(info["sample_rows"], 2);
            let coverage = &report["files"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["file"] == name)
                .unwrap()["recording_coverage"];
            assert_eq!(coverage["last_sample_ms"], 2000);
            assert_eq!(coverage["rows_with_measurement"]["gpu_ms"], 1);
            assert_eq!(coverage["end_row_present"], false);
        } else {
            assert_eq!(info["status"], "not_found");
            assert!(zip.by_name(name).is_err());
        }
    }
    std::fs::remove_dir_all(home).unwrap();
}
