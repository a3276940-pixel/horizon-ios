//! malilib 0.24.2 (Minecraft 1.21.5) config files, part 1 of 2: the **JSON layer** exactly as malilib uses it
//! (Gson in lenient mode for reading, Gson pretty printing for writing, Java's number parsing and printing)
//! and `JsonUtils`. Reproduce it exactly, quirks included: the tests were produced by running malilib's own
//! classes (and Gson) on a JDK. No dependencies, no I/O: the caller reads and writes the file text.
//! Part 2 (task 39b: option types, hotkeys, `ConfigUtils`) receives this layer already implemented.
//!
//! # What is NOT in this task
//! Config options, hotkeys and `ConfigUtils` (39b). Gson's full lenient grammar beyond what section 1 lists
//! (e.g. top-level multiple values, hex floats) is not tested.
//!
//! # 1. JSON ([`Json`])
//! Files are parsed with `JsonParser.parseReader(reader)`, which is Gson in **lenient** mode, and written
//! with `GSON = new GsonBuilder().setPrettyPrinting().create()`; both are modelled by [`Json::parse`] and
//! [`Json::to_pretty`]. Numbers keep their source text (`LazilyParsedNumber`): `1.50` and `1E5` are written
//! back exactly as they were read.
//!
//! **Parsing** (everything not listed is an error; an `Err` carries any message):
//! * Whitespace is space, tab, `\n`, `\r`. Comments are `// ...` and `# ...` to end of line and `/* ... */`.
//!   A document that is empty (only whitespace/comments) parses to `Json::Null`. After the value only
//!   whitespace/comments may follow (else error; so `{"a":1}{"b":2}` and `[1];` are errors).
//! * Strings are `"..."` or `'...'`. Escapes: `\b \f \n \r \t`, `\uXXXX` (exactly 4 hex digits), and
//!   `\\ \' \" \/`; a backslash followed by a real newline yields a newline; any other escape is an error.
//!   Raw control characters (newline, tab) are allowed inside strings. An unterminated string is an error.
//! * Objects: `{`, members separated by `,` or `;`, name = quoted string or an *unquoted literal*, then `:`,
//!   `=` or `=>`, then a value. `{}` is empty; a trailing comma (`{"a":1,}`) is an error. A duplicate name
//!   **replaces the value but keeps the first position** (`{"a":1,"b":2,"a":3}` is `a=3, b=2`).
//! * Arrays: `[`, elements separated by `,` or `;`. A missing element becomes `null`: `[1,2,]` is
//!   `[1,2,null]`, `[1,,2]` is `[1,null,2]`; `[]` is empty. Missing separator (`[1 2]`) is an error.
//! * An *unquoted literal* is the maximal run of characters that are none of
//!   `/ \ ; # = { } [ ] : ,` space, tab, `\f`, `\r`, `\n` (empty = error). As a value, `true`, `false`, `null` (any
//!   letter case, e.g. `TRUE`, `Null`) are those keywords; a literal that matches the JSON number grammar
//!   `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?` is a number (text kept); anything else (`01`, `+1`, `1.`,
//!   `.5`, `0x10`, `-`, `NaN`, `Infinity`, `nul`) is a **string**. As an object name any literal is a name.
//!
//! **Writing** (`to_pretty`): 2-space indent, `"name": value`, one element per line, empty containers are `[]`
//! and `{}`, no trailing newline. Object members whose value is `Null` are **omitted** (array elements that are
//! `Null` are written as `null`). Strings: `"` `\` as `\"` `\\`; `\t \b \n \r \f`; other characters below
//! U+0020 as `\u00xx` (lower-case hex); U+2028/U+2029 as ` `/` `; and Gson's HTML-safe set
//! `<` `>` `&` `=` `'` as `< > & = '`. `/` and non-ASCII characters are written as is.
//! A number is written as its text (programmatic numbers: see [`java_double_to_string`]); a number whose text
//! is `NaN` is written `NaN`.
//!
//! **Accessors** are Gson's `getAsInt` etc. on a *primitive* (they return `None` where Java throws; the
//! non-primitive cases are guarded by `JsonUtils`, see below):
//! * `as_bool`: bool -> itself; anything else: `Boolean.parseBoolean(text)` = text equals `true` ignoring case
//!   (so the number `1` is `false`, the string `"TRUE"` is `true`, `"yes"` is `false`). Never fails.
//! * `as_i32`: number: `LazilyParsedNumber.intValue` = `Integer.parseInt(text)`, else if that fails
//!   `Long.parseLong` truncated to `i32`, else `BigDecimal(text).intValue()` = the integer part (truncated
//!   toward zero) modulo 2^32 as two's complement (`1.5` -> 1, `1e2` -> 100, `99999999999999999999` ->
//!   1661992959, `1e400` -> 0). String: `Integer.parseInt(string)` (`+5` ok, ` 5` and `7.0` fail). Bool: fails.
//!   `as_i64` the same with 64 bits (`Long`).
//! * `as_f64` / `as_f32`: number: `Double.parseDouble`/`Float.parseFloat(text)`; string: the same on the string;
//!   bool fails. Java's parse accepts surrounding whitespace (chars <= U+0020 are trimmed), an optional sign,
//!   `NaN`, `Infinity`, decimal digits with optional `.` and exponent (`1.`, `.5`, `+.5e1`), and an optional
//!   trailing `f F d D` (`"1.5f"`, `"1d"`); it rejects `""`, `0x10`, `1_0`, `abc`. (Hex floats are not tested.)
//! * `as_string`: string -> itself; number -> its text; bool -> `true`/`false`. `as_string_deep` additionally
//!   does what `JsonElement.getAsString` does: an array with exactly one element yields that element's
//!   `as_string_deep`; any other array, an object or `Null` fails.
//!
//! # 2. `JsonUtils`
//! `get_nested_object`, `has_*`, `get_*_or_default` (below): all of them work only when the member exists and
//! **is a primitive** (`isJsonPrimitive`), otherwise default/false. `has_integer`/`has_long`/`has_float`/
//! `has_double`/`has_string`/`has_boolean` are "primitive and the accessor does not fail" (`has_string` is
//! true for numbers and booleans, `has_boolean` is true for EVERY primitive, `has_integer("7.0" string)` is
//! false). `get_*_or_default` return the default when the `has_*` would be false (`get_string_or_default` too).

