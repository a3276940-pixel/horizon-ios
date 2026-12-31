//! ResourceOrIdArgument and the data-fixer-upper decoding of inline values
//! commands accept (loot predicates, item modifiers, slot sources, context
//! providers), reproducing the codec error messages vanilla reports.
use super::args::{Registries, is_id_char};
use super::{CmdResult, CommandError, Reader};
use horizon_world::nbt::{Compound, JavaString, Tag};

pub fn snbt(t: &Tag) -> String {
    horizon_client_core::snbt::to_snbt(t)
}
pub fn not_map(t: &Tag) -> String {
    format!("Not a map: {}", snbt(t))
}
pub fn not_list(t: &Tag) -> String {
    format!("Not a list: {}", snbt(t))
}
pub fn no_key(key: &str, t: &Tag) -> String {
    format!("No key {key} in MapLike[{}]", snbt(t))
}
/// 1.21.5 KeyDispatchCodec missing-field error.
pub fn missing_key(key: &str, t: &Tag) -> String {
    format!("Input does not contain a key [{key}]: MapLike[{}]", snbt(t))
}
pub fn either(a: String, b: String) -> String {
    format!("Failed to parse either. First: {a}; Second: {b}")
}
/// ResourceLocation.CODEC: parses `ns:path` or `path` (minecraft namespace),
/// returning the normalised id or the full 1.21.5 invalid-location message.
pub fn parse_location(s: &str) -> Result<String, String> {
    let (ns, path) = match s.split_once(':') {
        Some(("", p)) => ("minecraft".to_owned(), p.to_owned()),
        Some((n, p)) => (n.to_owned(), p.to_owned()),
        None => ("minecraft".to_owned(), s.to_owned()),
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
    Ok(format!("{ns}:{path}"))
}
pub fn get<'t>(map: &'t Compound, key: &str) -> Option<&'t Tag> {
    map.get(&JavaString::from(key))
}
pub fn is_number(t: &Tag) -> bool {
    matches!(
        t,
        Tag::Byte(_) | Tag::Short(_) | Tag::Int(_) | Tag::Long(_) | Tag::Float(_) | Tag::Double(_)
    )
}
pub fn as_string(t: &Tag) -> Option<String> {
    match t {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// KeyDispatchCodec over a type registry: the map, its `type` and the
/// type's own fields (`fields` checks them).
fn dispatch(
    t: &Tag,
    reg: &Registries,
    type_registry: &str,
    fields: &dyn Fn(&str, &Compound, &Tag) -> Result<(), String>,
) -> Result<(), String> {
    let Tag::Compound(map) = t else {
        return Err(not_map(t));
    };
    let Some(ty) = get(map, "type") else {
        return Err(missing_key("type", t));
    };
    let Some(name) = as_string(ty) else {
        return Err("Not a string".into());
    };
    let id = parse_location(&name)?;
    let known = reg.ids(type_registry);
    if !known.is_empty() && !known.contains(&id) {
        return Err(format!(
            "Unknown registry key in ResourceKey[minecraft:root / {type_registry}]: {id}"
        ));
    }
    fields(&id, map, t)
}
#[derive(Clone, Debug)]
struct CodecErr {
    msg: String,
    partial: bool,
}
impl CodecErr {
    fn new(msg: impl Into<String>) -> Self {
        Self {
            msg: msg.into(),
            partial: false,
        }
    }
    fn partial(msg: impl Into<String>) -> Self {
        Self {
            msg: msg.into(),
            partial: true,
        }
    }
}
impl From<String> for CodecErr {
    fn from(msg: String) -> Self {
        Self {
            msg,
            partial: false,
        }
    }
}
type CResult = Result<(), CodecErr>;
/// Codec.either / withAlternative.
fn either_err(first: CResult, second: impl FnOnce() -> CResult) -> CResult {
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
    Err(CodecErr::new(format!(
        "Failed to parse either. First: {}; Second: {}",
        a.msg, b.msg
    )))
}
/// ListCodec: element errors newest first, with a partial result.
fn list_err(t: &Tag, element: &dyn Fn(&Tag) -> CResult) -> CResult {
    let Tag::List(items) = t else {
        return Err(CodecErr::new(not_list(t)));
    };
    let mut errors = Vec::new();
    for item in items {
        if let Err(e) = element(item) {
            errors.push(e.msg);
        }
    }
    if errors.is_empty() {
        return Ok(());
    }
    errors.reverse();
    Err(CodecErr::partial(errors.join("; ")))
}
/// 1.21.5 KeyDispatchCodec: the discriminator is `condition`/`function`, and a
/// missing one is reported as "Input does not contain a key [key]: MapLike[...]".
fn dispatch_key_err(
    t: &Tag,
    reg: &Registries,
    type_registry: &str,
    key: &str,
    fields: &dyn Fn(&str, &Compound, &Tag) -> CResult,
) -> CResult {
    let Tag::Compound(map) = t else {
        return Err(CodecErr::new(not_map(t)));
    };
    let Some(ty) = get(map, key) else {
        return Err(CodecErr::new(missing_key(key, t)));
    };
    let Some(name) = as_string(ty) else {
        return Err(CodecErr::new("Not a string"));
    };
    let id = parse_location(&name)?;
    let known = reg.ids(type_registry);
    if !known.is_empty() && !known.contains(&id) {
        return Err(CodecErr::new(format!(
            "Unknown registry key in ResourceKey[minecraft:root / {type_registry}]: {id}"
        )));
    }
    fields(&id, map, t)
}
/// Required fields, reported in vanilla's order when missing.
fn require(map: &Compound, t: &Tag, keys: &[&str]) -> Result<(), String> {
    let missing: Vec<String> = keys
        .iter()
        .filter(|k| get(map, k).is_none())
        .map(|k| no_key(k, t))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(missing.join("; "))
    }
}
/// The required fields of each context number provider type, in the
/// order DataFixerUpper reports them missing (the reverse of the record's).
fn provider_fields(id: &str, map: &Compound, t: &Tag) -> Result<(), String> {
    match id.trim_start_matches("minecraft:") {
        "uniform" => require(map, t, &["max", "min"]),
        "constant" => require(map, t, &["value"]),
        "binomial" => require(map, t, &["p", "n"]),
        "add" | "mul" | "avg" | "max" | "min" | "length" => require(map, t, &["inputs"]),
        "sub" | "div" | "mod" | "floor_div" | "floor_mod" => require(map, t, &["right", "left"]),
        "pow" => require(map, t, &["exponent", "base"]),
        "abs" | "negate" | "from_float" | "from_int" | "floor" | "ceil" | "round" | "sqrt"
        | "sin" | "cos" | "truncate" => require(map, t, &["input"]),
        "conditional" => require(map, t, &["on_true", "condition"]),
        "number_dispatcher" => require(map, t, &["cases"]),
        "weighted_list" => require(map, t, &["distribution"]),
        "enchantment_level" => require(map, t, &["amount"]),
        "score" => require(map, t, &["score", "target"]),
        _ => Ok(()),
    }
}
/// A holder list codec: a single element, a `#tag`, or a list.
fn element_or_list(t: &Tag, element: &dyn Fn(&Tag) -> Result<(), String>) -> Result<(), String> {
    let first = match element(t) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    let tag_ref = match as_string(t) {
        Some(s) if s.starts_with('#') => return Ok(()),
        Some(_) => "Not a tag id".to_owned(),
        None => "Not a string".to_owned(),
    };
    let list = match t {
        Tag::List(items) => {
            let errors: Vec<String> = items.iter().filter_map(|i| element(i).err()).collect();
            if errors.is_empty() {
                return Ok(());
            }
            errors.join("; ")
        }
        _ => not_list(t),
    };
    let last = element(t).err().unwrap_or_default();
    Err(either(first, either(tag_ref, either(list, last))))
}

/// CompositeLootItemCondition.createCodec / InvertedLootItemCondition:
/// required inline combinator children must decode before command execution.
fn predicate_fields(id: &str, map: &Compound, t: &Tag, reg: &Registries) -> CResult {
    match id.trim_start_matches("minecraft:") {
        "all_of" | "any_of" => {
            require(map, t, &["terms"])?;
            let terms = get(map, "terms").expect("required field");
            list_err(terms, &|term| decode_predicate(term, reg))
        }
        "inverted" => {
            require(map, t, &["term"])?;
            decode_predicate(get(map, "term").expect("required field"), reg)
        }
        // Other predicate families retain their existing codec/evaluator paths.
        _ => Ok(()),
    }
}
/// LootItemCondition.DIRECT_CODEC: TYPED_CODEC.withAlternative(AllOfCondition.INLINE_CODEC).
fn decode_predicate(t: &Tag, reg: &Registries) -> CResult {
    either_err(
        dispatch_key_err(
            t,
            reg,
            "minecraft:loot_condition_type",
            "condition",
            &|id, map, t| predicate_fields(id, map, t, reg),
        ),
        || list_err(t, &|item| decode_predicate(item, reg)),
    )
}
/// LootItemFunction.DIRECT_CODEC: TYPED_CODEC.withAlternative(SequenceFunction.INLINE_CODEC).
fn decode_item_modifier(t: &Tag, reg: &Registries) -> CResult {
    fn typed(t: &Tag, reg: &Registries) -> CResult {
        dispatch_key_err(
            t,
            reg,
            "minecraft:loot_function_type",
            "function",
            &|_, _, _| Ok(()),
        )
    }
    either_err(typed(t, reg), || list_err(t, &|item| typed(item, reg)))
}

/// Decode an inline value of a ResourceOrIdArgument registry.
pub fn decode(registry: &str, t: &Tag, reg: &Registries) -> Result<(), String> {
    match registry {
        "minecraft:context_int_provider" | "minecraft:context_float_provider" => {
            if is_number(t) {
                return Ok(());
            }
            let ty = format!("{registry}_type");
            let second = dispatch(t, reg, &ty, &provider_fields);
            second.map_err(|e| either("Not a number".into(), e))
        }
        "minecraft:predicate" => decode_predicate(t, reg).map_err(|e| e.msg),
        "minecraft:item_modifier" => decode_item_modifier(t, reg).map_err(|e| e.msg),
        "minecraft:slot_source" => element_or_list(t, &|x| {
            dispatch(x, reg, "minecraft:slot_source_type", &|id, map, t| {
                if id == "minecraft:contents" {
                    require(map, t, &["component"])?;
                    let value = get(map, "component").expect("required component");
                    let name = as_string(value).ok_or_else(|| "Not a string".to_owned())?;
                    let component = parse_location(&name)?;
                    let known = reg.ids("minecraft:data_component_type");
                    if !known.is_empty() && !known.contains(&component) {
                        return Err(format!(
                            "Unknown registry key in ResourceKey[minecraft:root / minecraft:data_component_type]: {component}"
                        ));
                    }
                    if !matches!(
                        component.as_str(),
                        "minecraft:container"
                            | "minecraft:bundle_contents"
                            | "minecraft:charged_projectiles"
                    ) {
                        return Err("No items in component".into());
                    }
                }
                Ok(())
            })
        }),
        "minecraft:worldgen/feature" | "minecraft:loot_table" => match t {
            Tag::Compound(_) => Ok(()),
            _ => Err(not_map(t)),
        },
        _ => Ok(()),
    }
}

/// ResourceLocation.read (Java semantics: greedy allowed-character run).
fn read_location(reader: &mut Reader) -> CmdResult<String> {
    let start = reader.cursor;
    while reader.can_read() && is_id_char(reader.peek()) {
        reader.skip();
    }
    let raw = &reader.string[start..reader.cursor];
    match parse_location(raw) {
        Ok(id) => Ok(id),
        Err(_) => {
            reader.cursor = start;
            Err(CommandError::tr_at("argument.id.invalid", &[], reader))
        }
    }
}
fn failed_to_parse(message: String, reader: &Reader) -> CommandError {
    CommandError::tr_at(
        "argument.resource_or_id.failed_to_parse",
        &[&message],
        reader,
    )
}
fn lookup_or_missing(
    id: &str,
    reader: &Reader,
    reg: &Registries,
    registry: &str,
) -> CmdResult<()> {
    if !reg.ids(registry).iter().any(|known| known.as_str() == id) {
        return Err(failed_to_parse(
            format!("Failed to get element ResourceKey[{registry} / {id}]"),
            reader,
        ));
    }
    Ok(())
}
/// ResourceOrIdArgument.parseInlineOrId + RegistryFileCodec.
pub fn resource_or_id(reader: &mut Reader, reg: &Registries, registry: &str) -> CmdResult<()> {
    let start = reader.cursor;
    let tag = super::snbt::parse_tag_argument(reader)?;
    let whole = !reader.can_read() || reader.peek() == ' ';
    if whole {
        if let Tag::String(s) = &tag
            && let Ok(id) = parse_location(&s.to_string_lossy())
        {
            return lookup_or_missing(&id, reader, reg, registry);
        }
        return match decode(registry, &tag, reg) {
            Ok(()) => Ok(()),
            Err(m) => Err(failed_to_parse(m, reader)),
        };
    }
    reader.cursor = start;
    let id = read_location(reader)?;
    let whole = !reader.can_read() || reader.peek() == ' ';
    if !whole {
        reader.cursor = start;
        return Err(CommandError::tr_at(
            "argument.resource_or_id.invalid",
            &[],
            reader,
        ));
    }
    lookup_or_missing(&id, reader, reg, registry)
}

#[cfg(test)]
mod predicate_tests {
    use super::*;

    fn registry(name: &str, ids: &[&str]) -> Registries {
        let mut reg = Registries::default();
        reg.by_registry.insert(
            name.into(),
            crate::args::RegistryIds {
                ids: ids.iter().map(|s| (*s).to_owned()).collect(),
                tags: Vec::new(),
            },
        );
        reg
    }

    fn decode_snbt(registry: &str, text: &str, reg: &Registries) -> Result<(), String> {
        let (tag, _) = horizon_world::nbt::parse_snbt(text).unwrap();
        decode(registry, &tag, reg)
    }

    #[test]
    fn inline_constant_combinators_require_decodable_children() {
        let reg = Registries::default();
        let decode_text = |text| decode_snbt("minecraft:predicate", text, &reg);
        assert!(decode_text(r#"{condition:"minecraft:all_of",terms:[{condition:"minecraft:inverted",term:{condition:"minecraft:any_of",terms:[]}}]}"#).is_ok());
        assert!(decode_text(r#"[{condition:"minecraft:all_of",terms:[]}]"#).is_ok());
        assert!(decode_text("[]").is_ok());
        assert!(decode_text(r#"[[{condition:"minecraft:all_of",terms:[]}]]"#).is_ok());
        assert_eq!(
            decode_text(r#"{condition:"minecraft:all_of"}"#),
            Err(r#"Failed to parse either. First: No key terms in MapLike[{condition:"minecraft:all_of"}]; Second: Not a list: {condition:"minecraft:all_of"}"#.into())
        );
        assert_eq!(
            decode_text(r#"{condition:"minecraft:inverted"}"#),
            Err(r#"Failed to parse either. First: No key term in MapLike[{condition:"minecraft:inverted"}]; Second: Not a list: {condition:"minecraft:inverted"}"#.into())
        );
        let element =
            r#"Failed to parse either. First: Input does not contain a key [condition]: MapLike[{}]; Second: Not a list: {}"#;
        assert_eq!(
            decode_text("{}"),
            Err(r#"Failed to parse either. First: Input does not contain a key [condition]: MapLike[{}]; Second: Not a list: {}"#.into())
        );
        assert_eq!(decode_text("[{}]"), Err(element.into()));
        assert_eq!(
            decode_text(r#"{condition:"minecraft:all_of",terms:[{}]}"#),
            Err(element.into())
        );
        assert_eq!(
            decode_text(r#"{condition:"minecraft:inverted",term:{}}"#),
            Err(r#"Failed to parse either. First: Failed to parse either. First: Input does not contain a key [condition]: MapLike[{}]; Second: Not a list: {}; Second: Not a list: {condition:"minecraft:inverted",term:{}}"#.into())
        );
        assert_eq!(
            decode_text(r#"{type:"minecraft:all_of",terms:[]}"#),
            Err(r#"Failed to parse either. First: Input does not contain a key [condition]: MapLike[{terms:[],type:"minecraft:all_of"}]; Second: Not a list: {terms:[],type:"minecraft:all_of"}"#.into())
        );
        assert_eq!(
            decode_text(r#"{"function":"minecraft:set_count","count":1}"#),
            Err(r#"Failed to parse either. First: Input does not contain a key [condition]: MapLike[{count:1,function:"minecraft:set_count"}]; Second: Not a list: {count:1,function:"minecraft:set_count"}"#.into())
        );
        assert_eq!(
            decode_text("Bad"),
            Err(r#"Failed to parse either. First: Not a map: "Bad"; Second: Not a list: "Bad""#.into())
        );
    }

    #[test]
    fn item_modifiers_dispatch_on_function_and_allow_lists() {
        let reg = registry("minecraft:loot_function_type", &["minecraft:set_count"]);
        let decode_text = |text| decode_snbt("minecraft:item_modifier", text, &reg);
        assert!(decode_text(r#"{function:"minecraft:set_count",count:1}"#).is_ok());
        assert!(decode_text(r#"[{function:"minecraft:set_count",count:1},{function:"minecraft:set_count",count:2}]"#).is_ok());
        assert!(decode_text("[]").is_ok());
        assert_eq!(
            decode_text("{}"),
            Err(r#"Failed to parse either. First: Input does not contain a key [function]: MapLike[{}]; Second: Not a list: {}"#.into())
        );
        assert_eq!(
            decode_text(r#"{type:"minecraft:set_count",count:1}"#),
            Err(r#"Failed to parse either. First: Input does not contain a key [function]: MapLike[{count:1,type:"minecraft:set_count"}]; Second: Not a list: {count:1,type:"minecraft:set_count"}"#.into())
        );
        assert_eq!(
            decode_text(r#"{"function":"nope"}"#),
            Err(r#"Failed to parse either. First: Unknown registry key in ResourceKey[minecraft:root / minecraft:loot_function_type]: minecraft:nope; Second: Not a list: {function:"nope"}"#.into())
        );
        assert_eq!(
            decode_text(r#"[{function:"nope"}]"#),
            Err("Unknown registry key in ResourceKey[minecraft:root / minecraft:loot_function_type]: minecraft:nope".into())
        );
        assert_eq!(
            decode_text(r#"[{function:"nope"},{function:"bad"}]"#),
            Err("Unknown registry key in ResourceKey[minecraft:root / minecraft:loot_function_type]: minecraft:bad; Unknown registry key in ResourceKey[minecraft:root / minecraft:loot_function_type]: minecraft:nope".into())
        );
        assert_eq!(decode_text("[[]]"), Err("Not a map: []".into()));
    }

    #[test]
    fn predicate_unknown_condition_reports_the_loot_condition_registry() {
        let reg = registry("minecraft:loot_condition_type", &["minecraft:all_of"]);
        assert_eq!(
            decode_snbt("minecraft:predicate", r#"{condition:"nope"}"#, &reg),
            Err(r#"Failed to parse either. First: Unknown registry key in ResourceKey[minecraft:root / minecraft:loot_condition_type]: minecraft:nope; Second: Not a list: {condition:"nope"}"#.into())
        );
    }

    #[test]
    fn predicate_reports_invalid_condition_location() {
        let reg = Registries::default();
        assert_eq!(
            decode_snbt("minecraft:predicate", r#"{condition:"Bad"}"#, &reg),
            Err(r#"Failed to parse either. First: Not a valid resource location: Bad Non [a-z0-9/._-] character in path of location: minecraft:Bad; Second: Not a list: {condition:"Bad"}"#.into())
        );
    }

    #[test]
    fn resource_or_id_parse_inline_or_id() {
        let reg = registry("minecraft:loot_table", &["minecraft:chests/simple_dungeon"]);
        let parse = |text: &str| {
            let mut reader = Reader::new(text);
            let result = resource_or_id(&mut reader, &reg, "minecraft:loot_table");
            (result, reader.cursor)
        };
        let inner = |e: &CommandError| {
            e.message.component()["with"][0]["text"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let e = parse("nope").0.unwrap_err();
        assert_eq!(e.key, "argument.resource_or_id.failed_to_parse");
        assert_eq!(e.cursor, 4);
        assert_eq!(
            inner(&e),
            "Failed to get element ResourceKey[minecraft:loot_table / minecraft:nope]"
        );
        let e = parse("\"nope\"").0.unwrap_err();
        assert_eq!(e.key, "argument.resource_or_id.failed_to_parse");
        assert_eq!(e.cursor, 6);
        assert_eq!(
            inner(&e),
            "Failed to get element ResourceKey[minecraft:loot_table / minecraft:nope]"
        );
        for (text, key) in [
            ("Minecraft:stone", "argument.resource_or_id.invalid"),
            ("foo:bar$", "argument.resource_or_id.invalid"),
            ("a:b:c", "argument.id.invalid"),
            ("minecraft::x", "argument.id.invalid"),
        ] {
            let e = parse(text).0.unwrap_err();
            assert_eq!(e.key, key, "{text}");
            assert_eq!(e.cursor, 0, "{text}");
        }
        let e = parse("\"Bad Id\"").0.unwrap_err();
        assert_eq!(e.key, "argument.resource_or_id.failed_to_parse");
        assert_eq!(e.cursor, 8);
        assert_eq!(inner(&e), r#"Not a map: "Bad Id""#);
        let e = parse("Bad Id").0.unwrap_err();
        assert_eq!(e.key, "argument.resource_or_id.failed_to_parse");
        assert_eq!(e.cursor, 3);
        assert_eq!(inner(&e), r#"Not a map: "Bad""#);
        let e = parse("true").0.unwrap_err();
        assert_eq!(e.key, "argument.resource_or_id.failed_to_parse");
        assert_eq!(inner(&e), "Not a map: 1b");
        let e = parse("012").0.unwrap_err();
        assert_eq!(e.key, "argument.literal.incorrect");
        assert_eq!(e.cursor, 3);
        assert!(parse("{}").0.is_ok());
        let (result, cursor) = parse("minecraft:chests/simple_dungeon");
        assert!(result.is_ok());
        assert_eq!(cursor, "minecraft:chests/simple_dungeon".len());
        let e = parse("minecraft:nope").0.unwrap_err();
        assert_eq!(
            inner(&e),
            "Failed to get element ResourceKey[minecraft:loot_table / minecraft:nope]"
        );
    }
}

#[cfg(test)]
mod contents_component_tests {
    use super::*;

    #[test]
    fn only_component_collections_are_admitted_for_contents_sources() {
        let reg = Registries::default();
        for component in [
            "container",
            "bundle_contents",
            "charged_projectiles",
            "damage",
        ] {
            let raw = Tag::compound([
                ("type", Tag::String("contents".into())),
                ("component", Tag::String(component.into())),
                (
                    "slot_source",
                    Tag::compound([
                        ("type", Tag::String("slot_range".into())),
                        ("slots", Tag::String("container.0".into())),
                    ]),
                ),
            ]);
            let result = decode("minecraft:slot_source", &raw, &reg);
            if component == "damage" {
                // Exact outer codec error independently captured from Java.
                assert_eq!(result, Err(r#"Failed to parse either. First: No items in component; Second: Failed to parse either. First: Not a string; Second: Failed to parse either. First: Not a list: {component:"damage",slot_source:{slots:"container.0",type:"slot_range"},type:"contents"}; Second: No items in component"#.into()));
            } else {
                assert_eq!(result, Ok(()));
            }
        }
    }
}
