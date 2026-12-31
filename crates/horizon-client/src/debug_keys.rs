//! The debug keys (1.21.5 `KeyboardHandler`): F3 (GLFW 292) held with another
//! key runs a fixed `handleDebugKeys` action; released alone it toggles the
//! debug overlay unless the press was used as a modifier; with Escape it
//! pauses without the menu; held with C (67) for ten seconds it crashes the
//! game (`tick`). 1.21.5 has no `key.debug.*` options: the keys are constants.
//!
//! 1.21.5's `KeyboardHandler` also still has a private `handleChunkDebugKeys`
//! (E/F/L/O/U/V/W), but `keyPress` never calls it; those keys do nothing in
//! vanilla 1.21.5.

/// GLFW key 292, F3.
pub const MODIFIER: &str = "key.keyboard.f3";
/// GLFW key 67, C (`debugCrashKeyTime` / `handleDebugKeys` case 67).
pub const CRASH: &str = "key.keyboard.c";
/// GLFW key 256, Escape.
pub const ESCAPE: &str = "key.keyboard.escape";

/// A debug action, as `handleDebugKeys` tests the fixed keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugAction {
    ReloadChunks,
    ShowHitboxes,
    ClearChat,
    ShowChunkBorders,
    AdvancedTooltips,
    CopyRecreateCommand,
    Spectate,
    SwitchGameMode,
    FocusPause,
    DumpDynamicTextures,
    ReloadResourcePacks,
    Profiling,
    CopyLocation,
    ProfilingChart,
    FpsCharts,
    NetworkCharts,
    /// F3+Q: the key bindings in the chat.
    Help,
    /// F3+R: start a repro recording, or stop it and write its bundle.
    RecordSession,
    /// F3+E: write the bundle now.
    ExportRepro,
}

/// The fixed keys `handleDebugKeys` tests, in its switch order (1.21.5 key
/// codes 49/50/51, 65/66/67/68, 71/72/73, 76, 78, 80/81, 83/84, 293).
pub const ACTIONS: [(&str, DebugAction); 17] = [
    ("key.keyboard.1", DebugAction::ProfilingChart),
    ("key.keyboard.2", DebugAction::FpsCharts),
    ("key.keyboard.3", DebugAction::NetworkCharts),
    ("key.keyboard.a", DebugAction::ReloadChunks),
    ("key.keyboard.b", DebugAction::ShowHitboxes),
    ("key.keyboard.c", DebugAction::CopyLocation),
    ("key.keyboard.d", DebugAction::ClearChat),
    ("key.keyboard.g", DebugAction::ShowChunkBorders),
    ("key.keyboard.h", DebugAction::AdvancedTooltips),
    ("key.keyboard.i", DebugAction::CopyRecreateCommand),
    ("key.keyboard.l", DebugAction::Profiling),
    ("key.keyboard.n", DebugAction::Spectate),
    ("key.keyboard.p", DebugAction::FocusPause),
    ("key.keyboard.q", DebugAction::Help),
    ("key.keyboard.s", DebugAction::DumpDynamicTextures),
    ("key.keyboard.t", DebugAction::ReloadResourcePacks),
    ("key.keyboard.f4", DebugAction::SwitchGameMode),
];

/// Horizon's own debug keys: fixed, so they never enter the options table that
/// vanilla parity compares. Off until the AI Agent page enables them; `Game`
/// decides that in `debug_action`.
const HORIZON_ACTIONS: [(&str, DebugAction); 2] = [
    ("key.keyboard.r", DebugAction::RecordSession),
    ("key.keyboard.e", DebugAction::ExportRepro),
];

/// GLFW's key actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Release,
    Press,
    Repeat,
}

/// The screen open when a key reaches the game (after the screen itself
/// passed on it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenScreen {
    None,
    /// `PauseScreen` without its menu (F3+Escape).
    PauseWithoutMenu,
    GameModeSwitcher,
    Other,
}

