//! The C interface the Amethyst-based iOS app calls: it starts the game with a command line
//! and a view to draw in (its `GameSurfaceView`), calls [`horizon_frame`] from its display
//! link, and forwards the input Pojav's controls make (`CallbackBridge_*` in Amethyst, GLFW
//! key codes and mouse events). The game registers how it starts ([`set_starter`]); the app
//! learns when the game takes the pointer through the callback it sets.

use crate::host::EmbeddedWindow;
use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_void};
use std::sync::Arc;
use winit::dpi::PhysicalSize;

/// A running game, as the app drives it.
pub trait Engine {
    /// A GLFW key went down or up.
    fn key(&mut self, glfw_key: i32, pressed: bool);
    /// A typed character (the on-screen keyboard).
    fn text(&mut self, c: char);
    /// 0 left, 1 right, 2 middle.
    fn mouse_button(&mut self, button: i32, pressed: bool);
    /// The menu cursor, in pixels.
    fn cursor(&mut self, x: f64, y: f64);
    /// Pointer motion while the game has it, in pixels.
    fn motion(&mut self, dx: f64, dy: f64);
    /// Scroll in lines (positive y: up).
    fn scroll(&mut self, dx: f64, dy: f64);
    /// The view's new size in pixels.
    fn resize(&mut self, width: u32, height: u32);
    /// One frame. False once the game has quit.
    fn frame(&mut self) -> bool;
}

/// How the game starts: its command line and the view's window.
/// This build runs inside the Amethyst app (iOS with its sources compiled in).
pub const AMETHYST: bool = cfg!(all(target_os = "ios", horizon_amethyst));

pub type Starter = fn(Vec<String>, Arc<EmbeddedWindow>) -> Result<Box<dyn Engine>, String>;

thread_local! {
    static STARTER: RefCell<Option<Starter>> = const { RefCell::new(None) };
    static ENGINE: RefCell<Option<Box<dyn Engine>>> = const { RefCell::new(None) };
    static GRAB: RefCell<Option<extern "C" fn(bool)>> = const { RefCell::new(None) };
}

/// The game says how to start it (before the app runs).
pub fn set_starter(starter: Starter) {
    STARTER.with(|s| *s.borrow_mut() = Some(starter));
}

fn with_engine(f: impl FnOnce(&mut dyn Engine)) {
    ENGINE.with(|e| {
        if let Some(engine) = e.borrow_mut().as_mut() {
            f(engine.as_mut());
        }
    });
}

/// Start the game drawing in `view` (a `UIView*`), `width` x `height` pixels at `scale`
/// pixels per point, with `argc` arguments. Writes a message into `error` and returns false
/// if it can't.
///
/// # Safety
/// `argv` holds `argc` C strings; `view` stays alive while the game runs; `error` is
/// writable for `error_len` bytes. Main thread only.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn horizon_launch(
    argc: i32,
    argv: *const *const c_char,
    view: *mut c_void,
    width: u32,
    height: u32,
    scale: f32,
    error: *mut c_char,
    error_len: usize,
) -> bool {
    let args: Vec<String> = (0..argc.max(0) as usize)
        // SAFETY: the caller passes argc valid C strings.
        .map(|i| unsafe { CStr::from_ptr(*argv.add(i)) }.to_string_lossy().into_owned())
        .collect();
    let window = Arc::new(EmbeddedWindow::new(
        view as usize,
        PhysicalSize::new(width.max(1), height.max(1)),
        f64::from(scale),
    ));
    window.set_on_grab(Box::new(|grab| {
        GRAB.with(|g| {
            if let Some(cb) = *g.borrow() {
                cb(grab);
            }
        })
    }));
    let started = STARTER
        .with(|s| *s.borrow())
        .ok_or_else(|| "the game registered no way to start".to_owned())
        .and_then(|start| start(args, window));
    match started {
        Ok(engine) => {
            ENGINE.with(|e| *e.borrow_mut() = Some(engine));
            true
        }
        Err(e) => {
            if !error.is_null() && error_len > 0 {
                let n = e.len().min(error_len - 1);
                // SAFETY: the caller's buffer holds error_len bytes.
                unsafe {
                    std::ptr::copy_nonoverlapping(e.as_ptr(), error as *mut u8, n);
                    *error.add(n) = 0;
                }
            }
            false
        }
    }
}

/// The app is told whether the game has the pointer (Pojav's `isGrabbing`).
#[unsafe(no_mangle)]
pub extern "C" fn horizon_set_grab_callback(callback: extern "C" fn(bool)) {
    GRAB.with(|g| *g.borrow_mut() = Some(callback));
}

/// One frame (from the display link). False once the game has quit.
#[unsafe(no_mangle)]
pub extern "C" fn horizon_frame() -> bool {
    let mut running = false;
    with_engine(|e| running = e.frame());
    if !running {
        ENGINE.with(|e| e.borrow_mut().take());
    }
    running
}

#[unsafe(no_mangle)]
pub extern "C" fn horizon_resize(width: u32, height: u32) {
    with_engine(|e| e.resize(width, height));
}

#[unsafe(no_mangle)]
pub extern "C" fn horizon_key(glfw_key: i32, pressed: bool) {
    with_engine(|e| e.key(glfw_key, pressed));
}

#[unsafe(no_mangle)]
pub extern "C" fn horizon_char(codepoint: u32) {
    if let Some(c) = char::from_u32(codepoint) {
        with_engine(|e| e.text(c));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn horizon_mouse_button(button: i32, pressed: bool) {
    with_engine(|e| e.mouse_button(button, pressed));
}

#[unsafe(no_mangle)]
pub extern "C" fn horizon_cursor(x: f32, y: f32) {
    with_engine(|e| e.cursor(f64::from(x), f64::from(y)));
}

#[unsafe(no_mangle)]
pub extern "C" fn horizon_motion(dx: f32, dy: f32) {
    with_engine(|e| e.motion(f64::from(dx), f64::from(dy)));
}

#[unsafe(no_mangle)]
pub extern "C" fn horizon_scroll(dx: f32, dy: f32) {
    with_engine(|e| e.scroll(f64::from(dx), f64::from(dy)));
}

/// Hand the process to the Amethyst app (`UIApplicationMain` with its delegate). It starts
/// the game through [`horizon_launch`] when the player presses Play.
pub fn run_app() -> ! {
    imp::run_app()
}

#[cfg(all(target_os = "ios", horizon_amethyst))]
mod imp {
    unsafe extern "C" {
        fn amethyst_main(argc: i32, argv: *const *const std::ffi::c_char) -> i32;
    }
    pub fn run_app() -> ! {
        let args: Vec<std::ffi::CString> = std::env::args()
            .filter_map(|a| std::ffi::CString::new(a).ok())
            .collect();
        let ptrs: Vec<*const std::ffi::c_char> = args.iter().map(|a| a.as_ptr()).collect();
        // SAFETY: argc/argv as main's; UIApplicationMain never returns.
        let code = unsafe { amethyst_main(ptrs.len() as i32, ptrs.as_ptr()) };
        std::process::exit(code)
    }
}

#[cfg(not(all(target_os = "ios", horizon_amethyst)))]
mod imp {
    pub fn run_app() -> ! {
        panic!("the Amethyst app is only linked into iOS builds")
    }
}
