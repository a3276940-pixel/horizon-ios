# Horizon on Minecraft 1.21.5

This branch (`port/1.21.5-merged`) moves Horizon from Minecraft 26.3 (protocol 777, data version 5023)
back to **1.21.5** (protocol 770, data version 4325): the client joins 1.21.5 servers (vanilla,
Fabric, Paper), the integrated and dedicated servers speak 1.21.5 and save worlds 1.21.5 opens,
and the iPad build runs it inside amethyst-shell. Going back is unusual (docs/version-ports.md
goes forward), so this page records what differs and what has been done.

## How 1.21.5 differs from 26.3

References below to 26.3 describe the source baseline for this reverse port, not the target
behavior. Other docs that still describe 26.3 behavior or main-branch architecture are historical
or main-branch references until checked against 1.21.5. The 1.21.5 evidence and acceptance rules
are summarized in [Parity status and acceptance](#parity-status-and-acceptance).

Measured with Horizon's own tools on the two jars (`tools/class_index.py`, the data generator
reports):

| | 26.3 | 1.21.5 |
| --- | --- | --- |
| Jars | unobfuscated | obfuscated: Mojang's ProGuard mappings rename them (below) |
| Packets | play 144 clientbound / 69 serverbound | 131 / 64, 104 and 61 renumbered |
| Blocks / states | 1286 / 35723 | 1104 / 27914 |
| Items | 1658 | 1396 |
| Data components | 122 | 96 (27 are 26.x only, `map_color` is 1.21.5 only) |
| Entity data serializers | 44 | 35 (`COMPOUND_TAG` is 1.21.5 only) |
| Block tags | +121 that 1.21.5 hard-codes in Java | 12 renamed or removed later |
| Worldgen data | material rules/conditions, block state providers and features are registries; density functions restructured | surface rules inline in noise settings, configured features/carvers, 1.21.5's density function types |

26.x is not 1.21.5 plus content: much of what 1.21.5 decides in Java code (plant support,
fluid flow, heightmaps, bounce, fall damage) 26.x reads from tags, attributes and registries.
Horizon's Rust follows 26.3, so each of those places must do what 1.21.5's code does.

## Done

- **Remapping.** `horizon-prepare` renames the obfuscated jars with Mojang's mappings
  (`crates/horizon-prepare/remap/Remap.java` on ASM; the mappings, ASM and JSR 305 are fetched
  once with SHA-1 checks) into `.local/minecraft/1.21.5/jars/named/`, and the exporters read
  those. Classpaths drop Windows' `\\?\` prefixes, which Java can't open.
- **The pin**: `research-lock.json`, `crates/horizon-core/src/version.rs` (generator taught the
  old pack format).
- **Exporters and oracles** compile and run on the 1.21.5 API (`Identifier` → `ResourceLocation`,
  registry loading, permission levels, `ConfiguredFeature`, the block model classes, ...);
  `Compat1215.java` holds what 26.3's API had and 1.21.5 lacks. `horizon-prepare` completes and
  writes a 1.21.5 resource folder.
- **Protocol 770**: packet ids regenerated; packets 26.x added get negative ids (never decoded,
  dropped when sent), `mount_screen_open` is 1.21.5's `horse_screen_open`. Entity data
  serializer ids, item data component ids and every component's stream codec (checked against
  the 1.21.5 classes with javap), item stacks count-first, `ResolvableProfile`.
- **Play packets checked against 1.21.5** (javap of each `write`): Login (no `online_mode`),
  CommonPlayerSpawnInfo (game types as bytes), LoginFinished (no session id),
  AcceptTeleportation (id only), AddEntity and SetEntityMotion (velocity last, three shorts),
  SetTime (day time and whether it ticks, as one clock), SetDefaultSpawnPosition (position and
  angle), light BitSets (long arrays), slot displays (1.21.5's eight types), advancements (the
  tree position inside the display), Interact (one packet with an action: attacks are action 1,
  using an entity sends INTERACT_AT then INTERACT as the vanilla client does).
  `buf::Absent` marks a 26.x field 1.21.5 doesn't send.
