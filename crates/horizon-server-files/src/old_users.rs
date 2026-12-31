//! Old pre-1.7 user files (OldUsersConverter): `ops.txt`, `white-list.txt`,
//! `banned-players.txt`, `banned-ips.txt` and a world's `players/` folder
//! converted to the JSON lists, `playerdata/` and `unknownplayers/`, plus the
//! last-resort name lookup for a mob's old string `Owner` tag.
//!
//! Like vanilla, every conversion returns true when there is nothing to
//! convert, leaves the old file alone when the conversion failed, and renames
//! a converted file to `.converted`. Names resolve offline on an offline
//! server; an online server asks the profile service through `find_by_name`.
use crate::{
    java_properties::now_millis,
    profiles::valid_player_name,
    properties::parse_uuid,
    user_cache::UserCache,
    user_lists::{
        BAN_REASON, BanEntry, BanList, Entry, IpBanList, JKey, NameAndId, OpEntry, OpList,
        UserList, WhiteEntry, WhiteList, parse_date,
    },
};
use horizon_protocol::crypto::{offline_uuid, uuid_string};
use horizon_world::java_hash_map::JavaHashMap;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

/// The old list files' names, relative to the server's working directory.
pub const OLD_IPBANLIST: &str = "banned-ips.txt";
pub const OLD_USERBANLIST: &str = "banned-players.txt";
pub const OLD_OPLIST: &str = "ops.txt";
pub const OLD_WHITELIST: &str = "white-list.txt";

/// `OldUsersConverter.readOldListFormat`: reads UTF-8 lines into `lines`,
/// puts each non-comment line's `|`-separated fields under its lowercased
/// first field, and returns the raw lines. Java's `String.trim` and
/// `String.split("\\|")` (which drops trailing empty fields).
pub fn read_old_list_format(
    file: &Path,
    map: &mut JavaHashMap<JKey, Vec<String>>,
) -> std::io::Result<Vec<String>> {
    let text = fs::read_to_string(file)?;
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for raw in &lines {
        let trimmed = raw.trim_matches(|c: char| c <= ' ');
        if trimmed.starts_with('#') || trimmed.is_empty() {
            continue;
        }
        let mut parts: Vec<String> = trimmed.split('|').map(str::to_owned).collect();
        while parts.last().is_some_and(String::is_empty) {
            parts.pop();
        }
        let Some(first) = parts.first() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "old list line is empty after splitting",
            ));
        };
        map.put(JKey(first.to_lowercase()), parts);
    }
    Ok(lines)
}

