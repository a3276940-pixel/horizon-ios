use super::{args::*, vanilla, *};

fn reg() -> Registries {
    let mut r = Registries {
        permission: 4,
        ..Registries::default()
    };
    r.items = vec![
        "minecraft:diamond".into(),
        "minecraft:diamond_sword".into(),
        "minecraft:stone".into(),
    ];
    r.blocks.insert("minecraft:stone".into(), vec![]);
    r.blocks.insert(
        "minecraft:oak_stairs".into(),
        vec![
            ("facing".into(), vec!["north".into(), "south".into()]),
            ("half".into(), vec!["top".into(), "bottom".into()]),
        ],
    );
    r.summonable = vec!["minecraft:pig".into(), "minecraft:zombie".into()];
    r.entity_types = vec![
        "minecraft:pig".into(),
        "minecraft:player".into(),
        "minecraft:zombie".into(),
    ];
    r.players = vec!["Player".into()];
    r.dimensions = vec!["minecraft:overworld".into()];
    r.time_markers = vec!["minecraft:day".into(), "minecraft:noon".into()];
    // The registry elements the commands below name (vanilla checks them while parsing).
    let mut registry = |name: &str, ids: &[&str]| {
        r.by_registry.insert(
            name.into(),
            RegistryIds {
                ids: ids.iter().map(|s| (*s).to_owned()).collect(),
                tags: Vec::new(),
            },
        );
    };
    registry(
        "minecraft:worldgen/biome",
        &["minecraft:desert", "minecraft:plains"],
    );
    registry(
        "minecraft:damage_type",
        &["minecraft:fall", "minecraft:magic"],
    );
    registry(
        "minecraft:attribute",
        &["minecraft:max_health", "minecraft:scale"],
    );
    registry("minecraft:item_modifier", &["a:b"]);
    registry("minecraft:predicate", &["a:b"]);
    registry(
        "minecraft:loot_table",
        &[
            "minecraft:chests/simple_dungeon",
            "minecraft:chests/x",
            "minecraft:gameplay/fishing",
        ],
    );
    registry(
        "minecraft:entity_type",
        &["minecraft:pig", "minecraft:player", "minecraft:zombie"],
    );
    registry(
        "minecraft:item",
        &[
            "minecraft:diamond",
            "minecraft:diamond_sword",
            "minecraft:stone",
        ],
    );
    r
}
fn run(input: &str) -> CmdResult<(String, Vec<String>)> {
    let reg = reg();
    let parse = vanilla::dispatcher().parse(input, &reg);
    let (ctx, id) = parse.executable()?;
    Ok((
        id.to_owned(),
        ctx.args.iter().map(|a| a.name.clone()).collect(),
    ))
}
fn suggestions(input: &str) -> Vec<String> {
    let reg = reg();
    let d = vanilla::dispatcher();
    let parse = d.parse(input, &reg);
    d.suggestions(&parse, input.len(), &reg)
        .1
        .into_iter()
        .map(|s| s.text)
        .collect()
}