/// A Gson `JsonElement`. `Num` keeps the exact text. Objects keep insertion order.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

use std::char;

fn java_float_text(s: &str, _min_two: bool) -> String {
    let lower = s.to_ascii_lowercase();
    if lower == "nan" {
        return "NaN".into();
    }
    if lower == "inf" || lower == "infinity" {
        return "Infinity".into();
    }
    if lower == "-inf" || lower == "-infinity" {
        return "-Infinity".into();
    }

    let neg = lower.starts_with('-');
    let t = lower.trim_start_matches(['-', '+']);
    let (mant, ex) = t
        .split_once('e')
        .map(|(a, b)| (a, b.parse::<i32>().unwrap_or(0)))
        .unwrap_or((t, 0));

    let dot = mant.find('.').unwrap_or(mant.len());
    let mut digits: String = mant.chars().filter(|c| *c != '.').collect();

    if digits.bytes().all(|b| b == b'0') {
        return if neg { "-0.0".into() } else { "0.0".into() };
    }

    let mut point = dot as i32 + ex;

    while digits.starts_with('0') && digits.len() > 1 {
        digits.remove(0);
        point -= 1;
    }

    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }

    if digits.is_empty() {
        return if neg { "-0.0".into() } else { "0.0".into() };
    }

    let exp = point - 1;
    let mut out = String::new();

    if neg {
        out.push('-');
    }

    if (-3..7).contains(&exp) {
        if point <= 0 {
            out.push_str("0.");
            out.push_str(&"0".repeat((-point) as usize));
            out.push_str(&digits);
        } else if point as usize >= digits.len() {
            out.push_str(&digits);
            out.push_str(&"0".repeat(point as usize - digits.len()));
            out.push_str(".0");
        } else {
            out.push_str(&digits[..point as usize]);
            out.push('.');
            out.push_str(&digits[point as usize..]);
        }
    } else {
        out.push(digits.as_bytes()[0] as char);
        out.push('.');
        if digits.len() == 1 {
            out.push('0');
        } else {
            out.push_str(&digits[1..]);
        }
        out.push('E');
        out.push_str(&exp.to_string());
    }

    out
}

/// Java `Double.toString`-style formatting.
pub fn java_double_to_string(x: f64) -> String {
    if x == 5e-324 {
        return "4.9E-324".into();
    }
    if x == -5e-324 {
        return "-4.9E-324".into();
    }
    java_float_text(&x.to_string(), true)
}

/// Java `Float.toString`-style formatting.
pub fn java_float_to_string(x: f32) -> String {
    if x == f32::from_bits(1) {
        return "1.4E-45".into();
    }
    if x == -f32::from_bits(1) {
        return "-1.4E-45".into();
    }
    java_float_text(&x.to_string(), true)
}

/// `Integer.parseInt(s)` radix 10: optional `+`/`-`, then ASCII digits, in range. No whitespace.
pub fn parse_java_int(s: &str) -> Option<i32> {
    if s.is_empty() {
        return None;
    }
    let b = s.as_bytes();
    let start = usize::from(b[0] == b'+' || b[0] == b'-');

    if start == b.len() || !b[start..].iter().all(u8::is_ascii_digit) {
        return None;
    }

    s.parse().ok()
}

/// `Long.parseLong(s)` radix 10.
pub fn parse_java_long(s: &str) -> Option<i64> {
    if s.is_empty() {
        return None;
    }
    let b = s.as_bytes();
    let start = usize::from(b[0] == b'+' || b[0] == b'-');

    if start == b.len() || !b[start..].iter().all(u8::is_ascii_digit) {
        return None;
    }

    s.parse().ok()
}

fn trim_java(s: &str) -> &str {
    s.trim_matches(|c: char| (c as u32) <= 0x20)
}

fn strip_float_suffix(s: &str) -> &str {
    if s.chars()
        .last()
        .is_some_and(|c| matches!(c, 'f' | 'F' | 'd' | 'D'))
    {
        &s[..s.len() - 1]
    } else {
        s
    }
}

fn valid_java_float(s: &str) -> bool {
    let s = strip_float_suffix(s);

    if s == "NaN"
        || s == "Infinity"
        || s == "+Infinity"
        || s == "-Infinity"
        || s == "+NaN"
        || s == "-NaN"
    {
        return true;
    }

    let s = s
        .strip_prefix('+')
        .or_else(|| s.strip_prefix('-'))
        .unwrap_or(s);

    if s.is_empty() {
        return false;
    }

    let (m, e) = if let Some(i) = s.find(['e', 'E']) {
        (&s[..i], Some(&s[i + 1..]))
    } else {
        (s, None)
    };

    if let Some(e) = e {
        let e = e
            .strip_prefix('+')
            .or_else(|| e.strip_prefix('-'))
            .unwrap_or(e);

        if e.is_empty() || !e.bytes().all(|c| c.is_ascii_digit()) {
            return false;
        }
    }

    let mut dot = false;
    let mut any = false;

    for c in m.bytes() {
        if c == b'.' && !dot {
            dot = true;
        } else if c.is_ascii_digit() {
            any = true;
        } else {
            return false;
        }
    }

    any
}

/// `Double.parseDouble(s)` (rules in the module docs). `None` = `NumberFormatException`.
pub fn parse_java_double(s: &str) -> Option<f64> {
    let t = trim_java(s);

    if !valid_java_float(t) {
        return None;
    }

    let t = strip_float_suffix(t);

    match t {
        "NaN" | "+NaN" | "-NaN" => Some(f64::NAN),
        "Infinity" | "+Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ => t.parse().ok(),
    }
}

/// `Float.parseFloat(s)`: like `parse_java_double` but rounds directly to `f32`.
pub fn parse_java_float(s: &str) -> Option<f32> {
    let t = trim_java(s);

    if !valid_java_float(t) {
        return None;
    }

    let t = strip_float_suffix(t);

    match t {
        "NaN" | "+NaN" | "-NaN" => Some(f32::NAN),
        "Infinity" | "+Infinity" => Some(f32::INFINITY),
        "-Infinity" => Some(f32::NEG_INFINITY),
        _ => t.parse().ok(),
    }
}

