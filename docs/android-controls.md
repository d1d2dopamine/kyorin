# Android control system

## Open a world or join a server

Tap the name of a playable world, saved server or LAN game once to open it.
To select a world or saved server without opening it, tap **…** at the right
of the row or hold the row for half a second. You can then use **Edit** or
**Delete** where available. If the list changes under your finger, lift it
and tap the entry again.

## Make your own button layout

Open **Home → Edit HUD** in the launcher. Tap a button to select it, drag
it to move it, or drag an edge or corner to resize it. **Props** changes
its appearance and actions. If the screen rotates during a drag, only that
unfinished move is cancelled.

Tap **Save** on the floating toolbar, then choose what to keep:

- **Keep the original:** Under **Option B**, enter a new preset name
  and an optional description. Tap **Create New Preset & Save** to use
  the copy. Closing the keyboard doesn't save the layout.
- **Update the current preset:** Tap **Replace & Save**. You can't
  overwrite the default preset.
- **Keep editing:** Tap **Cancel** to return to the canvas.
- **Leave without saving:** Tap **Discard & Exit**. From the canvas,
  **Back → Discard** does the same thing.

On a narrow screen (for example, 320 dp wide), **Save** can be partly
off-screen. Tap the icon at the left of the toolbar and choose
**Save Preset (Replace / Save As...)** to open the same dialog.

To copy or rename a saved preset without moving any buttons, open
**Settings → Controls** and select the preset. Tap **Copy Preset** or,
for a custom preset, **Edit (Pencil)**. Enter the name, press **Enter**,
edit the description and press **Enter** again to save.

**MCPE** and **GoyControl** keep separate presets under `controls/`.
`sunrise-touch.json` keeps the active selection.

## Aim while holding a button

A quick tap on **Jump** shouldn't turn the camera, even if your thumb
shifts slightly. To turn while jumping, use crosshair mode and enable
**Look while interacting** in the control hub's **Aiming** tab. Hold
**Jump** and slide your thumb, or aim with a second finger. The same
setting lets you drag to look while attacking, placing blocks or using
an item.

## Check the start of a camera drag

Tap an empty spot in the world and lift your finger with a small movement.
The camera should stay still. Start again and slowly drag in any direction.
The camera should pick up the drag without jumping; once moving, even small
adjustments should still turn it. In a tap-control scheme, hold your finger
on a block until mining starts, then drag. Mining should remain held while
the camera turns. A quick flick over a clear spot in the world should also
turn the camera without tapping the block under your finger.

## Check interrupted touches

These checks use the controls in the game. Keep the app open in the
background so Android resumes it instead of starting it again.

- **Title screen or settings:** Rest a finger on a button without lifting
  it. Pull down the notification shade with another finger, lift both and
  dismiss the shade. Tap a different button once. Only that button should
  respond. Try it once more by switching apps instead of opening the shade.
- **Settings list:** Flick up from a button in a long list. The list
  should scroll without changing the setting. Tap the button once to check
  that it still responds. Then hold a button with one finger, tap a blank
  spot with another finger, and lift the first. Only the original button
  should respond.
- **Slider:** Drag a slider partway, then open the notification shade with
  another finger. When you return, the slider should be where you left it,
  not at either end. A normal drag should still follow your finger.
