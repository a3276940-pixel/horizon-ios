//! CreateBuffetWorldScreen: the single-biome preset's biome list, and the
//! Done and Cancel that hand a biome back to Create New World
//! (`WorldCreationUiState.updateDimensions`). 1.21.5 has no search box here.
use super::{Button, Title};
use crate::{
    hud::{HudAtlas, HudBatch},
    lang,
    text::Text,
    ui,
};
use serde_json::Value;
use std::path::Path;

/// `HeaderAndFooterLayout`'s default header and footer height.
const HEADER: f32 = 33.0;
const FOOTER: f32 = 33.0;
/// `ObjectSelectionList`'s row: 220 wide (`getRowWidth`); `super(.., 40, 16)`
/// makes it 16 high.
const ROW_WIDTH: f32 = 220.0;
const ROW_HEIGHT: f32 = 16.0;
/// The title's and the info line's y in the header: two 9 px lines 8 apart
/// are 26 high, centred in 33 (`(int)(0.5 * 7)` = 3 down).
const TITLE_Y: f32 = 3.0;
const INFO_Y: f32 = TITLE_Y + 9.0 + 8.0;

/// One biome the screen offers: its registry id and the name it shows
/// (`Component.translatable(id.toLanguageKey("biome"))`, else the id).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Biome {
    pub(super) id: String,
    pub(super) name: String,
}

