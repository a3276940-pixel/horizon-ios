//! Horizon inside the Amethyst app (`amethyst-shell`): Play hands over a vanilla launcher's
//! command line and the app's view; this finds the game's resources, makes the view a
//! [`Window`](crate::host::Window) and starts the game the client registered.

use crate::host::EmbeddedWindow;
use amethyst_shell::Launch;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use winit::dpi::PhysicalSize;

pub use amethyst_shell::Engine;

/// This build runs inside the Amethyst app.
pub const AMETHYST: bool = amethyst_shell::AVAILABLE;

/// How the client starts: its command line and the app's view as a window.
pub type Starter = fn(Vec<String>, Arc<EmbeddedWindow>) -> Result<Box<dyn Engine>, String>;

static GAME: OnceLock<Starter> = OnceLock::new();

/// The client says how to start it (before [`run_app`]).
pub fn set_starter(starter: Starter) {
    let _ = GAME.set(starter);
    amethyst_shell::set_starter(start);
}

/// Hand the process to the Amethyst app.
pub fn run_app() -> ! {
    amethyst_shell::run_app()
}

fn start(launch: Launch) -> Result<Box<dyn Engine>, String> {
    let game_dir = launch
        .arg("--gameDir")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .ok_or("no game folder")?;
    // The client's home (options, saves, logs) is the profile's game folder.
    // SAFETY: on the main thread, before the game starts any thread.
    unsafe { std::env::set_var("HORIZON_HOME", &game_dir) };

    let resources = resources(&game_dir).ok_or_else(|| {
        let home = Launch::home().unwrap_or_default();
        format!(
            "No game resources: copy the resources folder horizon-prepare makes (on a computer \
             with Java 25) to {} or {}.",
            game_dir.join("resources").display(),
            home.join("resources").display()
        )
    })?;
    // The client reads its options without a program name first.
    let mut args = vec![
        "--resources".to_owned(),
        resources.to_string_lossy().into_owned(),
    ];
    if let Some(name) = launch.arg("--username") {
        args.extend(["--name".to_owned(), name.to_owned()]);
    }

    let window = Arc::new(EmbeddedWindow::new(
        launch.view as usize,
        PhysicalSize::new(launch.width, launch.height),
        launch.scale,
    ));
    window.set_on_grab(Box::new(amethyst_shell::set_grabbing));
    let game = GAME.get().ok_or("the client registered no way to start")?;
    game(args, window)
}

/// The prepared resources: in the game folder, else in the app's Documents.
fn resources(game_dir: &Path) -> Option<PathBuf> {
    [Some(game_dir.to_owned()), Launch::home()]
        .into_iter()
        .flatten()
        .map(|dir| dir.join("resources"))
        .find(|dir| dir.is_dir())
}
