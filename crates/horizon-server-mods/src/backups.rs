//! Fastback-style in-engine backups for the bare dedicated server: pure logic for
//! `fastback.conf`, snapshot names, listing, selection, pruning, scheduling, `/backup`
//! parsing and the replies the game sends back.
//!
//! Fastback keeps snapshots as zip files in `<world>/backups/` named
//! `YYYY-MM-DD_HH-MM-SS[-label].zip` (UTC); automatic snapshots carry the label `auto`.
//! A live restore extracts a snapshot into `<world>/backups/restores/<id>/`, takes a manual
//! `pre-restore` safety snapshot, moves the live world's save data aside to
//! `<world>/backups/replaced-<stamp>/`, copies the staged files into place (keeping
//! [`RESTORE_PRESERVED`] entries) and reloads the world. This module has no filesystem or zip
//! code: the glue lists the folder, calls [`parse_entry`] on each file, and asks this module
//! what to name, list, select, validate, prune or say.
//!
//! `fastback.conf` (in the world folder) holds `key=value` lines (or `key value`, like
//! `carpet.conf`) with `#` comments: `enabled` (default `true`), `interval` (default `6h`;
//! `0`, `off` or `never` turns periodic snapshots off) and `keep` (default `12` automatic
//! snapshots kept; `0` prunes every automatic snapshot; manual snapshots are never pruned).
//! Bad values keep the default and add a warning line; unknown keys are ignored with a
//! warning.

use std::cmp::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------------------------
// Config
// ---------------------------------------------------------------------------------------------

/// `fastback.conf`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    /// Seconds between automatic snapshots; `0` turns periodic snapshots off.
    pub interval_secs: u64,
    /// Automatic snapshots kept by pruning. Manual snapshots are never pruned; `0` prunes
    /// every automatic snapshot.
    pub keep: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            interval_secs: 6 * 3600,
            keep: 12,
        }
    }
}

impl Config {
    /// The interval in game ticks (20 per second), saturating on overflow.
    pub fn interval_ticks(&self) -> u64 {
        self.interval_secs.saturating_mul(20)
    }

    /// The canonical `fastback.conf` text (trailing newline), e.g.
    /// `enabled=true\ninterval=6h\nkeep=12\n`.
    pub fn text(&self) -> String {
        let enabled = self.enabled;
        let interval = format_duration(self.interval_secs);
        let keep = self.keep;
        format!("enabled={enabled}\ninterval={interval}\nkeep={keep}\n")
    }
}

/// Reads `fastback.conf`; `None` is a missing file. Bad values keep the default and unknown
/// keys are ignored, each adding a warning line to the returned `Vec`. Recoverable: a later
/// valid line still sets its key.
pub fn load_config(text: Option<&str>) -> (Config, Vec<String>) {
    let mut config = Config::default();
    let mut warnings = Vec::new();
    let Some(text) = text else {
        return (config, warnings);
    };
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = split_setting(line);
        if key.is_empty() {
            warnings.push(format!("Fastback: malformed line '{line}'"));
            continue;
        }
        if !matches!(key, "enabled" | "interval" | "keep") {
            warnings.push(format!("Fastback: unknown setting '{key}'"));
            continue;
        }
        if value.is_empty() {
            warnings.push(format!("Fastback: missing value for setting '{key}'"));
            continue;
        }
        match key {
            "enabled" => {
                if value.eq_ignore_ascii_case("true") {
                    config.enabled = true;
                } else if value.eq_ignore_ascii_case("false") {
                    config.enabled = false;
                } else {
                    warnings.push(format!(
                        "Fastback: invalid value '{value}' for 'enabled' (expected true or false)"
                    ));
                }
            }
            "interval" => match parse_duration(value) {
                Some(secs) => config.interval_secs = secs,
                None => warnings.push(format!("Fastback: invalid interval '{value}'")),
            },
            "keep" => match parse_count(value) {
                Some(keep) => config.keep = keep,
                None => warnings.push(format!(
                    "Fastback: invalid keep value '{value}' (expected a whole number)"
                )),
            },
            _ => {}
        }
    }
    (config, warnings)
}

/// Splits a conf line into `key` and `value`: `key=value` first (spaces around `=` allowed),
/// else `key value` split at the first whitespace.
fn split_setting(line: &str) -> (&str, &str) {
    if let Some((key, value)) = line.split_once('=') {
        return (key.trim(), value.trim());
    }
    match line.find(char::is_whitespace) {
        Some(at) => (line[..at].trim(), line[at..].trim()),
        None => (line.trim(), ""),
    }
}

/// A whole number for `keep`.
fn parse_count(value: &str) -> Option<usize> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse::<usize>().ok()
}

/// Parses a duration into seconds: `30s`, `30m`, `6h`, `1d`, bare seconds, and `0`, `off` or
/// `never` for zero (periodic snapshots off). Units are case-insensitive; anything else is
/// `None`, as is an overflow. One unit per value (`1h30m` is not accepted).
pub fn parse_duration(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if lower == "off" || lower == "never" {
        return Some(0);
    }
    let (digits, multiplier) = match lower.as_bytes().last().copied()? {
        b's' => (&lower[..lower.len() - 1], 1),
        b'm' => (&lower[..lower.len() - 1], 60),
        b'h' => (&lower[..lower.len() - 1], 3600),
        b'd' => (&lower[..lower.len() - 1], 86_400),
        _ => (lower.as_str(), 1),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok()?.checked_mul(multiplier)
}

/// The compact form of a duration for `fastback.conf` and replies: `0`, `45s`, `30m`, `6h`,
/// `2d`. Values that do not divide evenly into days, hours or minutes stay in seconds.
pub fn format_duration(secs: u64) -> String {
    if secs == 0 {
        "0".to_owned()
    } else if secs % 86_400 == 0 {
        let n = secs / 86_400;
        format!("{n}d")
    } else if secs % 3600 == 0 {
        let n = secs / 3600;
        format!("{n}h")
    } else if secs % 60 == 0 {
        let n = secs / 60;
        format!("{n}m")
    } else {
        format!("{secs}s")
    }
}

// ---------------------------------------------------------------------------------------------
// Snapshot names
// ---------------------------------------------------------------------------------------------

/// `YYYY-MM-DD_HH-MM-SS` in UTC, e.g. `2026-12-24_12-30-05`. Times before the Unix epoch
/// give the epoch's stamp (`1970-01-01_00-00-00`).
pub fn stamp(time: SystemTime) -> String {
    let secs = time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let days = (secs / 86_400) as i64;
    let day_secs = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = day_secs / 3600;
    let minute = day_secs / 60 % 60;
    let second = day_secs % 60;
    format!("{year:04}-{month:02}-{day:02}_{hour:02}-{minute:02}-{second:02}")
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 to `(year, month, day)`,
/// proleptic Gregorian, valid for any day count (here always non-negative).
fn civil_from_days(days_since_epoch: i64) -> (i64, i64, i64) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Checks a backup name or label: non-empty, at most 32 characters, and only ASCII letters,
/// digits, `-` and `_`.
pub fn validate_label(label: &str) -> Result<(), String> {
    if label.is_empty()
        || label.len() > 32
        || !label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!(
            "backup names use letters, digits, - and _ only (got {label:?})"
        ));
    }
    Ok(())
}

