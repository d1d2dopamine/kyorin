//! Validate before staging and keep a rollback copy next to every replacement.
//! No cross-volume renames: the selected profile can be in shared storage.
use super::CONFIG_FILES;
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, TempPath};

const MANIFEST: &str = "kyorin-config-backup.json";
const LAUNCHER: &str = "launcher/android-launcher.json";
const LIMIT: u64 = 16 * 1024 * 1024;

struct Pending {
    dest: PathBuf,
    replacement: TempPath,
    original: Option<TempPath>,
}

fn read_backup(file: fs::File, profile: u32) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Invalid ZIP: {e}"))?;
    if archive.len() > 1024 || archive.has_duplicate_names() {
        return Err("Too many or duplicate backup entries".into());
    }
    let mut remaining = LIMIT;
    let mut seen = HashSet::new();
    let mut manifest = false;
    let mut files = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let path = std::str::from_utf8(entry.name_raw())
            .map_err(|_| "Invalid backup name")?
            .to_owned();
        if !entry.is_file()
            || path.len() > 1024
            || path.contains(['\\', '\0'])
            || path.split('/').any(|p| matches!(p, "" | "." | ".."))
            || !seen.insert(path.to_lowercase())
        {
            return Err("Invalid or duplicate backup path".into());
        }
        let control = path.starts_with("game/controls/mcpe/")
            || path.starts_with("game/controls/goycontrol/");
        let game_file = path
            .strip_prefix("game/")
            .is_some_and(|name| CONFIG_FILES.contains(&name));
        if !control && !game_file && path != MANIFEST && path != LAUNCHER {
            return Err("Unsupported settings backup entry".into());
        }
        if entry.size() > remaining {
            return Err("Settings backup exceeds 16 MiB safety limit".into());
        }
        let mut data = Vec::new();
        entry
            .by_ref()
            .take(remaining + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        remaining = remaining
            .checked_sub(data.len() as u64)
            .ok_or("Settings backup exceeds 16 MiB safety limit")?;
        if data.len() as u64 != entry.size() {
            return Err("Truncated settings backup".into());
        }
        // Old exporters included README and partial files alongside layouts.
        // Count them against the limit, but never restore them.
        if control && !path.ends_with(".json") {
            continue;
        }
        if path == MANIFEST || path == LAUNCHER {
            if data.len() > 256 * 1024 {
                return Err("Oversized launcher metadata".into());
            }
            let mut json: serde_json::Value =
                serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            if path == MANIFEST {
                if json["format"] != "kyorin-config-backup" || json["version"] != 1 {
                    return Err("Unknown settings backup format".into());
                }
                manifest = true;
                continue;
            }
            // Restore preferences, not another installation's active profile.
            let object = json.as_object_mut().ok_or("Invalid launcher settings")?;
            object.insert("profile".into(), profile.into());
            data = serde_json::to_vec(&json).map_err(|e| e.to_string())?;
            serde_json::from_value::<crate::ha_launcher::catalog::Config>(json)
                .map_err(|e| e.to_string())?;
        } else if path.ends_with(".json") {
            serde_json::from_slice::<serde::de::IgnoredAny>(&data).map_err(|e| e.to_string())?;
        }
        files.push((path, data));
    }
    if !manifest || files.is_empty() {
        return Err("Missing backup manifest or settings".into());
    }
    Ok(files)
}

fn stage(home: &Path, relative: &str, data: &[u8]) -> io::Result<Pending> {
    let dest = home.join(relative);
    let parent = dest.parent().ok_or(io::ErrorKind::InvalidInput)?;
    // Reject links before creating any missing subdirectories.
    fn ensure_dir(dir: &Path) -> io::Result<()> {
        match dir.symlink_metadata() {
            Ok(m) if m.is_dir() => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir(dir),
            _ => Err(io::Error::other("Invalid settings directory")),
        }
    }
    ensure_dir(home)?;
    let mut dir = home.to_path_buf();
    for component in parent.strip_prefix(home).map_err(io::Error::other)? {
        dir.push(component);
        ensure_dir(&dir)?;
    }
    let original = match dest.symlink_metadata() {
        Ok(meta) if meta.is_file() => {
            let mut copy = NamedTempFile::new_in(parent)?;
            io::copy(&mut fs::File::open(&dest)?, &mut copy)?;
            copy.as_file().sync_all()?;
            Some(copy.into_temp_path())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        _ => return Err(io::Error::other("Invalid settings destination")),
    };
    let mut new = NamedTempFile::new_in(parent)?;
    new.write_all(data)?;
    new.as_file().sync_all()?;
    Ok(Pending {
        dest,
        replacement: new.into_temp_path(),
        original,
    })
}

fn commit(pending: Vec<Pending>) -> Result<usize, String> {
    let mut applied: Vec<(PathBuf, Option<TempPath>)> = Vec::new();
    for Pending {
        dest,
        replacement,
        original,
    } in pending
    {
        let result = if original.is_some() {
            replacement.persist(&dest)
        } else {
            replacement.persist_noclobber(&dest)
        };
        if let Err(error) = result {
            let mut message = format!("Could not restore settings: {error}");
            for (dest, original) in applied.into_iter().rev() {
                if let Some(copy) = original {
                    if let Err(mut failure) = copy.persist(&dest) {
                        failure.path.disable_cleanup(true);
                        message.push_str(&format!(
                            "; recover {} from {}",
                            dest.display(),
                            failure.path.display()
                        ));
                    }
                } else if let Err(e) = fs::remove_file(&dest) {
                    message.push_str(&format!("; could not roll back {}: {e}", dest.display()));
                }
            }
            return Err(message);
        }
        applied.push((dest, original));
    }
    Ok(applied.len())
}

pub(crate) fn import_config_zip(
    file: fs::File,
    launcher_home: &Path,
    game_home: &Path,
    profile: u32,
    begin_commit: impl FnOnce() -> bool,
) -> Result<usize, String> {
    let mut pending = Vec::new();
    for (name, data) in read_backup(file, profile)? {
        let (home, relative) = if name == LAUNCHER {
            (launcher_home, "android-launcher.json")
        } else {
            (
                game_home,
                name.strip_prefix("game/").ok_or("Unknown backup entry")?,
            )
        };
        pending.push(stage(home, relative, &data).map_err(|e| e.to_string())?);
    }
    if !begin_commit() {
        return Err("Restore cancelled".into());
    }
    commit(pending)
}
