//! Carpet's hopper counters (`carpet.helpers.HopperCounter`) and `/counter`
//! (`carpet.commands.CounterCommand`), ported as pure state and message formatting.
//!
//! Sixteen dye-coloured channels count items added by hoppers between resets, either in game
//! ticks or in real time (50 ms per tick). The chat lines match Carpet 1.4.169's
//! `HopperCounter.format` and `formatAll`; the item id stands in for the localized item name.

use crate::messenger::{Message, c};

/// `DyeColor.values()` order; the index of each channel.
pub const COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// `DyeColor.getTextColor()` as `0xRRGGBB`, in [`COLORS`] order.
pub const COLOR_RGB: [u32; 16] = [
    0xFFFFFF, 0xD87F33, 0xB24CD8, 0x6699D8, 0xE5E533, 0x7FCC19, 0xF27FA5, 0x4C4C4C, 0x999999,
    0x4C7F99, 0x7F3FB2, 0x334CB2, 0x664C33, 0x667F33, 0xB33636, 0x191919,
];

/// The channel of a dye colour name (`DyeColor.getName()`), ignoring case and surrounding
/// whitespace.
pub fn color_index(name: &str) -> Option<usize> {
    let name = name.trim();
    COLORS
        .iter()
        .position(|color| color.eq_ignore_ascii_case(name))
}

/// Carpet's `coloredName`: `#rrggbb name`, a hex colour followed by the dye's name. As a
/// [`c`] field the first word is the style descriptor and the second is the text.
pub fn colored_name(i: usize) -> String {
    format!("#{:06x} {}", COLOR_RGB[i], COLORS[i])
}

/// One hopper counter channel (`HopperCounter`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counter {
    /// Items in first-insertion order (`Object2LongLinkedOpenHashMap`), with their counts.
    pub items: Vec<(String, i64)>,
    /// The game tick counting started, or `None` before the first item.
    pub start_tick: Option<i64>,
    /// The wall-clock time counting started, or `None` before the first item.
    pub start_millis: Option<u128>,
}

impl Counter {
    /// Starts counting on the first `add` after creation or a fresh reset, then adds `count`
    /// to the item's running total (keeping its first-insertion position).
    pub fn add(&mut self, item: &str, count: i64, game_time: i64, now_millis: u128) {
        if self.start_tick.is_none() {
            self.start_tick = Some(game_time);
            self.start_millis = Some(now_millis);
        }
        for (name, total) in &mut self.items {
            if name.as_str() == item {
                *total += count;
                return;
            }
        }
        self.items.push((item.to_owned(), count));
    }

    /// `reset(world)`: clears the items and starts counting again from now.
    pub fn reset(&mut self, game_time: i64, now_millis: u128) {
        self.items.clear();
        self.start_tick = Some(game_time);
        self.start_millis = Some(now_millis);
    }

    /// `reset()`: clears the items and forgets the start (`resetAll(.., fresh = true)`).
    pub fn reset_fresh(&mut self) {
        self.items.clear();
        self.start_tick = None;
        self.start_millis = None;
    }

    /// The sum of every item count.
    pub fn total(&self) -> i64 {
        self.items.iter().map(|(_, count)| *count).sum()
    }

    /// Whether counting has started (an `add` or a non-fresh `reset`).
    pub fn started(&self) -> bool {
        self.start_tick.is_some()
    }

    /// The ticks counted: game ticks since `start_tick`, or wall-clock time since
    /// `start_millis` in 50 ms ticks when `realtime`. At least 1, so rates never divide by
    /// zero; a negative span counts as 1.
    pub fn ticks(&self, realtime: bool, game_time: i64, now_millis: u128) -> u128 {
        let ticks = if realtime {
            now_millis.saturating_sub(self.start_millis.unwrap_or(now_millis)) / 50
        } else {
            let elapsed = game_time.saturating_sub(self.start_tick.unwrap_or(game_time));
            elapsed.max(0) as u128
        };
        ticks.max(1)
    }
}

/// All 16 channels, indexed like [`COLORS`].
#[derive(Clone, Debug)]
pub struct Counters {
    pub channels: [Counter; 16],
}

impl Default for Counters {
    fn default() -> Self {
        Counters {
            channels: std::array::from_fn(|_| Counter::default()),
        }
    }
}

