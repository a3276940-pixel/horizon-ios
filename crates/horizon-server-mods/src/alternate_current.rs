//! Alternate Current's config file and `/alternatecurrent` command (AC 1.9.0:
//! `alternate.current.wire.Config.Primary`, `AlternateCurrentCommand`, `UpdateOrder`). The
//! wire algorithm itself is in `horizon-world` (`level/redstone/alternate_current.rs`).
//!
//! `alternate-current.conf` (in the world folder): lines `enabled=<bool>` and
//! `update-order=<id>`; lines starting with `#` are skipped; a line must split on `=` into
//! exactly two parts to count. Defaults are `enabled=true`, `horizontal_first_outward`. The
//! file is written (both lines) when the config was changed, or was missing, at save time.
//!
//! Not ported: the profiler (`resetProfiler` is registered with `requires(false)`, so nobody can
//! run it; the profiler classes only run with a debug flag).

use crate::active::AcUpdateOrder;
use crate::messenger::{Message, c};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub update_order: AcUpdateOrder,
    /// Needs saving (changed since loading, or the file was missing or unreadable).
    pub modified: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            update_order: AcUpdateOrder::HorizontalFirstOutward,
            modified: true,
        }
    }
}

/// `UpdateOrder.byId`: the enum name, case-insensitively.
fn update_order_by_id(id: &str) -> Option<AcUpdateOrder> {
    AcUpdateOrder::from_id(&id.to_ascii_lowercase())
}

impl Config {
    /// `Config.Primary.load`; `None` is a missing file. Returns the lines AC logs (INFO).
    pub fn load(text: Option<&str>) -> (Config, Vec<String>) {
        let mut config = Config::default();
        let mut log = Vec::new();
        let Some(text) = text else {
            return (config, log);
        };
        for line in text.lines() {
            if line.starts_with('#') {
                continue;
            }
            // `line.split("[=]")` drops trailing empty parts.
            let mut parts: Vec<&str> = line.split('=').collect();
            while parts.last().is_some_and(|p| p.is_empty()) {
                parts.pop();
            }
            if parts.len() != 2 {
                continue;
            }
            let (key, value) = (parts[0], parts[1]);
            match key {
                "enabled" => config.enabled = value.eq_ignore_ascii_case("true"),
                "update-order" => match update_order_by_id(value) {
                    Some(order) => config.update_order = order,
                    None => log.push(format!(
                        "skipping bad value '{value}' for option '{key}' in Alternate Current config!"
                    )),
                },
                _ => log.push(format!(
                    "skipping unknown option '{key}' in Alternate Current config"
                )),
            }
        }
        config.modified = false;
        (config, log)
    }

    /// The file's text.
    pub fn text(&self) -> String {
        format!(
            "enabled={}\nupdate-order={}\n",
            self.enabled,
            self.update_order.id()
        )
    }

    /// What the wire code reads: the order when Alternate Current is on.
    pub fn active(&self) -> Option<AcUpdateOrder> {
        self.enabled.then_some(self.update_order)
    }
}

/// What a command did.
#[derive(Debug, PartialEq, Eq)]
pub struct Reply {
    /// The feedback line.
    pub message: Message,
    /// Whether the line also goes to the other operators and the log (`sendSuccess(.., true)`).
    pub broadcast: bool,
}

pub const UPDATE_ORDERS: [&str; 4] = [
    "horizontal_first_outward",
    "horizontal_first_inward",
    "vertical_first_outward",
    "vertical_first_inward",
];

