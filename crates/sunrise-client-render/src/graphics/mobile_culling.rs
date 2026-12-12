//! Only a matching pair of old Android defaults is treated as inherited.
//! There is no provenance for two deliberate Off choices in an old file.
//! Once marked, even an all-Off config is the player's choice.

pub(super) const MARKER: &str = "kyorinCullingV1";

/// Preserve unrelated keys, comments and settings-store lines byte-for-byte.
/// A downgrade can leave a different GPU choice in the old key; keep those
/// records for Graphics::parse rather than guessing which setting won.
pub(super) fn migrate(text: &str) -> Option<String> {
    if text.contains(char::REPLACEMENT_CHARACTER) {
        return None;
    }
    let mut entity = false;
    let mut particle = false;
    let mut gpu = None;
    let mut mode = None;
    let mut written = None;
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            MARKER => return None,
            "entityCulling" if matches!(value, "off" | "false") => entity = true,
            "particleCulling" if matches!(value, "off" | "false") => particle = true,
            "entityCulling" | "particleCulling" => return None,
            "gpuCulling" => gpu = Some(value),
            "gpuCullingMode" => mode = Some(value),
            "gpuCullingWritten" => written = Some(value),
            _ => {}
        }
    }
    if !entity || !particle {
        return None;
    }

    // Starling wrote the same value to all three keys. Earlier presets
    // wrote gpuCulling alone. A lone modern mode is an explicit choice.
    let inherited_gpu = matches!(
        (gpu, mode, written),
        (Some("false"), Some("false"), Some("false")) | (Some("auto" | "false"), None, None)
    );
    let mut out = String::with_capacity(text.len() + 96);
    for line in text.split_inclusive('\n') {
        let key = line.split_once(':').map(|(key, _)| key.trim());
        match key {
            Some(key @ ("entityCulling" | "particleCulling")) => {
                out.push_str(key);
                out.push_str(":async\n");
            }
            Some("gpuCulling" | "gpuCullingMode" | "gpuCullingWritten") if inherited_gpu => {}
            _ => out.push_str(line),
        }
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if inherited_gpu {
        out.push_str("gpuCullingMode:auto\ngpuCulling:auto\ngpuCullingWritten:auto\n");
    }
    out.push_str(MARKER);
    out.push_str(":true\n");
    Some(out)
}

/// Replace only the failed Auto choice, not a graphics snapshot that may
/// predate another settings store's latest save.
pub(super) fn rollback(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 96);
    for line in text.split_inclusive('\n') {
        let key = line.split_once(':').map(|(key, _)| key.trim());
        if !matches!(
            key,
            Some("gpuCulling" | "gpuCullingMode" | "gpuCullingWritten" | MARKER)
        ) {
            out.push_str(line);
        }
    }
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("gpuCullingMode:false\ngpuCulling:false\ngpuCullingWritten:false\n");
    out.push_str(MARKER);
    out.push_str(":true\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEGACY: &str = "entityCulling:off\nparticleCulling:off\n";
    const GPU: &str = "gpuCullingMode:false\ngpuCulling:false\ngpuCullingWritten:false\n";

    #[test]
    fn migrate_legacy_defaults_once_and_keep_other_stores() {
        let extra = "# custom\r\nmod:untouched:yes\r\n";
        for gpu in [GPU, "gpuCulling:auto\n", "gpuCulling:false\n"] {
            let upgraded = migrate(&format!("{extra}{LEGACY}{gpu}")).unwrap();
            assert!(upgraded.starts_with(extra));
            assert!(upgraded.contains("entityCulling:async\nparticleCulling:async\n"));
            assert!(
                upgraded.contains("gpuCullingMode:auto\ngpuCulling:auto\ngpuCullingWritten:auto\n")
            );
            assert!(migrate(&upgraded).is_none());
        }
        let manual = format!("{LEGACY}{GPU}{MARKER}:true");
        assert_eq!(migrate(&manual), None);
    }

    #[test]
    fn rollback_marks_the_profile_even_if_it_started_without_a_file() {
        for text in [
            "",
            LEGACY,
            "gpuCullingMode:auto\nmod:entry",
            "kyorinCullingV1:true\n",
        ] {
            let saved = rollback(text);
            assert!(saved.contains(GPU));
            assert_eq!(saved.matches(MARKER).count(), 1);
            assert!(migrate(&saved).is_none());
            assert_eq!(rollback(&saved), saved);
        }
    }

    #[test]
    fn keep_mixed_choices_and_uncertain_input() {
        for text in [
            "",
            "particleCulling:off",
            "entityCulling:off\nparticleCulling:sync",
            "entityCulling:async\nparticleCulling:off",
            "entityCulling:sync\nparticleCulling:off",
            "entityCulling:off\nparticleCulling:unknown",
            "entityCulling:off\nparticleCulling:off\nmod:\u{fffd}",
        ] {
            assert_eq!(migrate(text), None);
        }
        for gpu in [
            "gpuCullingMode:false\n",
            "gpuCulling:true\n",
            "gpuCullingMode:true\ngpuCulling:false\ngpuCullingWritten:true\n",
        ] {
            let upgraded = migrate(&format!("{LEGACY}{gpu}")).unwrap();
            assert!(upgraded.contains(gpu));
            assert!(!upgraded.contains("gpuCullingMode:auto"));
        }
    }
}