- **Joins vanilla 1.21.5**: the client logs in, configures and plays on a vanilla 1.21.5 server
  (Horizon's resource loader also reports the error a failed load returns). Checked in game:
  terrain, sky, mobs, chat, survival HUD, walking, breaking a block (drop picked up, server
  agrees), sneaking.
- **Player actions**: PlayerAction and PlayerCommand keep 26.x's numbers in the game and go out
  as 1.21.5's (`PlayerActionKind`, `PlayerCommandKind`); the shift key is sent as
  PRESS/RELEASE_SHIFT_KEY as 1.21.5's LocalPlayer does; 26.x's `punch` is 1.21.5's `swing`,
  sent for every swing of either hand (LocalPlayer.swing), as 1.21.5's client does.
- **Wire audit**: every class of `network/protocol/{game,common,configuration,login}` and the
  shared codecs (chat signing, effects, trades, sounds, number formats, command argument
  serializers) compared between 26.3's and 1.21.5's bytecode (read constructor, write, stream
  codecs). The differences found are ported: particles (1.21.5's registry ids and payloads, one
  speed, int count, particle last), explosions (centre, push, particle, sound), team parameters
  (options and colour before prefix/suffix, `ChatFormatting` ordinal), player rotation (two
  absolute floats), command argument type ids (1.21.5's registry, `color` for `team_color`, no
  `hex_color`), no 26.x `restricted` command node flag. Checked live with a stress run (items with
  components, particles, titles, boss bar, sidebar with team prefixes, entities of every kind,
  explosions, weather, advancements, recipes) and actions (place, break, eat, drop, swap hands,
  inventory clicks, attack, trading, `/rotate`): no packet skipped, no disconnect.
- **Custom Skins** (`mods/custom-skins`, capability `skins` in docs/mods.md): TLauncher and
  Ely.by skins by player name, for every player without a signed skin, as CustomSkinLoader
  shows them; checked on the 1.21.5 server (own and another player's skin, both ways) and in
  single player.
- **Block states** are saved as 1.21.5's `{Name, Properties}` (26.x writes `{id, properties}`);
  both are read.
- **World layout** is 1.21.5's (`save.rs`): the Overworld in the world folder, `DIM-1`, `DIM1`;
  `playerdata/`, `stats/`, `advancements/`; each dimension's saved data in `data/<id>.dat`
  (`chunks`, `raids`/`raids_end`, `scoreboard`, `map_<id>`, `idcounts`,
  `command_storage_<ns>`, `random_sequences`). What 26.x split out of level.dat (weather, day
  time, game rules, generator settings, world border, dragon fight, boss bars, scheduled
  events, wandering trader) is in level.dat again: Horizon's code keeps 26.3's forms and
  `horizon_world::datafix::level_parts` converts (reading runs 26.x's own fixes, writing is
  their inverse; the border's warning time is seconds in 1.21.5, ticks in 26.3). A
  single-player world's player is in `Data.Player` and `playerdata/`; respawn points use
  `angle`; chunk status `terrain` is saved as 1.21.5's `carvers` (`noise`/`surface` read as
  `biomes`, as 26.x's 5013 does). No FileFixerUpper: an older world is upgraded to 4325 in
  place, in its layout; the backup prompt is 1.21.5's, for a world from a newer version only.
- **Resources of another version** stop the client at start with what to copy
  (`check_resource_version`), instead of a crash while the title screen loads.
- **Biomes** read 1.21.5's `spawners`, `spawn_costs`, `creature_spawn_probability` and the
  `effects` colours (group sizes always drawn, as 1.21.5 does).
- **Sky**: 1.21.5 has no timelines; `environment.rs` computes the sky, fog, clouds, stars,
  sunrise and sky darkening with 1.21.5's formulas (ClientLevel, DimensionType,
  DimensionSpecialEffects, FogRenderer's weather part, Level.updateSkyBrightness), and
  `trig::float` is 1.21.5's float `Mth.sin`/`cos`. Not yet: FogRenderer's camera-dependent
  parts (render-distance blend, sunrise glow by view direction) and 1.21.5's LightTexture.
- **Heightmaps** use 1.21.5's per-state `blocksMotion()` (exported in facts.json).
- **Compat tags**: the 121 block tags 26.3 has and 1.21.5 lacks are added to the resources from
  26.3's definitions minus 26.x blocks (`tools/gen_compat_tags.py`,
  `crates/horizon-prepare/src/compat_tags.json`), so the code reading them runs. They
  approximate 1.21.5: see below.

- **Server wire (dedicated, LAN)**: SetEntityData goes through `entity_data_wire::wire_values`:
  Horizon's 26.3 indices (`entity_data_1215::MAP`) become 1.21.5's, and an entry leaves only if
  the type has that index with that serializer in `entity_layout_1215.rs` (the synched data of an
  instance of every 1.21.5 entity type; generated by `entity-layout/Probe.java` in the data
  folder), so age-lock, sound variants, hanging directions and 26.x-only types never reach the
  client; shoulder parrots are entity tags; bee and wolf anger is ticks left (an int). The
  configuration phase is 1.21.5's: 20 synchronized registries, known pack, features and tags
  equal a vanilla 1.21.5 server's (compared packet by packet with `vanilla-srv/capture.py`).
  Packets with 26.x-only ids are never sent. `entity-layout/PacketCheck.java` decodes a play
  capture (`vanilla-srv/play.py` with `DUMP=`) with 1.21.5's own codecs and checks entity data
  against the layout; recipe_book_add and update_advancements decode cleanly. The console prints
  command feedback and join/leave lines as the text alone, as vanilla's.

## To do, in order

1. **Join a 1.21.5 server** (the user's Fabric server): configuration (known packs, registry
   data of the 1.21.5 synced registries: no timelines, dialogs, environment attributes), play
   packets whose fields changed (login, respawn, chunk data, entity spawn, player info, chat,
   commands, recipes, advancements, particles...). Find each by connecting.
2. **Entity data indices** per entity type (lan/tracking.rs, the client's metadata readers)
   for 1.21.5's entity classes.
3. **Physics math**: `trig::sin`/`cos` are 1.21.5's float `Mth.sin`/`cos` (table and index
   checked against 1.21.5's `Mth` on all 65,536 entries and 200,000 angles; `Mth.atan2` is
   unchanged). The call sites were compared with 1.21.5's bytecode (`javap -c`) and fixed where
   they differed: the boat's push, clamp and dismount (`getCollisionHorizontalEscapeVector` with
   the float widths and `1.0E-5F`), `Projectile.shootFromRotation`/`shoot`/`updateRotation`
   (table angles, `Vec3.normalize`, `lerpRotation`), the trident's flight rotation and riptide
   push, AIM_DEFLECT (normalised look), the fishing hook's swimming fish, the old minecart's
   yaw and push axes, the new minecart's settling pitch, the minecart rider's input vector,
   `TntBlock` prime (`Math.sin`/`cos`), the shield's blocking angle, `Entity.lookAt` and
   `facing`, the phantom/guardian/vex/dolphin/llama/ravager/evoker/riders/village-siege
   formulas, `Mth.approach`/`approachDegrees` (`mobs/living.rs`), the daylight detector's sun
   angle (`Level.sun_angle_radians`) and a third-person body yaw. Tests hold values computed
   by 1.21.5's own classes under HotSpot (`dec-c2/oracle` in the data folder). Not done: the
   generic (non-strider) mount dismount spot (`mounts.rs` `dismount_location` is not
   `AbstractHorse.getDismountLocationForPassenger`), 26.x-only code (`apply_impulse`), and
   render-only angles (`to_radians()` in model and camera code).
4. **Tests on 1.21.5 data**: horizon-world's growth, placement and datafix tests read the
   prepared 1.21.5 resources and fail until worldgen (features: `Decode(Field("probability"))`)
   and saves are ported; horizon-protocol's tests are 1.21.5's now.
5. **Each compat tag** against the 1.21.5 code it stands for (e.g. 26.3 `blocks_fluid_flow` is
   `#blocks_motion` + signs; 1.21.5 `FlowingFluid.canHoldFluid` checks doors, signs, ladders,
   sugar cane, bubble columns, portals, structure void and `blocksMotion()`), then replace
   approximations by exact 1.21.5 logic.
6. **Physics and block behaviour**: bounce is 1.21.5's (`movement_restitution`: a horizontal
   collision stops that axis; on a vertical one the block under the feet acts, slime and beds
   throwing a falling entity back up unless it sneaks: `SlimeBlock`/`BedBlock`
   `updateEntityMovementAfterFallOn`). Left: fall damage, the survival rules marked
   `Unported1215:` in survival-rules.json, every `tools/test_*_parity.py` harness run on 1.21.5
   (their oracles compile against 1.21.5 for the prepare set; the rest need the same API port),
   and compat tags with other meanings in 1.21.5 (e.g. `can_glide_through`: 1.21.5's
   `onClimbable` has no gliding exception, so its 1.21.5 value is empty).
