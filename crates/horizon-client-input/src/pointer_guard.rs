//! The pointer an embedding app (the Amethyst iOS shell) drives: mouse buttons and the cursor
//! as it forwards touches. A touch screen can miss a touch-up or cancel (a system gesture, a
//! second finger, the grab changing under a held finger), and a press that never ends keeps
//! sliders following the cursor. This keeps the held buttons straight: a duplicate press or a
//! release of a button that is not down is dropped, and everything held can be let go.

/// GLFW's mouse buttons: 0 left, 1 right, 2 middle.
#[derive(Clone, Debug, Default)]
pub struct PointerGuard {
    down: [bool; 3],
}

impl PointerGuard {
    /// A button changed. `Some(pressed)` when the game should hear of it, `None` when it
    /// changes nothing (already down, or released without a press) or is not a button the
    /// game knows.
    pub fn button(&mut self, button: i32, pressed: bool) -> Option<bool> {
        let slot = self.down.get_mut(usize::try_from(button).ok()?)?;
        if *slot == pressed {
            return None;
        }
        *slot = pressed;
        Some(pressed)
    }

    /// The buttons held, as GLFW numbers.
    pub fn held(&self) -> Vec<i32> {
        (0..3).filter(|&b| self.down[b as usize]).collect()
    }

    /// Let go of everything held; the buttons whose release the game must hear.
    pub fn release_all(&mut self) -> Vec<i32> {
        let held = self.held();
        self.down = [false; 3];
        held
    }

    /// A cursor position kept inside the surface (pixels). Non-finite values are refused.
    pub fn cursor(x: f64, y: f64, width: u32, height: u32) -> Option<(f64, f64)> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        Some((
            x.clamp(0.0, f64::from(width.max(1))),
            y.clamp(0.0, f64::from(height.max(1))),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_without_a_press_is_dropped() {
        let mut g = PointerGuard::default();
        assert_eq!(g.button(0, false), None);
        assert_eq!(g.button(0, true), Some(true));
        assert_eq!(g.button(0, true), None);
        assert_eq!(g.button(0, false), Some(false));
        assert_eq!(g.button(0, false), None);
    }

    #[test]
    fn unknown_buttons_are_ignored() {
        let mut g = PointerGuard::default();
        assert_eq!(g.button(3, true), None);
        assert_eq!(g.button(-1, true), None);
        assert!(g.held().is_empty());
    }

    #[test]
    fn release_all_lets_go_of_what_a_missed_touch_up_left_down() {
        let mut g = PointerGuard::default();
        g.button(0, true);
        g.button(1, true);
        assert_eq!(g.release_all(), vec![0, 1]);
        assert!(g.release_all().is_empty());
        // The late touch-up that finally arrives changes nothing.
        assert_eq!(g.button(0, false), None);
    }

    #[test]
    fn the_cursor_stays_on_the_surface() {
        assert_eq!(PointerGuard::cursor(-5.0, 9e9, 100, 50), Some((0.0, 50.0)));
        assert_eq!(PointerGuard::cursor(f64::NAN, 1.0, 100, 50), None);
        assert_eq!(PointerGuard::cursor(10.0, 20.0, 100, 50), Some((10.0, 20.0)));
    }
}