/// The id for a snapshot taken at `time` (without `.zip`):
///
/// - no label: `<stamp>` (a manual snapshot);
/// - `Some("auto")`: `<stamp>-auto` (an automatic snapshot, see [`is_auto`]);
/// - any other label: `<stamp>-<label>`.
///
/// Every label is checked with [`validate_label`]. If the resulting id is already in `taken`
/// (as `<id>` or `<id>.zip`), `-2`, `-3`, ... is appended until it is unique, so a second
/// automatic snapshot in the same second becomes `<stamp>-auto-2`.
pub fn snapshot_id(
    time: SystemTime,
    label: Option<&str>,
    taken: &[String],
) -> Result<String, String> {
    let stamp = stamp(time);
    let base = match label {
        None => stamp,
        Some(label) => {
            validate_label(label)?;
            format!("{stamp}-{label}")
        }
    };
    let mut id = base.clone();
    let mut suffix: u64 = 2;
    while is_taken(&id, taken) {
        id = format!("{base}-{suffix}");
        suffix = suffix.saturating_add(1);
    }
    Ok(id)
}

fn is_taken(id: &str, taken: &[String]) -> bool {
    taken
        .iter()
        .any(|t| t == id || t.strip_suffix(".zip") == Some(id))
}

/// Whether a snapshot id is automatic: it ends in `-auto`, or in `-auto-<digits>` (the
/// collision suffix added when two automatic snapshots share a second). A label that itself
/// ends in `-<digits>` is indistinguishable from a collision suffix, here and in sorting.
pub fn is_auto(id: &str) -> bool {
    if id.ends_with("-auto") {
        return true;
    }
    match id.rsplit_once("-auto-") {
        Some((_, tail)) => !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}

// ---------------------------------------------------------------------------------------------
// Listing and selection
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupEntry {
    pub id: String,
    pub bytes: u64,
    pub auto: bool,
}

/// Accepts a finished snapshot file `<id>.zip`; rejects `.part` files, other extensions,
/// empty ids and path separators.
pub fn parse_entry(file_name: &str, bytes: u64) -> Option<BackupEntry> {
    let id = file_name.strip_suffix(".zip")?;
    if id.is_empty() || id == "." || id == ".." || id.contains('/') || id.contains('\\') {
        return None;
    }
    Some(BackupEntry {
        id: id.to_owned(),
        bytes,
        auto: is_auto(id),
    })
}

/// Splits an id into its stem and a trailing collision number (`-2`, `-10`, ...; 0 when
/// there is none).
fn split_collision(id: &str) -> (&str, u64) {
    if let Some((stem, tail)) = id.rsplit_once('-')
        && !stem.is_empty()
        && !tail.is_empty()
        && tail.bytes().all(|b| b.is_ascii_digit())
        && let Ok(n) = tail.parse::<u64>()
    {
        return (stem, n);
    }
    (id, 0)
}

/// Orders two snapshot ids oldest to newest. UTC timestamps sort as text; a trailing
/// collision number compares numerically so `-10` is newer than `-2`.
fn older_to_newer(a: &str, b: &str) -> Ordering {
    let (a_stem, a_n) = split_collision(a);
    let (b_stem, b_n) = split_collision(b);
    a_stem.cmp(b_stem).then_with(|| a_n.cmp(&b_n))
}

/// Sorts entries newest first.
pub fn sort_newest_first(entries: &mut [BackupEntry]) {
    entries.sort_by(|a, b| older_to_newer(&b.id, &a.id));
}

fn looks_like_stamp(stamp: &str) -> bool {
    let bytes = stamp.as_bytes();
    if bytes.len() != 19 {
        return false;
    }
    bytes.iter().enumerate().all(|(i, &b)| match i {
        4 | 7 | 13 | 16 => b == b'-',
        10 => b == b'_',
        _ => b.is_ascii_digit(),
    })
}

/// The part of an id after its timestamp and `-` (`auto`, `before-update`, `auto-2`, ...),
/// or `None` for a manual id with no label.
fn label_of(id: &str) -> Option<&str> {
    if id.as_bytes().get(19) != Some(&b'-') {
        return None;
    }
    let (stamp, rest) = id.split_at(19);
    if !looks_like_stamp(stamp) {
        return None;
    }
    let rest = &rest[1..];
    (!rest.is_empty()).then_some(rest)
}

/// Whether `rest` (a label with an optional collision suffix) names `label`.
fn rest_matches_label(rest: &str, label: &str) -> bool {
    if rest == label {
        return true;
    }
    if let Some(tail) = rest.strip_prefix(label)
        && let Some(digits) = tail.strip_prefix('-')
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
    {
        return true;
    }
    false
}

/// Picks the snapshot `query` names. The query is trimmed and an optional `.zip` suffix is
/// stripped; path separators are rejected. Then:
///
/// 1. an exact id match wins (a manual `<stamp>` beats `<stamp>-auto`);
/// 2. a prefix matching exactly one id picks it; matching more than one is an error
///   (`'<query>' matches more than one backup`);
/// 3. otherwise the query is a label (`auto`, `before-update`, ...): the newest snapshot with
///   that label (including its `-2`, `-3`, ... collision copies) is picked;
/// 4. otherwise `No backup matches '<query>'`.
pub fn select<'a>(entries: &'a [BackupEntry], query: &str) -> Result<&'a BackupEntry, String> {
    let q = query.trim();
    let base = q.strip_suffix(".zip").unwrap_or(q);
    if base.contains('/') || base.contains('\\') {
        return Err(format!(
            "backup names cannot contain path separators (got {q:?})"
        ));
    }
    if base.is_empty() {
        return Err(format!("No backup matches '{q}'"));
    }
    if let Some(entry) = entries.iter().find(|e| e.id == base) {
        return Ok(entry);
    }
    let prefix: Vec<&BackupEntry> = entries.iter().filter(|e| e.id.starts_with(base)).collect();
    match prefix.as_slice() {
        [one] => return Ok(one),
        [] => {}
        _ => return Err(format!("'{q}' matches more than one backup")),
    }
    entries
        .iter()
        .filter(|e| label_of(&e.id).is_some_and(|rest| rest_matches_label(rest, base)))
        .max_by(|a, b| older_to_newer(&a.id, &b.id))
        .ok_or_else(|| format!("No backup matches '{q}'"))
}

/// The `/backup list` lines: `No backups yet.`, or `Available snapshots:` followed by one
/// plain id per line, newest first. The input order does not matter.
pub fn format_list(entries: &[BackupEntry]) -> Vec<String> {
    if entries.is_empty() {
        return vec!["No backups yet.".to_owned()];
    }
    let mut sorted: Vec<&BackupEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| older_to_newer(&b.id, &a.id));
    let mut lines = Vec::with_capacity(sorted.len() + 1);
    lines.push("Available snapshots:".to_owned());
    lines.extend(sorted.into_iter().map(|e| e.id.clone()));
    lines
}

// ---------------------------------------------------------------------------------------------
// Pruning
// ---------------------------------------------------------------------------------------------

/// The ids to delete: automatic entries only, oldest first, beyond the newest `keep`
/// automatic snapshots. Manual snapshots are never returned. `keep == 0` returns every
/// automatic snapshot.
pub fn prune_ids(entries: &[BackupEntry], keep: usize) -> Vec<String> {
    let mut autos: Vec<&BackupEntry> = entries.iter().filter(|e| e.auto).collect();
    autos.sort_by(|a, b| older_to_newer(&b.id, &a.id));
    let mut ids: Vec<String> = autos.into_iter().skip(keep).map(|e| e.id.clone()).collect();
    ids.reverse();
    ids
}

// ---------------------------------------------------------------------------------------------
// Schedule
// ---------------------------------------------------------------------------------------------

/// When the next automatic snapshot is due, in elapsed game ticks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    interval_ticks: u64,
    next: Option<u64>,
}

impl Schedule {
    /// Starts the schedule at `now_tick`: the first automatic snapshot is due one interval
    /// later. `interval_ticks == 0` never becomes due.
    pub fn new(now_tick: u64, interval_ticks: u64) -> Self {
        Schedule {
            interval_ticks,
            next: next_at(now_tick, interval_ticks),
        }
    }

