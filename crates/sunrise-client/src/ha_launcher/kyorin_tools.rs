//! Kyorin Launcher utilities: Safe Launch shader crash recovery, local world/config ZIP backups,
//! device health summary, and background GitHub release update checker/downloader.
use crate::starling_releases::{self as releases, Update as Release};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

#[path = "shader_recovery.rs"]
mod shader_recovery;
pub use shader_recovery::ShaderCrashInfo;

/// Summary of a local Minecraft world folder in `saves/`.
#[derive(Clone, Debug)]
pub struct WorldSummary {
    pub folder: String,
    pub modified_secs: u64,
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Checks if the previous session crashed in the shader compiler / shader pack while a shader
/// pack is still selected, so the launcher can offer 1-tap Safe Launch recovery.
pub fn detect_shader_crash(private_home: &Path, game_home: &Path) -> Option<ShaderCrashInfo> {
    let pack = shader_recovery::active_shader_pack(game_home)?;
    let perf_dir = private_home.join("performance");

    // Launcher starts before diagnostics::initialize rotates current into previous.
    // The launcher’s android-error.txt is not evidence about the game process.
    let bytes = fs::read(perf_dir.join("current-session.json")).ok()?;
    let session: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    if session["clean_exit"] != false {
        return None;
    }
    if session["fatal_error"] == true
        && let Some(message) = session["last_handled_error"].as_str()
    {
        let message = message.to_ascii_lowercase();
        let shader = ["shader", "spir-v", "spirv", "vkcreategraphicspipelines"]
            .iter()
            .any(|hint| message.contains(*hint));
        let failure = ["fail", "error", "panic", "crash", "invalid", "could not compile"]
            .iter()
            .any(|hint| message.contains(*hint));
        if shader && failure {
            return Some(ShaderCrashInfo {
                game_home: game_home.to_owned(),
                pack,
                detail: "The last game session ended with a shader error.".into(),
            });
        }
    }

    // Historical traces can outlive a good start. Only consult native exits from
    // this session's process, never an old trace against today's shader choice.
    let start = session["start_ms"].as_u64()?;
    let pid = session["pid"].as_u64()?;
    if let Ok(text) = fs::read_to_string(perf_dir.join("android-exits.json"))
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(exits) = val.get("exits").and_then(|e| e.as_array())
    {
        for exit in exits.iter().take(8) {
            if exit["pid"].as_u64() != Some(pid)
                || exit["timestamp_ms"].as_u64().is_none_or(|stamp| stamp < start)
            {
                continue;
            }
            if let Some(trace_name) = exit.get("trace_file").and_then(|t| t.as_str())
                && !trace_name.contains('/')
                && !trace_name.contains('\\')
                && let Ok(bytes) = fs::read(perf_dir.join(trace_name))
            {
                if let Some(summary) = crate::diagnostics::native_tombstone::summarize(&bytes) {
                    let low = summary.to_ascii_lowercase();
                    if low.contains("shader pack")
                        || low.contains("libllvm-glnext")
                        || low.contains("vkcreategraphicspipelines")
                        || low.contains("loadqglcprogram")
                        || low.contains("spirv")
                    {
                        return Some(ShaderCrashInfo {
                            game_home: game_home.to_owned(),
                            pack,
                            detail: "The last game session crashed in shader compilation."
                                .into(),
                        });
                    }
                }
            }
        }
    }

    None
}

#[test]
fn safe_launch_uses_the_last_game_session_not_launcher_or_stale_errors() {
    let root = std::env::temp_dir().join(format!("kyorin-session-{}", std::process::id()));
    let private = root.join("private");
    let game = root.join("shared/profile");
    let perf = private.join("performance");
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(&perf).unwrap();
    fs::create_dir_all(&game).unwrap();
    let settings = game.join("sunrise-graphics.txt");
    fs::write(&settings, "pickedShaderPack:X").unwrap();
    let current = perf.join("current-session.json");
    let previous = perf.join("previous-session.json");
    let failure = r#"{"clean_exit":false,"fatal_error":true,"last_handled_error":"Shader compilation failed"}"#;
    let clean = r#"{"clean_exit":true}"#;
    fs::write(&previous, clean).unwrap();
    fs::write(&current, failure).unwrap();
    let result = detect_shader_crash(&private, &game).unwrap();
    assert_eq!(result.pack, "X");
    assert_eq!(result.game_home, game);
    assert_eq!(fs::read_to_string(&settings).unwrap(), "pickedShaderPack:X");
    fs::write(&previous, failure).unwrap();
    fs::write(root.join("shared/android-error.txt"), "Shader failed").unwrap();
    for session in [
        clean,
        r#"{"clean_exit":false,"phase":"suspended","context":{"shader_pack":"X"}}"#,
        r#"{"clean_exit":false,"last_handled_error":"Shader compilation failed"}"#,
        r#"{"clean_exit":false,"fatal_error":true,"last_handled_error":"Audio failed","context":{"shader_pack":"X"}}"#,
        "truncated",
    ] {
        fs::write(&current, session).unwrap();
        assert!(detect_shader_crash(&private, &game).is_none());
    }
    fs::remove_dir_all(root).unwrap();
}

/// Lists valid Minecraft world folders in `saves/`, newest modified first.
pub fn list_worlds(game_home: &Path) -> Vec<WorldSummary> {
    let saves = game_home.join("saves");
    let Ok(entries) = fs::read_dir(&saves) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let level_dat = path.join("level.dat");
        let Ok(meta) = fs::metadata(&level_dat) else {
            continue;
        };
        let modified_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let folder = entry.file_name().to_string_lossy().into_owned();
        if !folder.is_empty() && !folder.starts_with('.') {
            out.push(WorldSummary {
                folder,
                modified_secs,
            });
        }
    }
    out.sort_by(|a, b| {
        b.modified_secs
            .cmp(&a.modified_secs)
            .then_with(|| a.folder.cmp(&b.folder))
    });
    out
}

