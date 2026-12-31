//! The `OPTIONS` data fixers of 1.21.5 (`DataFixTypes.OPTIONS`), applied to the
//! raw key/value strings of an `options.txt` older than the current version.
//! The ten fixers, applied as `update` walks them when `version < V`:
//! 505 (`useVbo` forced to `true`), 816 (language lower-cased), 1344 (GLFW key
//! codes to key names), 1446 (key names gain the `key.keyboard.` prefix), 1936
//! (`chatOpacity` to `textBackgroundOpacity`), 2558 (`swapHands` to
//! `swapOffhand`), 3201 (`programer_art` to `programmer_art`), 3214 (`ao` to a
//! boolean), 3319 (`onboardAccessibility` false), 3943
//! (`menuBackgroundBlurriness` to whole tenths). 26.x's 2556, 4651, 4661 and
//! 4892 fixers do not exist in 1.21.5.
use std::collections::HashMap;

/// A fixer threw an exception; vanilla abandons loading the file.
#[derive(Debug)]
pub struct FixFailed;

pub type Raw = HashMap<String, String>;

/// OptionsKeyLwjgl3Fix.MAP: GLFW 2 key codes to key names.
const LWJGL3: &[(i32, &str)] = &[
    (0, "key.unknown"),
    (11, "key.0"),
    (2, "key.1"),
    (3, "key.2"),
    (4, "key.3"),
    (5, "key.4"),
    (6, "key.5"),
    (7, "key.6"),
    (8, "key.7"),
    (9, "key.8"),
    (10, "key.9"),
    (30, "key.a"),
    (40, "key.apostrophe"),
    (48, "key.b"),
    (43, "key.backslash"),
    (14, "key.backspace"),
    (46, "key.c"),
    (58, "key.caps.lock"),
    (51, "key.comma"),
    (32, "key.d"),
    (211, "key.delete"),
    (208, "key.down"),
    (18, "key.e"),
    (207, "key.end"),
    (28, "key.enter"),
    (13, "key.equal"),
    (1, "key.escape"),
    (33, "key.f"),
    (59, "key.f1"),
    (68, "key.f10"),
    (87, "key.f11"),
    (88, "key.f12"),
    (100, "key.f13"),
    (101, "key.f14"),
    (102, "key.f15"),
    (103, "key.f16"),
    (104, "key.f17"),
    (105, "key.f18"),
    (113, "key.f19"),
    (60, "key.f2"),
    (61, "key.f3"),
    (62, "key.f4"),
    (63, "key.f5"),
    (64, "key.f6"),
    (65, "key.f7"),
    (66, "key.f8"),
    (67, "key.f9"),
    (34, "key.g"),
    (41, "key.grave.accent"),
    (35, "key.h"),
    (199, "key.home"),
    (23, "key.i"),
    (210, "key.insert"),
    (36, "key.j"),
    (37, "key.k"),
    (82, "key.keypad.0"),
    (79, "key.keypad.1"),
    (80, "key.keypad.2"),
    (81, "key.keypad.3"),
    (75, "key.keypad.4"),
    (76, "key.keypad.5"),
    (77, "key.keypad.6"),
    (71, "key.keypad.7"),
    (72, "key.keypad.8"),
    (73, "key.keypad.9"),
    (78, "key.keypad.add"),
    (83, "key.keypad.decimal"),
    (181, "key.keypad.divide"),
    (156, "key.keypad.enter"),
    (141, "key.keypad.equal"),
    (55, "key.keypad.multiply"),
    (74, "key.keypad.subtract"),
    (38, "key.l"),
    (203, "key.left"),
    (56, "key.left.alt"),
    (26, "key.left.bracket"),
    (29, "key.left.control"),
    (42, "key.left.shift"),
    (219, "key.left.win"),
    (50, "key.m"),
    (12, "key.minus"),
    (49, "key.n"),
    (69, "key.num.lock"),
    (24, "key.o"),
    (25, "key.p"),
    (209, "key.page.down"),
    (201, "key.page.up"),
    (197, "key.pause"),
    (52, "key.period"),
    (183, "key.print.screen"),
    (16, "key.q"),
    (19, "key.r"),
    (205, "key.right"),
    (184, "key.right.alt"),
    (27, "key.right.bracket"),
    (157, "key.right.control"),
    (54, "key.right.shift"),
    (220, "key.right.win"),
    (31, "key.s"),
    (70, "key.scroll.lock"),
    (39, "key.semicolon"),
    (53, "key.slash"),
    (57, "key.space"),
    (20, "key.t"),
    (15, "key.tab"),
    (22, "key.u"),
    (200, "key.up"),
    (47, "key.v"),
    (17, "key.w"),
    (45, "key.x"),
    (21, "key.y"),
    (44, "key.z"),
];

