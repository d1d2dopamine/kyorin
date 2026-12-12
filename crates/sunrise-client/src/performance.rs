// Copyright (c) 2026 Ludovic Marie and the Horizon contributors
// SPDX-License-Identifier: MIT
//! Opt-in local performance reports. No account, chat, world names or positions.
use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use sunrise_client::{control::FrameStats, spans};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_SECONDS: u64 = 1800;
static ACTIVE: AtomicBool = AtomicBool::new(false);
static RECORDER: Mutex<Option<Recorder>> = Mutex::new(None);

// A reserved slot preserves the final partial interval even with eight queued
// samples. The worker drains the ordinary channel before reading this one.
struct Queue {
    samples: mpsc::SyncSender<Value>,
    last: mpsc::SyncSender<Value>,
}

struct Recorder {
    start: Instant,
    interval: Instant,
    frames: FrameStats,
    slow: Vec<Value>,
    queue: Option<Queue>,
    worker: std::thread::JoinHandle<std::io::Result<()>>,
    dropped: u64,
}

// Identity is process-local. Never infer the latest attempt from a filename sort,
// a shared profile folder, or wall-clock order after a restart.
#[derive(Clone, Default)]
pub(crate) struct Attempt {
    pub(crate) path: Option<PathBuf>,
    pub(crate) failure: Option<&'static str>,
    pub(crate) state: &'static str,
}

static ATTEMPT: Mutex<Attempt> = Mutex::new(Attempt {
    path: None,
    failure: None,
    state: "none",
});

pub(crate) fn attempt() -> Attempt {
    ATTEMPT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Last attempt in this process only. Never include a path or OS error in the ZIP.
pub fn failure() -> Option<&'static str> {
    ATTEMPT.lock().unwrap_or_else(|e| e.into_inner()).failure
}

pub fn elapsed_secs() -> Option<u64> {
    if !active() {
        return None;
    }
    let recorder = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
    recorder
        .as_ref()
        .filter(|_| active())
        .map(|r| r.start.elapsed().as_secs())
}

fn failed(reason: &'static str) {
    let mut attempt = ATTEMPT.lock().unwrap_or_else(|e| e.into_inner());
    attempt.failure = Some(reason);
    attempt.state = "failed";
}

fn flush_failed(_: &std::io::Error) {
    failed("Could not flush the performance report to storage. The file may be incomplete.");
}

pub fn start(home: &Path, metadata: Value) -> sunrise_client::Result<()> {
    stop();
    *ATTEMPT.lock().unwrap_or_else(|e| e.into_inner()) = Attempt {
        state: "starting",
        ..Attempt::default()
    };
    start_inner(home, metadata).inspect_err(|_| {
        ACTIVE.store(false, Ordering::Relaxed);
        spans::record_timings(false);
        failed("Could not start recording. Check free space and access to app storage.");
    })
}

fn start_inner(home: &Path, mut metadata: Value) -> sunrise_client::Result<()> {
    // Launcher starts already carry this numeric slot. In-game starts and GPU
    // profiling use the same field; never persist the player path or name.
    if let Some(fields) = metadata.as_object_mut() {
        fields.entry("instance").or_insert_with(|| {
            json!(crate::diagnostics::recording_profile(&crate::logging::player_dir()))
        });
    }
    let dir = home.join("performance");
    std::fs::create_dir_all(&dir)?;
    let mut files = reports(home);
    while files.len() >= 3 {
        std::fs::remove_file(files.remove(0))?;
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let path = dir.join(format!("sunrise-performance-{stamp}.jsonl"));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    {
        let mut attempt = ATTEMPT.lock().unwrap_or_else(|e| e.into_inner());
        attempt.path = Some(path);
        attempt.state = "active";
    }
    let (samples, receiver) = mpsc::sync_channel::<Value>(8);
    let (last, tail) = mpsc::sync_channel::<Value>(1);
    // Publish before spawn: an immediate header failure must not be overwritten by start().
    spans::record_timings(true);
    ACTIVE.store(true, Ordering::Relaxed);
    let worker = std::thread::Builder::new()
        .name("Performance report".into())
        .spawn(move || {
            let result = write_report(
                std::io::BufWriter::new(file),
                metadata,
                receiver.into_iter().chain(tail),
            );
            match &result {
                Ok(false) => failed("Recording stopped before any samples were saved."),
                Err(_) if failure().is_none() => {
                    failed("Could not write the performance report. Check free space.")
                }
                Ok(true) => ATTEMPT.lock().unwrap_or_else(|e| e.into_inner()).state = "finished",
                _ => {}
            }
            ACTIVE.store(false, Ordering::Relaxed);
            spans::record_timings(false);
            result.map(|_| ())
        })?;
    *RECORDER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Recorder {
        start: Instant::now(),
        interval: Instant::now(),
        frames: Default::default(),
        slow: vec![],
        queue: Some(Queue { samples, last }),
        worker,
        dropped: 0,
    });
    Ok(())
}

