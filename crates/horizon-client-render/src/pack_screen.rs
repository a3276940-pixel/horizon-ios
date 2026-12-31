//! The resource pack screen (`PackSelectionScreen` with its two
//! `TransferableSelectionList`s and buttons) and the
//! `ConfirmScreen` an incompatible pack opens, as vanilla's state machine:
//! clicks, the mouse wheel and typing change the selection model, the lists'
//! entries, scroll, selection and focus as the vanilla widgets do, and
//! [`PackScreen::draw`] gives the screen's GUI calls. The game shows it;
//! tools/test_pack_screen_parity.py compares it with vanilla.
use crate::{
    font::Patch,
    hud::{HudAtlas, PACK_ICON_SIZE, PACK_ICON_SLOTS},
    packs::{Position, Selectable, SelectionModel},
    screen_draw::{self as d, Backdrop, Draw, Measure, TextField},
    text::{Style, Text},
};
use std::{collections::HashMap, sync::Arc};

/// `PackCompatibility`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compat {
    Compatible,
    TooOld,
    TooNew,
    Unknown,
}

impl Compat {
    fn key(self) -> &'static str {
        match self {
            Compat::TooOld => "old",
            Compat::TooNew => "new",
            Compat::Unknown => "unknown",
            Compat::Compatible => "compatible",
        }
    }
}
/// `PackSource`: how the description is decorated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Default,
    BuiltIn,
    Feature,
    World,
    Server,
}

