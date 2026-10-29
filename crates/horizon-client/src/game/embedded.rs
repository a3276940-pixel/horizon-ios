//! The game inside an app that owns the window, its frames and its input (the Amethyst-based
//! iOS app, `horizon_ios::embed`): the app starts the game with a command line and its view,
//! calls `frame` from its display link and forwards Pojav's controls as keys and mouse.

use super::{App, Event, Game, launch};
use horizon_client_input::events::{KeyInput, glfw_key};
use horizon_ios::embed::Engine;
use horizon_ios::host::{EmbeddedHost, EmbeddedWindow};
use std::collections::HashSet;
use std::sync::Arc;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::PhysicalKey;

struct Embedded {
    app: App,
    host: EmbeddedHost,
    /// Keys the app holds down (`key`): a hardware key sends its character after them.
    held: HashSet<PhysicalKey>,
}

/// `horizon_ios::embed::Starter`: the loading stage, in the app's view.
pub(crate) fn start(
    args: Vec<String>,
    window: Arc<EmbeddedWindow>,
) -> Result<Box<dyn Engine>, String> {
    // The app moved into the game folder before Play: log there, as the desktop game does.
    // Once per process: Play again after a failed start keeps the same log.
    static LOGGING: std::sync::Once = std::sync::Once::new();
    LOGGING.call_once(|| {
        let home = horizon_client::logging::game_home();
        horizon_client::logging::init(&home, "Render thread");
        log::info!(
            "Horizon {} in the Amethyst app",
            horizon_client::crash::version()
        );
        horizon_client::crash::install(home, "client");
    });
    let host = EmbeddedHost::new(window);
    let mut app = launch(args).map_err(|e| e.to_string())?;
    App::resumed(&mut app, &host);
    let mut engine = Embedded {
        app,
        host,
        held: HashSet::new(),
    };
    engine.event(Event::Focused(true));
    Ok(Box::new(engine))
}

impl Embedded {
    fn event(&mut self, event: Event) {
        match &mut self.app {
            App::Loading(loading) => loading.loading_event(&self.host, event),
            App::Ready(game) => game.game_event(&self.host, event),
            App::Launcher(_) => {}
        }
    }
}

fn state(pressed: bool) -> ElementState {
    if pressed {
        ElementState::Pressed
    } else {
        ElementState::Released
    }
}

impl Engine for Embedded {
    fn key(&mut self, code: i32, pressed: bool) {
        if let Some(key) = glfw_key(code) {
            if pressed {
                self.held.insert(PhysicalKey::Code(key));
            } else {
                self.held.remove(&PhysicalKey::Code(key));
            }
            self.event(Event::key(key, pressed));
        }
    }

    fn text(&mut self, c: char) {
        // A typed character: the key that types it, with the text, then its release. A
        // hardware key already pressed its key: only the text, as a repeat, so a held W
        // keeps walking.
        let text = c.to_string();
        let mut press = KeyInput::typed(&text, true);
        if self.held.contains(&press.physical_key) {
            press.repeat = true;
            self.event(Event::KeyboardInput { event: press });
            return;
        }
        self.event(Event::KeyboardInput { event: press });
        self.event(Event::KeyboardInput {
            event: KeyInput::typed(&text, false),
        });
    }

    fn mouse_button(&mut self, button: i32, pressed: bool) {
        let button = match button {
            1 => MouseButton::Right,
            2 => MouseButton::Middle,
            _ => MouseButton::Left,
        };
        self.event(Event::MouseInput {
            state: state(pressed),
            button,
        });
    }

    fn cursor(&mut self, x: f64, y: f64) {
        self.event(Event::CursorMoved {
            position: PhysicalPosition::new(x, y),
        });
    }

    fn motion(&mut self, dx: f64, dy: f64) {
        if let App::Ready(game) = &mut self.app {
            Game::device_event(
                game,
                &self.host,
                DeviceId::dummy(),
                DeviceEvent::MouseMotion { delta: (dx, dy) },
            );
        }
    }

    fn scroll(&mut self, dx: f64, dy: f64) {
        self.event(Event::MouseWheel {
            delta: MouseScrollDelta::LineDelta(dx as f32, dy as f32),
        });
    }

    fn resize(&mut self, width: u32, height: u32) {
        let size = PhysicalSize::new(width.max(1), height.max(1));
        self.host.window.set_size(size);
        self.event(Event::Resized(size));
    }

    fn frame(&mut self) -> bool {
        App::about_to_wait(&mut self.app, &self.host);
        if self.host.window.take_redraw() {
            self.event(Event::RedrawRequested);
        }
        !self.host.exiting()
    }
}
