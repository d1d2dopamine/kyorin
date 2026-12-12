---
name: kyorin-android-ci
description: Use before pushing Kyorin Android changes or when diagnosing Android arm64-v8a build and workflow failures in GitHub Actions.
---

# Kyorin Android pre-push and CI checklist

## Local fast checks (run before push)

```sh
python3 tools/check_public_tree.py
python3 packaging/android/test_kyorin.py
python3 packaging/android/build_apk.py --abi arm64-v8a --profile quick --check
```

Standalone Rust host tests (no full Android NDK build required):

```sh
out=$(mktemp -d)
rustc --edition 2024 --test crates/sunrise-client/src/mobile_performance.rs -o "$out/mobile-tests" && "$out/mobile-tests"
rustc --edition 2024 --test crates/sunrise-client/src/ha_launcher/journal_layout.rs -o "$out/kyorin-layout" && "$out/kyorin-layout"
```

When Rust toolchain is installed, also check the crate you edited (`cargo check -p <crate>`) and run targeted unit tests (`cargo test -p <crate> --lib <module>::tests`).

## Known Kyorin Android pitfalls

- **Platform gates (`#[cfg(target_os = "android")]`).** Guard Android-only imports, modules, JNI helpers, and calls consistently so both host tests and `aarch64-linux-android` builds compile cleanly.
- **`zip` crate (`9.1.3`).** `ZipFile::enclosed_name()` returns `Option<PathBuf>`, not `Option<&Path>`. Always validate against Zip Slip before extracting user archives.
- **Public tree allowlist.** `tools/check_public_tree.py` rejects `.java` files unless explicitly listed in `ORIGINAL_ANDROID` (or `ORIGINAL_JDK_TOOLS`), and rejects Mojang artifacts or removed commercial paths. Update the allowlist only for genuine original Android wrapper classes.
- **Private fields & cross-crate visibility.** Confirm visibility (`pub(crate)` / `pub`) when calling across `sunrise-client`, `sunrise-client-gameplay`, `sunrise-client-render`, and `sunrise-gameplay-common` (for example `android::thermal_status()` and `Touch.slots`).
- **Release signing is hands-off.** Never modify release signing configuration, keystore handling, or `.github/workflows/kyorin-android.yml` release-publishing logic unless explicitly requested.
- **Avoid CI storms.** `.github/workflows/kyorin-commit-apk.yml` triggers an `arm64-v8a` APK matrix build for each commit pushed to `kyorin`, `perf/**`, and `roadmap/**`. Keep commits clean, cohesive, and verified locally before pushing instead of pushing tiny trial-and-error fixup chains.

## Debugging red CI runs

- Inspect failing runs via `gh run list --limit 10` and `gh run view <run-id> --log-failed` (or use the `gh-fix-ci` skill).
- Fix all compile errors in one pass and audit sibling call sites with `variant-analysis` before pushing again.