/// A pack as the screen shows it.
#[derive(Clone, Debug)]
pub struct PackInfo {
    pub id: String,
    pub title: Text,
    pub description: Text,
    /// The description component's own (root) style.
    pub description_style: Style,
    pub source: Source,
    pub compat: Compat,
    /// The pack's `pack.png` ([`load_icon`]); none draws `unknown_pack`.
    pub icon: Option<Arc<[u8]>>,
    pub required: bool,
    pub position: Position,
    pub fixed: bool,
}
impl PackInfo {
    pub fn selectable(&self) -> Selectable {
        Selectable {
            id: self.id.clone(),
            required: self.required,
            position: self.position,
            fixed: self.fixed,
            compatible: self.compat == Compat::Compatible,
        }
    }
    /// `PackSource.decorate` merged with the entry's grey
    /// (`getExtendedDescription`, `ComponentUtils.mergeStyles`), and the style of
    /// its root, which the ellipsis of a cut description takes.
    fn extended_description(&self) -> (Text, Style) {
        let gray = Style::color(0x808080);
        let key = match self.source {
            Source::Default => {
                let mut root = self.description_style.clone();
                root.inherit(&gray);
                return (self.description.clone().with_style(&gray), root);
            }
            Source::BuiltIn => "pack.source.builtin",
            Source::Feature => "pack.source.feature",
            Source::World => "pack.source.world",
            Source::Server => "pack.source.server",
        };
        let t = Text::translate(
            "pack.nameAndSource",
            &[self.description.clone(), Text::translate(key, &[])],
        )
        .with_color(d::GRAY);
        (t, Style::color(d::GRAY))
    }
}
/// A `pack.png` as the pack screen draws it: RGBA, stretched to a
/// `PACK_ICON_SIZE` square by nearest texels, as vanilla's icon texture is
/// sampled into its 32x32 square. None when it does not decode, where
/// `loadPackIcon` falls back to `unknown_pack`.
pub fn load_icon(png: &[u8]) -> Option<Arc<[u8]>> {
    scale_icon(crate::hud::decode_bytes(png).ok()?)
}
/// A project icon Modrinth served (PNG, WebP or JPEG,
/// [`crate::hud::decode_image_bytes`]), scaled as [`load_icon`] scales a pack's.
pub fn load_fetched_icon(bytes: &[u8]) -> Option<Arc<[u8]>> {
    scale_icon(crate::hud::decode_image_bytes(bytes).ok()?)
}
fn scale_icon((w, h, rgba): (u32, u32, Vec<u8>)) -> Option<Arc<[u8]>> {
    if w == 0 || h == 0 {
        return None;
    }
    let size = u64::from(PACK_ICON_SIZE);
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        let sy = ((2 * y + 1) * u64::from(h) / (2 * size)) as usize;
        for x in 0..size {
            let sx = ((2 * x + 1) * u64::from(w) / (2 * size)) as usize;
            let at = (sy * w as usize + sx) * 4;
            out.extend_from_slice(&rgba[at..at + 4]);
        }
    }
    Some(out.into())
}
/// `PackSelectionScreen.loadPackIcon`'s texture for a pack with an icon.
pub fn icon_texture(id: &str) -> String {
    let sanitized: String = id
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || "_-./".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let bytes: Vec<u8> = id.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let hash: String = crate::skins::sha1(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("pack/{sanitized}/{hash}/icon")
}

/// `TransferableSelectionList`'s `super(mc, w, h, 33, 36, (int)(9 * 1.5))`:
/// the y it starts at (the header's height), the row pitch and the header.
const LIST_TOP: i32 = 33;
const ITEM_HEIGHT: i32 = 36;
const HEADER_HEIGHT: i32 = 13;
/// The header and footer heights of the screen's `HeaderAndFooterLayout`.
const BAR_HEIGHT: i32 = 33;
/// `PackSelectionScreen.LIST_WIDTH`.
const LIST_WIDTH: i32 = 200;

/// The pack screen's `HeaderAndFooterLayout` header: the title and the drop
/// info, each centred, stacked with a 5 px gap and centred in the 33 px band
/// (`(int)(0.5 * (33 - 23))` = 5 down). Returns the two text positions.
fn header_positions(width: i32, title_w: i32, drop_w: i32) -> [(i32, i32); 2] {
    let col = title_w.max(drop_w);
    let frame = width.max(col);
    let lx = (0.5 * (frame - col) as f32) as i32;
    let cell = |w: i32| lx + (0.5 * (col - w) as f32) as i32;
    let top = (0.5 * (BAR_HEIGHT - (9 + 5 + 9)) as f32) as i32;
    [(cell(title_w), top), (cell(drop_w), top + 9 + 5)]
}
/// The footer's two 150 px buttons with an 8 px gap, centred in the 33 px
/// band: `(int)(0.5 * (33 - 20))` = 6 down.
fn footer_positions(width: i32, height: i32) -> [(i32, i32); 2] {
    let frame = width.max(308);
    let x = (0.5 * (frame - 308) as f32) as i32;
    let y = height - BAR_HEIGHT + (0.5 * (BAR_HEIGHT - 20) as f32) as i32;
    [(x, y), (x + 158, y)]
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Pack(String),
}
#[derive(Clone, Debug)]
struct Entry {
    row: Row,
    /// `getRowTop` of the entry.
    y: i32,
}
/// A `TransferableSelectionList`.
#[derive(Clone, Debug)]
struct List {
    selected_side: bool,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    scroll: f64,
    entries: Vec<Entry>,
    /// `getSelected`, an index into `entries`.
    selected: Option<usize>,
    /// The list has a focused child (possibly an entry it no longer holds).
    focused: bool,
    /// The pointer's last y while the scrollbar is held (`scrolling`).
    held: Option<f64>,
}
impl List {
    fn new(selected_side: bool, height: i32) -> Self {
        Self {
            selected_side,
            x: 0,
            y: LIST_TOP,
            width: LIST_WIDTH,
            height,
            scroll: 0.0,
            entries: Vec::new(),
            selected: None,
            focused: false,
            held: None,
        }
    }
    fn bottom(&self) -> i32 {
        self.y + self.height
    }
    fn right(&self) -> i32 {
        self.x + self.width
    }
    /// `TransferableSelectionList.getRowWidth`.
    fn row_width(&self) -> i32 {
        self.width
    }
    /// `getRowLeft`.
    fn row_left(&self) -> i32 {
        self.x + self.width / 2 - self.row_width() / 2 + 2
    }
    /// `getRowTop(index)`.
    fn row_top(&self, index: usize) -> i32 {
        self.y + 4 - self.scroll as i32 + index as i32 * ITEM_HEIGHT + HEADER_HEIGHT
    }
    /// `contentHeight`.
    fn content_height(&self) -> i32 {
        self.entries.len() as i32 * ITEM_HEIGHT + HEADER_HEIGHT + 4
    }
    /// `maxScrollAmount`.
    fn max_scroll(&self) -> i32 {
        (self.content_height() - self.height).max(0)
    }
    /// `scrollbarVisible`.
    fn scrollable(&self) -> bool {
        self.max_scroll() > 0
    }
    fn add(&mut self, row: Row) {
        let y = self.row_top(self.entries.len());
        self.entries.push(Entry { row, y });
    }
    fn reposition(&mut self) {
        for i in 0..self.entries.len() {
            self.entries[i].y = self.row_top(i);
        }
    }
    /// `setScrollAmount`.
    fn set_scroll(&mut self, v: f64) {
        self.scroll = v.clamp(0.0, self.max_scroll() as f64);
        self.reposition();
    }
    fn set_selected(&mut self, i: Option<usize>) {
        self.selected = i;
    }
    /// `updateSizeAndPosition(width, contentHeight, headerHeight)`.
    fn update_size(&mut self, width: i32, height: i32, x: i32, y: i32) {
        self.width = width;
        self.height = height;
        self.x = x;
        self.y = y;
        self.set_scroll(self.scroll);
    }
    fn is_over(&self, x: f64, y: f64) -> bool {
        x >= self.x as f64
            && y >= self.y as f64
            && x < self.right() as f64
            && y < self.bottom() as f64
    }
    /// `getEntryAtPosition`: the 36 px slot under the point, including the
    /// 4 px below each entry's 32 px.
    fn entry_at(&self, x: f64, y: f64) -> Option<usize> {
        let half = self.row_width() / 2;
        let mid = self.x + self.width / 2;
        let v = (y - self.y as f64).floor() as i32 - HEADER_HEIGHT + self.scroll as i32 - 4;
        let index = v / ITEM_HEIGHT;
        (x >= (mid - half) as f64
            && x <= (mid + half) as f64
            && index >= 0
            && v >= 0
            && (index as usize) < self.entries.len())
        .then_some(index as usize)
    }
    /// `TransferableSelectionList.scrollBarX`.
    fn scroll_bar_x(&self) -> i32 {
        self.right() - 6
    }
    /// `scrollerHeight`.
    fn scroller_height(&self) -> i32 {
        let v = ((self.height * self.height) as f32 / self.content_height() as f32) as i32;
        v.max(32).min(self.height - 8)
    }
    /// `scrollBarY`.
    fn scroller_top(&self) -> i32 {
        (self.scroll as i32 * (self.height - self.scroller_height()) / self.max_scroll() + self.y)
            .max(self.y)
    }
    /// `AbstractScrollArea.mouseDragged` while the scrollbar is held.
    fn drag(&mut self, y: f64) {
        let Some(last) = self.held else { return };
        if y < self.y as f64 {
            self.set_scroll(0.0);
        } else if y > self.bottom() as f64 {
            self.set_scroll(self.max_scroll() as f64);
        } else {
            let max = self.max_scroll().max(1) as f64;
            let scale = (max / (self.height - self.scroller_height()) as f64).max(1.0);
            self.set_scroll(self.scroll + (y - last) * scale);
        }
        self.held = Some(y);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    None,
    List(usize),
    /// Open Pack Folder (0) or Done (1).
    Button(usize),
}

/// The open `ConfirmScreen` for an incompatible pack.
#[derive(Clone, Debug)]
struct Confirm {
    id: String,
    title: Text,
    message: Text,
}

/// What a click on the screen asks the game to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    /// The Open Pack Folder button.
    OpenFolder,
    /// The Done button (`onClose`: commit).
    Done,
    /// Horizon's own: a Modrinth hit the player picked, to download into the
    /// packs folder. The screen does not know where that is.
    BrowsePick(usize),
}

/// The pack screen and its state.
#[derive(Clone, Debug)]
pub struct PackScreen {
    /// `resourcePack.title`, or `dataPack.title` from Create World.
    pub title: Text,
    pub width: i32,
    pub height: i32,
    pub in_world: bool,
    pub packs: Vec<PackInfo>,
    pub model: SelectionModel,
    focus: Focus,
    /// 0: available, 1: selected.
    lists: [List; 2],
    confirm: Option<Confirm>,
    /// The selection changed since the screen opened.
    pub changed: bool,
    /// The packs' icons by their [`icon_texture`], and the browser's.
    pub icons: HashMap<String, Arc<[u8]>>,
    /// Horizon's own Add button and its Modrinth list, when the player has
    /// turned `packBrowser` on. Off, the screen stays vanilla's exactly
    /// (tools/test_pack_screen_parity.py).
    pub browser: Option<crate::pack_browser::Browser>,
    /// Which backdrop this screen wants drawn behind it this frame
    /// ([`Backdrop`]). Vanilla's own pack screen never asks for one.
    pub backdrop: Backdrop,
    /// The `icons` keys that came from the browser rather than from an
    /// installed pack. Each decoded icon is `PACK_ICON_SIZE` squared in RGBA
    /// (64 KiB), and a search brings twenty, so without this they piled up in
    /// `icons` for the rest of the session: every search added twenty more
    /// and none were ever freed.
    browser_icons: Vec<String>,
    /// Whether that button is drawn at all.
    pub browsing_allowed: bool,
    /// The browser's own search box, separate from the one that filters the
    /// player's installed packs.
    browser_search: TextField,
    /// The browser's search box has the keyboard.
    browser_focus: bool,
}

fn tr(key: &str) -> Text {
    Text::translate(key, &[])
}

/// The Add button is square. The button sprite is a nine-slice built for a
/// height of 20; drawn shorter, neither it nor its label sits right, so the
/// button keeps that height and is centred on the shorter search box.
const ADD_SIZE: i32 = 20;
/// A card in the grid: its icon beside its name, author and description.
const ROW_H: i32 = 74;
/// The air around a card's contents.
const CARD_PAD: i32 = 6;
/// The sidebar of filters down the left.
const SIDEBAR_W: i32 = 108;
/// The bar across the top holding Back and the search box.
const TOPBAR_H: i32 = 30;
/// A filter row in the sidebar.
const FILTER_H: i32 = 15;
/// The panels' colours, dark over whatever is behind them.
const PANEL: i32 = 0xF0_14_17_22u32 as i32;
const CARD: i32 = 0xFF_1E_22_30u32 as i32;
const CARD_HOVER: i32 = 0xFF_2A_30_42u32 as i32;
const SIDEBAR_BG: i32 = 0xFF_10_12_1Bu32 as i32;
/// The Install button: Modrinth's green, dimmed once a pack is in.
const GREEN: i32 = 0xFF_1B_D9_6Au32 as i32;
const GREEN_HOVER: i32 = 0xFF_3B_E8_85u32 as i32;
const INSTALLED_GREEN: i32 = 0xFF_2A_5E_3Fu32 as i32;
const GREEN_EDGE: i32 = 0xFF_0E_7A_3Cu32 as i32;
/// The icon drawn at the left of a row.
const ICON: i32 = 34;
/// The browser's search box and the button beside it.
const BROWSER_SEARCH_W: i32 = 200;
const SEARCH_BTN_W: i32 = 56;
/// The Back and Install buttons.
const BACK_W: i32 = 60;
const BACK_H: i32 = 20;
const INSTALL_W: i32 = 70;

impl PackScreen {
    /// `PackSelectionScreen.init`: the lists filled, nothing focused.
    pub fn new(
        m: &Measure,
        title: Text,
        width: i32,
        height: i32,
        in_world: bool,
        packs: Vec<PackInfo>,
        selected: &[String],
    ) -> Self {
        let model = SelectionModel::new(packs.iter().map(PackInfo::selectable).collect(), selected);
        let icons = packs
            .iter()
            .filter_map(|p| Some((icon_texture(&p.id), p.icon.clone()?)))
            .collect();
        let mut s = Self {
            title,
            width,
            height,
            in_world,
            packs,
            icons,
            model,
            focus: Focus::None,
            lists: [List::new(false, height - 66), List::new(true, height - 66)],
            confirm: None,
            browser: None,
            browsing_allowed: false,
            backdrop: Backdrop::None,
            browser_icons: Vec::new(),
            browser_search: {
                let mut field = TextField::new(0, 0, BROWSER_SEARCH_W, 18);
                field.hint = Some(tr("horizon.pack.searchHint").with_style(&Style {
                    color: Some(d::GRAY),
                    italic: Some(true),
                    ..Style::default()
                }));
                field
            },
            browser_focus: false,
            changed: false,
        };
        s.reposition(m);
        s.populate();
        s
    }
    fn info(&self, id: &str) -> Option<&PackInfo> {
        self.packs.iter().find(|p| p.id == id)
    }
    /// The header layout: the title and the drop info, centred.
    fn header(&self, m: &Measure) -> [(i32, i32); 2] {
        header_positions(
            self.width,
            m.width(&self.title),
            m.width(&tr("pack.dropInfo")),
        )
    }
    /// The footer's two buttons.
    fn footer(&self) -> [(i32, i32); 2] {
        footer_positions(self.width, self.height)
    }
    /// `repositionElements`: both lists fill the space between the bars.
    fn reposition(&mut self, _m: &Measure) {
        let content = self.height - 2 * BAR_HEIGHT;
        let w = self.width;
        self.lists[0].update_size(LIST_WIDTH, content, w / 2 - 15 - LIST_WIDTH, BAR_HEIGHT);
        self.lists[1].update_size(LIST_WIDTH, content, w / 2 + 15, BAR_HEIGHT);
    }
    /// `AbstractContainerEventHandler.setFocused` on the screen.
    fn set_focus(&mut self, f: Focus) {
        if self.focus == f {
            return;
        }
        if let Focus::List(i) = self.focus {
            self.lists[i].focused = false;
        }
        self.focus = f;
    }
    /// `TransferableSelectionList.updateList`: the list rebuilt from the
    /// model, the selected entry kept by its pack id.
    fn update_list(&mut self, side: usize, ids: Vec<String>) {
        let l = &mut self.lists[side];
        let keep = l.selected.and_then(|i| l.entries.get(i)).map(|e| {
            let Row::Pack(id) = &e.row;
            id.clone()
        });
        l.entries.clear();
        l.selected = None;
        for id in ids {
            let hit = keep.as_deref() == Some(id.as_str());
            self.lists[side].add(Row::Pack(id));
            if hit {
                let l = &mut self.lists[side];
                l.selected = Some(l.entries.len() - 1);
            }
        }
        let l = &mut self.lists[side];
        l.set_scroll(l.scroll);
    }
    /// `populateLists`: the selected list, then the available one.
    fn populate(&mut self) {
        let all = |m: &SelectionModel, side: bool| -> Vec<String> {
            (if side { &m.selected } else { &m.unselected })
                .iter()
                .map(|p| p.id.clone())
                .collect()
        };
        self.update_list(1, all(&self.model, true));
        self.update_list(0, all(&self.model, false));
    }
    /// `clearSelected`.
    fn clear_selected(&mut self) {
        for l in &mut self.lists {
            l.selected = None;
        }
    }
    /// The pack's index in its model list.
    fn model_index(&self, side: usize, id: &str) -> Option<usize> {
        let list = if side == 1 {
            &self.model.selected
        } else {
            &self.model.unselected
        };
        list.iter().position(|p| p.id == id)
    }
    fn flags(&self, side: usize, id: &str) -> (bool, bool, bool, bool) {
        let Some(i) = self.model_index(side, id) else {
            return (false, false, false, false);
        };
        let s = side == 1;
        (
            self.model.can_select(s, i),
            self.model.can_unselect(s, i),
            self.model.can_move_up(s, i),
            self.model.can_move_down(s, i),
        )
    }
    fn overlay(&self, id: &str) -> bool {
        self.info(id).is_none_or(|p| !p.fixed || !p.required)
    }

    /// Whether a left click activates a footer or confirmation button.
    /// Pack entries and the search field do not play widget click sounds.
    pub fn button_at(&self, m: &Measure, x: f64, y: f64) -> bool {
        let buttons = if let Some(c) = &self.confirm {
            self.confirm_layout(m, c).2
        } else {
            self.footer()
        };
        buttons.into_iter().any(|(bx, by)| {
            x >= bx as f64 && y >= by as f64 && x < (bx + 150) as f64 && y < (by + 20) as f64
        })
    }
    /// A left click (`Screen.mouseClicked`).
    pub fn click(&mut self, m: &Measure, x: f64, y: f64) -> Action {
        if self.confirm.is_some() {
            return self.confirm_click(m, x, y);
        }
        if let Some(action) = self.browser_click(m, x, y) {
            return action;
        }
        for side in 0..2 {
            if !self.lists[side].is_over(x, y) {
                continue;
            }
            let l = &self.lists[side];
            let scrolling = l.scrollable()
                && x >= l.scroll_bar_x() as f64
                && x <= (l.scroll_bar_x() + 6) as f64
                && y >= l.y as f64
                && y < l.bottom() as f64;
            // updateScrolling: a press on the scroller holds it.
            if scrolling {
                self.lists[side].held = Some(y);
                self.set_focus(Focus::List(side));
                return Action::None;
            }
            if let Some(i) = l.entry_at(x, y) {
                let Row::Pack(id) = l.entries[i].row.clone();
                let current = self.entry_click(side, i, &id, x, y);
                if self.lists[side]
                    .entries
                    .iter()
                    .any(|e| e.row == Row::Pack(id.clone()))
                {
                    let l = &mut self.lists[side];
                    l.focused = true;
                    if current {
                        l.set_selected(Some(i));
                    }
                }
                self.set_focus(Focus::List(side));
            }
            return Action::None;
        }
        for (i, (bx, by)) in self.footer().into_iter().enumerate() {
            if x >= bx as f64 && y >= by as f64 && x < (bx + 150) as f64 && y < (by + 20) as f64 {
                self.set_focus(Focus::Button(i));
                return if i == 0 {
                    Action::OpenFolder
                } else {
                    Action::Done
                };
            }
        }
        Action::None
    }
    /// `PackEntry.mouseClicked`; true when the entry clicked is still the
    /// list's own (nothing was repopulated).
    fn entry_click(&mut self, side: usize, i: usize, id: &str, x: f64, y: f64) -> bool {
        if !self.overlay(id) {
            return true;
        }
        let (rx, ry) = (
            x - f64::from(self.lists[side].row_left()),
            y - f64::from(self.lists[side].row_top(i)),
        );
        if rx > 32.0 {
            return true;
        }
        self.clear_selected();
        let (sel, unsel, up, down) = self.flags(side, id);
        let index = self.model_index(side, id).unwrap_or(0);
        let s = side == 1;
        if sel {
            if self
                .info(id)
                .is_some_and(|p| p.compat != Compat::Compatible)
            {
                self.open_confirm(id);
                return true;
            }
            self.model.activate(s, index, true);
        } else if rx < 16.0 && unsel {
            self.model.activate(s, index, false);
        } else if rx > 16.0 && ry < 16.0 && up {
            self.model.move_by(s, index, true);
        } else if rx > 16.0 && ry > 16.0 && down {
            self.model.move_by(s, index, false);
        } else {
            return true;
        }
        self.changed = true;
        self.populate();
        false
    }
    /// `handlePackSelection` of an incompatible pack: the ConfirmScreen
    /// (the pack screen loses its focus as `Gui.setScreen` clears it).
    fn open_confirm(&mut self, id: &str) {
        let compat = self.info(id).map_or(Compat::Unknown, |p| p.compat);
        self.set_focus(Focus::None);
        for l in &mut self.lists {
            l.focused = false;
        }
        self.confirm = Some(Confirm {
            id: id.to_owned(),
            title: tr("pack.incompatible.confirm.title"),
            message: tr(&format!("pack.incompatible.confirm.{}", compat.key())),
        });
    }
    /// The ConfirmScreen's layout: title, message lines and the two buttons.
    fn confirm_layout(
        &self,
        m: &Measure,
        c: &Confirm,
    ) -> ((i32, i32), (Vec<(Text, i32)>, i32, i32), [(i32, i32); 2]) {
        let max = self.width - 50;
        let lines = d::label_lines(m, &c.message, max, 15, &Style::default());
        let mw = d::label_width(&lines, max);
        let mh = lines.len() as i32 * 9;
        let tw = m.width(&c.title);
        let col = tw.max(mw).max(304);
        let total = 9 + 8 + mh + 8 + 36;
        let lx = (0.5 * (self.width - col) as f32) as i32;
        let ly = (0.5 * (self.height - total) as f32) as i32;
        let cell = |w: i32| lx + (0.5 * (col - w) as f32) as i32;
        let by = ly + 9 + 8 + mh + 8 + 16;
        let bx = cell(304);
        (
            (cell(tw), ly),
            (lines, cell(mw), ly + 17),
            [(bx, by), (bx + 154, by)],
        )
    }
    fn confirm_click(&mut self, m: &Measure, x: f64, y: f64) -> Action {
        let Some(c) = self.confirm.clone() else {
            return Action::None;
        };
        let (_, _, buttons) = self.confirm_layout(m, &c);
        for (i, (bx, by)) in buttons.into_iter().enumerate() {
            if x >= bx as f64 && y >= by as f64 && x < (bx + 150) as f64 && y < (by + 20) as f64 {
                // The callback: back to the pack screen (repositioned), then select.
                self.confirm = None;
                self.reposition(m);
                if i == 0
                    && let Some(index) = self.model_index(0, &c.id)
                {
                    self.model.activate(false, index, true);
                    self.changed = true;
                    self.populate();
                }
                return Action::None;
            }
        }
        Action::None
    }
    /// The focus, the lists' rows, scroll and selection (for debugging).
    pub fn debug(&self) -> String {
        format!(
            "{:?} {:?}",
            self.focus,
            self.lists
                .iter()
                .map(|l| (
                    l.scroll,
                    l.selected,
                    l.focused,
                    l.entries.iter().map(|e| e.y).collect::<Vec<_>>()
                ))
                .collect::<Vec<_>>()
        )
    }
    /// Whether the confirmation screen is shown.
    pub fn confirming(&self) -> bool {
        self.confirm.is_some()
    }
    /// Escape on the confirmation screen answers no.
    pub fn cancel_confirm(&mut self, m: &Measure) -> bool {
        if self.confirm.take().is_some() {
            self.reposition(m);
            return true;
        }
        false
    }
    /// `TransferableSelectionList.keyPressed`: Space or Enter selects or
    /// unselects the focused pack, Shift+Up/Down moves it in its list, and the
    /// arrow keys and Tab move focus and selection like `Screen.keyPressed`.
    pub fn key_pressed(&mut self, key: winit::keyboard::KeyCode, shift: bool) -> bool {
        use winit::keyboard::KeyCode as K;
        if self.confirm.is_some() || self.browser.is_some() {
            return false;
        }
        match key {
            K::Space | K::Enter => {
                let Focus::List(side) = self.focus else {
                    return false;
                };
                let Some(i) = self.selected_entry(side) else {
                    return false;
                };
                let Row::Pack(id) = self.lists[side].entries[i].row.clone();
                self.keyboard_select(side, &id);
                true
            }
            K::ArrowDown | K::ArrowUp if shift => {
                let Focus::List(side) = self.focus else {
                    return false;
                };
                let Some(i) = self.selected_entry(side) else {
                    return false;
                };
                let Row::Pack(id) = self.lists[side].entries[i].row.clone();
                self.keyboard_move(side, &id, key == K::ArrowUp);
                true
            }
            K::ArrowDown | K::ArrowUp => {
                self.arrow_key(key == K::ArrowDown);
                true
            }
            K::ArrowLeft | K::ArrowRight => {
                self.horizontal_arrow(key == K::ArrowRight);
                true
            }
            K::Tab => {
                self.tab_focus(!shift);
                true
            }
            _ => false,
        }
    }
    fn selected_entry(&self, side: usize) -> Option<usize> {
        self.lists[side]
            .selected
            .filter(|&i| i < self.lists[side].entries.len())
    }
    /// Move keyboard focus to a list and select one of its entries.
    fn focus_list(&mut self, side: usize, index: Option<usize>) {
        if self.lists[side].entries.is_empty() {
            self.set_focus(Focus::None);
            for l in &mut self.lists {
                l.focused = false;
            }
            return;
        }
        self.set_focus(Focus::List(side));
        for (i, l) in self.lists.iter_mut().enumerate() {
            l.focused = i == side;
        }
        self.lists[side].selected = index.filter(|&i| i < self.lists[side].entries.len());
        self.ensure_visible(side);
    }
    /// `AbstractSelectionList.ensureVisible`: scroll the selected row into view.
    fn ensure_visible(&mut self, side: usize) {
        let Some(i) = self.selected_entry(side) else {
            return;
        };
        let l = &mut self.lists[side];
        let top = l.row_top(i);
        let bottom = top + ITEM_HEIGHT;
        let (list_top, list_bottom) = (l.y, l.bottom());
        if top < list_top {
            l.set_scroll(l.scroll - f64::from(list_top - top));
        } else if bottom > list_bottom {
            l.set_scroll(l.scroll + f64::from(bottom - list_bottom));
        }
    }
    /// `TransferableSelectionList.PackEntry.keyboardSelection`: select or
    /// unselect the pack, then focus the first entry of the other list. An
    /// incompatible pack opens its confirmation instead of being selected.
    fn keyboard_select(&mut self, side: usize, id: &str) {
        let Some(index) = self.model_index(side, id) else {
            return;
        };
        let selected = side == 1;
        let can_select = self.model.can_select(selected, index);
        let can_unselect = self.model.can_unselect(selected, index);
        if can_select {
            if self
                .info(id)
                .is_some_and(|p| p.compat != Compat::Compatible)
            {
                self.open_confirm(id);
                return;
            }
            if self.model.activate(selected, index, true) {
                self.changed = true;
                self.populate();
                self.focus_list(1 - side, Some(0));
            }
        } else if can_unselect && self.model.activate(selected, index, false) {
            self.changed = true;
            self.populate();
            self.focus_list(1 - side, Some(0));
        }
    }
    /// `PackEntry.keyboardMoveUp` / `keyboardMoveDown`.
    fn keyboard_move(&mut self, side: usize, id: &str, up: bool) {
        let Some(index) = self.model_index(side, id) else {
            return;
        };
        if self.model.move_by(side == 1, index, up) {
            self.changed = true;
            self.populate();
            self.ensure_visible(side);
        }
    }
    /// `ObjectSelectionList.nextFocusPath` / `Screen.keyPressed` for Up/Down.
    fn arrow_key(&mut self, down: bool) {
        match self.focus {
            Focus::List(side) => {
                let len = self.lists[side].entries.len();
                if len == 0 {
                    return;
                }
                let next = match self.lists[side].selected {
                    Some(i) if down => (i + 1 < len).then_some(i + 1),
                    Some(i) => i.checked_sub(1),
                    None if down => Some(0),
                    None => Some(len - 1),
                };
                self.lists[side].selected = next;
                self.ensure_visible(side);
            }
            Focus::Button(i) => {
                if !down {
                    self.focus_list(if i == 0 { 0 } else { 1 }, Some(0));
                }
            }
            Focus::None => {
                let Some(side) = [0usize, 1]
                    .into_iter()
                    .find(|&side| !self.lists[side].entries.is_empty())
                else {
                    return;
                };
                let len = self.lists[side].entries.len();
                let index = if down { 0 } else { len - 1 };
                self.focus_list(side, Some(index));
            }
        }
    }
    /// Left/Right arrow focus navigation between the two lists and buttons.
    fn horizontal_arrow(&mut self, right: bool) {
        match self.focus {
            Focus::List(side) => {
                let target = if right {
                    side + 1
                } else {
                    side.checked_sub(1).unwrap_or(1)
                };
                if target < 2 && !self.lists[target].entries.is_empty() {
                    let keep = self.selected_entry(target).unwrap_or(0);
                    self.focus_list(target, Some(keep));
                }
            }
            Focus::Button(i) => self.set_focus(Focus::Button(1 - i)),
            Focus::None => {
                let side = usize::from(right);
                let side = if self.lists[side].entries.is_empty() {
                    1 - side
                } else {
                    side
                };
                if !self.lists[side].entries.is_empty() {
                    self.focus_list(side, Some(0));
                }
            }
        }
    }
    /// Tab focus navigation over the children in `PackSelectionScreen.init`
    /// order: the available list, the selected list, Open Pack Folder, Done.
    fn tab_focus(&mut self, forward: bool) {
        let order: Vec<usize> = [0usize, 1, 2, 3]
            .into_iter()
            .filter(|&slot| slot >= 2 || !self.lists[slot].entries.is_empty())
            .collect();
        if order.is_empty() {
            return;
        }
        let current = match self.focus {
            Focus::None => None,
            Focus::List(side) => Some(side),
            Focus::Button(i) => Some(2 + i),
        };
        let at = current.and_then(|c| order.iter().position(|&s| s == c));
        let next = match at {
            Some(i) if forward => order[(i + 1) % order.len()],
            Some(i) => order[(i + order.len() - 1) % order.len()],
            None if forward => order[0],
            None => *order.last().unwrap(),
        };
        if next < 2 {
            let keep = self.selected_entry(next).unwrap_or(0);
            self.focus_list(next, Some(keep));
        } else {
            self.set_focus(Focus::Button(next - 2));
            for l in &mut self.lists {
                l.focused = false;
            }
        }
    }
    /// The mouse wheel (`AbstractScrollArea.mouseScrolled`).
    /// The pointer moved with the button held: a held scrollbar follows it.
    pub fn drag(&mut self, y: f64) {
        for l in &mut self.lists {
            l.drag(y);
        }
    }
    /// `onRelease`.
    pub fn release(&mut self) {
        for l in &mut self.lists {
            l.held = None;
        }
    }
    pub fn scroll(&mut self, x: f64, y: f64, amount: f64) {
        if self.confirm.is_some() {
            return;
        }
        for l in &mut self.lists {
            if l.is_over(x, y) {
                l.set_scroll(l.scroll - amount * f64::from(ITEM_HEIGHT) / 2.0);
                return;
            }
        }
    }
    /// Typed text. The vanilla screen has no text field: only Horizon's own
    /// pack browser takes typing.
    pub fn type_text(&mut self, m: &Measure, s: &str) {
        if self.browser.is_some() {
            self.browser_search.insert_text(m, s);
        }
    }
    /// Ctrl+A/C/V/X in the browser's search box; false when it is not open.
    pub fn shortcut(
        &mut self,
        m: &Measure,
        shortcut: crate::clipboard::EditShortcut,
        clipboard: &mut dyn crate::clipboard::Clipboard,
    ) -> bool {
        if !self.search_focused() {
            return false;
        }
        self.browser_search.shortcut(m, shortcut, clipboard);
        true
    }
    /// Backspace in the browser's search box.
    pub fn erase(&mut self, m: &Measure, count: isize) {
        if self.browser.is_some() {
            self.browser_search.delete_chars(m, -count);
        }
    }
    /// Keeps a browser icon, remembering it so [`Self::release_browser_icons`]
    /// can free it again. The installed packs' own icons are not touched.
    pub fn keep_browser_icon(&mut self, key: String, icon: Arc<[u8]>) {
        if self.icons.insert(key.clone(), icon).is_none() {
            self.browser_icons.push(key);
        }
    }
    /// Frees every icon the browser downloaded. Called when it closes: the
    /// pack lists behind it never drew these.
    pub fn release_browser_icons(&mut self) {
        for key in self.browser_icons.drain(..) {
            self.icons.remove(&key);
        }
        self.icons.shrink_to_fit();
    }
    /// Runs the browser's search on what is typed in its box. The screen
    /// calls this for the Search button and for Enter.
    pub fn browser_submit(&mut self) {
        let query = self.browser_search.value.clone();
        if let Some(browser) = &mut self.browser {
            browser.query = query;
            browser.search();
        }
    }
    /// Whether the browser's own search box has the keyboard, so the game
    /// sends it typing rather than treating it as a hotkey.
    pub fn browser_typing(&self) -> bool {
        // The browser has one text field, so it always takes typing. Clearing
        // it on a click elsewhere made typing after picking a filter or a card
        // go nowhere, and Search then submitted stale text.
        self.browser.is_some()
    }
    pub fn search_focused(&self) -> bool {
        // The browser's own box counts: the game routes typing by this.
        self.browser_typing()
    }
    /// Resize (`Screen.init` on a new size: `repositionElements`).
    pub fn resize(&mut self, m: &Measure, width: i32, height: i32) {
        self.width = width;
        self.height = height;
        self.reposition(m);
    }
    /// `PackSelectionModel.commit`: the selection as options.txt stores it.
    pub fn commit(&self) -> Vec<String> {
        self.model.commit()
    }
    /// Points the icon blits of `draws` at the atlas's pack icon slots and
    /// writes the icons into them, one slot per icon drawn (vanilla registers a
    /// texture per pack). Icons past the last slot keep `unknown_pack`.
    pub fn bind_icons(&self, draws: &mut [Draw], atlas: &HudAtlas, patches: &mut Vec<Patch>) {
        let mut slots = 0..PACK_ICON_SLOTS;
        for draw in draws {
            let Draw::Blit { texture, .. } = draw else {
                continue;
            };
            let Some(icon) = self.icons.get(texture.as_str()) else {
                continue;
            };
            let Some(slot) = slots.next() else {
                return;
            };
            let sprite = format!("horizon/pack-icon{slot}");
            let Some(rect) = atlas.sprites.get(&sprite) else {
                return;
            };
            patches.push(Patch {
                x: (rect.u0 * atlas.width as f32).round() as u32,
                y: (rect.v0 * atlas.height as f32).round() as u32,
                width: PACK_ICON_SIZE,
                height: PACK_ICON_SIZE,
                rgba: icon.to_vec(),
            });
            *texture = sprite;
        }
    }

    /// The shown screen's calls (`Screen.extractRenderState`); `blink_ms`
    /// is the time since the search box took the focus.
    pub fn draw(&self, m: &Measure, mouse: (i32, i32), _blink_ms: u64, now_ms: i64) -> Vec<Draw> {
        let mut out = Vec::new();
        // PackSelectionScreen, or the ConfirmScreen over it (its title and
        // its message).
        crate::widgets::begin_screen(|| match &self.confirm {
            Some(c) => crate::widgets::ScreenInfo::new(
                "packs/confirm",
                crate::widgets::join_for_narration(&[&c.title.plain(), &c.message.plain()]),
            ),
            None => crate::widgets::ScreenInfo::new("packs", self.title.plain()),
        });
        if let Some(c) = &self.confirm {
            let ((tx, ty), (lines, mx, my), buttons) = self.confirm_layout(m, c);
            d::string_widget(&mut out, m, &c.title, tx, ty, 0);
            d::label(&mut out, &lines, mx, my, self.width - 50, true);
            for ((bx, by), key) in buttons.into_iter().zip(["gui.yes", "gui.no"]) {
                let hover = d::inside(mouse, bx, by, 150, 20);
                crate::widgets::widget_cursor(hover, true);
                d::button(&mut out, m, &tr(key), bx, by, 150, 20, true, hover, now_ms);
            }
            return out;
        }
        let [(tx, ty), (dx, dy)] = self.header(m);
        d::string_widget(&mut out, m, &self.title, tx, ty, 0);
        d::string_widget(
            &mut out,
            m,
            &tr("pack.dropInfo").with_color(d::GRAY),
            dx,
            dy,
            0,
        );
        for side in 0..2 {
            self.draw_list(&mut out, m, side, mouse);
        }
        self.draw_footer(
            &mut out,
            m,
            mouse,
            now_ms,
            [&tr("pack.openFolder"), &tr("gui.done")],
        );
        self.draw_browser(&mut out, m, mouse, now_ms);
        out
    }
    /// The Add button and the screen it opens. `None` leaves the click to
    /// the vanilla screen beneath.
    fn browser_click(&mut self, m: &Measure, x: f64, y: f64) -> Option<Action> {
        if !self.browsing_allowed {
            return None;
        }
        let point = (x as i32, y as i32);
        if self.browser.is_some() {
            let (bx, by) = self.back_button();
            if d::inside(point, bx, by, BACK_W, BACK_H) {
                self.browser = None;
                self.browser_focus = false;
                // Back to the vanilla pack screen, which wants no backdrop.
                self.backdrop = Backdrop::None;
                self.release_browser_icons();
                return Some(Action::None);
            }
            let (qx, qy) = self.browser_search_box();
            if d::inside(point, qx, qy, BROWSER_SEARCH_W, 18) {
                self.browser_search.x = qx;
                self.browser_search.y = qy;
                self.browser_search.click(m, x, false);
                self.browser_focus = true;
                return Some(Action::None);
            }
            let (sx2, sy2) = self.browser_search_button();
            if d::inside(point, sx2, sy2, SEARCH_BTN_W, 18) {
                self.browser_submit();
                return Some(Action::None);
            }
            for i in 0..crate::pack_browser::FILTERS.len() as i32 {
                let (fx, fy, fw, fh) = self.filter_box(i);
                if d::inside(point, fx, fy, fw, fh) {
                    let query = self.browser_search.value.clone();
                    if let Some(browser) = &mut self.browser {
                        if !browser.filters.insert(i as usize) {
                            browser.filters.remove(&(i as usize));
                        }
                        // A filter is only meaningful once it is searched on.
                        browser.query = query;
                        browser.search();
                    }
                    return Some(Action::None);
                }
            }
            let fits = self.browser_row_count();
            let busy = self.browser.as_ref().is_some_and(|b| b.busy);
            let hits = self.browser.as_ref().map_or(0, |b| b.hits.len() as i32);
            for i in 0..hits.min(fits) {
                let (ix, iy) = self.install_button(i);
                if d::inside(point, ix, iy, INSTALL_W, BACK_H) {
                    if busy {
                        return Some(Action::None);
                    }
                    return Some(Action::BrowsePick(i as usize));
                }
            }
            // The screen is modal: nothing beneath it takes the click.
            return Some(Action::None);
        }
        let (bx, by) = self.add_button();
        if d::inside(point, bx, by, ADD_SIZE, ADD_SIZE) {
            let mut browser = crate::pack_browser::Browser::new();
            // Opens on an empty query (vanilla has no pack filter to carry).
            browser.search();
            self.browser_focus = true;
            self.browser = Some(browser);
            // Horizon's own screen, so it may ask for the menu panorama.
            self.backdrop = Backdrop::Panorama;
            return Some(Action::None);
        }
        None
    }
    /// The Back button, top left of the browser.
    fn back_button(&self) -> (i32, i32) {
        (8, 8)
    }
    /// The browser's search box and the button beside it.
    fn browser_search_box(&self) -> (i32, i32) {
        let total = BROWSER_SEARCH_W + 4 + SEARCH_BTN_W;
        let left = BACK_W + 16;
        let centred = (self.width - total) / 2;
        (centred.max(left), 5)
    }
    fn browser_search_button(&self) -> (i32, i32) {
        let (x, y) = self.browser_search_box();
        (x + BROWSER_SEARCH_W + 4, y)
    }
    /// The Install button of row `i`.
    fn install_button(&self, i: i32) -> (i32, i32) {
        // Top right, beside the name. It used to sit bottom right, where the
        // description ran under it.
        let (cx, cy, cw, _) = self.card_box(i);
        (cx + cw - INSTALL_W - CARD_PAD, cy + CARD_PAD)
    }
    /// The browser's content column: centred, and never wider than it reads
    /// comfortably.
    fn browser_area(&self) -> (i32, i32, i32, i32) {
        let x = SIDEBAR_W + 6;
        let top = TOPBAR_H + 6;
        let w = (self.width - x - 6).max(120);
        let h = (self.height - top - 6).max(ROW_H);
        (x, top, w, h)
    }
    /// Two columns where there is room for them, otherwise one.
    fn browser_columns(&self) -> i32 {
        let (_, _, w, _) = self.browser_area();
        if w >= 360 { 2 } else { 1 }
    }
    /// The card at `i`: its box in the grid.
    fn card_box(&self, i: i32) -> (i32, i32, i32, i32) {
        let (px, py, pw, _) = self.browser_area();
        let cols = self.browser_columns();
        let cw = (pw - 6 * (cols - 1)) / cols;
        let (cx, cy) = (i % cols, i / cols);
        (px + cx * (cw + 6), py + cy * (ROW_H + 6), cw, ROW_H)
    }
    /// The filter row `i` in the sidebar.
    fn filter_box(&self, i: i32) -> (i32, i32, i32, i32) {
        (6, TOPBAR_H + 18 + i * FILTER_H, SIDEBAR_W - 12, FILTER_H)
    }
    /// How many rows fit the column.
    fn browser_row_count(&self) -> i32 {
        let (_, _, _, ph) = self.browser_area();
        (((ph + 6) / (ROW_H + 6)) * self.browser_columns()).max(0)
    }
    /// Horizon's Add button, and the screen it opens. Nothing is drawn
    /// unless the player turned `packBrowser` on, so the screen's vanilla
    /// parity is untouched by default.
    fn draw_browser(&self, out: &mut Vec<Draw>, m: &Measure, mouse: (i32, i32), now_ms: i64) {
        if !self.browsing_allowed {
            return;
        }
        let Some(browser) = &self.browser else {
            let (bx, by) = self.add_button();
            let hover = d::inside(mouse, bx, by, ADD_SIZE, ADD_SIZE);
            d::button(
                out,
                m,
                &tr("horizon.pack.add"),
                bx,
                by,
                ADD_SIZE,
                ADD_SIZE,
                true,
                hover,
                now_ms,
            );
            if hover {
                d::tooltip(out, m, &tr("horizon.pack.addInfo"), mouse);
            }
            return;
        };
        // Modal and opaque: vanilla's own menu background tiled over the
        // whole screen, then a wash, so none of the pack lists shows through.
        d::sprite(out, "gui/menu_background", 0, 0, self.width, self.height);
        d::fill(out, 0, 0, self.width, self.height, PANEL);
        // The sidebar of filters, and the bar across the top.
        d::fill(out, 0, 0, SIDEBAR_W, self.height, SIDEBAR_BG);
        d::fill(out, 0, 0, self.width, TOPBAR_H, SIDEBAR_BG);
        let (bx, by) = self.back_button();
        let back_hover = d::inside(mouse, bx, by, BACK_W, BACK_H);
        crate::widgets::declare_action(
            crate::widgets::Action::Back,
            [bx as f32, by as f32, BACK_W as f32, BACK_H as f32],
            true,
        );
        d::button(
            out,
            m,
            &tr("gui.back"),
            bx,
            by,
            BACK_W,
            BACK_H,
            true,
            back_hover,
            now_ms,
        );
        // The search row: its box and the button that runs it.
        let (qx, qy) = self.browser_search_box();
        let mut field = self.browser_search.clone();
        field.x = qx;
        field.y = qy;
        field.draw(out, m, 0, None);
        let (sbx, sby) = self.browser_search_button();
        d::button(
            out,
            m,
            &tr("horizon.pack.search"),
            sbx,
            sby,
            SEARCH_BTN_W,
            18,
            !browser.busy,
            d::inside(mouse, sbx, sby, SEARCH_BTN_W, 18),
            now_ms,
        );
        // The sidebar's heading and its filters.
        let heading = tr("horizon.pack.filters").with_style(&Style {
            bold: Some(true),
            ..Style::default()
        });
        d::string_widget(out, m, &heading, 6, TOPBAR_H + 5, 0);
        for (i, (key, _, _)) in crate::pack_browser::FILTERS.iter().enumerate() {
            let i = i as i32;
            let (fx, fy, fw, fh) = self.filter_box(i);
            let on = browser.filters.contains(&(i as usize));
            let hover = d::inside(mouse, fx, fy, fw, fh);
            if hover {
                d::fill(out, fx - 2, fy - 1, fx + fw + 2, fy + fh - 1, CARD_HOVER);
            }
            // A small box, filled when the filter is on.
            d::fill(out, fx, fy, fx + 7, fy + 7, 0xFF_44_4C_63u32 as i32);
            if on {
                d::fill(out, fx + 1, fy + 1, fx + 6, fy + 6, 0xFF_6C_C6_4Bu32 as i32);
            }
            let label = tr(key).with_color(if on { d::WHITE as u32 } else { d::GRAY });
            d::string_widget(out, m, &label, fx + 11, fy - 1, 0);
        }
        let (px, py, pw, ph) = self.browser_area();
        let message = if browser.busy && browser.installing.is_none() {
            Some(tr("horizon.pack.addWorking"))
        } else if let Some(status) = &browser.status {
            Some(Text::translate(
                "horizon.pack.addFailed",
                &[Text::literal(status.clone())],
            ))
        } else if browser.hits.is_empty() {
            Some(tr("horizon.pack.addNone"))
        } else {
            None
        };
        if let Some(message) = message {
            let lines = d::label_lines(
                m,
                &message.with_color(d::GRAY),
                pw - 8,
                6,
                &Style::default(),
            );
            d::label(out, &lines, px + 4, py + 20, pw - 8, true);
            return;
        }
        let fits = self.browser_row_count();
        for (i, hit) in browser.hits.iter().enumerate() {
            let i = i as i32;
            if i >= fits {
                break;
            }
            let (cx, cy, cw, ch) = self.card_box(i);
            if cy + ch > py + ph {
                break;
            }
            let over = d::inside(mouse, cx, cy, cw, ch);
            d::fill(
                out,
                cx,
                cy,
                cx + cw,
                cy + ch,
                if over { CARD_HOVER } else { CARD },
            );
            // The icon, once one has arrived: `bind_icons` swaps the texture
            // for the atlas slot it patched the PNG into.
            let texture = icon_texture(&hit.id);
            if self.icons.contains_key(&texture) {
                out.push(Draw::Blit {
                    texture,
                    x: cx + CARD_PAD,
                    y: cy + CARD_PAD,
                    w: ICON,
                    h: ICON,
                    u: 0.0,
                    v: 0.0,
                    src: [PACK_ICON_SIZE as i32, PACK_ICON_SIZE as i32],
                    tex: [PACK_ICON_SIZE as i32, PACK_ICON_SIZE as i32],
                    color: d::WHITE,
                });
            }
            // The name and author sit in the column between the icon and
            // the Install button; the description runs the card's full width
            // under both, so no two of them can overlap.
            let text_x = cx + CARD_PAD + ICON + CARD_PAD;
            let text_w = (cx + cw - CARD_PAD - INSTALL_W - CARD_PAD - text_x).max(20);
            let name = d::label_lines(
                m,
                &Text::literal(hit.title.clone()).with_style(&Style {
                    bold: Some(true),
                    ..Style::default()
                }),
                text_w,
                1,
                &Style::default(),
            );
            d::label(out, &name, text_x, cy + CARD_PAD + 1, text_w, false);
            if !hit.author.is_empty() {
                let author = d::label_lines(
                    m,
                    &Text::literal(hit.author.clone()).with_color(d::GRAY),
                    text_w,
                    1,
                    &Style::default(),
                );
                d::label(out, &author, text_x, cy + CARD_PAD + 12, text_w, false);
            }
            let body_w = (cw - 2 * CARD_PAD).max(20);
            let lines = d::label_lines(
                m,
                &Text::literal(hit.description.clone()).with_color(d::GRAY),
                body_w,
                2,
                &Style::default(),
            );
            // Below the icon, which is the tallest thing in the top row.
            d::label(
                out,
                &lines,
                cx + CARD_PAD,
                cy + CARD_PAD + ICON + 5,
                body_w,
                false,
            );
            let (ix, iy) = self.install_button(i);
            let done = browser.installed.contains(&(i as usize));
            let running = browser.installing == Some(i as usize);
            let label = if done {
                tr("horizon.pack.installed")
            } else if running {
                tr("horizon.pack.installing")
            } else {
                tr("horizon.pack.install")
            };
            // Drawn rather than the vanilla button sprite, so it can be the
            // green the design asks for.
            let hovered = d::inside(mouse, ix, iy, INSTALL_W, BACK_H);
            let face = if done {
                INSTALLED_GREEN
            } else if hovered && !browser.busy {
                GREEN_HOVER
            } else {
                GREEN
            };
            d::fill(out, ix, iy, ix + INSTALL_W, iy + BACK_H, GREEN_EDGE);
            d::fill(
                out,
                ix + 1,
                iy + 1,
                ix + INSTALL_W - 1,
                iy + BACK_H - 1,
                face,
            );
            let lw = m.width(&label);
            d::string_widget(
                out,
                m,
                &label,
                ix + (INSTALL_W - lw) / 2,
                iy + (BACK_H - 8) / 2,
                0,
            );
        }
    }
    /// Horizon's own Add button: in the header band, at the screen's top
    /// right, since vanilla's header holds only the title and the drop info.
    fn add_button(&self) -> (i32, i32) {
        (self.width - ADD_SIZE - 6, (BAR_HEIGHT - ADD_SIZE) / 2)
    }
    /// The footer's two buttons, "Open Pack Folder" and "Done", over their
    /// labels; a label wider than its button scrolls with the clock.
    fn draw_footer(
        &self,
        out: &mut Vec<Draw>,
        m: &Measure,
        mouse: (i32, i32),
        now_ms: i64,
        labels: [&Text; 2],
    ) {
        for (i, ((bx, by), label)) in self.footer().into_iter().zip(labels).enumerate() {
            let hover = d::inside(mouse, bx, by, 150, 20);
            // The cursor follows the mouse; the highlight also keyboard focus.
            crate::widgets::widget_cursor(hover, true);
            if i == 1 && self.browser.is_none() {
                crate::widgets::declare_action(
                    crate::widgets::Action::Done,
                    [bx as f32, by as f32, 150.0, 20.0],
                    true,
                );
            }
            d::button(
                out,
                m,
                label,
                bx,
                by,
                150,
                20,
                true,
                hover || self.focus == Focus::Button(i),
                now_ms,
            );
            if i == 0 {
                crate::widgets::last_narratable(|n| {
                    n.hint = Some(tr("pack.folderInfo").plain());
                });
            }
            if i == 0 && hover {
                d::tooltip(out, m, &tr("pack.folderInfo"), mouse);
            }
        }
    }
    /// `TransferableSelectionList.renderWidget`.
    fn draw_list(&self, out: &mut Vec<Draw>, m: &Measure, side: usize, mouse: (i32, i32)) {
        let l = &self.lists[side];
        let (mx, my) = (f64::from(mouse.0), f64::from(mouse.1));
        let hovered = if l.is_over(mx, my) {
            l.entry_at(mx, my)
        } else {
            None
        };
        let header = if l.selected_side {
            "pack.selected.title"
        } else {
            "pack.available.title"
        };
        // TransferableSelectionList: the row under the mouse, else the
        // selected one, a pack "Selected: <title>".
        crate::widgets::narratable(|| {
            use crate::widgets::{ListKind, Narratable, Row as Narrated};
            let narrated = |i: usize| {
                let Row::Pack(id) = &l.entries[i].row;
                let title = self
                    .info(id)
                    .map_or_else(|| Text::literal(id.clone()), |p| p.title.clone());
                Narrated::new(i, Text::translate("narrator.select", &[title]).plain())
            };
            Narratable::list(
                ListKind::Object,
                l.entries.len(),
                hovered.map(narrated),
                l.selected.filter(|i| *i < l.entries.len()).map(narrated),
                [l.x as f32, l.y as f32, l.width as f32, l.height as f32],
            )
            .key(crate::widgets::key_of(&("packs", side)))
            .focused(l.focused)
        });
        let prefix = if self.in_world { "inworld_" } else { "" };
        let right = l.right();
        d::blit(
            out,
            &format!("textures/gui/{prefix}menu_list_background.png"),
            l.x,
            l.y,
            (right as f32, (l.bottom() + l.scroll as i32) as f32),
            l.width,
            l.height,
            [32, 32],
        );
        out.push(Draw::Scissor {
            x0: l.x.clamp(0, self.width),
            y0: l.y.clamp(0, self.height),
            x1: right.clamp(0, self.width),
            y1: l.bottom().clamp(0, self.height),
        });
        let left = l.row_left();
        // renderHeader: the title, bold and underlined, centred on the row.
        let t = tr(header).with_style(&Style {
            underlined: Some(true),
            bold: Some(true),
            ..Style::default()
        });
        let tw = m.width(&t);
        d::text(
            out,
            t,
            left + l.width / 2 - tw / 2,
            (l.y + 3).min(l.y + 4 - l.scroll as i32),
            -1,
            true,
        );
        for (i, e) in l.entries.iter().enumerate() {
            let top = l.row_top(i);
            if top + ITEM_HEIGHT < l.y || top > l.bottom() {
                continue;
            }
            let Row::Pack(id) = &e.row;
            let row_h = ITEM_HEIGHT - 4;
            if l.selected == Some(i) {
                let color = if l.focused { -1 } else { -8355712 };
                // renderSelection: inset from the scrollbar when it shows.
                let (x0, x1) = if l.scrollable() {
                    (left - 2, right - 6 - 1)
                } else {
                    (
                        l.x + (l.width - l.row_width()) / 2,
                        l.x + (l.width + l.row_width()) / 2,
                    )
                };
                d::fill(out, x0, top - 2, x1, top + row_h + 2, color);
                d::fill(out, x0 + 1, top - 1, x1 - 1, top + row_h + 1, -16777216);
            }
            let Some(p) = self.info(id) else { continue };
            if p.compat != Compat::Compatible {
                let edge = left + l.row_width() - 3 - if l.scrollable() { 7 } else { 0 };
                d::fill(out, left - 1, top - 1, edge, top + row_h + 1, -8978432);
            }
            let icon = if p.icon.is_some() {
                icon_texture(id)
            } else {
                "textures/misc/unknown_pack.png".into()
            };
            d::blit(out, &icon, left, top, (0.0, 0.0), 32, 32, [32, 32]);
            let (mut name, (mut desc, mut desc_style)) =
                (p.title.clone(), p.extended_description());
            let focus_hover = l.selected == Some(i) && l.focused;
            if self.overlay(id) && (hovered == Some(i) || focus_hover) {
                d::fill(out, left, top, left + 32, top + 32, -1601138544);
                let (rx, ry) = (mouse.0 - left, mouse.1 - top);
                if p.compat != Compat::Compatible {
                    name = tr("pack.incompatible");
                    desc = tr(&format!("pack.incompatible.{}", p.compat.key())).with_color(d::GRAY);
                    desc_style = Style::color(d::GRAY);
                }
                let (sel, unsel, up, down) = self.flags(side, id);
                let mut arrow = |name: &str, on: bool| {
                    let s = if on {
                        format!("transferable_list/{name}_highlighted")
                    } else {
                        format!("transferable_list/{name}")
                    };
                    d::sprite(out, &s, left, top, 32, 32);
                };
                if sel {
                    arrow("select", rx < 32);
                } else {
                    if unsel {
                        arrow("unselect", rx < 16);
                    }
                    if up {
                        arrow("move_up", rx < 32 && rx > 16 && ry < 16);
                    }
                    if down {
                        arrow("move_down", rx < 32 && rx > 16 && ry > 16);
                    }
                }
            }
            d::string_widget(out, m, &name, left + 34, top + 1, 157);
            let lines = d::label_lines(m, &desc, 157, 2, &desc_style);
            d::label(out, &lines, left + 34, top + 12, 157, false);
        }
        out.push(Draw::NoScissor);
        d::blit(
            out,
            &format!("textures/gui/{prefix}header_separator.png"),
            l.x,
            l.y - 2,
            (0.0, 0.0),
            l.width,
            2,
            [32, 2],
        );
        d::blit(
            out,
            &format!("textures/gui/{prefix}footer_separator.png"),
            l.x,
            l.bottom(),
            (0.0, 0.0),
            l.width,
            2,
            [32, 2],
        );
        if l.scrollable() {
            d::sprite(
                out,
                "widget/scroller_background",
                l.scroll_bar_x(),
                l.y,
                6,
                l.height,
            );
            d::sprite(
                out,
                "widget/scroller",
                l.scroll_bar_x(),
                l.scroller_top(),
                6,
                l.scroller_height(),
            );
        }
    }
}

#[cfg(test)]
mod icon_tests {
    use super::*;

    fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(rgba)
            .unwrap();
        out
    }
    fn pack(id: &str, icon: Option<Arc<[u8]>>) -> PackInfo {
        PackInfo {
            id: id.into(),
            title: Text::literal(id),
            description: Text::literal(""),
            description_style: Style::default(),
            source: Source::BuiltIn,
            compat: Compat::Compatible,
            icon,
            required: false,
            position: Position::Top,
            fixed: false,
        }
    }

    /// Any size stretches over the whole square, nearest texels, as the
    /// icon texture is sampled into its 32x32 blit.
    #[test]
    fn icons_stretch_to_the_slot_by_nearest_texels() {
        let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 128]);
        let icon = load_icon(&png(2, 1, &[red, blue].concat())).unwrap();
        let side = PACK_ICON_SIZE as usize;
        assert_eq!(icon.len(), side * side * 4);
        let at = |x: usize, y: usize| &icon[(y * side + x) * 4..][..4];
        assert_eq!((at(0, 0), at(side / 2 - 1, side - 1)), (&red[..], &red[..]));
        assert_eq!(
            (at(side / 2, 0), at(side - 1, side - 1)),
            (&blue[..], &blue[..])
        );
        assert!(load_icon(b"not a png").is_none());
    }

    /// Programmer Art and High Contrast draw their own `pack.png`; a pack
    /// without one keeps `unknown_pack`.
    #[test]
    fn drawn_icons_take_atlas_slots() {
        let atlas =
            crate::hud::HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets"))
                .unwrap();
        let m = Measure(&atlas.font);
        let dirt = load_icon(&png(1, 1, &[134, 96, 67, 255])).unwrap();
        let contrast = load_icon(&png(1, 1, &[0, 0, 0, 255])).unwrap();
        let packs = vec![
            pack("programmer_art", Some(dirt.clone())),
            pack("high_contrast", Some(contrast.clone())),
            pack("file/Iconless", None),
        ];
        let screen = PackScreen::new(&m, tr("resourcePack.title"), 480, 320, false, packs, &[]);
        let mut draws = screen.draw(&m, (0, 0), 0, 0);
        let mut patches = Vec::new();
        screen.bind_icons(&mut draws, &atlas, &mut patches);
        let icons: Vec<&str> = draws
            .iter()
            .filter_map(|d| match d {
                Draw::Blit { texture, .. } if texture.contains("pack") => Some(texture.as_str()),
                _ => None,
            })
            .collect();
        // The list shows them sorted by id.
        assert_eq!(
            icons,
            [
                "textures/misc/unknown_pack.png",
                "horizon/pack-icon0",
                "horizon/pack-icon1"
            ]
        );
        assert_eq!(patches.len(), 2);
        for (i, (patch, icon)) in patches.iter().zip([&contrast, &dirt]).enumerate() {
            let rect = atlas.sprites[&format!("horizon/pack-icon{i}")];
            assert_eq!(
                (patch.x, patch.y, patch.width, patch.height),
                (
                    (rect.u0 * atlas.width as f32).round() as u32,
                    (rect.v0 * atlas.height as f32).round() as u32,
                    PACK_ICON_SIZE,
                    PACK_ICON_SIZE
                )
            );
            assert_eq!(&patch.rgba[..], &icon[..]);
        }
    }
}