#[test]
fn reader_matches_brigadier() {
    let mut r = Reader::new("12 -3.5 abc \"q\\\"x\" true");
    assert_eq!(r.read_int().unwrap(), 12);
    r.skip();
    assert_eq!(r.read_double().unwrap(), -3.5);
    r.skip();
    assert_eq!(r.read_unquoted_string(), "abc");
    r.skip();
    assert_eq!(r.read_string().unwrap(), "q\"x");
    r.skip();
    assert!(r.read_boolean().unwrap());
    let e = Reader::new("1.5").read_int().unwrap_err();
    assert_eq!(e.message.plain(), "parsing.int.invalid");
    assert_eq!(e.context().unwrap(), "<--[HERE]");
}
#[test]
fn parses_vanilla_commands() {
    assert_eq!(run("gamemode creative").unwrap().0, "gamemode");
    assert_eq!(
        run("gamemode creative @s").unwrap().1,
        ["gamemode", "target"]
    );
    assert_eq!(
        run("give @s minecraft:diamond 64").unwrap().1,
        ["targets", "item", "count"]
    );
    assert_eq!(run("tp 1 2 3").unwrap().0, "teleport.location");
    assert_eq!(run("tp Player").unwrap().0, "teleport.destination");
    assert_eq!(run("tp @s ~ ~10 ~").unwrap().0, "teleport.targets.location");
    assert_eq!(
        run("teleport @e[type=pig,limit=2] ^ ^ ^5 90 0").unwrap().0,
        "teleport.targets.location"
    );
    assert_eq!(run("time set 1000").unwrap().0, "time.set");
    assert_eq!(run("time set 1d").unwrap().0, "time.set");
    assert_eq!(run("time set day").unwrap().0, "time.set.day");
    assert_eq!(run("time set midnight").unwrap().0, "time.set.midnight");
    assert_eq!(run("time add 20").unwrap().0, "time.add");
    assert_eq!(run("time query gametime").unwrap().0, "time.query.gametime");
    assert_eq!(run("time query daytime").unwrap().0, "time.query.daytime");
    assert_eq!(run("time query day").unwrap().0, "time.query.day");
    // 1.21.5's time has no clocks, markers or rates.
    for gone in [
        "time of minecraft:overworld set 0",
        "time pause",
        "time rate 2",
        "time query time",
    ] {
        assert!(run(gone).is_err(), "{gone}");
    }
    assert_eq!(run("weather rain 10s").unwrap().0, "weather");
    assert_eq!(run("xp add @s 5 levels").unwrap().0, "experience");
    assert_eq!(run("gamerule keepInventory true").unwrap().0, "gamerule");
    assert_eq!(run("gamerule randomTickSpeed 10").unwrap().0, "gamerule");
    // IntegerValue's argument is unbounded in 1.21.5, but spawnChunkRadius' (0..=32).
    assert_eq!(run("gamerule randomTickSpeed -5").unwrap().0, "gamerule");
    assert!(run("gamerule spawnChunkRadius 33").is_err());
    // 26.x's snake_case and namespaced names are not 1.21.5's.
    assert!(run("gamerule keep_inventory true").is_err());
    assert!(run("gamerule minecraft:random_tick_speed 10").is_err());
    assert_eq!(run("fill ~ ~ ~ ~1 ~1 ~1 stone hollow").unwrap().0, "fill");
    assert_eq!(
        run("fill 0 0 0 1 1 1 minecraft:oak_stairs[facing=north] replace stone")
            .unwrap()
            .0,
        "fill"
    );
    assert_eq!(
        run("clone 0 0 0 1 1 1 5 5 5 masked move").unwrap().0,
        "clone"
    );
    assert_eq!(
        run("setblock ~ ~1 ~ oak_stairs[half=top] keep").unwrap().0,
        "setblock"
    );
    assert_eq!(run("summon zombie ~ ~ ~ {NoAI:1b}").unwrap().0, "summon");
    assert_eq!(run("difficulty hard").unwrap().0, "difficulty");
    assert_eq!(run("say hello @p").unwrap().0, "say");
    let reg = reg();
    let parse =
        vanilla::dispatcher().parse("clone 0 0 0 1 1 1 5 5 5 strict filtered stone force", &reg);
    let (ctx, _) = parse.executable().unwrap();
    assert!(ctx.has("strict") && ctx.has("filtered") && ctx.has("force") && !ctx.has("move"));
}
#[test]
fn vanilla_error_messages() {
    let e = run("foo").unwrap_err();
    assert_eq!(e.message.plain(), "command.unknown.command");
    assert_eq!(e.cursor, 0);
    let e = run("gamemode").unwrap_err();
    assert_eq!(e.message.plain(), "command.unknown.command");
    let e = run("gamemode creatve").unwrap_err();
    assert_eq!(e.message.plain(), "argument.gamemode.invalid");
    // GameModeArgument reports the error after the word.
    assert_eq!(e.cursor, 16);
    let e = run("give @s minecraft:dirt").unwrap_err();
    assert_eq!(e.message.plain(), "argument.item.id.invalid");
    let e = run("give @s diamond 0").unwrap_err();
    assert_eq!(e.message.plain(), "argument.integer.low");
    let e = run("gamemode creative @e").unwrap_err();
    assert_eq!(e.message.plain(), "argument.player.entities");
    let e = run("setblock 1 2").unwrap_err();
    assert_eq!(e.message.plain(), "argument.pos3d.incomplete");
    let e = run("setblock 1 2 3 oak_stairs[facing=up]").unwrap_err();
    assert_eq!(e.message.plain(), "argument.block.property.invalid");
}
#[test]
fn commands_need_allow_commands() {
    // IntegratedServer.getProfilePermissions: the owner of a world without
    // Allow Commands is at LevelBasedPermissionSet.ALL.
    let reg = Registries {
        permission: 0,
        ..reg()
    };
    let d = vanilla::game_dispatcher();
    let e = d.parse("gamemode creative", &reg).executable().unwrap_err();
    assert_eq!(e.message.plain(), "command.unknown.command");
    assert!(d.parse("me waves", &reg).executable().is_ok());
    let parse = d.parse("", &reg);
    // Brigadier itself lists every literal; the chat's (client tree) only
    // the ones the player may use.
    assert!(
        d.suggestions(&parse, 0, &reg)
            .1
            .iter()
            .any(|s| s.text == "gamemode")
    );
    let root: Vec<String> = d
        .client_suggestions(&parse, 0, &reg)
        .1
        .into_iter()
        .map(|s| s.text)
        .collect();
    // Commands.java with CommandSelection.INTEGRATED: seed needs no level (a
    // dedicated server's tree: a_dedicated_server_keeps_seed_for_game_masters).
    assert_eq!(
        root,
        [
            "help", "list", "me", "msg", "random", "seed", "teammsg", "tell", "tm", "trigger", "w"
        ]
    );
}
#[test]
fn suggestions_like_vanilla() {
    let root = suggestions("");
    assert!(root.contains(&"gamemode".to_owned()) && root.contains(&"tp".to_owned()));
    assert_eq!(suggestions("game"), ["gamemode", "gamerule"]);
    assert_eq!(
        suggestions("gamemode "),
        ["adventure", "creative", "spectator", "survival"]
    );
    assert_eq!(suggestions("gamemode c"), ["creative"]);
    assert_eq!(
        suggestions("give @s dia"),
        ["minecraft:diamond", "minecraft:diamond_sword"]
    );
    // Underscore-separated parts match too (SharedSuggestionProvider.matchesSubStr).
    assert_eq!(suggestions("give @s sword"), ["minecraft:diamond_sword"]);
    assert_eq!(suggestions("kill @"), ["@a", "@e", "@n", "@p", "@r", "@s"]);
    assert_eq!(suggestions("kill @e"), ["["]);
    assert_eq!(suggestions("kill @e[ty"), ["type="]);
    assert!(suggestions("kill @e[type=").contains(&"minecraft:zombie".to_owned()));
    assert_eq!(suggestions("kill @e[type=pig"), [",", "]"]);
    assert_eq!(suggestions("setblock 0 0 0 oak_stairs[fa"), ["facing="]);
    // BlockStateParser suggests every value of the property, unfiltered.
    assert_eq!(
        suggestions("setblock 0 0 0 oak_stairs[facing=n"),
        ["north", "south"]
    );
    assert_eq!(
        suggestions("tp "),
        [
            "@a", "@e", "@n", "@p", "@r", "@s", "Player", "~", "~ ~", "~ ~ ~"
        ]
    );
    assert_eq!(suggestions("time set 5"), ["d", "s", "t"]);
    assert_eq!(
        suggestions("time set "),
        ["day", "midnight", "night", "noon"]
    );
    assert_eq!(suggestions("time query "), ["day", "daytime", "gametime"]);
    assert!(suggestions("gamerule do").contains(&"doDaylightCycle".to_owned()));
    // ColorArgument: the colours and `reset`, matched after `_` too (matchesSubStr).
    assert_eq!(
        suggestions("team modify a color re"),
        ["dark_red", "red", "reset"]
    );
}