fn write_report(
    mut file: impl Write,
    metadata: Value,
    receiver: impl IntoIterator<Item = Value>,
) -> std::io::Result<bool> {
    let header = json!({"type":"header", "schema":1, "version":crate::crash::version(),
        "source_commit":option_env!("SUNRISE_ANDROID_BUILD_COMMIT"),"source_dirty":option_env!("SUNRISE_ANDROID_BUILD_DIRTY"),"abi":std::env::consts::ARCH,
        "max_seconds":MAX_SECONDS, "metadata":metadata,
        "timing_notes":"CPU spans are nested and must not be summed. Worker totals span concurrent jobs. GPU timestamps are delayed and may be unavailable. Wall minus thread CPU includes waiting and scheduling; it is not proof of lock contention."});
    let mut bytes = write_line(&mut file, &header)?;
    file.flush().inspect_err(flush_failed)?;
    let mut samples = false;
    for row in receiver {
        let encoded = serde_json::to_vec(&row)?;
        if bytes + encoded.len() + 1 + 128 > MAX_BYTES {
            write_line(&mut file, &json!({"type":"end","reason":"size_limit"}))?;
            file.flush().inspect_err(flush_failed)?;
            return Ok(samples);
        }
        file.write_all(&encoded)?;
        file.write_all(b"\n")?;
        bytes += encoded.len() + 1;
        samples |= row["type"] == "sample";
        file.flush().inspect_err(flush_failed)?;
    }
    write_line(&mut file, &json!({"type":"end","reason":"stopped"}))?;
    file.flush().inspect_err(flush_failed)?;
    Ok(samples)
}
fn write_line(file: &mut impl Write, row: &Value) -> std::io::Result<usize> {
    let bytes = serde_json::to_vec(row)?;
    file.write_all(&bytes)?;
    file.write_all(b"\n")?;
    Ok(bytes.len() + 1)
}
pub fn gpu_profile() -> bool {
    // The writer can finish at its size limit or fail before stop() clears
    // the switch. Do not keep requesting GPU timings without a recorder.
    PROFILE_SWITCH.load(Ordering::Relaxed) && active()
}
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}
pub fn slow_frame(cpu: f32, timings: &[spans::Span]) {
    if !active() || cpu < 50.0 {
        return;
    }
    if let Some(r) = RECORDER.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
        && r.slow.len() < 16
    {
        r.slow.push(
            json!({"type":"cpu_spike", "t_ms":r.start.elapsed().as_millis(),
            "cpu_wall_ms":cpu, "stages":timings.iter().take(24).map(|s| json!({
                "stage":s.name,"wall_ms":s.ms,"thread_cpu_ms":s.cpu_ms})).collect::<Vec<_>>()}),
        );
    }
}
pub fn record(frame: f32, cpu: f32, gpu: &[f32], phases: [f32; 4]) -> Option<Value> {
    if !active() {
        return None;
    }
    let mut guard = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
    let r = guard.as_mut()?;
    if r.start.elapsed().as_secs() >= MAX_SECONDS {
        // This runs on the render thread. A later stop/export joins the writer.
        close(r);
        return None;
    }
    r.frames.record(frame);
    r.frames.record_cpu(cpu);
    r.frames.record_gpu(gpu);
    r.frames.record_phases(phases);
    if frame >= 50.0 && r.slow.len() < 16 {
        r.slow.push(
            json!({"type":"slow_frame","t_ms":r.start.elapsed().as_millis(),
            "frame_ms":frame,"cpu_ms":cpu,"gpu_ms":gpu.last(),"phases_ms":phases}),
        );
    }
    if r.interval.elapsed() < Duration::from_secs(1) {
        return None;
    }
    let row = json!({"type":"sample","t_ms":r.start.elapsed().as_millis(),
        "window_wall_ms":r.interval.elapsed().as_millis(),"frames":r.frames.summary(),
        "timings":spans::drain_timings(),"slow_events":std::mem::take(&mut r.slow),
        "dropped_samples":r.dropped});
    r.frames.reset();
    r.interval = Instant::now();
    Some(row)
}
pub fn submit(mut row: Value, context: Value) {
    row["context"] = context;
    if let Some(r) = RECORDER.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let Some(queue) = &r.queue else { return };
        match queue.samples.try_send(row) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Full(_)) => r.dropped += 1,
            Err(mpsc::TrySendError::Disconnected(_)) => {
                ACTIVE.store(false, Ordering::Relaxed);
                spans::record_timings(false);
            }
        }
    }
}
fn close(r: &mut Recorder) {
    ACTIVE.store(false, Ordering::Relaxed);
    PROFILE_SWITCH.store(false, Ordering::Relaxed);
    PROFILE_OWNS_RECORDER.store(false, Ordering::Relaxed);
    let Some(queue) = r.queue.take() else { return };
    {
        let mut attempt = ATTEMPT.lock().unwrap_or_else(|e| e.into_inner());
        if attempt.state == "active" {
            attempt.state = "finalizing";
        }
    }
    if !r.frames.frame_millis().is_empty() {
        let _ = queue.last.try_send(json!({"type":"sample","partial":true,
            "t_ms":r.start.elapsed().as_millis(),"window_wall_ms":r.interval.elapsed().as_millis(),
            "frames":r.frames.summary(),"timings":spans::drain_timings(),
            "slow_events":std::mem::take(&mut r.slow),"dropped_samples":r.dropped}));
    }
    spans::record_timings(false);
}