#[cfg(test)]
mod click_sound_tests {
    use super::*;

    #[test]
    fn a_cards_parts_do_not_overlap_each_other() {
        let atlas =
            crate::hud::HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets"))
                .unwrap();
        let m = Measure(&atlas.font);
        // Both a wide window (two columns) and a narrow one (one column).
        for (w, h) in [(480, 320), (260, 320)] {
            let mut screen =
                PackScreen::new(&m, tr("resourcePack.title"), w, h, false, Vec::new(), &[]);
            screen.browsing_allowed = true;
            let (cx, cy, cw, ch) = screen.card_box(0);
            let (ix, iy) = screen.install_button(0);
            // Install stays inside its card.
            assert!(
                ix >= cx && ix + INSTALL_W <= cx + cw,
                "install escapes the card"
            );
            assert!(
                iy >= cy && iy + BACK_H <= cy + ch,
                "install escapes the card"
            );
            // The name column ends before Install begins, so the two cannot
            // be drawn over one another.
            let text_x = cx + CARD_PAD + ICON + CARD_PAD;
            let text_w = (cx + cw - CARD_PAD - INSTALL_W - CARD_PAD - text_x).max(20);
            assert!(
                text_x + text_w <= ix || text_w == 20,
                "the name column runs under Install"
            );
            // The description starts below the icon rather than across it.
            let description_top = cy + CARD_PAD + ICON + 5;
            assert!(
                description_top >= cy + CARD_PAD + ICON,
                "text over the icon"
            );
            // And it still fits in the card with both its lines.
            assert!(description_top + 18 <= cy + ch, "the description overflows");
        }
    }

