# amethyst-shell

[Amethyst](https://github.com/AngelAuraMC/Amethyst-iOS) (PojavLauncher for iOS) cut down to
the app around a **native** game: its launcher (profiles, accounts, game folders, settings),
Pojav's control layouts, editor and gamepad mappings, gyro, keyboard and mouse input. The Java
runtime, JIT, OpenGL renderers, version downloads and mod installers are gone; the game
draws with Metal in Amethyst's `GameSurfaceView` and gets a frame per display refresh.

## Using it

```toml
[target.'cfg(target_os = "ios")'.dependencies]
amethyst-shell = { path = "…/amethyst-shell" }
```

```rust
fn main() {
    if amethyst_shell::AVAILABLE {
        amethyst_shell::set_starter(start); // fn(Launch) -> Result<Box<dyn Engine>, String>
        amethyst_shell::run_app();           // never returns
    }
    // desktop main…
}
```

`Launch` carries a vanilla launcher's command line (`--gameDir`, `--version`, `--username`;
the current directory is the game folder) and the view to draw in (its layer is a
`CAMetalLayer`: wgpu takes it as a UiKit window handle). Implement `Engine` for the running
game: keys are GLFW codes (Pojav layouts store them), mouse buttons 0/1/2, positions in
pixels. Call `set_grabbing(true)` when the game captures the pointer (in-world) and `false`
in menus: the app switches between the layouts' in-game and in-menu buttons and turns
touch drags into look motion.

Package with `package-ipa.sh --binary … --name … --bundle-id … --version … --out …`.

The Objective-C only builds for iOS on a Mac (`build.rs`); elsewhere `AVAILABLE` is false.

## License

`native/` is Amethyst's code, GPL-3.0 (see `LICENSE`), with AFNetworking (MIT) and
DBNumberedSlider (Apache-2.0) vendored in `native/external`. A game that links this crate is GPL-3.0 as a
whole when distributed.