/// A failed terminal character at EOF is stored like one before the end, so
/// the parser's completion list keeps the next terminal (brackets, suffixes,
/// parentheses, quotes) after an argument that already parsed.
#[test]
fn suggestions_at_end_of_arguments_include_the_next_terminal() {
    // ItemPredicateArgument: `[` is the next terminal after an item or `*`.
    assert_eq!(suggestions("clear @s minecraft:stone"), ["["]);
    assert_eq!(suggestions("clear @s *"), ["["]);
    let clear = suggestions("clear @s ");
    let first_two: Vec<&str> = clear.iter().take(2).map(String::as_str).collect();
    assert_eq!(first_two, ["#", "*"]);
    assert!(clear.contains(&"minecraft:stone".to_owned()));

    // SNBT literals: the number suffixes and delimiters of the next term.
    assert_eq!(
        suggestions("data modify entity @s foo insert 0 value 1"),
        [".", "b", "B", "d", "D", "e", "E", "f", "F", "i", "I", "l", "L", "s", "S", "u", "U"]
    );
    assert_eq!(
        suggestions("data modify entity @s foo insert 0 value 0"),
        [
            ".", "b", "B", "d", "D", "e", "E", "f", "F", "i", "I", "l", "L", "s", "S", "u", "U",
            "x", "X"
        ]
    );
    assert_eq!(
        suggestions("data modify entity @s foo insert 0 value 1.5"),
        ["d", "D", "e", "E", "f", "F"]
    );
    assert_eq!(
        suggestions("data modify entity @s foo insert 0 value 1s"),
        ["b", "B", "i", "I", "l", "L", "s", "S"]
    );

    // Text components: the unquoted-string builtin call, quote starts and
    // escapes, and the closing bracket of a list.
    assert_eq!(suggestions("bossbar add minecraft:stone true"), ["("]);
    assert_eq!(
        suggestions("bossbar add minecraft:stone \""),
        ["\"", "'", "\\"]
    );
    assert_eq!(
        suggestions("bossbar add minecraft:stone [{\"text\":\"a\"},"),
        ["]"]
    );
    assert_eq!(suggestions("team add word extra"), ["("]);
}
/// ClientSuggestionProvider: block and column positions offer the targeted
/// block (`getRelevantCoordinates`), `Vec3` and `Vec2` the exact hit point
/// with two decimals (`getAbsoluteCoordinates`); with no block hit, `~`.
#[test]
fn coordinates_suggest_the_crosshair_block_or_hit_point() {
    let d = vanilla::dispatcher();
    let suggest = |reg: &Registries, input: &str| -> Vec<String> {
        let parse = d.parse(input, reg);
        d.suggestions(&parse, input.len(), reg)
            .1
            .into_iter()
            .map(|s| s.text)
            .collect()
    };
    let mut hit = reg();
    hit.target_block = Some([-29, 73, 8]);
    hit.target_point = Some(["-28.77".into(), "73.28".into(), "8.00".into()]);
    assert_eq!(suggest(&hit, "setblock "), ["-29", "-29 73", "-29 73 8"]);
    assert_eq!(
        suggest(&hit, "summon minecraft:pig "),
        ["-28.77", "-28.77 73.28", "-28.77 73.28 8.00"]
    );
    assert_eq!(
        suggest(&hit, "summon minecraft:pig -28.77 "),
        ["-28.77 73.28", "-28.77 73.28 8.00"]
    );
    // Vec2Argument: x and z.
    assert_eq!(
        suggest(&hit, "worldborder center "),
        ["-28.77", "-28.77 8.00"]
    );
    // An entity in front of the block (or no hit): the defaults.
    let none = reg();
    assert_eq!(suggest(&none, "setblock "), ["~", "~ ~", "~ ~ ~"]);
    assert_eq!(
        suggest(&none, "summon minecraft:pig "),
        ["~", "~ ~", "~ ~ ~"]
    );
}
#[test]
fn entity_arguments_suggest_the_selected_entity() {
    // EntityArgument.listSuggestions: getSelectedEntities (the crosshair
    // entity's UUID) joins the player names unless the argument takes
    // players only; GameProfileArgument and ScoreHolderArgument never ask.
    let uuid = "0b9c6a7e-3d1f-4a2b-9c8d-7e6f5a4b3c2d";
    let mut reg = reg();
    reg.selected_entities = vec![uuid.into()];
    let d = vanilla::dispatcher();
    let suggest = |input: &str| -> Vec<String> {
        let parse = d.parse(input, &reg);
        d.suggestions(&parse, input.len(), &reg)
            .1
            .into_iter()
            .map(|s| s.text)
            .collect()
    };
    assert_eq!(
        suggest("tp "),
        [
            "0b9c6a7e-3d1f-4a2b-9c8d-7e6f5a4b3c2d",
            "@a",
            "@e",
            "@n",
            "@p",
            "@r",
            "@s",
            "Player",
            "~",
            "~ ~",
            "~ ~ ~"
        ]
    );
    assert!(suggest("kill ").contains(&uuid.to_owned()));
    assert_eq!(suggest("kill 0b9"), [uuid]);
    for players_only in ["gamemode creative ", "op ", "scoreboard players set "] {
        assert!(
            !suggest(players_only).contains(&uuid.to_owned()),
            "{players_only}"
        );
    }
}
#[test]
fn whitespace_is_what_java_character_is_whitespace_says() {
    let java: Vec<u32> = [
        0x09..=0x0D,
        0x1C..=0x20,
        0x1680..=0x1680,
        0x2000..=0x2006,
        0x2008..=0x200A,
        0x2028..=0x2029,
        0x205F..=0x205F,
        0x3000..=0x3000,
    ]
    .into_iter()
    .flatten()
    .collect();
    let ours: Vec<u32> = (0..=0x10FFFF)
        .filter_map(char::from_u32)
        .filter(|c| Reader::is_java_whitespace(*c))
        .map(u32::from)
        .collect();
    assert_eq!(ours, java);

    let mut r = Reader::new("\u{1F}\u{3000} x");
    r.skip_whitespace();
    assert_eq!(r.peek(), 'x');
    for nbsp in ["\u{A0}", "\u{2007}", "\u{202F}", "\u{85}"] {
        let text = format!("{nbsp}x");
        let mut r = Reader::new(&text);
        r.skip_whitespace();
        assert_eq!(r.remaining(), text, "{:?} is not whitespace", nbsp);
    }

    let reg = reg();
    let parse = |text: &str| selector::parse(&mut Reader::new(text), &reg, true).is_ok();
    assert!(parse("@e[ type=minecraft:pig]"));
    assert!(parse("@e[\u{1F}type=minecraft:pig]"));
    assert!(!parse("@e[\u{A0}type=minecraft:pig]"));
}
#[test]
fn a_uuid_selects_by_entity_uuid() {
    // EntitySelectorParser.parseNameOrUUID: a UUID sets entityUUID and
    // includesEntities, never playerName (which findEntities checks first).
    let reg = reg();
    let mut r = Reader::new("2de5a9ad-2740-4058-835e-cf255e0d7798");
    let s = selector::parse(&mut r, &reg, true).unwrap();
    assert_eq!(s.uuid, Some(0x2de5a9ad_2740_4058_835e_cf255e0d7798));
    assert!(s.include_entities && s.player_name.is_none());
    let mut r = Reader::new("Steve");
    let s = selector::parse(&mut r, &reg, true).unwrap();
    assert_eq!((s.uuid, s.player_name.as_deref()), (None, Some("Steve")));
}
#[test]
fn smart_usage_matches_brigadier() {
    let d = vanilla::dispatcher();
    let usage = |name: &str| {
        d.smart_usage(0, 4)
            .into_iter()
            .find(|(n, _)| d.nodes[*n].name() == name)
            .unwrap()
            .1
    };
    assert_eq!(usage("gamemode"), "gamemode <gamemode> [<target>]");
    assert_eq!(usage("give"), "give <targets> <item> [<count>]");
    assert_eq!(usage("kill"), "kill [<targets>]");
    assert_eq!(usage("weather"), "weather (clear|rain|thunder)");
    assert_eq!(usage("tp"), "tp -> teleport");
    assert_eq!(
        usage("difficulty"),
        "difficulty [peaceful|easy|normal|hard]"
    );
}
#[test]
fn local_coordinates_follow_view() {
    // Facing south (yaw 0) moves +Z.
    let p = Coordinates::Local([0.0, 0.0, 2.0]).position([0.0, 64.0, 0.0], [0.0, 0.0]);
    assert!((p[2] - 2.0).abs() < 1e-6 && p[0].abs() < 1e-6);
    // ^1 (left) while facing south is +X.
    let p = Coordinates::Local([1.0, 0.0, 0.0]).position([0.0, 64.0, 0.0], [0.0, 0.0]);
    assert!((p[0] - 1.0).abs() < 1e-6, "{p:?}");
    let w = Coordinates::World([
        Coord {
            relative: true,
            value: 1.0,
        },
        Coord {
            relative: false,
            value: 5.0,
        },
        Coord {
            relative: true,
            value: 0.0,
        },
    ]);
    assert_eq!(w.position([10.0, 64.0, 3.0], [0.0, 0.0]), [11.0, 5.0, 3.0]);
}

#[test]
fn data_and_tag_commands_parse() {
    let (id, args) = run("data get entity @s Pos 2.5").unwrap();
    assert_eq!(id, "data.get");
    assert_eq!(args, ["target", "path", "scale"]);
    assert_eq!(run("data get block ~ ~ ~ Items[0]").unwrap().0, "data.get");
    assert_eq!(
        run("item modify entity @s weapon.mainhand a:b").unwrap().0,
        "item.modify"
    );
    assert_eq!(
        run("item modify block 1 2 3 container.0 a:b").unwrap().0,
        "item.modify"
    );
    assert_eq!(run("data get storage my:store").unwrap().0, "data.get");
    assert_eq!(run("data merge storage a:b {x:1}").unwrap().0, "data.merge");
    assert_eq!(
        run("data remove entity @s foo.bar[1]").unwrap().0,
        "data.remove"
    );
    let (id, args) = run("data modify storage a:b x.y insert 2 from entity @s Pos[0]").unwrap();
    assert_eq!(id, "data.modify");
    assert_eq!(
        args,
        ["target", "targetPath", "index", "source", "sourcePath"]
    );
    assert_eq!(
        run("data modify block 1 2 3 Text1 set string storage a:b x 1 3")
            .unwrap()
            .0,
        "data.modify"
    );
    assert_eq!(
        run("data modify storage a:b l append value [1,2]")
            .unwrap()
            .0,
        "data.modify"
    );
    assert!(run("data modify storage a:b l explode value 1").is_err());
    assert!(run("data get storage a:b {broken").is_err());
    assert!(run("data merge storage a:b 5").is_err());
    assert_eq!(run("tag @e[tag=!x] add foo").unwrap().0, "tag.add");
    assert_eq!(run("tag @s list").unwrap().0, "tag.list");
    // Selector options added for scoreboards and NBT.
    assert!(run("kill @e[scores={a=1..},team=red,nbt={x:1b},tag=t]").is_ok());
    assert!(run("kill @e[scores={a=1..]").is_err());
}

