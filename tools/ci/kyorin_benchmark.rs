//! Host-only test root for Kyorin's real recorder and renderer timing modules.
//! No client, window, GPU or Android runtime is linked here.
#![allow(dead_code)]

extern crate self as sunrise_client_render;

#[path = "../../crates/sunrise-client-render/src/gfx/benchmark_wait.rs"]
mod benchmark_wait;
#[path = "../../crates/sunrise-client-render/src/system_stats.rs"]
mod system_stats;
mod gfx {
    pub use crate::benchmark_wait::WaitPhases;
}
#[path = "../../crates/sunrise-client/src/ha_launcher/launcher_pacing.rs"]
mod launcher_pacing;
#[path = "../../crates/sunrise-client/src/benchmark/mobile.rs"]
mod mobile;
#[path = "../../crates/sunrise-client/src/recording_export.rs"]
mod recording_export;

// Host wiring only: a fixture seed, an isolated output directory and a
// timestamp for unique test paths. No measurement or report code lives here.
const SEED: i64 = 1234;
mod logging {
    pub use std::env::temp_dir as private_home;
}
mod diagnostics {
    pub fn timestamp() -> i64 {
        chrono::Utc::now().timestamp_millis()
    }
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