impl Counters {
    /// The counter of channel `i`.
    pub fn get(&self, i: usize) -> &Counter {
        &self.channels[i]
    }

    /// The counter of channel `i`, mutably.
    pub fn get_mut(&mut self, i: usize) -> &mut Counter {
        &mut self.channels[i]
    }

    /// `HopperCounter.resetAll`: every channel cleared; `fresh` forgets the start, otherwise
    /// counting restarts from `game_time` / `now_millis`.
    pub fn reset_all(&mut self, fresh: bool, game_time: i64, now_millis: u128) {
        for counter in &mut self.channels {
            if fresh {
                counter.reset_fresh();
            } else {
                counter.reset(game_time, now_millis);
            }
        }
    }
}

/// `HopperCounter.format(.., brief = true)`: one summary line.
pub fn format_brief(
    counter: &Counter,
    color: usize,
    game_time: i64,
    now_millis: u128,
    realtime: bool,
) -> Vec<Message> {
    if !counter.started() {
        let line = c([
            format!("b{}", colored_name(color)),
            "w : ".to_owned(),
            "gi -, -/h, - min ".to_owned(),
        ]);
        return vec![line];
    }
    let ticks = counter.ticks(realtime, game_time, now_millis);
    let total = counter.total();
    let minutes = ticks as f64 / 1200.0;
    if total == 0 {
        let line = c([
            format!("b{}", colored_name(color)),
            "w : ".to_owned(),
            "wb 0".to_owned(),
            "w , ".to_owned(),
            "wb 0".to_owned(),
            "w /h, ".to_owned(),
            format!("wb {minutes:.1} "),
            "w min".to_owned(),
        ]);
        return vec![line];
    }
    let per_hour = total * 72000 / ticks as i64;
    let line = c([
        format!("b{}", colored_name(color)),
        "w : ".to_owned(),
        format!("wb {total}"),
        "w , ".to_owned(),
        format!("wb {per_hour}"),
        "w /h, ".to_owned(),
        format!("wb {minutes:.1} "),
        "w min".to_owned(),
    ]);
    vec![line]
}

/// `HopperCounter.format(.., brief = false)`: the header plus one line per item, sorted by
/// count descending (ties keep first-insertion order).
pub fn format_full(
    counter: &Counter,
    color: usize,
    game_time: i64,
    now_millis: u128,
    realtime: bool,
) -> Vec<Message> {
    if !counter.started() {
        let line = c([
            colored_name(color),
            "w  hasn't started counting yet".to_owned(),
        ]);
        return vec![line];
    }
    let ticks = counter.ticks(realtime, game_time, now_millis);
    let total = counter.total();
    let minutes = ticks as f64 / 1200.0;
    let suffix = if realtime { " - real time" } else { "" };
    let reset_click = format!("!/counter {} reset", COLORS[color]);
    if total == 0 {
        let line = c([
            "w No items for ".to_owned(),
            colored_name(color),
            format!("w  yet ({minutes:.2} min.{suffix})"),
            "nb  [X]".to_owned(),
            "^g reset".to_owned(),
            reset_click,
        ]);
        return vec![line];
    }
    let header = c([
        "w Items for ".to_owned(),
        colored_name(color),
        "w  (".to_owned(),
        format!("wb {minutes:.2}"),
        format!("w  min{suffix}), "),
        "w total: ".to_owned(),
        format!("wb {total}"),
        "w , (".to_owned(),
        format!("wb {:.1}", total as f64 * 72000.0 / ticks as f64),
        "w /h):".to_owned(),
        "nb [X]".to_owned(),
        "^g reset".to_owned(),
        reset_click,
    ]);
    let mut lines = vec![header];
    let mut items = counter.items.clone();
    items.sort_by(|a, b| b.1.cmp(&a.1));
    for (item, count) in &items {
        let line = c([
            "g - ".to_owned(),
            format!("w {item}"),
            "g : ".to_owned(),
            format!("wb {count}"),
            "g , ".to_owned(),
            format!("wb {:.1}", *count as f64 * 72000.0 / ticks as f64),
            "w /h".to_owned(),
        ]);
        lines.push(line);
    }
    lines
}