    /// Whether an automatic snapshot is due at `now_tick`.
    pub fn due(&self, now_tick: u64) -> bool {
        self.next.is_some_and(|next| now_tick >= next)
    }

    /// Records that a snapshot was made at `now_tick`: the next one is due one interval
    /// later.
    pub fn mark(&mut self, now_tick: u64) {
        self.next = next_at(now_tick, self.interval_ticks);
    }

    /// Applies a new interval (from `fastback.conf`): counting starts again at `now_tick`.
    /// `0` turns the schedule off.
    pub fn set_interval(&mut self, now_tick: u64, interval_ticks: u64) {
        self.interval_ticks = interval_ticks;
        self.mark(now_tick);
    }
}

fn next_at(now_tick: u64, interval_ticks: u64) -> Option<u64> {
    if interval_ticks > 0 {
        Some(now_tick.saturating_add(interval_ticks))
    } else {
        None
    }
}

/// The periodic snapshot schedule of a freshly loaded world: counting starts at tick 0, so
/// the first automatic snapshot is due one interval later (and `interval 0` never fires).
/// A Fastback live restore reload starts a fresh world with this schedule.
pub fn fresh_schedule(config: &Config) -> Schedule {
    Schedule::new(0, config.interval_ticks())
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

/// The `/backup` command with the text after the command name understood.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    List,
    Info,
    Create { label: Option<String> },
    Restore { query: String },
    Delete { query: String },
    Prune,
}

/// The single usage line returned for syntax errors.
pub const USAGE: &str =
    "Usage: /backup <list|local [name]|restore <snapshot>|delete <snapshot>|info|prune|help>";

/// The `/backup help` lines.
pub fn help_lines() -> Vec<String> {
    vec![
        USAGE.to_owned(),
        "  list                 list available snapshots".to_owned(),
        "  local [name]         make a snapshot now (aliases: create, now, full)".to_owned(),
        "  restore <snapshot>   restore a snapshot into the live world (safety snapshot first; players are disconnected and the world reloads)"
            .to_owned(),
        "  delete <snapshot>    delete a snapshot (alias: remove)".to_owned(),
        "  info                 show backup settings and the last snapshot (alias: init)"
            .to_owned(),
        "  prune                delete old automatic snapshots beyond keep".to_owned(),
        "  help                 show this help (alias: ?)".to_owned(),
    ]
}

/// Parses the arguments after `/backup`: empty or whitespace gives [`Command::Help`].
/// Subcommand words are lowercase, as in Minecraft commands; labels and queries keep their
/// case. Syntax errors return the usage line; an invalid label returns the label error.
pub fn parse_command(args: &str) -> Result<Command, Vec<String>> {
    let usage = || vec![USAGE.to_owned()];
    let tokens: Vec<&str> = args.split_whitespace().collect();
    let Some(&word) = tokens.first() else {
        return Ok(Command::Help);
    };
    match word {
        "help" | "?" => {
            if tokens.len() != 1 {
                return Err(usage());
            }
            Ok(Command::Help)
        }
        "list" => {
            if tokens.len() != 1 {
                return Err(usage());
            }
            Ok(Command::List)
        }
        "info" | "init" => {
            if tokens.len() != 1 {
                return Err(usage());
            }
            Ok(Command::Info)
        }
        "prune" => {
            if tokens.len() != 1 {
                return Err(usage());
            }
            Ok(Command::Prune)
        }
        "local" | "create" | "now" | "full" => match tokens.len() {
            1 => Ok(Command::Create { label: None }),
            2 => {
                let label = tokens[1];
                match validate_label(label) {
                    Ok(()) => Ok(Command::Create {
                        label: Some(label.to_owned()),
                    }),
                    Err(e) => Err(vec![e]),
                }
            }
            _ => Err(usage()),
        },
        "restore" => match tokens.len() {
            2 => Ok(Command::Restore {
                query: tokens[1].to_owned(),
            }),
            _ => Err(usage()),
        },
        "delete" | "remove" => match tokens.len() {
            2 => Ok(Command::Delete {
                query: tokens[1].to_owned(),
            }),
            _ => Err(usage()),
        },
        _ => Err(usage()),
    }
}

// ---------------------------------------------------------------------------------------------
// Restore
// ---------------------------------------------------------------------------------------------

/// Label of the manual safety snapshot taken before a live restore swaps the world files.
/// Manual snapshots are never pruned.
pub const PRE_RESTORE_LABEL: &str = "pre-restore";

/// Top-level world folder entries that a live restore does not move/replace.
pub const RESTORE_PRESERVED: &[&str] = &[
    "backups",
    "session.lock",
    "fastback.conf",
    "carpet.conf",
    "alternate-current.conf",
    "config",
];

/// Whether `name` is a top-level world folder entry preserved by a live restore (exact,
/// case-sensitive match against [`RESTORE_PRESERVED`]).
pub fn preserved_on_restore(name: &str) -> bool {
    RESTORE_PRESERVED.contains(&name)
}

/// Name of the folder (under `<world>/backups/`) that receives the live world's save data
/// before a restore copies the staged snapshot in place: `replaced-<UTC stamp>`.
pub fn replaced_dir_name(time: SystemTime) -> String {
    format!("replaced-{}", stamp(time))
}

/// Checks the staged extract's entry names: must include `level.dat` and must not include
/// anything that would escape the world folder (`.` or `..` components, a leading `/`, `\`,
/// NUL, a Windows drive prefix); returns the first problem found. Preserved names such as
/// `fastback.conf` may appear in the archive: the swap skips them instead of failing.
pub fn validate_restore_entries<'a>(
    names: impl IntoIterator<Item = &'a str>,
) -> Result<(), String> {
    let mut has_level_dat = false;
    for name in names {
        if !restore_entry_is_safe(name) {
            return Err(format!("unsafe path in backup: {name:?}"));
        }
        if name.strip_suffix('/').unwrap_or(name) == "level.dat" {
            has_level_dat = true;
        }
    }
    if !has_level_dat {
        return Err("backup has no level.dat".to_owned());
    }
    Ok(())
}

fn restore_entry_is_safe(name: &str) -> bool {
    if name.is_empty() || name.starts_with('/') || name.contains('\\') || name.contains('\0') {
        return false;
    }
    let trimmed = name.strip_suffix('/').unwrap_or(name);
    if trimmed.is_empty() {
        return false;
    }
    trimmed.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && !(part.len() >= 2
                && part.as_bytes()[0].is_ascii_alphabetic()
                && part.as_bytes()[1] == b':')
    })
}

// ---------------------------------------------------------------------------------------------
// Replies
// ---------------------------------------------------------------------------------------------

/// The `/backup info` lines. When backups are disabled the first line says so; then the
/// snapshot count, the automatic schedule (`off` for interval 0) and the last snapshot (or
/// `none`).
pub fn info_lines(config: &Config, entries: &[BackupEntry], last_id: Option<&str>) -> Vec<String> {
    let mut lines = Vec::new();
    if !config.enabled {
        lines.push("Backups are disabled in fastback.conf".to_owned());
    }
    let count = entries.len();
    lines.push(format!("Backups: {count} snapshot(s)"));
    if config.interval_secs == 0 {
        lines.push("Automatic backups: off".to_owned());
    } else {
        let interval = format_duration(config.interval_secs);
        let keep = config.keep;
        lines.push(format!("Automatic backups: every {interval}, keep {keep}"));
    }
    let last = last_id.unwrap_or("none");
    lines.push(format!("Last snapshot: {last}"));
    lines
}

/// The reply after a snapshot was written.
pub fn create_reply(id: &str) -> String {
    format!("Created backup snapshot '{id}'")
}

