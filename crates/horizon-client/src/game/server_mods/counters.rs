//! Carpet's hopper counters (`/counter`) and their `counter` HUD logger: the game's glue to
//! `horizon_server_mods::counters` and the `hopperCounters` rule.
use super::commands::{Line, answer};
use super::text::to_text;
use crate::game::Game;
use horizon_client::text::Text;
use horizon_server_mods::counters as pure;
use horizon_server_mods::messenger::Message;
use std::sync::{LazyLock, Mutex, MutexGuard};

static COUNTERS: LazyLock<Mutex<pure::Counters>> =
    LazyLock::new(|| Mutex::new(pure::Counters::default()));

fn lock() -> MutexGuard<'static, pure::Counters> {
    COUNTERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A world loaded: the counters start fresh.
pub(super) fn init() {
    *lock() = pure::Counters::default();
}

/// The world closed: the counters end fresh, as a new world starts.
pub(super) fn stop() {
    lock().reset_all(true, 0, 0);
}

/// Adds the items hoppers moved into the counter of `color`, at `game_time` and the wall
/// clock `now_millis`.
pub(super) fn add_items(color: usize, items: &[(String, i64)], game_time: i64, now_millis: u128) {
    let mut counters = lock();
    let Some(channel) = counters.channels.get_mut(color) else {
        return;
    };
    for (item, count) in items {
        if *count > 0 && !item.is_empty() {
            channel.add(item, *count, game_time, now_millis);
        }
    }
}

/// The wall clock in milliseconds since the Unix epoch (`System.currentTimeMillis`).
pub(super) fn now_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

/// `/counter <args>` for a source of `permission`: `args` is the text after `counter` (empty
/// or starting with a space). The reply goes to the source only, as Carpet's
/// `Messenger.m(source, ...)`.
pub(super) fn run_command(game: &mut Game, args: &str, _permission: u8) -> bool {
    let game_time = game.world.game_time;
    let now = now_millis();
    let lines: Vec<Line> = {
        let mut counters = lock();
        match pure::parse_request(args) {
            None => vec![Line::Failure(Text::translate(
                "command.unknown.argument",
                &[],
            ))],
            Some(pure::CounterRequest::All) => pure::format_all(&counters, game_time, now, false)
                .iter()
                .map(|m| Line::Quiet(to_text(m)))
                .collect(),
            Some(pure::CounterRequest::AllReset) => {
                counters.reset_all(false, game_time, now);
                vec![Line::Quiet(to_text(&pure::reset_all_message()))]
            }
            Some(pure::CounterRequest::Show { color, realtime }) => {
                pure::format_counter(&counters.get(color), color, game_time, now, realtime, false)
                    .iter()
                    .map(|m| Line::Quiet(to_text(m)))
                    .collect()
            }
            Some(pure::CounterRequest::Reset { color }) => {
                counters.get_mut(color).reset(game_time, now);
                vec![Line::Quiet(to_text(&pure::reset_message(color)))]
            }
        }
    };
    answer(game, lines);
    true
}

/// Completions for the text after `counter`, as typed so far: the byte offset in `args` the
/// suggestions replace, and the candidates.
pub(super) fn complete(args: &str) -> Option<(usize, Vec<String>)> {
    let s = args.strip_prefix(' ')?;
    let base = 1;
    let words: Vec<&str> = s.split(' ').collect();
    let offset = |index: usize| base + words[..index].iter().map(|w| w.len() + 1).sum::<usize>();
    let prefix = |items: &[&str], start: usize, typed: &str| {
        let t = typed.to_lowercase();
        Some((
            start,
            items
                .iter()
                .filter(|i| i.to_lowercase().starts_with(&t))
                .map(|i| (*i).to_owned())
                .collect(),
        ))
    };
    match words.as_slice() {
        [typed] => {
            let mut items: Vec<&str> = pure::COLORS.to_vec();
            items.push("reset");
            prefix(&items, base, typed)
        }
        [color, typed] if pure::color_index(color).is_some() => {
            prefix(&["reset", "realtime"], offset(1), typed)
        }
        _ => None,
    }
}

/// The `counter` HUD logger's lines for its comma-separated colour `option`, at `game_time`
/// and `now_millis`: Carpet's `send_counter_info` (brief, game time).
pub(super) fn hud_messages(option: &str, game_time: i64, now_millis: u128) -> Vec<Message> {
    let counters = lock();
    let mut messages = Vec::new();
    for name in option.split(',') {
        if let Some(color) = pure::color_index(name) {
            messages.extend(pure::format_brief(
                counters.get(color),
                color,
                game_time,
                now_millis,
                false,
            ));
        }
    }
    messages
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suggestions(args: &str) -> (usize, Vec<String>) {
        complete(args).unwrap()
    }

    #[test]
    fn complete_first_word_suggests_colors_and_reset() {
        assert!(complete("").is_none());
        let (start, list) = suggestions(" ");
        assert_eq!(start, 1);
        assert_eq!(list.len(), pure::COLORS.len() + 1);
        assert_eq!(list[0], "white");
        assert_eq!(list[3], "light_blue");
        assert_eq!(list[15], "black");
        assert_eq!(list[16], "reset");
        let (start, list) = suggestions(" wh");
        assert_eq!((start, list), (1, vec!["white".to_owned()]));
        let (start, list) = suggestions(" WH");
        assert_eq!((start, list), (1, vec!["white".to_owned()]));
        let (start, list) = suggestions(" light");
        assert_eq!(start, 1);
        assert_eq!(list, vec!["light_blue".to_owned(), "light_gray".to_owned()]);
        let (start, list) = suggestions(" re");
        assert_eq!(
            (start, list),
            (1, vec!["red".to_owned(), "reset".to_owned()])
        );
        let (start, list) = suggestions(" res");
        assert_eq!((start, list), (1, vec!["reset".to_owned()]));
        let (start, list) = suggestions(" x");
        assert_eq!(start, 1);
        assert!(list.is_empty());
    }

    #[test]
    fn complete_second_word_after_a_color() {
        let (start, list) = suggestions(" white ");
        assert_eq!(start, 7);
        assert_eq!(list, vec!["reset".to_owned(), "realtime".to_owned()]);
        let (start, list) = suggestions(" white re");
        assert_eq!(start, 7);
        assert_eq!(list, vec!["reset".to_owned(), "realtime".to_owned()]);
        let (start, list) = suggestions(" light_blue r");
        assert_eq!(start, 12);
        assert_eq!(list, vec!["reset".to_owned(), "realtime".to_owned()]);
        assert!(complete(" white reset ").is_none());
        assert!(complete(" bogus ").is_none());
        assert!(complete(" reset ").is_none());
        assert!(complete(" white realtime x").is_none());
    }

    #[test]
    fn now_millis_is_a_positive_epoch_time() {
        let a = now_millis();
        let b = now_millis();
        assert!(a > 0);
        assert!(b >= a);
    }
}
