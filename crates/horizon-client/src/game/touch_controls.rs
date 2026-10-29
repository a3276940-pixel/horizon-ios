//! Touch screens (iOS): PojavLauncher's on-screen controls (`horizon_client_input::touch`) turn
//! fingers into the keys and mouse buttons a keyboard and mouse would send, and are drawn
//! over everything like Pojav's buttons. The layout is Pojav's `controlmap/default.json` in
//! the game folder when there is one, else Pojav's built-in default.

use horizon_ios::host::Host;
use super::{Event, Game, Screen};
use horizon_client::hud::{HudAtlas, HudBatch};
use horizon_client_input::events::glfw_key;
use horizon_client_input::touch::{LayoutData, MouseButton, PojavControls, Tuning, Virtual};
use std::time::Instant;
use winit::event::{ElementState, MouseScrollDelta, Touch, TouchPhase};


/// Touch screens only: iOS, or the desktop with `HORIZON_TOUCH=1`, where the left mouse
/// button acts as one finger (for trying layouts).
pub(super) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        // Inside the Amethyst app its own controls are used.
        (cfg!(target_os = "ios") && !horizon_ios::embed::AMETHYST)
            || std::env::var_os("HORIZON_TOUCH").is_some_and(|v| v == "1")
    })
}

/// The launcher's layout (a Pojav `controlmap` file beside the game, its launcher's, or the
/// app's; `default.json` when none is chosen), else Pojav's default, with its button size and
/// hold time.
pub(super) fn load() -> PojavControls {
    let s = horizon_ios::launcher_settings();
    let game = std::env::current_dir().unwrap_or_default();
    let path = (s.layout != "-")
        .then(|| horizon_ios::settings::layout_path(&s, &game, &horizon_ios::documents()))
        .flatten();
    let layout = path
        .and_then(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            match LayoutData::parse(&text, (1194.0, 834.0)) {
                Ok(l) => Some(l),
                Err(e) => {
                    log::warn!("{}: {e}", path.display());
                    None
                }
            }
        })
        .unwrap_or_else(LayoutData::default_layout);
    let mut controls = PojavControls::new(layout);
    controls.set_tuning(Tuning {
        button_scale: s.button_scale as f32,
        press_seconds: f64::from(s.press_ms) / 1000.0,
    });
    controls
}

/// The launcher's haptics switch.
fn haptics() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| horizon_ios::launcher_settings().haptics)
}