fn sanitize_slug(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let compact: String = slug
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if compact.is_empty() {
        "world".into()
    } else {
        compact.chars().take(28).collect()
    }
}

// UpdateProvider only serves completed files in private storage. Never
// overwrite a previous export or clean a directory on the user's behalf.
fn staged_file(dir: &Path) -> Result<tempfile::NamedTempFile, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())
}

fn publish(
    mut file: tempfile::NamedTempFile,
    name: String,
    apk_digest: Option<&str>,
) -> Result<String, String> {
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    let (stem, ext) = name.rsplit_once('.').ok_or("Missing file extension")?;
    for index in 0..1000 {
        let candidate = if index == 0 {
            name.clone()
        } else {
            format!("{stem}-{index}.{ext}")
        };
        let path = file.path().with_file_name(&candidate);
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(candidate),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                file = error.file;
                if let Some(expected) = apk_digest
                    && let Ok(meta) = path.symlink_metadata()
                    && meta.is_file()
                    && meta.len() == file.as_file().metadata().map_err(|e| e.to_string())?.len()
                {
                    let mut existing = fs::File::open(&path).map_err(|e| e.to_string())?;
                    let mut hash = Sha256::new();
                    io::copy(&mut existing, &mut hash).map_err(|e| e.to_string())?;
                    if format!("{:x}", hash.finalize()) == expected {
                        return Ok(candidate);
                    }
                }
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("Too many existing files with this name".into())
}

fn zip_dir_recursive(
    writer: &mut ZipWriter<&mut fs::File>,
    base_dir: &Path,
    prefix: &str,
    options: SimpleFileOptions,
    world: bool,
    depth: usize,
) -> Result<usize, String> {
    // Datapack functions routinely exceed twelve levels. Reject excessive
    // nesting rather than publishing a ZIP with a missing subtree.
    if depth > 64 {
        return Err("Backup folder nesting exceeds 64 levels".into());
    }
    if !base_dir
        .symlink_metadata()
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err("Backup source is not a regular directory".into());
    }
    let mut count = 0;
    let entries = fs::read_dir(base_dir).map_err(|e| format!("{}: {e}", base_dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", base_dir.display()))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if !meta.is_dir() && !meta.is_file() {
            return Err(format!("Unsupported backup entry: {}", path.display()));
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Invalid backup filename")?;
        if world && name == "session.lock" {
            continue;
        }
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if meta.is_dir() {
            count += zip_dir_recursive(writer, &path, &rel, options, world, depth + 1)?;
        } else if meta.is_file() {
            if !world && !name.ends_with(".json") {
                continue;
            }
            writer
                .start_file(&rel, options)
                .map_err(|e| format!("ZIP entry {rel}: {e}"))?;
            let mut f = fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            io::copy(&mut f, writer).map_err(|e| format!("Write {rel}: {e}"))?;
            count += 1;
        }
    }
    Ok(count)
}

/// Packs a single world folder from `saves/<world_folder>` into `private_home/exports/kyorin-world-*.zip`.
pub fn export_world_zip(
    private_home: &Path,
    game_home: &Path,
    world_folder: &str,
) -> Result<String, String> {
    if world_folder.is_empty()
        || world_folder.contains('/')
        || world_folder.contains('\\')
        || world_folder == "."
        || world_folder == ".."
    {
        return Err("Invalid world folder name".into());
    }
    let src = game_home.join("saves").join(world_folder);
    if !src.join("level.dat").is_file() {
        return Err(format!("World '{world_folder}' has no level.dat"));
    }
    let exports_dir = private_home.join("exports");
    let mut file = staged_file(&exports_dir)?;
    let name = format!(
        "kyorin-world-{}-{}.zip",
        sanitize_slug(world_folder),
        unix_secs()
    );
    let mut writer = ZipWriter::new(file.as_file_mut());
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let count = zip_dir_recursive(&mut writer, &src, world_folder, opts, true, 0)?;
    writer.finish().map_err(|e| e.to_string())?;
    if count == 0 {
        return Err("World folder is empty".into());
    }
    publish(file, name, None)
}

fn sanitize_zip_rel(path: PathBuf) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn unique_world_folder(saves: &Path, base: &str) -> String {
    let clean: String = base
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let stem = clean.trim().trim_matches('.');
    let stem = if stem.is_empty() {
        "Imported World"
    } else {
        stem
    };
    if !saves.join(stem).exists() {
        return stem.to_owned();
    }
    for n in 2..1000 {
        let cand = format!("{stem}-{n}");
        if !saves.join(&cand).exists() {
            return cand;
        }
    }
    format!("{stem}-{}", unix_secs())
}

/// Imports a zipped Minecraft world into `saves/`, verifying `level.dat` and guarding against Zip Slip.
pub fn import_world_zip(
    file: fs::File,
    game_home: &Path,
    zip_name: &str,
) -> Result<String, String> {
    const MAX_WORLD_BYTES: u64 = 512 * 1024 * 1024;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Not a valid ZIP archive: {e}"))?;

    // Find `level.dat` either at archive root or inside a single top-level directory.
    let mut prefix: Option<String> = None;
    let mut found_level = false;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name().and_then(sanitize_zip_rel) else {
            continue;
        };
        let parts: Vec<String> = rel
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect();
        if parts.len() == 1 && parts[0] == "level.dat" {
            prefix = None;
            found_level = true;
            break;
        }
        if parts.len() == 2 && parts[1] == "level.dat" {
            prefix = Some(parts[0].clone());
            found_level = true;
            break;
        }
    }
    if !found_level {
        return Err("ZIP does not contain a Minecraft world (level.dat missing)".into());
    }

    let raw_name = prefix
        .clone()
        .unwrap_or_else(|| zip_name.trim_end_matches(".zip").to_owned());
    let saves = game_home.join("saves");
    fs::create_dir_all(&saves).map_err(|e| e.to_string())?;
    let folder = unique_world_folder(&saves, &raw_name);
    let dest_root = saves.join(&folder);
    fs::create_dir_all(&dest_root).map_err(|e| e.to_string())?;

    let mut total_written: u64 = 0;
    let mut extracted = 0usize;
    let extract_res = (|| -> Result<(), String> {
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
            if entry.is_dir() {
                continue;
            }
            let Some(rel) = entry.enclosed_name().and_then(sanitize_zip_rel) else {
                continue;
            };
            let stripped = if let Some(ref p) = prefix {
                match rel.strip_prefix(p) {
                    Ok(r) => r.to_path_buf(),
                    Err(_) => continue,
                }
            } else {
                rel
            };
            if stripped.as_os_str().is_empty()
                || stripped.file_name().and_then(|s| s.to_str()) == Some("session.lock")
            {
                continue;
            }
            let out_path = dest_root.join(&stripped);
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out = fs::File::create(&out_path).map_err(|e| e.to_string())?;
            let mut buf = [0u8; 32 * 1024];
            loop {
                let n = entry.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                total_written += n as u64;
                if total_written > MAX_WORLD_BYTES {
                    return Err("World archive exceeds 512 MiB safety limit".into());
                }
                out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            }
            extracted += 1;
        }
        Ok(())
    })();

    if let Err(err) = extract_res {
        let _ = fs::remove_dir_all(&dest_root);
        return Err(err);
    }
    if extracted == 0 || !dest_root.join("level.dat").is_file() {
        let _ = fs::remove_dir_all(&dest_root);
        return Err("Failed to extract world files".into());
    }
    Ok(folder)
}

