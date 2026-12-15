# Changelog

## Unreleased: Android test builds

These changes follow the [December preview](#2026-12-12-android-controls-and-launcher-preview).
Each checkpoint includes the earlier ones. The links go to test runs, not a
release. Check the APK job and artifact before installing. A green build
alone doesn't tell us whether a phone runs faster or stays cooler.

### After `4ef3b611` (source only)

- Graphics calibration measures Auto again alongside the two finalists. It
  stays on Auto unless a finalist beats that measurement by more than 3%.
  The final comparison takes two extra short blocks when both finalists run.

- A swipe in the game keeps turning the camera through the final bit of motion
  reported when you lift your finger. A tap still does not move the camera.

- With a keyboard connected, pressing Q after Ctrl+Q throws one item, not
  the whole next stack.

- The [benchmark ZIP reader](docs/android-diagnostics.md#check-a-stutter)
  now shows when terrain draw calls stop and resume after a camera change,
  even when frames keep arriving smoothly. No new APK is needed.

- Rechecking a light used to mark a whole shaft of terrain for rebuilding
  even if the light ended up exactly as it started. Now only sections that
  sample a changed light value are marked by that update.
  [How to check it](docs/parity/meshing.md#check-which-sections-rebuild-after-a-light-update).

- Short swipes in game menu lists now scroll even if Android doesn't report
  movement until you lift your finger. Lifting after a longer swipe also
  applies the last bit of movement without clicking a row.
- The camera no longer jumps when a small world touch first turns into a
  drag. Fine aiming and turning during a hold still work.
  [How to check it](docs/android-controls.md#check-the-start-of-a-camera-drag).
- A quick swipe across the world turns the camera even if Android doesn't
  report movement until the finger lifts. A small tap still doesn't turn it.
- In the settings, lifting another finger no longer makes a tap on a button
  miss. The button responds to the finger that touched it.
- The gyroscope no longer turns the world under the control hub or while
  the game is out of focus. It resumes when you return to play.
  [How to check it](docs/android-controls.md#check-the-gyroscope-under-the-control-hub).
- Hotbar Auto-Refill no longer substitutes a different potion effect or
  a different item variant that happens to share the same item type.
  [How to check it](docs/android-controls.md#check-hotbar-auto-refill).

### [`4ef3b611`](https://github.com/d1d2dopamine/kyorin/actions/runs/48958781580)

- After you return to the title screen or settings, your first tap goes to
  the row you touch, not the one you were holding when Android interrupted
  you. A chat shortcut no longer takes the first tap on the next screen.
  [How to check interrupted touches](docs/android-controls.md#check-interrupted-touches).
- A quick swipe over a settings button scrolls the list instead of pressing
  the button, even if Android reports just the start and end. Interrupting
  a slider drag leaves the slider at its last position.

### [`c905d15b`](https://github.com/d1d2dopamine/kyorin/actions/runs/48953632431)

- If Android interrupts a touch in the inventory, the next tap works without
  first dismissing the old touch. This also covers an interrupted stack split.
- Camera and joystick drags skip unrelated button checks. Terrain uploads
  stop counting work once the frame's limit is known. The upload budget and mesh
  priorities stay the same.
- The frame-time overlay finds the slowest 1% without sorting the whole
  sample window. Battery readings no longer use a charger sensor.

### [`c2e6684f`](https://github.com/d1d2dopamine/kyorin/actions/runs/48954974788)

- [Detailed benchmark](docs/android-diagnostics.md#check-a-stutter) now
  distinguishes when a scene was scheduled, when Kyorin sent the changes
  and when it saw the last reply.
- Detailed GPU timing requests stop when the recording reaches its size
  limit or the writer fails. You can start another recording with one tap.
- Sliding over custom controls no longer copies held key names at each
  movement. Gesture tests now cover the current shortcuts and joystick settings.

### [`41150624`](https://github.com/d1d2dopamine/kyorin/actions/runs/48956956050)

- If Android interrupts a press on the floating menu button, the next swipe
  turns the camera instead of moving the button or opening the menu.
- Holding and tapping an action can share the same target check within a
  frame. Moving a finger skips layout work for a closed panel.
- The menu skips hidden diagnostic labels and only copies the startup log
  while you can see it. Leaving Diagnostics doesn't cancel an export.

[Mobile design notes](docs/mobile-design-notes.md) separate open questions
about the hotbar and world selection from changes available to test.

## 2026-12-12: Android controls and launcher preview

APK source: [`2c658569`](https://github.com/d1d2dopamine/kyorin/commit/2c65856978c73da0256572e6a7e58203e8d5c52c). [Compare with `4867d865`, the previous signed dev build](https://github.com/d1d2dopamine/kyorin/compare/4867d8657e1237366c14bbaefdc28bd2225a7c13...2c65856978c73da0256572e6a7e58203e8d5c52c) (103 commits). The per-commit test APK uses a different signing path from a release build.

### Launcher

- Home, Library, Skins and Settings have separate tabs: at the bottom in portrait and at the top in landscape. Home shows the current profile and the action that makes sense next: install the game, play or try again. Edit HUD is on Home, and all eight settings categories fit in the compact landscape layout.
- The launcher has its own English and Russian setting. Changing it leaves Minecraft's language alone. The setup and sign-in screens explain which action comes next.
- Library shows files on shorter screens instead of filling the space with a toolbar. Switch folders from the folder name and use More for file actions. File name fields, confirmation and cancellation stay above the keyboard in the tested layouts.

### Touch and text

- Tap a world, saved server or LAN game once to open it. Hold a row to select it, or use **…** beside a saved world or server to edit it. If a list update replaces the entry under your thumb, lifting your finger won't open the replacement.
- A short tap on Jump or another action button leaves the camera still. Hold the button and deliberately move your finger to turn. A second finger can still look around without taking over a mining action already held by the first one.
- Swiping through the Creative item list no longer picks up an item when the swipe starts sideways. Starting a new touch after Android takes focus should no longer inherit the previous finger. These changes apply to touch, not desktop mouse clicks.
- Touch controls can fade when idle if you enable that option.
- In the [HUD editor](docs/android-controls.md), moving a control edits a draft. You can save a separate copy or leave without changing your layout, even after typing a name. An interrupted drag rolls back that movement, and ordinary taps don't move the buttons.
- Back closes the in-game keyboard before leaving the field. Obscured fields and their tap targets move above the keyboard. Quick reopen keeps the last edit in the same chat draft, repeated Enter doesn't send twice, and inserting an emoji near the chat limit keeps the existing end of the message.

### Setup and recovery

- Setup remembers whether you wanted to go straight into Minecraft or return to Home. An early loading error offers Retry again, and a failure to load setup artwork falls back to the built-in controls.
- If a prepared-resource update is interrupted, the installer can restore the previous files. Setup and ZIP import won't replace a folder recognized as a world or profile with game resources.
- Enabling launch sounds or touch feedback offers a preview. An incomplete sound repair no longer marks the sound files ready; it can be retried.

### Frame pacing and reports

- Kyorin skips obsolete terrain jobs when you leave an area or edit the same section again. It avoids repeated thumbnail work and stops asking for frames for hidden windows and some unchanged screens. FPS-limit changes count from the last actual frame wake to avoid bunching frames, and the world view uses the new screen dimensions after rotating the phone in the background.
- On Android, automatic GPU culling only tries the path it can actually use. A failed trial is remembered instead of being repeated on the next launch.
- The Android heat guard caps gameplay at 45 FPS for severe heat and 30 FPS for critical heat, provided your selected limit isn't already lower. It checks again when you return to play and keeps the previous limit if a reading fails. Hidden launcher status rows don't keep scanning sensors. A missing battery reading stays missing instead of using a CPU or skin reading in its place.
- [Benchmark](docs/android-diagnostics.md) runs five stages in a separate world, including the same flight at the beginning and the end. Detailed mode adds bounded terrain and temperature information. The result is a ZIP you can review before sharing.
- To capture your own scene, start a performance recording and use **Stop and save ZIP** when done. Time-limited recordings finish writing off the render thread. Exports distinguish a current recording from old history, keep complete sample rows and separate recordings by profile.

### Testing and known limits

- The [arm64-v8a test APK](https://github.com/d1d2dopamine/kyorin/actions/runs/48945386514) built successfully. Focused checks covered menu activation, touch gestures, recovery, export contents and layouts. This doesn't establish device performance, heat, real LAN or compatibility with every phone.
- A system-cancelled touch on an inventory slot without losing focus can still swallow the next tap. The HUD editor's Save button can be clipped at 320 dp. Reopening certain text fields after Back can put the cursor at the end instead of restoring the selection.
- A temporary per-commit test key may not match the key on your installed copy. If Android refuses an update, leave the working install in place.
