# amethyst-shell — notes for whoever works on this next (human or AI)

## What this is

Amethyst-iOS (AngelAuraMC's PojavLauncher for iOS, GPL-3.0, taken at commit `f98c413`) cut
down into the iOS app **around a native game**. The game is a Rust binary; Amethyst is its
launcher and its touch/gamepad/keyboard/mouse controls. First user: Horizon (a Rust
Minecraft 26.3 client), in `horizon-ios` on the `ios` branch of
`a3276940-pixel/horizon-ios` (private). Meant to be reused for other games, e.g. mc-rs
(Rust Minecraft 1.20.4).

Kept from Amethyst, unchanged where possible: the launcher UI (profiles, accounts — local
and Microsoft —, game directories/instances, preferences), Pojav custom controls (layout
loading incl. version conversion, the editor, joystick, drawers), gamepad mappings,
gyro, hardware keyboard and mouse, the log view, external display.

Removed: the JVM and `JavaLauncher`, JIT enabling (AltKit, StikJIT, TrollStore), dyld
bypass and hooks, OpenGL renderers (gl4es, ANGLE, MobileGlues, Zink), the LWJGL/GLFW JNI
bridge (`input_bridge_v3.m`), Fabric/Forge/modpack installers, JRE management, version
downloading on Play.

## Layout

```
Cargo.toml, build.rs   Rust crate; build.rs compiles native/ for iOS when built on a Mac
src/lib.rs             The game-facing API (Engine, Launch, set_starter, run_app, set_grabbing)
                       and the C functions the Objective-C calls (amethyst_engine_*)
native/                Amethyst's Objective-C (was Natives/), edited as noted below
  engine.h             The C interface between the app and the game
  engine_bridge.m      Replaces input_bridge_v3.m: CallbackBridge_* -> amethyst_engine_*
  external/            Vendored AFNetworking (MIT) and DBNumberedSlider (Apache-2.0),
                       NRFileManager, ballpa1n (device model names), Apple headers
  resources/           Assets.car, icons, *.lproj translations, launch screen,
                       glfw_keycodes.plist — copied into the .app by package-ipa.sh
Info.plist.in          App Info.plist template (@NAME@, @EXECUTABLE@, @BUNDLE_ID@, ...)
package-ipa.sh         Packs a built binary into an unsigned .ipa (SideStore re-signs)
```

## How a game uses it

```rust
fn main() {
    if amethyst_shell::AVAILABLE {                 // iOS build made on a Mac
        amethyst_shell::set_starter(start);        // fn(Launch) -> Result<Box<dyn Engine>, String>
        amethyst_shell::run_app();                 // UIApplicationMain; never returns
    }
}
```

1. `amethyst_main` (native/main.m) sets up `AME_HOME` (= app Documents), instances,
   preferences, accounts, control maps, then runs UIKit with Amethyst's `SceneDelegate`.
2. Play (LauncherNavigationController `launchMinecraft:`) presents `SurfaceViewController`
   full screen. Its `launchMinecraft` resolves the profile's game folder, `chdir`s there and
   calls `amethyst_engine_launch` on the main thread with a vanilla-launcher command line:
   `<exe> --gameDir <dir> [--version <profile version>] [--username <account>]`, the
   `GameSurfaceView` (CAMetalLayer-backed; wgpu accepts it as a UiKit window handle), its
   size in pixels and pixels-per-point.
3. The starter returns an `Engine`. The display link (`CADisplayLink`, 60 or 120 Hz per the
   "max framerate" setting) calls `Engine::frame` every tick; `false` = quit → back to the
   launcher.
4. Input arrives as GLFW key codes (`key`), characters (`text`), mouse buttons 0/1/2,
   `cursor` (absolute, surface pixels, menus) and `motion` (deltas, while grabbed), `scroll`,
   `resize`.
5. The game calls `set_grabbing(true)` when it captures the pointer (in-world) and `false`
   in menus. **This is essential**: Amethyst shows a layout's `displayInGame` buttons
   (joystick, etc.) only while grabbing, and turns touch drags into look `motion` only while
   grabbing. Without it the joystick is hidden and dragging moves a menu cursor.

All calls happen on the main thread; the engine lives in a thread-local. `set_grabbing`
called from inside `frame` is safe (the app applies it asynchronously).

## Edits to Amethyst's files (search for these when merging upstream Amethyst)

- `SurfaceViewController.m`: `launchMinecraft` rewritten (engine launch, `engineFailed:`,
  `engineQuit`), display link block calls `amethyst_engine_frame`.
- `LauncherNavigationController.m`: Play goes straight to `UIKit_launchMinecraftSurfaceVC`
  (no download, no JIT wait); the old path kept as `downloadVersionForProfile:`; mod
  installer and modpack handlers show "not supported".
- `LauncherMenuViewController.m`: AltKit JIT enabling is a no-op.
- `LauncherProfilesViewController.m`, `LauncherPreferencesViewController.m`: installer and
  JRE entries removed; an iOS 26 SDK call guarded by `__IPHONE_OS_VERSION_MAX_ALLOWED`.
- `LauncherPreferences.m`: renderer list is just "Metal". `GameSurfaceView.m`: always
  CAMetalLayer.
- `main.m`: `main` → `amethyst_main`; JLI, ptrace/JIT, hooks removed.
- `ios_uikit_bridge.m/.h`: JNI functions removed.
- `MinecraftResourceDownloadTask.m/.h`: modpack download removed.
- `FileListViewController.m`: "Import from Files…" row (copies picked .json control maps /
  gamepad mappings into the list's folder).
- `authenticator/MicrosoftAuthenticator.m`: tokens fall back to
  `Library/Application Support/AccountTokens/<xuid>.plist` when the keychain refuses them
  (sideloaded / LiveContainer apps), so accounts stay logged in.
- `engine_bridge.m` also re-provides `handle_fatal_exit`, `closeGLFWWindow`,
  `callback_SurfaceViewController_touchHotbar` (hotbar taps via guiScale from options.txt).

## Building

- Needs macOS + Xcode **26 or newer** (Amethyst uses iOS 26 SDK APIs). CI:
  `sudo xcode-select -s "$(ls -d /Applications/Xcode_*.app | sort -V | tail -1)"` on
  `macos-15`.
- `build.rs` compiles every `.m`/`.c` under `native/` (except `non_darwin_utils.m`) with
  `-fobjc-arc -fmodules -fcommon` (Amethyst defines globals in headers, so `-fcommon` is
  required), links the archive with `+whole-archive` (UIKit finds `SceneDelegate` etc. by
  name only), links the frameworks and clang's `libclang_rt.ios.a` (for `@available`).
- Package: `package-ipa.sh --binary <path> --name <Name> --bundle-id <id> --version <v>
  --out <dir>`. Keep the bundle id stable so app updates keep Documents.
- On Windows/Linux the crate builds with no app (`AVAILABLE == false`); the Objective-C can
  only be checked on a Mac (CI).

## Known gaps / ideas

- No in-place external game folders (security-scoped bookmarks): instances live in
  `Documents/instances`.
- Virtual mouse / hotbar gesture use `guiScale` read from the game folder's `options.txt`
  (vanilla format); a game without one gets the auto scale.
- Text input: the on-screen keyboard sends characters via `text`, Backspace/arrows as keys.
- The news page, version list and Microsoft login still use the network as Amethyst does.

## License

`native/` is GPL-3.0 (Amethyst); a distributed app linking this crate is GPL-3.0 as a whole.
