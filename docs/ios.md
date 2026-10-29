# Horizon on iPad and iPhone

Status: builds for `aarch64-apple-ios` and packages as an unsigned IPA; **not yet run on a
device**.

## Install

1. Build the IPA on a Mac (`packaging/ios/build-ipa.sh`) or take the `Horizon-ipa` artifact of
   the iOS workflow (it runs on pushes to the `ios` branch).
2. Install it with SideStore or AltStore, which sign it with your Apple account.
3. Prepare the resources on a computer, as for the desktop game:
   `horizon-prepare --prepare --server-jar server.jar`. This needs Java 25 and Minecraft 26.3
   played once in the official launcher. Nothing from Mojang ships with the app.
4. Copy the prepared folder (`.local/horizon-client/26.3`, about 280 MB) onto the device as
   **resources** in Horizon's own folder (Files › On My iPad › Horizon) or in the game folder.

## The launcher

Horizon starts in a launcher (native UIKit, `crates/horizon-ios`), as PojavLauncher /
 Amethyst do:

- **Account**: the offline player name.
- **Game folder**: Horizon's own, or any Minecraft folder picked in Files, used in place
  (an Amethyst home plays its `instances/default`). Saves, options and logs stay there; sounds
  come from its `assets/objects`, so nothing is copied. It shows what the folder holds.
- **Version**: 26.3, the only one Horizon is.
- **Renderer**: Metal; render distance, frame rate limit and GUI scale (written to the folder's
  `options.txt` at Play).
- **Controls**: a Pojav layout from the folder's `controlmap`, its launcher's, or one
  imported; button size; hold time; haptics.
- **Quick play**: open a world or join a server at start.

Play starts the game in the same process with a command line, as the desktop launcher does.
The choices are kept in Horizon's own folder (`horizon-launcher.txt`, `game-folder.bookmark`).

## Controls

PojavLauncher's on-screen controls (`horizon-client-input/src/touch.rs`), with its default
layout or any layout file it saves (all format versions), and its gestures:

| Where | Gesture | Does |
|---|---|---|
| Playing | drag | turn the camera |
| Playing | tap | right click (use, place) |
| Playing | hold 0.4 s | hold the left button (break, attack) |
| Hotbar | tap / hold / double tap | select / drop (Q) / swap hands (F) |
| Menus | drag, tap, hold | move the cursor, left click, drag with the left button |
| Menus | two fingers | scroll |
| Anywhere | hold two fingers | show or hide the keyboard |

The keyboard also comes up by itself in chat, on signs and in books. A hardware keyboard and
mouse work as on a computer, but iOS can't lock the pointer, so turn the camera by touch.

`HORIZON_TOUCH=1` shows the controls on a desktop, with the left mouse button as a finger.

## What is different on iOS

- The game folder is the app's Documents folder (`logging::game_home`), and the working folder
  is set to it at start, since an app starts in `/`, which it can't write.
- Metal only; there is no HDR metadata, OpenGL fallback or system clipboard (copy and paste
  work inside the game).
- Code mods need a JIT, which iOS doesn't allow to apps installed this way; content mods load.
