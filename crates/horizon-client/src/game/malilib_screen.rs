//! The first visible MaLiLib UI slice: mod list and the registered boolean options.
use super::Screen;
use super::malilib_configs::MalilibConfigs;
use horizon_client::{
    audio::Audio,
    hud::{HudAtlas, HudBatch},
    text::Text,
    ui,
    widgets::{self, ScreenInfo},
};
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Mods,
    Config,
}

#[derive(Default)]
pub(super) struct ModsUi {
    page: Page,
    mod_index: usize,
    focus: usize,
    scroll: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BoolOption {
    mod_id: &'static str,
    category: &'static str,
    name: &'static str,
    label: &'static str,
}

const MODS: [(&str, &str); 6] = [
    ("litematica", "Litematica"),
    ("minihud", "MiniHUD"),
    ("tweakeroo", "Tweakeroo"),
    ("itemscroller", "ItemScroller"),
    ("tweakermore", "TweakerMore"),
    ("malilib", "MaLiLib"),
];

// This first screen slice is limited to boolean options currently registered
// in MalilibConfigs. The config runtime remains the source of their values.
const BOOL_OPTIONS: &[BoolOption] = &[
    BoolOption {
        mod_id: "litematica",
        category: "Generic",
        name: "easyPlaceMode",
        label: "Easy Place Mode",
    },
    BoolOption {
        mod_id: "litematica",
        category: "Generic",
        name: "pickBlockEnabled",
        label: "Pick Block Enabled",
    },
    BoolOption {
        mod_id: "litematica",
        category: "Generic",
        name: "toolItemEnabled",
        label: "Tool Item Enabled",
    },
    BoolOption {
        mod_id: "litematica",
        category: "Generic",
        name: "areaSelectionsPerWorld",
        label: "Area Selections Per World",
    },
    BoolOption {
        mod_id: "minihud",
        category: "InfoTypeToggles",
        name: "infoFPS",
        label: "FPS Info",
    },
    BoolOption {
        mod_id: "minihud",
        category: "RendererToggles",
        name: "overlayLightLevel",
        label: "Light Level Overlay",
    },
    BoolOption {
        mod_id: "tweakeroo",
        category: "TweakToggles",
        name: "tweakGammaOverride",
        label: "Gamma Override",
    },
    BoolOption {
        mod_id: "tweakeroo",
        category: "DisableToggles",
        name: "disableNauseaEffect",
        label: "Disable Nausea Effect",
    },
    BoolOption {
        mod_id: "itemscroller",
        category: "Generic",
        name: "useSlotPositionAwareScrollDirection",
        label: "Slot Aware Scroll Direction",
    },
    BoolOption {
        mod_id: "itemscroller",
        category: "Toggles",
        name: "enableScrollingEverything",
        label: "Scroll Everything",
    },
    BoolOption {
        mod_id: "malilib",
        category: "Generic",
        name: "enableActionbarMessages",
        label: "Actionbar Messages",
    },
    BoolOption {
        mod_id: "malilib",
        category: "Generic",
        name: "enableConfigSwitcher",
        label: "Config Switcher",
    },
];

const ROW_H: f32 = 24.0;
const LIST_TOP: f32 = 48.0;
const FOOTER_H: f32 = 34.0;

fn options_for(mod_id: &str) -> Vec<BoolOption> {
    BOOL_OPTIONS
        .iter()
        .copied()
        .filter(|o| o.mod_id == mod_id)
        .collect()
}
fn mod_button_y(index: usize) -> f32 {
    LIST_TOP + index as f32 * 26.0
}
fn visible_options(h: f32) -> usize {
    ((h - LIST_TOP - FOOTER_H - 8.0) / ROW_H).floor().max(1.0) as usize
}

impl ModsUi {
    pub(super) fn open(&mut self) {
        *self = Self::default();
    }

