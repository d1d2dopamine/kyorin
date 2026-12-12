// Copyright (c) 2026 Ludovic Marie and the Horizon contributors
// SPDX-License-Identifier: MIT
//! Bounded local diagnostics, independent of opt-in frame profiling.
//! No signal handlers: Android owns native tombstones and low-memory exits.
#[cfg(target_os = "android")]
mod exit_reports;
#[path = "native_tombstone.rs"]
pub(crate) mod native_tombstone;
#[path = "recording_export.rs"]
mod recording_export;
#[cfg(target_os = "android")]
pub fn collect_exits(home: &Path) {
    exit_reports::collect(home);
}
#[cfg(target_os = "android")]
pub fn recovery_exits(
    home: &Path,
    env: &mut jni::JNIEnv<'_>,
    activity: &jni::objects::JObject<'_>,
) -> Result<(), String> {
    exit_reports::collect_now(home, env, activity)
}
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, mpsc},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const LOG_LIMIT: u64 = 512 * 1024;
const FILE_LIMIT: u64 = 256 * 1024;
const BUNDLE_LIMIT: usize = 4 * 1024 * 1024;
static STATE: Mutex<Option<State>> = Mutex::new(None);
struct State {
    sender: mpsc::SyncSender<Event>,
    session: Value,
    heartbeat: Instant,
}
enum Event {
    Session(Value),
    Flush(mpsc::SyncSender<()>),
}
pub fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn reason_name(reason: i32) -> &'static str {
    match reason {
        1 => "exit_self",
        2 => "signaled",
        3 => "low_memory",
        4 => "java_crash",
        5 => "native_crash",
        6 => "anr",
        7 => "initialization_failure",
        8 => "permission_change",
        9 => "excessive_resource_usage",
        10 => "user_requested",
        11 => "user_stopped",
        12 => "dependency_died",
        13 => "other",
        14 => "freezer",
        15 => "package_state_change",
        16 => "package_updated",
        _ => "unknown",
    }
}
pub fn tail(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(limit)))?;
    let mut out = Vec::new();
    file.take(limit).read_to_end(&mut out)?;
    Ok(out)
}
fn atomic_json(path: &Path, value: &Value) -> io::Result<()> {
    let temp = path.with_extension(format!("partial-{}", std::process::id()));
    fs::write(&temp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(temp, path)
}
pub fn initialize(home: &Path, device: Value) -> io::Result<()> {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if state.is_some() {
        return Ok(());
    }
    let dir = home.join("performance");
    fs::create_dir_all(&dir)?;
    if let Ok(data) = tail(&dir.join("current-session.json"), LOG_LIMIT) {
        fs::write(dir.join("previous-session.json"), data)?;
    }
    let session = json!({"schema":1,"pid":std::process::id(),"start_ms":timestamp(),
        "version":crate::crash::version(),"source_commit":option_env!("SUNRISE_ANDROID_BUILD_COMMIT"),
        "source_dirty":option_env!("SUNRISE_ANDROID_BUILD_DIRTY"),"abi":std::env::consts::ARCH,
        "phase":"native_start","clean_exit":false,"device":device});
    atomic_json(&dir.join("current-session.json"), &session)?;
    let (sender, receiver) = mpsc::sync_channel(128);
    std::thread::Builder::new()
        .name("Local diagnostics".into())
        .spawn(move || {
            for event in receiver {
                match event {
                    Event::Session(mut value) => {
                        value["memory"] = memory();
                        let _ = atomic_json(&dir.join("current-session.json"), &value);
                    }
                    Event::Flush(done) => {
                        let _ = done.send(());
                    }
                }
            }
        })?;
    *state = Some(State {
        sender,
        session,
        heartbeat: Instant::now(),
    });
    Ok(())
}
fn memory() -> Value {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let mut values = serde_json::Map::new();
    for line in status.lines() {
        if let Some((key, value)) = line.split_once(':')
            && matches!(key, "VmRSS" | "VmHWM" | "VmSize" | "VmPeak" | "Threads")
        {
            values.insert(key.into(), value.trim().into());
        }
    }
    json!(values)
}
/// Frame-safe heartbeat: a busy diagnostic state skips this update rather than
/// making rendering wait. Memory collection and disk writes happen off-thread.
pub fn heartbeat(phase: &str, context: impl FnOnce() -> Value) {
    let mut guard = match STATE.try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::WouldBlock) => return,
        Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
    };
    if let Some(state) = guard.as_mut() {
        if state.session["phase"] == phase && state.heartbeat.elapsed() < Duration::from_secs(5) {
            return;
        }
        state.heartbeat = Instant::now();
        state.session["phase"] = phase.into();
        state.session["updated_ms"] = timestamp().into();
        state.session["context"] = context();
        let _ = state.sender.try_send(Event::Session(state.session.clone()));
    }
}
/// Persist a critical startup boundary before entering a driver or resource load.
/// Used outside the per-frame path; flush has a bounded wait.
pub fn checkpoint(phase: &str, context: impl FnOnce() -> Value) {
    heartbeat(phase, context);
    flush();
}
pub fn record_error(error: &str) {
    if let Some(state) = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        state.session["last_handled_error"] =
            redact(&error.chars().take(4096).collect::<String>()).into();
        state.session["error_ms"] = timestamp().into();
        let _ = state.sender.try_send(Event::Session(state.session.clone()));
    }
}
pub fn fatal_error(error: &str) {
    record_error(error);
    if let Some(state) = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        state.session["fatal_error"] = true.into();
    }
}
pub fn finish() {
    if let Some(state) = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        state.session["clean_exit"] = state.session["fatal_error"].is_null().into();
        state.session["updated_ms"] = timestamp().into();
        let _ = state.sender.try_send(Event::Session(state.session.clone()));
    }
    flush();
}
/// Logger flush must not make startup/rendering wait for the diagnostic disk worker.
pub fn request_flush() {
    let (tx, _rx) = mpsc::sync_channel(1);
    let guard = match STATE.try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::WouldBlock) => return,
        Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
    };
    if let Some(state) = guard.as_ref() {
        let _ = state.sender.try_send(Event::Flush(tx));
    }
}
pub fn flush() {
    let (tx, rx) = mpsc::sync_channel(1);
    if let Some(state) = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = state.sender.try_send(Event::Flush(tx));
    }
    let _ = rx.recv_timeout(Duration::from_millis(500));
}
pub fn previous_unclean(home: &Path) -> bool {
    fs::read(home.join("performance/previous-session.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .is_some_and(|v| v["clean_exit"] != true)
}
pub fn summary(home: &Path) -> String {
    let previous = fs::read(home.join("performance/previous-session.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    match previous {
        Some(v) if v["clean_exit"] != true => format!("No completion record for the previous session; last phase: {}. Android may stop background apps without a completion record. This alone does not indicate a crash.", v["phase"].as_str().unwrap_or("unknown")),
        _ => "Export one diagnostic ZIP to send with your report. It includes local logs, Android exit history and retained performance recordings. Review before sharing.".into(),
    }
}
/// Best-effort redaction, not a promise that arbitrary third-party text is public.
pub fn redact(text: &str) -> String {
    static PRIVATE: OnceLock<regex::Regex> = OnceLock::new();
    static ADDRESS: OnceLock<regex::Regex> = OnceLock::new();
    static DOMAIN: OnceLock<regex::Regex> = OnceLock::new();
    let private = PRIVATE.get_or_init(|| regex::Regex::new(r"(?i)access.?token|refresh.?token|authorization|bearer |password|client.?secret|xbl3\.0|chat message|connecting to|joining server|player name|username").unwrap());
    let address = ADDRESS.get_or_init(|| regex::Regex::new(r#"(?i)https?://[^\s\"<>]+|\b(?:[0-9]{1,3}\.){3}[0-9]{1,3}(?::[0-9]+)?|/data/(?:user|user_de)/[^\s\"<>]+|/storage/emulated/[^\s\"<>]+|[a-z]:\\Users\\[^\\\s]+"#).unwrap());
    let domain = DOMAIN.get_or_init(|| {
        regex::Regex::new(r"(?i)\b(?:[a-z0-9_-]+\.)+[a-z]{2,}\b|\[[a-f0-9:]+\](?::[0-9]+)?")
            .unwrap()
    });
    text.lines()
        .map(|line| {
            if private.is_match(line) {
                "[private log line removed]".into()
            } else {
                let line = address.replace_all(line, "[redacted]");
                domain
                    .replace_all(&line, |caps: &regex::Captures<'_>| {
                        let name = &caps[0];
                        // Bracketed log timestamps are not IPv6 addresses.
                        if let Some(rest) = name.strip_prefix('[')
                            && let Some((candidate, _)) = rest.split_once(']')
                            && candidate.parse::<std::net::Ipv6Addr>().is_err()
                        {
                            return name.to_owned();
                        }
                        let extension = name.rsplit('.').next().unwrap_or_default();
                        if matches!(
                            extension,
                            "rs" | "so"
                                | "dll"
                                | "wgsl"
                                | "json"
                                | "jsonl"
                                | "txt"
                                | "java"
                                | "kt"
                                | "toml"
                                | "trace"
                                | "log"
                                | "zip"
                                | "apk"
                                | "png"
                                | "jpg"
                                | "jpeg"
                                | "webp"
                                | "md"
                                | "ogg"
                                | "wav"
                                | "jem"
                                | "jpm"
                                | "properties"
                                | "mcmeta"
                                | "tx"
                                | "ty"
                                | "tz"
                                | "rx"
                                | "ry"
                                | "rz"
                                | "sx"
                                | "sy"
                                | "sz"
                        ) {
                            name.to_owned()
                        } else {
                            "[address removed]".into()
                        }
                    })
                    .into_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
/// Mirrors Config::profile_home. No path or user-provided name leaves the process.
pub(crate) fn recording_profile(player: &Path) -> u32 {
    if player.parent().and_then(Path::file_name).is_some_and(|s| s == "profiles") {
        return player.file_name().and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix("profile-"))
            .and_then(|s| s.parse().ok()).unwrap_or_default();
    }
    0
}

fn recording(name: &str) -> bool {
    name.starts_with("sunrise-performance-") && name.ends_with(".jsonl")
}

/// Describe only the files and complete samples in this export, not the
/// recorder's state or whether any recording belongs to the current session.
fn recording_info(found: usize, included: usize, samples: usize) -> Value {
    let status = match (found, included, samples) {
        (0, _, _) => "not_found",
        (_, 0, _) => "omitted",
        (_, _, 0) => "no_samples",
        _ => "samples_included",
    };
    json!({
        "status": status, "files_found": found, "files_included": included,
        "sample_rows": samples,
        "note": "perf-sessions.json is a summary, not a timeline. Totals cover all retained files in this ZIP. Only a file marked last_attempt_this_process matches the exporting process. After a restart or in a recovery process, no current recording is inferred."
    })
}

/// Explicit user action only. No accounts/configuration/worlds, no uploads.
pub fn export(home: &Path) -> Result<PathBuf, String> {
    export_from(home, &crate::logging::player_dir())
}
pub fn export_from(home: &Path, player: &Path) -> Result<PathBuf, String> {
    crate::performance::finish_pending();
    flush();
    let dir = home.join("performance");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("kyorin-diagnostics-{}.zip", timestamp()));
    let stage = path.with_extension("partial");
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let attempt = crate::performance::attempt();
        let mut attempt_rows = None;
        let slot = recording_profile(player);
        let allow_unscoped = slot == 0 && !player.join("profiles").exists();
        let mut files = Vec::new();
        for folder in [&dir, &player.join("crash-reports"), &player.join("logs")] {
            if let Ok(entries) = fs::read_dir(folder) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if entry.file_type()?.is_file()
                        && !entry.file_type()?.is_symlink()
                        && (name.ends_with(".log")
                            || name.ends_with(".trace")
                            || (folder == &dir && (recording(&name) || name == "perf-sessions.json"))
                            || name.starts_with("crash-")
                            || matches!(
                                name.as_str(),
                                "android-exits.json"
                                    | "current-session.json"
                                    | "previous-session.json"
                                    | "last-rust-panic.txt"
                                    | "previous-error.txt"
                            ))
                    {
                        files.push((entry.path(), name));
                    }
                }
            }
        }
        let launcher_logs = home.join("launcher/logs");
        for name in ["latest.log", "previous.log"] {
            let file = launcher_logs.join(name);
            if fs::symlink_metadata(&file).is_ok_and(|meta| meta.is_file()) {
                files.push((file, format!("launcher-{name}")));
            }
        }
        files.sort_by_key(|(_, name)| {
            let priority = match name.as_str() {
                "current-session.json"
                | "previous-session.json"
                | "android-exits.json"
                | "perf-sessions.json" => 0,
                "latest.log"
                | "previous.log"
                | "previous-run.log"
                | "previous-error.txt"
                | "launcher-latest.log"
                | "launcher-previous.log" => 1,
                n if n.starts_with("sunrise-performance-") => 2,
                _ => 3,
            };
            (priority, std::cmp::Reverse(name.clone()))
        });
        let mut archive = zip::ZipWriter::new(File::create(&stage)?);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut included = Vec::new();
        let mut omitted = Vec::new();
        let mut details = Vec::new();
        let mut total = 0;
        files.dedup_by(|a, b| a.1 == b.1);
        let recordings = files.iter().filter(|(_, name)| recording(name)).count();
        let mut samples = 0;
        if files.len() > 32 {
            omitted.push(json!({"count":files.len()-32,"reason":"file count limit"}));
        }
        for (file, mut name) in files.into_iter().take(32) {
            let metadata = file.metadata()?;
            let source_size = metadata.len();
            let modified_ms = metadata
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis());
            let mut data = if name.ends_with(".trace") {
                let mut data = Vec::new();
                File::open(&file)?
                    .take(1024 * 1024)
                    .read_to_end(&mut data)?;
                data
            } else if name.ends_with(".jsonl") && source_size > FILE_LIMIT {
                // Keep a complete header and complete trailing rows, so the
                // bounded export remains valid JSONL after a long recording.
                let mut header = Vec::new();
                File::open(&file)?
                    .take(16 * 1024)
                    .read_to_end(&mut header)?;
                header.truncate(header.iter().position(|b| *b == b'\n').map_or(0, |i| i + 1));
                let data = tail(&file, FILE_LIMIT - header.len() as u64)?;
                if let Some(at) = data.iter().position(|b| *b == b'\n') {
                    header.extend_from_slice(&data[at + 1..]);
                }
                header
            } else {
                tail(&file, FILE_LIMIT)?
            };
            // A live writer may be partway through its last row. Never export
            // that incomplete JSON record as if it were a completed sample.
            if name.ends_with(".jsonl") && data.last() != Some(&b'\n') {
                data.truncate(data.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1));
            }
            let mut scope = if file.parent() == Some(dir.as_path()) {
                if name == "perf-sessions.json" { "app_setup_history" } else { "app_private" }
            } else if file.parent() == Some(launcher_logs.as_path()) {
                "launcher"
            } else {
                "selected_profile"
            };
            if recording(&name) {
                let header = data.split(|b| *b == b'\n').next().unwrap_or_default();
                let source = serde_json::from_slice::<Value>(header).ok()
                    .filter(|v| v["type"] == "header")
                    .and_then(|v| v["metadata"]["instance"].as_u64());
                scope = if source.is_some() { "selected_profile" } else { "legacy_unscoped" };
                if !source.map_or(allow_unscoped, |id| id == u64::from(slot)) {
                    omitted.push(json!({"reason":"Recording belongs to another profile or has no verifiable profile. Original retained privately."}));
                    continue;
                }
            }
            let binary_trace = name.ends_with(".trace")
                && (std::str::from_utf8(&data).is_err()
                    || data.iter().any(|b| *b < 32 && !matches!(b, 9 | 10 | 13)));
            let text = if binary_trace {
                omitted.push(json!({"file":name,"reason":"binary system trace: original retained privately on device"}));
                let Some(summary) = native_tombstone::summarize(&data) else {
                    continue;
                };
                name.push_str("-summary.txt");
                redact(&summary)
            } else {
                redact(&String::from_utf8_lossy(&data))
            };
            if total + text.len() > BUNDLE_LIMIT {
                omitted.push(json!({"file":name,"reason":"bundle size limit"}));
                continue;
            }
            if included.contains(&name) {
                continue;
            }
            let mut detail = json!({"file":name,"scope":scope,"source_bytes":source_size,"input_truncated_by_export":source_size>if name.ends_with("summary.txt") { 1024*1024 } else { FILE_LIMIT },"source_modified_ms":modified_ms});
            let text = if recording(&name) {
                let (clean, count, mut coverage) = recording_export::prepare(&text);
                let matches = attempt.path.as_ref() == Some(&file);
                coverage["last_attempt_this_process"] = json!(matches);
                if matches {
                    attempt_rows = Some(count);
                }
                samples += count;
                detail["recording_coverage"] = coverage;
                clean
            } else {
                text
            };
            archive.start_file(&name, options)?;
            archive.write_all(text.as_bytes())?;
            total += text.len();
            details.push(detail);
            included.push(name);
        }
        let reports = included.iter().filter(|name| recording(name)).count();
        let mut recording = recording_info(recordings, reports, samples);
        recording["last_failure_this_process"] = json!(attempt.failure);
        recording["last_attempt_this_process"] = json!({
            "state_at_export_start": attempt.state,
            "file_included": attempt_rows.is_some(),
            "sample_rows": attempt_rows,
        });
        let data_scope = json!({
            "app_setup_history": "perf-sessions.json aggregates play by graphics setup across launches and may include other profiles. It is not a recording of the selected profile.",
            "legacy_unscoped": "Older recordings with no profile marker are not attributed to a profile.",
            "benchmark": "separate_archive",
            "benchmark_note": "Each Benchmark run has its own ZIP. No Benchmark files are included here."
        });
        archive.start_file("manifest.json", options)?;
        archive.write_all(&serde_json::to_vec_pretty(&json!({"schema":1,"version":crate::crash::version(),"source_commit":option_env!("SUNRISE_ANDROID_BUILD_COMMIT"),"included":included,"files":details,"omitted":omitted,"performance_recording":recording,"data_scope":data_scope,"note":"Logs are bounded tails with best-effort redaction. Review before sharing. Binary Android tombstones contribute a bounded crashed-thread summary; original memory/register dumps are excluded and remain private on device. No account files, worlds or configuration are included."}))?)?;
        archive.finish()?;
        fs::rename(&stage, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(stage);
        return Err(error.to_string());
    }
    let mut old: Vec<_> = fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().is_some_and(|n| {
                let s = n.to_string_lossy();
                s.starts_with("kyorin-diagnostics-") || s.starts_with("starling-diagnostics-")
            })
                && p.extension().is_some_and(|s| s == "zip")
        })
        .collect();
    old.sort();
    let excess = old.len().saturating_sub(3);
    for file in old.into_iter().take(excess) {
        let _ = fs::remove_file(file);
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn home() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "starling-diagnostics-unit-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(path.join("performance")).unwrap();
        path
    }
    #[test]
    fn redaction_keeps_native_frames_but_removes_credentials_and_addresses() {
        let text = redact(
            "access_token=sealed-token-value\nconnection 192.0.2.7:25565 leo.spcfy.eu https://example.org/private\n/data/user/0/dev.sunrise.android/files/saves/PrivateWorld\nC:\\Users\\Alice\\source\\game.rs\n#00 pc 00004abc libvulkan.so (BuildId: abcdef123456)",
        );
        for secret in [
            "sealed-token-value",
            "192.0.2.7",
            "leo.spcfy.eu",
            "example.org",
            "PrivateWorld",
            "Alice",
        ] {
            assert!(!text.contains(secret), "{secret}: {text}");
        }
        assert!(text.contains("libvulkan.so"));
        assert!(text.contains("abcdef123456"));
    }
    #[test]
    fn redaction_preserves_log_timestamps_while_hiding_ipv6() {
        let result = redact(
            "[22:30:07] [main/ERROR]: failed at game.rs:82\npeer [2001:db8::1]:25565\npeer [::1]",
        );
        assert!(result.contains("[22:30:07] [main/ERROR]: failed at game.rs:82"));
        assert!(!result.contains("2001:db8"));
        assert!(!result.contains("[::1]"));
    }
    #[test]
    fn export_allowlist_bounds_and_binary_trace_manifest() {
        let home = home();
        let dir = home.join("performance");
        for (folder, text) in [
            ("logs", "Game started"),
            ("launcher/logs", "Launcher opened"),
        ] {
            let logs = home.join(folder);
            fs::create_dir_all(&logs).unwrap();
            fs::write(logs.join("latest.log"), text).unwrap();
        }
        fs::write(home.join("account.json"), b"secret-account").unwrap();
        fs::write(dir.join("account.json"), b"secret-account").unwrap();
        fs::write(
            dir.join("diagnostic.log"),
            "Vulkan initialized\nAuthorization: secret\n",
        )
        .unwrap();
        fs::write(dir.join("exit-1.trace"), [0xff, 0, 0xff]).unwrap();
        fs::write(
            dir.join("previous-session.json"),
            r#"{"phase":"game_loading","clean_exit":false}"#,
        )
        .unwrap();
        assert!(previous_unclean(&home));
        assert!(summary(&home).contains("game_loading"));
        let file = export_from(&home, &home).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(file).unwrap()).unwrap();
        assert!(zip.by_name("account.json").is_err());
        assert!(zip.by_name("exit-1.trace").is_err());
        for (name, expected) in [
            ("latest.log", "Game started"),
            ("launcher-latest.log", "Launcher opened"),
        ] {
            let mut log = String::new();
            zip.by_name(name).unwrap().read_to_string(&mut log).unwrap();
            assert_eq!(log, expected);
        }
        let mut manifest = String::new();
        zip.by_name("manifest.json")
            .unwrap()
            .read_to_string(&mut manifest)
            .unwrap();
        assert!(manifest.contains("binary system trace"));
        let mut log = String::new();
        zip.by_name("diagnostic.log")
            .unwrap()
            .read_to_string(&mut log)
            .unwrap();
        assert!(log.contains("Vulkan initialized"));
        assert!(!log.contains("secret"));
        drop(zip);
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn setup_history_is_shared_and_never_sourced_from_profile_logs() {
        let home = home();
        let dir = home.join("performance");
        let archive = dir.join("benchmarks/benchmark.zip");
        fs::create_dir_all(archive.parent().unwrap()).unwrap();
        fs::write(&archive, b"separate").unwrap();
        let shared = dir.join("perf-sessions.json");
        let history = r#"{"schema":1,"setups":[{"frames":17}]}"#;
        for slot in 1..=2 {
            let player = home.join(format!("profiles/profile-{slot}"));
            fs::create_dir_all(player.join("logs")).unwrap();
            fs::write(player.join("logs/perf-sessions.json"), "{}").unwrap();
            fs::write(player.join("logs/latest.log"), format!("slot {slot}")).unwrap();
            if slot == 2 {
                fs::write(&shared, history).unwrap();
            }
            let file = export_from(&home, &player).unwrap();
            let mut zip = zip::ZipArchive::new(File::open(file).unwrap()).unwrap();
            let report: Value = serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
            assert_eq!(report["data_scope"]["benchmark"], "separate_archive");
            assert!(zip.by_name("benchmark.zip").is_err());
            let files = report["files"].as_array().unwrap();
            let scope = |name| files.iter().find(|f| f["file"] == name).unwrap()["scope"].clone();
            assert_eq!(scope("latest.log"), "selected_profile");
            if slot == 1 {
                assert!(zip.by_name("perf-sessions.json").is_err());
            } else {
                assert_eq!(scope("perf-sessions.json"), "app_setup_history");
                assert_eq!(std::io::read_to_string(zip.by_name("perf-sessions.json").unwrap()).unwrap(), history);
            }
        }
        assert_eq!(fs::read_to_string(shared).unwrap(), history);
        assert_eq!(fs::read(archive).unwrap(), b"separate");
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn export_scopes_private_recordings_without_trusting_player_logs() {
        let home = home();
        let profile = home.join("profiles/profile-2");
        fs::create_dir_all(profile.join("logs")).unwrap();
        let dir = home.join("performance");
        for (i, instance) in [None, Some(0), Some(2)].into_iter().enumerate() {
            let row = json!({"type":"header","metadata":{"instance":instance}});
            fs::write(dir.join(format!("sunrise-performance-{i}.jsonl")), format!("{row}\n")).unwrap();
        }
        let forged = "sunrise-performance-9.jsonl";
        fs::write(profile.join("logs").join(forged),
            b"{\"type\":\"header\",\"metadata\":{\"instance\":2}}\n").unwrap();
        for (player, allowed) in [(&profile, 2), (&home, 1)] {
            let file = export_from(&home, player).unwrap();
            let mut zip = zip::ZipArchive::new(File::open(file).unwrap()).unwrap();
            assert!(zip.by_name(forged).is_err());
            for i in 0..3 {
                assert_eq!(zip.by_name(&format!("sunrise-performance-{i}.jsonl")).is_ok(), i == allowed);
            }
            let manifest: Value = serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
            assert_eq!(manifest["performance_recording"]["files_included"], 1);
            assert_eq!(manifest["omitted"].as_array().unwrap().len(), 2);
            assert!(!manifest.to_string().contains("profile-2"));
        }
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn export_distinguishes_summary_empty_recording_and_complete_samples() {
        for (contents, expected, samples) in [
            (None, "not_found", 0),
            (Some("{\"type\":\"header\"}\n{\"type\":\"sample\"}"), "no_samples", 0),
            (Some("{\"type\":\"sample\"}\n{\"type\":\"end\"}\n"), "samples_included", 1),
        ] {
            let home = home();
            let dir = home.join("performance");
            fs::write(dir.join("perf-sessions.json"), "{}").unwrap();
            if let Some(data) = contents {
                fs::write(dir.join("sunrise-performance-123.jsonl"), data).unwrap();
            }
            let file = export_from(&home, &home).unwrap();
            let mut zip = zip::ZipArchive::new(File::open(file).unwrap()).unwrap();
            let manifest: Value = serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
            let info = &manifest["performance_recording"];
            assert_eq!(info["status"], expected);
            assert_eq!(info["sample_rows"], samples);
            assert_eq!(info["files_included"], usize::from(contents.is_some()));
            assert_eq!(manifest["omitted"], json!([]));
            drop(zip);
            fs::remove_dir_all(home).unwrap();
        }
        assert_eq!(recording_info(1, 0, 0)["status"], "omitted");
    }

    #[test]
    fn long_recordings_export_complete_rows_and_keep_recent_bounded_archives() {
        let home = home();
        let dir = home.join("performance");
        let mut report = File::create(dir.join("sunrise-performance-123.jsonl")).unwrap();
        writeln!(report, "{{\"type\":\"header\",\"schema\":1}}").unwrap();
        for i in 0..10000 {
            writeln!(
                report,
                "{{\"type\":\"sample\",\"i\":{i},\"payload\":\"{}\"}}",
                "x".repeat(80)
            )
            .unwrap();
        }
        drop(report);
        for i in 0..35 {
            fs::write(
                dir.join(format!("crash-{i:03}.txt")),
                "x".repeat(FILE_LIMIT as usize + 10),
            )
            .unwrap();
        }
        fs::write(dir.join("android-exits.json"), "{}").unwrap();
        for _ in 0..4 {
            let path = export_from(&home, &home).unwrap();
            let mut archive = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
            assert!(archive.len() <= 33);
            let total: u64 = (0..archive.len())
                .map(|i| archive.by_index(i).unwrap().size())
                .sum();
            assert!(total <= BUNDLE_LIMIT as u64 + 64 * 1024);
            assert!(archive.by_name("android-exits.json").is_ok());
            let mut text = String::new();
            archive
                .by_name("sunrise-performance-123.jsonl")
                .unwrap()
                .read_to_string(&mut text)
                .unwrap();
            assert!(text.len() <= FILE_LIMIT as usize);
            let rows: Vec<Value> = text
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            assert_eq!(rows[0]["type"], "header");
            assert_eq!(rows.last().unwrap()["i"], 9999);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .filter(|f| f.path().extension().is_some_and(|e| e == "zip"))
                .count(),
            3
        );
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn writer_survives_errors_and_heartbeat_is_lazy() {
        let home = home();
        fs::write(
            home.join("performance/current-session.json"),
            r#"{"phase":"prior_world","clean_exit":false}"#,
        )
        .unwrap();
        initialize(&home, json!({"model":"probe"})).unwrap();
        heartbeat("in_world", || json!({"backend":"Vulkan"}));
        heartbeat("in_world", || {
            panic!("context must not be built each frame")
        });
        {
            // A frame must never wait for a diagnostic lock held elsewhere.
            let _guard = STATE.lock().unwrap();
            heartbeat("blocked", || panic!("busy heartbeat must skip context"));
            request_flush();
        }
        record_error("VK_ERROR_DEVICE_LOST");
        finish();
        let current: Value = serde_json::from_slice(
            &fs::read(home.join("performance/current-session.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(current["clean_exit"], true);
        assert_eq!(current["last_handled_error"], "VK_ERROR_DEVICE_LOST");
        assert_eq!(current["context"]["backend"], "Vulkan");
        assert!(summary(&home).contains("prior_world"));
        fatal_error("renderer initialization failed");
        finish();
        let failed: Value = serde_json::from_slice(
            &fs::read(home.join("performance/current-session.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(failed["clean_exit"], false);
        STATE.lock().unwrap().take();
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn exit_reasons_distinguish_native_java_and_low_memory() {
        assert_eq!(reason_name(3), "low_memory");
        assert_eq!(reason_name(4), "java_crash");
        assert_eq!(reason_name(5), "native_crash");
        assert_eq!(reason_name(6), "anr");
        assert_eq!(reason_name(999), "unknown");
    }
}