7. **World generation**: 1.21.5's features and carving on 26.3's terrain data; chunks match a
   frozen vanilla 1.21.5 world to 99.95% (overworld), 99.996% (nether), 99.999% (end), the rest
   mostly chunk decoration order. Status, the remaining differences (float vs double noise) and
   how to compare: docs/port-1.21.5-worldgen.md.
8. **Saves**: round trip done 2026-11-12 (the layout and level.dat are 1.21.5's, above). A copy
   of the user's world and a fresh world, both saved by `horizon-client --dedicated` (beds,
   signs, hanging signs, decorated pots, chests with pots, furnaces, banners, jukebox,
   spawner, area effect clouds, armor stand, item, pig), open in the vanilla 1.21.5 server
   without data fixer lines or codec errors, and `/data get block|entity` shows the same
   NBT. Fixed: block state palettes and `carriedBlockState` are always `{Name, Properties}`
   (26.x's bare name for a default state is "Not a map" to 1.21.5 and the section loads as
   air); bed half block entities (`{id,x,y,z}`, written for every bed, `data get block`);
   pot `sherds` and the `minecraft:pot_decorations` component are a list of four item ids;
   signs have no `allow_op_features` (run_command clicks always run); furnace timers are
   shorts, no `speed_multiplier`; brewing stand `BrewTime` short, `Fuel` byte, no totals;
   no empty `components` on block entities; no `VillagerDataFinalized`; area effect
   clouds are saved at all (they were dropped) with `Particle`/`potion_contents`.
   `cargo run -p horizon-client-core --example be_canonical_check -- WORLD region` checks
   `block_entity_nbt::canonical` against every block entity a vanilla server saved (all
   types in the user's world match except `keepPacked`, which vanilla only writes for loaded
   chunks). Left: other entity types were only spot checked (armor stand, pig, item, pot item:
   same keys as vanilla except default fields such as `Motion`/`Air`/`Invulnerable` missing
   on clouds); the user's copy `run/srv1` holds chunks an earlier Horizon wrote in 26.x form
   (bare palette names): vanilla reads those as air, so a world Horizon touched before this
   fix needs the chunks regenerated or restored; IsRespawning is written by
   `level_parts` (the respawn stage itself is not kept, as in 1.21.5).
