//! EditGameRulesScreen (1.21.5): the game rules by category, a switch or a
//! number box each, from Create New World's More tab; Done hands the rules
//! back, Cancel drops them. The rules are 1.21.5's (`gamerules::RULES_1215`,
//! their ids and `gamerule.<id>` names), kept as the 26.x rules Horizon runs.
//! (The in-world variant and its discard question are 26.x's and unused.)
use crate::{
    confirm_screen::Confirm,
    font::Font,
    gamerules::{GameRules, Rule1215 as Rule, Value, rules_1215},
    hud::{HudAtlas, HudBatch},
    lang,
    text::{Text, named_color},
    ui::{self, EditBox},
};

/// HeaderAndFooterLayout's 33 pixels, the title centred in the header.
const HEADER: f32 = 33.0;
const FOOTER: f32 = 33.0;
/// RuleList: 24 pixel entries in AbstractSelectionList's 220 pixel rows.
const ROW: f32 = 24.0;
const ROW_WIDTH: f32 = 220.0;
/// EditBox text colours (`hud::rgba` order, ABGR): IntegerRuleEntry's valid
/// (-2039584) and invalid (-65536).
const VALID: u32 = 0xFFE0_E0E0;
const INVALID: u32 = 0xFF00_00FF;

#[derive(Clone, Copy)]
enum Row {
    Category(&'static str),
    Rule(&'static Rule),
}

/// What a click or Escape asks of World Options.
#[derive(Debug, PartialEq)]
pub enum Exit {
    /// Done: the rules that changed.
    Apply(Vec<(&'static str, Value)>),
    /// Cancel, or discarding the changes.
    Discard,
}

pub struct RulesScreen {
    values: GameRules,
    initial: GameRules,
    /// IntegerRuleEntry's boxes, by rule.
    numbers: Vec<(&'static str, EditBox)>,
    /// RuleList's scrolling: the wheel and the held scrollbar.
    scroll: ui::Scroll,
    /// ConfirmScreen "Game Rule Changes" in its place.
    confirm: bool,
    /// InWorldGameRulesScreen rather than WorldCreationGameRulesScreen.
    in_world: bool,
}

/// GameRules.Key.getDescriptionId.
fn name_key(r: &Rule) -> String {
    format!("gamerule.{}", r.name)
}
/// GameRules.Category.getDescriptionId.
fn category_key(category: &str) -> String {
    format!("gamerule.category.{category}")
}
/// GameRules.Category in its order (the list sorts the categories by it).
const CATEGORIES: [&str; 7] = [
    "player", "mobs", "spawning", "drops", "updates", "chat", "misc",
];
/// A rule's default value, as `editGamerule.default` shows it.
fn default_of(r: &Rule) -> Value {
    GameRules::with_features(&[crate::gamerules::MINECART_IMPROVEMENTS.to_owned()])
        .get_1215(r.name)
        .unwrap_or(Value::Bool(false))
}
/// IntegerValue.tryDeserialize: the rule's IntegerArgumentType reads it (digits,
/// '.' and '-' only, nothing after), within the argument's range.
fn parse(r: &Rule, s: &str) -> Option<i32> {
    let number = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_digit() || c == '-' || c == '.');
    number
        .then(|| s.parse::<i32>().ok())
        .flatten()
        .filter(|v| (r.min..=r.max).contains(v))
}
fn lines(font: &Font, t: &Text, width: f32) -> Vec<Text> {
    font.split_lines(t, width)
        .into_iter()
        .map(|(line, _)| line)
        .collect()
}
fn row_left(w: f32) -> f32 {
    (w / 2.0).trunc() - ROW_WIDTH / 2.0
}
/// A rule's switch or box: 44 by 20, 45 from the right of the entry
/// (`getRowLeft() + getRowWidth() - 45`).
fn control_x(w: f32) -> f32 {
    row_left(w) + 2.0 + ROW_WIDTH - 45.0
}
/// The footer's Done and Cancel, 150 wide and 8 apart.
fn footer(w: f32, h: f32) -> [(f32, f32); 2] {
    let x = ((w - 308.0) / 2.0).trunc();
    [(x, h - FOOTER + 6.0), (x + 158.0, h - FOOTER + 6.0)]
}
fn yellow() -> u32 {
    named_color("yellow").unwrap_or(0xFFFF55)
}
/// RuleList.addEntry's `narration`: the rule's description, when it has
/// one, over its default value.
fn narration(r: &Rule) -> String {
    let default = Text::translate(
        "editGamerule.default",
        &[Text::literal(default_of(r).to_string())],
    )
    .plain();
    let description = format!("{}.description", name_key(r));
    if lang::has(&description) {
        format!("{}\n{default}", lang::get(&description))
    } else {
        default
    }
}

/// BooleanRuleEntry's CycleButton (`displayOnlyValue`, its own narration):
/// "<name>: <value> button", the rule's description and default, and the
/// value a click moves to.
fn bool_narration(r: &Rule, value: bool, rect: [f32; 4]) -> crate::widgets::Narratable {
    let tr = crate::screen_narrator::translate;
    let on_off = |on: bool| tr(if on { "options.on" } else { "options.off" }, &[]);
    let full = tr(
        "options.generic_value",
        &[&lang::get(&name_key(r)), &on_off(value)],
    );
    let title = format!("{}\n{}", tr("gui.narrate.button", &[&full]), narration(r));
    crate::widgets::Narratable::new(
        crate::widgets::What::NamedCycle {
            title,
            next: on_off(!value),
            active: true,
        },
        rect,
    )
    .without_tooltip()
}

/// ConfirmScreen "Game Rule Changes".
fn confirm(font: &Font, size: (f32, f32)) -> Confirm {
    let title = Text::translate("editGamerule.inGame.discardChanges.title", &[]);
    let message = Text::translate("editGamerule.inGame.discardChanges.message", &[]);
    Confirm::new(font, size, &title, &message)
}

impl RulesScreen {
    /// InWorldGameRulesScreen over the world's rules.
    pub fn new(rules: &GameRules) -> Self {
        Self::build(rules, true)
    }
    /// WorldCreationGameRulesScreen over the new world's rules.
    pub fn for_creation(rules: &GameRules) -> Self {
        Self::build(rules, false)
    }
    fn build(rules: &GameRules, in_world: bool) -> Self {
        let numbers = Self::rules_of(rules)
            .filter(|r| !r.bool)
            .map(|r| {
                let mut b = EditBox::new(0.0, 0.0, 44.0, 20.0);
                b.focused = false;
                let value = match rules.get_1215(r.name) {
                    Some(Value::Int(v)) => v,
                    _ => 0,
                };
                b.set_value(&value.to_string());
                b.text_color = VALID;
                (r.name, b)
            })
            .collect();
        Self {
            values: rules.clone(),
            initial: rules.clone(),
            numbers,
            scroll: ui::Scroll::default(),
            confirm: false,
            in_world,
        }
    }

    /// The world's 1.21.5 rules (`minecartMaxSpeed` with minecart improvements).
    fn rules_of(rules: &GameRules) -> impl Iterator<Item = &'static Rule> + use<> {
        rules_1215(rules.get_1215("minecartMaxSpeed").is_some())
    }
    fn bool_of(&self, r: &Rule) -> bool {
        matches!(self.values.get_1215(r.name), Some(Value::Bool(true)))
    }
    /// RuleList: the categories in their order, each followed by its rules by id.
    fn rows(&self) -> Vec<Row> {
        let mut out = Vec::new();
        for c in CATEGORIES {
            let mut rules: Vec<&'static Rule> = Self::rules_of(&self.values)
                .filter(|r| r.category == c)
                .collect();
            if rules.is_empty() {
                continue;
            }
            rules.sort_by_key(|r| r.name);
            out.push(Row::Category(c));
            out.extend(rules.into_iter().map(Row::Rule));
        }
        out
    }
    /// Entry `i`'s top: 2 under the list's top, less the scroll.
    fn row_top(&self, i: usize) -> f32 {
        HEADER + 2.0 - self.scroll.amount.trunc() + ROW * i as f32
    }
    /// The list's scrollbar column (AbstractSelectionList: 6 pixels right of
    /// the entries) and the pixels it scrolls.
    /// getScrollbarPosition: getRowRight() + 6 + 2 (the row starts 2 right of its column).
    fn bar(w: f32) -> f32 {
        row_left(w) + 2.0 + ROW_WIDTH + 8.0
    }
    fn content(&self) -> f32 {
        ROW * self.rows().len() as f32 + 4.0
    }
    /// getEntryAtPosition: the row under the pointer, inside the list.
    fn hovered(&self, rows: usize, (x, y): (f32, f32), (w, h): (f32, f32)) -> Option<usize> {
        let left = row_left(w);
        let inside = y >= HEADER && y < h - FOOTER && x >= left && x < left + ROW_WIDTH;
        let i = ((y - self.row_top(0)) / ROW).floor();
        (inside && i >= 0.0 && (i as usize) < rows).then_some(i as usize)
    }
    fn number(&mut self, name: &str) -> Option<&mut EditBox> {
        self.numbers
            .iter_mut()
            .find(|(n, _)| *n == name)
            .map(|(_, b)| b)
    }
    /// An invalid number disables Done (markInvalid).
    fn invalid(&self) -> bool {
        self.numbers.iter().any(|(name, b)| {
            crate::gamerules::rule_1215(name).is_none_or(|r| parse(r, &b.value).is_none())
        })
    }
    /// The rules that changed, by their 1.21.5 ids (`GameRules::set_1215`).
    fn changes(&self) -> Vec<(&'static str, Value)> {
        Self::rules_of(&self.values)
            .filter_map(|r| {
                let value = self.values.get_1215(r.name)?;
                (Some(value) != self.initial.get_1215(r.name)).then_some((r.name, value))
            })
            .collect()
    }
    /// InWorldGameRulesScreen.onClose: pending changes ask first;
    /// WorldCreationGameRulesScreen.onClose discards them.
    fn close(&mut self) -> Option<Exit> {
        if !self.in_world || self.changes().is_empty() {
            Some(Exit::Discard)
        } else {
            self.confirm = true;
            None
        }
    }
    /// Escape: ConfirmScreen answers no; the rules close.
    pub fn escape(&mut self) -> Option<Exit> {
        if self.confirm {
            self.confirm = false;
            None
        } else {
            self.close()
        }
    }
    /// The mouse wheel (AbstractSelectionList: half an entry a step).
    pub fn wheel(&mut self, delta: f32, h: f32) {
        if !self.confirm {
            let content = self.content();
            self.scroll
                .wheel(delta, ROW / 2.0, HEADER, h - FOOTER, content);
        }
    }
    /// A press on the scrollbar holds it (AbstractSelectionList.updateScrolling).
    pub fn press_scrollbar(&mut self, cursor: (f32, f32), (w, h): (f32, f32)) -> bool {
        let content = self.content();
        self.scroll
            .press(cursor, Self::bar(w), HEADER, h - FOOTER, content)
    }
    /// The pointer moved while the scrollbar is held.
    pub fn drag(&mut self, y: f32, h: f32) {
        if self.scroll.held() {
            let content = self.content();
            self.scroll.drag(y, HEADER, h - FOOTER, content);
        }
    }
    /// The button came up: the scrollbar lets go.
    pub fn release(&mut self) {
        self.scroll.release();
    }
    fn focused(&mut self) -> Option<(Option<&'static str>, &mut EditBox)> {
        self.numbers
            .iter_mut()
            .find(|(_, b)| b.focused)
            .map(|(n, b)| (Some(*n), b))
    }
    /// The focused box changed: a number sets its rule when valid
    /// (IntegerRuleEntry's responder).
    fn edited(&mut self, rule: Option<&'static str>) {
        let Some(name) = rule else {
            return;
        };
        let Some(r) = crate::gamerules::rule_1215(name) else {
            return;
        };
        let value = self.number(name).map(|b| parse(r, &b.value));
        if let Some(Some(v)) = value {
            self.values.set_1215(name, Value::Int(v));
        }
        if let Some(b) = self.number(name) {
            b.text_color = if matches!(value, Some(Some(_))) {
                VALID
            } else {
                INVALID
            };
        }
    }
    /// Run an edit on the focused box, then its responder.
    pub fn edit(&mut self, f: impl FnOnce(&mut EditBox)) {
        let Some((rule, b)) = self.focused() else {
            return;
        };
        let before = b.value.clone();
        f(b);
        if b.value != before {
            self.edited(rule);
        }
    }
    pub fn typing(&self) -> bool {
        !self.confirm && self.numbers.iter().any(|(_, b)| b.focused)
    }

    /// A left click; Some when the screen closes.
    pub fn click(
        &mut self,
        atlas: &HudAtlas,
        cursor: (f32, f32),
        size: (f32, f32),
    ) -> Option<Exit> {
        let (w, h) = size;
        let on = |x: f32, y: f32, bw: f32, bh: f32| ui::hovered(cursor, x, y, bw, bh);
        if self.confirm {
            match confirm(&atlas.font, size).answer_at(cursor) {
                Some(true) => return Some(Exit::Discard),
                Some(false) => self.confirm = false,
                None => {}
            }
            return None;
        }
        let [(dx, dy), (cx, cy)] = footer(w, h);
        if on(dx, dy, 150.0, 20.0) && !self.invalid() {
            return Some(Exit::Apply(self.changes()));
        }
        if on(cx, cy, 150.0, 20.0) {
            return self.close();
        }
        // A press on the scrollbar holds it and clicks nothing else.
        if self.press_scrollbar(cursor, size) {
            self.unfocus();
            return None;
        }
        // A click moves the focus to the widget under it.
        let rows = self.rows();
        let i = self.hovered(rows.len(), cursor, size)?;
        let Row::Rule(r) = rows[i] else {
            return None;
        };
        if !on(control_x(w), self.row_top(i) + 2.0, 44.0, 20.0) {
            return None;
        }
        self.unfocus();
        if r.bool {
            let on = self.bool_of(r);
            self.values.set_1215(r.name, Value::Bool(!on));
        } else if let Some(b) = self.number(r.name) {
            b.focused = true;
            b.reset_blink();
            b.click(atlas, cursor.0, false, false);
        }
        None
    }
    fn unfocus(&mut self) {
        for (_, b) in &mut self.numbers {
            b.focused = false;
        }
    }
    /// Whether a click lands on a button (for its sound).
    pub fn clicks_button(&self, atlas: &HudAtlas, cursor: (f32, f32), size: (f32, f32)) -> bool {
        let (w, h) = size;
        let on = |(x, y): (f32, f32)| ui::hovered(cursor, x, y, 150.0, 20.0);
        if self.confirm {
            return confirm(&atlas.font, size).answer_at(cursor).is_some();
        }
        let [done, cancel] = footer(w, h);
        if (on(done) && !self.invalid()) || on(cancel) {
            return true;
        }
        let rows = self.rows();
        self.hovered(rows.len(), cursor, size).is_some_and(|i| {
            matches!(rows[i], Row::Rule(r) if r.bool)
                && ui::hovered(cursor, control_x(w), self.row_top(i) + 2.0, 44.0, 20.0)
        })
    }

    pub fn draw(&mut self, batch: &mut HudBatch, atlas: &HudAtlas, cursor: (f32, f32)) {
        let (w, h) = (batch.width, batch.height);
        ui::menu_background(batch, atlas, 0.0, 0.0, w, h, self.in_world);
        // AbstractGameRulesScreen: its title; InWorldGameRulesScreen's
        // discard question is a ConfirmScreen (title and message).
        crate::widgets::begin_screen(|| {
            let tr = |key: &str| Text::translate(key, &[]).plain();
            if self.confirm {
                crate::widgets::ScreenInfo::new(
                    "game_rules/discard",
                    crate::widgets::join_for_narration(&[
                        &tr("editGamerule.inGame.discardChanges.title"),
                        &tr("editGamerule.inGame.discardChanges.message"),
                    ]),
                )
            } else {
                crate::widgets::ScreenInfo::new("game_rules", tr("editGamerule.title"))
            }
        });
        if self.confirm {
            let labels = [
                Text::translate("gui.yes", &[]),
                Text::translate("gui.no", &[]),
            ];
            confirm(&atlas.font, (w, h)).draw(batch, atlas, cursor, [&labels[0], &labels[1]]);
            return;
        }
        let rows = self.rows();
        let content = ROW * rows.len() as f32 + 4.0;
        self.scroll.clamp(HEADER, h - FOOTER, content);
        // RuleList: the in-world list background, its entries clipped to it,
        // then the separators and scrollbar.
        ui::list_background(batch, atlas, HEADER, h - FOOTER, self.in_world);
        let first = batch.vertices.len();
        let hovered = self.hovered(rows.len(), cursor, (w, h));
        let (left, x) = (row_left(w), control_x(w));
        // RuleList, a ContainerObjectSelectionList: its rows' widgets are
        // narrated with their row's place.
        let list = crate::widgets::key_of(&"game_rules/list");
        crate::widgets::narratable(|| {
            crate::widgets::Narratable::container_list(
                rows.len(),
                hovered,
                [0.0, HEADER, w, h - FOOTER - HEADER],
            )
            .key(list)
        });
        for (i, row) in rows.iter().enumerate() {
            let top = self.row_top(i);
            if top + ROW < HEADER || top > h - FOOTER {
                continue;
            }
            let (cx, cy) = (left + 2.0, top + 2.0);
            match *row {
                Row::Category(c) => {
                    // CategoryRuleEntry: drawCenteredString at the entry's middle, 5 down.
                    let label = Text::translate(&category_key(c), &[])
                        .bold()
                        .with_color(yellow());
                    let lw = atlas.font.width_text(&label);
                    let mid = cx + (ROW_WIDTH / 2.0).trunc();
                    let lx = mid - (lw / 2.0).trunc();
                    batch.text_styled(atlas, &label, lx, cy + 5.0, u32::MAX, true);
                    // CategoryRuleEntry's FocusableTextWidget: its label.
                    crate::widgets::narratable(|| {
                        crate::widgets::Narratable::text(
                            label.plain(),
                            [lx - 4.0, cy, lw + 8.0, 17.0],
                        )
                        .key(crate::widgets::key_of(&("game_rules/category", c)))
                        .child_of(list, i)
                        .without_tooltip()
                    });
                }
                Row::Rule(r) => {
                    let name = lines(&atlas.font, &Text::translate(&name_key(r), &[]), 175.0);
                    match name.as_slice() {
                        [one] => {
                            batch.text_styled(atlas, one, cx, cy + 5.0, u32::MAX, true);
                        }
                        [one, two, ..] => {
                            batch.text_styled(atlas, one, cx, cy, u32::MAX, true);
                            batch.text_styled(atlas, two, cx, cy + 10.0, u32::MAX, true);
                        }
                        [] => {}
                    }
                    let hover = hovered == Some(i) && ui::hovered(cursor, x, cy, 44.0, 20.0);
                    match r.bool {
                        true => {
                            let value = self.bool_of(r);
                            let key = if value { "options.on" } else { "options.off" };
                            let label = Text::translate(key, &[]);
                            ui::button_as(
                                batch,
                                atlas,
                                x,
                                cy,
                                44.0,
                                20.0,
                                &label,
                                true,
                                hover,
                                |rect| {
                                    bool_narration(r, value, rect)
                                        .key(crate::widgets::key_of(&("game_rules", r.name)))
                                        .child_of(list, i)
                                },
                            );
                        }
                        false => {
                            if let Some(b) = self.number(r.name) {
                                b.x = x;
                                b.y = cy;
                                // IntegerRuleEntry's box: the rule's name, its
                                // description and default, a line each.
                                if crate::widgets::narrating() {
                                    b.message =
                                        format!("{}\n{}\n", lang::get(&name_key(r)), narration(r));
                                }
                                b.draw(batch, atlas, None);
                                crate::widgets::last_narratable(|n| {
                                    *n = n
                                        .clone()
                                        .key(crate::widgets::key_of(&("game_rules", r.name)))
                                        .child_of(list, i)
                                        .without_tooltip();
                                });
                            }
                        }
                    }
                }
            }
        }
        batch.clip_since(first, 0.0, HEADER, w, h - FOOTER);
        ui::separators(batch, atlas, HEADER, h - FOOTER, self.in_world);
        ui::scrollbar(
            batch,
            atlas,
            Self::bar(w),
            HEADER,
            h - FOOTER,
            content,
            self.scroll.amount.trunc(),
        );
        // The header: the title centred in its 33 pixels.
        let title = Text::translate("editGamerule.title", &[]);
        let tw = atlas.font.width_text(&title);
        batch.text_styled(
            atlas,
            &title,
            ((w - tw) / 2.0).trunc(),
            12.0,
            u32::MAX,
            true,
        );
        let invalid = self.invalid();
        for ((bx, by), (key, active)) in footer(w, h)
            .into_iter()
            .zip([("gui.done", !invalid), ("gui.cancel", true)])
        {
            let hover = active && ui::hovered(cursor, bx, by, 150.0, 20.0);
            let label = Text::translate(key, &[]);
            let action = if key == "gui.done" {
                crate::widgets::Action::Done
            } else {
                crate::widgets::Action::Cancel
            };
            ui::action_button(
                batch, atlas, action, bx, by, 150.0, 20.0, &label, active, hover,
            );
        }
        // The hovered rule's tooltip: its id, description and default.
        if let Some(Row::Rule(r)) = hovered.map(|i| rows[i]) {
            let mut tip = vec![Text::literal(r.name).with_color(yellow())];
            let description = format!("{}.description", name_key(r));
            if lang::has(&description) {
                tip.extend(lines(
                    &atlas.font,
                    &Text::translate(&description, &[]),
                    150.0,
                ));
            }
            let gray = named_color("gray").unwrap_or(0xAAAAAA);
            tip.push(
                Text::translate(
                    "editGamerule.default",
                    &[Text::literal(default_of(r).to_string())],
                )
                .with_color(gray),
            );
            ui::tooltip(batch, atlas, &tip, cursor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(name: &str) -> &'static Rule {
        crate::gamerules::rule_1215(name).unwrap()
    }

    #[test]
    fn a_switch_narrates_its_name_value_description_and_next_value() {
        use crate::screen_narrator::translate as tr;
        use crate::widgets::What;
        let r = rule("keepInventory");
        let n = bool_narration(r, true, [0.0; 4]);
        let What::NamedCycle {
            title,
            next,
            active,
        } = &n.what
        else {
            panic!("a CycleButton: {:?}", n.what);
        };
        let full = tr(
            "options.generic_value",
            &[&lang::get(&name_key(r)), &tr("options.on", &[])],
        );
        assert_eq!(
            *title,
            format!("{}\n{}", tr("gui.narrate.button", &[&full]), narration(r))
        );
        assert_eq!(*next, tr("options.off", &[]));
        assert!(*active);
        assert_eq!(n.hint.as_deref(), Some(""));
    }

    #[test]
    fn box_colours_are_vanillas() {
        assert_eq!(VALID, crate::hud::rgba(224, 224, 224, 255));
        assert_eq!(INVALID, crate::hud::rgba(255, 0, 0, 255));
    }

    #[test]
    fn numbers_parse_like_brigadier_within_the_argument() {
        // spawnChunkRadius' argument is integer(0, 32); the others take any int.
        let r = rule("spawnChunkRadius");
        assert_eq!(parse(r, "32"), Some(32));
        assert_eq!(parse(r, "33"), None);
        assert_eq!(parse(r, "-1"), None);
        let r = rule("randomTickSpeed");
        assert_eq!(parse(r, "-1"), Some(-1));
        for s in ["", "+3", " 3", "3 ", "3.0", "x"] {
            assert_eq!(parse(r, s), None, "{s:?}");
        }
    }

    #[test]
    fn rows_are_categories_in_order_then_rules_by_id() {
        let s = RulesScreen::for_creation(&GameRules::default());
        let rows = s.rows();
        let categories: Vec<&str> = rows
            .iter()
            .filter_map(|r| match r {
                Row::Category(c) => Some(*c),
                Row::Rule(_) => None,
            })
            .collect();
        assert_eq!(categories, CATEGORIES);
        let Row::Rule(first) = rows[1] else {
            panic!("a rule after the first category");
        };
        // PLAYER's rules sorted by id: disableElytraMovementCheck first.
        assert_eq!(first.name, "disableElytraMovementCheck");
        let rules = rows.iter().filter(|r| matches!(r, Row::Rule(_))).count();
        assert_eq!(rules, 54);
    }

    #[test]
    fn edits_come_back_as_1_21_5_rules() {
        let mut s = RulesScreen::for_creation(&GameRules::default());
        let r = rule("doFireTick");
        s.values.set_1215(r.name, Value::Bool(false));
        assert_eq!(s.changes(), [("doFireTick", Value::Bool(false))]);
        assert_eq!(default_of(rule("randomTickSpeed")), Value::Int(3));
        assert_eq!(default_of(rule("spawnChunkRadius")), Value::Int(2));
    }

    #[test]
    fn controls_sit_where_the_1_21_5_list_puts_them() {
        // getRowLeft() = 427 / 2 - 110 + 2 = 105 (in ints), the switch 45 from its right.
        assert_eq!(control_x(427.0), 280.0);
        assert_eq!(RulesScreen::bar(427.0), 333.0);
    }
}
