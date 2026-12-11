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

/// Detected shader-pack crash from the previous session.
#[derive(Clone, Debug)]
pub struct ShaderCrashInfo {
    pub pack: String,
    pub detail: String,
}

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

/// Reads the active `pickedShaderPack:` value from `sunrise-graphics.txt`, if any.
pub fn active_shader_pack(game_home: &Path) -> Option<String> {
    let text = fs::read_to_string(game_home.join("sunrise-graphics.txt")).ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("pickedShaderPack:") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("off") {
                return Some(trimmed.to_owned());
            }
            return None;
        }
    }
    None
}

/// Disables the selected shader pack in `sunrise-graphics.txt` without touching other settings.
pub fn disable_shader_pack(game_home: &Path) -> Result<(), String> {
    let path = game_home.join("sunrise-graphics.txt");
    let text = fs::read_to_string(&path).unwrap_or_default();
    let mut out = String::with_capacity(text.len() + 32);
    let mut replaced = false;
    for line in text.lines() {
        if line.starts_with("pickedShaderPack:") {
            out.push_str("pickedShaderPack:\n");
            replaced = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !replaced {
        out.push_str("pickedShaderPack:\n");
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&path, out).map_err(|e| e.to_string())
}

/// Checks if the previous session crashed in the shader compiler / shader pack while a shader
/// pack is still selected, so the launcher can offer 1-tap Safe Launch recovery.
pub fn detect_shader_crash(private_home: &Path, game_home: &Path) -> Option<ShaderCrashInfo> {
    let pack = active_shader_pack(game_home)?;
    let perf_dir = private_home.join("performance");

    // 1. Check recent Android native exit tombstones for shader-compiler crashes.
    if let Ok(text) = fs::read_to_string(perf_dir.join("android-exits.json"))
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(exits) = val.get("exits").and_then(|e| e.as_array())
    {
        for exit in exits.iter().take(2) {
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
                            pack,
                            detail: "Previous crash happened while compiling this shader pack."
                                .into(),
                        });
                    }
                }
            }
        }
    }

    // 2. Check previous-session.json + android-error.txt for unclean shader exits.
    if crate::ha_launcher::diagnostics::previous_unclean(private_home) {
        if let Ok(err) = fs::read_to_string(private_home.join("android-error.txt"))
            && err.to_ascii_lowercase().contains("shader")
        {
            return Some(ShaderCrashInfo {
                pack,
                detail: "Previous session ended with a shader error.".into(),
            });
        }
        if let Ok(prev) = fs::read_to_string(perf_dir.join("previous-session.json"))
            && prev.to_ascii_lowercase().contains("shader")
        {
            return Some(ShaderCrashInfo {
                pack,
                detail: "Previous session exited unexpectedly while loading shaders.".into(),
            });
        }
    }

    None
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

fn prune_old_exports(dir: &Path, prefix: &str, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(u64, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let name = p.file_name()?.to_str()?;
            if !name.starts_with(prefix) || !name.ends_with(".zip") {
                return None;
            }
            let ts = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            Some((ts, p))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old) in files.into_iter().skip(keep) {
        let _ = fs::remove_file(old);
    }
}