/// What the game does for `KeyboardHandler.keyPress`.
pub trait DebugHost {
    fn screen(&self) -> OpenScreen;
    /// `DebugScreenOverlay.toggleOverlay`.
    fn toggle_overlay(&mut self);
    /// `Minecraft.pauseGame(suppressPauseMenu)`.
    fn pause_game(&mut self, without_menu: bool);
    /// One matching fixed key of `handleDebugKeys`; whether its condition held
    /// (vanilla's `debugAction = true`). `shift`: `event.hasShiftDown()`.
    fn debug_action(&mut self, action: DebugAction, shift: bool) -> bool;
}

/// What `KeyboardHandler.tick` reports while the debug crash keys are held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashNotice {
    /// `debug.crash.message`, a second after the keys went down.
    Message,
    /// `debug.crash.warning` with the seconds left.
    Warning(i32),
    /// "Manually triggered debug crash".
    Crash,
}

/// `KeyboardHandler`'s state, with the down state of F3.
#[derive(Clone, Debug, Default)]
pub struct DebugKeys {
    pub used_debug_key_as_modifier: bool,
    /// `debugCrashKeyTime`: when the crash keys went down (milliseconds),
    /// 0 never, -1 released.
    pub crash_key_time: i64,
    pub crash_key_reported_time: i64,
    pub crash_key_reported_count: i64,
    /// Whether F3 is held.
    pub modifier_down: bool,
}