impl Game<'_> {
    /// Keep the controls laid out for the window and told whether the game has the pointer.
    fn sync_touch(&mut self) {
        let Some(window) = &self.window else { return };
        let size = self.renderer.as_ref().map_or_else(
            || window.inner_size().into(),
            |r| [r.config.width, r.config.height],
        );
        let gui = HudBatch::new(size).scale;
        let scale = window.scale_factor() as f32;
        self.touch
            .set_screen(size[0] as f32, size[1] as f32, scale, gui);
        self.touch
            .set_grabbing(self.captured && self.screen == Screen::Playing);
    }

    /// `HORIZON_TOUCH=1` on a desktop: the left button and the pointer as a finger. True when
    /// the event was taken.
    pub(super) fn mouse_as_finger(
        &mut self,
        event_loop: &dyn Host,
        event: &winit::event::WindowEvent,
    ) -> bool {
        use winit::event::WindowEvent;
        if cfg!(target_os = "ios") || !enabled() {
            return false;
        }
        let phase = match event {
            WindowEvent::MouseInput {
                state,
                button: winit::event::MouseButton::Left,
                ..
            } => {
                self.mouse_finger = *state == ElementState::Pressed;
                if self.mouse_finger {
                    TouchPhase::Started
                } else {
                    TouchPhase::Ended
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_finger_at = *position;
                if !self.mouse_finger {
                    return false;
                }
                TouchPhase::Moved
            }
            _ => return false,
        };
        let (x, y) = (self.mouse_finger_at.x as f32, self.mouse_finger_at.y as f32);
        self.sync_touch();
        let t = self.started.elapsed().as_secs_f64();
        match phase {
            TouchPhase::Started => self.touch.down(0, x, y, t),
            TouchPhase::Moved => self.touch.moved(0, x, y, t),
            _ => self.touch.up(0, x, y, t),
        }
        self.apply_touch(event_loop);
        true
    }

    /// A finger on the screen.
    pub(super) fn touch_event(&mut self, event_loop: &dyn Host, touch: Touch) {
        self.sync_touch();
        let t = self.started.elapsed().as_secs_f64();
        let (x, y) = (touch.location.x as f32, touch.location.y as f32);
        match touch.phase {
            TouchPhase::Started => self.touch.down(touch.id, x, y, t),
            TouchPhase::Moved => self.touch.moved(touch.id, x, y, t),
            TouchPhase::Ended => self.touch.up(touch.id, x, y, t),
            TouchPhase::Cancelled => self.touch.cancel(touch.id, t),
        }
        self.apply_touch(event_loop);
    }

    /// Long presses and timed releases, once a frame.
    pub(super) fn tick_touch(&mut self, event_loop: &dyn Host) {
        if !enabled() {
            return;
        }
        self.sync_touch();
        self.touch.update(self.started.elapsed().as_secs_f64());
        self.apply_touch(event_loop);
        self.sync_keyboard();
    }

    /// The on-screen keyboard while something takes text (chat, a sign, a book), or when the
    /// controls asked for it.
    pub(super) fn sync_keyboard(&mut self) {
        if !enabled() {
            return;
        }
        let typing = self.screen == Screen::Chat || self.sign_edit.is_some() || self.book.is_some();
        let want = typing || self.touch_keyboard;
        if want != self.keyboard_shown {
            if let Some(w) = &self.window {
                w.set_ime_allowed(want);
            }
            self.keyboard_shown = want;
        }
    }

    fn apply_touch(&mut self, event_loop: &dyn Host) {
        for v in self.touch.take() {
            match v {
                Virtual::Key { code, down } => {
                    if let Some(key) = glfw_key(code) {
                        self.game_event(event_loop, Event::key(key, down));
                    }
                }
                Virtual::Mouse { button, down } => {
                    let button = match button {
                        MouseButton::Left => winit::event::MouseButton::Left,
                        MouseButton::Right => winit::event::MouseButton::Right,
                        MouseButton::Middle => winit::event::MouseButton::Middle,
                    };
                    let state = if down {
                        ElementState::Pressed
                    } else {
                        ElementState::Released
                    };
                    self.game_event(event_loop, Event::MouseInput { state, button });
                }
                Virtual::Look { dx, dy } => {
                    if self.pending_save.is_none()
                        && self.captured
                        && self.screen == Screen::Playing
                    {
                        // As a grabbed mouse's motion (`device_event`).
                        self.mouse
                            .on_move(0.0, 0.0, dx as f64, dy as f64, true, true);
                        self.last_input = Instant::now();
                    }
                }
                Virtual::Cursor { x, y } => {
                    let position = winit::dpi::PhysicalPosition::new(x as f64, y as f64);
                    self.game_event(event_loop, Event::CursorMoved { position });
                }
                Virtual::Scroll { dy } => {
                    let delta = MouseScrollDelta::LineDelta(0.0, -dy);
                    self.game_event(event_loop, Event::MouseWheel { delta });
                }
                Virtual::ToggleKeyboard => {
                    self.touch_keyboard = !self.keyboard_shown;
                    if !self.touch_keyboard && self.keyboard_shown {
                        if let Some(w) = &self.window {
                            w.set_ime_allowed(false);
                        }
                        self.keyboard_shown = false;
                    }
                }
                Virtual::RuntimeMenu if cfg!(target_os = "ios") => {
                    // Pojav's menu: the game folder, and quitting.
                    horizon_ios::show_menu();
                }
                Virtual::RuntimeMenu => {
                    let esc = winit::keyboard::KeyCode::Escape;
                    self.game_event(event_loop, Event::key(esc, true));
                    self.game_event(event_loop, Event::key(esc, false));
                }
                Virtual::Haptic { medium } if haptics() => horizon_ios::haptic(medium),
                Virtual::Haptic { .. } => {}
            }
        }
    }

    /// The controls over everything, as Pojav's views sit over the game.
    pub(super) fn draw_touch_controls(&self, batch: &mut HudBatch) {
        if !enabled() {
            return;
        }
        let c = &self.touch;
        if c.buttons.is_empty() && c.joysticks.is_empty() {
            return;
        }
        let atlas = &self.gui.atlas;
        // Points to GUI units.
        let k = c.ui_scale / batch.scale;
        for (j, s) in c.joysticks.iter().enumerate() {
            if !c.joystick_visible(j) {
                continue;
            }
            let r = s.rect;
            let a = alpha(s.data.opacity);
            let size = r.w.min(r.h);
            let (cx, cy) = ((r.x + r.w / 2.0) * k, (r.y + r.h / 2.0) * k);
            let thumb = size / 4.0;
            let border = s.data.stroke_width + 1.0;
            let bg = (size - thumb + border / 2.0) / 2.0;
            disc(batch, atlas, cx, cy, bg * k, a(s.data.bg_color));
            ring(
                batch,
                atlas,
                cx,
                cy,
                bg * k,
                border * k,
                a(s.data.stroke_color),
            );
            let (tx, ty) = (cx + s.thumb.0 * k, cy + s.thumb.1 * k);
            disc(batch, atlas, tx, ty, thumb / 2.0 * k, a(0xFF00_0000));
            if s.lock_shown() {
                let l = s.lock_rect();
                let (lx, ly) = ((l.x + l.w / 2.0) * k, (l.y + l.h / 2.0) * k);
                disc(batch, atlas, lx, ly, l.w / 2.0 * k, a(s.data.bg_color));
                label(
                    batch,
                    atlas,
                    "lock",
                    lx - l.w / 2.0 * k,
                    ly - l.h / 2.0 * k,
                    l.w * k,
                    l.h * k,
                    k * 0.6,
                    a(0xFFFF_FFFF),
                );
            }
        }
        for (i, b) in c.buttons.iter().enumerate() {
            if !c.visible(i) {
                continue;
            }
            let a = alpha(b.data.opacity);
            let r = b.rect;
            let (x, y, w, h) = (r.x * k, r.y * k, r.w * k, r.h * k);
            let radius = w.min(h) / 200.0 * b.data.corner_radius.clamp(0.0, 100.0);
            rounded(batch, atlas, x, y, w, h, radius, a(b.background()));
            if b.data.stroke_width > 0.0 {
                outline(
                    batch,
                    atlas,
                    x,
                    y,
                    w,
                    h,
                    radius,
                    b.data.stroke_width * k,
                    a(b.data.stroke_color),
                );
            }
            // A highlighted UIButton fades its title.
            let text = if b.held && !b.drawer {
                0x33FF_FFFF
            } else {
                0xFFFF_FFFF
            };
            label(batch, atlas, b.label(), x, y, w, h, 1.5 * k, a(text));
        }
        if c.virtual_mouse && !c.grabbing() {
            let (mx, my) = (c.cursor.0 * k, c.cursor.1 * k);
            let s = 18.0 * k;
            batch.fill_quad(
                atlas,
                [
                    [mx, my],
                    [mx, my + s],
                    [mx + s * 0.7, my + s * 0.7],
                    [mx + s * 0.7, my + s * 0.7],
                ],
                0xFF00_0000,
            );
            let i = s * 0.12;
            batch.fill_quad(
                atlas,
                [
                    [mx + i * 0.5, my + i * 1.3],
                    [mx + i * 0.5, my + s - i * 1.6],
                    [mx + s * 0.7 - i * 1.5, my + s * 0.7 - i * 0.6],
                    [mx + s * 0.7 - i * 1.5, my + s * 0.7 - i * 0.6],
                ],
                0xFFFF_FFFF,
            );
        }
    }
}

