# Kyorin

Kyorin is a native Android client for Minecraft: Java Edition 26.3, written in Rust. You can bring a Java world over from your PC, move the touch buttons to suit your grip and save a different layout for each profile.

## Get the APK

You need a 64-bit ARM phone or tablet (`arm64-v8a`) running Android 8.0 or later with Vulkan support. Connect to the internet for the first launch so Kyorin can download the game files.

- **For a direct download**, open the [Kyorin pre-release](https://github.com/d1d2dopamine/kyorin/releases/tag/kyorin-dev) and tap the `.apk` under **Assets**. Check the commit in the release notes. This build can be older than the code on this branch.
- **To test a specific change**, sign in to GitHub and open [Kyorin commit APK](https://github.com/d1d2dopamine/kyorin/actions/workflows/kyorin-commit-apk.yml). Choose a successful build for your branch and check the commit ID. Under **Artifacts**, download `kyorin-apk-arm64-v8a-<commit>`, unzip it and install the APK. GitHub keeps these artifacts for seven days.

The Actions APK installs as **Kyorin Dev**. It can sit alongside **Kyorin**, with its own game folder. Test builds can use different signing keys, so Android may refuse to install one over another. **Export your worlds and back up your settings before uninstalling.**

## First launch on this branch

1. Open Kyorin and select a profile. For Microsoft sign-in, use an account that owns Minecraft: Java Edition.
2. Tap **Set up Kyorin**. Choose whether to open the game or return to the launcher after setup. Let the download finish.
3. If you return to the launcher, tap **Play**. To rearrange the touch buttons, open **Settings > Controls** and copy a preset before editing it.

## What to try on this branch

- **Move a world to your phone.** On the launcher home screen, choose **Import world** and select a ZIP. The world must fit within 512 MiB when unpacked. Put `level.dat` at the root of the ZIP or one folder down. Use **Export world** to save a copy elsewhere.
- **Try a different look.** Browse resource packs and shaders in the launcher. If a shader causes a crash, the launcher can offer to disable it for that profile.
- **Compare graphics settings.** After setup, tap **Benchmark**. Five scenes run for 4 minutes and 45 seconds in a separate world. The last scene repeats the first 45 seconds of the opening flight. Compare the frame times to see how they change as the phone warms up. Find the ZIP under **Settings > Diagnostics > Saved benchmarks**. Change one setting at a time and repeat the test on the same device.

## Credits and license

Kyorin is an independent fork of [Starling](https://github.com/starling-client/starling) and is based on [Sunrise](https://github.com/sunrise-org/sunrise). Earlier work includes Horizon and ari's fork.

The [license](LICENSE) includes the PolyForm Shield License 1.0.0 and Sunrise Additional Terms 1.0. Earlier code and imported components retain their own licenses. See the [licensing FAQ](LICENSING.md), [Horizon license](LICENSES/MIT-Horizon.txt), [imports](LICENSES/IMPORTS) and [third-party notices](THIRD_PARTY_NOTICES.md).