    #[test]
    fn the_browsers_search_button_submits_what_was_typed() {
        let atlas =
            crate::hud::HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets"))
                .unwrap();
        let m = Measure(&atlas.font);
        let mut screen = PackScreen::new(
            &m,
            tr("resourcePack.title"),
            480,
            320,
            false,
            Vec::new(),
            &[],
        );
        screen.browsing_allowed = true;
        // The Add button opens the browser.
        let (ax, ay) = screen.add_button();
        screen.click(&m, f64::from(ax) + 2.0, f64::from(ay) + 2.0);
        assert!(screen.browser.is_some(), "the Add button opens the browser");
        // Typing reaches the browser's own box, not the pack filter.
        screen.type_text(&m, "blue");
        assert_eq!(screen.browser_search.value, "blue");
        assert_eq!(screen.browser_search.value, "blue");
        // The Search button sends it to the browser.
        let (sx, sy) = screen.browser_search_button();
        screen.click(&m, f64::from(sx) + 2.0, f64::from(sy) + 2.0);
        assert_eq!(
            screen.browser.as_ref().map(|b| b.query.as_str()),
            Some("blue"),
            "the Search button submits the box's text"
        );
        // The box and the button must not overlap, or one eats the other's
        // clicks.
        let (qx, _) = screen.browser_search_box();
        assert!(sx >= qx + BROWSER_SEARCH_W, "{sx} overlaps the box at {qx}");
    }