/// A UIView's alpha applied to a colour.
fn alpha(opacity: f32) -> impl Fn(u32) -> u32 {
    let o = opacity.clamp(0.01, 1.0);
    move |c: u32| {
        let a = ((c >> 24) as f32 * o).round() as u32;
        (a << 24) | (c & 0x00FF_FFFF)
    }
}

/// A label in the system font's place: the game font at about `size` per pixel, shrunk to
/// fit, lines centred.
#[allow(clippy::too_many_arguments)]
fn label(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    color: u32,
) {
    let lines: Vec<&str> = text.split('\n').collect();
    let widest = lines
        .iter()
        .map(|l| HudBatch::text_width(atlas, l))
        .fold(1.0f32, f32::max);
    let s = size.min((w - 4.0 * size / 1.5).max(1.0) / widest);
    let line_h = 9.0 * s;
    let top = y + (h - line_h * lines.len() as f32) / 2.0 + s;
    for (n, line) in lines.iter().enumerate() {
        let lw = HudBatch::text_width(atlas, line) * s;
        let (ox, oy) = (x + (w - lw) / 2.0, top + n as f32 * line_h);
        let start = batch.vertices.len();
        batch.text(atlas, line, 0.0, 0.0, color, false);
        for v in &mut batch.vertices[start..] {
            v.pos = [ox + v.pos[0] * s, oy + v.pos[1] * s];
        }
    }
}

const SEGMENTS: usize = 24;

#[allow(clippy::too_many_arguments)]
fn arc(batch: &mut HudBatch, atlas: &HudAtlas, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, c: u32) {
    for i in 0..SEGMENTS {
        let t0 = a0 + (a1 - a0) * i as f32 / SEGMENTS as f32;
        let t1 = a0 + (a1 - a0) * (i + 1) as f32 / SEGMENTS as f32;
        let p0 = [cx + r * t0.cos(), cy + r * t0.sin()];
        let p1 = [cx + r * t1.cos(), cy + r * t1.sin()];
        batch.fill_quad(atlas, [[cx, cy], p0, p1, p1], c);
    }
}

