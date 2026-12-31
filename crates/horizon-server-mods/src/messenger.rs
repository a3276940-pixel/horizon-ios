//! Carpet's `Messenger` (carpet 1.4.169, `carpet.utils.Messenger`): chat lines written as
//! a list of "style text" strings, where a string starting with `!`, `?`, `&`, `@` or `^`
//! adds a click or hover event to the component before it. Ported here as plain data so
//! the game's glue can turn a [`Message`] into its own text type.
//!
//! Style letters (first word of a string, any of them): `i` italic, `s` strikethrough,
//! `u` underline, `b` bold, `o` obfuscated, and the colour (the last letter found wins, in
//! the order `w y m r c l t f g d p n q e v k`): white, yellow, light purple, red, aqua,
//! green, blue, dark gray, gray, gold, dark purple, dark red, dark aqua, dark green, dark
//! blue, black; `#rrggbb` an RGB colour. The base style is white.

/// ChatFormatting colours used by Carpet, as 0xRRGGBB.
pub mod color {
    pub const BLACK: u32 = 0x000000;
    pub const DARK_BLUE: u32 = 0x0000AA;
    pub const DARK_GREEN: u32 = 0x00AA00;
    pub const DARK_AQUA: u32 = 0x00AAAA;
    pub const DARK_RED: u32 = 0xAA0000;
    pub const DARK_PURPLE: u32 = 0xAA00AA;
    pub const GOLD: u32 = 0xFFAA00;
    pub const GRAY: u32 = 0xAAAAAA;
    pub const DARK_GRAY: u32 = 0x555555;
    pub const BLUE: u32 = 0x5555FF;
    pub const GREEN: u32 = 0x55FF55;
    pub const AQUA: u32 = 0x55FFFF;
    pub const RED: u32 = 0xFF5555;
    pub const LIGHT_PURPLE: u32 = 0xFF55FF;
    pub const YELLOW: u32 = 0xFFFF55;
    pub const WHITE: u32 = 0xFFFFFF;
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub color: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
    pub strikethrough: bool,
    pub obfuscated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Click {
    /// `!/command`
    Run(String),
    /// `?/command`
    Suggest(String),
    /// `&text`
    Copy(String),
    /// `@url`
    Url(String),
}

/// One styled run of text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub style: Style,
    pub click: Option<Click>,
    pub hover: Option<Message>,
}

/// One chat line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message(pub Vec<Piece>);

impl Message {
    /// The text without styles.
    pub fn plain(&self) -> String {
        self.0.iter().map(|p| p.text.as_str()).collect()
    }
}

/// An argument of [`c`]: a "style text" string or an already built message.
#[derive(Clone, Debug)]
pub enum Field {
    S(String),
    M(Message),
}
impl From<&str> for Field {
    fn from(s: &str) -> Self {
        Field::S(s.to_owned())
    }
}
impl From<String> for Field {
    fn from(s: String) -> Self {
        Field::S(s)
    }
}
impl From<Message> for Field {
    fn from(m: Message) -> Self {
        Field::M(m)
    }
}

/// `Messenger.parseStyle`: the white base style with each letter of `desc` applied, in
/// Carpet's order (so the last colour letter present wins).
pub fn parse_style(desc: &str) -> Style {
    let mut s = Style {
        color: Some(color::WHITE),
        ..Style::default()
    };
    s.italic = desc.contains('i');
    s.strikethrough = desc.contains('s');
    s.underlined = desc.contains('u');
    s.bold = desc.contains('b');
    s.obfuscated = desc.contains('o');
    for (code, c) in [
        ('w', color::WHITE),
        ('y', color::YELLOW),
        ('m', color::LIGHT_PURPLE),
        ('r', color::RED),
        ('c', color::AQUA),
        ('l', color::GREEN),
        ('t', color::BLUE),
        ('f', color::DARK_GRAY),
        ('g', color::GRAY),
        ('d', color::GOLD),
        ('p', color::DARK_PURPLE),
        ('n', color::DARK_RED),
        ('q', color::DARK_AQUA),
        ('e', color::DARK_GREEN),
        ('v', color::DARK_BLUE),
        ('k', color::BLACK),
    ] {
        if desc.contains(code) {
            s.color = Some(c);
        }
    }
    // The `#rrggbb` colour: Carpet's regex finds it anywhere in the descriptor.
    if let Some(at) = desc.find('#')
        && let Some(hex) = desc.get(at + 1..at + 7)
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
        && let Ok(rgb) = u32::from_str_radix(hex, 16)
    {
        s.color = Some(rgb);
    }
    s
}