    #[test]
    fn only_footer_and_confirmation_buttons_request_a_click_sound() {
        let atlas =
            crate::hud::HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets"))
                .unwrap();
        let m = Measure(&atlas.font);
        let title = tr("resourcePack.title");
        let mut screen = PackScreen::new(&m, title, 480, 320, false, Vec::new(), &[]);
        assert!(!screen.button_at(&m, 0.0, 0.0));
        assert!(!screen.button_at(&m, 240.0, 20.0));
        let buttons = screen.footer();
        for (i, (x, y)) in buttons.into_iter().enumerate() {
            assert!(screen.button_at(&m, x as f64 + 1.0, y as f64 + 1.0));
            assert!(!screen.button_at(&m, (x + 150) as f64, (y + 20) as f64));
            assert_eq!(
                screen.click(&m, x as f64 + 1.0, y as f64 + 1.0),
                if i == 0 {
                    Action::OpenFolder
                } else {
                    Action::Done
                }
            );
        }
        screen.confirm = Some(Confirm {
            id: "incompatible".into(),
            title: Text::literal("Confirm"),
            message: Text::literal("Use this pack?"),
        });
        let buttons = screen
            .confirm_layout(&m, screen.confirm.as_ref().unwrap())
            .2;
        for (x, y) in buttons {
            assert!(screen.button_at(&m, x as f64 + 1.0, y as f64 + 1.0));
        }
        assert!(!screen.button_at(
            &m,
            screen.footer()[0].0 as f64 + 1.0,
            screen.footer()[0].1 as f64 + 1.0
        ));
        let (x, y) = buttons[1];
        assert_eq!(
            screen.click(&m, x as f64 + 1.0, y as f64 + 1.0),
            Action::None
        );
        assert!(!screen.confirming());
    }
}