fn disc(batch: &mut HudBatch, atlas: &HudAtlas, cx: f32, cy: f32, r: f32, c: u32) {
    arc(batch, atlas, cx, cy, r, 0.0, std::f32::consts::TAU, c);
}

#[allow(clippy::too_many_arguments)]
fn ring_arc(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    cx: f32,
    cy: f32,
    r: f32,
    width: f32,
    a0: f32,
    a1: f32,
    c: u32,
) {
    let ri = (r - width).max(0.0);
    for i in 0..SEGMENTS {
        let t0 = a0 + (a1 - a0) * i as f32 / SEGMENTS as f32;
        let t1 = a0 + (a1 - a0) * (i + 1) as f32 / SEGMENTS as f32;
        let p = |rr: f32, t: f32| [cx + rr * t.cos(), cy + rr * t.sin()];
        batch.fill_quad(atlas, [p(ri, t0), p(r, t0), p(r, t1), p(ri, t1)], c);
    }
}

#[allow(clippy::too_many_arguments)]
fn ring(batch: &mut HudBatch, atlas: &HudAtlas, cx: f32, cy: f32, r: f32, width: f32, c: u32) {
    ring_arc(
        batch,
        atlas,
        cx,
        cy,
        r,
        width,
        0.0,
        std::f32::consts::TAU,
        c,
    );
}

/// `layer.cornerRadius`: a rectangle with quarter circles of `r` at its corners.
#[allow(clippy::too_many_arguments)]
fn rounded(batch: &mut HudBatch, atlas: &HudAtlas, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let r = r.min(w / 2.0).min(h / 2.0);
    if r <= 0.0 {
        batch.fill(atlas, x, y, w, h, c);
        return;
    }
    batch.fill(atlas, x + r, y, w - 2.0 * r, h, c);
    batch.fill(atlas, x, y + r, r, h - 2.0 * r, c);
    batch.fill(atlas, x + w - r, y + r, r, h - 2.0 * r, c);
    arc(batch, atlas, x + r, y + r, r, PI, PI + FRAC_PI_2, c);
    arc(batch, atlas, x + w - r, y + r, r, -FRAC_PI_2, 0.0, c);
    arc(batch, atlas, x + w - r, y + h - r, r, 0.0, FRAC_PI_2, c);
    arc(batch, atlas, x + r, y + h - r, r, FRAC_PI_2, PI, c);
}

/// `layer.borderWidth` inside the rounded rectangle.
#[allow(clippy::too_many_arguments)]
fn outline(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    width: f32,
    c: u32,
) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let r = r.min(w / 2.0).min(h / 2.0);
    batch.fill(atlas, x + r, y, w - 2.0 * r, width, c);
    batch.fill(atlas, x + r, y + h - width, w - 2.0 * r, width, c);
    batch.fill(atlas, x, y + r, width, h - 2.0 * r, c);
    batch.fill(atlas, x + w - width, y + r, width, h - 2.0 * r, c);
    if r > 0.0 {
        ring_arc(batch, atlas, x + r, y + r, r, width, PI, PI + FRAC_PI_2, c);
        ring_arc(batch, atlas, x + w - r, y + r, r, width, -FRAC_PI_2, 0.0, c);
        ring_arc(
            batch,
            atlas,
            x + w - r,
            y + h - r,
            r,
            width,
            0.0,
            FRAC_PI_2,
            c,
        );
        ring_arc(batch, atlas, x + r, y + h - r, r, width, FRAC_PI_2, PI, c);
    }
}

impl Game<'_> {
    /// iOS ignores the requested window size and doesn't always report the view's real one
    /// (Stage Manager windows, rotation): follow the view, as a `Resized` event would.
    pub(super) fn follow_view_size(&mut self, event_loop: &dyn Host) {
        if !cfg!(target_os = "ios") {
            return;
        }
        let (Some(window), Some(r)) = (&self.window, &self.renderer) else {
            return;
        };
        // The whole view, as `layoutSubviews` reports it in `Resized` (`inner_size` is only
        // the safe area). The first report can come before the renderer exists.
        let size = window.outer_size();
        if size.width > 0
            && size.height > 0
            && [size.width, size.height] != [r.config.width, r.config.height]
        {
            self.game_event(event_loop, Event::Resized(size));
        }
    }
}
