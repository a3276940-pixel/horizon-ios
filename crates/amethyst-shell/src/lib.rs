//! Amethyst (PojavLauncher iOS) as the app around a native game: its launcher (profiles,
//! accounts, game folders, settings), Pojav's control layouts and editor, gamepad, gyro,
//! keyboard and mouse input, with the game drawing in its `GameSurfaceView`.
//!
//! A game uses it in three steps:
//! 1. [`set_starter`] with a function that starts the game from a [`Launch`];
//! 2. [`run_app`] from `main` (when [`AVAILABLE`]): the app runs, and Play calls the starter;
//! 3. the [`Engine`] it returns gets a frame per display refresh and the controls' input, and
//!    tells the app when it takes or releases the pointer with [`set_grabbing`].
//!
//! The app's Objective-C (`native/`) calls the `amethyst_engine_*` functions below
//! (`native/engine.h`).

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_void};
use std::sync::OnceLock;

/// This build has the app (iOS, built on a Mac): [`run_app`] runs it.
pub const AVAILABLE: bool = cfg!(all(target_os = "ios", amethyst_shell));

/// A running game, as the app drives it. Everything is called on the main thread.
pub trait Engine {
    /// A GLFW key went down or up.
    fn key(&mut self, glfw_key: i32, pressed: bool);
    /// A typed character (on-screen or hardware keyboard), after its key's `key` call.
    fn text(&mut self, c: char);
    /// 0 left, 1 right, 2 middle.
    fn mouse_button(&mut self, button: i32, pressed: bool);
    /// The menu pointer, in pixels of the game's surface.
    fn cursor(&mut self, x: f64, y: f64);
    /// Pointer motion while the game has it ([`set_grabbing`]), in pixels.
    fn motion(&mut self, dx: f64, dy: f64);
    /// Scroll in lines (positive y: up).
    fn scroll(&mut self, dx: f64, dy: f64);
    /// The surface's new size in pixels.
    fn resize(&mut self, width: u32, height: u32);
    /// One frame. False once the game has quit: the app goes back to its launcher.
    fn frame(&mut self) -> bool;
}

/// What the player pressed Play with.
#[derive(Clone, Debug)]
pub struct Launch {
    /// A vanilla launcher's command line: the executable, then `--gameDir <folder>` (the
    /// profile's game folder, also the current directory), `--version <profile version>` and
    /// `--username <account>` when known.
    pub args: Vec<String>,
    /// The `UIView*` to draw in: its layer is a `CAMetalLayer`.
    pub view: *mut c_void,
    /// The surface in pixels, and pixels per point.
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

impl Launch {
    /// The value after `name` in [`Launch::args`].
    pub fn arg(&self, name: &str) -> Option<&str> {
        let i = self.args.iter().position(|a| a == name)?;
        self.args.get(i + 1).map(String::as_str)
    }