#[cfg(test)]
mod footer_label_tests {
    use super::*;
    use crate::lang::{self, Language};

    /// The footer drawn with these labels (no global language involved) and
    /// the footer buttons' positions.
    fn footer(
        atlas: &HudAtlas,
        open_folder: &Text,
        done: &Text,
        now_ms: i64,
    ) -> (Vec<Draw>, [(i32, i32); 2]) {
        let m = Measure(&atlas.font);
        let screen = PackScreen::new(&m, Text::literal("Packs"), 480, 320, false, Vec::new(), &[]);
        let mut out = Vec::new();
        screen.draw_footer(&mut out, &m, (0, 0), now_ms, [open_folder, done]);
        (out, screen.footer())
    }
    /// Every label drawn in `[bx + 2, bx + 148] x [by, by + 20]` of its button:
    /// the scissor of a scrolling one is that box, and the text sits between
    /// the scissor's calls.
    fn assert_labels_stay_in_their_buttons(draws: &[Draw], buttons: &[(i32, i32)]) -> usize {
        let mut scissors = 0;
        let mut open = None;
        let mut button = 0;
        for d in draws {
            match d {
                Draw::Sprite { x, y, .. } => {
                    button = buttons.iter().position(|b| *b == (*x, *y)).unwrap();
                }
                Draw::Scissor { x0, y0, x1, y1 } => {
                    let (bx, by) = buttons[button];
                    assert_eq!([*x0, *y0, *x1, *y1], [bx + 2, by, bx + 148, by + 20]);
                    assert!(open.replace(()).is_none());
                    scissors += 1;
                }
                Draw::NoScissor => assert!(open.take().is_some()),
                _ => {}
            }
        }
        assert!(open.is_none());
        scissors
    }

