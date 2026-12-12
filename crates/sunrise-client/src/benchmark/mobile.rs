//! Local, fixed-route Kyorin benchmark. Never enters the telemetry outbox.
use serde::Serialize;
use serde_json::{Value, json};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use sunrise_client_render::gfx::WaitPhases;
use zip::{ZipWriter, write::SimpleFileOptions};

#[path = "details.rs"]
mod details;
pub use details::{detail_enabled, reload_detail_setting, set_detail_enabled};

#[path = "thermal.rs"]
mod thermal;
pub use thermal::ThermalTimeline;

static REQUESTED: AtomicBool = AtomicBool::new(false);
pub fn request() {
    REQUESTED.store(true, Ordering::Release);
}
pub fn take_request() -> bool {
    REQUESTED.swap(false, Ordering::AcqRel)
}

pub const DURATION_MS: u32 = 285_000;
pub const STAGES: [&str; 5] = ["flight", "tnt", "crowd", "forest", "warm_flight"];
pub fn stage(ms: u32) -> Option<u8> {
    (ms < DURATION_MS).then_some((ms / 60_000) as u8)
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Frame {
    pub t_ms: u32,
    pub stage: u8,
    pub frame_ms: f32,
    pub cpu_ms: f32,
    pub gpu_ms: Option<f32>,
    pub battery_c: Option<f32>,
    pub thermal_status: Option<i32>,
    pub rss_mib: Option<u64>,
    pub section_draw_calls: u64,
    pub mobs: usize,
}

/// Existing redraw checkpoints. Absolute clocks never enter the report.
#[derive(Clone, Copy)]
pub struct RedrawTiming {
    pub start: Instant,
    pub cpu_at_redraw: Option<Duration>,
    pub updated: Instant,
    pub ticked: Instant,
}

#[derive(Serialize)]
struct PreviousRedraw {
    interval_thread_cpu_ms: Option<f32>,
    update_wall_ms: f32,
    tick_wall_ms: f32,
    cpu_ms: f32,
    renderer_wait_ms: Option<f32>,
    renderer_wait_phases: Option<WaitPhases>,
}

#[derive(Serialize)]
struct SlowInterval {
    frame_index: usize,
    frame_ms: f32,
    previous: Option<PreviousRedraw>,
    async_submit_after: Option<bool>,
}

#[derive(Default)]
pub struct Capture {
    thermal: ThermalTimeline,
    scenes: Option<details::Scenes>,
    frames: Vec<Frame>,
    last_redraw: Option<(RedrawTiming, Option<f32>, Option<WaitPhases>)>,
    slow_intervals: Vec<SlowInterval>,
}

impl Capture {
    pub fn detailed_thermal(&mut self) -> Option<&mut ThermalTimeline> {
        self.details_enabled().then_some(&mut self.thermal)
    }

    /// game_client measures elapsed at redraw entry, then CPU after rendering.
    /// Pair only consecutive starts, using the same conversion as lab_sample.
    pub fn record_redraw(
        &mut self,
        frame: Frame,
        timing: RedrawTiming,
        wait_ms: Option<f32>,
        phases: Option<WaitPhases>,
    ) -> bool {
        let last = self.last_redraw;
        if !self.record(frame) {
            return false;
        }
        self.last_redraw = Some((timing, wait_ms, phases));
        if frame.frame_ms <= 1000. / 30. {
            return true;
        }
        // Keep only the worst intervals, in capture order, outside the per-frame trace.
        if self.slow_intervals.len() == 16 {
            let (index, shortest) = self
                .slow_intervals
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| a.frame_ms.total_cmp(&b.frame_ms))
                .unwrap();
            if frame.frame_ms <= shortest.frame_ms {
                return true;
            }
            self.slow_intervals.remove(index);
        }
        let frame_index = self.frames.len() - 1;
        let previous = last.and_then(|(prior, renderer_wait_ms, renderer_wait_phases)| {
            let elapsed = timing.start.checked_duration_since(prior.start)?;
            let prev = self.frames[frame_index - 1];
            (prev.stage == frame.stage && elapsed.as_secs_f32() * 1000. == frame.frame_ms)
                .then_some(PreviousRedraw {
                    interval_thread_cpu_ms: timing
                        .cpu_at_redraw
                        .zip(prior.cpu_at_redraw)
                        .and_then(|(end, start)| end.checked_sub(start))
                        .map(|d| d.as_secs_f32() * 1000.),
                    update_wall_ms: (prior.updated - prior.start).as_secs_f32() * 1000.,
                    tick_wall_ms: (prior.ticked - prior.updated).as_secs_f32() * 1000.,
                    cpu_ms: prev.cpu_ms,
                    renderer_wait_ms,
                    renderer_wait_phases,
                })
        });
        self.slow_intervals.push(SlowInterval {
            frame_index,
            frame_ms: frame.frame_ms,
            previous,
            async_submit_after: phases.map(|p| p.async_submit),
        });
        true
    }

    pub fn record(&mut self, mut frame: Frame) -> bool {
        // More than 340 fps sustained. A runaway producer must not consume unbounded RAM.
        if self.frames.len() >= 100_000
            || stage(frame.t_ms).map(|s| s + 1) != Some(frame.stage)
            || !frame.frame_ms.is_finite()
            || frame.frame_ms <= 0.0
            || self
                .frames
                .last()
                .is_some_and(|last| last.t_ms > frame.t_ms)
        {
            return false;
        }
        self.last_redraw = None;
        frame.thermal_status = frame.thermal_status.filter(|&status| status >= 0);
        if let Some(scenes) = &mut self.scenes {
            scenes.recorded(self.frames.len(), &frame);
        }
        self.frames.push(frame);
        true
    }
    pub fn recent(&self) -> &[Frame] {
        &self.frames[self.frames.len().saturating_sub(120)..]
    }

    fn summary(
        &self,
        version: &str,
        device: &Value,
        graphics: &Value,
        elapsed_ms: u64,
    ) -> io::Result<Value> {
        // The last rendered frame precedes the final clock tick. Do not invent a
        // duration from its timestamp or require a minimum FPS on slow devices.
        if elapsed_ms < u64::from(DURATION_MS) {
            return Err(io::Error::other("benchmark stopped before the finish"));
        }
        // Every matching camera leg must have data on both passes. A short
        // post-resume tail is not a thermal comparison against a complete flight.
        for start in [0, 15_000, 30_000, 240_000, 255_000, 270_000] {
            let at = self.frames.partition_point(|f| f.t_ms < start);
            if self.frames.get(at).is_none_or(|f| f.t_ms >= start + 15_000) {
                return Err(io::Error::other("missing benchmark control leg"));
            }
        }
        let mut stages = Vec::new();
        for (i, name) in STAGES.iter().enumerate() {
            let from = self.frames.partition_point(|f| f.stage < i as u8 + 1);
            let end = self.frames.partition_point(|f| f.stage <= i as u8 + 1);
            if from == end {
                return Err(io::Error::other("missing benchmark stage"));
            }
            let mut stats = metrics(&self.frames[from..end]);
            stats["stage"] = json!(i + 1);
            stats["name"] = json!(name);
            stages.push(stats);
        }
        let cold = metrics(&self.frames[..self.frames.partition_point(|f| f.t_ms < 45_000)]);
        let warm = &stages[4];
        let delta = |key: &str| -> Option<f64> { Some(warm[key].as_f64()? - cold[key].as_f64()?) };
        let comparison = json!({"cold_first_45s":cold,"warm_minus_cold_fps":delta("avg_fps"),
            "battery_delta_basis":"battery_max_c",
            "coverage_note":"Battery and thermal status frame counts include cached readings, not independent samples. Battery delta compares the two 45-second peaks, not the first and last readings of the run.",
            "warm_minus_cold_gpu_ms":delta("gpu_ms"),"warm_minus_cold_battery_c":delta("battery_max_c")});
        let mut summary = json!({"schema":1,"route":1,"version":version,"source_commit":option_env!("SUNRISE_ANDROID_BUILD_COMMIT"),
            "source_dirty":option_env!("SUNRISE_ANDROID_BUILD_DIRTY"),"device":device,"graphics":graphics,
            "seed":super::SEED,"duration_ms":elapsed_ms,"planned_duration_ms":DURATION_MS,"stages":stages,"overall":metrics(&self.frames),
            "slow_intervals":self.slow_intervals,
            "renderer_wait_note":"renderer_wait_phases splits renderer_wait_ms, not extra time. Landing includes previous submission, device polling and preparation. Queue counts separately recorded submit-thread waits. Acquire and present are wall scopes, not pure GPU times. async_submit means handed to the submit thread; its present is unmeasured (null). No isolated poll or submit duration. async_submit_after is the path of frame_index, rendered after the interval. Compare with previous.renderer_wait_phases.async_submit only when both are known. A change does not explain the stall.",
            "interval_note":"Up to 16 longest intervals above 33.33 ms. frame_index is zero-based in frames.jsonl. frame_ms ends at redraw entry; t_ms and cpu_ms are sampled after rendering. previous is the preceding same-stage redraw if matched, otherwise null. cpu_ms is wall time minus renderer_wait_ms. update_wall_ms and tick_wall_ms are wall phases within that redraw. interval_thread_cpu_ms measures redraw-thread CPU between redraw starts, including work outside those phases. It can overlap renderer waits; do not sum these fields or infer the cause of a stall.",
            "thermal_comparison":comparison,"note":"GPU timestamps can lag; null means unavailable. Temperatures are sampled, not measured per frame. Delta also reflects terrain cache and other changes. latest.log records only benchmark stage timings and frame counts."});
        if let Some(scenes) = &self.scenes {
            scenes.append(&mut summary);
        }
        if let Some(timeline) = self.thermal.report() {
            summary["thermal_timeline"] = timeline;
        }
        Ok(summary)
    }

    /// Finalization runs on a worker, with no writes to the selected world's directory.
    pub fn save(
        self,
        version: &str,
        device: &Value,
        graphics: &Value,
        elapsed_ms: u64,
    ) -> Result<PathBuf, String> {
        let home = crate::logging::private_home().join("performance/benchmarks");
        self.write(&home, version, device, graphics, elapsed_ms)
            .map_err(|e| e.to_string())
    }

    fn write(
        &self,
        dir: &Path,
        version: &str,
        device: &Value,
        graphics: &Value,
        elapsed_ms: u64,
    ) -> io::Result<PathBuf> {
        let summary = self.summary(version, device, graphics, elapsed_ms)?;
        std::fs::create_dir_all(dir)?;
        let stamp = chrono::Utc::now().format("%Y%m%d-%H%M").to_string();
        let (path, stage, file) = reserve(dir, version, &stamp)?;
        let result = (|| -> io::Result<()> {
            let mut zip = ZipWriter::new(io::BufWriter::new(file));
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("benchmark-summary.json", opts)?;
            serde_json::to_writer_pretty(&mut zip, &summary)?;
            zip.start_file("frames.jsonl", opts)?;
            for frame in &self.frames {
                serde_json::to_writer(&mut zip, frame)?;
                zip.write_all(b"\n")?;
            }
            zip.start_file("latest.log", opts)?;
            // A tail of the process log can start mid-message and contain unrelated
            // chat, player names or world paths. Only emit our own fixed event schema.
            let mut first = 0;
            for (index, name) in STAGES.iter().enumerate() {
                let end = self.frames.partition_point(|f| f.stage <= index as u8 + 1);
                writeln!(
                    zip,
                    "stage={} name={name} first_ms={} last_ms={} frames={}",
                    index + 1,
                    self.frames[first].t_ms,
                    self.frames[end - 1].t_ms,
                    end - first
                )?;
                first = end;
            }
            let mut out = zip.finish()?;
            out.flush()?;
            out.get_ref().sync_all()?;
            std::fs::rename(&stage, &path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&stage);
        }
        result.map(|_| path)
    }
}

// A clock adjustment or a stale partial file must never replace a completed report.
fn reserve(
    dir: &Path,
    version: &str,
    stamp: &str,
) -> io::Result<(PathBuf, PathBuf, std::fs::File)> {
    let mut version: String = version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || ".-_".contains(*c))
        .take(76)
        .collect();
    if version.is_empty() {
        version.push_str("unknown");
    }
    for number in 1..=99 {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!("-r{number}")
        };
        let path = dir.join(format!("benchmark_{version}{suffix}_{stamp}.zip"));
        let stage = path.with_extension("partial");
        if path.try_exists()? {
            continue;
        }
        match std::fs::File::create_new(&stage) {
            Ok(file) if !path.try_exists()? => return Ok((path, stage, file)),
            Ok(file) => {
                drop(file);
                std::fs::remove_file(stage)?;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "benchmark name unavailable",
    ))
}