#[test]
fn smoke_commands_parse() {
    for line in [
        "tag @s list",
        "random value 1..6",
        "team list",
        "data get storage a:b",
        "scoreboard objectives list",
        "function test:a",
        "execute store result score #r t run function test:a",
        "schedule function test:a 20t",
        "datapack list",
        "bossbar list",
        "item replace entity @s hotbar.0 with minecraft:stone 3",
    ] {
        assert!(run(line).is_ok(), "{line}: {:?}", run(line).err());
    }
}

#[test]
fn execute_tree_covers_vanilla_forms() {
    for line in [
        "execute as @a at @s run say hi",
        "execute store result score @s x run data get entity @s Health",
        "execute store success bossbar minecraft:b value run say hi",
        "execute store result storage a:b out int 1.5 run time query gametime",
        "execute store result entity @s Air short 1 run say hi",
        "execute if score @s a = @s b run say hi",
        "execute unless score @s a matches ..5 run say hi",
        "execute if block ~ ~ ~ minecraft:stone",
        "execute if blocks 0 0 0 1 1 1 5 5 5 masked run say hi",
        "execute if biome ~ ~ ~ minecraft:plains",
        "execute if loaded ~ ~ ~",
        "execute if dimension minecraft:overworld",
        "execute if data entity @s Inventory[0]",
        "execute unless data storage a:b x run say hi",
        "execute if predicate a:b",
        "execute if function a:b run say hi",
        "execute if items entity @s hotbar.* minecraft:stone",
        "execute if items block 0 0 0 container.* *",
        "execute positioned over world_surface run say hi",
        "execute summon minecraft:pig run say hi",
        "execute on vehicle run say hi",
        "execute on passengers as @s run say hi",
        "execute rotated as @s facing entity @s eyes align xyz anchored feet in minecraft:overworld run say hi",
    ] {
        assert!(run(line).is_ok(), "{line}: {:?}", run(line).err());
    }
    assert!(run("execute positioned over nothing run say hi").is_err());
    assert!(run("execute on nobody run say hi").is_err());
    assert!(run("execute store result score @s").is_err());
    // 26.x's conditions.
    assert!(run("execute if slots block 0 0 0 container.*").is_err());
    assert!(run("execute if stopwatch a:b 1.. run say hi").is_err());
}

#[test]
fn function_and_misc_trees() {
    assert_eq!(run("function a:b").unwrap().0, "function");
    assert_eq!(run("function #a:tag {x:1}").unwrap().0, "function");
    assert_eq!(
        run("function a:b with storage c:d path.x").unwrap().0,
        "function"
    );
    assert_eq!(run("return 5").unwrap().0, "return.value");
    assert_eq!(run("return fail").unwrap().0, "return.fail");
    assert_eq!(run("return run say hi").unwrap().0, "say");
    assert_eq!(
        run("schedule function a:b 5s append").unwrap().0,
        "schedule.function"
    );
    assert_eq!(run("schedule clear a:b").unwrap().0, "schedule.clear");
    assert_eq!(run("random roll 1..20").unwrap().0, "random.roll");
    assert_eq!(
        run("random reset * 5 true false").unwrap().0,
        "random.reset"
    );
    assert_eq!(run("teammsg hi there").unwrap().0, "teammsg");
    assert_eq!(run("tm hi").unwrap().0, "teammsg");
    assert_eq!(
        run("bossbar set a:b color pink").unwrap().0,
        "bossbar.set.color"
    );
    assert_eq!(
        run("bossbar set a:b players @a").unwrap().0,
        "bossbar.set.players"
    );
    assert_eq!(run("bossbar get a:b max").unwrap().0, "bossbar.get");
    assert_eq!(
        run("item replace block 1 2 3 container.5 with minecraft:stone 5")
            .unwrap()
            .0,
        "item"
    );
    assert_eq!(
        run("item modify entity @s weapon.mainhand a:b").unwrap().0,
        "item.modify"
    );
    // 1.21.5's ItemCommands: one slot, no fill/override.
    assert!(run("item fill block 1 2 3 container.* with minecraft:stone 5").is_err());
    assert!(run("item replace block 1 2 3 container.* with minecraft:stone").is_err());
    assert_eq!(
        run("item replace entity @s armor.head from block 0 0 0 container.3")
            .unwrap()
            .0,
        "item"
    );
    assert_eq!(run("tick rate 40").unwrap().0, "tick.rate");
    assert_eq!(run("tick step 1s").unwrap().0, "tick.step");
    assert_eq!(run("reload").unwrap().0, "reload");
    assert_eq!(
        run("datapack enable \"file/x\" after \"file/y\"")
            .unwrap()
            .0,
        "datapack.enable"
    );
    assert!(run("bossbar set a:b value -1").is_err());
    assert!(run("item replace entity @s nowhere.0 with minecraft:stone").is_err());
}