fn join(r: Recorder) {
    if !matches!(r.worker.join(), Ok(Ok(()))) {
        if failure().is_none() {
            failed("Performance recording ended unexpectedly. The file may be incomplete.");
        }
        log::warn!("Performance report writer failed");
    }
}

/// A time-limited run may still be flushing. Never stop a live recording here.
pub(crate) fn finish_pending() {
    let mut slot = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = slot.take_if(|r| r.queue.is_none()) {
        join(r);
    }
}

pub fn stop() {
    if let Some(mut r) = RECORDER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        close(&mut r);
        join(r);
    } else {
        ACTIVE.store(false, Ordering::Relaxed);
        PROFILE_SWITCH.store(false, Ordering::Relaxed);
        PROFILE_OWNS_RECORDER.store(false, Ordering::Relaxed);
        spans::record_timings(false);
    }
}
fn reports(home: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(home.join("performance"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().is_some_and(|n| {
                n.to_string_lossy().starts_with("sunrise-performance-")
                    && p.extension().is_some_and(|e| e == "jsonl")
            })
        })
        .collect();
    files.sort();
    files
}
pub fn export(home: &Path) -> std::result::Result<(), String> {
    stop();
    if let Some(reason) = failure() {
        return Err(reason.into());
    }
    reports(home)
        .pop()
        .ok_or("No performance report. Enable recording, then launch and play first.")?;
    if crate::platform::open_folder(&home.join("performance")) == Some(true) {
        Ok(())
    } else {
        Err("Could not open performance reports".into())
    }
}