/// `Messenger.c`: builds a line from fields. A string is `"<style> <text>"` (a string
/// starting with a space is white); one starting with `!`/`?`/`&`/`@`/`^` modifies the field
/// before it (run command, suggest command, copy, open url, hover text).
pub fn c<I>(fields: I) -> Message
where
    I: IntoIterator,
    I::Item: Into<Field>,
{
    let mut out: Vec<Piece> = Vec::new();
    // The pieces of the previous field, as a range of `out`.
    let mut previous: Option<(usize, usize)> = None;
    for field in fields {
        match field.into() {
            Field::M(m) => {
                let start = out.len();
                out.extend(m.0);
                previous = Some((start, out.len()));
            }
            Field::S(text) => {
                if text.is_empty() {
                    let start = out.len();
                    out.push(Piece {
                        text: String::new(),
                        style: Style::default(),
                        click: None,
                        hover: None,
                    });
                    previous = Some((start, out.len()));
                    continue;
                }
                let message = if text.starts_with(char::is_whitespace) {
                    format!("w{text}")
                } else {
                    text
                };
                let (desc, rest) = match message.find(' ') {
                    Some(at) => (&message[..at], &message[at + 1..]),
                    None => (message.as_str(), ""),
                };
                let first = desc.chars().next().unwrap_or(' ');
                if let (Some((from, to)), true) = (previous, "!&?@^".contains(first)) {
                    let tail = &message[first.len_utf8()..];
                    for piece in &mut out[from..to] {
                        match first {
                            '!' => piece.click = Some(Click::Run(tail.to_owned())),
                            '&' => piece.click = Some(Click::Copy(tail.to_owned())),
                            '?' => piece.click = Some(Click::Suggest(tail.to_owned())),
                            '@' => piece.click = Some(Click::Url(tail.to_owned())),
                            _ => piece.hover = Some(c([tail])),
                        }
                    }
                } else {
                    let start = out.len();
                    out.push(Piece {
                        text: rest.to_owned(),
                        style: parse_style(desc),
                        click: None,
                        hover: None,
                    });
                    previous = Some((start, out.len()));
                }
            }
        }
    }
    Message(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_and_events() {
        let m = c(["wb Title ", "!/carpet x", "^g refresh"]);
        assert_eq!(m.0.len(), 1);
        let p = &m.0[0];
        assert_eq!(p.text, "Title ");
        assert_eq!(p.style.color, Some(color::WHITE));
        assert!(p.style.bold);
        assert_eq!(p.click, Some(Click::Run("/carpet x".into())));
        assert_eq!(p.hover.as_ref().unwrap().plain(), "refresh");
        assert_eq!(
            p.hover.as_ref().unwrap().0[0].style.color,
            Some(color::GRAY)
        );
    }

    #[test]
    fn later_colour_wins_and_space_text() {
        // "gu": gray underlined; "w  " is white text of one space.
        let m = c(["gu [true]", "w  "]);
        assert!(m.0[0].style.underlined);
        assert_eq!(m.0[0].style.color, Some(color::GRAY));
        assert_eq!(m.0[1].text, " ");
        // Colours are applied in table order: `e` (dark green) after `y` (yellow).
        assert_eq!(parse_style("ye").color, Some(color::DARK_GREEN));
    }
}