/// A `ProfileLookupCallback` event: one profile found, one name the service
/// does not know (`ProfileNotFoundException`), or a failed request.
pub enum LookupResult<'a> {
    Found(&'a NameAndId),
    NotFound(&'a str),
    Failed(&'a str, &'a str),
}

/// `OldUsersConverter.lookupPlayers`: non-empty names are resolved through
/// `find_by_name` on an authenticated server; an offline server makes an
/// offline profile for each name without asking anyone.
pub fn lookup_players(
    names: &[String],
    uses_authentication: bool,
    find_by_name: &mut dyn FnMut(&str) -> Result<Option<NameAndId>, String>,
    callback: &mut dyn FnMut(LookupResult<'_>),
) {
    let names: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| !name.is_empty())
        .collect();
    if !uses_authentication {
        for name in names {
            let profile = NameAndId::offline(name);
            callback(LookupResult::Found(&profile));
        }
        return;
    }
    for name in names {
        match find_by_name(name) {
            Ok(Some(profile)) => callback(LookupResult::Found(&profile)),
            Ok(None) => callback(LookupResult::NotFound(name)),
            Err(e) => callback(LookupResult::Failed(name, &e)),
        }
    }
}

/// A loaded JSON list, or an empty one when the file is missing or unreadable
/// (the warning vanilla logs for a failed load of an existing file).
fn load_existing<E: Entry>(
    mut list: UserList<E>,
    file: &Path,
    log: &mut dyn FnMut(&str, &str),
) -> UserList<E> {
    if file.exists()
        && let Err(e) = list.load()
    {
        log(
            "WARN",
            &format!(
                "Could not load existing file {}: {e}",
                file.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ),
        );
        list = UserList::new(file.to_path_buf());
    }
    list
}

fn file_name(file: &Path) -> String {
    file.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A ban entry as the old `|`-separated fields describe it: created, source,
/// expires and reason, with `BanListEntry`'s defaults for absent values.
fn ban_entry_from_parts<T>(user: T, parts: &[String]) -> BanEntry<T> {
    let date = |i: usize| parts.get(i).and_then(|s| parse_date(s));
    BanEntry {
        user,
        created: date(1).unwrap_or_else(now_millis),
        source: parts.get(2).cloned().unwrap_or_else(|| "(Unknown)".into()),
        expires: date(3),
        reason: Some(parts.get(4).cloned().unwrap_or_else(|| BAN_REASON.into())),
    }
}

/// `OldUsersConverter.convertUserBanlist`: `banned-players.txt` to
/// `banned-players.json`. Existing entries in the JSON list are kept.
pub fn convert_user_banlist(
    old_file: &Path,
    new_file: &Path,
    uses_authentication: bool,
    cache: &mut UserCache,
    find_by_name: &mut dyn FnMut(&str) -> Result<Option<NameAndId>, String>,
    log: &mut dyn FnMut(&str, &str),
) -> bool {
    if !old_file.is_file() {
        return true;
    }
    let mut bans = load_existing(BanList::new(new_file), new_file, log);
    let mut map = JavaHashMap::<JKey, Vec<String>>::default();
    if let Err(e) = read_old_list_format(old_file, &mut map) {
        log(
            "WARN",
            &format!("Could not read old user banlist to convert it! {e}"),
        );
        return false;
    }
    let names: Vec<String> = map.entries().map(|(k, _)| k.0.clone()).collect();
    let mut failed = false;
    let mut entries: Vec<BanEntry<NameAndId>> = Vec::new();
    lookup_players(&names, uses_authentication, find_by_name, &mut |result| {
        if failed {
            return;
        }
        match result {
            LookupResult::Found(profile) => {
                cache.add(profile.clone());
                let Some(parts) = map.get(&JKey(profile.name.to_lowercase())) else {
                    log(
                        "WARN",
                        &format!("Could not convert user banlist entry for {}", profile.name),
                    );
                    failed = true;
                    return;
                };
                entries.push(ban_entry_from_parts(profile.clone(), parts));
            }
            LookupResult::NotFound(name) => {
                log(
                    "WARN",
                    &format!("Could not lookup user banlist entry for {name}"),
                );
            }
            LookupResult::Failed(name, error) => {
                log(
                    "WARN",
                    &format!("Could not lookup user banlist entry for {name}: {error}"),
                );
                failed = true;
            }
        }
    });
    if failed {
        log("ERROR", "Conversion failed, please try again later");
        return false;
    }
    for entry in entries {
        bans.add(entry);
    }
    if let Err(e) = bans.save() {
        log(
            "WARN",
            &format!("Could not read old user banlist to convert it! {e}"),
        );
        return false;
    }
    rename_old_file(old_file);
    true
}

/// `OldUsersConverter.convertIpBanlist`: `banned-ips.txt` to
/// `banned-ips.json`.
pub fn convert_ip_banlist(
    old_file: &Path,
    new_file: &Path,
    log: &mut dyn FnMut(&str, &str),
) -> bool {
    if !old_file.is_file() {
        return true;
    }
    let mut bans = load_existing(IpBanList::new(new_file), new_file, log);
    let mut map = JavaHashMap::<JKey, Vec<String>>::default();
    if let Err(e) = read_old_list_format(old_file, &mut map) {
        log(
            "WARN",
            &format!("Could not parse old ip banlist to convert it! {e}"),
        );
        return false;
    }
    let entries: Vec<BanEntry<String>> = map
        .entries()
        .map(|(key, parts)| ban_entry_from_parts(key.0.clone(), parts))
        .collect();
    for entry in entries {
        bans.add(entry);
    }
    if let Err(e) = bans.save() {
        log(
            "WARN",
            &format!("Could not parse old ip banlist to convert it! {e}"),
        );
        return false;
    }
    rename_old_file(old_file);
    true
}

/// `OldUsersConverter.convertOpsList`: `ops.txt` to `ops.json`; online names
/// are looked up, offline names get their offline UUID.
pub fn convert_ops_list(
    old_file: &Path,
    new_file: &Path,
    uses_authentication: bool,
    op_level: i32,
    cache: &mut UserCache,
    find_by_name: &mut dyn FnMut(&str) -> Result<Option<NameAndId>, String>,
    log: &mut dyn FnMut(&str, &str),
) -> bool {
    if !old_file.is_file() {
        return true;
    }
    let mut ops = load_existing(OpList::new(new_file), new_file, log);
    let names: Vec<String> = match fs::read_to_string(old_file) {
        Ok(text) => text.lines().map(str::to_owned).collect(),
        Err(e) => {
            log(
                "WARN",
                &format!("Could not read old oplist to convert it! {e}"),
            );
            return false;
        }
    };
    let mut failed = false;
    let mut entries: Vec<OpEntry> = Vec::new();
    lookup_players(&names, uses_authentication, find_by_name, &mut |result| {
        if failed {
            return;
        }
        match result {
            LookupResult::Found(profile) => {
                cache.add(profile.clone());
                entries.push(OpEntry {
                    user: profile.clone(),
                    level: op_level,
                    bypasses_player_limit: false,
                });
            }
            LookupResult::NotFound(name) => {
                log("WARN", &format!("Could not lookup oplist entry for {name}"));
            }
            LookupResult::Failed(name, error) => {
                log(
                    "WARN",
                    &format!("Could not lookup oplist entry for {name}: {error}"),
                );
                failed = true;
            }
        }
    });
    if failed {
        log("ERROR", "Conversion failed, please try again later");
        return false;
    }
    for entry in entries {
        ops.add(entry);
    }
    if let Err(e) = ops.save() {
        log(
            "WARN",
            &format!("Could not read old oplist to convert it! {e}"),
        );
        return false;
    }
    rename_old_file(old_file);
    true
}

/// `OldUsersConverter.convertWhiteList`: `white-list.txt` to `whitelist.json`.
pub fn convert_white_list(
    old_file: &Path,
    new_file: &Path,
    uses_authentication: bool,
    cache: &mut UserCache,
    find_by_name: &mut dyn FnMut(&str) -> Result<Option<NameAndId>, String>,
    log: &mut dyn FnMut(&str, &str),
) -> bool {
    if !old_file.is_file() {
        return true;
    }
    let mut white = load_existing(WhiteList::new(new_file), new_file, log);
    let names: Vec<String> = match fs::read_to_string(old_file) {
        Ok(text) => text.lines().map(str::to_owned).collect(),
        Err(e) => {
            log(
                "WARN",
                &format!("Could not read old whitelist to convert it! {e}"),
            );
            return false;
        }
    };
    let mut failed = false;
    let mut entries: Vec<WhiteEntry> = Vec::new();
    lookup_players(&names, uses_authentication, find_by_name, &mut |result| {
        if failed {
            return;
        }
        match result {
            LookupResult::Found(profile) => {
                cache.add(profile.clone());
                entries.push(WhiteEntry {
                    user: profile.clone(),
                });
            }
            LookupResult::NotFound(name) => {
                log(
                    "WARN",
                    &format!("Could not lookup user whitelist entry for {name}"),
                );
            }
            LookupResult::Failed(name, error) => {
                log(
                    "WARN",
                    &format!("Could not lookup user whitelist entry for {name}: {error}"),
                );
                failed = true;
            }
        }
    });
    if failed {
        log("ERROR", "Conversion failed, please try again later");
        return false;
    }
    for entry in entries {
        white.add(entry);
    }
    if let Err(e) = white.save() {
        log(
            "WARN",
            &format!("Could not read old whitelist to convert it! {e}"),
        );
        return false;
    }
    rename_old_file(old_file);
    true
}

/// `OldUsersConverter.convertMobOwnerIfNecessary`: a mob's old string Owner
/// is a UUID when it is empty or longer than 16 characters, else a player
/// name resolved through the profile cache (the profile service, or offline
/// when the server is singleplayer or unauthenticated), with one more
/// `lookupPlayers` attempt on an authenticated server.
pub fn convert_mob_owner_if_necessary(
    name: &str,
    singleplayer: bool,
    uses_authentication: bool,
    cache: &mut UserCache,
    find_by_name: &mut dyn FnMut(&str) -> Result<Option<NameAndId>, String>,
    log: &mut dyn FnMut(&str, &str),
) -> Option<u128> {
    if name.is_empty() || name.encode_utf16().count() > 16 {
        return parse_uuid(name);
    }
    let cached = cache.get_by_name(name, |n| {
        if valid_player_name(n) {
            find_by_name(n).ok().flatten()
        } else {
            None
        }
    });
    if let Some(profile) = cached {
        return Some(profile.id);
    }
    if singleplayer || !uses_authentication {
        return Some(offline_uuid(name));
    }
    let mut profiles: Vec<NameAndId> = Vec::new();
    lookup_players(
        &[name.to_owned()],
        true,
        find_by_name,
        &mut |result| match result {
            LookupResult::Found(profile) => profiles.push(profile.clone()),
            LookupResult::NotFound(name) => {
                log(
                    "WARN",
                    &format!("Could not lookup user whitelist entry for {name}"),
                );
            }
            LookupResult::Failed(name, error) => {
                log(
                    "WARN",
                    &format!("Could not lookup user whitelist entry for {name}: {error}"),
                );
            }
        },
    );
    profiles.first().map(|profile| profile.id)
}

/// `OldUsersConverter.ensureDirectoryExists`: creates a directory, refusing a
/// path that is a file or cannot be created.
pub fn ensure_directory_exists(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        if dir.is_dir() {
            return Ok(());
        }
        return Err(format!(
            "Can't create directory {} in world save directory.",
            file_name(dir)
        ));
    }
    fs::create_dir_all(dir).map_err(|_| {
        format!(
            "Can't create directory {} in world save directory.",
            file_name(dir)
        )
    })
}

fn get_file_name_for_profile(names: &[String], profile_name: &str) -> Result<String, String> {
    names
        .iter()
        .find(|name| name.eq_ignore_ascii_case(profile_name))
        .cloned()
        .ok_or_else(|| format!("Could not find the filename for {profile_name} anymore"))
}

fn move_player_file(
    old_dir: &Path,
    new_dir: &Path,
    old_name: &str,
    new_name: &str,
) -> Result<(), String> {
    let old_file = old_dir.join(format!("{old_name}.dat"));
    let new_file = new_dir.join(format!("{new_name}.dat"));
    ensure_directory_exists(new_dir)?;
    fs::rename(&old_file, &new_file).map_err(|_| format!("Could not convert file for {old_name}"))
}

/// `OldUsersConverter.convertPlayers`: moves `world/players/<name>.dat` to
/// `playerdata/<uuid>.dat` (or `unknownplayers/<name>.dat` for a name the
/// online profile service does not know).
pub fn convert_players(
    world_dir: &Path,
    uses_authentication: bool,
    cache: &mut UserCache,
    find_by_name: &mut dyn FnMut(&str) -> Result<Option<NameAndId>, String>,
    log: &mut dyn FnMut(&str, &str),
) -> bool {
    let old_dir = world_dir.join("players");
    let new_dir = world_dir.join("playerdata");
    let unknown_dir = world_dir.join("unknownplayers");
    if !old_dir.is_dir() {
        return true;
    }
    let Ok(entries) = fs::read_dir(&old_dir) else {
        return true;
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_lowercase().ends_with(".dat") {
            let base = name[..name.len() - 4].to_owned();
            if !base.is_empty() {
                names.push(base);
            }
        }
    }
    let mut failed: Option<String> = None;
    lookup_players(&names, uses_authentication, find_by_name, &mut |result| {
        if failed.is_some() {
            return;
        }
        match result {
            LookupResult::Found(profile) => {
                cache.add(profile.clone());
                let old_name = match get_file_name_for_profile(&names, &profile.name) {
                    Ok(name) => name,
                    Err(e) => {
                        failed = Some(e);
                        return;
                    }
                };
                if let Err(e) =
                    move_player_file(&old_dir, &new_dir, &old_name, &uuid_string(profile.id))
                {
                    failed = Some(e);
                }
            }
            LookupResult::NotFound(name) => {
                log("WARN", &format!("Could not lookup user uuid for {name}"));
                let file_name = match get_file_name_for_profile(&names, name) {
                    Ok(name) => name,
                    Err(e) => {
                        failed = Some(e);
                        return;
                    }
                };
                if let Err(e) = move_player_file(&old_dir, &unknown_dir, &file_name, &file_name) {
                    failed = Some(e);
                }
            }
            LookupResult::Failed(name, error) => {
                log(
                    "WARN",
                    &format!("Could not lookup user uuid for {name}: {error}"),
                );
                failed = Some(format!(
                    "Could not request user {name} from backend systems"
                ));
            }
        }
    });
    if let Some(error) = failed {
        log(
            "ERROR",
            &format!("Conversion failed, please try again later: {error}"),
        );
        return false;
    }
    true
}

/// `OldUsersConverter.areOldUserlistsRemoved`: false while any old list file
/// (a regular file) is still in the server directory, warning like vanilla.
pub fn are_old_userlists_removed(cwd: &Path, log: &mut dyn FnMut(&str, &str)) -> bool {
    let files = [
        cwd.join(OLD_USERBANLIST),
        cwd.join(OLD_IPBANLIST),
        cwd.join(OLD_OPLIST),
        cwd.join(OLD_WHITELIST),
    ];
    let present: Vec<&PathBuf> = files.iter().filter(|f| f.exists() && f.is_file()).collect();
    if present.is_empty() {
        return true;
    }
    log(
        "WARN",
        "**** FAILED TO START THE SERVER AFTER ACCOUNT CONVERSION!",
    );
    log(
        "WARN",
        "** please remove the following files and restart the server:",
    );
    for file in present {
        log("WARN", &format!("* {}", file_name(file)));
    }
    false
}

/// `OldUsersConverter.areOldPlayersConverted`: an empty `world/players`
/// folder is removed; a non-empty one stops the server with vanilla's
/// warnings.
pub fn are_old_players_converted(world_dir: &Path, log: &mut dyn FnMut(&str, &str)) -> bool {
    let dir = world_dir.join("players");
    if dir.exists() && dir.is_dir() {
        let empty = fs::read_dir(&dir)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if empty && fs::remove_dir(&dir).is_ok() {
            return true;
        }
        log(
            "WARN",
            "**** DETECTED OLD PLAYER DIRECTORY IN THE WORLD SAVE",
        );
        log(
            "WARN",
            "**** THIS USUALLY HAPPENS WHEN THE AUTOMATIC CONVERSION FAILED IN SOME WAY",
        );
        log(
            "WARN",
            &format!(
                "** please restart the server and if the problem persists, remove the directory '{}'",
                dir.display()
            ),
        );
        return false;
    }
    true
}

/// `OldUsersConverter.serverReadyAfterUserconversion`: the old list files
/// are gone and the old players folder is converted (or removed when empty).
pub fn server_ready_after_user_conversion(
    cwd: &Path,
    world_dir: &Path,
    log: &mut dyn FnMut(&str, &str),
) -> bool {
    are_old_userlists_removed(cwd, log) && are_old_players_converted(world_dir, log)
}

/// `OldUsersConverter.renameOldFile`: renames a converted old file to
/// `<name>.converted` beside it (`file.getName() + ".converted"`).
pub fn rename_old_file(file: &Path) {
    let dest = file.with_file_name(format!("{}.converted", file_name(file)));
    let _ = fs::rename(file, dest);
}

/// `DedicatedServer.convertOldUsers`: each conversion is tried up to three
/// times (five seconds apart, warning before a retry); true when at least one
/// reported success.
pub fn convert_old_users(
    cwd: &Path,
    world_dir: &Path,
    uses_authentication: bool,
    op_level: i32,
    cache: &mut UserCache,
    find_by_name: &mut dyn FnMut(&str) -> Result<Option<NameAndId>, String>,
    log: &mut dyn FnMut(&str, &str),
) -> bool {
    fn retry(
        log: &mut dyn FnMut(&str, &str),
        what: &str,
        mut convert: impl FnMut(&mut dyn FnMut(&str, &str)) -> bool,
    ) -> bool {
        let mut result = false;
        let mut attempt = 0;
        while !result && attempt <= 2 {
            if attempt > 0 {
                log(
                    "WARN",
                    &format!(
                        "Encountered a problem while converting the {what}, retrying in a few seconds"
                    ),
                );
                std::thread::sleep(Duration::from_millis(5000));
            }
            result = convert(log);
            attempt += 1;
        }
        result
    }

    let banlist = retry(log, "user banlist", |log| {
        convert_user_banlist(
            &cwd.join(OLD_USERBANLIST),
            &cwd.join("banned-players.json"),
            uses_authentication,
            cache,
            find_by_name,
            log,
        )
    });
    let ipbanlist = retry(log, "ip banlist", |log| {
        convert_ip_banlist(&cwd.join(OLD_IPBANLIST), &cwd.join("banned-ips.json"), log)
    });
    let ops = retry(log, "op list", |log| {
        convert_ops_list(
            &cwd.join(OLD_OPLIST),
            &cwd.join("ops.json"),
            uses_authentication,
            op_level,
            cache,
            find_by_name,
            log,
        )
    });
    let whitelist = retry(log, "whitelist", |log| {
        convert_white_list(
            &cwd.join(OLD_WHITELIST),
            &cwd.join("whitelist.json"),
            uses_authentication,
            cache,
            find_by_name,
            log,
        )
    });
    let players = retry(log, "player save files", |log| {
        convert_players(world_dir, uses_authentication, cache, find_by_name, log)
    });
    banlist || ipbanlist || ops || whitelist || players
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{self, Json};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "horizon-old-users-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_cache(dir: &Path) -> UserCache {
        let file = dir.join("usercache.json");
        let (cache, _) = UserCache::load(&file);
        cache
    }

    fn never_lookup(_: &str) -> Result<Option<NameAndId>, String> {
        Ok(None)
    }

    fn capture() -> (
        std::rc::Rc<std::cell::RefCell<Vec<(String, String)>>>,
        impl FnMut(&str, &str),
    ) {
        let out = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = out.clone();
        (out, move |level, message| {
            sink.borrow_mut()
                .push((level.to_owned(), message.to_owned()));
        })
    }

    #[test]
    fn reads_the_old_list_format_and_ignores_comments_and_blank_lines() {
        let dir = temp_dir("read");
        let file = dir.join("banned-players.txt");
        fs::write(
            &file,
            "  # comment\r\n\r\n  Notch| 2020-01-02 03:04:05 +0000 | Server | forever | cheat | extra  \nALEX|forever\n",
        )
        .unwrap();
        let mut map = JavaHashMap::default();
        let lines = read_old_list_format(&file, &mut map).unwrap();
        assert_eq!(lines.len(), 4);
        assert_eq!(
            map.get(&JKey("notch".into())).unwrap(),
            &vec![
                "Notch".to_owned(),
                " 2020-01-02 03:04:05 +0000 ".to_owned(),
                " Server ".to_owned(),
                " forever ".to_owned(),
                " cheat ".to_owned(),
                " extra".to_owned(),
            ]
        );
        assert_eq!(
            map.get(&JKey("alex".into())).unwrap(),
            &vec!["ALEX".to_owned(), "forever".to_owned()]
        );
        // A trailing separator is dropped, as Java's split(regex) does.
        fs::write(&file, "Steve|a|b|\n").unwrap();
        let mut map = JavaHashMap::default();
        read_old_list_format(&file, &mut map).unwrap();
        assert_eq!(
            map.get(&JKey("steve".into())).unwrap(),
            &vec!["Steve".to_owned(), "a".to_owned(), "b".to_owned()]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn converts_an_old_banlist_offline_and_renames_it() {
        let dir = temp_dir("banlist");
        let old = dir.join("banned-players.txt");
        let new = dir.join("banned-players.json");
        fs::write(
            &old,
            "# old bans\nNotch|2020-01-02 03:04:05 +0000|Server|2021-01-02 03:04:05 +0000|griefing\nAlex\n",
        )
        .unwrap();
        let mut cache = make_cache(&dir);
        let (log, mut sink) = capture();
        assert!(convert_user_banlist(
            &old,
            &new,
            false,
            &mut cache,
            &mut never_lookup,
            &mut sink
        ));
        assert!(!old.exists());
        assert!(dir.join("banned-players.txt.converted").is_file());
        assert!(log.borrow().is_empty());
        let text = fs::read_to_string(&new).unwrap();
        let Json::Array(items) = json::parse(&text, false).unwrap() else {
            panic!("not an array");
        };
        assert_eq!(items.len(), 2);
        // An offline lookup builds the profile from the map's lowercased key,
        // as vanilla's `userMap.keySet()` + `createOfflineProfile` do.
        let notch = NameAndId::offline("notch");
        let alex = NameAndId::offline("alex");
        let by_name = |name: &str| {
            items
                .iter()
                .find(|o| o.get("name").and_then(Json::as_string).as_deref() == Some(name))
                .unwrap()
        };
        let n = by_name("notch");
        assert_eq!(
            n.get("uuid").and_then(Json::as_string).unwrap(),
            uuid_string(notch.id)
        );
        assert_eq!(
            n.get("created").and_then(Json::as_string).unwrap(),
            "2020-01-02 03:04:05 +0000"
        );
        assert_eq!(n.get("source").and_then(Json::as_string).unwrap(), "Server");
        assert_eq!(
            n.get("expires").and_then(Json::as_string).unwrap(),
            "2021-01-02 03:04:05 +0000"
        );
        assert_eq!(
            n.get("reason").and_then(Json::as_string).unwrap(),
            "griefing"
        );
        let a = by_name("alex");
        assert_eq!(
            a.get("uuid").and_then(Json::as_string).unwrap(),
            uuid_string(alex.id)
        );
        assert_eq!(
            a.get("source").and_then(Json::as_string).unwrap(),
            "(Unknown)"
        );
        assert_eq!(
            a.get("expires").and_then(Json::as_string).unwrap(),
            "forever"
        );
        assert_eq!(
            a.get("reason").and_then(Json::as_string).unwrap(),
            "Banned by an operator."
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_online_lookup_failure_leaves_the_old_file_and_json_untouched() {
        let dir = temp_dir("banlist-fail");
        let old = dir.join("banned-players.txt");
        let new = dir.join("banned-players.json");
        fs::write(&old, "Notch|x\n").unwrap();
        fs::write(&new, "[]").unwrap();
        let mut cache = make_cache(&dir);
        let (log, mut sink) = capture();
        let mut lookup = |name: &str| -> Result<Option<NameAndId>, String> {
            if name == "notch" {
                Err("offline".into())
            } else {
                Ok(None)
            }
        };
        assert!(!convert_user_banlist(
            &old,
            &new,
            true,
            &mut cache,
            &mut lookup,
            &mut sink
        ));
        assert!(old.exists());
        assert!(!dir.join("banned-players.txt.converted").exists());
        assert_eq!(fs::read_to_string(&new).unwrap(), "[]");
        assert!(log.borrow().iter().any(|(level, msg)| level == "ERROR"
            && msg.contains("Conversion failed, please try again later")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn converts_old_ip_bans_and_keeps_existing_entries() {
        let dir = temp_dir("ipbanlist");
        let old = dir.join("banned-ips.txt");
        let new = dir.join("banned-ips.json");
        fs::write(
            &old,
            "10.0.0.1|2020-01-02 03:04:05 +0000|Console|forever|flood\n",
        )
        .unwrap();
        fs::write(
            &new,
            r#"[{"ip":"192.0.2.1","created":"2020-01-01 00:00:00 +0000","source":"Old","expires":"forever","reason":"x"}]"#,
        )
        .unwrap();
        let (log, mut sink) = capture();
        assert!(convert_ip_banlist(&old, &new, &mut sink));
        assert!(log.borrow().is_empty());
        assert!(dir.join("banned-ips.txt.converted").is_file());
        let Json::Array(items) = json::parse(&fs::read_to_string(&new).unwrap(), false).unwrap()
        else {
            panic!("not an array");
        };
        assert_eq!(items.len(), 2);
        assert!(
            items
                .iter()
                .any(|o| o.get("ip").and_then(Json::as_string).as_deref() == Some("192.0.2.1"))
        );
        let added = items
            .iter()
            .find(|o| o.get("ip").and_then(Json::as_string).as_deref() == Some("10.0.0.1"))
            .unwrap();
        assert_eq!(
            added.get("source").and_then(Json::as_string).unwrap(),
            "Console"
        );
        assert_eq!(
            added.get("expires").and_then(Json::as_string).unwrap(),
            "forever"
        );
        assert_eq!(
            added.get("reason").and_then(Json::as_string).unwrap(),
            "flood"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn converts_ops_and_whitelist_with_op_level() {
        let dir = temp_dir("ops-white");
        let old_ops = dir.join("ops.txt");
        let ops = dir.join("ops.json");
        let old_white = dir.join("white-list.txt");
        let white = dir.join("whitelist.json");
        fs::write(&old_ops, "Notch\n\n").unwrap();
        fs::write(&old_white, "Alex\n").unwrap();
        let mut cache = make_cache(&dir);
        let (log, mut sink) = capture();
        assert!(convert_ops_list(
            &old_ops,
            &ops,
            false,
            3,
            &mut cache,
            &mut never_lookup,
            &mut sink
        ));
        assert!(convert_white_list(
            &old_white,
            &white,
            false,
            &mut cache,
            &mut never_lookup,
            &mut sink
        ));
        assert!(log.borrow().is_empty());
        assert!(dir.join("ops.txt.converted").is_file());
        assert!(dir.join("white-list.txt.converted").is_file());
        let mut ops = OpList::new(&ops);
        ops.load().unwrap();
        let entries = ops.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].user.id, offline_uuid("Notch"));
        assert_eq!(entries[0].level, 3);
        assert!(!entries[0].bypasses_player_limit);
        let mut white = WhiteList::new(&white);
        white.load().unwrap();
        let entries = white.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].user.id, offline_uuid("Alex"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn converts_old_player_files_to_uuids_and_unknown_names_aside() {
        let dir = temp_dir("players");
        let world = dir.join("world");
        let players = world.join("players");
        fs::create_dir_all(&players).unwrap();
        fs::write(players.join("Notch.dat"), b"notch").unwrap();
        fs::write(players.join("Unknown.dat"), b"unknown").unwrap();
        fs::write(players.join("notes.txt"), b"ignore").unwrap();
        let mut cache = make_cache(&dir);
        let (log, mut sink) = capture();
        let mut lookup = |name: &str| -> Result<Option<NameAndId>, String> {
            Ok((name == "Notch").then(|| NameAndId {
                id: 0x069a79f444e94726a5befca90e38aaf5,
                name: "Notch".into(),
            }))
        };
        assert!(convert_players(
            &world,
            true,
            &mut cache,
            &mut lookup,
            &mut sink
        ));
        assert!(log.borrow().iter().any(|(level, msg)| level == "WARN"
            && msg.contains("Could not lookup user uuid for Unknown")));
        assert_eq!(
            fs::read(world.join("playerdata/069a79f4-44e9-4726-a5be-fca90e38aaf5.dat")).unwrap(),
            b"notch"
        );
        assert_eq!(
            fs::read(world.join("unknownplayers/Unknown.dat")).unwrap(),
            b"unknown"
        );
        // The leftover non-dat file keeps the old folder from being removed,
        // and the server refuses to start with vanilla's warnings.
        assert!(!are_old_players_converted(&world, &mut sink));
        let (log, mut sink) = capture();
        assert!(log.borrow().is_empty());
        fs::remove_file(players.join("notes.txt")).unwrap();
        assert!(are_old_players_converted(&world, &mut sink));
        assert!(!players.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn converts_old_players_offline_and_deletes_the_empty_folder() {
        let dir = temp_dir("players-offline");
        let world = dir.join("world");
        let players = world.join("players");
        fs::create_dir_all(&players).unwrap();
        fs::write(players.join("Alex.dat"), b"alex").unwrap();
        let mut cache = make_cache(&dir);
        let (log, mut sink) = capture();
        assert!(convert_players(
            &world,
            false,
            &mut cache,
            &mut never_lookup,
            &mut sink
        ));
        assert!(log.borrow().is_empty());
        let file = world.join(format!(
            "playerdata/{}.dat",
            uuid_string(offline_uuid("Alex"))
        ));
        assert_eq!(fs::read(file).unwrap(), b"alex");
        assert!(are_old_players_converted(&world, &mut sink));
        assert!(!players.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mob_owners_parse_uuids_and_resolve_names_like_vanilla() {
        let dir = temp_dir("mob-owner");
        let mut cache = make_cache(&dir);
        let (log, mut sink) = capture();
        let uuid = "069a79f4-44e9-4726-a5be-fca90e38aaf5";
        assert_eq!(
            convert_mob_owner_if_necessary(
                uuid,
                false,
                true,
                &mut cache,
                &mut |_| Ok(None),
                &mut sink
            ),
            Some(0x069a79f444e94726a5befca90e38aaf5)
        );
        assert_eq!(
            convert_mob_owner_if_necessary(
                "",
                false,
                true,
                &mut cache,
                &mut |_| Ok(None),
                &mut sink
            ),
            None
        );
        // An offline profile cache makes offline UUIDs from the lowercased
        // name, as `GameProfileCache.get` does.
        cache.resolve_offline_users = true;
        assert_eq!(
            convert_mob_owner_if_necessary(
                "Notch",
                false,
                false,
                &mut cache,
                &mut never_lookup,
                &mut sink
            ),
            Some(offline_uuid("notch"))
        );
        // With the cache making no offline users, the unauthenticated fallback
        // uses the original name.
        let dir2 = temp_dir("mob-owner-unauthed");
        let mut cache = make_cache(&dir2);
        cache.resolve_offline_users = false;
        assert_eq!(
            convert_mob_owner_if_necessary(
                "Notch",
                false,
                false,
                &mut cache,
                &mut never_lookup,
                &mut sink
            ),
            Some(offline_uuid("Notch"))
        );
        // An online server uses the profile service and never makes offline users.
        let dir3 = temp_dir("mob-owner-online");
        let mut cache = make_cache(&dir3);
        cache.resolve_offline_users = false;
        let mut lookup = |_: &str| -> Result<Option<NameAndId>, String> {
            Ok(Some(NameAndId {
                id: offline_uuid("Alex"),
                name: "Alex".into(),
            }))
        };
        assert_eq!(
            convert_mob_owner_if_necessary("Alex", false, true, &mut cache, &mut lookup, &mut sink),
            Some(offline_uuid("Alex"))
        );
        let dir4 = temp_dir("mob-owner-missing");
        let mut cache = make_cache(&dir4);
        cache.resolve_offline_users = false;
        assert_eq!(
            convert_mob_owner_if_necessary(
                "Nobody",
                false,
                true,
                &mut cache,
                &mut never_lookup,
                &mut sink
            ),
            None
        );
        // Singleplayer falls back to the offline UUID.
        assert_eq!(
            convert_mob_owner_if_necessary(
                "Nobody",
                true,
                true,
                &mut cache,
                &mut never_lookup,
                &mut sink
            ),
            Some(offline_uuid("Nobody"))
        );
        assert!(log.borrow().iter().any(|(level, msg)| level == "WARN"
            && msg.contains("Could not lookup user whitelist entry for Nobody")));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
        let _ = fs::remove_dir_all(&dir3);
        let _ = fs::remove_dir_all(&dir4);
    }

    #[test]
    fn old_userlists_still_present_stop_the_server_with_warnings() {
        let dir = temp_dir("lists-present");
        assert!(are_old_userlists_removed(&dir, &mut |_, _| {}));
        fs::write(dir.join("ops.txt"), "Notch\n").unwrap();
        fs::write(dir.join("white-list.txt"), "Alex\n").unwrap();
        let (log, mut sink) = capture();
        assert!(!are_old_userlists_removed(&dir, &mut sink));
        let lines: Vec<String> = log.borrow().iter().map(|(_, m)| m.clone()).collect();
        assert_eq!(
            lines,
            vec![
                "**** FAILED TO START THE SERVER AFTER ACCOUNT CONVERSION!".to_owned(),
                "** please remove the following files and restart the server:".to_owned(),
                "* ops.txt".to_owned(),
                "* white-list.txt".to_owned(),
            ]
        );
        fs::remove_file(dir.join("ops.txt")).unwrap();
        fs::remove_file(dir.join("white-list.txt")).unwrap();
        assert!(are_old_userlists_removed(&dir, &mut sink));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn directories_are_created_and_a_file_in_the_way_is_an_error() {
        let dir = temp_dir("dirs");
        let sub = dir.join("playerdata");
        assert!(ensure_directory_exists(&sub).is_ok());
        assert!(sub.is_dir());
        assert!(ensure_directory_exists(&sub).is_ok());
        let file = dir.join("unknownplayers");
        fs::write(&file, b"x").unwrap();
        let e = ensure_directory_exists(&file).unwrap_err();
        assert_eq!(
            e,
            "Can't create directory unknownplayers in world save directory."
        );
        fs::write(dir.join("old.txt"), b"x").unwrap();
        rename_old_file(&dir.join("old.txt"));
        assert!(!dir.join("old.txt").exists());
        assert!(dir.join("old.txt.converted").is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