static PROFILE_SWITCH: AtomicBool = AtomicBool::new(false);
static PROFILE_OWNS_RECORDER: AtomicBool = AtomicBool::new(false);
pub fn configure_gpu_profile(on: bool, home: &Path) {
    let old = PROFILE_SWITCH.swap(on, Ordering::Relaxed);
    // A previous request may outlive its writer. Allow one tap to restart.
    if on && !active() {
        match start(
            home,
            json!({"purpose":"detailed_gpu_profile","quantiles":"rolling 15 completed GPU samples per stage; delayed readback","limits":"No GPU clocks or vendor hardware counters; correlation is not proof of cause."}),
        ) {
            Ok(()) => {
                PROFILE_SWITCH.store(true, Ordering::Relaxed);
                PROFILE_OWNS_RECORDER.store(true, Ordering::Relaxed);
            }
            Err(error) => log::warn!("Cannot start GPU profile: {error}"),
        }
    } else if !on && old && PROFILE_OWNS_RECORDER.swap(false, Ordering::Relaxed) {
        stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_stages_spikes_retention_and_size_limit() {
        let home = std::env::temp_dir().join(format!(
            "sunrise-perf-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        assert!(record(16.0, 5.0, &[], [0.0; 4]).is_none());
        assert!(export(&home).is_err());
        for _ in 0..4 {
            start(&home, json!({"renderer":"test"})).unwrap();
            spans::job("mesh_section", || {
                std::thread::sleep(Duration::from_millis(3))
            });
            slow_frame(
                80.0,
                &[spans::Span {
                    name: "tick_blocks",
                    ms: 70.0,
                    cpu_ms: Some(65.0),
                    depth: 0,
                }],
            );
            RECORDER.lock().unwrap().as_mut().unwrap().interval =
                Instant::now() - Duration::from_secs(2);
            let sample = record(60.0, 12.0, &[40.0], [2.0, 3.0, 4.0, 3.0]).unwrap();
            submit(sample, json!({"pending_uploads":4}));
            stop();
        }
        let files = reports(&home);
        assert_eq!(files.len(), 3);
        let text = std::fs::read_to_string(files.last().unwrap()).unwrap();
        let rows: Vec<Value> = text
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(rows[0]["schema"], 1);
        let sample = &rows[1];
        assert_eq!(sample["frames"]["gpu"]["avg_ms"], 40.0);
        assert_eq!(sample["context"]["pending_uploads"], 4);
        let events = sample["slow_events"].as_array().unwrap();
        assert!(events.iter().any(|e| e["frame_ms"] == 60.0));
        assert!(
            events
                .iter()
                .any(|e| e["stages"][0]["stage"] == "tick_blocks")
        );
        assert!(
            sample["timings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["stage"] == "mesh_section" && v["wall_ms"].as_f64().unwrap() >= 2.0)
        );
        assert_eq!(rows.last().unwrap()["type"], "end");
        configure_gpu_profile(true, &home);
        assert!(gpu_profile());
        submit(
            json!({"type":"test"}),
            json!({"padding":"x".repeat(MAX_BYTES)}),
        );
        // Join without stop(): the writer reaches the limit on its own.
        let mut full = RECORDER.lock().unwrap().take().unwrap();
        drop(full.queue.take());
        join(full);
        assert!(!active());
        assert!(!gpu_profile());
        let last = reports(&home).pop().unwrap();
        assert!(std::fs::metadata(&last).unwrap().len() < MAX_BYTES as u64);
        assert!(
            std::fs::read_to_string(last)
                .unwrap()
                .contains("size_limit")
        );
        configure_gpu_profile(true, &home);
        assert!(active() && gpu_profile());
        stop();
        start(&home, json!({})).unwrap();
        assert!(record(16.0, 4.0, &[], [0.0; 4]).is_none());
        RECORDER.lock().unwrap().as_mut().unwrap().start =
            Instant::now() - Duration::from_secs(MAX_SECONDS + 1);
        assert!(record(16.0, 4.0, &[], [0.0; 4]).is_none());
        assert!(!active());
        // The render path closes both senders but leaves joining to export.
        assert!(RECORDER.lock().unwrap().as_ref().unwrap().queue.is_none());
        let path = crate::diagnostics::export_from(&home, &home).unwrap();
        assert!(RECORDER.lock().unwrap().is_none());
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let report: Value =
            serde_json::from_reader(archive.by_name("manifest.json").unwrap()).unwrap();
        let latest = &report["performance_recording"]["last_attempt_this_process"];
        assert_eq!(latest["state_at_export_start"], "finished");
        assert_eq!(latest["sample_rows"], 1);
        drop(archive);
        // GPU profiling joins the existing writer, and disabling it must not
        // stop an independently requested CPU/performance report.
        start(&home, json!({"purpose":"combined"})).unwrap();
        configure_gpu_profile(true, &home);
        assert!(active());
        assert!(!PROFILE_OWNS_RECORDER.load(Ordering::Relaxed));
        configure_gpu_profile(false, &home);
        assert!(active());
        stop();
        configure_gpu_profile(true, &home);
        assert!(active());
        assert!(PROFILE_OWNS_RECORDER.load(Ordering::Relaxed));
        configure_gpu_profile(false, &home);
        assert!(!active());
        configure_gpu_profile(true, &home);
        start(&home, json!({"purpose":"replace_gpu_only"})).unwrap();
        configure_gpu_profile(true, &home);
        configure_gpu_profile(false, &home);
        assert!(active());
        stop();
        // Returning to the launcher resets the switch for the next Play.
        configure_gpu_profile(true, &home);
        assert!(active());
        stop();
        // Keep these checks in the same test: the recorder is process-wide.
        assert!(failure().unwrap().contains("before any samples"));
        assert!(elapsed_secs().is_none());
        assert!(export(&home).is_err());
        let blocked = home.join("not-a-directory");
        std::fs::write(&blocked, b"").unwrap();
        assert!(start(&blocked, json!({})).is_err());
        assert!(failure().unwrap().contains("start"));
        assert!(!active());
        assert!(export(&home).is_err()); // previously retained files cannot mask a failed start

        struct NoFlush;
        impl Write for NoFlush {
            fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
                Ok(data.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::Error::other("private file path"))
            }
        }
        let (_, receiver) = mpsc::sync_channel(1);
        assert!(write_report(NoFlush, json!({}), receiver).is_err());
        let reason = failure().unwrap();
        assert!(reason.contains("flush") && !reason.contains("private file path"));

        start(&home, json!({})).unwrap();
        assert!(failure().is_none());
        assert!(elapsed_secs().is_some());
        record(17., 4., &[], [0.; 4]);
        stop();
        assert!(failure().is_none());
        let zip_path = crate::diagnostics::export_from(&home, &home).unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(zip_path).unwrap()).unwrap();
        let manifest: Value =
            serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
        assert!(manifest["performance_recording"]["last_failure_this_process"].is_null());
        let last = reports(&home).pop().unwrap();
        let name = last.file_name().unwrap().to_str().unwrap();
        let text = std::io::read_to_string(zip.by_name(name).unwrap()).unwrap();
        let rows: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(rows[1]["type"], "sample");
        assert_eq!(rows[1]["partial"], true);
        assert_eq!(rows[2]["reason"], "stopped");
        drop(zip);
        let current = &manifest["performance_recording"]["last_attempt_this_process"];
        assert_eq!(current["state_at_export_start"], "finished");
        assert_eq!(current["sample_rows"], 1);

        // A profile change does not clear the shared directory. Earlier slots
        // must not contribute frames to the new profile's report.
        let profile = home.join("profiles/profile-2");
        let snapshot = || {
            let path = crate::diagnostics::export_from(&home, &profile).unwrap();
            let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
            let manifest: Value =
                serde_json::from_reader(archive.by_name("manifest.json").unwrap()).unwrap();
            manifest["performance_recording"].clone()
        };
        start(&home, json!({"instance": 2})).unwrap();
        let recording = snapshot();
        assert_eq!(recording["sample_rows"], 0);
        assert_eq!(
            recording["last_attempt_this_process"]["state_at_export_start"],
            "active"
        );
        // A live writer can still be flushing its header. Such a file is
        // unverified until the slot can be read and must be omitted.
        if recording["last_attempt_this_process"]["file_included"] == true {
            assert_eq!(recording["last_attempt_this_process"]["sample_rows"], 0);
        } else {
            assert!(recording["last_attempt_this_process"]["sample_rows"].is_null());
        }
        stop();
        assert!(start(&blocked, json!({})).is_err());
        let recording = snapshot();
        assert_eq!(
            recording["last_attempt_this_process"]["state_at_export_start"],
            "failed"
        );
        assert!(recording["last_attempt_this_process"]["sample_rows"].is_null());
        std::fs::remove_dir_all(home).unwrap();
    }
}
