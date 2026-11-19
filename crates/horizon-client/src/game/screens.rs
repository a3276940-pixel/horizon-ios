//! The pause menu (PauseScreen, with its FeedbackSubScreen) and death screen
//! (DeathScreen) layouts.
use super::{Game, Screen};
use horizon_client::{
    Result,
    confirm_screen::Confirm,
    hud::{HudBatch, rgba},
    text::{self, Text},
    ui,
    widgets::{self, ScreenInfo},
};
use winit::keyboard::KeyCode;

impl Screen {
    /// Screen.extractBackground for non-isInGameUi screens, and
    /// PauseScreen.extractBackground only when showPauseMenu is true.
    pub(super) fn blurs_background(self, pause_menu: bool) -> bool {
        match self {
            Self::Paused => pause_menu,
            Self::Options
            | Self::Stats
            | Self::Advancements
            | Self::WorldOptions
            | Self::Social
            | Self::ServerLinks
            | Self::Mods
            | Self::ConfirmLink
            | Self::ConfirmLockDifficulty => true,
            Self::Playing
            | Self::GameModeSwitcher
            | Self::Chat
            | Self::Creative
            | Self::Inventory
            | Self::Dead
            | Self::CommandBlock
            | Self::BlockEditor
            | Self::Mod => false,
            // WinScreen.extractBackground: the poem fills the screen with the End portal, the
            // credits alone blur. Game::menu_blur knows which one rolls.
            Self::Win => false,
        }
    }
}

/// The pause menu grid's origin: GridLayout of two 98px columns (padding 4),
/// aligned at (0.5, 0.25). An extra row holds the split screen guest settings.
fn pause_grid(w: f32, h: f32, extra_rows: u8) -> (f32, f32) {
    let (grid_w, grid_h) = (212.0, 166.0 + 24.0 * f32::from(extra_rows));
    (((w - grid_w) * 0.5).floor(), ((h - grid_h) * 0.25).floor())
}