    pub(super) fn draw(
        &mut self,
        atlas: &HudAtlas,
        cursor: (f32, f32),
        configs: &MalilibConfigs,
        batch: &mut HudBatch,
    ) {
        let (w, h) = (batch.width, batch.height);
        let title = match self.page {
            Page::Mods => "Mods".to_owned(),
            Page::Config => format!("{} Configuration", MODS[self.mod_index].1),
        };
        widgets::begin_screen(|| {
            ScreenInfo::new(
                if self.page == Page::Mods {
                    "mods"
                } else {
                    "mods/config"
                },
                title.clone(),
            )
        });
        ui::menu_background(batch, atlas, 0.0, 0.0, w, h, true);
        let title_text = Text::literal(title);
        let tw = atlas.font.width_text(&title_text);
        batch.text_styled(
            atlas,
            &title_text,
            ((w - tw) / 2.0).floor(),
            14.0,
            u32::MAX,
            true,
        );
        match self.page {
            Page::Mods => {
                for (index, (_, name)) in MODS.iter().enumerate() {
                    let y = mod_button_y(index);
                    let x = (w - 240.0) / 2.0;
                    let hover = ui::hovered(cursor, x, y, 240.0, 20.0) || self.focus == index;
                    ui::button(
                        batch,
                        atlas,
                        x,
                        y,
                        240.0,
                        20.0,
                        &Text::literal(*name),
                        true,
                        hover,
                    );
                }
            }
            Page::Config => {
                let (mod_id, _) = MODS[self.mod_index];
                let options = options_for(mod_id);
                let visible = visible_options(h);
                if options.is_empty() {
                    let message = Text::literal("No boolean options are registered yet.");
                    let mw = atlas.font.width_text(&message);
                    batch.text_styled(
                        atlas,
                        &message,
                        ((w - mw) / 2.0).floor(),
                        LIST_TOP + 8.0,
                        0xFFAAAAAA,
                        true,
                    );
                } else {
                    self.focus = self.focus.min(options.len() - 1);
                    self.scroll = self.scroll.min(options.len().saturating_sub(visible));
                    if self.focus < self.scroll {
                        self.scroll = self.focus;
                    }
                    if self.focus >= self.scroll + visible {
                        self.scroll = self.focus + 1 - visible;
                    }
                    let left = ((w - 300.0) / 2.0).floor();
                    for (row, option) in options.iter().enumerate().skip(self.scroll).take(visible)
                    {
                        let y = LIST_TOP + (row - self.scroll) as f32 * ROW_H;
                        let enabled = configs.boolean(mod_id, option.name).unwrap_or(false);
                        let text = Text::literal(format!(
                            "{}  {}  ·  {}",
                            if enabled { "[x]" } else { "[ ]" },
                            option.category,
                            option.label
                        ));
                        let hover = ui::hovered(cursor, left, y, 300.0, 20.0) || self.focus == row;
                        ui::button(batch, atlas, left, y, 300.0, 20.0, &text, true, hover);
                    }
                }
            }
        }
        let bx = ((w - 200.0) / 2.0).floor();
        let by = h - FOOTER_H + 7.0;
        let hover = ui::hovered(cursor, bx, by, 200.0, 20.0);
        ui::action_button(
            batch,
            atlas,
            horizon_client::widgets::Action::Back,
            bx,
            by,
            200.0,
            20.0,
            &Text::translate("gui.back", &[]),
            true,
            hover,
        );
    }

    pub(super) fn click(
        &mut self,
        cursor: (f32, f32),
        (w, h): (f32, f32),
        screen: &mut Screen,
        configs: &mut MalilibConfigs,
        audio: &mut Audio,
    ) {
        let (bx, by) = (((w - 200.0) / 2.0).floor(), h - FOOTER_H + 7.0);
        if ui::hovered(cursor, bx, by, 200.0, 20.0) {
            audio.play_button_click();
            match self.page {
                Page::Mods => *screen = Screen::Paused,
                Page::Config => {
                    self.page = Page::Mods;
                    self.focus = self.mod_index;
                    self.scroll = 0;
                }
            }
            return;
        }
        match self.page {
            Page::Mods => {
                let x = (w - 240.0) / 2.0;
                if let Some(index) =
                    (0..MODS.len()).find(|&i| ui::hovered(cursor, x, mod_button_y(i), 240.0, 20.0))
                {
                    audio.play_button_click();
                    self.mod_index = index;
                    self.page = Page::Config;
                    self.focus = 0;
                    self.scroll = 0;
                }
            }
            Page::Config => {
                let options = options_for(MODS[self.mod_index].0);
                let visible = visible_options(h);
                let left = (w - 300.0) / 2.0;
                for (row, option) in options.iter().enumerate().skip(self.scroll).take(visible) {
                    let y = LIST_TOP + (row - self.scroll) as f32 * ROW_H;
                    if ui::hovered(cursor, left, y, 300.0, 20.0) {
                        let mod_id = MODS[self.mod_index].0;
                        let old = configs.boolean(mod_id, option.name).unwrap_or(false);
                        if configs.set_boolean(mod_id, option.name, !old) {
                            self.focus = row;
                            audio.play_button_click();
                        }
                        break;
                    }
                }
            }
        }
    }