/// The reply when a live restore starts: a safety snapshot has been taken and the live world
/// will reload.
pub fn restore_reply(id: &str, safety_id: &str) -> String {
    format!("Restoring '{id}' (safety snapshot '{safety_id}'); the world will reload")
}

/// The reply after the live world was replaced by the snapshot; `replaced` is the folder the
/// previous world was moved to.
pub fn restore_done_reply(id: &str, replaced: &str) -> String {
    format!("Restored '{id}'; previous world moved to {replaced}")
}

/// The reply after a snapshot file was deleted.
pub fn delete_reply(id: &str) -> String {
    format!("Deleted backup snapshot '{id}'")
}

/// The reply after pruning: `Nothing to prune`, or how many automatic snapshots were deleted.
pub fn prune_reply(ids: &[String]) -> String {
    if ids.is_empty() {
        "Nothing to prune".to_owned()
    } else {
        let n = ids.len();
        format!("Pruned {n} old automatic backup(s)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn entry(id: &str, bytes: u64) -> BackupEntry {
        BackupEntry {
            id: id.to_owned(),
            bytes,
            auto: is_auto(id),
        }
    }

    fn ids(entries: &[BackupEntry]) -> Vec<&str> {
        entries.iter().map(|e| e.id.as_str()).collect()
    }

    // ---- stamp --------------------------------------------------------------------------

    #[test]
    fn stamp_known_dates_and_leap_years() {
        assert_eq!(stamp(UNIX_EPOCH), "1970-01-01_00-00-00");
        assert_eq!(stamp(at(86_399)), "1970-01-01_23-59-59");
        assert_eq!(stamp(at(86_400)), "1970-01-02_00-00-00");
        // 2000 is a leap year: 2000-02-29 exists.
        assert_eq!(stamp(at(946_684_800)), "2000-01-01_00-00-00");
        assert_eq!(stamp(at(951_782_400)), "2000-02-29_00-00-00");
        // 2024 is a leap year.
        assert_eq!(stamp(at(1_704_067_200)), "2024-01-01_00-00-00");
        assert_eq!(stamp(at(1_709_164_800)), "2024-02-29_00-00-00");
        // 2100 is not a leap year: Feb 28 is followed by Mar 1.
        assert_eq!(stamp(at(4_107_456_000)), "2100-02-28_00-00-00");
        assert_eq!(stamp(at(4_107_542_400)), "2100-03-01_00-00-00");
        // A known afternoon: 2026-12-24T12:30:05Z.
        assert_eq!(stamp(at(1_798_115_405)), "2026-12-24_12-30-05");
    }

    #[test]
    fn stamp_before_epoch_is_clamped_to_zero() {
        assert_eq!(
            stamp(UNIX_EPOCH - Duration::from_secs(1)),
            "1970-01-01_00-00-00"
        );
        assert_eq!(
            stamp(UNIX_EPOCH - Duration::from_secs(86_400 * 365)),
            "1970-01-01_00-00-00"
        );
    }

    // ---- snapshot_id / is_auto / parse_entry --------------------------------------------

    #[test]
    fn snapshot_id_names_manual_auto_and_labelled_snapshots() {
        let time = at(1_798_115_405);
        assert_eq!(
            snapshot_id(time, None, &[]),
            Ok("2026-12-24_12-30-05".to_owned())
        );
        assert_eq!(
            snapshot_id(time, Some("auto"), &[]),
            Ok("2026-12-24_12-30-05-auto".to_owned())
        );
        assert_eq!(
            snapshot_id(time, Some("before-update"), &[]),
            Ok("2026-12-24_12-30-05-before-update".to_owned())
        );
        assert_eq!(
            snapshot_id(time, Some("A_b-9"), &[]),
            Ok("2026-12-24_12-30-05-A_b-9".to_owned())
        );
        let max = "a".repeat(32);
        assert_eq!(
            snapshot_id(time, Some(&max), &[]),
            Ok(format!("2026-12-24_12-30-05-{max}"))
        );
    }

    #[test]
    fn snapshot_id_rejects_bad_labels() {
        let time = at(1_798_115_405);
        for label in ["", "bad name", "a/b", "bad.name", "dots...", "tab\tname"] {
            let expected =
                format!("backup names use letters, digits, - and _ only (got {label:?})");
            assert_eq!(
                snapshot_id(time, Some(label), &[]),
                Err(expected),
                "label {label:?}"
            );
        }
        let long = "a".repeat(33);
        assert_eq!(
            snapshot_id(time, Some(&long), &[]),
            Err(format!(
                "backup names use letters, digits, - and _ only (got {long:?})"
            ))
        );
    }

    #[test]
    fn snapshot_id_collisions_append_numeric_suffixes() {
        let time = at(1_798_115_405);
        let stamp = "2026-12-24_12-30-05";

        let taken = vec![format!("{stamp}.zip")];
        assert_eq!(snapshot_id(time, None, &taken), Ok(format!("{stamp}-2")));

        let taken = vec![
            stamp.to_owned(),
            format!("{stamp}-2.zip"),
            format!("{stamp}-3"),
        ];
        assert_eq!(snapshot_id(time, None, &taken), Ok(format!("{stamp}-4")));

        let taken = vec![format!("{stamp}-auto.zip")];
        assert_eq!(
            snapshot_id(time, Some("auto"), &taken),
            Ok(format!("{stamp}-auto-2"))
        );

        let taken = vec![
            format!("{stamp}-auto"),
            format!("{stamp}-auto-2"),
            format!("{stamp}-auto-3.zip"),
        ];
        assert_eq!(
            snapshot_id(time, Some("auto"), &taken),
            Ok(format!("{stamp}-auto-4"))
        );

        // A label's own collisions stay on that label.
        let taken = vec![format!("{stamp}-before-update")];
        assert_eq!(
            snapshot_id(time, Some("before-update"), &taken),
            Ok(format!("{stamp}-before-update-2"))
        );
        // Another label's ids do not collide.
        let taken = vec![format!("{stamp}-auto"), format!("{stamp}-golden")];
        assert_eq!(snapshot_id(time, None, &taken), Ok(stamp.to_owned()));
    }

    #[test]
    fn auto_detection_covers_plain_and_collision_ids() {
        assert!(is_auto("2026-12-24_12-30-05-auto"));
        assert!(is_auto("2026-12-24_12-30-05-auto-2"));
        assert!(is_auto("2026-12-24_12-30-05-auto-10"));
        assert!(!is_auto("2026-12-24_12-30-05"));
        assert!(!is_auto("2026-12-24_12-30-05-golden"));
        assert!(!is_auto("2026-12-24_12-30-05-auto-"));
        assert!(!is_auto("2026-12-24_12-30-05-auto-x"));
        assert!(!is_auto("2026-12-24_12-30-05-auto-2-3"));
        assert!(!is_auto("auto"));
        assert!(!is_auto("auto-2"));
    }

    #[test]
    fn parse_entry_accepts_only_finished_zip_snapshots() {
        assert_eq!(
            parse_entry("2026-12-24_12-30-05.zip", 1234),
            Some(BackupEntry {
                id: "2026-12-24_12-30-05".to_owned(),
                bytes: 1234,
                auto: false,
            })
        );
        assert_eq!(
            parse_entry("2026-12-24_12-30-05-auto.zip", 99),
            Some(BackupEntry {
                id: "2026-12-24_12-30-05-auto".to_owned(),
                bytes: 99,
                auto: true,
            })
        );
        let collided = parse_entry("2026-12-24_12-30-05-auto-2.zip", 5);
        assert_eq!(collided.as_ref().map(|e| e.auto), Some(true));
        assert_eq!(
            collided.map(|e| e.id),
            Some("2026-12-24_12-30-05-auto-2".to_owned())
        );

        assert_eq!(parse_entry("2026-12-24_12-30-05.zip.part", 5), None);
        assert_eq!(parse_entry("2026-12-24_12-30-05-auto.part", 5), None);
        assert_eq!(parse_entry("notes.txt", 5), None);
        assert_eq!(parse_entry(".zip", 5), None);
        assert_eq!(parse_entry("..zip", 5), None);
        assert_eq!(parse_entry("stamp.ZIP", 5), None);
        assert_eq!(parse_entry("dir/2026-12-24_12-30-05.zip", 5), None);
    }

    // ---- listing / selection / pruning --------------------------------------------------

    #[test]
    fn sort_newest_first_orders_stamps_and_collision_numbers() {
        let mut entries = vec![
            entry("2026-12-24_12-30-05", 10),
            entry("2026-12-24_12-30-05-2", 10),
            entry("2026-12-24_12-30-05-10", 10),
            entry("2026-12-24_12-30-05-3", 10),
            entry("2026-12-24_12-30-05-auto", 10),
            entry("2026-12-24_11-00-00", 10),
            entry("2026-12-23_23-59-59-auto", 10),
        ];
        sort_newest_first(&mut entries);
        assert_eq!(
            ids(&entries),
            [
                "2026-12-24_12-30-05-auto",
                "2026-12-24_12-30-05-10",
                "2026-12-24_12-30-05-3",
                "2026-12-24_12-30-05-2",
                "2026-12-24_12-30-05",
                "2026-12-24_11-00-00",
                "2026-12-23_23-59-59-auto",
            ]
        );
    }

    #[test]
    fn select_prefers_exact_then_unique_prefix() {
        let entries = vec![
            entry("2026-12-24_11-00-00-before-update", 1),
            entry("2026-12-22_09-00-00-auto", 2),
            entry("2026-12-24_12-30-05-auto", 3),
            entry("2026-12-24_12-30-05", 4),
            entry("2026-12-23_08-00-00-before-update", 5),
            entry("2026-12-22_09-00-00-auto-2", 6),
        ];

        // The exact manual id wins even though it is a prefix of the auto one.
        let got = select(&entries, "2026-12-24_12-30-05").unwrap();
        assert_eq!(got.id, "2026-12-24_12-30-05");
        assert_eq!(got.bytes, 4);
        assert!(!got.auto);

        // An optional .zip suffix is stripped.
        let got = select(&entries, " 2026-12-24_12-30-05.zip ").unwrap();
        assert_eq!(got.id, "2026-12-24_12-30-05");

        let got = select(&entries, "2026-12-24_12-30-05-auto").unwrap();
        assert_eq!(got.id, "2026-12-24_12-30-05-auto");
        assert!(got.auto);

        // Unique prefixes.
        let got = select(&entries, "2026-12-24_11").unwrap();
        assert_eq!(got.id, "2026-12-24_11-00-00-before-update");
        let got = select(&entries, "2026-12-22_09-00-00-auto-").unwrap();
        assert_eq!(got.id, "2026-12-22_09-00-00-auto-2");
        let got = select(&entries, "2026-12-23").unwrap();
        assert_eq!(got.id, "2026-12-23_08-00-00-before-update");

        // Ambiguous prefix: error, do not guess.
        assert_eq!(
            select(&entries, "2026-12-24_12"),
            Err("'2026-12-24_12' matches more than one backup".to_owned())
        );
        assert_eq!(
            select(&entries, " 2026-12 "),
            Err("'2026-12' matches more than one backup".to_owned())
        );

        // Nothing matches.
        assert_eq!(
            select(&entries, "nope"),
            Err("No backup matches 'nope'".to_owned())
        );
        assert_eq!(
            select(&entries, "   "),
            Err("No backup matches ''".to_owned())
        );
        assert_eq!(
            select(&entries, ".zip"),
            Err("No backup matches '.zip'".to_owned())
        );

        // Path separators are rejected before any matching.
        assert_eq!(
            select(&entries, "backups/2026-12-24_12-30-05"),
            Err(
                "backup names cannot contain path separators (got \"backups/2026-12-24_12-30-05\")"
                    .to_owned()
            )
        );
    }

    #[test]
    fn select_label_picks_newest_snapshot_with_that_label() {
        let entries = vec![
            entry("2026-12-23_08-00-00-before-update", 1),
            entry("2026-12-24_11-00-00-before-update", 1),
            entry("2026-12-22_09-00-00-auto", 1),
            entry("2026-12-24_12-30-05-auto", 1),
            entry("2026-12-24_12-30-05", 1),
        ];
        let got = select(&entries, "before-update").unwrap();
        assert_eq!(got.id, "2026-12-24_11-00-00-before-update");
        let got = select(&entries, "auto").unwrap();
        assert_eq!(got.id, "2026-12-24_12-30-05-auto");
        let got = select(&entries, "auto.zip").unwrap();
        assert_eq!(got.id, "2026-12-24_12-30-05-auto");

        // Collision copies belong to the same label; the higher suffix is newer.
        let entries = vec![
            entry("2026-12-22_09-00-00-auto-10", 1),
            entry("2026-12-22_09-00-00-auto-2", 1),
            entry("2026-12-22_09-00-00-auto", 1),
        ];
        let got = select(&entries, "auto").unwrap();
        assert_eq!(got.id, "2026-12-22_09-00-00-auto-10");
        let got = select(&entries, "auto-2").unwrap();
        assert_eq!(got.id, "2026-12-22_09-00-00-auto-2");

        // A newer timestamp beats an older collision copy.
        let entries = vec![
            entry("2026-12-22_09-00-00-golden-2", 1),
            entry("2026-12-23_09-00-00-golden", 1),
        ];
        let got = select(&entries, "golden").unwrap();
        assert_eq!(got.id, "2026-12-23_09-00-00-golden");

        assert_eq!(
            select(&entries, "missing"),
            Err("No backup matches 'missing'".to_owned())
        );
    }

    #[test]
    fn format_list_prints_plain_ids_newest_first() {
        assert_eq!(format_list(&[]), vec!["No backups yet.".to_owned()]);

        let entries = vec![
            entry("2026-12-24_12-30-05", 10),
            entry("2026-12-23_08-00-00-before-update", 10),
            entry("2026-12-24_12-30-05-auto", 10),
        ];
        assert_eq!(
            format_list(&entries),
            vec![
                "Available snapshots:".to_owned(),
                "2026-12-24_12-30-05-auto".to_owned(),
                "2026-12-24_12-30-05".to_owned(),
                "2026-12-23_08-00-00-before-update".to_owned(),
            ]
        );
    }

    #[test]
    fn prune_ids_keeps_manual_snapshots_and_newest_autos() {
        let entries = vec![
            entry("2026-12-24_11-00-00-auto", 1),
            entry("2026-12-24_13-00-00", 1),
            entry("2026-12-24_12-30-05-auto-2", 1),
            entry("2026-12-24_13-00-00-golden", 1),
            entry("2026-12-24_12-30-05-auto-10", 1),
            entry("2026-12-23_09-00-00-before-update", 1),
            entry("2026-12-24_12-30-05-auto", 1),
        ];

        // keep = 1 keeps the numerically newest collision copy (-auto-10), not -auto-2.
        assert_eq!(
            prune_ids(&entries, 1),
            [
                "2026-12-24_11-00-00-auto".to_owned(),
                "2026-12-24_12-30-05-auto".to_owned(),
                "2026-12-24_12-30-05-auto-2".to_owned(),
            ]
        );
        assert_eq!(
            prune_ids(&entries, 2),
            [
                "2026-12-24_11-00-00-auto".to_owned(),
                "2026-12-24_12-30-05-auto".to_owned(),
            ]
        );
        assert_eq!(
            prune_ids(&entries, 3),
            ["2026-12-24_11-00-00-auto".to_owned()]
        );
        assert!(prune_ids(&entries, 4).is_empty());
        assert!(prune_ids(&entries, 100).is_empty());

        // keep = 0 prunes every automatic snapshot, oldest first; manual ones survive.
        let all_autos = vec![
            "2026-12-24_11-00-00-auto".to_owned(),
            "2026-12-24_12-30-05-auto".to_owned(),
            "2026-12-24_12-30-05-auto-2".to_owned(),
            "2026-12-24_12-30-05-auto-10".to_owned(),
        ];
        assert_eq!(prune_ids(&entries, 0), all_autos);

        // No autos at all.
        let manual_only = vec![
            entry("2026-12-24_13-00-00", 1),
            entry("2026-12-24_13-00-00-golden", 1),
        ];
        assert!(prune_ids(&manual_only, 0).is_empty());
    }

    // ---- restore ------------------------------------------------------------------------

    #[test]
    fn preserved_on_restore_matches_only_preserved_top_level_entries() {
        for name in [
            "backups",
            "session.lock",
            "fastback.conf",
            "carpet.conf",
            "alternate-current.conf",
            "config",
        ] {
            assert!(preserved_on_restore(name), "preserved {name:?}");
        }
        for name in [
            "level.dat",
            "region",
            "data",
            "DIM-1",
            "DIM1",
            "datapacks",
            "icon.png",
        ] {
            assert!(!preserved_on_restore(name), "not preserved {name:?}");
        }
        // Exact, case-sensitive match only.
        assert!(!preserved_on_restore("Backups"));
        assert!(!preserved_on_restore("SESSION.LOCK"));
        assert!(!preserved_on_restore("backups/"));
        assert!(!preserved_on_restore(""));
    }

    #[test]
    fn replaced_dir_name_uses_the_utc_stamp() {
        assert_eq!(
            replaced_dir_name(at(1_798_115_405)),
            "replaced-2026-12-24_12-30-05"
        );
        assert_eq!(
            replaced_dir_name(UNIX_EPOCH),
            "replaced-1970-01-01_00-00-00"
        );
    }

    #[test]
    fn pre_restore_label_names_a_valid_manual_snapshot() {
        assert_eq!(PRE_RESTORE_LABEL, "pre-restore");
        assert!(validate_label(PRE_RESTORE_LABEL).is_ok());
        let id = snapshot_id(at(1_798_115_405), Some(PRE_RESTORE_LABEL), &[]).unwrap();
        assert_eq!(id, "2026-12-24_12-30-05-pre-restore");
        assert!(!is_auto(&id));
        // Manual, so pruning never removes it.
        assert!(prune_ids(&[entry(&id, 10)], 0).is_empty());
    }

    #[test]
    fn validate_restore_entries_accepts_a_world_archive() {
        assert_eq!(
            validate_restore_entries([
                "level.dat",
                "region/r.0.0.mca",
                "region/",
                "data/",
                "DIM-1/",
                "DIM1/region/r.0.0.mca",
                "datapacks/",
                "fastback.conf",
                "carpet.conf",
                "config/",
                "backups/",
                "session.lock",
                "icon.png",
            ]),
            Ok(())
        );
        // Entry order does not matter.
        assert_eq!(validate_restore_entries(["region/", "level.dat"]), Ok(()));
        assert_eq!(
            validate_restore_entries(std::iter::empty::<&str>()),
            Err("backup has no level.dat".to_owned())
        );
        assert_eq!(
            validate_restore_entries(["region/r.0.0.mca", "level.dat_old"]),
            Err("backup has no level.dat".to_owned())
        );
    }

    #[test]
    fn validate_restore_entries_rejects_unsafe_paths() {
        for bad in [
            "",
            "/level.dat",
            "/etc/passwd",
            "..",
            "../level.dat",
            "region/../level.dat",
            "a/b/../../level.dat",
            ".",
            "./level.dat",
            "region/./r.0.0.mca",
            "region//r.0.0.mca",
            "region//",
            "region\\r.0.0.mca",
            "\\\\server\\share\\level.dat",
            "level.dat\0",
            "region/r.0.0.mca\0",
            "C:level.dat",
            "C:/world/level.dat",
            "region/C:r.0.0.mca",
        ] {
            assert_eq!(
                validate_restore_entries(["level.dat", bad]),
                Err(format!("unsafe path in backup: {bad:?}")),
                "entry {bad:?}"
            );
        }
        // The first problem in iteration order is reported.
        assert_eq!(
            validate_restore_entries(["../first", "bad\\second"]),
            Err("unsafe path in backup: \"../first\"".to_owned())
        );
    }

    // ---- schedule -----------------------------------------------------------------------

    #[test]
    fn schedule_fires_at_interval_and_reschedules_after_mark() {
        let mut s = Schedule::new(0, 20);
        assert!(!s.due(0));
        assert!(!s.due(19));
        assert!(s.due(20));
        assert!(s.due(100));

        s.mark(20);
        assert!(!s.due(39));
        assert!(s.due(40));

        // Marking late counts the next interval from when the snapshot was really made.
        s.mark(47);
        assert!(!s.due(66));
        assert!(s.due(67));
    }

    #[test]
    fn schedule_zero_interval_never_fires_and_set_interval_resets() {
        let mut s = Schedule::new(0, 0);
        assert!(!s.due(0));
        assert!(!s.due(u64::MAX));
        s.mark(50);
        assert!(!s.due(u64::MAX));

        let mut s = Schedule::new(100, 20);
        assert!(!s.due(119));
        assert!(s.due(120));

        // A new interval starts counting again from now_tick.
        s.set_interval(105, 40);
        assert!(!s.due(144));
        assert!(s.due(145));
        s.mark(200);
        assert!(!s.due(239));
        assert!(s.due(240));

        // Setting 0 turns it off, even after mark.
        s.set_interval(300, 0);
        assert!(!s.due(u64::MAX));
        s.mark(400);
        assert!(!s.due(u64::MAX));

        // Setting an interval again turns it back on.
        s.set_interval(500, 1);
        assert!(!s.due(500));
        assert!(s.due(501));
    }

    #[test]
    fn fresh_schedule_counts_a_full_interval_from_zero() {
        // A reloaded world starts with a fresh schedule: the default 6h (432000 ticks at
        // 20 TPS) is due one whole interval after tick 0, never before.
        let mut s = fresh_schedule(&Config::default());
        assert!(!s.due(0));
        assert!(!s.due(431_999));
        assert!(s.due(432_000));
        s.mark(432_000);
        assert!(!s.due(863_999));
        assert!(s.due(864_000));

        // An off interval never becomes due.
        let off = fresh_schedule(&Config {
            interval_secs: 0,
            ..Config::default()
        });
        assert!(!off.due(0));
        assert!(!off.due(u64::MAX));
        let short = fresh_schedule(&Config {
            interval_secs: 30,
            ..Config::default()
        });
        assert!(!short.due(599));
        assert!(short.due(600));
    }

    // ---- config -------------------------------------------------------------------------

    #[test]
    fn config_defaults_and_text() {
        assert_eq!(
            Config::default(),
            Config {
                enabled: true,
                interval_secs: 21_600,
                keep: 12,
            }
        );
        assert_eq!(Config::default().interval_ticks(), 432_000);
        assert_eq!(
            Config {
                interval_secs: 30,
                ..Config::default()
            }
            .interval_ticks(),
            600
        );
        assert_eq!(
            Config {
                interval_secs: 0,
                ..Config::default()
            }
            .interval_ticks(),
            0
        );
        assert_eq!(
            Config {
                interval_secs: u64::MAX,
                ..Config::default()
            }
            .interval_ticks(),
            u64::MAX
        );

        assert_eq!(
            Config::default().text(),
            "enabled=true\ninterval=6h\nkeep=12\n"
        );
        assert_eq!(
            Config {
                enabled: false,
                interval_secs: 172_800,
                keep: 2,
            }
            .text(),
            "enabled=false\ninterval=2d\nkeep=2\n"
        );
        assert_eq!(
            Config {
                enabled: true,
                interval_secs: 0,
                keep: 0,
            }
            .text(),
            "enabled=true\ninterval=0\nkeep=0\n"
        );

        let (config, warnings) = load_config(None);
        assert_eq!(config, Config::default());
        assert!(warnings.is_empty());
    }

    #[test]
    fn config_text_round_trips() {
        for config in [
            Config::default(),
            Config {
                enabled: false,
                interval_secs: 0,
                keep: 0,
            },
            Config {
                enabled: true,
                interval_secs: 1800,
                keep: 3,
            },
            Config {
                enabled: true,
                interval_secs: 45,
                keep: 1,
            },
            Config {
                enabled: false,
                interval_secs: 172_800,
                keep: 7,
            },
        ] {
            let (back, warnings) = load_config(Some(&config.text()));
            assert_eq!(back, config);
            assert!(warnings.is_empty());
        }
    }

    #[test]
    fn config_parses_equals_and_whitespace_separators() {
        let text = "# fastback.conf\n\n  enabled = false \ninterval 30m\nkeep=7\n";
        let (config, warnings) = load_config(Some(text));
        assert_eq!(
            config,
            Config {
                enabled: false,
                interval_secs: 1800,
                keep: 7,
            }
        );
        assert!(warnings.is_empty());

        // The newer key=value form.
        let text = "enabled=true\ninterval=2d\nkeep = 3\n";
        let (config, warnings) = load_config(Some(text));
        assert_eq!(
            config,
            Config {
                enabled: true,
                interval_secs: 172_800,
                keep: 3,
            }
        );
        assert!(warnings.is_empty());

        // A missing enabled stays true; comments-only and empty files give the defaults.
        let (config, warnings) = load_config(Some("interval=1h\n"));
        assert_eq!(
            config,
            Config {
                enabled: true,
                interval_secs: 3600,
                keep: 12,
            }
        );
        assert!(warnings.is_empty());
        for text in ["", "# only a comment\n\n"] {
            let (config, warnings) = load_config(Some(text));
            assert_eq!(config, Config::default());
            assert!(warnings.is_empty());
        }
    }

    #[test]
    fn durations_parse_and_format() {
        assert_eq!(parse_duration("30s"), Some(30));
        assert_eq!(parse_duration("30m"), Some(1800));
        assert_eq!(parse_duration("6h"), Some(21_600));
        assert_eq!(parse_duration("1d"), Some(86_400));
        assert_eq!(parse_duration("2d"), Some(172_800));
        assert_eq!(parse_duration("45"), Some(45));
        assert_eq!(parse_duration("3600"), Some(3600));
        assert_eq!(parse_duration("0"), Some(0));
        assert_eq!(parse_duration("0s"), Some(0));
        assert_eq!(parse_duration("off"), Some(0));
        assert_eq!(parse_duration("never"), Some(0));
        assert_eq!(parse_duration(" OFF "), Some(0));
        assert_eq!(parse_duration("Never"), Some(0));
        assert_eq!(parse_duration(" 6h "), Some(21_600));
        assert_eq!(parse_duration("6H"), Some(21_600));
        assert_eq!(parse_duration("18446744073709551615"), Some(u64::MAX));

        for bad in [
            "",
            "   ",
            "soon",
            "-5",
            "+5",
            "1.5h",
            "h",
            "s",
            "10 m",
            "1h30m",
            "6x",
            "18446744073709551616",
            "9999999999999999999d",
        ] {
            assert_eq!(parse_duration(bad), None, "duration {bad:?}");
        }

        assert_eq!(format_duration(0), "0");
        assert_eq!(format_duration(45), "45s");
        assert_eq!(format_duration(90), "90s");
        assert_eq!(format_duration(60), "1m");
        assert_eq!(format_duration(1800), "30m");
        assert_eq!(format_duration(3600), "1h");
        assert_eq!(format_duration(21_600), "6h");
        assert_eq!(format_duration(86_400), "1d");
        assert_eq!(format_duration(172_800), "2d");
        assert_eq!(format_duration(90_061), "90061s");

        for secs in [0, 45, 60, 90, 1800, 3600, 21_600, 86_400, 172_800, 90_061] {
            let text = format_duration(secs);
            assert_eq!(parse_duration(&text), Some(secs), "round trip {text:?}");
        }
    }

    #[test]
    fn config_invalid_values_warn_and_keep_defaults() {
        let text = "enabled=maybe\nkeep=-1\nkeep=+5\nkeep=abc\ninterval=soon\nbogus=1\ntimeout=5\n";
        let (config, warnings) = load_config(Some(text));
        assert_eq!(config, Config::default());
        assert_eq!(
            warnings,
            [
                "Fastback: invalid value 'maybe' for 'enabled' (expected true or false)".to_owned(),
                "Fastback: invalid keep value '-1' (expected a whole number)".to_owned(),
                "Fastback: invalid keep value '+5' (expected a whole number)".to_owned(),
                "Fastback: invalid keep value 'abc' (expected a whole number)".to_owned(),
                "Fastback: invalid interval 'soon'".to_owned(),
                "Fastback: unknown setting 'bogus'".to_owned(),
                "Fastback: unknown setting 'timeout'".to_owned(),
            ]
        );
    }

    #[test]
    fn config_errors_are_recoverable_by_later_lines() {
        let text = "keep=nope\nkeep=3\nenabled=what\nenabled=false\ninterval=huh\ninterval=2d\n";
        let (config, warnings) = load_config(Some(text));
        assert_eq!(
            config,
            Config {
                enabled: false,
                interval_secs: 172_800,
                keep: 3,
            }
        );
        assert_eq!(
            warnings,
            [
                "Fastback: invalid keep value 'nope' (expected a whole number)".to_owned(),
                "Fastback: invalid value 'what' for 'enabled' (expected true or false)".to_owned(),
                "Fastback: invalid interval 'huh'".to_owned(),
            ]
        );

        // keep = 0 is valid and means "prune all automatic snapshots".
        let (config, warnings) = load_config(Some("keep=0\n"));
        assert_eq!(config.keep, 0);
        assert!(warnings.is_empty());
    }

    #[test]
    fn config_accepts_off_intervals_and_warns_on_missing_values() {
        for text in [
            "interval=0",
            "interval=off",
            "interval=never",
            "interval=0s",
            "interval = OFF",
        ] {
            let (config, warnings) = load_config(Some(text));
            assert_eq!(config.interval_secs, 0, "text {text:?}");
            assert!(warnings.is_empty(), "text {text:?}");
        }

        let (config, warnings) = load_config(Some("enabled\ninterval=\nkeep\nbogus\n=oops\n"));
        assert_eq!(config, Config::default());
        assert_eq!(
            warnings,
            [
                "Fastback: missing value for setting 'enabled'".to_owned(),
                "Fastback: missing value for setting 'interval'".to_owned(),
                "Fastback: missing value for setting 'keep'".to_owned(),
                "Fastback: unknown setting 'bogus'".to_owned(),
                "Fastback: malformed line '=oops'".to_owned(),
            ]
        );
    }

    // ---- commands -----------------------------------------------------------------------

    #[test]
    fn parse_command_basic_subcommands_and_aliases() {
        assert_eq!(parse_command(""), Ok(Command::Help));
        assert_eq!(parse_command("   "), Ok(Command::Help));
        assert_eq!(parse_command(" help"), Ok(Command::Help));
        assert_eq!(parse_command(" ?"), Ok(Command::Help));
        assert_eq!(parse_command("list"), Ok(Command::List));
        assert_eq!(parse_command(" list  "), Ok(Command::List));
        assert_eq!(parse_command("\tlist\n"), Ok(Command::List));
        assert_eq!(parse_command(" info"), Ok(Command::Info));
        assert_eq!(parse_command(" init"), Ok(Command::Info));
        assert_eq!(parse_command(" prune"), Ok(Command::Prune));
    }

    #[test]
    fn parse_command_create_forms_and_labels() {
        for word in ["local", "create", "now", "full"] {
            assert_eq!(
                parse_command(&format!(" {word}")),
                Ok(Command::Create { label: None }),
                "word {word}"
            );
        }
        assert_eq!(
            parse_command(" local before-update"),
            Ok(Command::Create {
                label: Some("before-update".to_owned()),
            })
        );
        assert_eq!(
            parse_command(" create auto"),
            Ok(Command::Create {
                label: Some("auto".to_owned()),
            })
        );
        assert_eq!(
            parse_command(" now golden_1"),
            Ok(Command::Create {
                label: Some("golden_1".to_owned()),
            })
        );
        assert_eq!(
            parse_command(" full   mylabel "),
            Ok(Command::Create {
                label: Some("mylabel".to_owned()),
            })
        );

        let max = "a".repeat(32);
        assert_eq!(
            parse_command(&format!(" local {max}")),
            Ok(Command::Create { label: Some(max) })
        );

        let usage = vec![USAGE.to_owned()];
        assert_eq!(parse_command(" local a b"), Err(usage.clone()));
        assert_eq!(parse_command(" create a b c"), Err(usage));

        let long = "a".repeat(33);
        for bad in ["bad.name", "a/b", "bad!name", long.as_str()] {
            let message = format!("backup names use letters, digits, - and _ only (got {bad:?})");
            assert_eq!(
                parse_command(&format!(" local {bad}")),
                Err(vec![message]),
                "label {bad:?}"
            );
        }
        // Whitespace makes a second argument: a syntax error, not a label error.
        assert_eq!(
            parse_command(" local bad label"),
            Err(vec![USAGE.to_owned()])
        );
    }

    #[test]
    fn parse_command_restore_delete_and_errors() {
        assert_eq!(
            parse_command(" restore 2026-12-24_12-30-05"),
            Ok(Command::Restore {
                query: "2026-12-24_12-30-05".to_owned(),
            })
        );
        assert_eq!(
            parse_command(" restore auto"),
            Ok(Command::Restore {
                query: "auto".to_owned(),
            })
        );
        assert_eq!(
            parse_command(" delete golden"),
            Ok(Command::Delete {
                query: "golden".to_owned(),
            })
        );
        assert_eq!(
            parse_command(" remove auto.zip"),
            Ok(Command::Delete {
                query: "auto.zip".to_owned(),
            })
        );

        let usage = vec![USAGE.to_owned()];
        for bad in [
            " restore",
            " restore a b",
            " delete",
            " delete a b",
            " remove",
            " remove a b",
            " list extra",
            " info extra",
            " init extra",
            " prune extra",
            " help extra",
            " ? extra",
            " bogus",
            " LIST",
            " Restore auto",
        ] {
            assert_eq!(parse_command(bad), Err(usage.clone()), "args {bad:?}");
        }
    }

    #[test]
    fn help_lines_start_with_usage_and_name_the_aliases() {
        let lines = help_lines();
        assert_eq!(lines[0], USAGE);
        assert_eq!(
            USAGE,
            "Usage: /backup <list|local [name]|restore <snapshot>|delete <snapshot>|info|prune|help>"
        );
        assert_eq!(lines.len(), 8);
        assert!(lines[2].contains("create, now, full"));
        assert_eq!(
            lines[3],
            "  restore <snapshot>   restore a snapshot into the live world (safety snapshot first; players are disconnected and the world reloads)"
        );
        assert!(lines[4].contains("remove"));
        assert!(lines[5].contains("init"));
        assert!(lines[7].contains('?'));
    }

    // ---- replies ------------------------------------------------------------------------

    #[test]
    fn info_lines_report_settings_and_last_snapshot() {
        let entries = vec![
            entry("2026-12-24_12-30-05-auto", 10),
            entry("2026-12-24_12-30-05", 10),
            entry("2026-12-23_08-00-00-before-update", 10),
        ];
        let config = Config::default();
        assert_eq!(
            info_lines(&config, &entries, Some("2026-12-24_12-30-05-auto")),
            [
                "Backups: 3 snapshot(s)",
                "Automatic backups: every 6h, keep 12",
                "Last snapshot: 2026-12-24_12-30-05-auto",
            ]
        );
        assert_eq!(
            info_lines(&config, &[], None),
            [
                "Backups: 0 snapshot(s)",
                "Automatic backups: every 6h, keep 12",
                "Last snapshot: none",
            ]
        );

        let off = Config {
            interval_secs: 0,
            ..Config::default()
        };
        assert_eq!(
            info_lines(&off, &[], None),
            [
                "Backups: 0 snapshot(s)",
                "Automatic backups: off",
                "Last snapshot: none",
            ]
        );

        let custom = Config {
            interval_secs: 1800,
            keep: 3,
            ..Config::default()
        };
        assert_eq!(
            info_lines(&custom, &entries, None),
            [
                "Backups: 3 snapshot(s)",
                "Automatic backups: every 30m, keep 3",
                "Last snapshot: none",
            ]
        );

        let keep_none = Config {
            interval_secs: 45,
            keep: 0,
            ..Config::default()
        };
        assert_eq!(
            info_lines(&keep_none, &[], None),
            [
                "Backups: 0 snapshot(s)",
                "Automatic backups: every 45s, keep 0",
                "Last snapshot: none",
            ]
        );

        let disabled = Config {
            enabled: false,
            ..Config::default()
        };
        assert_eq!(
            info_lines(&disabled, &entries, Some("2026-12-24_12-30-05")),
            [
                "Backups are disabled in fastback.conf",
                "Backups: 3 snapshot(s)",
                "Automatic backups: every 6h, keep 12",
                "Last snapshot: 2026-12-24_12-30-05",
            ]
        );
    }

    #[test]
    fn reply_helpers_use_stable_texts() {
        assert_eq!(
            create_reply("2026-12-24_12-30-05"),
            "Created backup snapshot '2026-12-24_12-30-05'"
        );
        assert_eq!(
            restore_reply(
                "2026-12-24_12-30-05-auto",
                "2026-12-24_12-30-05-pre-restore"
            ),
            "Restoring '2026-12-24_12-30-05-auto' (safety snapshot '2026-12-24_12-30-05-pre-restore'); the world will reload"
        );
        assert_eq!(
            restore_done_reply(
                "2026-12-24_12-30-05-auto",
                "backups/replaced-2026-12-24_12-30-05"
            ),
            "Restored '2026-12-24_12-30-05-auto'; previous world moved to backups/replaced-2026-12-24_12-30-05"
        );
        assert_eq!(
            delete_reply("2026-12-24_12-30-05"),
            "Deleted backup snapshot '2026-12-24_12-30-05'"
        );
        assert_eq!(prune_reply(&[]), "Nothing to prune");
        assert_eq!(
            prune_reply(&["2026-12-23_08-00-00-auto".to_owned()]),
            "Pruned 1 old automatic backup(s)"
        );
        assert_eq!(
            prune_reply(&[
                "2026-12-22_09-00-00-auto".to_owned(),
                "2026-12-23_08-00-00-auto".to_owned(),
                "2026-12-24_12-30-05-auto".to_owned(),
            ]),
            "Pruned 3 old automatic backup(s)"
        );
    }
}