9. **Server-side mods** of the user's Fabric server (Carpet, Lithium, Alternate Current,
   WorldEdit, Axiom, Servux, Distant Horizons, Fastback, ShulkerFix) as Horizon mods.
10. **iPad**: the amethyst-shell IPA from this branch (CI), resources prepared from 1.21.5.
11. **Command tree** (single player, LAN, the dedicated server): done 2026-11-09. Horizon's tree
    (`horizon-command`) matches 1.21.5's commands report node for node (names, kinds, parsers,
    executable nodes; checked with the probe's `command_parse_fixture tree` dump against
    `commands.json`), and the executors follow 1.21.5's command classes: no compute, dialog,
    fetchprofile, posteffect, stopwatch, swing, unpublish, version, waypoint, `datapack create`,
    `execute if slots|stopwatch`, `data modify ... compute`, `item fill|override` or the `ui`
    sound source; `time set day|noon|night|midnight|<time>`, `add`, `query daytime|gametime|day`
    ("Set the time to %s", "The time is %s"); `gamerule` by 1.21.5's ids
    (`gamerules::RULES_1215`, mapped onto the 26.x rules Horizon keeps; `doFireTick` and
    `allowFireTicksAwayFromPlayer` onto the fire spread radius, `spawnChunkRadius` kept in
    level.dat and driving the Overworld's `START` spawn-chunk ticket (`game/levels.rs spawn_ticket_at`); unbounded integers, no "already set" error); `worldborder` times in whole
    seconds (and the border packets in 1.21.5's units: lerp milliseconds, warning seconds);
    `spawnpoint`/`setworldspawn` with an `angle` (the latter Overworld only); `publish
    [allowCommands [gamemode [port]]]` (the published mode is forced on joining guests, as
    `getForcedGameType`); `item` is ItemCommands 1.21.5 (one `item_slot`, 1.21.5's slot ids
    with `villager.N`); `execute if items` counts with `item_slots`; team colours are
    ColorArgument with `reset`; `place feature` takes a configured feature key; `schedule
    clear` a greedy string. The child order (`vanilla_order.rs`, and `lan/command_order.rs`
    for the packet) is 1.21.5's registration order, written from the named jar by a small
    oracle (`Commands(ALL)` + `ArgumentUtils.serializeNodeToJson`).
12. **Screens** (2026-11-09, in progress): the pause menu is 1.21.5's PauseScreen (Give
    Feedback and Report Bugs, or Feedback... and Server Links; Open to LAN while a singleplayer
    world is unpublished, else Player Reporting; FeedbackSubScreen), Open to LAN is
    ShareToLanScreen (game mode guests are forced into, Allow Commands for everyone, port; in
    `lan_screen.rs`, shown as `Screen::WorldOptions`), and Create World's Game Rules is
    EditGameRulesScreen over 1.21.5's rules (no search box, `gamerule.<id>` names,
    categories in enum order). 26.x's friends button and dialog additions are gone from the
    pause menu. Video Settings is VideoSettingsScreen's list (Fullscreen Resolution, Biome
    Blend, then Graphics Fast/Fancy/Fabulous! ... View Bobbing); Graphics sets the leaves,
    weather radius, vignette and improved transparency 26.x split it into (`Settings::
    graphics_mode`); the 26.x-only video options live on Horizon Graphics. Left: the other
    option screens against 1.21.5's, the options search box (Horizon's), ReceivingLevelScreen,
    ServerLinksScreen (26.x shows a dialog). Edit Server Info is EditServerScreen's (addServer.*).
    Translation keys the client still uses that 1.21.5's lang lacks (a scan of the sources,
    2026-11-09; sound event ids aside) point at the rest of 26.x's UI: options_ui (40: Graphics
    API, presets, texture filtering, chunk fade, music frequency and toast, Invert Mouse X/Y,
    chat drafts, in-game notifications, Ctrl-click emulation...), the F3 debug options screen
    and entries (debug.options.*, key.debug.debugOptions/fpsCharts/networkCharts...,
    debug.improvedTransparency), BookSignScreen (book.sign.*), book and recipe book
    page button narrations, the pack and buffet search boxes. StatsScreen is 26.x's (tabs at the
    top; 1.21.5 has General/Items/Mobs buttons, 120 wide, over Done in a 58 pixel footer). The
    singleplayer loading map keeps 26.x's radius (1.21.5: spawnChunkRadius + 1 + the generation
    pyramid's radius). Since 2026-11-09 also done: Server Links (ServerLinksScreen), clicked
    commands (no confirmation; its plumbing is gone), server dialogs
    (ShowDialog/ClearDialog, /dialog, the Quick Actions key, the dialog registry), the
    code of conduct (screen, packets, `enable-code-of-conduct`), Realms join codes,
    Sound/Chat/Accessibility/Mouse/Controls/Online option lists, loading screen texts, and the F3 screen:
    DebugScreenOverlay's fixed lists (game/debug_lines.rs, formats in debug_overlay.rs) at the
    GUI scale under screens; 26.x's Debug Options screen, entries, profiles and
    debug-profile.json are gone; hitboxes and chunk borders are plain switches. F3 still
    differs: no `Java:` line and memory lines only on Linux (no JVM), `AS:` is `??` (26.x noise
    data), no `Blending: Old`, `pU`/`aB` always 0, no profiler pie, wgpu GPU names; the debug keys are still 26.x's rebindable `key.debug.*` (with F3+V and F3+X
    extras) and 1.21.5's chunk debug keys are not there.