/// Average FPS and 1% low for validated frame times sorted fastest first.
/// The slowest 1% is rounded up to a whole frame, even in a short HUD window.
pub fn sorted_frame_rates(times: &[f32]) -> (f64, f64) {
    if times.is_empty() {
        return (0., 0.);
    }
    let rate = |slice: &[f32]| {
        1000.0 * slice.len() as f64 / slice.iter().map(|&v| f64::from(v)).sum::<f64>()
    };
    let n = times.len();
    (rate(times), rate(&times[n - n.div_ceil(100)..]))
}

fn metrics(frames: &[Frame]) -> Value {
    if frames.is_empty() {
        return Value::Null;
    }
    let mut times: Vec<f32> = frames.iter().map(|f| f.frame_ms).collect();
    times.sort_unstable_by(f32::total_cmp);
    let n = times.len();
    let (fps, low) = sorted_frame_rates(&times);
    let avg = |get: fn(&Frame) -> Option<f32>| {
        let (count, total) = frames
            .iter()
            .filter_map(get)
            .filter(|v| v.is_finite())
            .fold((0usize, 0.0f64), |(n, v), x| (n + 1, v + f64::from(x)));
        (count > 0).then(|| total / count as f64)
    };
    let statuses = frames
        .iter()
        .filter_map(|f| f.thermal_status)
        .filter(|&status| status >= 0);
    let battery = frames
        .iter()
        .filter_map(|f| f.battery_c)
        .filter(|v| v.is_finite());
    json!({"frames":n,"avg_fps":fps,"low_1pct_fps":low,
        "p95_ms":times[(95*n).div_ceil(100)-1],"p99_ms":times[(99*n).div_ceil(100)-1],"worst_ms":times[n-1],
        "cpu_ms":avg(|f|Some(f.cpu_ms)),"gpu_ms":avg(|f|f.gpu_ms),
        "gpu_frames":frames.iter().filter(|f|f.gpu_ms.is_some()).count(),
        "battery_frames":battery.clone().count(),
        "battery_first_observed_c":battery.clone().next(),
        "battery_last_observed_c":battery.clone().next_back(),
        "battery_max_c":battery.max_by(f32::total_cmp),
        "thermal_status_frames":statuses.clone().count(),
        "thermal_max":statuses.max(),
        "rss_max_mib":frames.iter().filter_map(|f|f.rss_mib).max(),
        "section_draw_calls_avg":avg(|f|Some(f.section_draw_calls as f32)),
        "mobs_max":frames.iter().map(|f|f.mobs).max()})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    fn frame(t_ms: u32, ms: f32) -> Frame {
        Frame {
            t_ms,
            stage: stage(t_ms).unwrap() + 1,
            frame_ms: ms,
            cpu_ms: 3.,
            gpu_ms: None,
            battery_c: None,
            thermal_status: None,
            rss_mib: None,
            section_draw_calls: 0,
            mobs: 0,
        }
    }
    #[test]
    fn hud_and_report_average_the_same_slowest_frames() {
        let mut capture = Capture::default();
        assert!(capture.record(frame(0, 500.)));
        for i in 1..=118 {
            assert!(capture.record(frame(i, 10.)));
        }
        assert!(capture.record(frame(119, 20.)));
        assert!(capture.record(frame(120, 100.)));
        let frames = capture.recent();
        assert_eq!(frames.len(), 120);
        let mut times = frames.iter().map(|f| f.frame_ms).collect::<Vec<_>>();
        times.sort_unstable_by(f32::total_cmp);
        let (fps, low) = sorted_frame_rates(&times);
        assert_eq!(fps, 120_000. / 1300.);
        assert_eq!(low, 1000. / 60.);
        assert_eq!(metrics(frames)["low_1pct_fps"], low);
        assert_eq!(sorted_frame_rates(&times[20..]).1, 10.);
        assert_eq!(sorted_frame_rates(&times[19..]).1, low);
    }

    #[test]
    fn exact_boundaries_and_tail() {
        assert_eq!(
            [0, 59999, 60000, 120000, 180000, 240000, 284999, 285000].map(stage),
            [
                Some(0),
                Some(0),
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                Some(4),
                None
            ]
        );
        let mut frames = vec![frame(0, 10.); 99];
        frames.push(frame(1000, 100.));
        let m = metrics(&frames);
        assert_eq!(m["low_1pct_fps"], 10.);
        assert_eq!(m["p99_ms"], 10.);
        assert_eq!(m["worst_ms"], 100.);
        assert!(m["gpu_ms"].is_null());
        let mut cap = Capture::default();
        assert!(!cap.record(frame(0, f32::NAN)));
        assert!(
            cap.summary("v", &Value::Null, &Value::Null, 285_000)
                .is_err()
        );
    }
    #[test]
    fn completion_requires_elapsed_time_and_both_control_routes() {
        let mut capture = Capture::default();
        for t in (0..240_100).step_by(17) {
            assert!(capture.record(frame(t, 17.)));
        }
        let summary = |c: &Capture, elapsed| c.summary("v", &Value::Null, &Value::Null, elapsed);
        assert!(summary(&capture, 240_100).is_err());
        assert!(summary(&capture, 285_000).is_err());
        // A slow but complete run can have a long final frame and overshoot.
        for t in (240_100..285_000).step_by(1_200) {
            assert!(capture.record(frame(t, 1_200.)));
        }
        assert!(summary(&capture, 284_999).is_err());
        let report = summary(&capture, 285_700).unwrap();
        assert_eq!(report["duration_ms"], 285_700);
        assert_eq!(report["planned_duration_ms"], 285_000);
        assert_eq!(report["stages"][4]["worst_ms"], 1_200.);
    }

    #[test]
    fn thermal_errors_are_missing_but_zero_is_a_reading() {
        let reading = |thermal_status| Frame {
            thermal_status,
            ..frame(0, 16.)
        };
        let missing = metrics(&[reading(Some(-1)), reading(None)]);
        assert_eq!(missing["thermal_status_frames"], 0);
        assert!(missing["thermal_max"].is_null());
        let mixed = metrics(&[reading(Some(-1)), reading(Some(0)), reading(Some(3))]);
        assert_eq!(mixed["thermal_status_frames"], 2);
        assert_eq!(mixed["thermal_max"], 3);
        let mut cap = Capture::default();
        for status in [-1, 0, 3] {
            assert!(cap.record(reading(Some(status))));
        }
        assert_eq!(cap.recent()[0].thermal_status, None);
        assert_eq!(cap.recent()[1].thermal_status, Some(0));
        assert_eq!(cap.recent()[2].thermal_status, Some(3));
    }

    #[test]
    fn battery_comparison_uses_peaks_not_endpoints_or_missing_readings() {
        let mut cap = Capture::default();
        for t in (0..285_000).step_by(15_000) {
            let mut f = frame(t, 16.);
            f.battery_c = match t {
                0 => Some(31.),
                15_000 => Some(34.),
                30_000 => Some(32.),
                240_000 => Some(f32::NAN),
                255_000 => Some(36.),
                270_000 => Some(35.),
                _ => None,
            };
            f.thermal_status = (t == 0).then_some(0);
            assert!(cap.record(f));
        }
        let report = cap
            .summary("v", &Value::Null, &Value::Null, 285_000)
            .unwrap();
        let comparison = &report["thermal_comparison"];
        assert_eq!(comparison["warm_minus_cold_battery_c"], 2.);
        assert_eq!(comparison["battery_delta_basis"], "battery_max_c");
        assert_eq!(report["overall"]["battery_first_observed_c"], 31.);
        assert_eq!(report["overall"]["battery_last_observed_c"], 35.);
        assert_eq!(report["overall"]["thermal_status_frames"], 1);
        assert_eq!(report["overall"]["thermal_max"], 0);
        let warm = &report["stages"][4];
        assert_eq!(warm["battery_frames"], 2);
        assert_eq!(warm["battery_first_observed_c"], 36.);
        assert_eq!(warm["thermal_status_frames"], 0);
        assert!(warm["thermal_max"].is_null());
        let missing = &report["stages"][1];
        assert_eq!(missing["battery_frames"], 0);
        assert!(missing["battery_first_observed_c"].is_null());
        assert!(missing["battery_last_observed_c"].is_null());
    }

    #[test]
    fn unmatched_flight_tail_cannot_reverse_the_thermal_comparison() {
        let mut cap = Capture::default();
        for t in (0..285_000).step_by(15_000) {
            // The final flight repeats only the first 45 s of the 60 s opening.
            let (ms, battery) = match t {
                45_000 => (120., 40.),
                240_000.. => (20., 35.),
                _ => (16., 32.),
            };
            let mut sample = frame(t, ms);
            sample.battery_c = Some(battery);
            assert!(cap.record(sample));
        }
        let report = cap
            .summary("v", &Value::Null, &Value::Null, 285_000)
            .unwrap();
        let comparison = &report["thermal_comparison"];
        assert_eq!(report["stages"][0]["battery_max_c"], 40.);
        assert_eq!(comparison["cold_first_45s"]["battery_max_c"], 32.);
        assert_eq!(comparison["warm_minus_cold_battery_c"], 3.);
        assert_eq!(comparison["warm_minus_cold_fps"], -12.5);
    }

    #[test]
    fn detailed_thermal_report_scales_with_sampler_polls_not_frames() {
        let start = Instant::now();
        let mut plain = Capture::default();
        assert!(plain.detailed_thermal().is_none());
        let mut detailed = Capture::with_details(true);
        for ms in (0..DURATION_MS).step_by(16) {
            let at =
                |interval: u32| start + Duration::from_millis(u64::from(ms / interval * interval));
            detailed.detailed_thermal().unwrap().observe(
                start,
                ms,
                Some(at(1000)),
                Some(32.1),
                Some(55.2),
                Some(0),
                Some((at(4000), Some(0), None)),
            );
            assert!(detailed.record(frame(ms, 16.)));
            assert!(plain.record(frame(ms, 16.)));
        }
        let summary = |c: &Capture| c.summary("v", &Value::Null, &Value::Null, 285_001).unwrap();
        let mut report = summary(&detailed);
        let timeline = report
            .as_object_mut()
            .unwrap()
            .remove("thermal_timeline")
            .unwrap();
        assert_eq!(timeline["samples"].as_array().unwrap().len(), 285);
        assert_eq!(timeline["guard_polls"].as_array().unwrap().len(), 72);
        assert_eq!(timeline["truncated"], false);
        assert!(serde_json::to_vec_pretty(&timeline).unwrap().len() < 96 * 1024);
        let basic = summary(&plain);
        assert!(basic.get("thermal_timeline").is_none());
        assert_eq!(basic["thermal_comparison"], report["thermal_comparison"]);
    }

    #[test]
    fn completed_zip_has_five_stages_and_only_its_own_files() {
        let mut cap = Capture::default();
        for (t, ms) in [
            (0, 10.),
            (15000, 10.),
            (30000, 10.),
            (50000, 40.),
            (60000, 10.),
            (120000, 10.),
            (180000, 10.),
            (240000, 20.),
            (255000, 20.),
            (270000, 20.),
        ] {
            assert!(cap.record(frame(t, ms)));
        }
        let dir = std::env::temp_dir().join(format!(
            "kyorin-bench-test-{}-{}",
            std::process::id(),
            crate::diagnostics::timestamp()
        ));
        let path = cap
            .write(&dir, "0.9.1-dev.18", &Value::Null, &Value::Null, 285_001)
            .unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        assert_eq!(zip.len(), 3);
        let summary: Value =
            serde_json::from_reader(zip.by_name("benchmark-summary.json").unwrap()).unwrap();
        assert_eq!(summary["stages"].as_array().unwrap().len(), 5);
        assert_eq!(summary["thermal_comparison"]["warm_minus_cold_fps"], -50.);
        assert!(summary["thermal_comparison"]["warm_minus_cold_gpu_ms"].is_null());
        let mut lines = String::new();
        zip.by_name("frames.jsonl")
            .unwrap()
            .read_to_string(&mut lines)
            .unwrap();
        assert_eq!(lines.lines().count(), 10);
        for line in lines.lines() {
            serde_json::from_str::<Value>(line).unwrap();
        }
        let mut log = String::new();
        zip.by_name("latest.log")
            .unwrap()
            .read_to_string(&mut log)
            .unwrap();
        assert_eq!(log.lines().count(), 5);
        assert!(log.starts_with("stage=1 name=flight first_ms=0 last_ms=50000 frames=4\n"));
        assert!(
            log.ends_with("stage=5 name=warm_flight first_ms=240000 last_ms=270000 frames=3\n")
        );
        drop(zip);
        let stamp = path
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .rsplit('_')
            .next()
            .unwrap();
        let (duplicate, partial, output) = reserve(&dir, "0.9.1-dev.18", stamp).unwrap();
        assert_ne!(duplicate, path);
        assert!(
            duplicate
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .contains("-r2_")
        );
        drop(output);
        std::fs::remove_file(partial).unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn slow_pair_separates_thread_cpu_from_wall_and_uses_prior_phases() {
        let mut cap = Capture::default();
        let base = Instant::now();
        for (i, cpu) in [Some(0), Some(4), Some(42), None, Some(99), Some(1)]
            .into_iter()
            .enumerate()
        {
            let start = base + Duration::from_millis(40 * i as u64);
            let mut f = frame(i as u32 * 40, 40.);
            f.cpu_ms = 39.;
            let timing = RedrawTiming {
                start,
                cpu_at_redraw: cpu.map(Duration::from_millis),
                updated: start + Duration::from_millis(1 + i as u64),
                ticked: start + Duration::from_millis(4 + i as u64),
            };
            assert!(cap.record_redraw(f, timing, Some(1.), None));
        }
        let rows = serde_json::to_value(&cap.slow_intervals).unwrap();
        assert_eq!(rows[1]["previous"]["cpu_ms"], 39.);
        assert_eq!(rows[1]["previous"]["interval_thread_cpu_ms"], 4.);
        assert_eq!(rows[2]["previous"]["interval_thread_cpu_ms"], 38.);
        assert_eq!(rows[1]["previous"]["update_wall_ms"], 1.);
        assert_eq!(rows[2]["previous"]["update_wall_ms"], 2.);
        assert_eq!(rows[2]["previous"]["tick_wall_ms"], 3.);
        for i in 3..=5 {
            assert!(rows[i]["previous"]["interval_thread_cpu_ms"].is_null());
        }
    }

    fn timing(start: Instant) -> RedrawTiming {
        RedrawTiming {
            start,
            cpu_at_redraw: None,
            updated: start,
            ticked: start,
        }
    }

    #[test]
    fn slow_intervals_match_redraw_starts_not_sample_timestamps() {
        let mut cap = Capture::default();
        let base = Instant::now();
        for (start, end, ms, cpu, wait) in [
            (0, 40, 35., 7., 33.),
            (50, 119, 50., 19., 50.),
            (124, 129, 74., 4., 1.),
            (225, 228, 40., 2., 1.), // non-rendered redraw between samples
            (60_000, 60_002, 59_775., 1., 1.), // stage transition
        ] {
            let mut f = frame(end, ms);
            f.cpu_ms = cpu;
            assert!(cap.record_redraw(
                f,
                timing(base + Duration::from_millis(start)),
                Some(wait),
                None
            ));
        }
        let rows = serde_json::to_value(&cap.slow_intervals).unwrap();
        assert!(rows[0]["previous"].is_null());
        assert_eq!(rows[2]["frame_index"], 2);
        assert_eq!(rows[2]["previous"]["cpu_ms"], 19.);
        assert_eq!(rows[2]["previous"]["renderer_wait_ms"], 50.);
        assert!(rows[3]["previous"].is_null());
        assert!(rows[4]["previous"].is_null());
    }

    #[test]
    fn slow_interval_budget_keeps_late_stalls_in_capture_order() {
        let mut cap = Capture::default();
        let base = Instant::now();
        for i in 0..100 {
            let ms = if i == 99 { 200. } else { 40. };
            assert!(cap.record_redraw(
                frame(i * 40, ms),
                timing(base + Duration::from_millis(u64::from(i * 40))),
                None,
                None
            ));
        }
        assert_eq!(cap.slow_intervals.len(), 16);
        assert_eq!(cap.slow_intervals.last().unwrap().frame_index, 99);
        assert!(
            cap.slow_intervals
                .windows(2)
                .all(|pair| pair[0].frame_index < pair[1].frame_index)
        );
    }

    #[test]
    fn only_detailed_captures_sample_camera_transitions_and_queue_progress() {
        let mut cap = Capture::with_details(true);
        assert!(cap.details_enabled());
        let mut plain = Capture::default();
        for t in [
            0, 15_007, 30_005, 45_004, 60_000, 120_036, 180_000, 240_001, 255_020, 270_355,
        ] {
            plain.record_camera(t, || panic!("ordinary captures never query queues"));
            cap.record_camera(t, || (12, true));
            cap.record_camera(t + 1, || panic!("only sample the first camera application"));
            for c in [&mut plain, &mut cap] {
                assert!(c.record(frame(t + 3, 10.)));
            }
            cap.record_camera(t + 501, || (4, false));
            assert!(cap.record(frame(t + 505, 10.)));
        }
        let summary = |c: &Capture| c.summary("v", &Value::Null, &Value::Null, 285_001).unwrap();
        assert!(summary(&plain).get("scene_transitions").is_none());
        let full = summary(&cap);
        let rows = full["scene_transitions"].as_array().unwrap();
        assert_eq!(rows.len(), 10);
        assert_eq!(rows[5]["scheduled_ms"], 120_000);
        assert_eq!(rows[5]["camera_ms"], 120_036);
        assert_eq!(rows[5]["frame_index"], 10);
        assert_eq!(rows[5]["t_ms"], 120_039);
        assert_eq!(rows[5]["pending_uploads"], 12);
        assert_eq!(rows[5]["after_500ms"]["pending_uploads"], 4);
        assert_eq!(rows[9]["after_500ms"]["camera_ms"], 270_856);
        assert!(serde_json::to_vec_pretty(&full).unwrap().len() < 131_072);
    }

    #[test]
    fn a_missed_cut_does_not_claim_the_next_rendered_frame() {
        let mut cap = Capture::with_details(true);
        cap.record_camera(0, || (0, false));
        cap.record_camera(30_004, || (2, true));
        assert!(cap.record(frame(30_010, 10.)));
        let mut summary = Value::Null;
        cap.scenes.unwrap().append(&mut summary);
        let rows = summary["scene_transitions"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[0]["t_ms"].is_null());
        assert!(rows[0]["after_500ms"].is_null());
        assert_eq!(rows[1]["scheduled_ms"], 30_000);
        assert_eq!(rows[1]["frame_index"], 0);
    }
}
