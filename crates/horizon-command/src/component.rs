//! ComponentSerialization.CODEC and Style.Serializer.MAP_CODEC decoding of
//! SNBT text components, with the data-fixer-upper error messages
//! (ComponentArgument, StyleArgument and component-valued item data).
use super::codec::{get, is_number, missing_key, no_key, not_list, not_map};
use horizon_world::nbt::{Compound, Tag};

/// A DataResult error: its message and whether it carries a partial result.
struct E {
    msg: String,
    partial: bool,
}
type R = Result<(), E>;
fn err(msg: impl Into<String>) -> R {
    Err(E {
        msg: msg.into(),
        partial: false,
    })
}
fn partial(msg: impl Into<String>) -> R {
    Err(E {
        msg: msg.into(),
        partial: true,
    })
}
impl From<String> for E {
    fn from(msg: String) -> Self {
        Self {
            msg,
            partial: false,
        }
    }
}
/// Codec.either.
fn either(first: R, second: impl FnOnce() -> R) -> R {
    let a = match first {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    let b = match second() {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    if a.partial {
        return Err(a);
    }
    if b.partial {
        return Err(b);
    }
    err(format!(
        "Failed to parse either. First: {}; Second: {}",
        a.msg, b.msg
    ))
}
fn is_string(t: &Tag) -> bool {
    matches!(t, Tag::String(_))
}
fn string(t: &Tag) -> R {
    if is_string(t) {
        Ok(())
    } else {
        err("Not a string")
    }
}
fn string_of(t: &Tag) -> Option<String> {
    match t {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}
fn number_value(t: &Tag) -> Option<f64> {
    Some(match t {
        Tag::Byte(v) => f64::from(*v),
        Tag::Short(v) => f64::from(*v),
        Tag::Int(v) => f64::from(*v),
        Tag::Long(v) => *v as f64,
        Tag::Float(v) => f64::from(f32::from_bits(*v)),
        Tag::Double(v) => f64::from_bits(*v),
        _ => return None,
    })
}
fn int_value(t: &Tag) -> Option<i64> {
    Some(match t {
        Tag::Byte(v) => i64::from(*v),
        Tag::Short(v) => i64::from(*v),
        Tag::Int(v) => i64::from(*v),
        Tag::Long(v) => *v,
        _ => return None,
    })
}
/// ListCodec: element errors (newest first) with the decoded rest as partial.
fn list(t: &Tag, element: &dyn Fn(&Tag) -> R) -> Result<usize, E> {
    let Tag::List(items) = t else {
        return Err(E {
            msg: not_list(t),
            partial: false,
        });
    };
    let mut errors: Vec<String> = Vec::new();
    let mut ok = 0;
    for i in items {
        match element(i) {
            Ok(()) => ok += 1,
            Err(e) => {
                if e.partial {
                    ok += 1;
                }
                errors.push(e.msg);
            }
        }
    }
    if errors.is_empty() {
        return Ok(ok);
    }
    errors.reverse();
    Err(E {
        msg: errors.join("; "),
        partial: true,
    })
}
/// ExtraCodecs.nonEmptyList(listOf(element)).
fn non_empty_list(t: &Tag, element: &dyn Fn(&Tag) -> R) -> R {
    match list(t, element) {
        Ok(0) => err("List must have contents"),
        Ok(_) => Ok(()),
        Err(e) if !e.partial => Err(e),
        Err(e) => {
            // The partial result is validated too.
            let decoded = match t {
                Tag::List(items) => items
                    .iter()
                    .filter(|i| match element(i) {
                        Ok(()) => true,
                        Err(e) => e.partial,
                    })
                    .count(),
                _ => 0,
            };
            if decoded == 0 {
                err(format!("{}; List must have contents", e.msg))
            } else {
                Err(e)
            }
        }
    }
}
fn bool_value(t: &Tag) -> R {
    if is_number(t) {
        Ok(())
    } else {
        err("Not a number")
    }
}
/// Identifier.CODEC.
pub fn identifier(t: &Tag) -> Result<(), String> {
    let Some(s) = string_of(t) else {
        return Err("Not a string".into());
    };
    let (ns, path) = match s.split_once(':') {
        Some(("", p)) => ("minecraft".to_owned(), p.to_owned()),
        Some((n, p)) => (n.to_owned(), p.to_owned()),
        None => ("minecraft".to_owned(), s.clone()),
    };
    let ns_ok = ns
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.' | '-'));
    if !ns_ok {
        return Err(format!(
            "Not a valid resource location: {s} Non [a-z0-9_.-] character in namespace of location: {ns}:{path}"
        ));
    }
    let path_ok = path.chars().all(|c| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.' | '-' | '/')
    });
    if !path_ok {
        return Err(format!(
            "Not a valid resource location: {s} Non [a-z0-9/._-] character in path of location: {ns}:{path}"
        ));
    }
    Ok(())
}
/// TextColor.CODEC.
fn color(t: &Tag) -> R {
    let Some(s) = string_of(t) else {
        return partial("Not a string");
    };
    if let Some(hex) = s.strip_prefix('#') {
        let digits = hex.strip_prefix(['+', '-']).unwrap_or(hex);
        let valid = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_hexdigit());
        return match i64::from_str_radix(hex, 16) {
            Ok(v) if valid && i32::try_from(v).is_ok() => {
                if (0..=0xFF_FFFF).contains(&v) {
                    Ok(())
                } else {
                    partial(format!("Color value out of range: {s}"))
                }
            }
            _ => partial(format!("Invalid color value: {s}")),
        };
    }
    if horizon_client_core::text::named_color(&s).is_some() {
        Ok(())
    } else {
        partial(format!("Invalid color name: {s}"))
    }
}
/// ExtraCodecs.ARGB_COLOR_CODEC: an int or a four-component colour list.
fn shadow_color(t: &Tag) -> R {
    match t {
        Tag::Byte(_) | Tag::Short(_) | Tag::Int(_) | Tag::Long(_) => Ok(()),
        Tag::List(items) => {
            if items.len() != 4 {
                return partial("Expected 4 color components");
            }
            for item in items {
                let Some(v) = number_value(item) else {
                    return partial("Not a number");
                };
                if !(0.0..=1.0).contains(&v) {
                    return partial("Color component out of range");
                }
            }
            Ok(())
        }
        _ => partial("Not a number"),
    }
}
fn valid_uri(s: &str) -> bool {
    if s.is_empty()
        || s.chars().any(|c| {
            c <= ' '
                || c >= '\u{7f}'
                || matches!(c, '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}')
        })
    {
        return false;
    }
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len()
                || !bytes[i + 1].is_ascii_hexdigit()
                || !bytes[i + 2].is_ascii_hexdigit()
            {
                return false;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    if let Some(colon) = s.find(':') {
        let before_slash = s.find(['/', '?', '#']);
        if before_slash.is_none_or(|idx| colon < idx) {
            let scheme = &s[..colon];
            let mut chars = scheme.chars();
            if !chars.next().is_some_and(|c| c.is_ascii_alphabetic()) {
                return false;
            }
            if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
                return false;
            }
        }
    }
    true
}
/// ClickEvent/HoverEvent KeyDispatch (`Unknown element name:`) and fields.
fn action_event(t: &Tag, click: bool) -> R {
    let Tag::Compound(map) = t else {
        return partial(not_map(t));
    };
    let Some(action) = get(map, "action") else {
        return partial(missing_key("action", t));
    };
    let Some(name) = string_of(action) else {
        return partial("Not a string");
    };
    let fields: &[&str] = match (click, name.as_str()) {
        (true, "open_url") => &["url"],
        (true, "open_file") => &["path"],
        (true, "run_command") | (true, "suggest_command") => &["command"],
        (true, "change_page") => &["page"],
        (true, "copy_to_clipboard") => &["value"],
        (false, "show_text") => &["value"],
        (false, "show_item") => &["id"],
        (false, "show_entity") => &["id"],
        _ => return partial(format!("Unknown element name:{name}")),
    };
    for field in fields {
        let Some(value) = get(map, *field) else {
            return partial(no_key(*field, t));
        };
        match (click, name.as_str(), *field) {
            (true, "open_url", "url") => {
                let Some(s) = string_of(value) else {
                    return partial("Not a string");
                };
                if !valid_uri(&s) {
                    return partial(format!("Invalid URI: {s}"));
                }
            }
            (true, "open_file", "path")
            | (true, "run_command", "command")
            | (true, "suggest_command", "command")
            | (true, "copy_to_clipboard", "value") => {
                if !is_string(value) {
                    return partial("Not a string");
                }
            }
            (true, "change_page", "page") => match int_value(value) {
                Some(v) if v > 0 => {}
                Some(v) => return partial(format!("Value must be positive: {v}")),
                None => return partial("Not a number"),
            },
            (false, "show_text", "value") => {
                if let Err(e) = component(value) {
                    return partial(e.msg);
                }
            }
            (false, "show_item", "id") | (false, "show_entity", "id") => {
                if let Err(m) = identifier(value) {
                    return partial(m);
                }
            }
            _ => {
                if !is_string(value) {
                    return partial("Not a string");
                }
            }
        }
    }
    Ok(())
}
/// Style.Serializer.MAP_CODEC (every field optional; errors keep a partial style).
fn style_fields(map: &Compound) -> R {
    if let Some(c) = get(map, "color") {
        color(c)?;
    }
    if let Some(v) = get(map, "shadow_color") {
        shadow_color(v)?;
    }
    for key in [
        "bold",
        "italic",
        "underlined",
        "strikethrough",
        "obfuscated",
    ] {
        if let Some(v) = get(map, key)
            && bool_value(v).is_err()
        {
            return partial("Not a number");
        }
    }
    if let Some(v) = get(map, "click_event") {
        action_event(v, true)?;
    }
    if let Some(v) = get(map, "hover_event") {
        action_event(v, false)?;
    }
    if let Some(v) = get(map, "insertion")
        && !is_string(v)
    {
        return partial("Not a string");
    }
    if let Some(v) = get(map, "font")
        && let Err(m) = identifier(v)
    {
        return partial(m);
    }
    Ok(())
}
fn selector_contents(t: &Tag) -> R {
    let Some(s) = string_of(t) else {
        return err("Not a string");
    };
    let reg = super::args::Registries {
        permission: 4,
        ..Default::default()
    };
    let mut r = super::Reader::new(&s);
    if let Err(e) = super::selector::parse(&mut r, &reg, true) {
        let raw = e.message.plain();
        let message = if e.input.is_some() {
            format!(
                "{raw} at position {}: {}",
                e.cursor,
                e.context().unwrap_or_default()
            )
        } else {
            raw
        };
        return err(format!("Invalid selector component: {s}: {message}"));
    }
    Ok(())
}
/// NbtContents data source: strict `source` dispatch or fuzzy entity/block/storage.
fn nbt_source(map: &Compound, t: &Tag) -> R {
    if let Some(src) = get(map, "source") {
        let Some(name) = string_of(src) else {
            return err("Not a string");
        };
        let field = match name.as_str() {
            "entity" | "block" | "storage" => name.as_str(),
            _ => return err(format!("Unknown element name:{name}")),
        };
        let Some(value) = get(map, field) else {
            return err(no_key(field, t));
        };
        if field == "storage" {
            identifier(value)?;
        } else if !is_string(value) {
            return err("Not a string");
        }
        return Ok(());
    }
    if let Some(e) = get(map, "entity")
        && is_string(e)
    {
        return Ok(());
    }
    if let Some(b) = get(map, "block")
        && is_string(b)
    {
        return Ok(());
    }
    if let Some(s) = get(map, "storage")
        && identifier(s).is_ok()
    {
        return Ok(());
    }
    err("No matching codec found")
}
fn translatable_argument(t: &Tag) -> R {
    if is_string(t) || is_number(t) {
        Ok(())
    } else {
        component(t)
    }
}
/// The content codecs (PlainText, Translatable, Keybind, Score, Selector, Nbt).
fn content(kind: &str, map: &Compound, t: &Tag) -> R {
    match kind {
        "text" => {
            let Some(v) = get(map, "text") else {
                return err(no_key("text", t));
            };
            if !is_string(v) {
                return err("Not a string");
            }
            Ok(())
        }
        "translatable" => {
            let Some(v) = get(map, "translate") else {
                return err(no_key("translate", t));
            };
            if !is_string(v) {
                return err("Not a string");
            }
            // fallback is lenientOptionalFieldOf: non-string values are ignored.
            if let Some(w) = get(map, "with") {
                list(w, &translatable_argument)?;
            }
            Ok(())
        }
        "keybind" => {
            let Some(v) = get(map, "keybind") else {
                return err(no_key("keybind", t));
            };
            if !is_string(v) {
                return err("Not a string");
            }
            Ok(())
        }
        "score" => {
            let Some(v) = get(map, "score") else {
                return err(no_key("score", t));
            };
            let Tag::Compound(s) = v else {
                return err(not_map(v));
            };
            let Some(name) = get(s, "name") else {
                return err(no_key("name", v));
            };
            if !is_string(name) {
                return err("Not a string");
            }
            let Some(objective) = get(s, "objective") else {
                return err(no_key("objective", v));
            };
            if !is_string(objective) {
                return err("Not a string");
            }
            Ok(())
        }
        "selector" => {
            let Some(v) = get(map, "selector") else {
                return err(no_key("selector", t));
            };
            selector_contents(v)?;
            if let Some(sep) = get(map, "separator") {
                component(sep)?;
            }
            Ok(())
        }
        "nbt" => {
            let Some(v) = get(map, "nbt") else {
                return err(no_key("nbt", t));
            };
            if !is_string(v) {
                return err("Not a string");
            }
            // separator is lenientOptionalFieldOf: invalid separators are ignored.
            nbt_source(map, t)?;
            Ok(())
        }
        _ => err("No matching codec found"),
    }
}
const CONTENT_TYPES: [&str; 6] = [
    "text",
    "translatable",
    "keybind",
    "score",
    "selector",
    "nbt",
];
fn full(t: &Tag) -> R {
    let Tag::Compound(map) = t else {
        return err(not_map(t));
    };
    if let Some(ty) = get(map, "type") {
        let Some(name) = string_of(ty) else {
            return err("Not a string");
        };
        if !CONTENT_TYPES.contains(&name.as_str()) {
            return err(format!("Unknown element name:{name}"));
        }
        content(&name, map, t)?;
    } else if !CONTENT_TYPES.iter().any(|k| content(k, map, t).is_ok()) {
        return err("No matching codec found");
    }
    if let Some(extra) = get(map, "extra") {
        match non_empty_list(extra, &component) {
            Ok(()) => {}
            Err(e) => return partial(e.msg),
        }
    }
    style_fields(map)
}
fn component(t: &Tag) -> R {
    either(either(string(t), || non_empty_list(t, &component)), || {
        full(t)
    })
}
/// ComponentSerialization.CODEC.parse: the error message on failure.
pub fn decode(t: &Tag) -> Result<(), String> {
    component(t).map_err(|e| e.msg)
}
/// Style.Serializer.CODEC.parse.
pub fn decode_style(t: &Tag) -> Result<(), String> {
    match t {
        Tag::Compound(map) => style_fields(map).map_err(|e| e.msg),
        _ => Err(not_map(t)),
    }
}