const CONFIG_FILES: &[&str] = &[
    "options.txt",
    "sunrise-graphics.txt",
    "sunrise-extras.txt",
    "sunrise-mods.txt",
    "sunrise-controller.txt",
    "sunrise-player.txt",
    "sunrise.txt",
    "sunrise-touch.json",
    "sunrise-keypad.json",
    "touch-layout.json",
];

/// Packs Kyorin & Minecraft settings and touch layouts into `private_home/exports/kyorin-backup-*.zip`.
pub fn export_config_zip(
    private_home: &Path,
    launcher_home: &Path,
    game_home: &Path,
) -> Result<String, String> {
    let exports_dir = private_home.join("exports");
    let mut file = staged_file(&exports_dir)?;
    let name = format!("kyorin-backup-{}.zip", unix_secs());
    let mut writer = ZipWriter::new(file.as_file_mut());
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let manifest = serde_json::json!({
        "format": "kyorin-config-backup",
        "version": 1,
        "created_at": unix_secs(),
    });
    writer
        .start_file("kyorin-config-backup.json", opts)
        .map_err(|e| e.to_string())?;
    writer
        .write_all(manifest.to_string().as_bytes())
        .map_err(|e| e.to_string())?;

    let mut count = 0usize;
    for file_name in CONFIG_FILES {
        let src = game_home.join(file_name);
        if src.is_file() {
            let entry = format!("game/{file_name}");
            writer.start_file(&entry, opts).map_err(|e| e.to_string())?;
            let mut f = fs::File::open(&src).map_err(|e| e.to_string())?;
            io::copy(&mut f, &mut writer).map_err(|e| e.to_string())?;
            count += 1;
        }
    }
    let launcher_cfg = launcher_home.join("android-launcher.json");
    if launcher_cfg.is_file() {
        writer
            .start_file("launcher/android-launcher.json", opts)
            .map_err(|e| e.to_string())?;
        let mut f = fs::File::open(&launcher_cfg).map_err(|e| e.to_string())?;
        io::copy(&mut f, &mut writer).map_err(|e| e.to_string())?;
        count += 1;
    }
    for sub in ["controls/mcpe", "controls/goycontrol"] {
        let dir = game_home.join(sub);
        if dir.is_dir() {
            count += zip_dir_recursive(&mut writer, &dir, &format!("game/{sub}"), opts, false, 0)?;
        }
    }
    writer.finish().map_err(|e| e.to_string())?;
    if count == 0 {
        return Err("No settings files found to back up yet".into());
    }
    publish(file, name, None)
}

