//! What the game needs from whoever runs it: winit's event loop and windows on a desktop, or
//! an app that embeds the game (the Amethyst-based iOS app) and hands it a view to draw in,
//! its frames and its input. The game takes a [`Host`] and a [`Window`] instead of winit's
//! types, so the same code runs either way.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use winit::dpi::{PhysicalPosition, PhysicalSize, Position};
use winit::error::ExternalError;
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::monitor::MonitorHandle;
use winit::raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, UiKitDisplayHandle, UiKitWindowHandle, WindowHandle,
};
use winit::window::{Cursor, CursorGrabMode, Fullscreen, WindowAttributes, WindowId};

/// The event loop, as the game uses it.
pub trait Host {
    fn exit(&self);
    fn set_control_flow(&self, flow: ControlFlow);
    fn create_window(&self, attributes: WindowAttributes) -> Result<Window, String>;
}

impl Host for ActiveEventLoop {
    fn exit(&self) {
        ActiveEventLoop::exit(self);
    }
    fn set_control_flow(&self, flow: ControlFlow) {
        ActiveEventLoop::set_control_flow(self, flow);
    }
    fn create_window(&self, attributes: WindowAttributes) -> Result<Window, String> {
        ActiveEventLoop::create_window(self, attributes)
            .map(Window::Winit)
            .map_err(|e| e.to_string())
    }
}

/// A window: winit's, or a view an embedding app gave the game.
pub enum Window {
    Winit(winit::window::Window),
    Embedded(std::sync::Arc<EmbeddedWindow>),
}

impl std::fmt::Debug for Window {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Window::Winit(window) => window.fmt(f),
            Window::Embedded(_) => f.write_str("Window::Embedded"),
        }
    }
}

/// A view of the embedding app (a `UIView`), its size kept current by the app.
pub struct EmbeddedWindow {
    /// The `UIView*`, as an address (the view outlives the game).
    view: usize,
    width: AtomicU32,
    height: AtomicU32,
    /// Pixels per point, as f32 bits.
    scale: AtomicU32,
    redraw: AtomicBool,
    /// The game wants the pointer (the app shows its in-game controls, Pojav's `isGrabbing`).
    grabbed: AtomicBool,
    /// Called when the game takes or lets go of the pointer.
    on_grab: Mutex<Option<Box<dyn Fn(bool) + Send>>>,
}

impl EmbeddedWindow {
    pub fn new(view: usize, size: PhysicalSize<u32>, scale: f64) -> EmbeddedWindow {
        EmbeddedWindow {
            view,
            width: AtomicU32::new(size.width),
            height: AtomicU32::new(size.height),
            scale: AtomicU32::new((scale as f32).to_bits()),
            redraw: AtomicBool::new(true),
            grabbed: AtomicBool::new(false),
            on_grab: Mutex::new(None),
        }
    }
    pub fn set_size(&self, size: PhysicalSize<u32>) {
        self.width.store(size.width, Ordering::Relaxed);
        self.height.store(size.height, Ordering::Relaxed);
    }
    pub fn size(&self) -> PhysicalSize<u32> {
        PhysicalSize::new(
            self.width.load(Ordering::Relaxed),
            self.height.load(Ordering::Relaxed),
        )
    }
    pub fn set_on_grab(&self, f: Box<dyn Fn(bool) + Send>) {
        if let Ok(mut g) = self.on_grab.lock() {
            *g = Some(f);
        }
    }
    /// A redraw was asked for since the last call.
    pub fn take_redraw(&self) -> bool {
        self.redraw.swap(false, Ordering::Relaxed)
    }
    pub fn grabbed(&self) -> bool {
        self.grabbed.load(Ordering::Relaxed)
    }
}

/// The id every embedded window has (there is only one).
fn embedded_id() -> WindowId {
    // A placeholder: embedded windows are never compared with winit's.
    WindowId::dummy()
}