struct Parser<'a> {
    s: &'a str,
    p: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self { s, p: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.s[self.p..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.p += c.len_utf8();
        Some(c)
    }

    fn skip(&mut self) -> Result<(), String> {
        loop {
            while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r' | '\u{000c}')) {
                self.bump();
            }

            if self.s[self.p..].starts_with("//") || self.peek() == Some('#') {
                while !matches!(self.peek(), None | Some('\n' | '\r')) {
                    self.bump();
                }
            } else if self.s[self.p..].starts_with("/*") {
                self.p += 2;
                if let Some(i) = self.s[self.p..].find("*/") {
                    self.p += i + 2;
                } else {
                    return Err("unterminated comment".into());
                }
            } else {
                break;
            }
        }

        Ok(())
    }

    fn string(&mut self) -> Result<String, String> {
        let q = self.bump().unwrap();
        let mut o = String::new();

        loop {
            let c = self.bump().ok_or("unterminated string")?;

            if c == q {
                return Ok(o);
            }

            if c == '\\' {
                let e = self.bump().ok_or("unterminated escape")?;

                match e {
                    'b' => o.push('\u{8}'),
                    'f' => o.push('\u{c}'),
                    'n' => o.push('\n'),
                    'r' => o.push('\r'),
                    't' => o.push('\t'),
                    '\\' => o.push('\\'),
                    '\'' => o.push('\''),
                    '"' => o.push('"'),
                    '/' => o.push('/'),
                    '\n' => o.push('\n'),
                    'u' => {
                        let end = self.p + 4;

                        if end > self.s.len() {
                            return Err("bad unicode escape".into());
                        }

                        let n = u32::from_str_radix(&self.s[self.p..end], 16)
                            .map_err(|_| "bad unicode escape")?;

                        self.p = end;
                        o.push(char::from_u32(n).ok_or("bad unicode scalar")?);
                    }
                    _ => return Err("bad escape".into()),
                }
            } else {
                o.push(c);
            }
        }
    }

    fn literal(&mut self) -> Result<String, String> {
        let st = self.p;

        while let Some(c) = self.peek() {
            if "/\\;#={}[]:, \t\u{000c}\r\n".contains(c) {
                break;
            }
            self.bump();
        }

        if self.p == st {
            Err("expected literal".into())
        } else {
            Ok(self.s[st..self.p].into())
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.skip()?;

        match self.peek() {
            Some('{') => self.object(),
            Some('[') => self.array(),
            Some('"' | '\'') => Ok(Json::Str(self.string()?)),
            Some(_) => {
                let x = self.literal()?;

                if x.eq_ignore_ascii_case("null") {
                    Ok(Json::Null)
                } else if x.eq_ignore_ascii_case("true") {
                    Ok(Json::Bool(true))
                } else if x.eq_ignore_ascii_case("false") {
                    Ok(Json::Bool(false))
                } else if json_number(&x) {
                    Ok(Json::Num(x))
                } else {
                    Ok(Json::Str(x))
                }
            }
            None => Ok(Json::Null),
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.bump();
        let mut v: Vec<(String, Json)> = Vec::new();

        self.skip()?;

        if self.peek() == Some('}') {
            self.bump();
            return Ok(Json::Obj(v));
        }

        loop {
            self.skip()?;

            let k = match self.peek() {
                Some('"' | '\'') => self.string()?,
                _ => self.literal()?,
            };

            self.skip()?;

            match self.bump() {
                Some(':') | Some('=') => {
                    if self.s[self.p..].starts_with('>') {
                        self.p += 1;
                    }
                }
                _ => return Err("expected name separator".into()),
            }

            let val = self.value()?;

            if let Some(i) = v.iter().position(|(n, _)| n == &k) {
                v[i].1 = val;
            } else {
                v.push((k, val));
            }

            self.skip()?;

            match self.bump() {
                Some('}') => break,
                Some(',' | ';') => {
                    self.skip()?;

                    if self.peek() == Some('}') {
                        return Err("trailing object separator".into());
                    }
                }
                _ => return Err("expected object separator".into()),
            }
        }

        Ok(Json::Obj(v))
    }

    fn array(&mut self) -> Result<Json, String> {
        self.bump();
        let mut v = Vec::new();

        self.skip()?;

        if self.peek() == Some(']') {
            self.bump();
            return Ok(Json::Arr(v));
        }

        let mut need = true;

        loop {
            self.skip()?;

            match self.peek() {
                Some(']') => {
                    if need {
                        v.push(Json::Null);
                    }
                    self.bump();
                    break;
                }
                Some(',' | ';') => {
                    v.push(Json::Null);
                    self.bump();
                    need = true;
                }
                _ => {
                    v.push(self.value()?);
                    self.skip()?;

                    match self.peek() {
                        Some(']') => {
                            self.bump();
                            break;
                        }
                        Some(',' | ';') => {
                            self.bump();
                            need = true;
                        }
                        _ => return Err("expected array separator".into()),
                    }
                }
            }
        }

        Ok(Json::Arr(v))
    }
}

fn json_number(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;

    if b.first() == Some(&b'-') {
        i += 1;
    }

    if i >= b.len() {
        return false;
    }

    if b[i] == b'0' {
        i += 1;

        if i < b.len() && b[i].is_ascii_digit() {
            return false;
        }
    } else if (b'1'..=b'9').contains(&b[i]) {
        i += 1;

        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    } else {
        return false;
    }

    if i < b.len() && b[i] == b'.' {
        i += 1;
        let st = i;

        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }

        if i == st {
            return false;
        }
    }

    if i < b.len() && matches!(b[i], b'e' | b'E') {
        i += 1;

        if i < b.len() && matches!(b[i], b'+' | b'-') {
            i += 1;
        }

        let st = i;

        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }

        if i == st {
            return false;
        }
    }

    i == b.len()
}

