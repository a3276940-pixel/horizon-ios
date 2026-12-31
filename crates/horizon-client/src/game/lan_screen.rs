//! ShareToLanScreen (1.21.5's "Open to LAN"): the game mode guests get, whether
//! everyone may use commands, and the port, then Start LAN World
//! (`IntegratedServer.publishServer`). The pause menu offers it while the
//! singleplayer world is not published. `Screen::WorldOptions` shows it (the
//! name of the 26.x screen it replaced).
use super::{Game, Screen, integrated::ServerOptions, lan::LanSettings};
use horizon_client::{
    hud::{HudBatch, rgba},
    text::Text,
    ui::{self, EditBox},
    widgets::{self, Narratable},
};
use horizon_client_input::events::KeyInput as KeyEvent;
use horizon_protocol::packets::play;
use winit::keyboard::{KeyCode, PhysicalKey};

/// ShareToLanScreen.PORT_LOWER_BOUND / PORT_HIGHER_BOUND.
const PORT_MIN: i64 = 1024;
const PORT_MAX: i64 = 65535;
/// The game mode button's values in its order (GameType ids: SURVIVAL,
/// SPECTATOR, CREATIVE, ADVENTURE).
const MODES: [i32; 4] = [0, 3, 1, 2];
const MODE_NAMES: [&str; 4] = ["survival", "creative", "adventure", "spectator"];
/// ShareToLanScreen.INVALID_PORT_COLOR (0xFF5555) and EditBox's default text
/// colour (0xE0E0E0), as `rgba` packs them (ABGR).
const INVALID_COLOR: u32 = 0xFF55_55FF;
const TEXT_COLOR: u32 = 0xFFE0_E0E0;

/// The screen's widgets, in tab order.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Widget {
    GameMode,
    Commands,
    Port,
    Start,
    Cancel,
}
const WIDGETS: [Widget; 5] = [
    Widget::GameMode,
    Widget::Commands,
    Widget::Port,
    Widget::Start,
    Widget::Cancel,
];

pub(super) struct WorldOptions {
    /// Index into [`MODES`].
    mode: usize,
    commands: bool,
    hardcore: bool,
    port_box: EditBox,
    /// The port to publish on: the typed one, or a free one while the box is empty.
    port: u16,
    /// tryParsePort's message for the typed text, None when it is usable.
    port_error: Option<Text>,
    /// The text `port_error` was worked out for.
    parsed: Option<String>,
    focused: Option<Widget>,
}

fn generic_value(label: &str, value: Text) -> Text {
    Text::translate(
        "options.generic_value",
        &[Text::translate(label, &[]), value],
    )
}

fn invalid_port() -> Text {
    Text::translate(
        "lanServer.port.invalid",
        &[Text::literal("1024"), Text::literal("65535")],
    )
}