#[path = "config_restore.rs"]
mod config_restore;
pub(crate) use config_restore::import_config_zip;

/// Checks GitHub Releases for a newer Kyorin APK on the installed build's channel (`stable` or `dev`).
pub fn check_update(current: &str) -> Result<Option<Release>, String> {
    if current.is_empty() {
        return Ok(None);
    }
    let mut found = Vec::new();
    let mut last_err = None;
    for repo in releases::REPOSITORIES {
        let url = releases::update_url(repo, current);
        match ureq::get(&url)
            .set("User-Agent", &format!("Kyorin/{current}"))
            .set("Accept", "application/vnd.github+json")
            .timeout(Duration::from_secs(12))
            .call()
            .map_err(|e| e.to_string())
            .and_then(|r| r.into_string().map_err(|e| e.to_string()))
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|e| e.to_string()))
        {
            Ok(json) => found.extend(releases::update_in(&json, current)),
            Err(err) => last_err = Some(err),
        }
    }
    if found.is_empty()
        && let Some(err) = last_err
    {
        return Err(err);
    }
    Ok(releases::newest(found))
}

/// Downloads an update APK into `private_home/updates/`, verifies SHA-256, and returns its file name.
pub fn download_update(private_home: &Path, release: &Release) -> Result<String, String> {
    let ok = release
        .name
        .strip_suffix(".apk")
        .is_some_and(|stem| !stem.is_empty())
        && release
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !ok || !release.url.starts_with("https://") {
        return Err(format!("Invalid update APK metadata: {}", release.name));
    }
    let response = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .build()
        .get(&release.url)
        .set("User-Agent", "Kyorin-Launcher")
        .call()
        .map_err(|e| e.to_string())?;
    store_update(private_home, release, response.into_reader())
}