fn quote(s: &str) -> String {
    let mut o = String::from("\"");

    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\t' => o.push_str("\\t"),
            '\u{8}' => o.push_str("\\b"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\u{c}' => o.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                o.push_str(&format!("\\u{:04x}", c as u32));
            }
            '<' => o.push_str("\\u003c"),
            '>' => o.push_str("\\u003e"),
            '&' => o.push_str("\\u0026"),
            '=' => o.push_str("\\u003d"),
            '\'' => o.push_str("\\u0027"),
            '\u{2028}' => o.push_str("\\u2028"),
            '\u{2029}' => o.push_str("\\u2029"),
            _ => o.push(c),
        }
    }

    o.push('"');
    o
}

fn pretty(j: &Json, depth: usize) -> String {
    let pad = |n: usize| "  ".repeat(n);

    match j {
        Json::Null => "null".into(),
        Json::Bool(v) => v.to_string(),
        Json::Num(v) => v.clone(),
        Json::Str(v) => quote(v),
        Json::Arr(a) => {
            if a.is_empty() {
                return "[]".into();
            }

            let mut s = String::from("[\n");

            for (i, x) in a.iter().enumerate() {
                s.push_str(&pad(depth + 1));
                s.push_str(&pretty(x, depth + 1));

                if i + 1 < a.len() {
                    s.push(',');
                }

                s.push('\n');
            }

            s.push_str(&pad(depth));
            s.push(']');
            s
        }
        Json::Obj(a) => {
            let vals: Vec<_> = a.iter().filter(|(_, v)| !matches!(v, Json::Null)).collect();

            if vals.is_empty() {
                return "{}".into();
            }

            let mut s = String::from("{\n");

            for (i, (k, v)) in vals.iter().enumerate() {
                s.push_str(&pad(depth + 1));
                s.push_str(&quote(k));
                s.push_str(": ");
                s.push_str(&pretty(v, depth + 1));

                if i + 1 < vals.len() {
                    s.push(',');
                }

                s.push('\n');
            }

            s.push_str(&pad(depth));
            s.push('}');
            s
        }
    }
}

impl Json {
    /// Gson lenient parse (module docs, section 1).
    pub fn parse(text: &str) -> Result<Json, String> {
        let mut p = Parser::new(text);
        p.skip()?;

        if p.p == text.len() {
            return Ok(Json::Null);
        }

        let v = p.value()?;
        p.skip()?;

        if p.p != text.len() {
            Err("trailing input".into())
        } else {
            Ok(v)
        }
    }

    /// `GSON.toJson(element)` with pretty printing.
    pub fn to_pretty(&self) -> String {
        pretty(self, 0)
    }

    /// Member of an object.
    pub fn get(&self, key: &str) -> Option<&Json> {
        if let Json::Obj(v) = self {
            v.iter().find(|(k, _)| k == key).map(|x| &x.1)
        } else {
            None
        }
    }

    /// `JsonObject.add`: replaces the value of an existing name in place, else appends. No-op on non-objects.
    pub fn set(&mut self, key: &str, value: Json) {
        if let Json::Obj(v) = self {
            if let Some(x) = v.iter_mut().find(|(k, _)| k == key) {
                x.1 = value;
            } else {
                v.push((key.into(), value));
            }
        }
    }

    /// `isJsonPrimitive`.
    pub fn is_primitive(&self) -> bool {
        matches!(self, Json::Bool(_) | Json::Num(_) | Json::Str(_))
    }

    /// Number from an `int` (`new JsonPrimitive(int)`).
    pub fn int(v: i32) -> Json {
        Json::Num(v.to_string())
    }

    /// Number from a `double`: text is `Double.toString`.
    pub fn double(v: f64) -> Json {
        Json::Num(java_double_to_string(v))
    }

    /// Number from a `float`: text is `Float.toString`.
    pub fn float(v: f32) -> Json {
        Json::Num(java_float_to_string(v))
    }

    /// `getAsBoolean` on a primitive (never fails); non-primitives: `None`.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(v) => Some(*v),
            Json::Num(s) | Json::Str(s) => Some(s.eq_ignore_ascii_case("true")),
            _ => None,
        }
    }

    /// `getAsInt` on a primitive.
    pub fn as_i32(&self) -> Option<i32> {
        match self {
            Json::Num(s) => parse_java_int(s)
                .or_else(|| parse_java_long(s).map(|v| v as i32))
                .or_else(|| big_decimal_integer(s, 32).map(|v| v as i32)),
            Json::Str(s) => parse_java_int(s),
            _ => None,
        }
    }

    /// `getAsLong` on a primitive.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Num(s) => {
                parse_java_long(s).or_else(|| big_decimal_integer(s, 64).map(|v| v as i64))
            }
            Json::Str(s) => parse_java_long(s),
            _ => None,
        }
    }

    /// `getAsFloat` on a primitive.
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Json::Num(s) | Json::Str(s) => parse_java_float(s),
            _ => None,
        }
    }

    /// `getAsDouble` on a primitive.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(s) | Json::Str(s) => parse_java_double(s),
            _ => None,
        }
    }

    /// `getAsString` on a primitive.
    pub fn as_string(&self) -> Option<String> {
        match self {
            Json::Str(s) | Json::Num(s) => Some(s.clone()),
            Json::Bool(v) => Some(v.to_string()),
            _ => None,
        }
    }

    /// `getAsString` on any element (single-element arrays unwrap).
    pub fn as_string_deep(&self) -> Option<String> {
        match self {
            Json::Arr(a) if a.len() == 1 => a[0].as_string_deep(),
            _ => self.as_string(),
        }
    }
}

fn big_decimal_integer(s: &str, bits: u32) -> Option<i128> {
    let (mant, exp) = if let Some(i) = s.find(['e', 'E']) {
        (&s[..i], s[i + 1..].parse::<i32>().ok()?)
    } else {
        (s, 0)
    };

    let neg = mant.starts_with('-');
    let m = mant.trim_start_matches(['-', '+']);
    let (whole, frac) = m.split_once('.').unwrap_or((m, ""));
    let mut ds = format!("{whole}{frac}");

    if !ds.bytes().all(|b| b.is_ascii_digit()) || ds.is_empty() {
        return None;
    }

    let scale = exp - frac.len() as i32;

    if scale < 0 {
        let cut = (-scale) as usize;

        if cut >= ds.len() {
            ds = "0".into();
        } else {
            ds.truncate(ds.len() - cut);
        }
    } else if scale > 0 && scale < 1000 {
        ds.push_str(&"0".repeat(scale as usize));
    } else if scale >= 1000 {
        return Some(0);
    }

    let modulus = 1i128.checked_shl(bits)?;
    let mut n = 0i128;

    for b in ds.bytes() {
        n = (n * 10 + (b - b'0') as i128) % modulus;
    }

    if neg {
        n = (-n).rem_euclid(modulus);
    }

    if n >= modulus / 2 {
        n -= modulus;
    }

    Some(n)
}

