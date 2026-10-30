//! `HORIZON_VIRTUAL_DESKTOP=N`: open the game window on Windows' virtual desktop N (1 is the
//! first), so a test run doesn't come up on the desktop you're working on. The window is created
//! hidden, moved with IVirtualDesktopManager and only then shown. Nothing happens elsewhere, or
//! when the variable is unset or names a desktop that doesn't exist.

use winit::window::{Window, WindowAttributes};

/// The desktop the variable names, as an index into the desktops (0 is the first).
fn requested() -> Option<usize> {
    let n: usize = std::env::var("HORIZON_VIRTUAL_DESKTOP")
        .ok()?
        .trim()
        .parse()
        .ok()?;
    n.checked_sub(1)
}

/// The window's attributes: hidden until [`place`] has moved it.
pub fn attributes(attributes: WindowAttributes) -> WindowAttributes {
    if cfg!(windows) && requested().is_some() {
        attributes.with_visible(false).with_active(false)
    } else {
        attributes
    }
}

/// Moves a window made with [`attributes`] to the requested desktop and shows it.
pub fn place(window: &Window) {
    let Some(index) = requested() else { return };
    #[cfg(windows)]
    match hwnd(window).and_then(|h| horizon_virtual_desktop::move_to(h, index)) {
        Ok(()) => eprintln!("Horizon: window on virtual desktop {}", index + 1),
        Err(e) => eprintln!(
            "Horizon: window not moved to virtual desktop {}: {e}",
            index + 1
        ),
    }
    #[cfg(not(windows))]
    let _ = index;
    window.set_visible(true);
}

#[cfg(windows)]
fn hwnd(window: &Window) -> Result<isize, String> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().map_err(|e| e.to_string())?.as_raw() {
        RawWindowHandle::Win32(h) => Ok(h.hwnd.get()),
        _ => Err("not a Win32 window".into()),
    }
}