    /// The app's home: its Documents folder, holding `instances/`, `controlmap/` and
    /// `accounts/`.
    pub fn home() -> Option<std::path::PathBuf> {
        std::env::var_os("AME_HOME").map(Into::into)
    }
}

/// Starts the game, or says why it can't (the app shows it to the player).
pub type Starter = fn(Launch) -> Result<Box<dyn Engine>, String>;

static STARTER: OnceLock<Starter> = OnceLock::new();

thread_local! {
    static ENGINE: RefCell<Option<Box<dyn Engine>>> = const { RefCell::new(None) };
}

/// How the game starts (before [`run_app`]). Only the first call counts.
pub fn set_starter(starter: Starter) {
    let _ = STARTER.set(starter);
}

/// Hand the process to the app (`UIApplicationMain`); it never returns.
pub fn run_app() -> ! {
    imp::run_app()
}

/// The game took (true) or released the pointer: the app shows the in-game or the menu
/// controls, as Pojav does for Minecraft's `isGrabbing`.
pub fn set_grabbing(grabbing: bool) {
    imp::set_grabbing(grabbing)
}

/// Stack a call into the game gets: more than the game ever needs.
const GAME_STACK: usize = 64 << 20;
/// Free stack below which [`on_game_stack`] switches to a fresh segment. Larger than the
/// 1 MB main thread, so a call from it always switches; a nested call already on the big
/// stack has plenty left and stays.
const RED_ZONE: usize = 32 << 20;

/// Runs `f` on a large stack, on this same thread.
///
/// iOS gives the main thread 1 MB (and under LiveContainer it is shared with the host app),
/// but the game needs desktop-sized stacks (see horizon-client's `build.rs`, which raises
/// the desktop main thread to 8 MB). The game must stay on the main thread: UIKit calls
/// need it, and wgpu's Metal surface creation (raw-window-metal's `Layer::from_ui_view`)
/// panics elsewhere. So it switches stacks instead of threads. The crash this fixes was
/// `pollster::block_on(Renderer::new(..))`, a ~52 KB frame, overflowing the 1 MB stack.
fn on_game_stack<R>(f: impl FnOnce() -> R) -> R {
    stacker::maybe_grow(RED_ZONE, GAME_STACK, f)
}

fn with_engine(f: impl FnOnce(&mut dyn Engine)) {
    on_game_stack(|| {
        ENGINE.with(|e| {
            if let Some(engine) = e.borrow_mut().as_mut() {
                f(engine.as_mut());
            }
        });
    });
}

/// # Safety
/// `argv` holds `argc` C strings; `view` stays alive while the game runs; `error` is
/// writable for `error_len` bytes. Main thread only.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn amethyst_engine_launch(
    argc: i32,
    argv: *const *const c_char,
    view: *mut c_void,
    width: u32,
    height: u32,
    scale: f32,
    error: *mut c_char,
    error_len: usize,
) -> bool {
    let args = (0..argc.max(0) as usize)
        // SAFETY: the caller passes argc valid C strings.
        .map(|i| {
            unsafe { CStr::from_ptr(*argv.add(i)) }
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let launch = Launch {
        args,
        view,
        width: width.max(1),
        height: height.max(1),
        scale: f64::from(scale),
    };
    let started = on_game_stack(|| {
        STARTER
            .get()
            .ok_or_else(|| {
                "the game registered no way to start (amethyst_shell::set_starter)".to_owned()
            })
            .and_then(|start| start(launch))
    });
    match started {
        Ok(engine) => {
            ENGINE.with(|e| *e.borrow_mut() = Some(engine));
            true
        }
        Err(e) => {
            if !error.is_null() && error_len > 0 {
                // Cut at a character boundary, so the app reads valid UTF-8.
                let mut n = e.len().min(error_len - 1);
                while !e.is_char_boundary(n) {
                    n -= 1;
                }
                // SAFETY: the caller's buffer holds error_len bytes.
                unsafe {
                    std::ptr::copy_nonoverlapping(e.as_ptr(), error.cast::<u8>(), n);
                    *error.add(n) = 0;
                }
            }
            false
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn amethyst_engine_frame() -> bool {
    let mut running = false;
    with_engine(|e| running = e.frame());
    if !running {
        // Dropping the game runs its destructors: on the big stack too.
        let engine = ENGINE.with(|e| e.borrow_mut().take());
        on_game_stack(|| drop(engine));
    }
    running
}

#[unsafe(no_mangle)]
pub extern "C" fn amethyst_engine_resize(width: u32, height: u32) {
    with_engine(|e| e.resize(width.max(1), height.max(1)));
}

#[unsafe(no_mangle)]
pub extern "C" fn amethyst_engine_key(glfw_key: i32, pressed: bool) {
    with_engine(|e| e.key(glfw_key, pressed));
}

#[unsafe(no_mangle)]
pub extern "C" fn amethyst_engine_char(codepoint: u32) {
    if let Some(c) = char::from_u32(codepoint) {
        with_engine(|e| e.text(c));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn amethyst_engine_mouse_button(button: i32, pressed: bool) {
    with_engine(|e| e.mouse_button(button, pressed));
}

#[unsafe(no_mangle)]
pub extern "C" fn amethyst_engine_cursor(x: f32, y: f32) {
    with_engine(|e| e.cursor(f64::from(x), f64::from(y)));
}

#[unsafe(no_mangle)]
pub extern "C" fn amethyst_engine_motion(dx: f32, dy: f32) {
    with_engine(|e| e.motion(f64::from(dx), f64::from(dy)));
}

#[unsafe(no_mangle)]
pub extern "C" fn amethyst_engine_scroll(dx: f32, dy: f32) {
    with_engine(|e| e.scroll(f64::from(dx), f64::from(dy)));
}

#[cfg(all(target_os = "ios", amethyst_shell))]
mod imp {
    use std::ffi::{CString, c_char};

    unsafe extern "C" {
        fn amethyst_main(argc: i32, argv: *const *const c_char) -> i32;
        fn amethyst_set_grabbing(grabbing: bool);
    }

    pub fn run_app() -> ! {
        let args: Vec<CString> = std::env::args()
            .filter_map(|a| CString::new(a).ok())
            .collect();
        let ptrs: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
        // SAFETY: argc/argv as main's; UIApplicationMain doesn't return.
        let code = unsafe { amethyst_main(ptrs.len() as i32, ptrs.as_ptr()) };
        std::process::exit(code)
    }

    pub fn set_grabbing(grabbing: bool) {
        // SAFETY: a plain C function of the app; it queues the change on the main thread.
        unsafe { amethyst_set_grabbing(grabbing) }
    }
}

#[cfg(not(all(target_os = "ios", amethyst_shell)))]
mod imp {
    pub fn run_app() -> ! {
        panic!("the Amethyst app is only built into iOS builds made on a Mac")
    }

    pub fn set_grabbing(_: bool) {}
}