/// `/alternatecurrent` (needs permission level 2; the caller checks): `args` is the text after
/// the command name. `Err` is a failure message (or, for a syntax error, Brigadier's two lines).
pub fn command(config: &mut Config, args: &str) -> Result<Reply, Vec<Message>> {
    let plain = |text: String| c([format!("w {text}")]);
    let reply = |text: String, broadcast: bool| Reply {
        message: plain(text),
        broadcast,
    };
    let syntax = |incorrect: bool| {
        let full = format!("alternatecurrent{args}");
        let chars: Vec<char> = full.chars().collect();
        let cut = chars.len().saturating_sub(10);
        let tail: String = chars[cut..].iter().collect();
        vec![
            c([format!(
                "r {}",
                if incorrect {
                    "Incorrect argument for command"
                } else {
                    "Unknown or incomplete command, see below for error"
                }
            )]),
            c([
                format!("r {}{tail}", if cut > 0 { "..." } else { "" }),
                "ri <--[HERE]".to_owned(),
            ]),
        ]
    };
    let words: Vec<&str> = args.split(' ').skip(1).collect();
    let words = if args.is_empty() { Vec::new() } else { words };
    match words.as_slice() {
        [] => Ok(reply(
            format!(
                "Alternate Current is currently {}",
                if config.enabled {
                    "enabled"
                } else {
                    "disabled"
                }
            ),
            false,
        )),
        [on @ ("on" | "off")] => {
            config.enabled = *on == "on";
            config.modified = true;
            Ok(reply(
                format!(
                    "Alternate Current has been {}!",
                    if config.enabled {
                        "enabled"
                    } else {
                        "disabled"
                    }
                ),
                true,
            ))
        }
        ["updateOrder"] => Ok(reply(
            format!("Update order is currently {}", config.update_order.id()),
            false,
        )),
        ["updateOrder", value]
            if value
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '+')) =>
        {
            match update_order_by_id(value) {
                Some(order) => {
                    config.update_order = order;
                    config.modified = true;
                    Ok(reply(
                        format!("update order has been set to {}!", order.id()),
                        true,
                    ))
                }
                // The mod passes the argument's name, not its value, to the message.
                None => Err(vec![c(["w no such update order: updateOrder"])]),
            }
        }
        _ => Err(syntax(true)),
    }
}

/// Suggestions after `alternatecurrent` (`args`: the text as typed): `(start, suggestions)`.
pub fn complete(args: &str) -> Option<(usize, Vec<String>)> {
    let s = args.strip_prefix(' ')?;
    let words: Vec<&str> = s.split(' ').collect();
    let lower = |w: &str| w.to_lowercase();
    match words.as_slice() {
        [typed] => Some((
            1,
            ["on", "off", "updateOrder"]
                .into_iter()
                .filter(|w| lower(w).starts_with(&lower(typed)))
                .map(str::to_owned)
                .collect(),
        )),
        ["updateOrder", typed] => Some((
            1 + "updateOrder".len() + 1,
            UPDATE_ORDERS
                .into_iter()
                .filter(|w| w.starts_with(&lower(typed)))
                .map(str::to_owned)
                .collect(),
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_conf() {
        let (config, log) = Config::load(Some(
            "enabled=true\nupdate-order=horizontal_first_outward\n",
        ));
        assert!(log.is_empty());
        assert!(!config.modified);
        assert_eq!(config.active(), Some(AcUpdateOrder::HorizontalFirstOutward));
        assert_eq!(
            config.text(),
            "enabled=true\nupdate-order=horizontal_first_outward\n"
        );
    }

    #[test]
    fn missing_file_is_the_defaults_and_needs_saving() {
        let (config, log) = Config::load(None);
        assert!(log.is_empty() && config.modified);
        assert_eq!(config.active(), Some(AcUpdateOrder::HorizontalFirstOutward));
    }

    #[test]
    fn parsing_quirks() {
        let (config, log) = Config::load(Some(
            "# comment\nenabled=FALSE\nupdate-order=Vertical_First_Inward\nbogus=1\nupdate-order=sideways\nenabled\nenabled=true=x\n",
        ));
        assert!(!config.enabled);
        assert_eq!(config.update_order, AcUpdateOrder::VerticalFirstInward);
        assert_eq!(config.active(), None);
        assert_eq!(
            log,
            vec![
                "skipping unknown option 'bogus' in Alternate Current config".to_owned(),
                "skipping bad value 'sideways' for option 'update-order' in Alternate Current config!"
                    .to_owned()
            ]
        );
    }

    #[test]
    fn commands() {
        let mut config = Config {
            modified: false,
            ..Config::default()
        };
        let r = command(&mut config, "").unwrap();
        assert_eq!(r.message.plain(), "Alternate Current is currently enabled");
        assert!(!r.broadcast);
        let r = command(&mut config, " off").unwrap();
        assert_eq!(r.message.plain(), "Alternate Current has been disabled!");
        assert!(r.broadcast && config.modified && !config.enabled);
        let r = command(&mut config, " updateOrder").unwrap();
        assert_eq!(
            r.message.plain(),
            "Update order is currently horizontal_first_outward"
        );
        let r = command(&mut config, " updateOrder vertical_first_outward").unwrap();
        assert_eq!(
            r.message.plain(),
            "update order has been set to vertical_first_outward!"
        );
        let e = command(&mut config, " updateOrder foo").unwrap_err();
        assert_eq!(e[0].plain(), "no such update order: updateOrder");
        let e = command(&mut config, " profiler").unwrap_err();
        assert_eq!(e[0].plain(), "Incorrect argument for command");
        assert!(e[1].plain().starts_with("...") && e[1].plain().ends_with("<--[HERE]"));
    }
}
