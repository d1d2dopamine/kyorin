---
name: kyorin-stability
description: Triage Kyorin Android diagnostic ZIPs for crashes, hangs, interrupted saves, or sound loss after backgrounding. Use for Android lifecycle regressions and build-specific exit evidence, not frame-rate tuning.
---

# Kyorin stability triage

## Attribute an incident before patching

1. Read the ZIP in place. Check `manifest.json` for omitted/truncated files. Compare
   `source_commit`, `source_dirty`, `pid`, `start_ms` and `updated_ms` in
   `current-session.json` and `previous-session.json` with the checkout. Separate upstream
   Starling exports from Kyorin builds. Never commit archives or player logs.
2. Match records in `android-exits.json` by PID **and** plausible session interval. Check
   `collected_at_ms`: history collected at startup cannot describe a later crash in that run.
   An active export can legitimately say `clean_exit: false`. User-initiated removal, clean
   self-exit and missing memory samples do not establish an out-of-memory kill.
3. Deduplicate overlapping logs and retained `exit-*.trace-summary.txt` by timestamp and
   content across exports. Match the native BuildId before symbolizing (see
   `docs/android-diagnostics.md`). Do not attribute a retained driver trace to a later build
   just because that build exported it. Check the actual workflow for symbol availability.
4. Tie each proposed fix to a current source path and an observable reproduction. For
   `entity pass is lifted`, check `crates/sunrise-sim/src/join_seq/visibility.rs` and the
   save-admission tests before changing locking. Never bypass the save guard.

## Exercise Android sound lifecycle changes

Follow focus in `saving_client/starling.rs` and surface callbacks in `runtime/window_handler.rs`
under `crates/sunrise-client-gameplay/src/game/`. The output starts in `open_device` in
`crates/sunrise-client-render/src/audio.rs`; a focus event is not a request to start it again.

Run `cargo test --locked -p sunrise-client-render --features audio --lib audio::output_state::tests`.
On a phone, use a throwaway world with steady sound. With `pauseOnLostFocus` on and off,
open/close the notification shade, switch apps, lock/unlock, and change the output route.
Focus alone should only mute when configured. Losing the surface should always suspend output.
Listen for stuck silence or background playback and compare the latest log for repeated
`InvalidState` warnings. Report host tests separately from device observations.