#[test]
fn world_command_trees() {
    for (line, id) in [
        ("recipe give @s *", "recipe.give"),
        ("recipe take @a minecraft:stick", "recipe.take"),
        ("damage @e[limit=1] 5", "damage"),
        (
            "damage @s 3.5 minecraft:magic by @e[limit=1] from @s",
            "damage",
        ),
        ("damage @s 3 minecraft:fall at ~ ~ ~", "damage"),
        ("rotate @s 90 0", "rotate"),
        ("rotate @s facing entity @e[limit=1] eyes", "rotate"),
        ("rotate @s facing 0 64 0", "rotate"),
        ("playsound minecraft:entity.cow.ambient", "playsound"),
        (
            "playsound minecraft:block.stone.break block @s ~ ~ ~ 1 1 0.5",
            "playsound",
        ),
        ("stopsound @s", "stopsound"),
        ("stopsound @s * minecraft:ambient.cave", "stopsound"),
        ("stopsound @s music minecraft:music.game", "stopsound"),
        ("particle minecraft:smoke", "particle"),
        (
            "particle minecraft:dust{color:[1.0,0.0,0.0],scale:2.0} ~ ~ ~ 0.1 0.1 0.1 0 10 force @a",
            "particle",
        ),
        (
            "particle minecraft:block{block_state:\"minecraft:stone\"} ~ ~ ~",
            "particle",
        ),
        ("attribute @s minecraft:max_health get 2", "attribute.get"),
        (
            "attribute @s minecraft:max_health base set 40",
            "attribute.base.set",
        ),
        (
            "attribute @s minecraft:scale modifier add a:b 1.5 add_multiplied_base",
            "attribute.modifier.add",
        ),
        (
            "attribute @s minecraft:scale modifier remove a:b",
            "attribute.modifier.remove",
        ),
        (
            "attribute @s minecraft:scale modifier value get a:b 2",
            "attribute.modifier.get",
        ),
        ("ride @s mount @e[limit=1]", "ride.mount"),
        ("ride @s dismount", "ride.dismount"),
        ("spreadplayers 0 0 5 20 false @a", "spreadplayers"),
        ("spreadplayers ~ ~ 5 20 under 100 true @e", "spreadplayers"),
        ("forceload add 0 0 100 100", "forceload.add"),
        ("forceload remove all", "forceload.remove.all"),
        ("forceload query", "forceload.query"),
        ("forceload query ~ ~", "forceload.query"),
        (
            "fillbiome 0 0 0 10 10 10 minecraft:plains replace minecraft:desert",
            "fillbiome",
        ),
        ("worldborder set 100 5", "worldborder.set"),
        ("worldborder add -10", "worldborder.add"),
        ("worldborder center 5 5", "worldborder.center"),
        ("worldborder damage amount 1", "worldborder.damage.amount"),
        ("worldborder warning time 10", "worldborder.warning.time"),
        ("worldborder get", "worldborder.get"),
        (
            "loot give @s loot minecraft:chests/simple_dungeon",
            "loot.loot",
        ),
        ("loot spawn ~ ~ ~ kill @e[limit=1]", "loot.kill"),
        ("loot insert 0 0 0 mine 1 2 3 mainhand", "loot.mine"),
        (
            "loot replace entity @s hotbar.0 3 fish minecraft:gameplay/fishing 0 0 0",
            "loot.fish",
        ),
        (
            "loot replace block 1 2 3 container.5 loot minecraft:chests/x",
            "loot.loot",
        ),
    ] {
        assert_eq!(
            run(line).unwrap_or_else(|e| panic!("{line}: {e:?}")).0,
            id,
            "{line}"
        );
    }
    assert!(run("playsound minecraft:x invalid_source").is_err());
    assert!(run("particle minecraft:not_a_particle").is_err());
    assert!(run("damage @s -1").is_err());
    assert!(run("spreadplayers 0 0 5 0 false @a").is_err());
    assert!(run("worldborder warning distance -1").is_err());
    // 1.21.5's worldborder times are whole seconds, not TimeArgument.
    assert!(run("worldborder set 100 5s").is_err());
    assert!(run("swing").is_err());
    assert!(run("playsound minecraft:x ui").is_err());
    for (line, id) in [
        ("spawnpoint @s 1 2 3 90", "spawnpoint"),
        ("setworldspawn 1 2 3 ~45", "setworldspawn"),
        ("team modify a color reset", "team.modify.color"),
        ("schedule clear a:b c", "schedule.clear"),
        ("publish true creative 25565", "publish"),
    ] {
        assert_eq!(
            run(line).unwrap_or_else(|e| panic!("{line}: {e:?}")).0,
            id,
            "{line}"
        );
    }
    assert!(run("spawnpoint @s 1 2 3 90 0").is_err());
}

#[test]
fn place_template_tree() {
    for line in [
        "place template minecraft:igloo/top",
        "place template minecraft:igloo/top ~ ~ ~",
        "place template minecraft:igloo/top 1 2 3 clockwise_90 left_right 0.5 12 strict",
    ] {
        assert_eq!(
            run(line).unwrap_or_else(|e| panic!("{line}: {e:?}")).0,
            "place"
        );
    }
    assert!(run("place template minecraft:x ~ ~ ~ sideways").is_err());
    assert!(run("place template minecraft:x ~ ~ ~ none none 2").is_err());
}
#[test]
fn mod_commands_join_the_tree_for_every_player() {
    let reg = Registries {
        permission: 0,
        ..reg()
    };
    let d = vanilla::game_dispatcher().with_mod_commands(["where"]);
    for line in ["where", "where north 12"] {
        let parse = d.parse(line, &reg);
        assert_eq!(parse.executable().unwrap().1, MOD_COMMAND, "{line}");
    }
    let parse = d.parse("w", &reg);
    let names: Vec<String> = d
        .client_suggestions(&parse, 1, &reg)
        .1
        .into_iter()
        .map(|s| s.text)
        .collect();
    assert!(names.contains(&"where".to_owned()), "{names:?}");
    // The game's own tree is left as it was.
    assert!(vanilla::game_dispatcher().find("where").is_none());
}