/// CreateBuffetWorldScreen's state: the biomes the prepared worldgen data
/// holds and the biome the overworld will be made of.
#[derive(Clone, Debug)]
pub struct State {
    /// The list has the focus (it draws its selection white, not grey).
    pub(super) list_focused: bool,
    /// The fixed biome (`CreateBuffetWorldScreen.biome`): plains until the
    /// world says otherwise, and what `write_world_gen_settings` writes.
    pub(super) biome: String,
    pub(super) scroll: ui::Scroll,
    biomes: Vec<Biome>,
}
impl State {
    /// The screen over `biome`, the biome the selected preset fixes, with the
    /// biomes of the prepared resource root.
    pub(super) fn new(root: &Path, biome: &str) -> Self {
        Self {
            list_focused: false,
            biome: biome.to_owned(),
            scroll: ui::Scroll::default(),
            biomes: load(root),
        }
    }
    /// The biome the world will be made of, for the control socket's state.
    pub fn biome(&self) -> &str {
        &self.biome
    }
    /// The rows, in the order the list shows them: every biome.
    pub(super) fn rows(&self) -> Vec<usize> {
        (0..self.biomes.len()).collect()
    }
    /// The selected row (`list.setSelected` over the screen's biome).
    pub(super) fn selected(&self) -> Option<usize> {
        self.biomes.iter().position(|biome| biome.id == self.biome)
    }
    fn name(&self, row: usize) -> Option<&str> {
        self.biomes.get(row).map(|biome| biome.name.as_str())
    }
    fn select(&mut self, row: usize) {
        if let Some(biome) = self.biomes.get(row) {
            self.biome = biome.id.clone();
        }
    }
}
/// The biome registry of the prepared resources, by the name each is shown
/// under: `Registry.listElements` sorted with a locale collator, which for
/// these names is a case-insensitive order with the id breaking ties.
fn load(root: &Path) -> Vec<Biome> {
    let Ok(text) = std::fs::read_to_string(root.join("worldgen/biomes.json")) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let mut biomes: Vec<Biome> = value
        .as_object()
        .map(|entries| {
            entries
                .keys()
                .map(|id| Biome {
                    id: id.clone(),
                    name: display_name(id),
                })
                .collect()
        })
        .unwrap_or_default();
    biomes.sort_by_cached_key(|biome| (biome.name.to_lowercase(), biome.id.clone()));
    biomes
}
/// `Identifier.toLanguageKey("biome")`: `biome.<namespace>.<path>` with the
/// path's separators turned into dots. An id the language has no name for is
/// shown as it is, as `CreateBuffetWorldScreen$BiomeList$Entry` does.
fn display_name(id: &str) -> String {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let key = format!("biome.{namespace}.{}", path.replace(['/', '.'], "."));
    if lang::has(&key) {
        Text::translate(&key, &[]).plain()
    } else {
        id.to_owned()
    }
}
/// The list's area: under the header, above the footer, `ROW_WIDTH` wide in
/// the middle of the screen. Returns top, bottom, the left of the rows'
/// column (`x + width / 2 - 110`) and the content height
/// (`AbstractSelectionList.contentHeight`: items plus the 4 px margin).
fn list_area(size: (f32, f32), rows: usize) -> (f32, f32, f32, f32) {
    let (w, h) = (size.0.ceil(), size.1.ceil());
    (
        HEADER,
        h - FOOTER,
        (w / 2.0).floor() - ROW_WIDTH / 2.0,
        rows as f32 * ROW_HEIGHT + 4.0,
    )
}
/// `AbstractSelectionList.getRowTop(index)`: `y + 4 - scroll + index * 16`.
fn row_top(top: f32, scroll: f32, index: usize) -> f32 {
    top + 4.0 - scroll.trunc() + index as f32 * ROW_HEIGHT
}
/// The scrollbar's x (`scrollBarX`: `getRowRight() + 6 + 2`).
fn scrollbar_x(left: f32) -> f32 {
    left + 2.0 + ROW_WIDTH + 6.0 + 2.0
}
/// The row under the pointer, if any (`getEntryAtPosition`).
fn row_at(state: &State, cursor: (f32, f32), size: (f32, f32)) -> Option<usize> {
    let rows = state.rows();
    let (top, bottom, left, _) = list_area(size, rows.len());
    if cursor.1 < top || cursor.1 >= bottom {
        return None;
    }
    let v = (cursor.1 - top).floor() - 4.0 + state.scroll.amount.trunc();
    let row = (v / ROW_HEIGHT).trunc();
    (cursor.0 >= left && cursor.0 <= left + ROW_WIDTH && v >= 0.0 && row >= 0.0)
        .then(|| rows.get(row as usize).copied())
        .flatten()
}
/// A press on the screen: the list or its scrollbar.
pub(super) fn click(state: &mut State, cursor: (f32, f32), size: (f32, f32)) {
    let rows = state.rows();
    let (top, bottom, left, content) = list_area(size, rows.len());
    if state
        .scroll
        .press(cursor, scrollbar_x(left), top, bottom, content)
    {
        state.list_focused = true;
        return;
    }
    if let Some(row) = row_at(state, cursor, size) {
        state.list_focused = true;
        state.select(row);
    }
}
/// The focus landed on the row at `cursor`: it is selected. Whether a row
/// was there.
pub(super) fn focus_row(state: &mut State, cursor: (f32, f32), size: (f32, f32)) -> bool {
    let Some(row) = row_at(state, cursor, size) else {
        return false;
    };
    state.list_focused = true;
    state.select(row);
    true
}
pub(super) fn wheel(state: &mut State, delta: f32, cursor: (f32, f32), size: (f32, f32)) {
    let rows = state.rows();
    let (top, bottom, _, content) = list_area(size, rows.len());
    if cursor.1 < top || cursor.1 >= bottom {
        return;
    }
    // scrollRate: half an item.
    state
        .scroll
        .wheel(delta, ROW_HEIGHT / 2.0, top, bottom, content);
}
pub(super) fn drag(state: &mut State, cursor: (f32, f32), size: (f32, f32)) {
    let rows = state.rows();
    let (top, bottom, _, content) = list_area(size, rows.len());
    state.scroll.drag(cursor.1, top, bottom, content);
}
pub(super) fn release(state: &mut State) {
    state.scroll.release();
}
/// Done and Cancel, 150 wide and 8 apart in the footer
/// (`LinearLayout.horizontal().spacing(8)`); Done needs a biome.
pub(super) fn buttons(w: f32, h: f32, state: &State) -> Vec<Button> {
    let x = ((w.ceil() - 308.0) * 0.5).trunc();
    let b = |x: f32, key: &str, fallback: &str, enabled: bool, id: u8| Button {
        x,
        y: h.ceil() - 27.0,
        w: 150.0,
        label: lang::get_or(key, fallback),
        enabled,
        id,
        icon: None,
        trailing: None,
        action: None,
    };
    vec![
        b(x, "gui.done", "Done", state.selected().is_some(), 80).does(crate::widgets::Action::Done),
        b(x + 158.0, "gui.cancel", "Cancel", true, 81).does(crate::widgets::Action::Cancel),
    ]
}
/// The screen: the menu background, the title and info line, and the rows.
pub(super) fn draw(
    _title: &Title,
    atlas: &HudAtlas,
    batch: &mut HudBatch,
    cursor: (f32, f32),
    state: &State,
) {
    let (w, h) = (batch.width.ceil(), batch.height.ceil());
    ui::menu_background(batch, atlas, 0.0, 0.0, w, h, false);
    super::centered(
        atlas,
        batch,
        &lang::get_or(
            "createWorld.customize.buffet.title",
            "Single Biome Customization",
        ),
        TITLE_Y,
        u32::MAX,
    );
    super::centered(
        atlas,
        batch,
        &lang::get_or(
            "createWorld.customize.buffet.biome",
            "Please select a biome",
        ),
        INFO_Y,
        u32::MAX,
    );
    let rows = state.rows();
    let (top, bottom, left, content) = list_area((w, h), rows.len());
    ui::list_background(batch, atlas, top, bottom, false);
    crate::ui::separators(batch, atlas, top, bottom, false);
    let first = batch.vertices.len();
    let selected = state.selected();
    let hovered = row_at(state, cursor, (w, h));
    // ObjectSelectionList: every row narrates "narrator.select" with its name.
    crate::widgets::narratable(|| {
        use crate::widgets::{ListKind, Narratable, Row};
        let row = |at: usize| {
            let name = rows.get(at).and_then(|index| state.name(*index));
            let narration = Text::translate(
                "narrator.select",
                &[Text::literal(name.unwrap_or_default())],
            )
            .plain();
            Row::new(at, narration)
        };
        Narratable::list(
            ListKind::Object,
            rows.len(),
            hovered.map(row),
            selected.map(row),
            [left, top, ROW_WIDTH, bottom - top],
        )
        .key(crate::widgets::key_of(&"create_world/buffet"))
    });
    for (at, index) in rows.iter().enumerate() {
        let y = row_top(top, state.scroll.amount, at);
        if y + ROW_HEIGHT < top || y > bottom {
            continue;
        }
        let target = [left, y - 2.0, ROW_WIDTH, ROW_HEIGHT];
        if let Some(name) = state.name(*index) {
            super::flat::row_target(name, target, top, bottom);
        }
        if selected == Some(at) {
            // renderSelection: a 1 px frame, white while the list has the
            // focus and grey otherwise, round the entry's 12 px and 2 more.
            let frame = if state.list_focused {
                u32::MAX
            } else {
                crate::hud::rgba(128, 128, 128, 255)
            };
            let (x0, x1) = (left, left + ROW_WIDTH);
            let (y0, y1) = (y - 2.0, y + ROW_HEIGHT - 4.0 + 2.0);
            batch.fill(atlas, x0, y0, x1 - x0, y1 - y0, frame);
            batch.fill(
                atlas,
                x0 + 1.0,
                y0 + 1.0,
                x1 - x0 - 2.0,
                y1 - y0 - 2.0,
                crate::hud::rgba(0, 0, 0, 255),
            );
        }
        // `Entry.render`: the name at rowLeft + 5, rowTop + 2.
        if let Some(biome) = state.biomes.get(*index) {
            batch.text(
                atlas,
                &biome.name,
                left + 2.0 + 5.0,
                y + 2.0,
                u32::MAX,
                true,
            );
        }
    }
    batch.clip_since(first, left, top, left + ROW_WIDTH + 4.0, bottom);
    ui::scrollbar(
        batch,
        atlas,
        scrollbar_x(left),
        top,
        bottom,
        content,
        state.scroll.amount,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `AbstractSelectionList.getRowTop`: 16 px rows from 4 under the top.
    #[test]
    fn rows_are_16_px_from_four_under_the_list_top() {
        assert_eq!(row_top(33.0, 0.0, 0), 37.0);
        assert_eq!(row_top(33.0, 0.0, 3), 85.0);
        assert_eq!(row_top(33.0, 10.5, 1), 33.0 + 4.0 - 10.0 + 16.0);
    }

    /// `AbstractSelectionList.getEntryAtPosition` and `scrollBarX`.
    #[test]
    fn rows_and_scrollbar_sit_where_vanilla_puts_them() {
        let state = State {
            list_focused: false,
            biome: String::new(),
            scroll: ui::Scroll::default(),
            biomes: (0..3)
                .map(|i| Biome {
                    id: i.to_string(),
                    name: i.to_string(),
                })
                .collect(),
        };
        let size = (480.0, 262.0);
        // left = 240 - 110.
        assert_eq!(row_at(&state, (130.0, 36.0), size), None, "above the rows");
        assert_eq!(row_at(&state, (130.0, 37.0), size), Some(0));
        assert_eq!(row_at(&state, (350.0, 53.0), size), Some(1));
        assert_eq!(row_at(&state, (351.0, 53.0), size), None);
        assert_eq!(row_at(&state, (240.0, 85.0), size), None, "below the rows");
        assert_eq!(scrollbar_x(130.0), 130.0 + 2.0 + 220.0 + 8.0);
        assert_eq!(list_area(size, 3), (33.0, 229.0, 130.0, 52.0));
    }
}