const SPLIT_SETTINGS: &str = "horizon.pages.split_settings";
type PauseButton = (f32, f32, f32, &'static str, u8, bool);

/// PauseScreen.createPauseMenu (1.21.5): (x, y, width, label key, action id,
/// active). `links`: the server sent links, so row three is Feedback... and
/// Server Links instead of Give Feedback and Report Bugs. `share_lan`: a
/// singleplayer world not yet published, with Open to LAN where any other game
/// has Player Reporting. `split`: Horizon's split screen settings row.
/// https://mcsrc.dev/2/1.21.5/net/minecraft/client/gui/screens/PauseScreen
fn pause_buttons(
    w: f32,
    h: f32,
    remote: bool,
    links: bool,
    share_lan: bool,
    split: bool,
    mods: bool,
) -> Vec<PauseButton> {
    let (x0, y0) = pause_grid(w, h, u8::from(split));
    let down = if split { 24.0 } else { 0.0 };
    let mut v = vec![
        (x0 + 4.0, y0 + 50.0, 204.0, "menu.returnToGame", 0, true),
        (x0 + 4.0, y0 + 74.0, 98.0, "gui.advancements", 4, true),
        (x0 + 110.0, y0 + 74.0, 98.0, "gui.stats", 3, true),
    ];
    // With the client mods, ModMenu's `game_menu_button_style: replace` (the user's config):
    // the feedback button becomes "Mods" (full width when it was Send Feedback) and Report
    // Bugs is hidden (MixinGameMenu.onInitWidgets).
    if links {
        let (key, id) = if mods { (MODS, 31) } else { ("menu.feedback", 16) };
        v.push((x0 + 4.0, y0 + 98.0, 98.0, key, id, true));
        v.push((x0 + 110.0, y0 + 98.0, 98.0, "menu.server_links", 11, true));
    } else if mods {
        v.push((x0 + 4.0, y0 + 98.0, 204.0, MODS, 31, true));
    } else {
        v.extend(feedback_buttons(x0, y0 + 98.0));
    }
    if split {
        v.push((x0 + 4.0, y0 + 122.0, 204.0, SPLIT_SETTINGS, 30, true));
    }
    let (key, id) = if share_lan {
        ("menu.shareToLan", 9)
    } else {
        ("menu.playerReporting", 15)
    };
    v.extend([
        (x0 + 4.0, y0 + 122.0 + down, 98.0, "menu.options", 1, true),
        (x0 + 110.0, y0 + 122.0 + down, 98.0, key, id, true),
        (
            x0 + 4.0,
            y0 + 146.0 + down,
            204.0,
            if remote {
                "menu.disconnect"
            } else {
                "menu.returnToMenu"
            },
            2,
            true,
        ),
    ]);
    v
}
/// ModMenu's button text (`modmenu.title`).
const MODS: &str = "horizon.menu.mods";
/// PauseScreen.addFeedbackButtons in a row at `y`: Give Feedback, then Report
/// Bugs (`active = !isSideSeries()`, and 1.21.5 is the main series).
fn feedback_buttons(x0: f32, y: f32) -> [PauseButton; 2] {
    [
        (x0 + 4.0, y, 98.0, "menu.sendFeedback", 13, true),
        (x0 + 110.0, y, 98.0, "menu.reportBugs", 12, true),
    ]
}
/// PauseScreen.FeedbackSubScreen: a HeaderAndFooterLayout (33 pixels above and
/// below) with the title, the feedback buttons' grid centred in the contents and
/// Back (200 wide) centred in the footer.
fn feedback_screen_buttons(w: f32, h: f32) -> Vec<PauseButton> {
    let x0 = ((w - 212.0) * 0.5).floor();
    let grid_top = 33.0 + ((h - 66.0 - 24.0) * 0.5).floor();
    let mut v = feedback_buttons(x0, grid_top + 4.0).to_vec();
    v.push((
        ((w - 200.0) * 0.5).floor(),
        h - 33.0 + 6.0,
        200.0,
        "gui.back",
        17,
        true,
    ));
    v
}
/// `CommonLinks.SNAPSHOT_BUGS_FEEDBACK`, behind `PauseScreen.REPORT_BUGS`.
const BUGS_LINK: &str = "https://aka.ms/snapshotbugs?ref=game";
/// `CommonLinks.RELEASE_FEEDBACK` / `SNAPSHOT_FEEDBACK`, by `WorldVersion.isStable()`.
fn feedback_link() -> &'static str {
    if horizon_core::version::STABLE {
        "https://aka.ms/javafeedback?ref=game"
    } else {
        "https://aka.ms/snapshotfeedback?ref=game"
    }
}
/// DeathScreen.init: a hardcore player can only spectate.
/// `DeathScreen.TitleConfirmScreen`: its title and the yes and no labels.
fn death_confirm_texts() -> (Text, [Text; 2]) {
    let t = |key: &str| Text::translate(key, &[]);
    (
        t("deathScreen.quit.confirm"),
        [t("deathScreen.titleScreen"), t("deathScreen.respawn")],
    )
}
fn death_buttons(w: f32, h: f32, hardcore: bool) -> [(f32, f32, &'static str, u8); 2] {
    let respawn = if hardcore {
        "deathScreen.spectate"
    } else {
        "deathScreen.respawn"
    };
    // DeathScreen.init: `width / 2 - 100`, `height / 4 + 72` and `+ 96`, in
    // int GUI pixels.
    let (x, y) = ((w.ceil() / 2.0).floor() - 100.0, (h.ceil() / 4.0).floor());
    [
        (x, y + 72.0, respawn, 0),
        (x, y + 96.0, "deathScreen.titleScreen", 1),
    ]
}
impl Game<'_> {
    /// Singleplayer also has a connection, backed by the integrated server.
    pub(super) fn external_server(&self) -> bool {
        self.remote.is_some() && self.integrated.is_none()
    }
    /// `hasSingleplayerServer() && !getSingleplayerServer().isPublished()`.
    fn pause_offers_lan(&self) -> bool {
        !self.external_server() && !self.options.split_guest && self.lan_port().is_none()
    }
    fn pause_menu_buttons(&self, w: f32, h: f32) -> Vec<PauseButton> {
        if self.pause_feedback {
            return feedback_screen_buttons(w, h);
        }
        pause_buttons(
            w,
            h,
            self.external_server(),
            !self.server_links().is_empty(),
            self.pause_offers_lan(),
            self.options.split_guest || self.split_hud.menu,
            self.malilib_configs.present(),
        )
    }
    pub(super) fn draw_pause_menu(&mut self, batch: &mut HudBatch) {
        let (w, h) = (batch.width, batch.height);
        let buttons = self.pause_menu_buttons(w, h);
        let atlas = &self.gui.atlas;
        ui::menu_background(batch, atlas, 0.0, 0.0, w, h, true);
        // PauseScreen's title at 40; FeedbackSubScreen's in its 33 pixel header.
        let (key, title_y) = if self.pause_feedback {
            ("menu.feedback.title", 12.0)
        } else {
            ("menu.game", 40.0)
        };
        let title = Text::translate(key, &[]);
        widgets::begin_screen(|| {
            ScreenInfo::new(
                if self.pause_feedback {
                    "feedback"
                } else {
                    "pause"
                },
                title.plain(),
            )
        });
        let tw = atlas.font.width_text(&title);
        batch.text_styled(
            atlas,
            &title,
            ((w - tw) / 2.0).floor(),
            title_y,
            u32::MAX,
            true,
        );
        for (x, y, bw, key, id, active) in buttons {
            let is_focused = self.pause_focus == Some(id);
            let hover = active && (ui::hovered(self.cursor, x, y, bw, 20.0) || is_focused);
            let label = if id == 31 {
                Text::literal("Mods")
            } else if self.options.split_guest && key == "menu.disconnect" {
                Text::translate("horizon.split.leave", &[])
            } else {
                Text::translate(key, &[])
            };
            let action = match id {
                0 | 17 => Some(horizon_client::widgets::Action::Back),
                2 => Some(horizon_client::widgets::Action::Exit),
                _ => None,
            };
            if let Some(action) = action {
                ui::action_button(batch, atlas, action, x, y, bw, 20.0, &label, active, hover);
            } else {
                ui::button(batch, atlas, x, y, bw, 20.0, &label, active, hover);
            }
        }
    }
    pub(super) fn execute_pause_action(&mut self, hit: u8) -> Result<()> {
        match hit {
            0 => {
                self.pause_focus = None;
                self.screen = Screen::Playing;
                self.capture(true);
            }
            1 => self.open_options(false),
            3 => self.open_stats(),
            4 => self.open_advancements(true),
            // `new ShareToLanScreen(this)`.
            9 => self.open_world_options(),
            // `new ServerLinksScreen(this, links)`.
            11 => {
                self.links_ui.scroll = 0.0;
                self.screen = Screen::ServerLinks;
            }
            // ConfirmLinkScreen.confirmLink(this, CommonLinks...) on the pause screen.
            12 => self.confirm_trusted_link(BUGS_LINK, Screen::Paused),
            13 => self.confirm_trusted_link(feedback_link(), Screen::Paused),
            // PauseScreen: `new SocialInteractionsScreen(this)`.
            15 => self.open_social(true),
            // `new FeedbackSubScreen(this)`, and its Back.
            16 | 17 => {
                self.pause_feedback = hit == 16;
                self.pause_focus = None;
            }
            30 => self.open_split_settings(),
            31 => {
                self.malilib_screen.open();
                self.screen = Screen::Mods;
            }
            2 => self.close_world()?,
            _ => {}
        }
        Ok(())
    }
    fn pause_gui_size(&self) -> (f32, f32) {
        let size = self
            .renderer
            .as_ref()
            .map_or([1, 1], |r| [r.config.width, r.config.height]);
        let b = HudBatch::new(size);
        (b.width, b.height)
    }
    pub(super) fn pause_click(&mut self) -> Result<()> {
        let (w, h) = self.pause_gui_size();
        let hit = self
            .pause_menu_buttons(w, h)
            .into_iter()
            .find(|b| b.5 && ui::hovered(self.cursor, b.0, b.1, b.2, 20.0))
            .map(|b| b.4);
        if let Some(id) = hit {
            self.pause_focus = Some(id);
            self.audio.play_button_click();
            self.execute_pause_action(id)?;
        }
        Ok(())
    }
    pub(super) fn pause_key(&mut self, key: KeyCode) -> Result<()> {
        let (w, h) = self.pause_gui_size();
        let rects: Vec<(u8, f32, f32, f32)> = self
            .pause_menu_buttons(w, h)
            .into_iter()
            .filter(|b| b.5)
            .map(|b| (b.4, b.0, b.1, b.2))
            .collect();
        let active_ids: Vec<u8> = rects.iter().map(|r| r.0).collect();
        if active_ids.is_empty() {
            return Ok(());
        }
        match key {
            KeyCode::Tab => {
                let reverse = self.has_shift_down();
                let pos = self
                    .pause_focus
                    .and_then(|cur| active_ids.iter().position(|&id| id == cur));
                let n = active_ids.len();
                let next = match (pos, reverse) {
                    (None, false) => 0,
                    (None, true) => n - 1,
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                };
                self.pause_focus = Some(active_ids[next]);
            }
            KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                let cur_id = self.pause_focus.unwrap_or(0);
                if let Some(cur) = rects.iter().find(|r| r.0 == cur_id) {
                    let (cx, cy) = (cur.1 + cur.3 / 2.0, cur.2 + 10.0);
                    let mut best: Option<(u8, f32)> = None;
                    for r in &rects {
                        if r.0 == cur_id {
                            continue;
                        }
                        let (rx, ry) = (r.1 + r.3 / 2.0, r.2 + 10.0);
                        let (dx, dy) = (rx - cx, ry - cy);
                        let valid = match key {
                            KeyCode::ArrowUp => dy < -4.0,
                            KeyCode::ArrowDown => dy > 4.0,
                            KeyCode::ArrowLeft => dx < -4.0,
                            KeyCode::ArrowRight => dx > 4.0,
                            _ => false,
                        };
                        if !valid {
                            continue;
                        }
                        let dist = match key {
                            KeyCode::ArrowUp | KeyCode::ArrowDown => dy.abs() + dx.abs() * 2.0,
                            _ => dx.abs() + dy.abs() * 2.0,
                        };
                        if best.as_ref().is_none_or(|(_, d)| dist < *d) {
                            best = Some((r.0, dist));
                        }
                    }
                    if let Some((next_id, _)) = best {
                        self.pause_focus = Some(next_id);
                    }
                } else {
                    self.pause_focus = Some(active_ids[0]);
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                if let Some(hit) = self.pause_focus {
                    self.audio.play_button_click();
                    self.execute_pause_action(hit)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// DeathScreen: gradient, the title at double size, the cause and score.
    pub(super) fn draw_death_screen(&mut self, batch: &mut HudBatch) {
        let atlas = &self.gui.atlas;
        let (w, h) = (batch.width, batch.height);
        // fillGradient(0x60500000 -> 0xA0803030).
        let rows = h.ceil() as i32;
        for y in 0..rows {
            let t = y as f32 / h.max(1.0);
            let lerp = |a: f32, b: f32| (a + (b - a) * t) as u8;
            batch.fill(
                atlas,
                0.0,
                y as f32,
                w,
                1.0,
                rgba(
                    lerp(80.0, 128.0),
                    lerp(0.0, 48.0),
                    lerp(0.0, 48.0),
                    lerp(96.0, 160.0),
                ),
            );
        }
        // DeathScreen.handleExitToTitleScreen: the TitleConfirmScreen takes the
        // screen over, on the same background.
        if let Some(opened) = self.ui.death_confirm {
            let (title, labels) = death_confirm_texts();
            // ConfirmScreen.getNarrationMessage: its title and its (empty)
            // message.
            widgets::begin_screen(|| {
                ScreenInfo::new(
                    "death/confirm",
                    widgets::join_for_narration(&[&title.plain(), ""]),
                )
            });
            let size = self.gui_size();
            let mut confirm = Confirm::new(&atlas.font, size, &title, &Text::literal(""));
            confirm.focus = self.death_focus.map(|f| f as usize);
            confirm.draw_active(
                batch,
                atlas,
                self.cursor,
                [&labels[0], &labels[1]],
                opened.elapsed().as_millis() >= 1000,
            );
            return;
        }
        let title = if self.level.hardcore {
            "deathScreen.title.hardcore"
        } else {
            "deathScreen.title"
        };
        let title = Text::translate(title, &[]);
        widgets::begin_screen(|| ScreenInfo::new("death", title.plain()));
        let tw = atlas.font.width_text(&title);
        ui::text_scaled(
            batch,
            atlas,
            &title,
            (w / 2.0 - tw).floor(),
            60.0,
            2.0,
            u32::MAX,
        );
        if let Some(cause) = &self.ui.death_text {
            let cw = atlas.font.width_text(cause);
            batch.text_styled(atlas, cause, ((w - cw) / 2.0).floor(), 85.0, u32::MAX, true);
        }
        let score = Text::translate(
            "deathScreen.score.value",
            &[Text::colored(
                self.experience.total.to_string(),
                text::YELLOW,
            )],
        );
        let sw = atlas.font.width_text(&score);
        batch.text_styled(
            atlas,
            &score,
            ((w - sw) / 2.0).floor(),
            100.0,
            u32::MAX,
            true,
        );
        let active = self
            .ui
            .died_at
            .is_none_or(|t| t.elapsed().as_millis() >= 1000);
        for (x, y, key, id) in death_buttons(w, h, self.level.hardcore) {
            let is_focused = self.death_focus == Some(id);
            let hover = active && (ui::hovered(self.cursor, x, y, 200.0, 20.0) || is_focused);
            ui::button(
                batch,
                atlas,
                x,
                y,
                200.0,
                20.0,
                &Text::translate(key, &[]),
                active,
                hover,
            );
        }
    }
    /// LocalPlayer.respawn: the player comes back (the death screen's
    /// button, or at once with `immediate_respawn`).
    pub(super) fn respawn_player(&mut self) -> Result<()> {
        self.death_focus = None;
        self.ui.death_text = None;
        // LocalPlayer.respawn: KeyMapping.resetToggleKeys.
        self.toggles.respawn();
        self.remote_respawn();
        Ok(())
    }
    pub(super) fn death_click(&mut self) -> Result<()> {
        if self
            .ui
            .died_at
            .is_some_and(|t| t.elapsed().as_millis() < 1000)
        {
            return Ok(());
        }
        if let Some(opened) = self.ui.death_confirm {
            // ConfirmScreen.setDelay: both buttons wait 20 ticks.
            if opened.elapsed().as_millis() < 1000 {
                return Ok(());
            }
            let (title, _) = death_confirm_texts();
            let confirm = Confirm::new(
                &self.gui.atlas.font,
                self.gui_size(),
                &title,
                &Text::literal(""),
            );
            if let Some(yes) = confirm.answer_at(self.cursor) {
                self.death_focus = Some(if yes { 0 } else { 1 });
                self.death_confirm_answer(yes)?;
            }
            return Ok(());
        }
        let size = self
            .renderer
            .as_ref()
            .map_or([1, 1], |r| [r.config.width, r.config.height]);
        let b = HudBatch::new(size);
        let hit = death_buttons(b.width, b.height, self.level.hardcore)
            .into_iter()
            .find(|d| ui::hovered(self.cursor, d.0, d.1, 200.0, 20.0))
            .map(|d| d.3);
        if let Some(id) = hit {
            self.death_focus = Some(id);
        }
        // handleExitToTitleScreen: outside hardcore, Title Screen asks first.
        if hit == Some(1) && !self.level.hardcore {
            self.ui.death_confirm = Some(std::time::Instant::now());
            self.audio.play_button_click();
            return Ok(());
        }
        self.death_action(hit)
    }
    pub(super) fn death_key(&mut self, key: KeyCode) -> Result<()> {
        if self
            .ui
            .died_at
            .is_some_and(|t| t.elapsed().as_millis() < 1000)
        {
            return Ok(());
        }
        if let Some(opened) = self.ui.death_confirm {
            if opened.elapsed().as_millis() < 1000 {
                return Ok(());
            }
            match key {
                KeyCode::Escape => {
                    self.audio.play_button_click();
                    self.death_confirm_answer(false)?;
                }
                KeyCode::Tab => {
                    let reverse = self.has_shift_down();
                    self.death_focus = match self.death_focus {
                        Some(0) => Some(1),
                        Some(1) => Some(0),
                        _ => {
                            if reverse {
                                Some(1)
                            } else {
                                Some(0)
                            }
                        }
                    };
                }
                KeyCode::ArrowLeft => self.death_focus = Some(0),
                KeyCode::ArrowRight => self.death_focus = Some(1),
                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                    let yes = self.death_focus != Some(1);
                    self.audio.play_button_click();
                    self.death_confirm_answer(yes)?;
                }
                _ => {}
            }
            return Ok(());
        }
        match key {
            KeyCode::Tab => {
                let reverse = self.has_shift_down();
                self.death_focus = match self.death_focus {
                    Some(0) => Some(1),
                    Some(1) => Some(0),
                    _ => {
                        if reverse {
                            Some(1)
                        } else {
                            Some(0)
                        }
                    }
                };
            }
            KeyCode::ArrowUp => self.death_focus = Some(0),
            KeyCode::ArrowDown => self.death_focus = Some(1),
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                let Some(hit) = self.death_focus else {
                    return Ok(());
                };
                self.audio.play_button_click();
                if hit == 1 && !self.level.hardcore {
                    self.ui.death_confirm = Some(std::time::Instant::now());
                    self.death_focus = Some(0);
                    return Ok(());
                }
                self.death_action(Some(hit))?;
            }
            _ => {}
        }
        Ok(())
    }
    /// The confirm screen's answer: yes leaves the world, no respawns
    /// (`DeathScreen.handleExitToTitleScreen`'s callback).
    pub(super) fn death_confirm_answer(&mut self, yes: bool) -> Result<()> {
        self.ui.death_confirm = None;
        if yes {
            self.audio.play_button_click();
            self.close_world()
        } else {
            self.death_action(Some(0))
        }
    }
    /// A death screen button: 0 respawns (or spectates in hardcore), 1 leaves.
    fn death_action(&mut self, hit: Option<u8>) -> Result<()> {
        match hit {
            Some(0) => self.respawn_player()?,
            Some(1) => self.close_world()?,
            _ => {}
        }
        if hit.is_some() {
            self.audio.play_button_click();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Screen, death_buttons, feedback_screen_buttons, pause_buttons};

    #[test]
    fn death_buttons_sit_on_whole_gui_pixels() {
        // DeathScreen.init in ints: a 427x253 GUI (1709x1009 at scale 4) puts
        // Respawn at (113, 63 + 72), not (113.5, 63.25 + 72).
        let at = |w, h| death_buttons(w, h, false).map(|b| (b.0, b.1));
        assert_eq!(at(427.0, 253.0), [(113.0, 135.0), (113.0, 159.0)]);
        assert_eq!(at(320.0, 334.0), [(60.0, 155.0), (60.0, 179.0)]);
    }

    #[test]
    fn menu_blur_matches_vanilla_screen_backgrounds() {
        for screen in [
            Screen::Options,
            Screen::Stats,
            Screen::Advancements,
            Screen::WorldOptions,
        ] {
            assert!(screen.blurs_background(false));
            assert!(screen.blurs_background(true));
        }
        assert!(Screen::Paused.blurs_background(true));
        assert!(!Screen::Paused.blurs_background(false));
        for screen in [
            Screen::Playing,
            Screen::GameModeSwitcher,
            Screen::Chat,
            Screen::Creative,
            Screen::Inventory,
            Screen::Dead,
            Screen::CommandBlock,
            Screen::BlockEditor,
            Screen::Win,
        ] {
            assert!(!screen.blurs_background(true));
            assert!(!screen.blurs_background(false));
        }
    }

    #[test]
    fn pause_menu_rows_follow_1_21_5() {
        // A 427x240 GUI: the grid at ((427 - 212) / 2, (240 - 166) / 4) = (107, 18).
        let b = pause_buttons(427.0, 240.0, false, false, true, false, false);
        let row = |id: u8| {
            let b = b.iter().find(|b| b.4 == id).unwrap();
            (b.0, b.1, b.2, b.3)
        };
        assert_eq!(row(0), (111.0, 68.0, 204.0, "menu.returnToGame"));
        assert_eq!(row(4), (111.0, 92.0, 98.0, "gui.advancements"));
        assert_eq!(row(3), (217.0, 92.0, 98.0, "gui.stats"));
        assert_eq!(row(13), (111.0, 116.0, 98.0, "menu.sendFeedback"));
        assert_eq!(row(12), (217.0, 116.0, 98.0, "menu.reportBugs"));
        assert_eq!(row(1), (111.0, 140.0, 98.0, "menu.options"));
        assert_eq!(row(9), (217.0, 140.0, 98.0, "menu.shareToLan"));
        assert_eq!(row(2), (111.0, 164.0, 204.0, "menu.returnToMenu"));
        assert!(b.iter().all(|b| b.5));
        assert!(!b.iter().any(|b| b.4 == 31));
    }

    #[test]
    fn modmenu_replace_style_turns_feedback_into_mods() {
        let b = pause_buttons(427.0, 240.0, false, false, true, false, true);
        let find = |id: u8| b.iter().find(|b| b.4 == id).map(|b| (b.0, b.1, b.2));
        assert_eq!(find(31), Some((111.0, 116.0, 204.0)));
        assert_eq!(find(13), None);
        assert_eq!(find(12), None);
        assert_eq!(find(2), Some((111.0, 164.0, 204.0)));
        // With server links the short feedback button is replaced at its own width.
        let b = pause_buttons(427.0, 240.0, true, true, false, false, true);
        let find = |id: u8| b.iter().find(|b| b.4 == id).map(|b| (b.0, b.1, b.2));
        assert_eq!(find(31), Some((111.0, 116.0, 98.0)));
        assert_eq!(find(11), Some((217.0, 116.0, 98.0)));
    }

    #[test]
    fn pause_menu_uses_disconnect_and_player_reporting_for_servers() {
        for (remote, label) in [(false, "menu.returnToMenu"), (true, "menu.disconnect")] {
            let buttons = pause_buttons(427.0, 240.0, remote, false, !remote, false, false);
            let quit = buttons.iter().find(|b| b.4 == 2).unwrap();
            assert_eq!(quit.3, label);
            assert_eq!(buttons.iter().any(|b| b.4 == 9), !remote);
            assert_eq!(buttons.iter().any(|b| b.4 == 15), remote);
        }
    }

    #[test]
    fn server_links_take_the_feedback_row() {
        let with = pause_buttons(427.0, 240.0, true, true, false, false, false);
        let without = pause_buttons(427.0, 240.0, true, false, false, false, false);
        fn find(v: &[super::PauseButton], id: u8) -> Option<(f32, f32, &'static str)> {
            v.iter().find(|b| b.4 == id).map(|b| (b.0, b.1, b.3))
        }
        assert_eq!(find(&with, 16), Some((111.0, 116.0, "menu.feedback")));
        assert_eq!(find(&with, 11), Some((217.0, 116.0, "menu.server_links")));
        assert_eq!(find(&with, 12), None);
        assert_eq!(find(&without, 11), None);
        // The rows below stay where they were.
        for id in [1, 15, 2] {
            assert_eq!(find(&with, id), find(&without, id));
        }
    }

    #[test]
    fn the_feedback_screen_centres_its_buttons() {
        let b = feedback_screen_buttons(427.0, 240.0);
        let at: Vec<_> = b.iter().map(|b| (b.0, b.1, b.4)).collect();
        // Contents 33..207: the 24 high grid at 33 + (174 - 24) / 2 = 108.
        assert_eq!(
            at,
            [(111.0, 112.0, 13), (217.0, 112.0, 12), (113.0, 213.0, 17)]
        );
    }

    #[test]
    fn split_settings_take_a_row_above_options() {
        for links in [false, true] {
            let buttons = pause_buttons(427.0, 300.0, true, links, false, true, false);
            let split = buttons.iter().find(|b| b.4 == 30).unwrap();
            let options = buttons.iter().find(|b| b.4 == 1).unwrap();
            assert_eq!(options.1, split.1 + 24.0);
            assert!(
                !pause_buttons(427.0, 300.0, true, links, false, false, false)
                    .iter()
                    .any(|b| b.4 == 30)
            );
        }
    }
}