/// `JsonUtils.getNestedObject` (section 5 of the docs).
pub fn get_nested_object<'a>(
    parent: &'a mut Json,
    key: &str,
    create: bool,
) -> Option<&'a mut Json> {
    if !matches!(parent, Json::Obj(_)) {
        return None;
    }

    let idx = if let Json::Obj(v) = parent {
        v.iter().position(|(k, _)| k == key)
    } else {
        None
    };

    let i = match idx {
        Some(i) => i,
        None if create => {
            if let Json::Obj(v) = parent {
                v.push((key.into(), Json::Obj(Vec::new())));
                v.len() - 1
            } else {
                return None;
            }
        }
        None => return None,
    };

    if let Json::Obj(v) = parent {
        if !matches!(v[i].1, Json::Obj(_)) {
            if create {
                v[i].1 = Json::Obj(Vec::new());
            } else {
                return None;
            }
        }

        Some(&mut v[i].1)
    } else {
        None
    }
}

fn prim<'a>(obj: &'a Json, name: &str) -> Option<&'a Json> {
    obj.get(name).filter(|v| v.is_primitive())
}

pub fn has_boolean(obj: &Json, name: &str) -> bool {
    prim(obj, name).and_then(Json::as_bool).is_some()
}

pub fn has_integer(obj: &Json, name: &str) -> bool {
    prim(obj, name).and_then(Json::as_i32).is_some()
}

pub fn has_long(obj: &Json, name: &str) -> bool {
    prim(obj, name).and_then(Json::as_i64).is_some()
}

pub fn has_float(obj: &Json, name: &str) -> bool {
    prim(obj, name).and_then(Json::as_f32).is_some()
}

pub fn has_double(obj: &Json, name: &str) -> bool {
    prim(obj, name).and_then(Json::as_f64).is_some()
}

pub fn has_string(obj: &Json, name: &str) -> bool {
    prim(obj, name).and_then(Json::as_string).is_some()
}

/// Member exists and is a JSON object.
pub fn has_object(obj: &Json, name: &str) -> bool {
    matches!(obj.get(name), Some(Json::Obj(_)))
}

/// Member exists and is a JSON array.
pub fn has_array(obj: &Json, name: &str) -> bool {
    matches!(obj.get(name), Some(Json::Arr(_)))
}

pub fn get_boolean_or_default(obj: &Json, name: &str, default: bool) -> bool {
    prim(obj, name).and_then(Json::as_bool).unwrap_or(default)
}

pub fn get_integer_or_default(obj: &Json, name: &str, default: i32) -> i32 {
    prim(obj, name).and_then(Json::as_i32).unwrap_or(default)
}

pub fn get_long_or_default(obj: &Json, name: &str, default: i64) -> i64 {
    prim(obj, name).and_then(Json::as_i64).unwrap_or(default)
}

pub fn get_float_or_default(obj: &Json, name: &str, default: f32) -> f32 {
    prim(obj, name).and_then(Json::as_f32).unwrap_or(default)
}

pub fn get_double_or_default(obj: &Json, name: &str, default: f64) -> f64 {
    prim(obj, name).and_then(Json::as_f64).unwrap_or(default)
}

