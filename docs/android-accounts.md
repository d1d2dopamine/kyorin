# Accounts on Android

Open the account button in the title screen to add or switch profiles. The choice
is kept across restarts. Remove asks for confirmation and removes only that
profile and its saved sign-in; worlds and other profiles stay in place.

- **Microsoft** uses browser device-code sign-in. Follow the
  browser's account creation link if you need a Microsoft account. Kyorin shows
  the current sign-in stage after browser authorization and keeps the result
  visible until **Done** is pressed. A Minecraft
  Java entitlement is required for authenticated Microsoft play.
- **Ely.by** accepts a username or email and password, with an optional six-digit
  two-factor code. **Log in** submits the form; **Show password** / **Hide password**
  controls only the visible password field. The code remains masked. **Register**
  opens Ely.by's registration page. This session
  joins servers configured for Ely.by authentication; it does not authenticate
  with Microsoft's session servers or grant Minecraft ownership.
- **Offline** saves a name of 1–16 ASCII letters, digits or underscores. It works
  for single player, LAN and servers that allow offline players. It has no
  registration or online authentication.

Switch profiles from the title screen before opening a world or joining a server.
The title player preview follows the selected name. While a profile is selected,
Skin Customization directs name changes to Accounts instead of editing the old
offline alias.
A failed sign-in or activation leaves the previous profile selected. Cancelling
an in-flight sign-in prevents its late completion from replacing a later choice.
**Game files** opens the resumable download for the official game files.

Profile names, UUIDs, providers and the selection are stored as metadata in the
app's private `accounts/accounts.json`. Refresh/access tokens use Kyorin's
existing Android Keystore-backed sealed store. Passwords and two-factor codes
are used for one request and are not saved. Legacy Microsoft profiles and their
existing secret keys remain readable. Equal UUIDs from different providers have
separate secret keys and account status caches.

A desktop explicitly using `STARLING_ACCOUNTS=1` uses the same menu; without a
platform keystore its sign-in secrets remain in memory for that run. Normal
launcher-managed desktop sessions keep their existing launch flow.

The provider/profile model and Ely.by protocol are adapted from Sunrise Android;
see `THIRD_PARTY_NOTICES.md`.

## Skins per profile

Options > Skin Customization chooses a skin for the profile that plays now: each
Microsoft, Ely.by and offline profile keeps its own, in `sunrise-skins.json`
beside `options.txt`. A profile that has not chosen one yet wears the skin chosen
before profiles had their own (`skin:` in `sunrise-player.txt`). The skins are
the 64x64 (or legacy 64x32) PNGs of the `skins/` folder; **Choose a File...**
imports one on a phone. On an account profile, the first choice of the cycle is
the account's own skin (Mojang's profile for Microsoft, ely.by for Ely.by),
which the title screen's player also wears.

- **Microsoft**: **Upload to Microsoft profile** sends the chosen skin and its
  arms (classic or slim) to the account's Minecraft profile, the way Sunrise
  Android's wardrobe does (`POST /minecraft/profile/skins`), so servers show it
  to every player. The PNG is written anew before it leaves the device (no text
  or other chunks of the file go with it). The profile Mojang answers with is
  kept in `accounts.json`.
- **Ely.by**: Ely.by's public API takes no uploads; **Change skin on ely.by**
  opens its skins page. The game shows the account's Ely.by skin by its name.
- **Offline**: the skin stays in this game.

Capes are not chosen here yet.

## First launch

Sign in with a Microsoft account that owns Minecraft: Java Edition. The launcher
checks for this account before it starts a game or a benchmark. Adding an
offline or Ely.by profile does not satisfy the ownership check.

Choose **Set up Kyorin** to install the game. When asked what to open after
setup, choose **Launcher** or **Game**. You can change that choice later in
launcher settings. Finish the installation before starting a
[benchmark](android-diagnostics.md#run-benchmark).
