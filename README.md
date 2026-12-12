# Kyorin

Kyorin is a native Android client for Minecraft: Java Edition 26.3, written in Rust. You can bring a Java world over from your PC, move the touch buttons to suit your grip and save a different layout for each profile.

## Get the APK

You need a 64-bit ARM phone or tablet (`arm64-v8a`) running Android 8.0 or later with Vulkan support. Connect to the internet for the first launch so Kyorin can download the game files.

- **For a direct download**, open the [Kyorin pre-release](https://github.com/d1d2dopamine/kyorin/releases/tag/kyorin-dev) and tap the `.apk` under **Assets**. Check the commit in the release notes. This build can be older than the code on this branch.
- **To test a specific change**, sign in to GitHub and open [Kyorin commit APK](https://github.com/d1d2dopamine/kyorin/actions/workflows/kyorin-commit-apk.yml). Pick a run for your commit that finished the **APK arm64** job. Quick checks don’t produce an APK. Under **Artifacts**, download `kyorin-apk-arm64-v8a-<commit>`, unzip it and install the APK. GitHub keeps these downloads for seven days.

The test app is called **Kyorin Dev**. It can sit alongside **Kyorin** and has its own game folder. Android may reject an update if two test builds use different signing keys. Keep your working copy and back up your worlds and settings before switching builds.

## First launch on this branch

1. On **Home**, tap **Sign in** if prompted. For Microsoft sign-in, use an account that owns Minecraft: Java Edition.
2. Tap **Install game**. Under **After installation**, choose **Open launcher** to return to Kyorin or **Start game** to go straight into Minecraft. Either choice starts the download.
3. If you chose **Open launcher**, tap **Play** when the download finishes. **Home** returns to the launcher’s main screen without starting the game. If a launch fails, tap **Try again**.

To use English or Russian in Kyorin without changing Minecraft’s language, open **Settings → Language**. Choose **Match game** to follow Minecraft’s language when supported.

## Your worlds and files

Tap **Profile 1** (or your current profile) on **Home** to switch profiles or choose **Create profile**. Each profile has its own worlds and settings.

- **Bring a world from your PC.** In **Home → Backups → Import world**, choose a ZIP with `level.dat` at the root or one folder down. The unpacked world must fit within 512 MiB. Use **Export world** to save a copy.
- **Browse files.** In **Library → Files**, tap the folder name to switch folders. Tick a file, then tap **More** to copy or rename it. To add a file from your phone, clear the selection and tap **Import**.
- **Change the look of the game.** Browse resource packs and shaders in **Library**. If a shader causes a crash, Kyorin can offer to disable it for that profile.

## Touch controls

Open **Home → Edit HUD** to move or resize buttons. To keep the original layout, tap **Save**, enter a name and choose **Create New Preset & Save**. If you can’t see **Save**, tap the icon at the left of the floating toolbar and choose **Save Preset (Replace / Save As...)**. See [Android controls](docs/android-controls.md) for layouts and gestures.

## Performance and reports

In **Settings → Diagnostics**, tap **Run test** next to **Benchmark**. The test takes 4 minutes and 45 seconds in a separate world, plus loading and cleanup. Change one setting at a time and compare runs under **Saved tests → Results**.

To record a slowdown in your own world, turn on **Record on Play** before launching the game. Reproduce the slowdown, then choose **Options → Diagnostics → Stop and save ZIP** in the game. The launcher’s **Export ZIP** collects existing reports. See [Android diagnostics](docs/android-diagnostics.md) for details.

See the [changelog](CHANGELOG.md) for what changed and the [mobile design notes](docs/mobile-design-notes.md) for open questions.

## Credits and license

Kyorin is an independent fork of [Starling](https://github.com/starling-client/starling) and is based on [Sunrise](https://github.com/sunrise-org/sunrise). Earlier work includes Horizon and ari's fork.

The [license](LICENSE) includes the PolyForm Shield License 1.0.0 and Sunrise Additional Terms 1.0. Earlier code and imported components retain their own licenses. See the [licensing FAQ](LICENSING.md), [Horizon license](LICENSES/MIT-Horizon.txt), [imports](LICENSES/IMPORTS) and [third-party notices](THIRD_PARTY_NOTICES.md).