    /// The Resource Packs footer with a label wider than its 150 px button
    /// does not panic and scrolls; the short "Done" keeps its centre.
    #[test]
    fn a_footer_label_wider_than_its_button_scrolls() {
        let atlas =
            crate::hud::HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets"))
                .unwrap();
        let m = Measure(&atlas.font);
        let wide = Text::literal("Otvori papku s paketami resursov, i jos nesto");
        assert!(m.width(&wide) > 146);
        let (draws, buttons) = footer(&atlas, &wide, &Text::literal("Done"), 0);
        assert_eq!(assert_labels_stay_in_their_buttons(&draws, &buttons), 1);
        // The clock moves it.
        let x = |draws: &[Draw]| {
            draws
                .iter()
                .find_map(|d| match d {
                    Draw::Text { x, .. } => Some(*x),
                    _ => None,
                })
                .unwrap()
        };
        let (later, _) = footer(&atlas, &wide, &Text::literal("Done"), 2000);
        assert_ne!(x(&draws), x(&later));
        // Both too wide: both scroll.
        let (draws, buttons) = footer(&atlas, &wide, &wide, 0);
        assert_eq!(assert_labels_stay_in_their_buttons(&draws, &buttons), 2);
    }

    /// The real language files: the Resource Packs footer in each of the 143
    /// languages draws without a panic, and in the ones whose "Open Pack
    /// Folder" is wider than the button (Afrikaans and Macedonian among them,
    /// the crash of #6129) it scrolls. A local `Language` per file: the global
    /// language stays as it was.
    #[test]
    #[ignore = "requires prepared language data in HORIZON_TEST_RESOURCES or .local/horizon-client/26.3"]
    fn the_footer_draws_in_every_language_file() {
        let root = std::env::var_os("HORIZON_TEST_RESOURCES")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../.local/horizon-client/26.3")
            });
        let atlas = crate::hud::HudAtlas::build(&root).unwrap();
        let m = Measure(&atlas.font);
        let before = lang::code();
        let mut codes: Vec<String> = std::fs::read_dir(root.join("assets/minecraft/lang"))
            .unwrap()
            .filter_map(|e| {
                let name = e.ok()?.file_name().into_string().ok()?;
                name.strip_suffix(".json").map(str::to_owned)
            })
            .collect();
        codes.sort();
        assert!(codes.len() >= 143, "{}", codes.len());
        let mut scrolling = Vec::new();
        for code in &codes {
            let language = Language::load(&[&root], code);
            let label = |key| Text::literal(language.get(key).unwrap_or(key));
            let (open_folder, done) = (label("pack.openFolder"), label("gui.done"));
            for now_ms in [0, 700, 1300, 5000] {
                let (draws, buttons) = footer(&atlas, &open_folder, &done, now_ms);
                let n = assert_labels_stay_in_their_buttons(&draws, &buttons);
                assert_eq!(
                    n,
                    [&open_folder, &done]
                        .iter()
                        .filter(|t| m.width(t) > 146)
                        .count(),
                    "{code}"
                );
                if now_ms == 0 && n > 0 {
                    scrolling.push(code.as_str());
                }
            }
        }
        for code in ["af_za", "mk_mk"] {
            assert!(scrolling.contains(&code), "{code} not in {scrolling:?}");
        }
        assert_eq!(lang::code(), before, "the global language was left alone");
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    /// `PackSelectionScreen.init`/`repositionElements`: the title at y 5 and
    /// the drop info 14 below it, in a 33 px header (a 23 px column centred).
    #[test]
    fn header_matches_the_header_and_footer_layout() {
        let [(tx, ty), (dx, dy)] = header_positions(400, 100, 150);
        assert_eq!((ty, dy), (5, 19));
        assert_eq!((tx, dx), (150, 125));
    }

    /// The footer's buttons: 150 px each, 8 px apart, 6 px below the footer's
    /// top (`(int)(0.5 * 13)`).
    #[test]
    fn footer_buttons_sit_six_px_into_the_footer() {
        assert_eq!(footer_positions(400, 240), [(46, 213), (204, 213)]);
        assert_eq!(footer_positions(200, 240)[0].0, 0);
    }

    fn list_with(n: usize, height: i32) -> List {
        let mut l = List::new(false, height);
        l.update_size(LIST_WIDTH, height, 10, LIST_TOP);
        for i in 0..n {
            l.add(Row::Pack(i.to_string()));
        }
        l
    }

    /// `AbstractSelectionList`: rows start at `y + 4 + headerHeight`, 36 apart.
    #[test]
    fn rows_start_under_the_header_and_are_36_apart() {
        let l = list_with(3, 200);
        assert_eq!(l.row_top(0), 33 + 4 + 13);
        assert_eq!(l.row_top(2), 33 + 4 + 13 + 72);
        assert_eq!(l.row_left(), 12);
        assert_eq!(l.content_height(), 3 * 36 + 13 + 4);
        assert!(!l.scrollable());
    }

    /// `getEntryAtPosition`: the 36 px slot counts, header and edges do not.
    #[test]
    fn entry_hit_test_follows_vanilla() {
        let l = list_with(2, 200);
        assert_eq!(l.entry_at(50.0, 40.0), None, "the header");
        assert_eq!(l.entry_at(50.0, 50.0), Some(0));
        assert_eq!(l.entry_at(50.0, 85.0), Some(0), "the gap below row 0");
        assert_eq!(l.entry_at(50.0, 86.0), Some(1));
        assert_eq!(l.entry_at(9.0, 60.0), None);
        assert_eq!(l.entry_at(210.0, 60.0), Some(0), "the right edge counts");
        assert_eq!(l.entry_at(50.0, 33.0 + 4.0 + 13.0 + 72.0), None);
    }

    /// `AbstractScrollArea.scrollerHeight`/`maxScrollAmount`.
    #[test]
    fn scrolling_follows_the_scroll_area() {
        let mut l = list_with(20, 100);
        assert_eq!(l.max_scroll(), 20 * 36 + 17 - 100);
        assert!(l.scrollable());
        assert_eq!(l.scroller_height(), 32);
        l.set_scroll(1e9);
        assert_eq!(l.scroll as i32, l.max_scroll());
        assert_eq!(l.scroller_top(), l.bottom() - 32);
    }
}