/// `Integer.parseInt(String)`.
pub fn java_parse_int(text: &str) -> Option<i32> {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    text.parse::<i32>().ok()
}

enum Number<'a> {
    Special(f64),
    Decimal(bool, &'a str),
}

fn java_number(text: &str) -> Option<Number<'_>> {
    let t = text.trim_matches(|c: char| c <= ' ');
    let (signed, negative, body) = match t.strip_prefix('-') {
        Some(rest) => (true, true, rest),
        None => match t.strip_prefix('+') {
            Some(rest) => (true, false, rest),
            None => (false, false, t),
        },
    };
    match body {
        // FloatingDecimal rejects a sign on NaN (`-NaN` throws).
        "NaN" if !signed => return Some(Number::Special(f64::NAN)),
        "Infinity" => {
            return Some(Number::Special(if negative {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            }));
        }
        _ => {}
    }
    let body = body.strip_suffix(['f', 'F', 'd', 'D']).unwrap_or(body);
    if body.is_empty()
        || !body
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
        || !body.chars().any(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some(Number::Decimal(negative, body))
}

/// `Double.parseDouble(String)` for decimal and special forms.
pub fn java_parse_double(text: &str) -> Option<f64> {
    match java_number(text)? {
        Number::Special(v) => Some(v),
        Number::Decimal(negative, body) => body
            .parse::<f64>()
            .ok()
            .map(|v| if negative { -v } else { v }),
    }
}

/// `Float.parseFloat(String)`.
pub fn java_parse_float(text: &str) -> Option<f32> {
    match java_number(text)? {
        Number::Special(v) => Some(v as f32),
        Number::Decimal(negative, body) => body
            .parse::<f32>()
            .ok()
            .map(|v| if negative { -v } else { v }),
    }
}

/// `String.toLowerCase(Locale.ROOT)`: the full lowercase mapping plus the
/// JDK's contextual `Final_Sigma` rule for U+03A3 (a capital sigma preceded by
/// a cased letter and not followed by one becomes the final sigma U+03C2).
pub fn to_lowercase_root(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::with_capacity(value.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == '\u{3a3}' && is_final_sigma(&chars, i) {
            out.push('\u{3c2}');
        } else {
            out.extend(c.to_lowercase());
        }
    }
    out
}

/// SpecialCasing's `Final_Sigma`: preceded by a cased letter and not followed
/// by one, ignoring case-ignorable characters.
fn is_final_sigma(chars: &[char], index: usize) -> bool {
    let preceded = chars[..index]
        .iter()
        .rev()
        .find(|&&c| !is_case_ignorable(c))
        .is_some_and(|&c| is_cased(c));
    if !preceded {
        return false;
    }
    match chars[index + 1..]
        .iter()
        .find(|&&c| !is_case_ignorable(c))
    {
        Some(&c) => !is_cased(c),
        None => true,
    }
}

/// `Character.isCased` (Unicode `Cased`: uppercase, lowercase and titlecase
/// letters).
fn is_cased(c: char) -> bool {
    c.is_uppercase() || c.is_lowercase() || c.to_lowercase().next().is_some_and(|l| l != c)
}

/// Unicode `Case_Ignorable`, approximated: the ASCII mid-letter punctuation and
/// non-ASCII combining marks, format characters and modifier symbols.
fn is_case_ignorable(c: char) -> bool {
    if c.is_ascii() {
        return matches!(c, '\'' | ':' | '.');
    }
    matches!(
        c,
        '\u{00ad}' | '\u{2018}' | '\u{2019}' | '\u{2024}' | '\u{fe52}' | '\u{ff07}' | '\u{ff0e}'
    ) || (!c.is_alphabetic() && !c.is_numeric() && !c.is_whitespace() && !c.is_control())
}

