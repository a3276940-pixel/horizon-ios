//! The window events the game handles, in a form the game can also make itself: winit's
//! `KeyEvent` and device ids can't be built outside winit, and the touch controls
//! (`touch`) need to press keys and buttons like a keyboard and mouse do.

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, KeyEvent, Modifiers, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{Key, KeyLocation, PhysicalKey, SmolStr};

/// A key press or release: `KeyEvent`'s fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyInput {
    pub physical_key: PhysicalKey,
    pub logical_key: Key,
    pub text: Option<SmolStr>,
    pub location: KeyLocation,
    pub state: ElementState,
    pub repeat: bool,
}

impl From<&KeyEvent> for KeyInput {
    fn from(e: &KeyEvent) -> KeyInput {
        // iOS's on-screen keyboard types characters with no key code (`insertText:`); the
        // game's screens act on key codes, so give each character the key that types it.
        let physical_key = match (&e.physical_key, &e.logical_key) {
            (PhysicalKey::Unidentified(_), Key::Character(c)) => {
                PhysicalKey::Code(char_key(c.chars().next().unwrap_or('\0')))
            }
            (p, _) => *p,
        };
        KeyInput {
            physical_key,
            logical_key: e.logical_key.clone(),
            text: e.text.clone(),
            location: e.location,
            state: e.state,
            repeat: e.repeat,
        }
    }
}

/// The `WindowEvent`s the game reacts to.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    KeyboardInput {
        event: KeyInput,
    },
    MouseInput {
        state: ElementState,
        button: MouseButton,
    },
    CursorMoved {
        position: PhysicalPosition<f64>,
    },
    MouseWheel {
        delta: MouseScrollDelta,
    },
    CloseRequested,
    Resized(PhysicalSize<u32>),
    Focused(bool),
    ModifiersChanged(Modifiers),
    RedrawRequested,
}

impl Event {
    /// The game's form of a window event, `None` for the ones it ignores.
    pub fn from_window(e: WindowEvent) -> Option<Event> {
        Some(match e {
            WindowEvent::KeyboardInput { event, .. } => Event::KeyboardInput {
                event: KeyInput::from(&event),
            },
            WindowEvent::MouseInput { state, button, .. } => Event::MouseInput { state, button },
            WindowEvent::CursorMoved { position, .. } => Event::CursorMoved { position },
            WindowEvent::MouseWheel { delta, .. } => Event::MouseWheel { delta },
            WindowEvent::CloseRequested => Event::CloseRequested,
            WindowEvent::Resized(s) => Event::Resized(s),
            WindowEvent::Focused(f) => Event::Focused(f),
            WindowEvent::ModifiersChanged(m) => Event::ModifiersChanged(m),
            WindowEvent::RedrawRequested => Event::RedrawRequested,
            _ => return None,
        })
    }

    /// A key as a hardware keyboard would send it, without text (a touch control's key).
    pub fn key(code: winit::keyboard::KeyCode, pressed: bool) -> Event {
        Event::KeyboardInput {
            event: KeyInput {
                physical_key: PhysicalKey::Code(code),
                logical_key: Key::Unidentified(winit::keyboard::NativeKey::Unidentified),
                text: None,
                location: KeyLocation::Standard,
                state: if pressed {
                    ElementState::Pressed
                } else {
                    ElementState::Released
                },
                repeat: false,
            },
        }
    }
}

/// The key that types `c` on a US keyboard; other characters (other scripts, emoji) get
/// `Lang1`, which nothing binds, so they only reach text fields.
fn char_key(c: char) -> winit::keyboard::KeyCode {
    use winit::keyboard::KeyCode as K;
    let code = match c.to_ascii_uppercase() {
        '\n' | '\r' => return K::Enter,
        '\t' => return K::Tab,
        c @ ('A'..='Z' | '0'..='9' | ' ') => c as i32,
        '\'' | '"' => 39,
        ',' | '<' => 44,
        '-' | '_' => 45,
        '.' | '>' => 46,
        '/' | '?' => 47,
        ';' | ':' => 59,
        '=' | '+' => 61,
        '[' | '{' => 91,
        '\\' | '|' => 92,
        ']' | '}' => 93,
        '`' | '~' => 96,
        '!' => 49,
        '@' => 50,
        '#' => 51,
        '$' => 52,
        '%' => 53,
        '^' => 54,
        '&' => 55,
        '*' => 56,
        '(' => 57,
        ')' => 48,
        _ => return K::Lang1,
    };
    glfw_key(code).unwrap_or(K::Lang1)
}