impl WorldOptions {
    pub(super) fn clear_click_focus(&mut self) {
        if self.focused != Some(Widget::Port) {
            self.focused = None;
        }
    }
    fn mode_id(&self) -> i32 {
        MODES[self.mode]
    }
    /// ShareToLanScreen.tryParsePort: a blank box takes a free port; else a
    /// number from 1024 to 65535 that is free.
    fn update_port(&mut self) {
        let text = self.port_box.value.clone();
        if self.parsed.as_deref() == Some(text.as_str()) {
            return;
        }
        self.parsed = Some(text.clone());
        self.port_error = if text.trim().is_empty() {
            self.port = horizon_client::lan::available_port();
            None
        } else {
            match text.parse::<i32>() {
                Ok(p) if (PORT_MIN..=PORT_MAX).contains(&i64::from(p)) => {
                    self.port = p as u16;
                    let free = std::net::TcpListener::bind(("0.0.0.0", self.port)).is_ok();
                    (!free).then(|| {
                        Text::translate(
                            "lanServer.port.unavailable",
                            &[Text::literal("1024"), Text::literal("65535")],
                        )
                    })
                }
                // Integer.parseInt succeeded: the port keeps the number.
                Ok(p) => {
                    self.port = p as u16;
                    Some(invalid_port())
                }
                Err(_) => {
                    self.port = horizon_client::lan::available_port();
                    Some(invalid_port())
                }
            }
        };
        self.port_box.text_color = if self.port_error.is_some() {
            INVALID_COLOR
        } else {
            TEXT_COLOR
        };
    }
    /// The widgets' rectangles: ShareToLanScreen.init.
    fn rect(w: f32, h: f32, b: Widget) -> (f32, f32, f32) {
        let mid = (w / 2.0).floor();
        match b {
            Widget::GameMode => (mid - 155.0, 100.0, 150.0),
            Widget::Commands => (mid + 5.0, 100.0, 150.0),
            Widget::Port => (mid - 75.0, 160.0, 150.0),
            Widget::Start => (mid - 155.0, h - 28.0, 150.0),
            Widget::Cancel => (mid + 5.0, h - 28.0, 150.0),
        }
    }
    fn hit(cursor: (f32, f32), w: f32, h: f32) -> Option<Widget> {
        WIDGETS.into_iter().find(|&b| {
            let (x, y, bw) = Self::rect(w, h, b);
            ui::hovered(cursor, x, y, bw, 20.0)
        })
    }
    fn active(&self, b: Widget) -> bool {
        b != Widget::Start || self.port_error.is_none()
    }
    fn label(&self, b: Widget) -> Text {
        match b {
            Widget::GameMode => generic_value(
                "selectWorld.gameMode",
                Text::translate(
                    &format!(
                        "selectWorld.gameMode.{}",
                        MODE_NAMES[self.mode_id() as usize]
                    ),
                    &[],
                ),
            ),
            Widget::Commands => generic_value(
                "selectWorld.allowCommands",
                Text::translate(
                    if self.commands {
                        "options.on"
                    } else {
                        "options.off"
                    },
                    &[],
                ),
            ),
            Widget::Start => Text::translate("lanServer.start", &[]),
            Widget::Cancel => Text::translate("gui.cancel", &[]),
            Widget::Port => Text::translate("lanServer.port", &[]),
        }
    }
    /// CycleButton.onPress: the next value, the previous with Shift.
    fn cycle(&mut self, b: Widget, back: bool) {
        match b {
            Widget::GameMode => {
                self.mode = if back {
                    (self.mode + MODES.len() - 1) % MODES.len()
                } else {
                    (self.mode + 1) % MODES.len()
                };
            }
            Widget::Commands => self.commands = !self.commands,
            _ => {}
        }
    }
}