impl Window {
    pub fn default_attributes() -> WindowAttributes {
        winit::window::Window::default_attributes()
    }
    pub fn embedded(&self) -> Option<&EmbeddedWindow> {
        match self {
            Window::Embedded(e) => Some(e.as_ref()),
            Window::Winit(_) => None,
        }
    }
    pub fn winit(&self) -> Option<&winit::window::Window> {
        match self {
            Window::Winit(w) => Some(w),
            Window::Embedded(_) => None,
        }
    }
    pub fn id(&self) -> WindowId {
        match self {
            Window::Winit(w) => w.id(),
            Window::Embedded(_) => embedded_id(),
        }
    }
    pub fn inner_size(&self) -> PhysicalSize<u32> {
        match self {
            Window::Winit(w) => w.inner_size(),
            Window::Embedded(e) => e.size(),
        }
    }
    pub fn outer_size(&self) -> PhysicalSize<u32> {
        match self {
            Window::Winit(w) => w.outer_size(),
            Window::Embedded(e) => e.size(),
        }
    }
    pub fn scale_factor(&self) -> f64 {
        match self {
            Window::Winit(w) => w.scale_factor(),
            Window::Embedded(e) => f32::from_bits(e.scale.load(Ordering::Relaxed)) as f64,
        }
    }
    pub fn request_redraw(&self) {
        match self {
            Window::Winit(w) => w.request_redraw(),
            Window::Embedded(e) => e.redraw.store(true, Ordering::Relaxed),
        }
    }
    pub fn set_cursor_grab(&self, mode: CursorGrabMode) -> Result<(), ExternalError> {
        match self {
            Window::Winit(w) => w.set_cursor_grab(mode),
            Window::Embedded(e) => {
                let grab = mode != CursorGrabMode::None;
                if e.grabbed.swap(grab, Ordering::Relaxed) != grab {
                    if let Ok(f) = e.on_grab.lock() {
                        if let Some(f) = f.as_ref() {
                            f(grab);
                        }
                    }
                }
                Ok(())
            }
        }
    }
    pub fn set_cursor_visible(&self, visible: bool) {
        if let Window::Winit(w) = self {
            w.set_cursor_visible(visible);
        }
    }
    pub fn set_cursor_position<P: Into<Position>>(&self, position: P) -> Result<(), ExternalError> {
        match self {
            Window::Winit(w) => w.set_cursor_position(position),
            // No pointer to move: the app's controls stand in for it.
            Window::Embedded(_) => Ok(()),
        }
    }
    pub fn set_cursor(&self, cursor: impl Into<Cursor>) {
        if let Window::Winit(w) = self {
            w.set_cursor(cursor);
        }
    }
    pub fn set_fullscreen(&self, fullscreen: Option<Fullscreen>) {
        if let Window::Winit(w) = self {
            w.set_fullscreen(fullscreen);
        }
    }
    pub fn fullscreen(&self) -> Option<Fullscreen> {
        match self {
            Window::Winit(w) => w.fullscreen(),
            Window::Embedded(_) => Some(Fullscreen::Borderless(None)),
        }
    }
    pub fn is_minimized(&self) -> Option<bool> {
        match self {
            Window::Winit(w) => w.is_minimized(),
            Window::Embedded(_) => Some(false),
        }
    }
    pub fn pre_present_notify(&self) {
        if let Window::Winit(w) = self {
            w.pre_present_notify();
        }
    }
    pub fn outer_position(&self) -> Result<PhysicalPosition<i32>, winit::error::NotSupportedError> {
        match self {
            Window::Winit(w) => w.outer_position(),
            Window::Embedded(_) => Ok(PhysicalPosition::new(0, 0)),
        }
    }
    pub fn set_outer_position<P: Into<Position>>(&self, position: P) {
        if let Window::Winit(w) = self {
            w.set_outer_position(position);
        }
    }
    pub fn request_inner_size<S: Into<winit::dpi::Size>>(&self, size: S) -> Option<PhysicalSize<u32>> {
        match self {
            Window::Winit(w) => w.request_inner_size(size),
            Window::Embedded(_) => None,
        }
    }
    pub fn focus_window(&self) {
        if let Window::Winit(w) = self {
            w.focus_window();
        }
    }
    pub fn set_title(&self, title: &str) {
        if let Window::Winit(w) = self {
            w.set_title(title);
        }
    }
    pub fn set_visible(&self, visible: bool) {
        if let Window::Winit(w) = self {
            w.set_visible(visible);
        }
    }
    pub fn set_ime_cursor_area<P: Into<Position>, S: Into<winit::dpi::Size>>(
        &self,
        position: P,
        size: S,
    ) {
        if let Window::Winit(w) = self {
            w.set_ime_cursor_area(position, size);
        }
    }
    pub fn set_ime_allowed(&self, allowed: bool) {
        if let Window::Winit(w) = self {
            w.set_ime_allowed(allowed);
        }
    }
    pub fn current_monitor(&self) -> Option<MonitorHandle> {
        self.winit()?.current_monitor()
    }
    pub fn primary_monitor(&self) -> Option<MonitorHandle> {
        self.winit()?.primary_monitor()
    }
    pub fn available_monitors(&self) -> Box<dyn Iterator<Item = MonitorHandle>> {
        match self {
            Window::Winit(w) => Box::new(w.available_monitors()),
            Window::Embedded(_) => Box::new(std::iter::empty()),
        }
    }
    /// Where the pointer is, for nothing but winit's own warp-and-grab dance.
    pub fn centre(&self) -> PhysicalPosition<f64> {
        let s = self.inner_size();
        PhysicalPosition::new(f64::from(s.width) / 2.0, f64::from(s.height) / 2.0)
    }
}

impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        match self {
            Window::Winit(w) => w.window_handle(),
            Window::Embedded(e) => {
                let view = std::ptr::NonNull::new(e.view as *mut std::ffi::c_void)
                    .ok_or(HandleError::Unavailable)?;
                let raw = RawWindowHandle::UiKit(UiKitWindowHandle::new(view));
                // SAFETY: the embedding app keeps the view alive while the game runs.
                Ok(unsafe { WindowHandle::borrow_raw(raw) })
            }
        }
    }
}

impl HasDisplayHandle for Window {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        match self {
            Window::Winit(w) => w.display_handle(),
            Window::Embedded(_) => {
                let raw = RawDisplayHandle::UiKit(UiKitDisplayHandle::new());
                // SAFETY: UIKit's display handle carries nothing.
                Ok(unsafe { DisplayHandle::borrow_raw(raw) })
            }
        }
    }
}

/// The event loop of an embedding app: windows are its one view.
pub struct EmbeddedHost {
    pub window: std::sync::Arc<EmbeddedWindow>,
    exit: AtomicBool,
}

impl EmbeddedHost {
    pub fn new(window: std::sync::Arc<EmbeddedWindow>) -> EmbeddedHost {
        EmbeddedHost {
            window,
            exit: AtomicBool::new(false),
        }
    }
    /// The game asked to quit.
    pub fn exiting(&self) -> bool {
        self.exit.load(Ordering::Relaxed)
    }
}

impl Host for EmbeddedHost {
    fn exit(&self) {
        self.exit.store(true, Ordering::Relaxed);
    }
    fn set_control_flow(&self, _: ControlFlow) {
        // The app's display link paces frames.
    }
    fn create_window(&self, _: WindowAttributes) -> Result<Window, String> {
        Ok(Window::Embedded(self.window.clone()))
    }
}
