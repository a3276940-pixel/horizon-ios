//! OptionsScreen's Difficulty button and its lock (`createOnlineButton`): the
//! change and lock packets for a singleplayer server, and the
//! `difficulty.lock.title` ConfirmScreen the lock button opens.
use super::{Game, Screen};
use horizon_client::{
    Result,
    confirm_screen::Confirm,
    hud::HudBatch,
    options_ui::DifficultyView,
    text::Text,
    ui,
    widgets::{self, ScreenInfo},
};
use horizon_protocol::packets::play::{ChangeDifficultyRequest, LockDifficulty, Serverbound as S};

const NAMES: [&str; 4] = ["peaceful", "easy", "normal", "hard"];

impl Game<'_> {
    /// `minecraft.level != null && hasSingleplayerServer()`: Options shows the
    /// server's difficulty. A world on the integrated server, not another's.
    pub(super) fn difficulty_view(&self) -> Option<DifficultyView> {
        (self.integrated.is_some() && self.title.is_none()).then(|| DifficultyView {
            value: self.ui.difficulty.min(3),
            locked: self.level.difficulty_locked,
            hardcore: self.level.hardcore,
        })
    }
    /// The server answered (`ClientboundChangeDifficultyPacket`): Options shows it.
    pub(super) fn refresh_difficulty_view(&mut self) {
        if self.ui.options.world_difficulty.is_some() {
            self.ui.options.world_difficulty = Some(self.ui.difficulty.min(3));
        }
        if self.ui.options.difficulty.is_some() {
            self.ui.options.difficulty = self.difficulty_view();
        }
    }
    /// The Difficulty cycle button: `ServerboundChangeDifficultyPacket`.
    pub(super) fn options_change_difficulty(&mut self, difficulty: u8) {
        self.send(S::ChangeDifficulty(ChangeDifficultyRequest {
            difficulty: i32::from(difficulty),
        }));
    }
    /// The lock button: ask first (`ConfirmScreen`).
    pub(super) fn options_ask_lock_difficulty(&mut self) {
        self.screen = Screen::ConfirmLockDifficulty;
    }
    fn lock_difficulty_texts(&self) -> (Text, Text, [Text; 2]) {
        let name = Text::translate(
            &format!(
                "options.difficulty.{}",
                NAMES[usize::from(self.ui.difficulty.min(3))]
            ),
            &[],
        );
        (
            Text::translate("difficulty.lock.title", &[]),
            Text::translate("difficulty.lock.question", &[name]),
            [
                Text::translate("gui.yes", &[]),
                Text::translate("gui.no", &[]),
            ],
        )
    }
    /// OptionsScreen.lockCallback: back to Options; yes sends
    /// `ServerboundLockDifficultyPacket(true)` and turns both buttons off.
    pub(super) fn lock_difficulty_answer(&mut self, yes: bool) {
        self.screen = Screen::Options;
        if yes {
            self.send(S::LockDifficulty(LockDifficulty { locked: true }));
            if let Some(d) = &mut self.ui.options.difficulty {
                d.locked = true;
            }
        }
    }
    pub(super) fn draw_lock_difficulty(&mut self, batch: &mut HudBatch) {
        let atlas = &self.gui.atlas;
        let (w, h) = (batch.width, batch.height);
        ui::menu_background(batch, atlas, 0.0, 0.0, w, h, true);
        let (title, message, labels) = self.lock_difficulty_texts();
        widgets::begin_screen(|| {
            ScreenInfo::new(
                "lock_difficulty",
                widgets::join_for_narration(&[&title.plain(), &message.plain()]),
            )
        });
        let mut confirm = Confirm::new(&atlas.font, (w, h), &title, &message);
        confirm.focus = None;
        confirm.draw(batch, atlas, self.cursor, [&labels[0], &labels[1]]);
        confirm.declare_no();
    }
    pub(super) fn lock_difficulty_click(&mut self) -> Result<()> {
        let (title, message, _) = self.lock_difficulty_texts();
        let confirm = Confirm::new(&self.gui.atlas.font, self.gui_size(), &title, &message);
        if let Some(yes) = confirm.answer_at(self.cursor) {
            self.audio.play_button_click();
            self.lock_difficulty_answer(yes);
        }
        Ok(())
    }
}