/// `HopperCounter.format`: brief when `brief`, the full item list otherwise.
pub fn format_counter(
    counter: &Counter,
    color: usize,
    game_time: i64,
    now_millis: u128,
    realtime: bool,
    brief: bool,
) -> Vec<Message> {
    if brief {
        format_brief(counter, color, game_time, now_millis, realtime)
    } else {
        format_full(counter, color, game_time, now_millis, realtime)
    }
}

/// `HopperCounter.formatAll`: every channel with items, groups separated by a blank line;
/// "No items have been counted yet." when nothing has been counted.
pub fn format_all(
    counters: &Counters,
    game_time: i64,
    now_millis: u128,
    realtime: bool,
) -> Vec<Message> {
    let mut out: Vec<Message> = Vec::new();
    for (color, counter) in counters.channels.iter().enumerate() {
        let lines = format_full(counter, color, game_time, now_millis, realtime);
        if lines.len() > 1 {
            if !out.is_empty() {
                out.push(c([""]));
            }
            out.extend(lines);
        }
    }
    if out.is_empty() {
        out.push(c(["w No items have been counted yet."]));
    }
    out
}

/// `/counter reset`: the chat reply.
pub fn reset_all_message() -> Message {
    c(["w Restarted all counters"])
}

/// `/counter <color> reset`: the chat reply.
pub fn reset_message(color: usize) -> Message {
    c([format!("w Restarted {} counter", COLORS[color])])
}

/// What a `/counter` invocation asks for; `args` is the text after `counter`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CounterRequest {
    /// `/counter`: every channel that has items.
    All,
    /// `/counter reset`: reset every channel (not fresh).
    AllReset,
    /// `/counter <color> [realtime]`: show one channel.
    Show { color: usize, realtime: bool },
    /// `/counter <color> reset`: reset one channel.
    Reset { color: usize },
}