fn store_update(
    private_home: &Path,
    release: &Release,
    mut reader: impl Read,
) -> Result<String, String> {
    let mut file = staged_file(&private_home.join("updates"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        hasher.update(&buf[..n]);
    }
    let got = format!("{:x}", hasher.finalize());
    if let Some(expected) = &release.sha256
        && !got.eq_ignore_ascii_case(expected)
    {
        return Err("Downloaded APK SHA-256 mismatch".into());
    }
    publish(file, release.name.clone(), Some(&got))
}

fn read_meminfo_gb() -> Option<(f32, f32)> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let kib = |prefix: &str| -> Option<u64> {
        text.lines()
            .find_map(|l| l.strip_prefix(prefix))
            .and_then(|r| r.split_whitespace().next())
            .and_then(|v| v.parse().ok())
    };
    let avail = kib("MemAvailable:")? as f32 / (1024.0 * 1024.0);
    let total = kib("MemTotal:")? as f32 / (1024.0 * 1024.0);
    Some((avail, total))
}

fn read_battery_temp_c() -> Option<f32> {
    let entries = fs::read_dir("/sys/class/thermal").ok()?;
    let mut fallback: Option<f32> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name()?.to_string_lossy();
        if !name.starts_with("thermal_zone") {
            continue;
        }
        let kind = fs::read_to_string(path.join("type"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let raw: f32 = fs::read_to_string(path.join("temp"))
            .ok()
            .and_then(|s| s.trim().parse().ok())?;
        let c = if raw > 1000.0 { raw / 1000.0 } else { raw };
        if !(10.0..=115.0).contains(&c) {
            continue;
        }
        if kind.contains("battery") || kind.contains("bms") {
            return Some(c);
        }
        if fallback.is_none() && (kind.contains("soc") || kind.contains("skin")) {
            fallback = Some(c);
        }
    }
    fallback
}

/// Compact 1-line device health string for the Kyorin Launcher home card.
pub fn device_health_line(gpu_name: Option<&str>) -> String {
    let mut parts = Vec::new();
    if let Some(gpu) = gpu_name.filter(|s| !s.is_empty()) {
        let clean = gpu.replace("(TM)", "").replace("  ", " ");
        parts.push(clean.trim().to_owned());
    }
    if let Some((avail, total)) = read_meminfo_gb() {
        parts.push(format!("RAM {avail:.1}/{total:.1} GB free"));
    }
    if let Some(temp) = read_battery_temp_c() {
        parts.push(format!("{temp:.0}°C"));
    }
    if let Some(status) = crate::android::thermal_status()
        && status >= 2
    {
        parts.push(format!(
            "Thermal: {}",
            sunrise_client_render::system_stats::thermal_name(status)
        ));
    }
    if parts.is_empty() {
        "Android Vulkan Ready".into()
    } else {
        parts.join(" • ")
    }
}

#[cfg(test)]
#[path = "provider_files_tests.rs"]
mod provider_files_tests;