## Parity status and acceptance

The recorded differential results are in the external working-data file
[`horizon-1.21.5-data/parity-1215.md`](../../horizon-1.21.5-data/parity-1215.md), not a claim that
the whole port is complete. It records individual harness outcomes against the remapped vanilla
1.21.5 jars. PASS applies only to the named harness and corpus; DIFF means behavior differs;
HARNESS and NOPORT mean there is no valid behavior verdict yet. Use its dated result and caveats,
not an undated summary or a 26.3 parity page, when judging current coverage.

Acceptance for a parity fix: identify the matching vanilla 1.21.5 behavior, run a focused
regression or differential harness that reaches the changed path, and report exact case counts
and any remaining differences. A harness setup failure is not a pass. Claims of complete parity
require coverage evidence beyond a passing individual harness. Refresh the dated result record
when results change; retain unresolved cases as explicit follow-up work.

## Tools

- `tools/gen_compat_tags.py 26.3/block-tags.json 1.21.5-resources` regenerates the compat tags.
- `tools/generate_packet_ids.py --report <1.21.5 packets.json>`: `ALIASES` and `ABSENT` list
  the 26.x packets Horizon models.
- Class diffs: `tools/class_index.py` on both versions' named jars, then compare per package.

## After merging upstream (3d9ad52, 2026-11-05)

