# Kyorin

**Kyorin** is an independent, free and open-source Android fork of **[Starling](https://github.com/starling-client/starling)** (the native Rust Minecraft: Java Edition 26.3 client built on Sunrise), focused on:

1. **Smooth performance, frame pacing & thermal stability across all Android smartphones** — Qualcomm Adreno, ARM Mali, Samsung Xclipse, and PowerVR; 60 / 90 / 120 / 144 Hz screens; ColorOS/Realme, HyperOS/MIUI, One UI, and AOSP/Pixel; 6–16 GB RAM devices.
2. **Mobile-first touch controls & UI** — physically scaled (DPI-aware) controls, ergonomic HUD presets, responsive camera curve, and genuinely touch-native inventory, crafting, containers, and menus instead of cramped desktop-style screens.

## Key differences from upstream Starling

- Separate Android application ID (`io.github.d1d2dopamine.kyorin`) and shared storage folder (`/sdcard/Kyorin`) — installs cleanly **alongside** official Starling without touching your Starling worlds or settings.
- Own minimalist identity and update channel (`d1d2dopamine/kyorin`); does not use Starling's update, telemetry, or signing services.
- Streamlined `arm64-v8a` GitHub Actions workflow (`kyorin-android.yml`) that publishes direct-download APKs to GitHub Releases for one-tap installation directly from any phone browser.

## Installing on Android

1. Open **[Releases](https://github.com/d1d2dopamine/kyorin/releases)** in your phone's browser.
2. Tap `kyorin-*-arm64-v8a.apk` and install it.
3. All CI builds are signed with Kyorin's persistent signing key, so new builds install directly over older Kyorin builds without losing worlds or settings.

## Building in GitHub Actions

Go to **Actions → `kyorin-android` → Run workflow**:
- `profile`: `quick` for fast iteration builds, or `fast` for release-optimized FPS.
- `publish_release`: enabled by default — uploads the `.apk` straight to the `kyorin-dev` pre-release for direct phone download.

## Attribution & License

Kyorin is based on **[Starling](https://github.com/starling-client/starling)** (and the Sunrise / Horizon engine).

Licensed under the **PolyForm Shield License 1.0.0** with the **Starling Additional Terms 1.0** — see [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). All Kyorin source code is free, open, and published publicly under the same terms.