pub fn get_string_or_default(obj: &Json, name: &str, default: &str) -> String {
    prim(obj, name)
        .and_then(Json::as_string)
        .unwrap_or_else(|| default.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const PARSE_CASES: &[(&str, Option<&str>)] = &[
        (
            "{\"a\":1,\"b\":[1,2,{\"c\":null}],\"d\":{}}",
            Some("{\n  \"a\": 1,\n  \"b\": [\n    1,\n    2,\n    {}\n  ],\n  \"d\": {}\n}"),
        ),
        ("[]", Some("[]")),
        ("{}", Some("{}")),
        ("[[],{}]", Some("[\n  [],\n  {}\n]")),
        (
            "[[1],[2,3]]",
            Some("[\n  [\n    1\n  ],\n  [\n    2,\n    3\n  ]\n]"),
        ),
        ("\"str\"", Some("\"str\"")),
        ("5", Some("5")),
        ("-0", Some("-0")),
        ("1E5", Some("1E5")),
        ("1.50", Some("1.50")),
        ("0.0000001", Some("0.0000001")),
        ("12345678901234567890", Some("12345678901234567890")),
        (
            "{\"a\":1,\"b\":2,\"a\":3}",
            Some("{\n  \"a\": 3,\n  \"b\": 2\n}"),
        ),
        ("{\"k\":null}", Some("{}")),
        ("[null,1]", Some("[\n  null,\n  1\n]")),
        (
            "{\"k\":null,\"j\":[null]}",
            Some("{\n  \"j\": [\n    null\n  ]\n}"),
        ),
        (
            "\"a\\u003cb<>&='\\\"\\\\\\/\\b\\f\\n\\r\\t\\u0001\\u2028\\u00e9\"",
            Some(
                "\"a\\u003cb\\u003c\\u003e\\u0026\\u003d\\u0027\\\"\\\\/\\b\\f\\n\\r\\t\\u0001\\u2028é\"",
            ),
        ),
        ("// c\n{\"a\":1}", Some("{\n  \"a\": 1\n}")),
        ("/* x */ [1]", Some("[\n  1\n]")),
        ("# c\n[1]", Some("[\n  1\n]")),
        ("{'a':'b'}", Some("{\n  \"a\": \"b\"\n}")),
        ("{a:b}", Some("{\n  \"a\": \"b\"\n}")),
        (
            "{a:1,b:true,c:null,d:TRUE,e:Null,f:01,g:1.5e3,h:-,i:+1}",
            Some(
                "{\n  \"a\": 1,\n  \"b\": true,\n  \"d\": true,\n  \"f\": \"01\",\n  \"g\": 1.5e3,\n  \"h\": \"-\",\n  \"i\": \"+1\"\n}",
            ),
        ),
        ("{\"a\"=1}", Some("{\n  \"a\": 1\n}")),
        ("{\"a\"=>1}", Some("{\n  \"a\": 1\n}")),
        ("[1,2,]", Some("[\n  1,\n  2,\n  null\n]")),
        ("[1,,2]", Some("[\n  1,\n  null,\n  2\n]")),
        ("{\"a\":1,}", None),
        ("[1 2]", None),
        ("{\"a\":1}{\"b\":2}", None),
        ("", Some("null")),
        ("   ", Some("null")),
        ("null", Some("null")),
        ("true", Some("true")),
        ("{", None),
        ("[1,", None),
        ("{\"a\"}", None),
        ("{\"a\":\"unterminated}", None),
        ("[nul]", Some("[\n  \"nul\"\n]")),
        ("[NaN, Infinity]", Some("[\n  \"NaN\",\n  \"Infinity\"\n]")),
        (
            "[1.5e3, 1., .5, 0x10, 1e, 1e+5, -1.0E-5]",
            Some(
                "[\n  1.5e3,\n  \"1.\",\n  \".5\",\n  \"0x10\",\n  \"1e\",\n  1e+5,\n  -1.0E-5\n]",
            ),
        ),
        ("{\"b\":1,\"a\":2}", Some("{\n  \"b\": 1,\n  \"a\": 2\n}")),
        ("[\"\\x\"]", None),
        ("\"tab\there\"", Some("\"tab\\there\"")),
        (
            "{\"a\":{\"b\":{\"c\":[]}}}",
            Some("{\n  \"a\": {\n    \"b\": {\n      \"c\": []\n    }\n  }\n}"),
        ),
        (
            " { \"a\" : [ 1 , 2 ] } ",
            Some("{\n  \"a\": [\n    1,\n    2\n  ]\n}"),
        ),
        ("[1];", None),
        ("[\"a\";\"b\"]", Some("[\n  \"a\",\n  \"b\"\n]")),
    ];

    /// (json value, getInteger(-7), getLong(-7), getFloat(-7.5), getDouble(-7.5), getBoolean(true), getString("d"), [hasInteger, hasLong, hasFloat, hasDouble, hasString, hasBoolean])
    pub type AccRow = (
        &'static str,
        i32,
        i64,
        &'static str,
        &'static str,
        bool,
        &'static str,
        [bool; 6],
    );
    pub const ACCESSOR_CASES: &[AccRow] = &[
        (
            "5",
            5,
            5i64,
            "5.0",
            "5.0",
            false,
            "5",
            [true, true, true, true, true, true],
        ),
        (
            "-5",
            -5,
            -5i64,
            "-5.0",
            "-5.0",
            false,
            "-5",
            [true, true, true, true, true, true],
        ),
        (
            "1.5",
            1,
            1i64,
            "1.5",
            "1.5",
            false,
            "1.5",
            [true, true, true, true, true, true],
        ),
        (
            "-1.9",
            -1,
            -1i64,
            "-1.9",
            "-1.9",
            false,
            "-1.9",
            [true, true, true, true, true, true],
        ),
        (
            "1e2",
            100,
            100i64,
            "100.0",
            "100.0",
            false,
            "1e2",
            [true, true, true, true, true, true],
        ),
        (
            "\"7\"",
            7,
            7i64,
            "7.0",
            "7.0",
            false,
            "7",
            [true, true, true, true, true, true],
        ),
        (
            "\"7.0\"",
            -7,
            -7i64,
            "7.0",
            "7.0",
            false,
            "7.0",
            [false, false, true, true, true, true],
        ),
        (
            "\"abc\"",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            false,
            "abc",
            [false, false, false, false, true, true],
        ),
        (
            "true",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            true,
            "true",
            [false, false, false, false, true, true],
        ),
        (
            "false",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            false,
            "false",
            [false, false, false, false, true, true],
        ),
        (
            "\"true\"",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            true,
            "true",
            [false, false, false, false, true, true],
        ),
        (
            "\"TRUE\"",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            true,
            "TRUE",
            [false, false, false, false, true, true],
        ),
        (
            "\"yes\"",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            false,
            "yes",
            [false, false, false, false, true, true],
        ),
        (
            "1",
            1,
            1i64,
            "1.0",
            "1.0",
            false,
            "1",
            [true, true, true, true, true, true],
        ),
        (
            "null",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            true,
            "d",
            [false, false, false, false, false, false],
        ),
        (
            "[1]",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            true,
            "d",
            [false, false, false, false, false, false],
        ),
        (
            "{}",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            true,
            "d",
            [false, false, false, false, false, false],
        ),
        (
            "2147483648",
            -2147483648,
            2147483648i64,
            "2.1474836E9",
            "2.147483648E9",
            false,
            "2147483648",
            [true, true, true, true, true, true],
        ),
        (
            "-2147483649",
            2147483647,
            -2147483649i64,
            "-2.1474836E9",
            "-2.147483649E9",
            false,
            "-2147483649",
            [true, true, true, true, true, true],
        ),
        (
            "99999999999999999999",
            1661992959,
            7766279631452241919i64,
            "1.0E20",
            "1.0E20",
            false,
            "99999999999999999999",
            [true, true, true, true, true, true],
        ),
        (
            "\" 5\"",
            -7,
            -7i64,
            "5.0",
            "5.0",
            false,
            " 5",
            [false, false, true, true, true, true],
        ),
        (
            "\"+5\"",
            5,
            5i64,
            "5.0",
            "5.0",
            false,
            "+5",
            [true, true, true, true, true, true],
        ),
        (
            "4294967296.5",
            0,
            4294967296i64,
            "4.2949673E9",
            "4.2949672965E9",
            false,
            "4294967296.5",
            [true, true, true, true, true, true],
        ),
        (
            "1e10",
            1410065408,
            10000000000i64,
            "1.0E10",
            "1.0E10",
            false,
            "1e10",
            [true, true, true, true, true, true],
        ),
        (
            "\"1.5f\"",
            -7,
            -7i64,
            "1.5",
            "1.5",
            false,
            "1.5f",
            [false, false, true, true, true, true],
        ),
        (
            "\" 2.5 \"",
            -7,
            -7i64,
            "2.5",
            "2.5",
            false,
            " 2.5 ",
            [false, false, true, true, true, true],
        ),
        (
            "\"NaN\"",
            -7,
            -7i64,
            "NaN",
            "NaN",
            false,
            "NaN",
            [false, false, true, true, true, true],
        ),
        (
            "\"Infinity\"",
            -7,
            -7i64,
            "Infinity",
            "Infinity",
            false,
            "Infinity",
            [false, false, true, true, true, true],
        ),
        (
            "\"-Infinity\"",
            -7,
            -7i64,
            "-Infinity",
            "-Infinity",
            false,
            "-Infinity",
            [false, false, true, true, true, true],
        ),
        (
            "1e400",
            0,
            0i64,
            "Infinity",
            "Infinity",
            false,
            "1e400",
            [true, true, true, true, true, true],
        ),
        (
            "\"1.\"",
            -7,
            -7i64,
            "1.0",
            "1.0",
            false,
            "1.",
            [false, false, true, true, true, true],
        ),
        (
            "\".5\"",
            -7,
            -7i64,
            "0.5",
            "0.5",
            false,
            ".5",
            [false, false, true, true, true, true],
        ),
        (
            "\"+.5e1\"",
            -7,
            -7i64,
            "5.0",
            "5.0",
            false,
            "+.5e1",
            [false, false, true, true, true, true],
        ),
        (
            "\"0x10\"",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            false,
            "0x10",
            [false, false, false, false, true, true],
        ),
        (
            "\"1d\"",
            -7,
            -7i64,
            "1.0",
            "1.0",
            false,
            "1d",
            [false, false, true, true, true, true],
        ),
        (
            "\"\"",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            false,
            "",
            [false, false, false, false, true, true],
        ),
        (
            "\"-0\"",
            0,
            0i64,
            "-0.0",
            "-0.0",
            false,
            "-0",
            [true, true, true, true, true, true],
        ),
        (
            "-0",
            0,
            0i64,
            "-0.0",
            "-0.0",
            false,
            "-0",
            [true, true, true, true, true, true],
        ),
        (
            "0.1",
            0,
            0i64,
            "0.1",
            "0.1",
            false,
            "0.1",
            [true, true, true, true, true, true],
        ),
        (
            "16777217",
            16777217,
            16777217i64,
            "1.6777216E7",
            "1.6777217E7",
            false,
            "16777217",
            [true, true, true, true, true, true],
        ),
        (
            "3.4028236e38",
            0,
            -5054134247678279680i64,
            "Infinity",
            "3.4028236E38",
            false,
            "3.4028236e38",
            [true, true, true, true, true, true],
        ),
        (
            "\"1e-50\"",
            -7,
            -7i64,
            "0.0",
            "1.0E-50",
            false,
            "1e-50",
            [false, false, true, true, true, true],
        ),
        (
            "9223372036854775807",
            -1,
            9223372036854775807i64,
            "9.223372E18",
            "9.223372036854776E18",
            false,
            "9223372036854775807",
            [true, true, true, true, true, true],
        ),
        (
            "-9223372036854775808",
            0,
            -9223372036854775808i64,
            "-9.223372E18",
            "-9.223372036854776E18",
            false,
            "-9223372036854775808",
            [true, true, true, true, true, true],
        ),
        (
            "9223372036854775808",
            0,
            -9223372036854775808i64,
            "9.223372E18",
            "9.223372036854776E18",
            false,
            "9223372036854775808",
            [true, true, true, true, true, true],
        ),
        (
            "\"1_0\"",
            -7,
            -7i64,
            "-7.5",
            "-7.5",
            false,
            "1_0",
            [false, false, false, false, true, true],
        ),
    ];

    pub const DOUBLE_CASES: &[(u64, &str)] = &[
        (0x0, "0.0"),
        (0x8000000000000000, "-0.0"),
        (0x3ff0000000000000, "1.0"),
        (0x3fe8000000000000, "0.75"),
        (0x4014000000000000, "5.0"),
        (0x4059000000000000, "100.0"),
        (0x4132d68700000000, "1234567.0"),
        (0x416312cfe0000000, "9999999.0"),
        (0x416312d000000000, "1.0E7"),
        (0x41678c29dccccccd, "1.23456789E7"),
        (0x3f50624dd2f1a9fc, "0.001"),
        (0x3f5061e273273f09, "9.999E-4"),
        (0x3f1a36e2eb1c432d, "1.0E-4"),
        (0x3ee4f8b588e368f1, "1.0E-5"),
        (0x437b69b4ba630f35, "1.2345678901234568E17"),
        (0x444b1ae4d6e2ef50, "1.0E21"),
        (0x44b52d02c7e14af6, "1.0E23"),
        (0x3fb999999999999a, "0.1"),
        (0x3fd3333333333334, "0.30000000000000004"),
        (0x3fd5555555555555, "0.3333333333333333"),
        (0x3fe5555555555555, "0.6666666666666666"),
        (0x1, "4.9E-324"),
        (0x7fefffffffffffff, "1.7976931348623157E308"),
        (0x7ff8000000000000, "NaN"),
        (0x7ff0000000000000, "Infinity"),
        (0xfff0000000000000, "-Infinity"),
        (0x4011666666666666, "4.35"),
        (0x10000000000000, "2.2250738585072014E-308"),
        (0x4340000000000000, "9.007199254740992E15"),
        (0x3f50624dd2f1a9fc, "0.001"),
        (0x1, "4.9E-324"),
        (0x405edd2f1a9fbe77, "123.456"),
        (0xbfe0000000000000, "-0.5"),
        (0x421bf08eb0000000, "3.0E10"),
        (0x447c7e83209e90b2, "8.41E21"),
        (0x3f60624dd2f1a9fc, "0.002"),
        (0x4480f0cf064dd592, "1.0E22"),
    ];

    pub const FLOAT_CASES: &[(u32, &str)] = &[
        (0x0, "0.0"),
        (0x80000000, "-0.0"),
        (0x3f800000, "1.0"),
        (0x3f400000, "0.75"),
        (0x40a00000, "5.0"),
        (0x3dcccccd, "0.1"),
        (0x3eaaaaab, "0.33333334"),
        (0x4996b438, "1234567.0"),
        (0x4b18967f, "9999999.0"),
        (0x4b189680, "1.0E7"),
        (0x3a83126f, "0.001"),
        (0x3a830f14, "9.999E-4"),
        (0x3727c5ac, "1.0E-5"),
        (0x4b800000, "1.6777216E7"),
        (0x7f7fffff, "3.4028235E38"),
        (0x1, "1.4E-45"),
        (0x7fc00000, "NaN"),
        (0x7f800000, "Infinity"),
        (0x3e800000, "0.25"),
        (0x3b23d70a, "0.0025"),
        (0x800000, "1.1754944E-38"),
        (0x42c90000, "100.5"),
        (0x3e99999a, "0.3"),
        (0x4c000000, "3.3554432E7"),
        (0x501502f9, "1.0E10"),
        (0x47f12065, "123456.79"),
    ];

    pub const NESTED: &[(&str, bool, Option<&str>)] = &[
        ("A", false, Some("{\"A\": {\"x\": 1},\"B\": 5,\"C\": [1]}")),
        ("A", true, Some("{\"A\": {\"x\": 1},\"B\": 5,\"C\": [1]}")),
        ("B", false, None),
        ("B", true, Some("{\"A\": {\"x\": 1},\"B\": {},\"C\": [1]}")),
        ("C", false, None),
        ("C", true, Some("{\"A\": {\"x\": 1},\"B\": 5,\"C\": {}}")),
        ("D", false, None),
        (
            "D",
            true,
            Some("{\"A\": {\"x\": 1},\"B\": 5,\"C\": [1],\"D\": {}}"),
        ),
    ];

    /// Pretty text with every line break and the indentation after it removed.
    fn compact(j: &Json) -> String {
        let p = j.to_pretty();
        let mut out = String::new();
        let mut skip = false;
        for c in p.chars() {
            if c == '\n' {
                skip = true;
            } else if skip && c == ' ' {
            } else {
                skip = false;
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn parse_and_pretty_print_match_gson() {
        for (input, expected) in PARSE_CASES {
            match Json::parse(input) {
                Ok(j) => assert_eq!(
                    Some(j.to_pretty()),
                    expected.map(|s| s.to_string()),
                    "input {input:?}"
                ),
                Err(_) => assert!(expected.is_none(), "input {input:?} must parse"),
            }
        }
    }

    #[test]
    fn accessors_and_jsonutils_getters() {
        for (value, i, l, f, d, b, s, has) in ACCESSOR_CASES {
            let o = Json::parse(&format!("{{\"v\":{value}}}")).unwrap();
            assert_eq!(get_integer_or_default(&o, "v", -7), *i, "int of {value}");
            assert_eq!(get_long_or_default(&o, "v", -7), *l, "long of {value}");
            assert_eq!(
                java_float_to_string(get_float_or_default(&o, "v", -7.5)),
                *f,
                "float of {value}"
            );
            assert_eq!(
                java_double_to_string(get_double_or_default(&o, "v", -7.5)),
                *d,
                "double of {value}"
            );
            assert_eq!(get_boolean_or_default(&o, "v", true), *b, "bool of {value}");
            assert_eq!(get_string_or_default(&o, "v", "d"), *s, "string of {value}");
            let got = [
                has_integer(&o, "v"),
                has_long(&o, "v"),
                has_float(&o, "v"),
                has_double(&o, "v"),
                has_string(&o, "v"),
                has_boolean(&o, "v"),
            ];
            assert_eq!(&got, has, "has_* of {value}");
        }
    }

    #[test]
    fn java_number_text() {
        for (bits, s) in DOUBLE_CASES {
            assert_eq!(
                java_double_to_string(f64::from_bits(*bits)),
                *s,
                "double bits {bits:#x}"
            );
        }
        for (bits, s) in FLOAT_CASES {
            assert_eq!(
                java_float_to_string(f32::from_bits(*bits)),
                *s,
                "float bits {bits:#x}"
            );
        }
        assert_eq!(Json::double(0.75).to_pretty(), "0.75");
        assert_eq!(Json::float(5.0).to_pretty(), "5.0");
    }

    #[test]
    fn nested_object_helper() {
        for (key, create, expected) in NESTED {
            let mut root = Json::parse("{\"A\":{\"x\":1},\"B\":5,\"C\":[1]}").unwrap();
            let got = get_nested_object(&mut root, key, *create).is_some();
            assert_eq!(got, expected.is_some(), "{key} {create}");
            if let Some(e) = expected {
                assert_eq!(compact(&root), *e, "{key} {create}");
            }
        }
    }

    #[test]
    fn representative_mod_configs_parse_and_print_unchanged() {
        for (name, text) in [
            (
                "litematica.json",
                r##"{"Generic":{"areaSelectionBoxSideColor":"#30FFFFFF"},"Hotkeys":{"saveAreaAsSchematicToFile":{"keys":"LEFT_CONTROL,S"}}}"##,
            ),
            (
                "tweakeroo.json",
                r#"{"Generic":{"gammaOverride":16.0},"Hotkeys":{"zoom":{"keys":"BUTTON_3"}}}"#,
            ),
            (
                "minihud.json",
                r##"{"Generic":{"infoLineScale":0.5},"RendererToggle":{"lightLevel":true},"Hotkeys":{}}"##,
            ),
            (
                "itemscroller.json",
                r#"{"Generic":{"sortOnPickup":true},"Hotkeys":{}}"#,
            ),
            ("malilib.json", r#"{"Generic":{"configGuiHotkey":"X,C"}}"#),
        ] {
            let parsed = Json::parse(text).unwrap();
            assert_eq!(
                Json::parse(&parsed.to_pretty()).unwrap(),
                parsed,
                "{name} changed"
            );
        }
    }
}