/// Parses the arguments after `counter` using Carpet's command shape. `None` means an
/// unknown colour or wrong arguments; the caller reports the syntax error.
pub fn parse_request(args: &str) -> Option<CounterRequest> {
    let tokens: Vec<&str> = args.split_whitespace().collect();
    match tokens.as_slice() {
        [] => Some(CounterRequest::All),
        ["reset"] => Some(CounterRequest::AllReset),
        [color] => Some(CounterRequest::Show {
            color: color_index(color)?,
            realtime: false,
        }),
        [color, "realtime"] => Some(CounterRequest::Show {
            color: color_index(color)?,
            realtime: true,
        }),
        [color, "reset"] => Some(CounterRequest::Reset {
            color: color_index(color)?,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messenger::{Click, color};

    fn plains(lines: &[Message]) -> Vec<String> {
        lines.iter().map(|m| m.plain()).collect()
    }

    fn show(color: usize, realtime: bool) -> Option<CounterRequest> {
        Some(CounterRequest::Show { color, realtime })
    }

    fn reset(color: usize) -> Option<CounterRequest> {
        Some(CounterRequest::Reset { color })
    }

    #[test]
    fn colors_and_colored_names() {
        assert_eq!(COLORS.len(), 16);
        assert_eq!(COLORS[0], "white");
        assert_eq!(COLORS[3], "light_blue");
        assert_eq!(COLORS[7], "gray");
        assert_eq!(COLORS[8], "light_gray");
        assert_eq!(COLORS[14], "red");
        assert_eq!(COLORS[15], "black");
        assert_eq!(COLOR_RGB[0], 0xFFFFFF);
        assert_eq!(COLOR_RGB[1], 0xD87F33);
        assert_eq!(COLOR_RGB[4], 0xE5E533);
        assert_eq!(COLOR_RGB[8], 0x999999);
        assert_eq!(COLOR_RGB[10], 0x7F3FB2);
        assert_eq!(COLOR_RGB[12], 0x664C33);
        assert_eq!(COLOR_RGB[15], 0x191919);
        assert_eq!(colored_name(0), "#ffffff white");
        assert_eq!(colored_name(3), "#6699d8 light_blue");
        assert_eq!(colored_name(14), "#b33636 red");
        assert_eq!(colored_name(15), "#191919 black");
    }

    #[test]
    fn color_index_matches_dye_names() {
        assert_eq!(color_index("white"), Some(0));
        assert_eq!(color_index("orange"), Some(1));
        assert_eq!(color_index("light_blue"), Some(3));
        assert_eq!(color_index("gray"), Some(7));
        assert_eq!(color_index("light_gray"), Some(8));
        assert_eq!(color_index("red"), Some(14));
        assert_eq!(color_index("black"), Some(15));
        assert_eq!(color_index("  Light_Blue "), Some(3));
        assert_eq!(color_index("RED"), Some(14));
        assert_eq!(color_index(""), None);
        assert_eq!(color_index("notacolor"), None);
        assert_eq!(color_index("blue "), Some(11));
    }

    #[test]
    fn add_accumulates_in_insertion_order() {
        let mut counter = Counter::default();
        assert!(!counter.started());
        assert_eq!(counter.total(), 0);
        counter.add("minecraft:stone", 2, 100, 1_000);
        assert!(counter.started());
        assert_eq!(counter.start_tick, Some(100));
        assert_eq!(counter.start_millis, Some(1_000));
        counter.add("minecraft:dirt", 3, 120, 2_000);
        counter.add("minecraft:stone", 4, 130, 3_000);
        assert_eq!(
            counter.items,
            vec![
                ("minecraft:stone".to_owned(), 6),
                ("minecraft:dirt".to_owned(), 3),
            ]
        );
        assert_eq!(counter.total(), 9);
        // The start stays at the first add.
        assert_eq!(counter.start_tick, Some(100));
        assert_eq!(counter.start_millis, Some(1_000));
    }

    #[test]
    fn reset_and_reset_fresh() {
        let mut counter = Counter::default();
        counter.add("minecraft:stone", 2, 100, 1_000);
        counter.reset(500, 9_000);
        assert!(counter.started());
        assert_eq!(counter.start_tick, Some(500));
        assert_eq!(counter.start_millis, Some(9_000));
        assert!(counter.items.is_empty());
        assert_eq!(counter.total(), 0);
        // A reset counter counts from its reset point.
        counter.add("minecraft:dirt", 5, 600, 10_000);
        assert_eq!(counter.start_tick, Some(500));
        assert_eq!(counter.total(), 5);
        counter.reset_fresh();
        assert!(!counter.started());
        assert_eq!(counter.start_tick, None);
        assert_eq!(counter.start_millis, None);
        assert!(counter.items.is_empty());
        assert_eq!(counter.total(), 0);
    }

    #[test]
    fn ticks_game_time_and_realtime() {
        let mut counter = Counter::default();
        // Never started: zero ticks, clamped to 1.
        assert_eq!(counter.ticks(false, 100, 0), 1);
        assert_eq!(counter.ticks(true, 100, 5_000), 1);
        counter.add("minecraft:stone", 1, 100, 1_000);
        assert_eq!(counter.ticks(false, 100, 1_000), 1);
        assert_eq!(counter.ticks(false, 50, 1_000), 1);
        assert_eq!(counter.ticks(false, 101, 1_000), 1);
        assert_eq!(counter.ticks(false, 820, 1_000), 720);
        assert_eq!(counter.ticks(true, 100, 1_000), 1);
        assert_eq!(counter.ticks(true, 100, 1_049), 1);
        assert_eq!(counter.ticks(true, 100, 1_050), 1);
        assert_eq!(counter.ticks(true, 100, 1_000 + 600 * 50), 600);
        // Wall clock before the start counts as 1.
        assert_eq!(counter.ticks(true, 100, 999), 1);
    }

    #[test]
    fn counters_default_and_reset_all() {
        let mut counters = Counters::default();
        assert_eq!(counters.channels.len(), 16);
        for counter in &counters.channels {
            assert!(!counter.started());
            assert_eq!(counter.total(), 0);
        }
        counters.get_mut(2).add("minecraft:iron_ingot", 10, 50, 100);
        assert!(counters.get(2).started());
        assert_eq!(counters.get(2).total(), 10);
        counters.reset_all(false, 500, 9_000);
        for counter in &counters.channels {
            assert!(counter.started());
            assert_eq!(counter.start_tick, Some(500));
            assert_eq!(counter.start_millis, Some(9_000));
            assert_eq!(counter.total(), 0);
        }
        counters.get_mut(5).add("minecraft:dirt", 2, 600, 10_000);
        assert_eq!(counters.get(5).total(), 2);
        counters.reset_all(true, 700, 11_000);
        for counter in &counters.channels {
            assert!(!counter.started());
            assert_eq!(counter.start_tick, None);
            assert_eq!(counter.start_millis, None);
            assert_eq!(counter.total(), 0);
        }
    }

    #[test]
    fn format_brief_not_started() {
        let lines = format_brief(&Counter::default(), 0, 100, 1_000, false);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].plain(), "white: -, -/h, - min ");
        assert_eq!(lines[0].0.len(), 3);
        let name = &lines[0].0[0];
        assert_eq!(name.text, "white");
        assert!(name.style.bold);
        assert_eq!(name.style.color, Some(color::WHITE));
        let colon = &lines[0].0[1];
        assert_eq!(colon.text, ": ");
        assert_eq!(colon.style.color, Some(color::WHITE));
        let rest = &lines[0].0[2];
        assert_eq!(rest.text, "-, -/h, - min ");
        assert!(rest.style.italic);
        assert_eq!(rest.style.color, Some(color::GRAY));
    }

    #[test]
    fn format_brief_empty_and_items() {
        let mut counter = Counter::default();
        counter.reset(100, 1_000);
        let lines = format_brief(&counter, 3, 100, 1_000, false);
        assert_eq!(lines[0].plain(), "light_blue: 0, 0/h, 0.0 min");
        assert_eq!(lines[0].0[0].style.color, Some(0x6699D8));
        let lines = format_brief(&counter, 3, 700, 0, false);
        assert_eq!(lines[0].plain(), "light_blue: 0, 0/h, 0.5 min");

        let mut counter = Counter::default();
        counter.reset(0, 0);
        counter.add("minecraft:stone", 3, 0, 0);
        counter.add("minecraft:dirt", 1, 0, 0);
        let lines = format_brief(&counter, 14, 600, 0, false);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].plain(), "red: 4, 480/h, 0.5 min");
        assert_eq!(lines[0].0.len(), 8);
        assert_eq!(lines[0].0[0].text, "red");
        assert_eq!(lines[0].0[0].style.color, Some(0xB33636));
        assert!(lines[0].0[0].style.bold);
        assert_eq!(lines[0].0[2].text, "4");
        assert!(lines[0].0[2].style.bold);
        assert_eq!(lines[0].0[4].text, "480");
        assert_eq!(lines[0].0[6].text, "0.5 ");
        assert_eq!(lines[0].0[7].text, "min");
    }

    #[test]
    fn format_brief_integer_rate_and_realtime() {
        // Carpet computes the brief rate in integer arithmetic: 72000 / 7 = 10285.
        let mut counter = Counter::default();
        counter.reset(0, 0);
        counter.add("minecraft:stone", 1, 0, 0);
        let lines = format_brief(&counter, 0, 7, 0, false);
        assert_eq!(lines[0].plain(), "white: 1, 10285/h, 0.0 min");

        // Real time: 30 s = 600 ticks even though the game clock stands still.
        let mut counter = Counter::default();
        counter.reset(0, 0);
        counter.add("minecraft:stone", 3, 0, 0);
        let lines = format_brief(&counter, 0, 0, 600 * 50, true);
        assert_eq!(lines[0].plain(), "white: 3, 360/h, 0.5 min");
        // Without realtime the same counter is one tick old: 3 * 72000 / 1.
        let lines = format_brief(&counter, 0, 0, 600 * 50, false);
        assert_eq!(lines[0].plain(), "white: 3, 216000/h, 0.0 min");
    }

    #[test]
    fn format_full_not_started_and_empty() {
        let lines = format_full(&Counter::default(), 0, 100, 0, false);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].plain(), "white hasn't started counting yet");
        assert_eq!(lines[0].0.len(), 2);
        assert_eq!(lines[0].0[0].text, "white");
        assert_eq!(lines[0].0[0].style.color, Some(0xFFFFFF));
        assert!(!lines[0].0[0].style.bold);
        assert_eq!(lines[0].0[1].text, " hasn't started counting yet");
        assert_eq!(lines[0].0[1].style.color, Some(color::WHITE));

        let mut counter = Counter::default();
        counter.reset(0, 0);
        let lines = format_full(&counter, 0, 600, 0, false);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].plain(), "No items for white yet (0.50 min.) [X]");
        let button = lines[0].0.last().unwrap();
        assert_eq!(button.text, " [X]");
        assert!(button.style.bold);
        assert_eq!(button.style.color, Some(color::DARK_RED));
        assert_eq!(button.hover.as_ref().unwrap().plain(), "reset");
        assert_eq!(
            button.hover.as_ref().unwrap().0[0].style.color,
            Some(color::GRAY)
        );
        assert_eq!(
            button.click,
            Some(Click::Run("/counter white reset".to_owned()))
        );
        assert_eq!(lines[0].0.len(), 4);
        assert_eq!(lines[0].0[0].text, "No items for ");
        assert_eq!(lines[0].0[1].text, "white");
        assert_eq!(lines[0].0[2].text, " yet (0.50 min.)");

        let lines = format_full(&counter, 0, 0, 600 * 50, true);
        assert_eq!(
            lines[0].plain(),
            "No items for white yet (0.50 min. - real time) [X]"
        );
    }

    #[test]
    fn format_full_items_sorted_by_count() {
        let mut counter = Counter::default();
        counter.reset(0, 0);
        counter.add("minecraft:stone", 3, 0, 0);
        counter.add("minecraft:dirt", 1, 0, 0);
        counter.add("minecraft:sand", 2, 0, 0);
        let lines = format_full(&counter, 0, 600, 0, false);
        assert_eq!(
            plains(&lines),
            vec![
                "Items for white (0.50 min), total: 6, (720.0/h):[X]".to_owned(),
                "- minecraft:stone: 3, 360.0/h".to_owned(),
                "- minecraft:sand: 2, 240.0/h".to_owned(),
                "- minecraft:dirt: 1, 120.0/h".to_owned(),
            ]
        );
        let header = &lines[0];
        assert_eq!(header.0.len(), 11);
        assert_eq!(header.0[3].text, "0.50");
        assert!(header.0[3].style.bold);
        assert_eq!(header.0[8].text, "720.0");
        assert_eq!(header.0[10].text, "[X]");
        assert_eq!(header.0[10].hover.as_ref().unwrap().plain(), "reset");
        assert_eq!(
            header.0[10].click,
            Some(Click::Run("/counter white reset".to_owned()))
        );
        let stone = &lines[1];
        assert_eq!(stone.0.len(), 7);
        assert_eq!(stone.0[0].text, "- ");
        assert_eq!(stone.0[0].style.color, Some(color::GRAY));
        assert_eq!(stone.0[1].text, "minecraft:stone");
        assert_eq!(stone.0[2].text, ": ");
        assert_eq!(stone.0[3].text, "3");
        assert!(stone.0[3].style.bold);
        assert_eq!(stone.0[4].text, ", ");
        assert_eq!(stone.0[5].text, "360.0");
        assert_eq!(stone.0[6].text, "/h");
    }

    #[test]
    fn format_full_ties_keep_insertion_order() {
        let mut counter = Counter::default();
        counter.reset(0, 0);
        counter.add("minecraft:dirt", 1, 0, 0);
        counter.add("minecraft:sand", 2, 0, 0);
        counter.add("minecraft:stone", 2, 0, 0);
        let lines = format_full(&counter, 0, 600, 0, false);
        assert_eq!(
            plains(&lines),
            vec![
                "Items for white (0.50 min), total: 5, (600.0/h):[X]".to_owned(),
                "- minecraft:sand: 2, 240.0/h".to_owned(),
                "- minecraft:stone: 2, 240.0/h".to_owned(),
                "- minecraft:dirt: 1, 120.0/h".to_owned(),
            ]
        );
    }

    #[test]
    fn format_full_realtime() {
        let mut counter = Counter::default();
        counter.reset(0, 1_000);
        counter.add("minecraft:stone", 3, 0, 1_000);
        let lines = format_full(&counter, 14, 999, 1_000 + 600 * 50, true);
        assert_eq!(
            plains(&lines),
            vec![
                "Items for red (0.50 min - real time), total: 3, (360.0/h):[X]".to_owned(),
                "- minecraft:stone: 3, 360.0/h".to_owned(),
            ]
        );
        assert_eq!(lines[0].0[1].text, "red");
        assert_eq!(lines[0].0[1].style.color, Some(0xB33636));
        assert_eq!(
            lines[0].0.last().unwrap().click,
            Some(Click::Run("/counter red reset".to_owned()))
        );
    }

    #[test]
    fn format_counter_chooses_brief_or_full() {
        let mut counter = Counter::default();
        counter.reset(0, 0);
        counter.add("minecraft:stone", 3, 0, 0);
        assert_eq!(
            format_counter(&counter, 0, 600, 0, false, true),
            format_brief(&counter, 0, 600, 0, false)
        );
        assert_eq!(
            format_counter(&counter, 0, 600, 0, false, false),
            format_full(&counter, 0, 600, 0, false)
        );
    }

    #[test]
    fn format_all_empty_and_started_empty() {
        let counters = Counters::default();
        let lines = format_all(&counters, 600, 0, false);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].plain(), "No items have been counted yet.");
        assert_eq!(lines[0].0[0].style.color, Some(color::WHITE));

        // A channel that was reset but counted nothing is not listed either.
        let mut counters = Counters::default();
        counters.get_mut(7).reset(0, 0);
        let lines = format_all(&counters, 600, 0, false);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].plain(), "No items have been counted yet.");
    }

    #[test]
    fn format_all_groups_with_blank_separator() {
        let mut counters = Counters::default();
        counters.get_mut(0).reset(0, 0);
        counters.get_mut(0).add("minecraft:stone", 2, 0, 0);
        counters.get_mut(4).reset(0, 0);
        counters.get_mut(4).add("minecraft:gold_ingot", 1, 0, 0);
        counters.get_mut(7).reset(0, 0);
        let lines = format_all(&counters, 600, 0, false);
        assert_eq!(
            plains(&lines),
            vec![
                "Items for white (0.50 min), total: 2, (240.0/h):[X]".to_owned(),
                "- minecraft:stone: 2, 240.0/h".to_owned(),
                String::new(),
                "Items for yellow (0.50 min), total: 1, (120.0/h):[X]".to_owned(),
                "- minecraft:gold_ingot: 1, 120.0/h".to_owned(),
            ]
        );
        assert_eq!(lines.len(), 5);
        let blank = &lines[2];
        assert_eq!(blank.0.len(), 1);
        assert_eq!(blank.0[0].text, "");
        assert_eq!(blank.0[0].style.color, None);
        assert_eq!(lines[3].0[1].text, "yellow");
        assert_eq!(lines[3].0[1].style.color, Some(0xE5E533));
    }

    #[test]
    fn reset_messages() {
        let message = reset_all_message();
        assert_eq!(message.plain(), "Restarted all counters");
        assert_eq!(message.0[0].style.color, Some(color::WHITE));
        assert_eq!(reset_message(0).plain(), "Restarted white counter");
        assert_eq!(reset_message(3).plain(), "Restarted light_blue counter");
        assert_eq!(reset_message(15).plain(), "Restarted black counter");
    }

    #[test]
    fn parse_request_shapes() {
        assert_eq!(parse_request(""), Some(CounterRequest::All));
        assert_eq!(parse_request("   "), Some(CounterRequest::All));
        assert_eq!(parse_request("reset"), Some(CounterRequest::AllReset));
        assert_eq!(parse_request("  reset  "), Some(CounterRequest::AllReset));
        assert_eq!(parse_request("white"), show(0, false));
        assert_eq!(parse_request("light_blue"), show(3, false));
        assert_eq!(parse_request("black"), show(15, false));
        assert_eq!(parse_request("red realtime"), show(14, true));
        assert_eq!(parse_request("  RED   realtime "), show(14, true));
        assert_eq!(parse_request("Lime REALTIME"), None);
        assert_eq!(parse_request("black reset"), reset(15));
        assert_eq!(parse_request(" purple  reset "), reset(10));
        assert_eq!(parse_request("notacolor"), None);
        assert_eq!(parse_request("white reset extra"), None);
        assert_eq!(parse_request("white realtime extra"), None);
        assert_eq!(parse_request("white nonsense"), None);
        assert_eq!(parse_request("reset white"), None);
        assert_eq!(parse_request("reset extra"), None);
        assert_eq!(parse_request("white reset extra bob"), None);
    }
}