- **Chat:** In a local world, touch a shortcut such as **/**. Switch apps
  before lifting your finger. Return, close chat without sending anything
  and tap a slot in the inventory. It should respond on the first tap.
- **Inventory:** Start holding a stack, then interrupt the touch with the
  notification shade. Returning should not split the stack. Tap a different
  slot once to check that it responds.
- **Floating menu:** Hold the floating menu button, switch apps, then come
  back and swipe across the world. The camera should turn. The menu should
  stay closed and its button should stay put.

## Check the gyroscope under the control hub

In a local world, open **Options → Controls → Touch Controls**. Turn
**Gyroscope aiming** on and **Gyro Aim-Only (Bow/Zoom)** off for this check.
Return to the world and check that tilting the phone turns the view.

Open the **H** control hub and tilt the phone again. The view behind the
panel should stay still. Close the hub: aiming should respond to new
movement without catching up on movement made while the hub was open.
Repeat with the Android notification shade: tilt the phone while the
shade is open and check that the view has not turned when you dismiss it.

## Check hotbar auto-refill

On an Android test build, join a Survival server with **Auto-Refill Hotbar**
enabled in **Options → Controls → Kyorin Mods**. Put one Splash Potion of
Healing in the selected hotbar slot. Put a Splash Potion of Harming in the
first backpack slot and another Splash Potion of Healing after it. Close the inventory and
throw the selected potion. The hotbar should refill with Healing and leave
Harming where it was. With no spare Healing, the slot should stay empty.
Ordinary blocks still refill from a matching stack of any size.

## Other control options

The control hub includes movement and joystick configuration, aiming and axis
sensitivity, virtual pointer settings, gyroscope settings, button behavior and
inventory controls. GoyControl supports custom static buttons, pass-through,
swiping, hold/toggle behavior and up to three simultaneous events. MCPE supports
joystick/crosshair, joystick/tap and D-pad schemes.

The compact Controls page keeps Kyorin's Bedrock Inventory option. On the
main title screen, H and `…` sit below the existing account button; in game they
keep their original positions. Back retains its original menu behavior.

**360-degree movement** is available in H → Controls and is off by default.
With it off, touch movement uses Java directional sectors. Swipe up or down
on a slider to scroll the pane, or drag sideways to adjust the value.

The original MCPE artwork is downloaded from a pinned manifest with size and
SHA-256 checks. These files are read as a small disk overlay even when the
prepared vanilla resource archive predates their download.

Kyorin's chat shortcuts (history, completion, cursor and paste) and touch slot
gestures remain available. Inventory Shift/Control include the control system's
latched modifiers and held custom keys. Foreground/focus changes release touch
owners through the existing input paths.

This is independent of account management. It uses the current game's settings
folder; selecting an account does not select a control preset. Legacy
`touch-layout.json` files are preserved, but are not imported into the new preset
format automatically.

See `THIRD_PARTY_NOTICES.md` for the MIT source attribution.

Physical D-pad/keypad devices can select **Input profile: D-pad / keypad** in
**Controls > Key Binds**. The profile uses the original Android directional and
numeric aliases, supports rebinding and persists in `sunrise-keypad.json`.
Keyboard is the default profile. Text fields retain ordinary text input.

**Input device** in Controls selects Auto, Touch, Keyboard & Mouse or Controller.
Auto follows the last device used; an explicit selection keeps that mode active.
This preference is saved with the touch settings. When Virtual Mouse is enabled,
**Mouse** beside Back switches menu navigation between direct touch and the
relative pointer without disabling the feature globally.

Inventory follow-up: verify and improve item disposal and creative crafting in
Kyorin's custom Bedrock Inventory. These custom inventory workflows are not
provided by copying the control layout and must be checked separately from the
vanilla inventory. The Shift modifier routes slot taps through the normal
quick-move handler; scrollbar tracks retain direct dragging.

Text input uses Kyorin's shared focused-field/IME route. Fields with a
TextMirror adapter retain full text/selection synchronization; other fields
use the native Android
keyboard through focused-widget reports and the regular text event handlers. Custom mod interfaces must
expose text focus and handle text events; painting a box alone does not register
a text input. Back belongs to an open server dialog, including dialogs that
disallow closing, and cannot open the pause menu underneath it.

Android text fields reopen the keyboard on each explicit tap, including floating
keyboards hidden with Back. `EditBox` reports its focused bounds through
`preedit::report_field`; custom widgets can use that same contract and handle
normal screen text events, without adding their screen to a touch allowlist.
The focus report expires every frame. Full TextMirror adapters still provide
selection and composition synchronization for supported fields.

**H > Recommended > Keyboard Button** optionally adds **Keys** beside Mouse/Back in
menus (off by default). It is a manual shortcut; automatic field activation does
not depend on it.