fn zip_dir_recursive(
    writer: &mut ZipWriter<fs::File>,
    base_dir: &Path,
    prefix: &str,
    options: SimpleFileOptions,
    skip_lock: bool,
    depth: usize,
) -> Result<usize, String> {
    if depth > 12 {
        return Ok(0);
    }
    let mut count = 0;
    let entries = fs::read_dir(base_dir).map_err(|e| format!("{}: {e}", base_dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if skip_lock && name == "session.lock" {
            continue;
        }
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if meta.is_dir() {
            count += zip_dir_recursive(writer, &path, &rel, options, skip_lock, depth + 1)?;
        } else if meta.is_file() {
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
    fs::create_dir_all(&exports_dir).map_err(|e| e.to_string())?;
    let name = format!(
        "kyorin-world-{}-{}.zip",
        sanitize_slug(world_folder),
        unix_secs()
    );
    let dest = exports_dir.join(&name);
    let file = fs::File::create(&dest).map_err(|e| e.to_string())?;
    let mut writer = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let count = zip_dir_recursive(&mut writer, &src, world_folder, opts, true, 0)?;
    writer.finish().map_err(|e| e.to_string())?;
    if count == 0 {
        let _ = fs::remove_file(&dest);
        return Err("World folder is empty".into());
    }
    prune_old_exports(&exports_dir, "kyorin-world-", 3);
    Ok(name)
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
pub fn export_config_zip(private_home: &Path, game_home: &Path) -> Result<String, String> {
    let exports_dir = private_home.join("exports");
    fs::create_dir_all(&exports_dir).map_err(|e| e.to_string())?;
    let name = format!("kyorin-backup-{}.zip", unix_secs());
    let dest = exports_dir.join(&name);
    let file = fs::File::create(&dest).map_err(|e| e.to_string())?;
    let mut writer = ZipWriter::new(file);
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
    let launcher_cfg = private_home.join("android-launcher.json");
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
        let _ = fs::remove_file(&dest);
        return Err("No settings files found to back up yet".into());
    }
    prune_old_exports(&exports_dir, "kyorin-backup-", 3);
    Ok(name)
}

/// Restores settings and control layouts from a `kyorin-backup-*.zip` archive.
pub fn import_config_zip(
    file: fs::File,
    private_home: &Path,
    game_home: &Path,
) -> Result<usize, String> {
    const MAX_CONFIG_BYTES: u64 = 16 * 1024 * 1024;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Not a valid ZIP archive: {e}"))?;
    if archive.by_name("kyorin-config-backup.json").is_err() {
        return Err("Not a Kyorin settings backup archive".into());
    }
    let mut restored = 0usize;
    let mut total_bytes = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = entry.enclosed_name().and_then(sanitize_zip_rel) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let dest = if rel_str == "launcher/android-launcher.json" {
            private_home.join("android-launcher.json")
        } else if let Some(name) = rel_str.strip_prefix("game/") {
            let allowed_root = CONFIG_FILES.contains(&name);
            let allowed_control = (name.starts_with("controls/mcpe/")
                || name.starts_with("controls/goycontrol/"))
                && name.ends_with(".json");
            if !allowed_root && !allowed_control {
                continue;
            }
            game_home.join(name)
        } else {
            continue;
        };
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut data = Vec::new();
        entry
            .by_ref()
            .take(MAX_CONFIG_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        total_bytes += data.len() as u64;
        if total_bytes > MAX_CONFIG_BYTES {
            return Err("Settings backup exceeds 16 MiB safety limit".into());
        }
        fs::write(&dest, &data).map_err(|e| e.to_string())?;
        restored += 1;
    }
    if restored == 0 {
        return Err("No valid Kyorin settings found in archive".into());
    }
    Ok(restored)
}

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
    let ok = !release.name.is_empty()
        && release
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !ok || !release.url.starts_with("https://") {
        return Err(format!("Invalid update APK metadata: {}", release.name));
    }
    let dir = private_home.join("updates");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let part = dir.join(format!("{}.part", release.name));
    let response = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .build()
        .get(&release.url)
        .set("User-Agent", "Kyorin-Launcher")
        .call()
        .map_err(|e| e.to_string())?;
    let mut reader = response.into_reader();
    let mut file = fs::File::create(&part).map_err(|e| e.to_string())?;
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
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    if let Some(expected) = &release.sha256 {
        let got: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if !got.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&part);
            return Err("Downloaded APK SHA-256 mismatch".into());
        }
    }
    let final_path = dir.join(&release.name);
    fs::rename(&part, &final_path).map_err(|e| e.to_string())?;
    Ok(release.name.clone())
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