impl Game<'_> {
    /// 26.x servers' world options answers; 1.21.5 sends none of them.
    pub(super) fn remote_world_options_permission(&mut self, _permission: bool) {}
    pub(super) fn remote_world_options_difficulty(&mut self, _difficulty: u8, _locked: bool) {
        // ClientPacketListener.handleChangeDifficulty: Options shows the new state.
        self.refresh_difficulty_view();
    }
    pub(super) fn remote_world_options_rules(&mut self, _entries: Vec<play::GameRuleEntry>) {}

    /// PauseScreen's "Open to LAN": `new ShareToLanScreen(this)`, whose init reads the
    /// server's default game mode and `isAllowCommands`.
    pub(super) fn open_world_options(&mut self) {
        let state = match &self.integrated {
            Some(server) => match server.call(|g| g.server_options()) {
                Some(state) => state,
                None => return,
            },
            None => self.local_server_options(),
        };
        let mut port_box = EditBox::new(0.0, 0.0, 150.0, 20.0);
        port_box.message = super::screen_info::tr("lanServer.port", &[]);
        port_box.text_color = TEXT_COLOR;
        self.world_options = Some(WorldOptions {
            mode: MODES
                .iter()
                .position(|&m| m == state.default_mode)
                .unwrap_or(0),
            commands: state.cheats,
            hardcore: state.hardcore,
            port_box,
            port: horizon_client::lan::available_port(),
            port_error: None,
            parsed: None,
            focused: None,
        });
        self.screen = Screen::WorldOptions;
    }

    pub(super) fn close_world_options(&mut self) {
        self.world_options = None;
        self.screen = Screen::Paused;
    }

    /// Escape: `onClose`, back to the pause menu.
    pub(super) fn world_options_escape(&mut self) {
        self.close_world_options();
    }

    pub(super) fn draw_world_options(&mut self, batch: &mut HudBatch) {
        let Some(mut o) = self.world_options.take() else {
            return;
        };
        o.update_port();
        let atlas = &self.gui.atlas;
        let (w, h) = (batch.width, batch.height);
        let cursor = self.cursor;
        widgets::begin_screen(|| {
            widgets::ScreenInfo::new(
                "share_to_lan",
                super::screen_info::tr("lanServer.title", &[]),
            )
        });
        ui::menu_background(batch, atlas, 0.0, 0.0, w, h, true);
        let mut tooltip = None;
        for b in WIDGETS {
            let (x, y, bw) = WorldOptions::rect(w, h, b);
            let active = o.active(b);
            let hover = ui::hovered(cursor, x, y, bw, 20.0);
            if b == Widget::Port {
                o.port_box.x = x;
                o.port_box.y = y;
                o.port_box.focused = o.focused == Some(Widget::Port);
                o.port_box.draw(batch, atlas, None);
                if o.port_box.value.is_empty() {
                    // setHint: the free port, dark gray.
                    batch.text_styled(
                        atlas,
                        &Text::literal(o.port.to_string()),
                        o.port_box.text_x(),
                        o.port_box.text_y(),
                        rgba(0x55, 0x55, 0x55, 255),
                        true,
                    );
                }
                if (hover || o.port_box.focused)
                    && let Some(e) = &o.port_error
                {
                    tooltip = Some(e.clone());
                }
                continue;
            }
            let lit = active && (hover || o.focused == Some(b));
            let label = o.label(b);
            match b {
                Widget::Start | Widget::Cancel => ui::action_button(
                    batch,
                    atlas,
                    if b == Widget::Start {
                        widgets::Action::Apply
                    } else {
                        widgets::Action::Cancel
                    },
                    x,
                    y,
                    bw,
                    20.0,
                    &label,
                    active,
                    lit,
                ),
                _ => ui::button_as(batch, atlas, x, y, bw, 20.0, &label, active, lit, |rect| {
                    Narratable::button(label.plain(), rect, active)
                }),
            }
        }
        // ShareToLanScreen.render: the title and the two captions, centred with shadow.
        for (key, y) in [
            ("lanServer.title", 50.0),
            ("lanServer.otherPlayers", 82.0),
            ("lanServer.port", 142.0),
        ] {
            let t = Text::translate(key, &[]);
            let tw = atlas.font.width_text(&t);
            let x = (w / 2.0).floor() - (tw / 2.0).floor();
            batch.text_styled(atlas, &t, x, y, u32::MAX, true);
        }
        // Tooltip.create: split at 170 pixels.
        if let Some(tip) = tooltip {
            let lines: Vec<Text> = atlas
                .font
                .split_lines(&tip, 170.0)
                .into_iter()
                .map(|(line, _)| line)
                .collect();
            ui::tooltip(batch, atlas, &lines, cursor);
        }
        self.world_options = Some(o);
    }

    /// CycleButton.mouseScrolled: the wheel cycles the button under the cursor.
    pub(super) fn world_options_scroll(&mut self, delta: f32) {
        let (w, h) = self.gui_size();
        let cursor = self.cursor;
        let Some(o) = self.world_options.as_mut() else {
            return;
        };
        if let Some(b @ (Widget::GameMode | Widget::Commands)) = WorldOptions::hit(cursor, w, h) {
            o.cycle(b, delta > 0.0);
        }
    }
    pub(super) fn world_options_drag(&mut self) {
        let atlas = &self.gui.atlas;
        if let Some(o) = self.world_options.as_mut()
            && o.focused == Some(Widget::Port)
        {
            o.port_box.drag_to(atlas, self.cursor.0);
        }
    }
    pub(super) fn world_options_release(&mut self) {}

    pub(super) fn world_options_click(&mut self) {
        let (w, h) = self.gui_size();
        let shift = self.has_shift_down();
        let Some(mut o) = self.world_options.take() else {
            return;
        };
        let hit = WorldOptions::hit(self.cursor, w, h);
        o.focused = hit;
        match hit {
            Some(Widget::Port) => {
                o.port_box
                    .click(&self.gui.atlas, self.cursor.0, shift, false);
                self.world_options = Some(o);
            }
            Some(b) if o.active(b) => {
                self.audio.play_button_click();
                self.world_options = Some(o);
                self.press_world_options(b, shift);
            }
            _ => self.world_options = Some(o),
        }
    }

    fn press_world_options(&mut self, b: Widget, back: bool) {
        match b {
            Widget::GameMode | Widget::Commands => {
                if let Some(o) = self.world_options.as_mut() {
                    o.cycle(b, back);
                }
            }
            Widget::Cancel => self.close_world_options(),
            Widget::Start => {
                if let Some(o) = self.world_options.take() {
                    self.start_lan_world(o);
                }
            }
            Widget::Port => {}
        }
    }

    /// Start LAN World: close the screens, `publishServer(gameMode, commands, port)`,
    /// then the chat line (PublishCommand.getSuccessMessage, or `commands.publish.failed`).
    fn start_lan_world(&mut self, o: WorldOptions) {
        self.world_options = None;
        self.screen = Screen::Playing;
        self.capture(true);
        let settings = LanSettings {
            port: o.port,
            guest_commands: o.commands,
            // IntegratedServer.getForcedGameType: none for a hardcore world.
            force_game_mode: !o.hardcore,
            game_mode: Some(o.mode_id()),
        };
        if self.lan_open(settings).is_err() {
            self.system_message(Text::translate("commands.publish.failed", &[]));
        }
    }

    pub(super) fn world_options_key(&mut self, event: &KeyEvent) {
        if event.state != winit::event::ElementState::Pressed {
            return;
        }
        let PhysicalKey::Code(key) = event.physical_key else {
            return;
        };
        let ctrl = self.has_control_down_with_quirk();
        let shortcut = self.edit_shortcut(event);
        let shift = self.has_shift_down();
        let Some(o) = self.world_options.as_mut() else {
            return;
        };
        if o.focused == Some(Widget::Port) {
            if let Some(shortcut) = shortcut {
                o.port_box.shortcut(shortcut, &mut self.clipboard);
                return;
            }
            if key != KeyCode::Tab && o.port_box.key(key, ctrl, shift) {
                return;
            }
        }
        match key {
            // Screen.changeFocus: Tab moves through the widgets, Shift+Tab back.
            KeyCode::Tab => {
                let at = o.focused.and_then(|f| WIDGETS.iter().position(|&w| w == f));
                let n = WIDGETS.len();
                let next = match (at, shift) {
                    (None, false) => 0,
                    (None, true) => n - 1,
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                };
                o.focused = Some(WIDGETS[next]);
            }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                if let Some(b) = o.focused.filter(|&b| b != Widget::Port && o.active(b)) {
                    self.audio.play_button_click();
                    self.press_world_options(b, shift);
                }
            }
            _ => {}
        }
    }

    pub(super) fn world_options_typing(&self) -> bool {
        self.world_options
            .as_ref()
            .is_some_and(|o| o.focused == Some(Widget::Port))
    }

    /// Text typed into the port box (the keyboard, or a controller's
    /// on-screen keyboard), and its backspace.
    pub(super) fn world_options_text(&mut self, text: Option<&str>) {
        let Some(o) = self
            .world_options
            .as_mut()
            .filter(|o| o.focused == Some(Widget::Port))
        else {
            return;
        };
        match text {
            Some(text) => {
                let typed: String = text.chars().filter(|c| !c.is_control()).collect();
                if !typed.is_empty() {
                    o.port_box.insert_text(&typed);
                }
            }
            None => {
                o.port_box.key(KeyCode::Backspace, false, false);
            }
        }
    }

    /// ShareToLanScreen's state for a world run in the frame.
    fn local_server_options(&self) -> ServerOptions {
        self.server_options()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(mode: i32, commands: bool) -> WorldOptions {
        WorldOptions {
            mode: MODES.iter().position(|&m| m == mode).unwrap(),
            commands,
            hardcore: false,
            port_box: EditBox::new(0.0, 0.0, 150.0, 20.0),
            port: 25565,
            port_error: None,
            parsed: None,
            focused: None,
        }
    }

    #[test]
    fn the_game_mode_cycles_in_vanillas_order() {
        let mut o = screen(0, false);
        let mut seen = vec![o.mode_id()];
        for _ in 0..4 {
            o.cycle(Widget::GameMode, false);
            seen.push(o.mode_id());
        }
        // SURVIVAL, SPECTATOR, CREATIVE, ADVENTURE, then round again.
        assert_eq!(seen, [0, 3, 1, 2, 0]);
        o.cycle(Widget::GameMode, true);
        assert_eq!(o.mode_id(), 2);
        o.cycle(Widget::Commands, false);
        assert!(o.commands);
    }

    #[test]
    fn ports_follow_try_parse_port() {
        let mut o = screen(1, true);
        o.port_box.set_value("80");
        o.update_port();
        assert!(o.port_error.is_some() && !o.active(Widget::Start));
        assert_eq!(o.port_box.text_color, INVALID_COLOR);
        o.port_box.set_value("abc");
        o.update_port();
        assert!(o.port_error.is_some());
        o.port_box.set_value("");
        o.update_port();
        assert!(o.port_error.is_none() && o.active(Widget::Start));
        assert_eq!(o.port_box.text_color, TEXT_COLOR);
    }

    #[test]
    fn widgets_sit_where_share_to_lan_screen_puts_them() {
        let at = |b| WorldOptions::rect(427.0, 240.0, b);
        assert_eq!(at(Widget::GameMode), (58.0, 100.0, 150.0));
        assert_eq!(at(Widget::Commands), (218.0, 100.0, 150.0));
        assert_eq!(at(Widget::Port), (138.0, 160.0, 150.0));
        assert_eq!(at(Widget::Start), (58.0, 212.0, 150.0));
        assert_eq!(at(Widget::Cancel), (218.0, 212.0, 150.0));
    }
}