#[test]
fn horizon_commands_are_off_unless_the_server_turns_them_on() {
    // By default the game runs vanilla's tree: /help lists no /pregen.
    assert!(vanilla::game_dispatcher().find("pregen").is_none());
    for dev in [false, true] {
        let vanilla_tree = vanilla::game_tree(dev, false, false);
        assert!(vanilla_tree.find("pregen").is_none());
        let d = vanilla::game_tree(dev, true, false);
        let parse = d.parse("pregen start 100 circle", &reg());
        assert_eq!(parse.executable().unwrap().1, "pregen.start");
        // Vanilla's commands are the same with or without it.
        assert_eq!(
            d.nodes[0].children.len(),
            vanilla_tree.nodes[0].children.len() + 1
        );
    }
}
/// `run` on a dedicated server's tree.
fn run_dedicated(input: &str) -> CmdResult<(String, Vec<String>)> {
    let reg = reg();
    let parse = vanilla::game_tree(true, false, true).parse(input, &reg);
    let (ctx, id) = parse.executable()?;
    Ok((
        id.to_owned(),
        ctx.args.iter().map(|a| a.name.clone()).collect(),
    ))
}
#[test]
fn profile_commands_parse_like_vanilla() {
    // OpCommand, DeOpCommands, BanPlayerCommands, PardonCommand and
    // WhitelistCommand: GameProfileArgument targets, admins only.
    let run = run_dedicated;
    assert_eq!(run("op Steve").unwrap().0, "op");
    assert_eq!(run("deop @a").unwrap().0, "deop");
    assert_eq!(run("pardon Steve").unwrap().0, "pardon");
    assert_eq!(run("ban Steve").unwrap().0, "ban");
    assert_eq!(
        run("ban Steve griefing the farm").unwrap().1,
        ["targets", "reason"]
    );
    for word in ["on", "off", "list", "reload"] {
        assert_eq!(
            run(&format!("whitelist {word}")).unwrap().0,
            format!("whitelist.{word}")
        );
    }
    assert_eq!(run("whitelist add Steve").unwrap().0, "whitelist.add");
    assert_eq!(run("whitelist remove @p").unwrap().0, "whitelist.remove");
    // GameProfileArgument: entity selectors are refused.
    assert_eq!(
        run("op @e").unwrap_err().message.plain(),
        "argument.player.entities"
    );
    assert!(run("whitelist add").is_err());
    let reg = Registries {
        permission: 2,
        ..reg()
    };
    let d = vanilla::game_tree(false, false, true);
    for line in ["op Steve", "ban Steve", "whitelist on"] {
        let e = d.parse(line, &reg).executable().unwrap_err();
        assert_eq!(e.message.plain(), "command.unknown.command", "{line}");
    }
}
#[test]
fn the_dedicated_commands_complete_from_the_servers_lists() {
    // OpCommand, DeOpCommands, PardonCommand, PardonIpCommand and WhitelistCommand: the server answers from
    // its own lists (vanilla's `.suggests(...)`, javap on the pinned 26.3 classes), not from the registries'
    // default of the one local player.
    let reg = Registries {
        permission: 4,
        players: vec!["Alex".into(), "Steve".into(), "Zed".into()],
        ops: vec!["steve".into()],
        banned_players: vec!["Griefer".into()],
        banned_ips: vec!["203.0.113.9".into()],
        whitelisted: vec!["Alex".into(), "Old".into()],
        ..reg()
    };
    let d = vanilla::game_tree(false, false, true);
    let suggest = |input: &str| -> Vec<String> {
        let parse = d.parse(input, &reg);
        d.suggestions(&parse, input.len(), &reg)
            .1
            .into_iter()
            .map(|s| s.text)
            .collect()
    };
    // Only the online players who are not operators (the match ignores case).
    assert_eq!(suggest("op "), ["Alex", "Zed"]);
    assert_eq!(suggest("op z"), ["Zed"]);
    assert_eq!(suggest("deop "), ["steve"]);
    assert_eq!(suggest("pardon "), ["Griefer"]);
    assert_eq!(suggest("pardon-ip "), ["203.0.113.9"]);
    // Add offers the online players who are not whitelisted; remove offers the list, online or not.
    assert_eq!(suggest("whitelist add "), ["Steve", "Zed"]);
    assert_eq!(suggest("whitelist remove "), ["Alex", "Old"]);
    // Nothing else changed: ban still completes by the argument type, with the selectors.
    assert!(suggest("ban ").contains(&"@a".to_owned()));
}
#[test]
fn only_a_dedicated_server_has_the_dedicated_commands() {
    // Commands.CommandSelection: an integrated server (single player, a LAN
    // world) registers no /op, /ban, /ban-ip, /banlist, /pardon, /pardon-ip,
    // /deop, /setidletimeout, /transfer, /whitelist, /save-all, /save-off, /save-on or /stop,
    // so /help and Tab don't offer them.
    let dedicated = [
        "ban",
        "ban-ip",
        "banlist",
        "deop",
        "op",
        "pardon",
        "pardon-ip",
        "save-all",
        "save-off",
        "save-on",
        "setidletimeout",
        "stop",
        "transfer",
        "whitelist",
    ];
    for dev in [false, true] {
        for horizon in [false, true] {
            let integrated = vanilla::game_tree(dev, horizon, false);
            let server = vanilla::game_tree(dev, horizon, true);
            for name in dedicated {
                assert!(integrated.find(name).is_none(), "{name}");
                assert!(server.find(name).is_some(), "{name}");
            }
            // includeIntegrated: /publish is the integrated server's alone.
            assert!(integrated.find("publish").is_some());
            assert!(server.find("publish").is_none());
            assert!(integrated.find("unpublish").is_none());
            assert_eq!(
                server.nodes[0].children.len(),
                integrated.nodes[0].children.len() + dedicated.len() - 1
            );
        }
    }
    assert!(vanilla::game_dispatcher().find("ban").is_none());
    assert!(vanilla::release_dispatcher().find("ban").is_none());
}
#[test]
fn a_dedicated_servers_admins_send_players_to_another_server() {
    // TransferCommand.register: LEVEL_ADMINS, `<hostname> [<port> [<players>]]`
    // with IntegerArgumentType.integer(1, 65535) for the port.
    let server = vanilla::game_tree(false, false, true);
    assert!(
        vanilla::game_tree(false, false, false)
            .find("transfer")
            .is_none()
    );
    let at = |level: u8| Registries {
        permission: level,
        ..reg()
    };
    for line in [
        "transfer example.net",
        "transfer example.net 25566",
        "transfer example.net 25566 Alex",
    ] {
        assert_eq!(
            server.parse(line, &at(3)).executable().unwrap().1,
            "transfer",
            "{line}"
        );
    }
    // The hostname is required.
    let e = server.parse("transfer", &at(3)).executable().unwrap_err();
    assert_eq!(e.message.plain(), "command.unknown.command");
    // Below LEVEL_ADMINS the node is not there at all.
    for level in [0, 1, 2] {
        let e = server
            .parse("transfer example.net", &at(level))
            .executable()
            .unwrap_err();
        assert_eq!(
            e.message.plain(),
            "command.unknown.command",
            "level {level}"
        );
    }
    // IntegerArgumentType.integer(1, 65535): port 0 is low, 65536 big.
    let e = server
        .parse("transfer example.net 0", &at(3))
        .executable()
        .unwrap_err();
    assert_eq!(e.message.plain(), "argument.integer.low");
    let e = server
        .parse("transfer example.net 65536", &at(3))
        .executable()
        .unwrap_err();
    assert_eq!(e.message.plain(), "argument.integer.big");
}
/// The root literals a player at `level` is offered (the chat's, client tree).
fn root_commands(d: &Dispatcher, level: u8) -> Vec<String> {
    let reg = Registries {
        permission: level,
        ..reg()
    };
    let parse = d.parse("", &reg);
    d.client_suggestions(&parse, 0, &reg)
        .1
        .into_iter()
        .map(|s| s.text)
        .collect()
}
#[test]
fn a_dedicated_server_keeps_seed_for_game_masters() {
    // Commands.java: SeedCommand.register(dispatcher, selection != INTEGRATED);
    // `checkPermissions` makes it require LEVEL_GAMEMASTERS instead of
    // LEVEL_ALL. A dedicated server's player without op can't use it (a seed
    // cracker's input on an SMP). 1.21.5 has no /version.
    for dev in [false, true] {
        for horizon in [false, true] {
            let integrated = vanilla::game_tree(dev, horizon, false);
            let server = vanilla::game_tree(dev, horizon, true);
            let open = root_commands(integrated, 0);
            assert!(open.contains(&"seed".to_owned()), "{open:?}");
            assert!(!open.contains(&"version".to_owned()), "{open:?}");
            assert_eq!(
                root_commands(server, 0),
                [
                    "help", "list", "me", "msg", "random", "teammsg", "tell", "tm", "trigger", "w"
                ]
            );
            let gm = root_commands(server, 2);
            assert!(gm.contains(&"seed".to_owned()), "{gm:?}");
            {
                let line = "seed";
                let player = Registries {
                    permission: 0,
                    ..reg()
                };
                // Brigadier: a node the source can't use is no node at all.
                let e = server.parse(line, &player).executable().unwrap_err();
                assert_eq!(e.message.plain(), "command.unknown.command", "{line}");
                assert_eq!(e.input.as_deref(), Some(line), "{line}");
                assert!(integrated.parse(line, &player).executable().is_ok());
                let op = Registries {
                    permission: 2,
                    ..reg()
                };
                assert_eq!(server.parse(line, &op).executable().unwrap().1, line);
            }
        }
    }
}
#[test]
fn a_dedicated_servers_admins_set_the_idle_timeout() {
    // SetPlayerIdleTimeoutCommand.register: LEVEL_ADMINS, and
    // IntegerArgumentType.integer(0) — zero turns the timeout off, and a
    // negative count of minutes is out of range.
    let server = vanilla::game_tree(false, false, true);
    let integrated = vanilla::game_tree(false, false, false);
    assert!(integrated.find("setidletimeout").is_none());
    let at = |level: u8| Registries {
        permission: level,
        ..reg()
    };
    // Below LEVEL_ADMINS the node is not there at all.
    for level in [0, 1, 2] {
        let e = server
            .parse("setidletimeout 5", &at(level))
            .executable()
            .unwrap_err();
        assert_eq!(
            e.message.plain(),
            "command.unknown.command",
            "level {level}"
        );
    }
    // The minutes are required: an incomplete command.
    let e = server
        .parse("setidletimeout", &at(3))
        .executable()
        .unwrap_err();
    assert_eq!(e.message.plain(), "command.unknown.command");
    for line in ["setidletimeout 0", "setidletimeout 5"] {
        assert_eq!(
            server.parse(line, &at(3)).executable().unwrap().1,
            "setidletimeout"
        );
    }
    // IntegerArgumentType.integer(0): argument.integer.low for -1 below 0.
    let e = server
        .parse("setidletimeout -1", &at(3))
        .executable()
        .unwrap_err();
    assert_eq!(e.message.plain(), "argument.integer.low");
    // Past i32 the number itself is unreadable.
    let e = server
        .parse("setidletimeout 2147483648", &at(3))
        .executable()
        .unwrap_err();
    assert_eq!(e.message.plain(), "parsing.int.invalid");
}

