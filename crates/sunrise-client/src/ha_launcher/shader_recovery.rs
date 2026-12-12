use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

const SETTINGS: &str = "sunrise-graphics.txt";

#[derive(Clone, Debug)]
pub struct ShaderCrashInfo {
    pub game_home: PathBuf,
    pub pack: String,
    pub detail: String,
}

// Match the renderer's last selection, including its legacy fallback.
fn selected(text: &str) -> Option<&str> {
    let mut pack = "";
    for line in text.lines() {
        match line.split_once(':') {
            Some(("pickedShaderPack", value)) => pack = value.trim(),
            Some(("shaders", value)) if pack.is_empty() && value.trim() != "off" => {
                pack = value.trim()
            }
            _ => {}
        }
    }
    (!pack.is_empty() && !pack.eq_ignore_ascii_case("off")).then_some(pack)
}

pub(super) fn active_shader_pack(game_home: &Path) -> Option<String> {
    let text = fs::read_to_string(game_home.join(SETTINGS)).ok()?;
    selected(&text).map(str::to_owned)
}

impl ShaderCrashInfo {
    pub fn disable(&self, current: &Path) -> io::Result<()> {
        if current != self.game_home {
            return Err(io::Error::other("profile changed"));
        }
        let path = current.join(SETTINGS);
        let text = fs::read_to_string(&path)?;
        if selected(&text) != Some(self.pack.as_str()) {
            return Err(io::Error::other("shader selection changed"));
        }

        // Do not truncate the original if storage fills up during recovery.
        let temp = current.join(format!(".shader-recovery-{}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&temp)?;
        let result = (|| {
            for line in text.split_inclusive('\n') {
                let body = line.trim_end_matches(['\r', '\n']);
                let replacement = if body.starts_with("pickedShaderPack:") {
                    "pickedShaderPack:"
                } else if body.starts_with("shaders:") {
                    "shaders:off"
                } else {
                    body
                };
                file.write_all(replacement.as_bytes())?;
                file.write_all(&line.as_bytes()[body.len()..])?;
            }
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> (ShaderCrashInfo, PathBuf) {
        let game_home = std::env::temp_dir().join(format!("kyorin-{}-{name}", std::process::id()));
        fs::create_dir(&game_home).unwrap();
        let file = game_home.join(SETTINGS);
        (
            ShaderCrashInfo {
                game_home,
                pack: "A".into(),
                detail: String::new(),
            },
            file,
        )
    }

    #[test]
    fn stale_banner_cannot_change_another_profile_or_selection() {
        let (banner, path) = fixture("stale");
        let other = banner.game_home.join("profile-2");
        fs::create_dir(&other).unwrap();
        fs::write(other.join(SETTINGS), "pickedShaderPack:A").unwrap();
        assert!(banner.disable(&other).is_err());
        assert_eq!(
            fs::read_to_string(other.join(SETTINGS)).unwrap(),
            "pickedShaderPack:A"
        );
        fs::write(&path, "pickedShaderPack:A\npickedShaderPack:B").unwrap();
        assert!(banner.disable(&banner.game_home).is_err());
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "pickedShaderPack:A\npickedShaderPack:B"
        );
        fs::remove_dir_all(banner.game_home).unwrap();
    }

    #[test]
    fn read_failure_never_replaces_settings() {
        let (banner, path) = fixture("read");
        assert!(banner.disable(&banner.game_home).is_err());
        assert!(!path.exists());
        let invalid = b"targetFps:45\npickedShaderPack:A\n#\xff";
        fs::write(&path, invalid).unwrap();
        assert!(banner.disable(&banner.game_home).is_err());
        assert_eq!(fs::read(path).unwrap(), invalid);
        fs::remove_dir_all(banner.game_home).unwrap();
    }

    #[test]
    fn disabling_preserves_unrelated_lines_and_prevents_legacy_reactivation() {
        let (banner, path) = fixture("disable");
        fs::write(
            &path,
            "targetFps:45\r\npickedShaderPack:A\r\nshaders:B\nshadersProfile:custom",
        )
        .unwrap();
        assert_eq!(active_shader_pack(&banner.game_home).as_deref(), Some("A"));
        banner.disable(&banner.game_home).unwrap();
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "targetFps:45\r\npickedShaderPack:\r\nshaders:off\nshadersProfile:custom"
        );
        assert_eq!(active_shader_pack(&banner.game_home), None);
        fs::remove_dir_all(banner.game_home).unwrap();
    }
}