    pub(super) fn key(
        &mut self,
        key: KeyCode,
        gui_height: f32,
        configs: &mut MalilibConfigs,
        audio: &mut Audio,
    ) {
        let len = match self.page {
            Page::Mods => MODS.len(),
            Page::Config => options_for(MODS[self.mod_index].0).len(),
        };
        if len == 0 {
            if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) {
                self.page = Page::Mods;
                self.focus = self.mod_index;
            }
            return;
        }
        match key {
            KeyCode::Tab | KeyCode::ArrowDown | KeyCode::ArrowRight => {
                self.focus = (self.focus + 1) % len
            }
            KeyCode::ArrowUp | KeyCode::ArrowLeft => self.focus = (self.focus + len - 1) % len,
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => match self.page {
                Page::Mods => {
                    self.mod_index = self.focus;
                    self.page = Page::Config;
                    self.focus = 0;
                    self.scroll = 0;
                }
                Page::Config => {
                    let option = options_for(MODS[self.mod_index].0)[self.focus];
                    let mod_id = MODS[self.mod_index].0;
                    let old = configs.boolean(mod_id, option.name).unwrap_or(false);
                    if configs.set_boolean(mod_id, option.name, !old) {
                        audio.play_button_click();
                    }
                }
            },
            _ => {}
        }
        if self.page == Page::Config {
            let visible = visible_options(gui_height);
            if self.focus < self.scroll {
                self.scroll = self.focus;
            }
            if self.focus >= self.scroll + visible {
                self.scroll = self.focus + 1 - visible;
            }
        }
    }

    pub(super) fn escape(&mut self, screen: &mut Screen) {
        match self.page {
            Page::Config => {
                self.page = Page::Mods;
                self.focus = self.mod_index;
                self.scroll = 0;
            }
            Page::Mods => *screen = Screen::Paused,
        }
    }

    pub(super) fn scroll(&mut self, gui_height: f32, delta: f32) {
        if self.page != Page::Config {
            return;
        }
        let total = options_for(MODS[self.mod_index].0).len();
        let visible = visible_options(gui_height);
        if delta > 0.0 {
            self.scroll = self.scroll.saturating_sub(1);
        }
        if delta < 0.0 {
            self.scroll = (self.scroll + 1).min(total.saturating_sub(visible));
        }
        self.focus = self.focus.clamp(self.scroll, total.saturating_sub(1));
    }
}

#[cfg(test)]
mod tests {
    use super::{MODS, options_for};

    #[test]
    fn mod_screen_lists_the_six_requested_clients() {
        assert_eq!(
            MODS.map(|(_, name)| name),
            [
                "Litematica",
                "MiniHUD",
                "Tweakeroo",
                "ItemScroller",
                "TweakerMore",
                "MaLiLib"
            ]
        );
    }

    #[test]
    fn option_catalog_only_lists_registered_booleans() {
        for (mod_id, _) in MODS {
            assert!(options_for(mod_id).iter().all(|o| o.mod_id == mod_id));
        }
        assert_eq!(options_for("litematica").len(), 4);
        assert_eq!(options_for("minihud").len(), 2);
        assert_eq!(options_for("tweakeroo").len(), 2);
        assert_eq!(options_for("itemscroller").len(), 2);
        assert!(options_for("tweakermore").is_empty());
        assert_eq!(options_for("malilib").len(), 2);
    }
}