/// The key a GLFW key code names (PojavLauncher layouts store GLFW codes).
pub fn glfw_key(code: i32) -> Option<winit::keyboard::KeyCode> {
    use winit::keyboard::KeyCode as K;
    const LETTERS: [K; 26] = [
        K::KeyA,
        K::KeyB,
        K::KeyC,
        K::KeyD,
        K::KeyE,
        K::KeyF,
        K::KeyG,
        K::KeyH,
        K::KeyI,
        K::KeyJ,
        K::KeyK,
        K::KeyL,
        K::KeyM,
        K::KeyN,
        K::KeyO,
        K::KeyP,
        K::KeyQ,
        K::KeyR,
        K::KeyS,
        K::KeyT,
        K::KeyU,
        K::KeyV,
        K::KeyW,
        K::KeyX,
        K::KeyY,
        K::KeyZ,
    ];
    const DIGITS: [K; 10] = [
        K::Digit0,
        K::Digit1,
        K::Digit2,
        K::Digit3,
        K::Digit4,
        K::Digit5,
        K::Digit6,
        K::Digit7,
        K::Digit8,
        K::Digit9,
    ];
    const NUMPAD: [K; 10] = [
        K::Numpad0,
        K::Numpad1,
        K::Numpad2,
        K::Numpad3,
        K::Numpad4,
        K::Numpad5,
        K::Numpad6,
        K::Numpad7,
        K::Numpad8,
        K::Numpad9,
    ];
    const F: [K; 25] = [
        K::F1,
        K::F2,
        K::F3,
        K::F4,
        K::F5,
        K::F6,
        K::F7,
        K::F8,
        K::F9,
        K::F10,
        K::F11,
        K::F12,
        K::F13,
        K::F14,
        K::F15,
        K::F16,
        K::F17,
        K::F18,
        K::F19,
        K::F20,
        K::F21,
        K::F22,
        K::F23,
        K::F24,
        K::F25,
    ];
    Some(match code {
        32 => K::Space,
        39 => K::Quote,
        44 => K::Comma,
        45 => K::Minus,
        46 => K::Period,
        47 => K::Slash,
        48..=57 => DIGITS[(code - 48) as usize],
        59 => K::Semicolon,
        61 => K::Equal,
        65..=90 => LETTERS[(code - 65) as usize],
        91 => K::BracketLeft,
        92 => K::Backslash,
        93 => K::BracketRight,
        96 => K::Backquote,
        256 => K::Escape,
        257 => K::Enter,
        258 => K::Tab,
        259 => K::Backspace,
        260 => K::Insert,
        261 => K::Delete,
        262 => K::ArrowRight,
        263 => K::ArrowLeft,
        264 => K::ArrowDown,
        265 => K::ArrowUp,
        266 => K::PageUp,
        267 => K::PageDown,
        268 => K::Home,
        269 => K::End,
        280 => K::CapsLock,
        281 => K::ScrollLock,
        282 => K::NumLock,
        283 => K::PrintScreen,
        284 => K::Pause,
        290..=314 => F[(code - 290) as usize],
        320..=329 => NUMPAD[(code - 320) as usize],
        330 => K::NumpadDecimal,
        331 => K::NumpadDivide,
        332 => K::NumpadMultiply,
        333 => K::NumpadSubtract,
        334 => K::NumpadAdd,
        335 => K::NumpadEnter,
        336 => K::NumpadEqual,
        340 => K::ShiftLeft,
        341 => K::ControlLeft,
        342 => K::AltLeft,
        343 => K::SuperLeft,
        344 => K::ShiftRight,
        345 => K::ControlRight,
        346 => K::AltRight,
        347 => K::SuperRight,
        348 => K::ContextMenu,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::KeyCode;

    #[test]
    fn glfw_codes() {
        assert_eq!(glfw_key(87), Some(KeyCode::KeyW));
        assert_eq!(glfw_key(49), Some(KeyCode::Digit1));
        assert_eq!(glfw_key(294), Some(KeyCode::F5));
        assert_eq!(glfw_key(340), Some(KeyCode::ShiftLeft));
        assert_eq!(glfw_key(-3), None);
        assert_eq!(char_key('a'), KeyCode::KeyA);
        assert_eq!(char_key('\n'), KeyCode::Enter);
        assert_eq!(char_key('?'), KeyCode::Slash);
        assert_eq!(char_key('ж'), KeyCode::Lang1);
    }
}