#[test]
fn time_argument_rounds_like_math_round_float() {
    let ticks = |input: &str| {
        let reg = reg();
        let parse = vanilla::dispatcher().parse(input, &reg);
        let (ctx, _) = parse.executable().unwrap();
        match ctx.args.iter().find(|a| a.name == "time").unwrap().value {
            Arg::Int(t) => t,
            ref other => panic!("{other:?}"),
        }
    };
    // 0.49999997 + 0.5 rounds up to 1.0 in f32, but Math.round is exact.
    assert_eq!(ticks("time set 0.49999997t"), 0);
    assert_eq!(ticks("time set 0.5t"), 1);
    assert_eq!(ticks("time add 2.5t"), 3);
    // TimeArgument.time() (minimum 0) for `add` as well in 1.21.5.
    let e = vanilla::dispatcher()
        .parse("time add -2.5t", &reg())
        .executable()
        .unwrap_err();
    assert_eq!(e.message.plain(), "argument.time.tick_count_too_low");
}

#[test]
fn a_dedicated_servers_owners_can_stop_and_save_it() {
    // StopCommand, SaveAllCommand, SaveOffCommand and SaveOnCommand:
    // Commands.hasPermission(LEVEL_OWNERS), an admin (3) gets none of them.
    let server = vanilla::game_tree(false, false, true);
    let at = |permission| Registries {
        permission,
        ..reg()
    };
    for (line, id) in [
        ("stop", "stop"),
        ("save-all", "save-all"),
        ("save-all flush", "save-all"),
        ("save-off", "save-off"),
        ("save-on", "save-on"),
    ] {
        assert_eq!(
            server.parse(line, &at(4)).executable().unwrap().1,
            id,
            "{line}"
        );
        assert!(server.parse(line, &at(3)).executable().is_err(), "{line}");
    }
}

#[test]
fn local_coordinate_missing_after_space_expects_a_coordinate() {
    // LocalCoordinates.readDouble: nothing left to read is ERROR_EXPECTED_DOUBLE,
    // with the cursor where it stopped; only a non-'^' character is "mixed".
    let reg = reg();
    let parse = |text: &str| {
        let mut r = Reader::new(text);
        let e = ArgType::Vec3 { center: true }
            .parse(&mut r, &reg)
            .map(|_| ())
            .unwrap_err();
        (e.key, e.cursor)
    };
    assert_eq!(parse("^1 "), ("argument.pos.missing.double".into(), 3));
    assert_eq!(parse("^1 ^2 "), ("argument.pos.missing.double".into(), 6));
    assert_eq!(parse("^1 ~"), ("argument.pos.mixed".into(), 0));
}

/// `execute … run` redirects back to the root, so a crafted deeply nested chain
/// recurses `parse_nodes` once per level. It must be rejected by the depth guard,
/// never overflow the parsing thread's stack (a stack overflow would abort this
/// test binary rather than let it pass).
#[test]
fn deeply_nested_execute_run_is_rejected_not_overflowed() {
    let mut deep = String::from("say hi");
    for _ in 0..400 {
        deep = format!("execute if entity @s run {deep}");
    }
    assert!(run(&deep).is_err());
}

/// The guard is high enough that real command chains still parse.
#[test]
fn shallow_execute_run_still_parses() {
    assert!(run("execute if entity @s run say hi").is_ok());
    assert!(run("execute as @a at @s run tp @s 0 0 0").is_ok());
}

/// `GameType.isValidId`: only the four game mode ids 0..=3 are valid, and
/// `GameMode::id` is the inverse of `from_name` for every mode.
#[test]
fn game_mode_ids_match_vanilla_game_types() {
    assert!(GameMode::is_valid_id(0) && GameMode::is_valid_id(3));
    assert!(!GameMode::is_valid_id(-1));
    assert!(!GameMode::is_valid_id(4));
    for mode in GameMode::ALL {
        assert!(GameMode::is_valid_id(mode.id()));
        assert_eq!(GameMode::from_name(mode.name()), Some(mode));
    }
    assert_eq!(
        GameMode::ALL.map(GameMode::id),
        [0, 1, 2, 3],
        "GameType.SURVIVAL .. SPECTATOR ids"
    );
}

#[test]
fn recipe_suggestions_offer_only_the_wildcard_in_the_oracle() {
    // RecipeCommand uses ResourceKeyArgument.key(Registries.RECIPE). The
    // parity oracle's Src lacks the RECIPE registry, so only `*` is suggested
    // here; a real 1.21.5 server suggests all 1373 recipe ids as well.
    let mut reg = reg();
    reg.learnable_recipes = vec!["minecraft:stick".into(), "minecraft:planks".into()];
    let d = vanilla::dispatcher();
    let suggest = |input: &str| -> Vec<String> {
        let parse = d.parse(input, &reg);
        d.suggestions(&parse, input.len(), &reg)
            .1
            .into_iter()
            .map(|s| s.text)
            .collect()
    };
    assert_eq!(suggest("recipe give @s "), ["*"]);
    assert_eq!(suggest("recipe take @s "), ["*"]);
    assert!(suggest("recipe give @s minecraft:stick").is_empty());
}

#[test]
fn player_selectors_limit_the_type_option() {
    for (line, cursor) in [
        ("execute if entity @a[type=player]", 25),
        ("execute if entity @p[type=zombie]", 25),
        ("execute if entity @r[type=!player]", 25),
        ("execute if entity @e[type=pig,type=!pig]", 34),
        ("execute if entity @e[type=!pig,type=pig]", 36),
        ("execute if entity @e[type=!pig,type=#tag]", 36),
        ("execute if entity @e[type=pig,type=#tag]", 34),
    ] {
        let e = run(line).unwrap_err();
        assert_eq!(
            e.message.plain(),
            "argument.entity.options.inapplicable",
            "{line}"
        );
        assert_eq!(e.cursor, cursor, "{line}");
    }
    assert!(run("execute if entity @e[type=pig]").is_ok());
    assert!(run("execute if entity @s[type=pig]").is_ok());
    assert!(run("execute if entity @e[type=!pig,type=!zombie]").is_ok());
    assert!(run("execute if entity @e[type=!pig,type=!pig]").is_ok());
    assert!(run("execute if entity @e[type=#tag,type=pig]").is_ok());
}

