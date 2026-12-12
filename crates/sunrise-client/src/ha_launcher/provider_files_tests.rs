use super::*;

#[test]
fn shared_profile_is_the_source_not_the_provider_destination() {
    let dir = tempfile::tempdir().unwrap();
    let private = dir.path().join("private");
    let shared = dir.path().join("shared");
    let profile = shared.join("profiles/profile-7");
    fs::create_dir_all(profile.join("saves/Example")).unwrap();
    fs::create_dir_all(private.join("updates")).unwrap();
    fs::create_dir_all(shared.join("updates")).unwrap();
    fs::write(shared.join("updates/personal.txt"), "keep").unwrap();
    fs::write(private.join("android-launcher.json"), "stale").unwrap();
    fs::write(shared.join("android-launcher.json"), r#"{"profile":7}"#).unwrap();
    fs::write(profile.join("options.txt"), "active").unwrap();
    fs::write(profile.join("saves/Example/level.dat"), "level").unwrap();
    let world = export_world_zip(&private, &profile, "Example").unwrap();
    let config = export_config_zip(&private, &shared, &profile).unwrap();
    assert!(!shared.join("exports").exists());
    for (name, entry, expected) in [
        (&world, "Example/level.dat", "level"),
        (&config, "game/options.txt", "active"),
        (
            &config,
            "launcher/android-launcher.json",
            r#"{"profile":7}"#,
        ),
    ] {
        let file = fs::File::open(private.join("exports").join(name)).unwrap();
        let mut archive = ZipArchive::new(file).unwrap();
        let mut data = String::new();
        archive
            .by_name(entry)
            .unwrap()
            .read_to_string(&mut data)
            .unwrap();
        assert_eq!(data, expected);
    }
    let mut release = Release {
        version: String::from("1.0"),
        name: String::from("kyorin.apk"),
        url: String::from("https://example.invalid/kyorin.apk"),
        size: 3,
        sha256: Some(format!("{:x}", Sha256::digest(b"new"))),
    };
    let updates = private.join("updates");
    fs::write(updates.join("kyorin.apk"), "old").unwrap();
    fs::write(updates.join("kyorin.apk.part"), "unrelated").unwrap();
    let name = store_update(&private, &release, &b"new"[..]).unwrap();
    assert_ne!(name, "kyorin.apk");
    assert_eq!(fs::read(updates.join(&name)).unwrap(), b"new");
    assert_eq!(store_update(&private, &release, &b"new"[..]).unwrap(), name);
    release.sha256 = Some("wrong".into());
    assert!(store_update(&private, &release, &b"bad"[..]).is_err());
    assert_eq!(fs::read_dir(&updates).unwrap().count(), 3);
    assert_eq!(fs::read(updates.join("kyorin.apk")).unwrap(), b"old");
    assert_eq!(
        fs::read(updates.join("kyorin.apk.part")).unwrap(),
        b"unrelated"
    );
    assert_eq!(
        fs::read(shared.join("updates/personal.txt")).unwrap(),
        b"keep"
    );
}

fn backup(entries: &[(&str, &[u8])]) -> fs::File {
    let mut zip = ZipWriter::new(tempfile::tempfile().unwrap());
    for (name, data) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap()
}

const META: (&str, &[u8]) = (
    "kyorin-config-backup.json",
    br#"{"format":"kyorin-config-backup","version":1}"#,
);
const OPTIONS: (&str, &[u8]) = ("game/options.txt", b"CHANGED");

#[test]
fn invalid_late_entry_never_mutates_the_first_file() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join("options.txt"), "ORIGINAL").unwrap();
    let big = vec![0; 16 * 1024 * 1024];
    for entry in [
        ("game/sunrise-extras.txt", big.as_slice()),
        ("game/controls/mcpe/../bad.json", &b"{}"[..]),
        ("game/controls/mcpe/item.json", &b"bad json"[..]),
        ("launcher/android-launcher.json", &b"[]"[..]),
        ("game/not-a-setting.txt", &b"bad"[..]),
    ] {
        let zip = backup(&[META, OPTIONS, entry]);
        assert!(
            import_config_zip(zip, dir, dir, 7, || panic!("invalid data reached commit")).is_err()
        );
        assert_eq!(fs::read(dir.join("options.txt")).unwrap(), b"ORIGINAL");
    }
    let zip = backup(&[
        META,
        OPTIONS,
        ("game/controls/mcpe/a.json", b"{}"),
        ("game/controls/mcpe/A.json", b"{}"),
    ]);
    assert!(import_config_zip(zip, dir, dir, 7, || true).is_err());
    let zip = backup(&[(META.0, br#"{"version":1}"#), OPTIONS]);
    assert!(import_config_zip(zip, dir, dir, 7, || true).is_err());
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}

#[test]
fn cancel_or_real_late_rename_failure_rolls_back_old_and_new_files() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let last = dir.join("sunrise-mods.txt");
    fs::write(dir.join("options.txt"), "ORIGINAL").unwrap();
    for cancel in [true, false] {
        let zip = backup(&[
            META,
            OPTIONS,
            ("game/sunrise-extras.txt", b"new"),
            ("game/sunrise-mods.txt", b"last"),
        ]);
        let result = import_config_zip(zip, dir, dir, 7, || {
            if !cancel {
                // A competing file wins the final publish after all staging succeeded.
                fs::write(&last, "OTHER").unwrap();
            }
            !cancel
        });
        assert!(result.is_err());
        assert_eq!(fs::read(dir.join("options.txt")).unwrap(), b"ORIGINAL");
        assert!(!dir.join("sunrise-extras.txt").exists());
        if !cancel {
            assert_eq!(fs::read(&last).unwrap(), b"OTHER");
        }
        assert_eq!(
            fs::read_dir(dir).unwrap().count(),
            if cancel { 1 } else { 2 }
        );
    }
}

#[test]
fn settings_round_trip_stays_in_the_selected_profile() {
    let root = tempfile::tempdir().unwrap();
    let private = root.path().join("private");
    let shared = root.path().join("shared");
    let game = shared.join("profiles/profile-7");
    fs::create_dir_all(game.join("controls/mcpe")).unwrap();
    fs::write(
        shared.join("android-launcher.json"),
        br#"{"profile":2,"mute_launcher_sounds":true,"kyorin_launcher_migrated":true}"#,
    )
    .unwrap();
    fs::write(game.join("controls/mcpe/preset.json"), "{}").unwrap();
    fs::write(game.join("controls/mcpe/README"), "ignored").unwrap();
    fs::write(game.join("options.txt"), "CURRENT").unwrap();
    let name = export_config_zip(&private, &shared, &game).unwrap();
    fs::write(shared.join("android-launcher.json"), br#"{"profile":7}"#).unwrap();
    fs::write(game.join("options.txt"), "OTHER").unwrap();
    let zip = fs::File::open(private.join("exports").join(name)).unwrap();
    assert_eq!(
        import_config_zip(zip, &shared, &game, 7, || true).unwrap(),
        3
    );
    let path = shared.join("android-launcher.json");
    let settings: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(settings["profile"], 7);
    assert_eq!(settings["mute_launcher_sounds"], true);
    assert_eq!(fs::read(game.join("options.txt")).unwrap(), b"CURRENT");
    assert!(!private.join("android-launcher.json").exists());
}

#[test]
fn old_control_extras_are_not_restored() {
    let dir = tempfile::tempdir().unwrap();
    let zip = backup(&[
        META,
        OPTIONS,
        ("game/controls/goycontrol/old.partial", b"unfinished"),
    ]);
    assert_eq!(
        import_config_zip(zip, dir.path(), dir.path(), 0, || true).unwrap(),
        1
    );
    assert!(!dir.path().join("controls").exists());
}

#[cfg(unix)]
#[test]
fn linked_layout_directory_fails_before_publication() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(other.path(), dir.path().join("controls")).unwrap();
    let zip = backup(&[META, OPTIONS, ("game/controls/mcpe/item.json", b"{}")]);
    assert!(import_config_zip(zip, dir.path(), dir.path(), 0, || true).is_err());
    assert!(!dir.path().join("options.txt").exists());
    assert_eq!(fs::read_dir(other.path()).unwrap().count(), 0);
}

#[test]
fn nested_world_data_is_included_or_the_entire_export_fails() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path().join("game");
    let private = dir.path().join("private");
    let world = game.join("saves/Test");
    let function = "datapacks/demo/data/demo/function/a/b/c/d/e/f/g/h/logic.mcfunction";
    fs::create_dir_all(world.join(function).parent().unwrap()).unwrap();
    fs::write(world.join("level.dat"), "level").unwrap();
    fs::write(world.join(function), "logic").unwrap();
    let name = export_world_zip(&private, &game, "Test").unwrap();
    let exports = private.join("exports");
    let mut zip = ZipArchive::new(fs::File::open(exports.join(&name)).unwrap()).unwrap();
    assert_eq!(zip.len(), 2);
    let mut data = String::new();
    zip.by_name(&format!("Test/{function}"))
        .unwrap()
        .read_to_string(&mut data)
        .unwrap();
    assert_eq!(data, "logic");
    let too_deep = world.join("d/".repeat(65)).join("payload");
    fs::create_dir_all(too_deep.parent().unwrap()).unwrap();
    fs::write(&too_deep, "keep").unwrap();
    assert!(export_world_zip(&private, &game, "Test").is_err());
    assert_eq!(fs::read(&too_deep).unwrap(), b"keep");
    assert_eq!(fs::read_dir(&exports).unwrap().count(), 1);
    assert!(exports.join(name).is_file());
}