/// `OPTIONS` fixers of 1.21.5 from `version` up to the current data version:
/// each fixer `V` applies when `version < V`.
pub fn update(raw: &mut Raw, version: i32) -> Result<(), FixFailed> {
    if version < 505 {
        raw.insert("useVbo".into(), "true".into());
    }
    if version < 816
        && let Some(lang) = raw.get_mut("lang")
    {
        *lang = to_lowercase_root(lang);
    }
    if version < 1344 {
        let keys: Vec<String> = raw
            .keys()
            .filter(|k| k.starts_with("key_"))
            .cloned()
            .collect();
        for key in keys {
            let old = java_parse_int(&raw[&key]).ok_or(FixFailed)?;
            let name = if old < 0 {
                match old.wrapping_add(100) {
                    0 => "key.mouse.left".to_owned(),
                    1 => "key.mouse.right".to_owned(),
                    2 => "key.mouse.middle".to_owned(),
                    button => format!("key.mouse.{}", button.wrapping_add(1)),
                }
            } else {
                LWJGL3
                    .iter()
                    .find(|(v, _)| *v == old)
                    .map_or("key.unknown", |(_, n)| n)
                    .to_owned()
            };
            raw.insert(key, name);
        }
    }
    if version < 1446 {
        let keys: Vec<String> = raw
            .keys()
            .filter(|k| k.starts_with("key_"))
            .cloned()
            .collect();
        for key in keys {
            let old = raw[&key].clone();
            if !old.starts_with("key.mouse") && !old.starts_with("scancode.") {
                // substring(4) on a shorter value throws (UTF-16 code units).
                let units: Vec<u16> = old.encode_utf16().collect();
                if units.len() < 4 {
                    return Err(FixFailed);
                }
                let rest = String::from_utf16_lossy(&units[4..]);
                raw.insert(key, format!("key.keyboard.{rest}"));
            }
        }
    }
    if version < 1936
        && let Some(opacity) = raw.get("chatOpacity")
    {
        let background = java_parse_double(opacity).map_or(0.5, |v| (0.9 * v + 0.1) / 2.0);
        raw.insert(
            "textBackgroundOpacity".into(),
            crate::java_text::double_to_string(background),
        );
    }
    if version < 2558
        && let Some(v) = raw.remove("key_key.swapHands")
    {
        raw.insert("key_key.swapOffhand".into(), v);
    }
    if version < 3201 {
        for key in ["resourcePacks", "incompatibleResourcePacks"] {
            if let Some(v) = raw.get_mut(key) {
                *v = v.replace("\"programer_art\"", "\"programmer_art\"");
            }
        }
    }
    if version < 3214
        && let Some(ao) = raw.get_mut("ao")
    {
        match ao.as_str() {
            "0" => *ao = "false".into(),
            "1" | "2" => *ao = "true".into(),
            _ => {}
        }
    }
    if version < 3319 {
        raw.insert("onboardAccessibility".into(), "false".into());
    }
    if version < 3943
        && let Some(v) = raw.get_mut("menuBackgroundBlurriness")
    {
        let value = java_parse_float(v).map_or(5, |d| ((d * 10.0) + 0.5).floor() as i32);
        *v = value.to_string();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(pairs: &[(&str, &str)]) -> Raw {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn fixed(from: i32, pairs: &[(&str, &str)]) -> Raw {
        let mut r = raw(pairs);
        update(&mut r, from).expect("fixers succeed");
        r
    }

    fn get<'a>(raw: &'a Raw, key: &str) -> Option<&'a str> {
        raw.get(key).map(String::as_str)
    }

    #[test]
    fn force_vbo_505_sets_use_vbo_before_505() {
        let out = fixed(504, &[("useVbo", "false")]);
        assert_eq!(get(&out, "useVbo"), Some("true"));
        let out = fixed(504, &[]);
        assert_eq!(get(&out, "useVbo"), Some("true"));
        let out = fixed(505, &[("useVbo", "false")]);
        assert_eq!(get(&out, "useVbo"), Some("false"));
    }

    #[test]
    fn language_lowercase_816_runs_before_816_only() {
        let out = fixed(815, &[("lang", "EN_US")]);
        assert_eq!(get(&out, "lang"), Some("en_us"));
        let out = fixed(816, &[("lang", "EN_US")]);
        assert_eq!(get(&out, "lang"), Some("EN_US"));
        let out = fixed(815, &[]);
        assert_eq!(get(&out, "lang"), None);
        // Only the 3319 fixer still adds a key at these versions.
        assert_eq!(get(&out, "onboardAccessibility"), Some("false"));
    }

    #[test]
    fn lowercase_root_matches_jdk_final_sigma() {
        assert_eq!(to_lowercase_root("ΟΔΥΣΣΕΥΣ"), "οδυσσευς");
        assert_eq!(to_lowercase_root("ΣΑ"), "σα");
        assert_eq!(to_lowercase_root("Σ"), "σ");
        assert_eq!(to_lowercase_root("ΑΣ."), "ας.");
        assert_eq!(to_lowercase_root("ΑΣ'Α"), "ασ'α");
        assert_eq!(to_lowercase_root("İ_TR"), "i\u{307}_tr");
        assert_eq!(to_lowercase_root("ß_Ü"), "ß_ü");
    }

    #[test]
    fn key_fixer_1344_maps_glfw_codes_mouse_buttons_and_rejects_bad_ints() {
        let out = fixed(
            1343,
            &[
                ("key_key.forward", "17"),
                ("key_key.attack", "-100"),
                ("key_key.use", "-99"),
                ("key_key.pickItem", "-98"),
                ("key_key.jump", "-95"),
                ("key_key.left", "99999"),
                ("other", "x"),
            ],
        );
        assert_eq!(get(&out, "key_key.forward"), Some("key.keyboard.w"));
        assert_eq!(get(&out, "key_key.attack"), Some("key.mouse.left"));
        assert_eq!(get(&out, "key_key.use"), Some("key.mouse.right"));
        assert_eq!(get(&out, "key_key.pickItem"), Some("key.mouse.middle"));
        assert_eq!(get(&out, "key_key.jump"), Some("key.mouse.6"));
        assert_eq!(get(&out, "key_key.left"), Some("key.keyboard.unknown"));
        assert_eq!(get(&out, "other"), Some("x"));
        let mut r = raw(&[("key_key.forward", "abc")]);
        assert!(update(&mut r, 1343).is_err());
    }

    #[test]
    fn key_translation_fixer_1446_uses_utf16_units() {
        let out = fixed(
            1445,
            &[
                ("key_key.forward", "key.w"),
                ("key_key.attack", "key.mouse.left"),
                ("key_key.use", "scancode.17"),
            ],
        );
        assert_eq!(get(&out, "key_key.forward"), Some("key.keyboard.w"));
        assert_eq!(get(&out, "key_key.attack"), Some("key.mouse.left"));
        assert_eq!(get(&out, "key_key.use"), Some("scancode.17"));
        let mut r = raw(&[("key_key.forward", "key")]);
        assert!(update(&mut r, 1445).is_err());
        let out = fixed(1445, &[("key_key.forward", "key.")]);
        assert_eq!(get(&out, "key_key.forward"), Some("key.keyboard."));
        // A surrogate pair counts as two UTF-16 units: "😀ab" is four units.
        let out = fixed(1445, &[("key_key.forward", "\u{1F600}ab")]);
        assert_eq!(get(&out, "key_key.forward"), Some("key.keyboard."));
        let out = fixed(1446, &[("key_key.forward", "key.w")]);
        assert_eq!(get(&out, "key_key.forward"), Some("key.w"));
    }

    #[test]
    fn chat_opacity_1936_computes_text_background_opacity() {
        for (opacity, expected) in [
            ("abc", "0.5"),
            ("0", "0.05"),
            ("0.4", "0.23000000000000004"),
        ] {
            let out = fixed(1935, &[("chatOpacity", opacity)]);
            assert_eq!(get(&out, "textBackgroundOpacity"), Some(expected), "{opacity}");
            assert_eq!(get(&out, "chatOpacity"), Some(opacity));
        }
        let out = fixed(1936, &[("chatOpacity", "0.4")]);
        assert_eq!(get(&out, "textBackgroundOpacity"), None);
        assert_eq!(get(&out, "chatOpacity"), Some("0.4"));
    }

    #[test]
    fn swap_hands_2558_renames_the_key_before_2558_only() {
        let out = fixed(2557, &[("key_key.swapHands", "key.keyboard.f")]);
        assert_eq!(get(&out, "key_key.swapOffhand"), Some("key.keyboard.f"));
        assert_eq!(get(&out, "key_key.swapHands"), None);
        let out = fixed(2558, &[("key_key.swapHands", "key.keyboard.f")]);
        assert_eq!(get(&out, "key_key.swapHands"), Some("key.keyboard.f"));
        assert_eq!(get(&out, "key_key.swapOffhand"), None);
        let out = fixed(2557, &[("key_key.swapOffhand", "key.keyboard.g")]);
        assert_eq!(get(&out, "key_key.swapOffhand"), Some("key.keyboard.g"));
    }

    #[test]
    fn programmer_art_3201_renames_both_resource_pack_lists() {
        let out = fixed(
            3200,
            &[
                ("resourcePacks", "[\"programer_art\"]"),
                ("incompatibleResourcePacks", "[\"programer_art\",\"x\"]"),
            ],
        );
        assert_eq!(get(&out, "resourcePacks"), Some("[\"programmer_art\"]"));
        assert_eq!(get(&out, "incompatibleResourcePacks"), Some("[\"programmer_art\",\"x\"]"));
        let out = fixed(3201, &[("resourcePacks", "[\"programer_art\"]")]);
        assert_eq!(get(&out, "resourcePacks"), Some("[\"programer_art\"]"));
    }

    #[test]
    fn ao_3214_maps_zero_one_two_and_leaves_other_values() {
        for (ao, expected) in [
            ("0", Some("false")),
            ("1", Some("true")),
            ("2", Some("true")),
            ("3", Some("3")),
        ] {
            let out = fixed(3213, &[("ao", ao)]);
            assert_eq!(get(&out, "ao"), expected, "{ao}");
        }
        let out = fixed(3213, &[]);
        assert_eq!(get(&out, "ao"), None);
        let out = fixed(3214, &[("ao", "2")]);
        assert_eq!(get(&out, "ao"), Some("2"));
    }

    #[test]
    fn onboarding_3319_sets_onboard_accessibility_false() {
        let out = fixed(3318, &[("onboardAccessibility", "true")]);
        assert_eq!(out, raw(&[("onboardAccessibility", "false")]));
        let out = fixed(3318, &[]);
        assert_eq!(out, raw(&[("onboardAccessibility", "false")]));
        let out = fixed(3319, &[("onboardAccessibility", "true")]);
        assert_eq!(out, raw(&[("onboardAccessibility", "true")]));
    }

    #[test]
    fn menu_background_blurriness_3943_rounds_float_times_ten() {
        for (input, expected) in [
            ("0.5", "5"),
            ("0.35", "4"),
            ("0.25", "3"),
            ("abc", "5"),
            ("NaN", "0"),
            ("Infinity", "2147483647"),
            ("-Infinity", "-2147483648"),
        ] {
            let out = fixed(3942, &[("menuBackgroundBlurriness", input)]);
            assert_eq!(get(&out, "menuBackgroundBlurriness"), Some(expected), "{input}");
        }
        let out = fixed(3942, &[]);
        assert_eq!(get(&out, "menuBackgroundBlurriness"), None);
        let out = fixed(3943, &[("menuBackgroundBlurriness", "0.5")]);
        assert_eq!(get(&out, "menuBackgroundBlurriness"), Some("0.5"));
    }

    #[test]
    fn full_chain_from_zero_runs_only_the_1215_fixers() {
        let mut out = raw(&[
            ("useVbo", "false"),
            ("lang", "EN_US"),
            ("key_key.forward", "17"),
            ("key_key.attack", "-100"),
            ("chatOpacity", "abc"),
            ("fancyGraphics", "true"),
            ("key_key.swapHands", "33"),
            ("resourcePacks", "[\"programer_art\"]"),
            ("incompatibleResourcePacks", "[\"programer_art\",\"x\"]"),
            ("ao", "2"),
            ("onboardAccessibility", "true"),
            ("menuBackgroundBlurriness", "0.25"),
        ]);
        update(&mut out, 0).unwrap();
        let expected = raw(&[
            ("useVbo", "true"),
            ("lang", "en_us"),
            ("key_key.forward", "key.keyboard.w"),
            ("key_key.attack", "key.mouse.left"),
            ("chatOpacity", "abc"),
            ("textBackgroundOpacity", "0.5"),
            ("fancyGraphics", "true"),
            ("key_key.swapOffhand", "key.keyboard.f"),
            ("resourcePacks", "[\"programmer_art\"]"),
            ("incompatibleResourcePacks", "[\"programmer_art\",\"x\"]"),
            ("ao", "true"),
            ("onboardAccessibility", "false"),
            ("menuBackgroundBlurriness", "3"),
        ]);
        assert_eq!(out, expected);
        for gone in [
            "graphicsMode",
            "cutoutLeaves",
            "weatherRadius",
            "vignette",
            "improvedTransparency",
            "graphicsPreset",
            "musicToast",
            "preferredGraphicsBackend",
        ] {
            assert!(!out.contains_key(gone), "{gone}");
        }
    }

    #[test]
    fn current_data_version_runs_no_fixer() {
        let input = raw(&[
            ("useVbo", "false"),
            ("lang", "EN_US"),
            ("key_key.forward", "17"),
            ("key_key.swapHands", "33"),
            ("menuBackgroundBlurriness", "0.25"),
        ]);
        let mut out = input.clone();
        update(&mut out, 4325).unwrap();
        assert_eq!(out, input);
    }
}