impl DebugKeys {
    /// `keyPress` once the open screen (if any) did not take the key. `key`
    /// is the physical key's name (`key.keyboard.f3`); `crash_key_down`
    /// whether C is held (`InputConstants.isKeyDown`).
    /// Returns whether the key goes on to the game's key mappings
    /// (`KeyMapping.set(key, true)` and `click`): only without a screen and
    /// when it ran no debug action.
    #[allow(clippy::too_many_arguments)]
    pub fn key_press(
        &mut self,
        host: &mut impl DebugHost,
        key: &str,
        action: KeyAction,
        shift: bool,
        crash_key_down: bool,
        now: i64,
    ) -> bool {
        // InputConstants.isKeyDown(292): F3 is down, including on its press event.
        let modifier_down = if key == MODIFIER {
            action != KeyAction::Release
        } else {
            self.modifier_down
        };
        self.modifier_down = modifier_down;
        let crash = crash_key_down;
        if self.crash_key_time > 0 {
            if !crash || !modifier_down {
                self.crash_key_time = -1;
            }
        } else if crash && modifier_down {
            self.used_debug_key_as_modifier = true;
            self.crash_key_time = now;
            self.crash_key_reported_time = now;
            self.crash_key_reported_count = 0;
        }
        let screen = host.screen();
        let handles_game = screen == OpenScreen::None;
        // `$$17`: no screen, or PauseScreen without its menu. GameModeSwitcher
        // is Horizon's own non-pausing screen (the game handles its keys).
        let handles_global = handles_game
            || matches!(
                screen,
                OpenScreen::PauseWithoutMenu | OpenScreen::GameModeSwitcher
            );
        if action == KeyAction::Release {
            // KeyMapping.set(key, false); release of F3 toggles the overlay
            // unless the key was used as a modifier or a screen is up.
            if handles_global && key == MODIFIER {
                if self.used_debug_key_as_modifier {
                    self.used_debug_key_as_modifier = false;
                } else {
                    host.toggle_overlay();
                }
            }
            return false;
        }
        let mut did = false;
        if handles_global && key == ESCAPE {
            host.pause_game(modifier_down);
            did = modifier_down;
        } else if modifier_down && handles_global {
            did = self.handle_debug_keys(host, key, shift, now);
        }
        self.used_debug_key_as_modifier |= did;
        // KeyMapping.set(key, !did) for the game, setDown(!did) behind a screen.
        handles_game && !did
    }
    /// `handleDebugKeys`: the fixed key's action, once.
    fn handle_debug_keys(
        &mut self,
        host: &mut impl DebugHost,
        key: &str,
        shift: bool,
        now: i64,
    ) -> bool {
        // Once the crash keys have been down a tenth of a second.
        if self.crash_key_time > 0 && self.crash_key_time < now - 100 {
            return true;
        }
        let mut did = false;
        for (fixed, action) in ACTIONS {
            if key == fixed {
                did |= host.debug_action(action, shift);
            }
        }
        for (fixed, action) in HORIZON_ACTIONS {
            if key == fixed {
                did |= host.debug_action(action, shift);
            }
        }
        did
    }
    /// `KeyboardHandler.tick`.
    pub fn tick(&mut self, now: i64) -> Option<CrashNotice> {
        if self.crash_key_time <= 0 {
            return None;
        }
        let remaining = 10000 - (now - self.crash_key_time);
        let reported = now - self.crash_key_reported_time;
        if remaining < 0 {
            return Some(CrashNotice::Crash);
        }
        if reported >= 1000 {
            let notice = if self.crash_key_reported_count == 0 {
                CrashNotice::Message
            } else {
                // Mth.ceil(remainingTime / 1000.0F).
                CrashNotice::Warning((remaining as f32 / 1000.0).ceil() as i32)
            };
            self.crash_key_reported_time = now;
            self.crash_key_reported_count += 1;
            return Some(notice);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Host {
        screen: Option<OpenScreen>,
        overlay: u32,
        paused: Vec<bool>,
        actions: Vec<(DebugAction, bool)>,
        /// Actions whose condition fails (no player, reduced debug info...).
        refused: Vec<DebugAction>,
    }
    impl DebugHost for Host {
        fn screen(&self) -> OpenScreen {
            self.screen.unwrap_or(OpenScreen::None)
        }
        fn toggle_overlay(&mut self) {
            self.overlay += 1;
        }
        fn pause_game(&mut self, without_menu: bool) {
            self.paused.push(without_menu);
        }
        fn debug_action(&mut self, action: DebugAction, shift: bool) -> bool {
            self.actions.push((action, shift));
            !self.refused.contains(&action)
        }
    }
    const F3: &str = MODIFIER;

    fn press(k: &mut DebugKeys, h: &mut Host, key: &str, now: i64) -> bool {
        k.key_press(h, key, KeyAction::Press, false, false, now)
    }
    fn press_c(
        k: &mut DebugKeys,
        h: &mut Host,
        key: &str,
        shift: bool,
        crash_key_down: bool,
        now: i64,
    ) -> bool {
        k.key_press(h, key, KeyAction::Press, shift, crash_key_down, now)
    }
    fn release(k: &mut DebugKeys, h: &mut Host, key: &str) -> bool {
        k.key_press(h, key, KeyAction::Release, false, false, 0)
    }

    #[test]
    fn the_fixed_keys_match_vanillas_handle_debug_keys() {
        assert_eq!(
            ACTIONS,
            [
                ("key.keyboard.1", DebugAction::ProfilingChart),
                ("key.keyboard.2", DebugAction::FpsCharts),
                ("key.keyboard.3", DebugAction::NetworkCharts),
                ("key.keyboard.a", DebugAction::ReloadChunks),
                ("key.keyboard.b", DebugAction::ShowHitboxes),
                ("key.keyboard.c", DebugAction::CopyLocation),
                ("key.keyboard.d", DebugAction::ClearChat),
                ("key.keyboard.g", DebugAction::ShowChunkBorders),
                ("key.keyboard.h", DebugAction::AdvancedTooltips),
                ("key.keyboard.i", DebugAction::CopyRecreateCommand),
                ("key.keyboard.l", DebugAction::Profiling),
                ("key.keyboard.n", DebugAction::Spectate),
                ("key.keyboard.p", DebugAction::FocusPause),
                ("key.keyboard.q", DebugAction::Help),
                ("key.keyboard.s", DebugAction::DumpDynamicTextures),
                ("key.keyboard.t", DebugAction::ReloadResourcePacks),
                ("key.keyboard.f4", DebugAction::SwitchGameMode),
            ]
        );
        // 26.x's F3+V (dump version) and F3+X (improved transparency) are not
        // 1.21.5 debug keys and pass through to the game.
        for key in ["key.keyboard.v", "key.keyboard.x"] {
            let (mut k, mut h) = (DebugKeys::default(), Host::default());
            press(&mut k, &mut h, F3, 0);
            assert!(press(&mut k, &mut h, key, 1), "{key}");
            assert!(h.actions.is_empty(), "{key}: {:?}", h.actions);
            release(&mut k, &mut h, F3);
            assert_eq!(h.overlay, 1);
        }
    }

    #[test]
    fn f3_alone_toggles_the_overlay_on_release() {
        let (mut k, mut h) = (DebugKeys::default(), Host::default());
        assert!(press(&mut k, &mut h, F3, 0));
        assert!(k.modifier_down);
        assert_eq!(h.overlay, 0);
        assert!(!release(&mut k, &mut h, F3));
        assert_eq!(h.overlay, 1);
        assert!(!k.modifier_down);
    }

    #[test]
    fn a_combination_runs_its_action_and_keeps_the_overlay() {
        let (mut k, mut h) = (DebugKeys::default(), Host::default());
        press(&mut k, &mut h, F3, 0);
        // F3+G: the action, and G does not reach the game.
        assert!(!press(&mut k, &mut h, "key.keyboard.g", 10));
        assert_eq!(h.actions, [(DebugAction::ShowChunkBorders, false)]);
        release(&mut k, &mut h, "key.keyboard.g");
        release(&mut k, &mut h, F3);
        assert_eq!(h.overlay, 0);
        // The next F3 alone toggles again.
        press(&mut k, &mut h, F3, 20);
        release(&mut k, &mut h, F3);
        assert_eq!(h.overlay, 1);
    }

    #[test]
    fn c_copies_the_location_and_holds_the_crash_keys() {
        let (mut k, mut h) = (DebugKeys::default(), Host::default());
        press(&mut k, &mut h, F3, 0);
        press_c(&mut k, &mut h, "key.keyboard.c", true, true, 5);
        assert_eq!(h.actions, [(DebugAction::CopyLocation, true)]);
        // The crash keys are down: from a tenth of a second on, debug keys
        // are swallowed.
        assert_eq!(k.crash_key_time, 5);
        press_c(&mut k, &mut h, "key.keyboard.c", false, true, 50);
        assert_eq!(h.actions.len(), 2);
        assert!(!press_c(
            &mut k,
            &mut h,
            "key.keyboard.c",
            false,
            true,
            200
        ));
        assert_eq!(h.actions.len(), 2);
    }

    #[test]
    fn held_crash_keys_warn_every_second_then_crash() {
        let (mut k, mut h) = (DebugKeys::default(), Host::default());
        press(&mut k, &mut h, F3, 0);
        press_c(&mut k, &mut h, "key.keyboard.c", false, true, 1000);
        assert_eq!(k.tick(1500), None);
        assert_eq!(k.tick(2000), Some(CrashNotice::Message));
        assert_eq!(k.tick(2999), None);
        assert_eq!(k.tick(3000), Some(CrashNotice::Warning(8)));
        assert_eq!(k.tick(4100), Some(CrashNotice::Warning(7)));
        assert_eq!(k.tick(11_000), Some(CrashNotice::Warning(0)));
        assert_eq!(k.tick(11_001), Some(CrashNotice::Crash));
        // Releasing either key stops it on the next key event.
        let mut k2 = DebugKeys::default();
        press(&mut k2, &mut h, F3, 0);
        press_c(&mut k2, &mut h, "key.keyboard.c", false, true, 1000);
        k2.key_press(
            &mut h,
            "key.keyboard.c",
            KeyAction::Release,
            false,
            false,
            1200,
        );
        assert_eq!(k2.crash_key_time, -1);
        assert_eq!(k2.tick(20_000), None);
        // The crash used F3 as a modifier: its release does not toggle the overlay.
        release(&mut k2, &mut h, F3);
        assert_eq!(h.overlay, 0);
    }

    #[test]
    fn refused_actions_do_not_count() {
        let (mut k, mut h) = (DebugKeys::default(), Host::default());
        h.refused.push(DebugAction::ShowHitboxes);
        press(&mut k, &mut h, F3, 0);
        // F3+B without a player (or with reduced debug info): B reaches the
        // game and F3's release still toggles the overlay.
        assert!(press(&mut k, &mut h, "key.keyboard.b", 1));
        release(&mut k, &mut h, F3);
        assert_eq!(h.overlay, 1);
    }

    #[test]
    fn escape_pauses_with_or_without_the_menu() {
        let (mut k, mut h) = (DebugKeys::default(), Host::default());
        assert!(press(&mut k, &mut h, "key.keyboard.escape", 0));
        press(&mut k, &mut h, F3, 1);
        assert!(!press(&mut k, &mut h, "key.keyboard.escape", 2));
        assert_eq!(h.paused, [false, true]);
        release(&mut k, &mut h, F3);
        assert_eq!(h.overlay, 0);
        // Behind another screen, Escape is the screen's.
        h.screen = Some(OpenScreen::Other);
        press(&mut k, &mut h, "key.keyboard.escape", 3);
        assert_eq!(h.paused.len(), 2);
    }

    #[test]
    fn behind_a_screen_combinations_do_nothing_and_keys_stay_with_the_screen() {
        let (mut k, mut h) = (DebugKeys::default(), Host::default());
        h.screen = Some(OpenScreen::Other);
        assert!(!press(&mut k, &mut h, F3, 0));
        assert!(k.modifier_down);
        assert!(!press(&mut k, &mut h, "key.keyboard.h", 1));
        assert!(h.actions.is_empty());
        release(&mut k, &mut h, F3);
        assert_eq!(h.overlay, 0);
    }

    #[test]
    fn switch_mode_uses_f4() {
        let (mut k, mut h) = (DebugKeys::default(), Host::default());
        press(&mut k, &mut h, F3, 0);
        assert!(!press(&mut k, &mut h, "key.keyboard.f4", 1));
        assert_eq!(h.actions, [(DebugAction::SwitchGameMode, false)]);
    }

    #[test]
    fn f4_works_while_paused_without_menu() {
        let (mut k, mut h) = (DebugKeys::default(), Host::default());
        h.screen = Some(OpenScreen::PauseWithoutMenu);
        press(&mut k, &mut h, F3, 0);
        assert!(!press(&mut k, &mut h, "key.keyboard.f4", 1));
        assert_eq!(h.actions, [(DebugAction::SwitchGameMode, false)]);
    }

    #[test]
    fn switcher_modifier_release_does_not_toggle_the_debug_overlay() {
        let (mut k, mut h) = (DebugKeys::default(), Host::default());
        press(&mut k, &mut h, F3, 0);
        assert!(!press(&mut k, &mut h, "key.keyboard.f4", 1));
        assert_eq!(h.actions, [(DebugAction::SwitchGameMode, false)]);
        h.screen = Some(OpenScreen::GameModeSwitcher);
        release(&mut k, &mut h, "key.keyboard.f4");
        release(&mut k, &mut h, F3);
        assert!(!k.modifier_down);
        assert_eq!(h.overlay, 0);
    }

    #[test]
    fn overlay_toggles_on_f3_release_while_paused_without_menu() {
        let (mut k, mut h) = (DebugKeys::default(), Host::default());
        h.screen = Some(OpenScreen::PauseWithoutMenu);
        press(&mut k, &mut h, F3, 0);
        release(&mut k, &mut h, F3);
        assert_eq!(h.overlay, 1);
    }
}