#[cfg(test)]
mod keyboard_tests {
    use super::*;
    use winit::keyboard::KeyCode as K;

    fn pack(id: &str, required: bool, compat: Compat) -> PackInfo {
        PackInfo {
            id: id.into(),
            title: Text::literal(id),
            description: Text::literal(""),
            description_style: Style::default(),
            source: Source::BuiltIn,
            compat,
            icon: None,
            required,
            position: if required {
                Position::Bottom
            } else {
                Position::Top
            },
            fixed: false,
        }
    }
    fn entries(screen: &PackScreen, side: usize) -> Vec<String> {
        screen.lists[side]
            .entries
            .iter()
            .map(|e| {
                let Row::Pack(id) = &e.row;
                id.clone()
            })
            .collect()
    }
    fn make(atlas: &HudAtlas, packs: Vec<PackInfo>, selected: &[&str]) -> PackScreen {
        let m = crate::screen_draw::Measure(&atlas.font);
        let selected: Vec<String> = selected.iter().map(|s| (*s).to_owned()).collect();
        PackScreen::new(
            &m,
            tr("resourcePack.title"),
            480,
            320,
            false,
            packs,
            &selected,
        )
    }

    #[test]
    fn space_selects_and_unselects_and_moves_focus_to_the_other_list() {
        let atlas =
            crate::hud::HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets"))
                .unwrap();
        let mut s = make(
            &atlas,
            vec![
                pack("file/A", false, Compat::Compatible),
                pack("file/B", false, Compat::Compatible),
                pack("vanilla", true, Compat::Compatible),
            ],
            &[],
        );
        assert_eq!(entries(&s, 0), ["file/A", "file/B"]);
        assert!(s.key_pressed(K::ArrowDown, false));
        assert_eq!(s.focus, Focus::List(0));
        assert_eq!(s.lists[0].selected, Some(0));
        assert!(s.key_pressed(K::Space, false));
        assert_eq!(entries(&s, 0), ["file/B"]);
        assert_eq!(entries(&s, 1)[0], "file/A");
        assert_eq!(s.focus, Focus::List(1));
        assert_eq!(s.lists[1].selected, Some(0));
        assert!(s.changed);
        s.changed = false;
        assert!(s.key_pressed(K::Enter, false));
        assert_eq!(entries(&s, 0), ["file/A", "file/B"]);
        assert!(!entries(&s, 1).iter().any(|id| id == "file/A"));
        assert_eq!(s.focus, Focus::List(0));
        assert_eq!(s.lists[0].selected, Some(0));
        assert!(s.changed);
    }

    #[test]
    fn shift_arrows_move_the_selected_pack_and_keep_selection_on_it() {
        let atlas =
            crate::hud::HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets"))
                .unwrap();
        let mut s = make(
            &atlas,
            vec![
                pack("file/A", false, Compat::Compatible),
                pack("file/B", false, Compat::Compatible),
                pack("vanilla", true, Compat::Compatible),
            ],
            &["file/A", "file/B"],
        );
        let order = entries(&s, 1);
        assert_eq!(order.len(), 3);
        s.focus = Focus::List(1);
        s.lists[1].focused = true;
        s.lists[1].selected = Some(0);
        let moved = order[0].clone();
        assert!(s.key_pressed(K::ArrowDown, true));
        let after = entries(&s, 1);
        assert_eq!(after[1], moved);
        assert_eq!(s.lists[1].selected, Some(1));
        assert!(s.changed);
        assert!(s.key_pressed(K::ArrowUp, true));
        assert_eq!(entries(&s, 1), order);
        assert_eq!(s.lists[1].selected, Some(0));
    }

    #[test]
    fn an_incompatible_pack_opens_its_confirmation_from_the_keyboard() {
        let atlas =
            crate::hud::HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets"))
                .unwrap();
        let mut s = make(
            &atlas,
            vec![
                pack("file/Bad", false, Compat::TooNew),
                pack("vanilla", true, Compat::Compatible),
            ],
            &[],
        );
        assert!(s.key_pressed(K::ArrowDown, false));
        assert!(s.key_pressed(K::Enter, false));
        assert!(s.confirming());
        assert!(!s.model.selected.iter().any(|p| p.id == "file/Bad"));
        assert_eq!(s.focus, Focus::None);
    }

    #[test]
    fn arrows_and_tab_navigate_lists_and_footer_buttons() {
        let atlas =
            crate::hud::HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets"))
                .unwrap();
        let mut s = make(
            &atlas,
            vec![
                pack("file/A", false, Compat::Compatible),
                pack("file/B", false, Compat::Compatible),
                pack("vanilla", true, Compat::Compatible),
            ],
            &[],
        );
        assert!(s.key_pressed(K::ArrowDown, false));
        assert_eq!(s.lists[0].selected, Some(0));
        assert!(s.key_pressed(K::ArrowDown, false));
        assert_eq!(s.lists[0].selected, Some(1));
        assert!(s.key_pressed(K::ArrowUp, false));
        assert_eq!(s.lists[0].selected, Some(0));
        assert!(s.key_pressed(K::Tab, false));
        assert_eq!(s.focus, Focus::List(1));
        assert!(s.key_pressed(K::Tab, false));
        assert_eq!(s.focus, Focus::Button(0));
        assert!(s.key_pressed(K::Tab, false));
        assert_eq!(s.focus, Focus::Button(1));
        assert!(s.key_pressed(K::Tab, true));
        assert_eq!(s.focus, Focus::Button(0));
    }
}