#[test]
fn selector_option_errors_report_after_the_option_key() {
    let reg = reg();
    for (text, key, cursor) in [
        ("@e[a=1]", "argument.entity.options.unknown", 3),
        ("@e[limit]", "argument.entity.options.valueless", 3),
        ("@e[team]", "argument.entity.options.valueless", 3),
        ("@a[type=player]", "argument.entity.options.inapplicable", 7),
        (
            "@e[type=pig,type=!pig]",
            "argument.entity.options.inapplicable",
            16,
        ),
        (
            "@e[type=!pig,type=pig]",
            "argument.entity.options.inapplicable",
            18,
        ),
    ] {
        let mut r = Reader::new(text);
        let e = selector::parse(&mut r, &reg, true).unwrap_err();
        assert_eq!(e.key, key, "{text}");
        assert_eq!(e.cursor, cursor, "{text}");
    }
    assert!(selector::parse(&mut Reader::new("@e[team=!red,team=blue]"), &reg, true).is_ok());
}

#[test]
fn block_property_missing_value_orders_its_arguments() {
    let e = run("setblock 1 2 3 oak_stairs[facing]").unwrap_err();
    assert_eq!(e.key, "argument.block.property.novalue");
    let c = e.message.component();
    assert_eq!(c["translate"], "argument.block.property.novalue");
    assert_eq!(c["with"][0]["text"], "minecraft:oak_stairs");
    assert_eq!(c["with"][1]["text"], "facing");
}

#[test]
fn component_nbt_sources_and_content_types_match_1215() {
    let decode = |text: &str| {
        let (tag, _) = horizon_world::nbt::parse_snbt(text).unwrap();
        component::decode(&tag)
    };
    assert_eq!(decode(r#"{"nbt":"a","entity":"@x"}"#), Ok(()));
    assert_eq!(decode(r#"{"nbt":"a","block":"not a pos"}"#), Ok(()));
    assert_eq!(decode(r#"{"nbt":"a[","entity":"@s"}"#), Ok(()));
    assert_eq!(decode(r#"{"nbt":"a","entity":"@s","separator":5}"#), Ok(()));
    assert_eq!(decode(r#"{"nbt":"a","entity":5,"storage":"a:b"}"#), Ok(()));
    assert_eq!(decode(r#"{"nbt":"a","source":"storage","storage":"a:b"}"#), Ok(()));
    assert_eq!(decode(r#"{"nbt":"a","storage":"..:x"}"#), Ok(()));
    assert!(decode(r#"{"nbt":"a","source":"storage","entity":"@s"}"#).is_err());
    assert!(decode(r#"{"nbt":"a"}"#).is_err());
    assert!(
        decode(r#"{"nbt":"a","storage":"Bad"}"#)
            .unwrap_err()
            .contains("No matching codec found")
    );
    assert!(
        decode(r#"{"object":"atlas","sprite":"item/porkchop"}"#)
            .unwrap_err()
            .contains("No matching codec found")
    );
    assert!(
        decode(r#"{"type":"nope"}"#)
            .unwrap_err()
            .contains("Unknown element name:nope")
    );
}

#[test]
fn component_1215_content_style_and_nested_codecs() {
    let decode = |text: &str| {
        let (tag, _) = horizon_world::nbt::parse_snbt(text).unwrap();
        component::decode(&tag)
    };
    // Typed content errors are the content codec's own errors.
    assert!(
        decode(r#"{"type":"text"}"#)
            .unwrap_err()
            .contains("No key text in MapLike[{type:\"text\"}]")
    );
    assert!(
        decode(r#"{"type":"selector","selector":"@x"}"#)
            .unwrap_err()
            .contains(
                "Invalid selector component: @x: argument.entity.selector.unknown at position 1: @<--[HERE]"
            )
    );
    // Selector accepts trailing text after a valid selector.
    assert_eq!(decode(r#"{"selector":"@a extra"}"#), Ok(()));
    // Click event actions, missing action error, and style fields.
    assert_eq!(
        decode(r#"{"text":"x","click_event":{"action":"custom","id":"a:b"}}"#),
        Err("Unknown element name:custom".into())
    );
    assert_eq!(
        decode(r#"{"text":"x","click_event":{"url":"https://a.b"}}"#),
        Err(r#"Input does not contain a key [action]: MapLike[{url:"https://a.b"}]"#.into())
    );
    assert_eq!(decode(r#"{"text":"x","shadow_color":-1}"#), Ok(()));
    assert_eq!(
        decode(r#"{"text":"x","shadow_color":[1.0,0.0,0.0,1.0]}"#),
        Ok(())
    );
    assert!(decode(r#"{"text":"x","shadow_color":"red"}"#).is_err());
    // Translatable fallback is lenient; with elements are validated.
    assert_eq!(decode(r#"{"translate":"x","fallback":5}"#), Ok(()));
    assert_eq!(decode(r#"{"translate":"x","with":[1,true,"a"]}"#), Ok(()));
    assert!(
        decode(r#"{"translate":"x","with":[{"bad":1}]}"#)
            .unwrap_err()
            .contains("No matching codec found")
    );
    // non_empty_list counts partial element errors as contents.
    assert_eq!(
        decode(r#"{"text":"x","extra":[{"text":"x","color":"nope"}]}"#),
        Err("Invalid color name: nope".into())
    );
}

#[test]
fn block_particle_accepts_block_state_nbt_and_trailing_space_reaches_dispatcher() {
    assert!(run("particle minecraft:block{block_state:{Name:\"minecraft:stone\"}} ~ ~ ~").is_ok());
    assert!(run(
        "particle minecraft:block{block_state:{Name:\"minecraft:oak_stairs\",Properties:{facing:\"north\"}}} ~ ~ ~"
    )
    .is_ok());
    assert!(run("particle minecraft:block{block_state:{Name:\"minecraft:stone\",Properties:5}} ~ ~ ~").is_ok());
    assert!(run("particle minecraft:block{block_state:\"stone\"} ~ ~ ~").is_ok());
    assert!(run("particle minecraft:flash{} ~ ~ ~").is_ok());
    let invalid = |line: &str| -> String {
        let e = run(line).unwrap_err();
        e.message.component()["with"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(
        invalid("particle minecraft:block{block_state:\"minecraft:nope\"}"),
        r#"Failed to parse either. First: Not a map: "minecraft:nope"; Second: Unknown registry key in ResourceKey[minecraft:root / minecraft:block]: minecraft:nope"#
    );
    assert_eq!(
        invalid("particle minecraft:block{block_state:\"Bad\"}"),
        r#"Failed to parse either. First: Not a map: "Bad"; Second: Not a valid resource location: Bad Non [a-z0-9/._-] character in path of location: minecraft:Bad"#
    );
    assert_eq!(
        invalid("particle minecraft:block{block_state:{}}"),
        "Failed to parse either. First: Input does not contain a key [Name]: MapLike[{}]; Second: Not a string"
    );
    assert_eq!(
        invalid("particle minecraft:block{block_state:{Name:5}}"),
        "Failed to parse either. First: Not a string; Second: Not a string"
    );
    assert_eq!(
        invalid("particle minecraft:block{block_state:5}"),
        "Failed to parse either. First: Not a map: 5; Second: Not a string"
    );
    assert_eq!(
        invalid("particle minecraft:block{block_state:{Name:\"minecraft:nope\"}}"),
        "Failed to parse either. First: Unknown registry key in ResourceKey[minecraft:root / minecraft:block]: minecraft:nope; Second: Not a string"
    );
    let e = run("particle minecraft:block{block_state:{Name:\"minecraft:stone\"}} ").unwrap_err();
    assert_eq!(e.message.plain(), "command.unknown.argument");
    assert_eq!(e.cursor, 62);
}