Branch `merge/upstream-2026-11-05`. Checked on it: the dedicated server opens a copy of the user's world and
a Horizon client joins it; the client joins vanilla 1.21.5 and mines, opens menus, chats and fights there; a new
singleplayer world loads without drowning; chunks compare with vanilla as before. Beds and filled maps draw.
Since then (2026-11-08): spectator post effects run 1.21.5's own post shaders (loose uniforms as one
block, `Position` from the vertex index); item component hashes (container clicks) match vanilla 1.21.5 on
all 3197 vectors of `VanillaItemHashOracle` (every default component of every item plus fixtures:
`cargo run -p horizon-protocol --example item_hash_parity -- corpus.tsv registries.tsv`; a sample is
vendored in `crates/horizon-protocol/tests/data` and checked by `tests/item_hash.rs`); player-head
profiles, goat horn instruments and `enable-command-block` are 1.21.5's. `horizon-protocol` and
`horizon-server-files` tests pass; the older-server adapter's tests and four 26.3 hash-vector tests are
ignored with a reason.
Left: the iOS target only passed `cargo check`, not a real build; `destroy_oit_stage_*` sprites (26.x)
are missing from 1.21.5's resources (logged at startup); WebAssembly mods are gone upstream, server mods
have to be native mods (ChatGPT drafts of WorldEdit's core, Alternate Current-style wire and
Fastback-style backups: horizon-1.21.5-data/chatgpt-tasks).
