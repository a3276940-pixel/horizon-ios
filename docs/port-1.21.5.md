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
- **Client-file datafixers (1.21.5, 2026-12-25)**: 1.21.5 has only the `HOTBAR` and `OPTIONS`
  client DataFixer types (`DEBUG_PROFILE` is 26.x-only, absent in 1.21.5; `Ty::DebugProfile`
  removed). `hotbar.rs` follows 1.21.5: `DataVersion` int default 1343; below 1022 all rows are
  empty (unknown `hotbar` type); non-compound row entries are dropped for every version (bare
  strings are never stacks); a non-list row `i` drops rows `i..8`; `hotbar.nbt` is written
  uncompressed, big-endian with an empty root name, in place (no gzip, no `_old` backup, vanilla
  1.21.5 `NbtIo.write`), while `load` keeps a tolerant gzip fallback; unit tests added.
  `options_fixes.rs` holds exactly 1.21.5's ten OPTIONS fixers (505 `useVbo=true`, 816 lower-case
  `lang`, 1344 GLFW3 key, 1446 key translation, 1936 `textBackgroundOpacity`, 2558
  `swapHands`→`swapOffhand`, 3201 `programmer_art`, 3214 `ao`, 3319 `onboardAccessibility=false`,
  3943 `menuBackgroundBlurriness`) with wrapping, UTF-16 and Java lower-case (final sigma)
  handling and unit tests; 26.x-only 2556/4651/4661/4892 are removed. `datafix/mod.rs` has its
  stale module comment corrected and drops the 26.3-only `V3818_5` plain-string item-stack read
  hook (`UNPACK_PLAIN_ID`; 1.21.5 has no string item-stack form). Verified: `horizon-world --lib
  datafix` 28 passed/0 failed, `horizon-client-render --lib options_fixes` 13 passed/0 failed,
  `horizon-client-core --lib block_entity_nbt` 14 passed/0 failed; `be_canonical_check` builds.
  `options_file.rs` and `tools/test_options_parity.py` are now migrated to exact 1.21.5
  (91-key `processOptions` table in order, `graphicsMode` Id enum with `fancyGraphics` legacy
  fallback, 1.21.5 GLFW/mouse `key_names` tables and `InputConstants.getKey` semantics, Gson
  single-value `JsonParser.parseReader(JsonReader)` parsing, 10 `SoundSource` categories
  without `ui` and pause-all); verified by `test_options_parity.py` PASS (14,703 cases /
  2,117,372 output lines) and render unit tests (`options` 103 passed/2 ignored, `sound` 35,
  `audio` 22, `settings` 31, `graphics` 52).
- **Resources of another version** stop the client at start with what to copy
  (`check_resource_version`), instead of a crash while the title screen loads.
- **Biomes** read 1.21.5's `spawners`, `spawn_costs`, `creature_spawn_probability` and the
  `effects` colours (group sizes always drawn, as 1.21.5 does).
- **Sky and fog**: 1.21.5 has no timelines; `environment.rs` computes the sky, fog, clouds,
  stars, sunrise and sky darkening with 1.21.5's formulas (ClientLevel, DimensionType,
  DimensionSpecialEffects, FogRenderer's weather part, Level.updateSkyBrightness), and
  `trig::float` is 1.21.5's float `Mth.sin`/`cos`. `fog.rs` has `FogRenderer.computeFogColor`'s
  camera-dependent parts (the render-distance sky-colour blend, sunrise glow along
  `Camera.getLookVector`, effect/void darkness, water-vision brightening) and `setupFog`
  (terrain/sky ranges, fluid and effect fog, the Nether's foggy effect, closer-water-fog
  biomes), and `light_texture.rs` evaluates 1.21.5's `LightTexture.updateLightTexture` uniforms
  and `lightmap.fsh` into the 16×16 lightmap (packed-light helpers included).
- **Heightmaps** use 1.21.5's per-state `blocksMotion()` (exported in facts.json).
- **Compat tags**: the 121 block tags 26.3 has and 1.21.5 lacks are added to the resources from
  26.3's definitions minus 26.x blocks (`tools/gen_compat_tags.py`,
  `crates/horizon-prepare/src/compat_tags.json`), so the code reading them runs. They
  approximate 1.21.5: see below.
- **1.21.5 parity harnesses and oracle audit (2026-12-25)**: the oracle audit is **324/348
  compile and 24 fail** (22 own-source, 0 helper-only, 2 both: `VanillaBreakingModelOracle`
  via helper `VanillaSectionMeshOracle`, `VanillaChatScreenOracle` via helper
  `VanillaPackScreenOracle`), 0 timeouts; 31 oracles were rewritten across 3 passes and all
  compile, and the remaining 24 are marked with `RETIRED 1.21.5:` headers and per-file
  retire/replace plans in [audit](port-1.21.5-oracles.md) (no oracle deleted). Worldgen
  parity is 17,526 commands / 1,297,681 matching lines per jar on native 1.21.5 JSON
  (output sha256 `664e1eab4b1b2efd50496355fa53921f122cbcf3bd8c91f35c3b69767b6a03ed`;
  final 2026-12-29 report sha256 `b3941c3e959c…` (127456 B, sources 658,
  fixtures 7, stale 0/0, rust_out `664e1eab4b1b`);
  historical 2026-12-27 post-fix queue2 report sha256
  `282559a5afb1d032b6a9a86461f6151d4f722c86d70036f245ef384a552f6a4b`
  (127456 B); earlier `59594c9d821e1a50edcbcae3e9dbeca1d811837cfcacec7dea7e97c716ed1b5e` historical),
  density parity is 6,669 commands / 10,607 lines per jar (output sha
  `dfbffc05a2991bb1124fc7426953674c02daba00e5aa354736b8b1ee06a58117`, confirmed final
  sweep), and noise parity is 6,230 commands / 6,230 matching lines per jar (60 native
  noises; output sha256
  `967352ce5deaa0f2fa11bbe1d8f811fcba8c179ce81694801a401441b05fe95e`, report sha256
  `edb3aa031d33f3442b75edd6f3220a4046af139625653b8953c58d2625afb6fa`,
  13473 B, rust_out `967352ce5dea`, 6,230 matched refs on the final 2026-12-29
  refresh). The
  native 1.21.5 terrain data switch is largely complete in prepare and runtime with the
  prepared-26.3 fallback retained (details in
  [worldgen](port-1.21.5-worldgen.md)). The native 1.21.5 terrain parity harness rewrite is
  verified: both jars match Rust on **7,948,872 terrain-fill output lines**
  (`server: 7,948,872 terrain-fill output lines match Rust` and `client: 7,948,872 ...`,
  `Scoped terrain-fill parity passed`; report `.local/rust-terrain-parity/report.json`:
  114 fixtures, 200 fill_calls, 61 noise_aquifer_fixtures, 24 structure_density_fixtures,
  27,914 block_states, 191 block_tag_files; output sha256 `022a8b0e…`, report sha256
  `8df808f404bb14b29b563d56052fd03065f20aa654d2b4db221c3cfa3e00b516` (55197 B,
  rust_out `022a8b0e5a76`, 7,948,872 matched lines; 23s final 2026-12-29
  refresh, same sha as the 2026-12-27 post-fix refresh; earlier `2e976136…`,
  78s historical); hashes current;
  older 7,950,873 lines / 35,723 block states wording is historical). The biome datapack
  residual is resolved
  (`ruined_portal.rs`/`processor.rs` fixes; details in item 7 and
  [worldgen](port-1.21.5-worldgen.md)). Recorded harness results (block survival,
  feature-graph, feature-region, tree-feature, simple-block, state-provider, entity-fluid,
  entity-particles, fluid-flow, worldgen-random, biome-temperature, material-system) are
  in items 6-7. Final sweep state (2026-12-29 final refresh after source freeze,
  `final-refresh-20261229-115805`; start 2026-12-29 11:58:05Z / 14:58:05 MSK,
  done 12:26:29Z / 15:26:29 MSK): all 22 required worldgen-family reports
  are present and current; optional extra present 1/1; total stale sources 0;
  total stale fixtures 0; `ALL REPORTS CURRENT`; no STALE/ERROR. Refresh runs:
  worldgen-refresh-3a rc0 268s, 3b rc0 220s, 3c rc0 402s (E3 state_provider
  82,277,718 lines/jar match, report sha256
  `66612c4c56371ff14e24580edb707e2b4ac7eb36c053fc40e4438b2388a3e7ec`,
  60521 B, rust_out `ece37afacda8`), terrain rc0 23s, worldgen rc0 98s.
  Batch5 rc0 1s at 2026-12-29 15:14:56 MSK
  (`phase4-logs/report-check-20261229-151456.log`): `expected present 22/22,
  missing: none`; `optional extra present 1/1`; `total stale sources: 0`;
  `total stale fixtures: 0`; `ALL REPORTS CURRENT`. Key final report hashes:
  worldgen report sha256 `b3941c3e959c…` (127456 B, sources 658, fixtures 7,
  stale 0/0, rust_out `664e1eab4b1b`, 17,526 commands / 1,297,681 matched
  lines); tree-feature report sha256
  `1901a32fcc75b2f282ada69c48c1abc6532c657203a116758f3b7e119c2a4a28`
  (57436 B, rust_out `d768a6920f84`, 8,364 fixtures / 1,018,320 matched
  lines); state-provider report sha256
  `66612c4c56371ff14e24580edb707e2b4ac7eb36c053fc40e4438b2388a3e7ec`
  (60521 B, rust_out `ece37afacda8`, 82,277,718 lines/jar match); terrain
  report sha256 `8df808f404bb14b29b563d56052fd03065f20aa654d2b4db221c3cfa3e00b516`
  (55197 B, rust_out `022a8b0e5a76`, 114 fixtures, 7,948,872 matched lines);
  noise report sha256 `edb3aa031d33f3442b75edd6f3220a4046af139625653b8953c58d2625afb6fa`
  (13473 B, rust_out `967352ce5dea`, 6,230 matched refs); entity-particles
  report sha256 `8cf7d4e67a55…` (2304 B, out `ec34f2d90372`, 9,240 matched
  lines). Batch 4 final (`SKIP_DEFAULT=1`; log
  `heavy-queue/final-refresh-20261229-115805/batch4.log`): tall F1 rc0 543s
  (start 15:14:57 MSK), biome F2 rc0 149s (start 15:24:00 MSK); optional
  default F3 SKIPPED `SKIP_DEFAULT=1` (not a pass); `Batch 4 finished: all
  steps passed`. Historical/superseded: 2026-12-27 post-fix queue2 refresh
  (`heavy-queue/run2-20261227-071650`): 18 rerun harnesses C1 optional +
  C2-C11/D1-D4/E1-E4 PASS; 20 horizon-world-dependent reports refreshed
  11:23:47-11:39:31 +0300 (worldgen-refresh-3a run `20261227-112342` rc0
  194s; 3b run `20261227-112656` rc0 225s; 3c run `20261227-113041` rc0 406s;
  terrain rc0 23s; worldgen rc0 101s); batch5 rerun
  (`report-check-20261227-113931.log`, sha256
  `d329b7d469fa75a7691d8591c143c0a6ae745ad0eac29de272193e2d9a271378`, 6097 B)
  rc=0 1s at 2026-12-27T08:39:31-32Z (battery 91%); tree-feature report then
  `1901a32f…` (57436 B, sources 442 stale_s=0, fixtures 16 stale_f=0; 8,364
  fixtures / 1,018,320 lines per jar); worldgen report then
  `282559a5afb1d032b6a9a86461f6151d4f722c86d70036f245ef384a552f6a4b`
  (127456 B, mtime 11:39:31 +0300); Batch4 post-fix datapack run
  `20261227-114026` (`phase4-logs/batch4-post-fix-20261227-084026.log`,
  started 08:40:26Z, battery 92%): tall F1 rc0 563s battery 93%, biome F2 rc0
  155s battery 94%, each 4242-terrain/12345-full/4242-full: 4 chunks,
  differing chunks 0 (blocks 0, biome cells 0, block entities 0), optional
  F3 skipped. Earlier historical: post-rollup concurrent
  `crates/horizon-world/src/loot.rs` and `suffocation.rs` edits (pre-refresh
  stale_s=40 at 2026-12-27 03:13-05:12Z checks; `40306523…`/`e1114f2f…`)
  were cleared by the 2026-12-27 queue2 refresh. No pending datapack refresh
  or worldgen heavy item remains (final refresh complete 2026-12-29).
  Battery guard hysteresis unchanged: continue while battery >=20% once
  started, pause/wait to >=90% only below 20% (initial/restart gate >=90% by
  queue); scheduler policy is gate-before-job / no mid-run kill; disk gate
  current **10 GiB** (10,485,760 KB; earlier 2026-12-27 runs used 15 GiB,
  historical). Details in [worldgen](port-1.21.5-worldgen.md) and
  `phase4-verify.md`.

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
   by 1.21.5's own classes under HotSpot (`dec-c2/oracle` in the data folder). Dismounting
   follows 1.21.5 (`mounts.rs`: `AbstractHorse`'s pose-first side scan, `Pig`'s eight
   offsets, `Entity`'s on top for the rest; `mobs/riders.rs`: only `Pig` looks beside the
   vehicle); the 26.x-only `apply_impulse` uses 1.21.5's `Mth` angles, as do the render-only
   sky disc, sunset fan, fog sun side and shader-pack sky angles. The following angle/math
   pass replaced remaining libm/double-radian uses at gameplay and render call sites:
   `Entity.calculateViewVector` is shared (`horizon_world::view_direction::view_vector`) by
   view rays, structure-test rays and billboards; `Camera.setRotation` and
   billboard/orb/eye/elder/fishing orientations use JOML `Quaternionf.rotationYXZ`/
   `Matrix4f.rotation`; `Mth.sin`/`Mth.cos` tables drive experience orbs, dragon
   flight/parts, boat/minecart hurt and paddle poses, leads/leash rope points,
   nautilus/happy ghast ridden math, end flash and particle renderers; potions use
   `Projectile.shootFromRotation`'s float products; nether portal rotation uses
   `(float)Math.toRadians`; item frames use f32 degrees; locator-bar and fishing focal
   tangents, shader-pack shadow/projection math and frame interpolation use HotSpot-matching
   `jmath`/fdlibm (`jmath::tan` is now fdlibm on every target); `camera::view_matrix` is
   JOML's rotation matrix and world/hand/shadow/panorama projections use
   `camera::perspective`. Unit tests pin the changed values (`horizon-core jmath`,
   `horizon-client-render` camera/projection/pack tests, leash/lead tests). Left: remaining
   `to_radians()` sites in model renderers outside that pass (for example `mobs/render.rs`,
   `first_person.rs`, `block_entity_render.rs`, armor stands/maps/anim).
4. **Tests on 1.21.5 data** (2026-12-25): the prepared 1.21.5 resources load and the
   growth/placement tests pass. Final verified test counts (2026-12-25): `horizon-core
   --lib` 152 passed/0 failed/3 ignored, `horizon-core --tests` 8 passed (integration
   `carving_bounds` 2, `density_world_fields` 6), `horizon-world --lib --
   --test-threads=1` 483 passed/0 failed/2 ignored (485 run; the earlier 477 was before
   the 6 new `ruined_portal`/`block_age` regression tests; `material_rule_specialization`
   updated to 1.21.5 TemperatureHelperCondition/LazyYCondition cached semantics; new
   `native_final_density_includes_the_beardifier` and
   `height_queries_use_the_preliminary_surface_for_aquifers`), `horizon-prepare --lib`
   69 passed, `horizon-world --test material_rule_specialization` 5 passed, `material_stage`
   2, `carving_stage` 1 and `carver_generation` 3 passed (all 0 failed). Earlier counts
   (146/450/67, 449 baseline runs, and 3 material_stage+carving_stage) are historical.
   Final Python unittests: `tests.test_terrain_parity` 2 OK; `python3 -m unittest discover
   -s tests -p 'test_*worldgen*.py'` Ran 13 OK; `-p 'test_material_*.py'` Ran 16 OK;
   `tests.test_noise_parity` 2 OK. The datafix tests pass (`horizon-world --lib datafix`
   28 passed/0 failed); `horizon-protocol`'s tests are 1.21.5's now. The 6 new regression
   tests (4 `ruined_portal`, 2 `block_age`) are included in the 483 count.
5. **Each compat tag** against the 1.21.5 code it stands for (e.g. 26.3 `blocks_fluid_flow` is
   `#blocks_motion` + signs; 1.21.5 `FlowingFluid.canHoldFluid` checks doors, signs, ladders,
   sugar cane, bubble columns, portals, structure void and `blocksMotion()`), then replace
   approximations by exact 1.21.5 logic.
6. **Physics and block behaviour**: bounce is 1.21.5's (`movement_restitution`: a horizontal
   collision stops that axis; on a vertical one the block under the feet acts, slime and beds
   throwing a falling entity back up unless it sneaks: `SlimeBlock`/`BedBlock`
   `updateEntityMovementAfterFallOn`). Left: fall damage, the survival rules marked
   `Unported1215:` in survival-rules.json, and compat tags
   with other meanings in 1.21.5 (e.g. `can_glide_through`: 1.21.5's `onClimbable` has no
   gliding exception, so its 1.21.5 value is empty). Block survival parity passes
   (2026-12-25): 7,323,946 fixtures / 28,812,050 matching lines per jar
   (`.local/rust-block-survival-parity/report.json`; client/server output sha256
   `3aa36d27...`, jars `5c59c1d3...`/`808af9b0...`). Fixes: LiquidBlock support-shape
   fluid query, bamboo `minecraft:bamboo_plantable_on` tag, frogspawn source-water-only,
   lily pad source water/ice + empty fluid candidate, sugar cane water fluid adjacency; the
   harness merges 111 compat tags from `crates/horizon-prepare/src/compat_tags.json`
   (included in the sources hash). Entity fluid: 8,043 fixtures / 918,765 matching lines
   per jar. Entity fluid tick: PASS — 17,743 fixtures / **1,042,180 matching lines per jar**
   (`.local/rust-entity-fluid-tick-parity/report.json`); harness switched to fast profile,
   `VanillaEntityFluidOracle` added per-row `registered` mode flag, and tick composition
   uses 1.21.5 `Entity.updateInWaterStateAndDoFluidPushing()` + `updateFluidOnEyes()`;
   `entity-fluid-tick.rs`'s legacy API is unchanged (the migrated harness exercises 1.21.5
   `EntityFluidState` APIs in `entity_fluid.rs`). Registered entity fluid: PASS — 63,284
   fixtures / 27,914 registry states / **8,312,238 matching lines per jar**
   (`.local/rust-registered-entity-fluid-parity/report.json`;
   `tools/test_registered_entity_fluid_parity.py` fast profile + 1.21.5 `{Name,Properties}`
   state discovery; registered-mode `entity_fluid_fixture.rs` using
   BlockRegistry/FluidRegistry/BlockSupportRegistry; 1.21.5 has no 26.3
   trackers/current accumulators, so the schema uses `trackers 0`, per-tag fluidHeight/eyes
   and final velocity). Entity particles: 1,080 entity events / 7,080 particles / 9,240
   matched lines + 5 libm-tolerated lines. Oracle audit
   (2026-12-25, [details](port-1.21.5-oracles.md)): all 348 `parity/*.java` files compiled
   standalone against the pinned 1.21.5 named jars — **324 compile, 24 fail** (22
   own-source, 0 helper-only, 2 both: `VanillaBreakingModelOracle` via helper
   `VanillaSectionMeshOracle` and `VanillaChatScreenOracle` via helper
   `VanillaPackScreenOracle`), 0 timeouts. Latest full audit: 2026-12-25T12:49:20+03:00,
   165.3 s, 2 workers, 115 classpath jars; artifacts `.local/oracle-audit/`
   (`audit_oracles.py`, `results.json`, `summary.txt`). 31 oracles were rewritten across 3
   passes and all compile: 13 pass-1 (Attribute, DamageImmunity, EffectNotifications,
   HeldDrop, InventoryUse, ItemUseLifecycle, LiveAttributeUpdates, LivingFall, Mipmap,
   SlotHover, Subtitle, ToggleKeys, UseFlagReaction), 10 pass-2 (BlockStateModel,
   ModelChoice, ModelResolution, ModelBaking, SpriteAnimation, TextDisplayRender,
   SituationalMusic, AudioAttributes, EntityMove, PlayerTravel) and 8 pass-3
   (`VanillaWorldOptionsOracle`, `VanillaGeometryOracle`, `VanillaBlockTransformerOracle`,
   `VanillaSteppedInterpolationOracle`, `VanillaContainerScreenOracle`,
   `VanillaEnvironmentOracle`, `VanillaDataFixOracle`,
   `VanillaCollisionContextOracle`). The 8 pass-3 rewrites were runtime-smoke-tested
   (`VanillaContainerScreenOracle` needs a display/Xvfb for GLFW non-Shift cases;
   `VanillaEnvironmentOracle` needs `client.jar` for `DimensionSpecialEffects`).
   `VanillaSubtitleOracle`'s runtime is blocked headless by 1.21.5's
   FontSet/RenderSystem device (compile verified). The remaining 24 files are marked with
   `RETIRED 1.21.5:` headers and per-file retire/replace plans in
   [port-1.21.5-oracles.md](port-1.21.5-oracles.md); no oracle was deleted. Earlier
   audit counts (316/32 in a 189.8 s run, and 293/348 with 55 fail) are historical.
   Material-system parity passes
   (2026-12-25, fast profile, 1.21.5 named jars): `test_material_condition_parity.py`
   4,175,777 matching lines per jar (`.local/rust-material-condition-parity/report.json`);
   `test_material_surface_parity.py` 122,988
   (`.local/rust-material-surface-parity/report.json`);
   `test_material_rule_library_parity.py` 186,034
   (`.local/rust-material-rule-library-parity/report.json`);
   `test_material_extension_parity.py` 236,563
   (`.local/rust-material-extension-parity/report.json`);
   `test_material_stage_parity.py` 4,290,763
   (`.local/rust-material-stage-parity/report.json`);
   `test_carving_geometry_parity.py` 118,400
   (`.local/rust-carving-geometry-parity/report.json`). Final rerun (2026-12-29
   final refresh after source freeze): all six material reports PASS with
   current sources — material-condition 4,175,777 lines/jar, material-surface
   122,988, material-rule-library 186,034, material-extension 236,563,
   material-stage 4,290,763, carving-geometry 118,400 (`reach.txt` preserved);
   22/22 present, optional 1/1, 0 stale sources/fixtures, `ALL REPORTS CURRENT`
   (see final sweep state above). Historical/superseded: 2026-12-27 fast
   profile post-fix queue2 rerun had the same six material counts; initial
   batch5 reported 0 stale sources and 16 tree-feature bare-key false-stale
   fixtures from the fixed harness path bug; after the D2 rerun (tree-feature
   report sha256 `1901a32f…`, 57436 B), post-fix batch5 rerun
   (`report-check-20261227-113931.log`, rc=0, 2026-12-27T08:39:31Z) reported
   0 stale sources/fixtures, 22/22 present, optional 1/1, `ALL REPORTS
   CURRENT`; earlier post-rollup concurrent `crates/horizon-world/src/loot.rs`
   + `suffocation.rs` edits (stale_s=40 at 03:13-05:12Z checks) are historical
   and were cleared by the queue2 refresh). Large traces were deleted after each
   PASS. Tests: `horizon-world --lib -- --test-threads=1` 483 passed/0 failed/2 ignored
   (485 run; earlier 477 before the 6 new `ruined_portal`/`block_age` regression tests;
   `material_rule_specialization` updated to 1.21.5 TemperatureHelperCondition/
   LazyYCondition cached semantics; earlier 450 runs historical); `--test
   material_rule_specialization` 5 passed; `material_stage` 2, `carving_stage` 1 and
   `carver_generation` 3 passed (all 0 failed); Python unittests: `python3 -m unittest
   discover -s tests -p 'test_material_*.py'` Ran 16 OK. Fixed 1.21.5
   divergences include inline condition/rule codecs and `SurfaceRules.Context`,
   `VerticalAnchor` alternatives, frozen-ocean extension, carving lava-level/nether
   `cave_air` and replaceable/uncarvable handling, surface-stage random/heightmap priming,
   terrain-fill `doFill` cell order for postprocessing offsets, `ClimateIndex`
   `CHILDREN_PER_NODE = 6`, and terrain postprocessing-mark ordering (chronological carver
   cell order and per-(ellipsoid, column) `found_surface` replay; see
   [worldgen](port-1.21.5-worldgen.md)); files and details in
   [worldgen](port-1.21.5-worldgen.md). Open gaps: the 24 non-compiling/retired oracles
   with `RETIRED 1.21.5:` headers and plans in
   [port-1.21.5-oracles.md](port-1.21.5-oracles.md); pre-existing
   `tools/test_carving_mask_parity.py` failure. The post-rollup source
   refresh/re-check is complete (2026-12-29 final refresh after source freeze,
   `final-refresh-20261229-115805`: 3a rc0 268s, 3b rc0 220s, 3c rc0 402s,
   terrain rc0 23s, worldgen rc0 98s; batch5 rc0 1s at 2026-12-29 15:14:56 MSK
   `phase4-logs/report-check-20261229-151456.log`: 22/22 present, optional 1/1,
   0 stale sources/fixtures, `ALL REPORTS CURRENT`; worldgen report sha256
   `b3941c3e959c…` (127456 B, sources 658, fixtures 7, stale 0/0, rust_out
   `664e1eab4b1b`); tree-feature report sha256
   `1901a32fcc75b2f282ada69c48c1abc6532c657203a116758f3b7e119c2a4a28` (57436 B);
   state-provider report sha256
   `66612c4c56371ff14e24580edb707e2b4ac7eb36c053fc40e4438b2388a3e7ec`
   (60521 B); terrain report sha256
   `8df808f404bb14b29b563d56052fd03065f20aa654d2b4db221c3cfa3e00b516` (55197 B);
   noise report sha256 `edb3aa031d33…` (13473 B); Batch 4 final
   (`SKIP_DEFAULT=1`, `final-refresh-20261229-115805/batch4.log`): F1 tall rc0
   543s, F2 biome rc0 149s, optional default F3 SKIPPED `SKIP_DEFAULT=1` not a
   pass; `Batch 4 finished: all steps passed`; final datapack refresh complete,
   no pending datapack refresh remains). Historical/superseded: 2026-12-27
   post-fix queue2 refresh (`heavy-queue/run2-20261227-071650`: all 20
   horizon-world-dependent reports refreshed 11:23:47-11:39:31 +0300;
   worldgen-refresh-3a run `20261227-112342` rc0 194s, 3b run `20261227-112656`
   rc0 225s, 3c run `20261227-113041` rc0 406s; terrain rc0 23s; worldgen rc0
   101s; tree-feature report sha256 `1901a32f…`, 57436 B; terrain report
   sha256 `8df808f4…`, 55197 B; worldgen report sha256 then
   `282559a5afb1d032b6a9a86461f6151d4f722c86d70036f245ef384a552f6a4b`, 127456 B;
   batch5 rerun `report-check-20261227-113931.log` rc=0 at 2026-12-27T08:39:31Z:
   22/22 present, optional 1/1, 0 stale sources/fixtures, `ALL REPORTS CURRENT`,
   no STALE/ERROR; Batch4 post-fix datapack run `20261227-114026` F1 tall 563s +
   F2 biome 155s PASS, optional default F3 SKIPPED `SKIP_DEFAULT=1` not a pass;
   earlier post-rollup `loot.rs`/`suffocation.rs` edits caused stale_s=40 at
   03:13-05:12Z checks and were cleared by the queue2 refresh).
   Resolved since the earlier list: native 1.21.5 terrain data
   switch is largely complete in prepare/runtime with prepared-26.3 fallback (see item 7
   and [worldgen](port-1.21.5-worldgen.md)); native 1.21.5 terrain parity harness rewrite
   verified (7,948,872 matching terrain-fill lines per jar; see item 7); biome datapack
   residual resolved (`ruined_portal.rs` unconditional netherrack/magma+drip-column
   writes and `processor.rs::block_age` default slab/wall/stairs states; 12345-full biome
   pack 1 chunk 0 differing, neighbor rect 0,0,2,1 6 chunks 0 differing; details in
   [worldgen](port-1.21.5-worldgen.md)); terrain postprocessing-mark ordering is fixed
   (focused terrain parity 27 chunks, 0 differing); `prepare_output.py` mismatch resolved
   (`OUTPUT_VERSION` 5, 18059 files, digest
   `8766ffb5bad4a120b0b7b8fba1c73f7c2ee28065289132697e038210682afaba`, check exits 0;
   earlier `OUTPUT_VERSION` 4 / `a76cefd6…` historical). No material harness, datapack
   fixture migration, stale unit-test failure or open save diff remains; save
   roundtrip/wolf `sound_variant` are verified done in item 8.
7. **World generation**: 1.21.5's features and carving on native 1.21.5 terrain data
   (prepared-26.3 fallback retained); the earlier frozen-world comparison matched 99.95%
   (overworld), 99.996% (nether), 99.999% (end), the rest mostly chunk decoration order.
   Status, the remaining differences and how to compare:
   docs/port-1.21.5-worldgen.md. Update (2026-12-25): worldgen parity on native 1.21.5
   JSON is verified: **17,526 commands, 1,297,681 matching output lines per jar**,
   client/server output SHA-256 `664e1eab...a03ed`, report
   `.local/rust-worldgen-parity/report.json` (60 jar noises + 2 synthetic, 35 jar density
   functions + 45 synthetic, 7 settings, 191 block tags, 1,104 block identifiers; includes
   9,136 aquifer and 379 noise_aquifer commands with injected failures 3 per field 0..5).
   The density parity harness is extended and verified (confirmed final sweep): **6,669
   commands (31 resets), 10,607 matching output lines per jar**, output sha
   `dfbffc05a2991bb1124fc7426953674c02daba00e5aa354736b8b1ee06a58117`, report
   `.local/rust-density-parity/report.json`; the earlier 6,693 commands /
   10,631 lines run is historical (60 native noises instead of 64 prepared 26.3 entries).
   The double-precision noise module `noise::v1215` and its rewritten oracle/harness stay
   verified; `test_noise_parity.py` now reports exactly 6,230 commands / 6,230 matching
   lines per jar (60 native noises; output sha256
   `967352ce5deaa0f2fa11bbe1d8f811fcba8c179ce81694801a401441b05fe95e`; report sha256
   `edb3aa031d33f3442b75edd6f3220a4046af139625653b8953c58d2625afb6fa`; earlier 6,266/6,266
   with 64 prepared 26.3 entries is historical). Recorded
   verification run (2026-12-25; historical pre-queue snapshot, superseded by the final sweep state above/later: 2026-12-29 final refresh after source freeze `final-refresh-20261229-115805` made all 22 required reports current, optional 1/1, 0 stale sources/fixtures, `ALL REPORTS CURRENT`, batch5 rc=0 1s at 2026-12-29 15:14:56 MSK (`phase4-logs/report-check-20261229-151456.log`), Batch 4 final F1 tall rc0 543s + F2 biome rc0 149s, F3 skipped `SKIP_DEFAULT=1`; historical 2026-12-27 post-fix queue2 refresh `heavy-queue/run2-20261227-071650` refreshed all 20 horizon-world-dependent reports 11:23:47-11:39:31 +0300, batch5 `report-check-20261227-113931.log` 22/22 + 1/1 optional, Batch4 run `20261227-114026` F1 tall 563s + F2 biome 155s PASS, F3 skipped; earlier post-rollup `loot.rs`/`suffocation.rs` stale_s=40 at 03:13-05:12Z checks is historical and cleared):
   `test_worldgen_parity.py` pass (17,526 commands, 1,297,681 lines/jar, output sha
   `664e1eab…`, 1m26s), `test_density_parity.py` pass (6,669 commands, 10,607 lines/jar,
   output sha `dfbffc05…`), `test_noise_parity.py` 6,230/6,230 lines/jar (60 native
   noises, output sha `967352ce…`);
   a 3-test stale corpus expectation in
   `tests/test_worldgen_parity.py` was updated to 1.21.5 invariants (corpus count 593 with
   `2147483648`, `1e999`, `-1e999`, `1e-999` and native noise fixture; index ordering at
   commands[2] empty entries after command[1] 40 duplicates; settings count 447 and
   four-field `noise_settings {"min_y":16.9999999999999999999,"height":16,
   "size_horizontal":1,"size_vertical":2}`), so `python3 -m unittest discover -s tests -p
   'test_*worldgen*.py'` Ran 13 OK (final); final Python unittests:
   `tests.test_terrain_parity` 2 OK, worldgen discover Ran 13 OK, `test_material_*.py` Ran
   16 OK, `tests.test_noise_parity` 2 OK. Current verified Rust test counts (final,
   2026-12-25):
   `horizon-core --lib` 152 passed/0 failed/3 ignored, `horizon-core --tests` 8 passed
   (`carving_bounds` 2, `density_world_fields` 6), `horizon-world --lib --
   --test-threads=1` 483 passed/0 failed/2 ignored (485 run; the earlier 477 was before
   the 6 new `ruined_portal`/`block_age` regression tests; `material_rule_specialization`
   updated to 1.21.5 TemperatureHelperCondition/LazyYCondition cached semantics; new
   `native_final_density_includes_the_beardifier` and
   `height_queries_use_the_preliminary_surface_for_aquifers`),
   `horizon-prepare --lib` 69 passed, `material_rule_specialization` integration 5
   passed, `material_stage` 2, `carving_stage` 1 and `carver_generation` 3 passed (all 0
   failed).
   Earlier counts (146/450/67 and 449 baseline, 3 material_stage+carving_stage) are
   historical. Native-form terrain
   decoder support is verified by worldgen parity (all 35 density functions/noise settings
   accepted); Rust decoders keep dual-shape acceptance of prepared 26.3 aliases for game
   bundles. Divergences fixed: Blender `Mth.length(int,int)` float overload for height/biome
   blending (double 3-arg for density blending; 4 oracle-derived tests, `blending.rs`);
   EndIsland full 1.21.5 main+outer composition with NaN-propagating clamp/Mth and
   threshold `!(noise < -0.9F-promoted)` (`OuterOnly` retained for prepared 26.3 graphs);
   WeirdScaledSampler core node/mappers; preliminary surface exact 1.21.5 quart-snap scan
   (Java oracle matches 14,364/14,364 values; tests in
   `generator.rs`/`material_condition.rs`); chunk-scoped `NoiseBasedAquifer::new_chunk` and
   26-bit `status()` (Java oracle matches 3,437/3,437 lines including 1,960 boundary
   errors; `new(volume,..)` retained for worldgen parity fixtures); prepared 26.3 constants
   patched at runtime (`Pipeline::new`) and in prepare (`worldgen1215/mod.rs`) to exact
   1.21.5 doubles (deep-dark, offset, ridges_folded, spaghetti_2d_thickness_modulator,
   noodle, entrances, ore_vein); and ore-vein inclusive y bounds (iron outer max_exclusive
   -8→-7, copper 50→51; inner clamps unchanged). Focused chunk-generation parity
   (`test_chunk_generation_parity.py`) after the postprocessing-mark ordering fix
   (2026-12-25):
   `python3 tools/test_chunk_generation_parity.py --phase terrain --terrain-only --seed
   12345 --sites 2 --radius 1 --dimension overworld` reports **27 chunks, differing chunks
   0 (blocks 0, biome cells 0, block entities 0)**, `Differences: 0 chunks, 0 blocks, 0
   biome cells, 0 block entities` (vanilla 11s, both sides 22s). The earlier final run's
   13 postprocessing-mark-only differing chunks (chunk (1,-1) vanilla 465 marks vs Horizon
   442, 25 marks not in Horizon e.g. `29 -56 -10`; chunk (0,-1) vanilla 350 vs Horizon
   392, 42 not in vanilla e.g. `10 -60 -10`; 0 block-state/biome-cell/block-entity
   differences otherwise) are historical; the root cause (vanilla carver chronological
   cell order and stale `aquifer.shouldScheduleFluidUpdate()` per carve call/column) and
   fix are recorded in [worldgen](port-1.21.5-worldgen.md).

   **Native 1.21.5 terrain data switch (largely complete)**: `horizon-prepare`
   (`crates/horizon-prepare/src/worldgen1215/mod.rs`, `lib.rs`) now reads all worldgen
   terrain data from the pinned 1.21.5 named server/client jars: native **60 noises**, **35
   density functions**, **7 noise settings** (inline `surface_rule`, `aquifers_enabled`,
   `ore_veins_enabled`, native 15-field router, native `spawn_target`, four-field noise
   sizes), empty `rules.json`/`conditions.json` (`{}`), and converts the 4 native
   `configured_carver` definitions to the prepared `CarverCatalog` form (hard-coded 1.21.5
   cave/nether/canyon constants). The 26.3 reference-jar path (`REFERENCE_VERSION`/
   `open_reference`) is removed; `translate` only converts carvers and
   features/placed_features. Runtime keeps the prepared-26.3 fallback:
   `overrides::adapt_native_settings` translates native inline `surface_rule` into the
   rules map, synthesizes the native aquifer config (exact deep-dark constants
   `-0.22499999403953552`, `0.8999999761581421`; placeholder `surface_level: 0.0`) or
   omits aquifers when disabled, wraps native `final_density` in
   `minecraft:add(..., {"type":"minecraft:beardifier"})` (native 1.21.5
   `noise_router.final_density` omits the Beardifier add that vanilla 1.21.5 `NoiseChunk`
   applies as `DensityFunctions.add(router.finalDensity(), BeardifierMarker.INSTANCE)`,
   while prepared 26.3 `final_density` included `add(..., beardifier)`), and no longer
   re-inserts prepared 26.3 ore-vein material rules; runtime `rules`/`conditions` empty
   bundles load, and all 7 native settings load/`Pipeline::new` have a test.
   `Pipeline::noise_column` in `generator.rs` also substitutes the native aquifer
   `SurfaceLevel` placeholder `0.0` with a fresh `PreliminarySurfaceSampler` (same as
   chunk generation), fixing latent height-query/base-height/base-column aquifer surface
   levels for structures; no other `self.aquifer` use exists besides `generate` and
   `noise_column`. Native interpolated markers resolve in
   `DensityGraph::resolve_interpolated_markers` to explicit
   `GraphNode::Interpolated { xz: cell_width, y: cell_height }` using
   `4*size_horizontal`/`4*size_vertical` (raw density parity/defaults preserved; explicit
   prepared nodes unchanged). `OreVeinifier` is ported
   (`crates/horizon-world/src/worldgen/ore_veinifier.rs` plus the `TerrainVeinifier` hook
   in `terrain.rs`, `fill_noise_cells_with_veinifier`/`fill_noise_with_veinifier`): exact
   1.21.5 constants (`0.4000000059604645`, `0.699999988079071`, richness
   `0.10000000149011612..0.30000001192092896`, threshold `0.6000000238418579`, gap
   `-0.30000001192092896`, raw chance `0.02f`), copper `[0,50]` / iron `[-60,-8]`
   inclusive, copper_ore/raw_copper_block/granite and
   deepslate_iron_ore/raw_iron_block/tuff, exact toggle→bounds/edge roundoff→draw #1→ridged
   →draw #2→gap→draw #3 order and short-circuits, NaN toggle→iron; the pipeline decodes
   `vein_toggle`/`vein_ridged`/`vein_gap` when `ore_veins_enabled`, compiles with the
   shared compiler/context, and applies the veinifier for **any default-block base**
   (positive density OR aquifer `computeSubstance == None` pressure-solid) but not
   fluid/air aquifer results; the legacy solid-run shortcut is disabled when the veinifier
   is active; 17 unit tests. `spawn_target` maps native keys
   temperature→`RouterField::Temperature`, humidity→Vegetation, continentalness→Continents,
   erosion→Erosion, weirdness→Ridges; depth is fixed target 0 (`Option<sampler>`), offset
   quantized and added squared (`Mkt.square`-equivalent wrapping long) to fitness; the
   prepared 26.3 density-id path is retained; `spawn_finder.rs` tests added and the
   focused oracle/probe origin check matched 10/10 seeds. `OUTPUT_VERSION` is **5**,
   prepared output 18059 files, digest
   `8766ffb5bad4a120b0b7b8fba1c73f7c2ee28065289132697e038210682afaba` appended to
   `crates/horizon-prepare/output-versions.txt` (block_tags prepared bundle regenerated at
   302 tags per current repo compat_tags), and `python3 tools/prepare_output.py check`
   exits 0; earlier `OUTPUT_VERSION` 4 / `a76cefd65d53a299…` is historical. Verified
   focused native terrain parity: 15 overworld + 4 nether + 4 end chunks, 0 diffs; focused
   command 27 chunks/20 biomes 0 diffs (after the carving fix); after the Beardifier-wrap/
   `noise_column` fix `overworld-12345-terrain`: 3 sites, 27 chunks, differing chunks 0
   (blocks 0, biome cells 0, block entities 0), nether and end likewise 0 diffs each →
   `Compared 81 chunks across 22 biomes and 0 structure sites`, 0 differences (the
   regression was seed 12345 site 114,-303, trial-chamber beardifier at chunk (118,-303):
   1061 blocks deepslate vs water/air across 6 chunks; prepared-26.3 fallback chunk dump
   at 114,-303 byte-identical before/after; unit tests
   `native_final_density_includes_the_beardifier`,
   `height_queries_use_the_preliminary_surface_for_aquifers`, `horizon-world --lib --
   --test-threads=1` 483 passed/0 failed/2 ignored (485 run; earlier 477 before the 6 new
   `ruined_portal`/`block_age` regression tests), `horizon-core` unchanged 152/0/3,
   `horizon-prepare` 69); worldgen parity 17,526
   commands/1,297,681 lines per jar unchanged; noise parity 6,230 commands / 6,230
   matching lines per jar (output sha `967352ce…`); density
   parity 6,669 commands/10,607 lines per jar (output sha `dfbffc05…`; confirmed final
   sweep); material-stage 4,290,763 lines both sides; spawn origins 10/10 (final
   `test_world_spawn_parity.py --origins-only --random 0`: `Origins: 10/10 seeds match
   (column x z, chunk x z) in 8s`). The final
   refreshed report sweep ran on 2026-12-29 after source freeze
   (`final-refresh-20261229-115805`: 3a rc0 268s, 3b rc0 220s, 3c rc0 402s,
   terrain rc0 23s, worldgen rc0 98s; batch5 rc0 1s at 2026-12-29 15:14:56 MSK
   `phase4-logs/report-check-20261229-151456.log`: 22/22 reports present and
   current, optional 1/1, 0 stale sources/fixtures, `ALL REPORTS CURRENT`;
   worldgen report sha256 `b3941c3e959c…` (127456 B, sources 658, fixtures 7,
   stale 0/0, rust_out `664e1eab4b1b`); tree-feature report sha256
   `1901a32fcc75b2f282ada69c48c1abc6532c657203a116758f3b7e119c2a4a28` (57436 B);
   state-provider report sha256
   `66612c4c56371ff14e24580edb707e2b4ac7eb36c053fc40e4438b2388a3e7ec`
   (60521 B); terrain report sha256
   `8df808f404bb14b29b563d56052fd03065f20aa654d2b4db221c3cfa3e00b516` (55197 B);
   noise report sha256 `edb3aa031d33…` (13473 B); Batch 4 final
   (`SKIP_DEFAULT=1`, `final-refresh-20261229-115805/batch4.log`) F1 tall rc0
   543s + F2 biome rc0 149s, F3 skipped `SKIP_DEFAULT=1` not a pass).
   Historical/superseded: 2026-12-27 post-fix queue2 refresh
   (`heavy-queue/run2-20261227-071650`: 22/22 reports current, 18 rerun PASS,
   optional 1/1, all 20 horizon-world-dependent reports refreshed
   11:23:47-11:39:31 +0300, worldgen-refresh-3a run `20261227-112342` rc0 194s,
   3b run `20261227-112656` rc0 225s, 3c run `20261227-113041` rc0 406s,
   terrain rc0 23s, worldgen rc0 101s; worldgen report sha256 then
   `282559a5afb1d032b6a9a86461f6151d4f722c86d70036f245ef384a552f6a4b`, 127456 B;
   batch5 rerun `report-check-20261227-113931.log` rc=0 at 2026-12-27T08:39:31Z
   with 0 stale sources/fixtures and `ALL REPORTS CURRENT`; Batch4 post-fix
   datapack run `20261227-114026` F1 tall 563s + F2 biome 155s PASS, F3 skipped
   `SKIP_DEFAULT=1`; earlier post-rollup `loot.rs`/`suffocation.rs`
   edits (stale_s=40 at 03:13-05:12Z checks) cleared by that refresh); details
   in [worldgen](port-1.21.5-worldgen.md)).

   **Native 1.21.5 terrain parity harness rewrite (2026-12-25)**: `tools/test_terrain_parity.py`
   now emits native-shaped fixtures: full 15-field 1.21.5 `NoiseRouter`,
   `noise_size_horizontal`/`noise_size_vertical`, `ore_veins_enabled`; `native_aquifers`
   mirrors `overrides.rs` (`surface_level: 0.0`, exact deep-dark exclusion
   `min(sub(-0.22499999403953552, erosion), max(sub(depth, 0.8999999761581421), 0.0))`);
   synthetic scenarios and structure-kind fixtures migrated to native router fields
   (`argument1`/`argument2`, `initial_density_without_jaggedness` gradient /
   `add(0.390625, beardifier)`, `cache_once`, `beardifier`); row counts unchanged (real 7
   settings: 42+48+14+10=114; fake 1-setting unit test 66). `tests/test_terrain_parity.py`
   2 tests OK. `crates/horizon-world/examples/probe/terrain_fixture.rs`: state
   motion/no-leaves from exported facts fields [5]/[6] (all 27,914 states have 7 entries;
   native jar tags lack old motion tags); reconstructs settings and calls production
   `overrides::adapt_native_settings` (beardifier wrap + aquifer synthesis); decodes vein
   roots before `resolve_interpolated_markers(cell_width, cell_height)`; compiles router
   via `router.compile`; uses chunk-scoped `NoiseBasedAquifer::new_chunk` with
   `ScanPreliminary` (quart cache, scan > 0.390625, `i32::MAX` fallback) replacing
   `SurfaceLevel`; builds `OreVeinifier` when `ore_veins_enabled`; always attaches
   Beardifier (empty if no structure); fills via `fill_noise_cells_with_veinifier` cell
   traversal. `VanillaTerrainOracle.java`: `normalizedRouter` always emits canonical
   15-field router preserving native barrier/fluid/lava/initial_density/vein fields (plus
   `chunk_surface_level` alias fallback); fixture reads `noise_size_horizontal`/
   `noise_size_vertical` into `NoiseSettings.create` and `ore_veins_enabled` into
   `NoiseGeneratorSettings`; `NoiseChunk` handles beardifier wrap/markers/cell sizes.
   Verified: `server: 7,948,872 terrain-fill output lines match Rust` and
   `client: 7,948,872 ...` (both jars), `Scoped terrain-fill parity passed`; report
   `.local/rust-terrain-parity/report.json`: 114 fixtures, 200 fill_calls, 61
   noise_aquifer_fixtures, 24 structure_density_fixtures, 27,914 block_states, 191
   block_tag_files; output sha256
   `022a8b0e5a7638b704177772529cbdd89b3032abfc7b698b90a6ca06a7c4b047`; report sha256
   `2e976136411dbe7652e700c7b130bb5626dd0473cc1b5b36d42a266609c56390`; 78s final rerun
   (130s historical); source/fixture hashes current at run. Older 7,950,873 lines /
   35,723 block states wording is historical. 1.21.5 `ore_veins_enabled` native settings (overworld,
   amplified, large_biomes) now exercise the Rust `OreVeinifier` in this harness too (not
   just synthetic/other harnesses). Details in [worldgen](port-1.21.5-worldgen.md).

   Other harness
   PASS results (2026-12-25): feature graph 4,551 fixtures / 700,443 lines per jar
   (`.local/rust-feature-graph-parity/report.json`, final verification output sha
   `fe9d2083…`); feature region 192 fixtures / 29,146,722 lines per jar
   (`.local/rust-feature-region-parity/report.json`, recorded run); tree feature 8,364
   fixtures / 1,018,320 lines per jar (`.local/rust-tree-feature-parity/report.json`,
   final verification output sha `d768a692…`); simple block 401,249 fixtures /
   8,278,160 lines per jar (`.local/rust-simple-block-parity/report.json`, recorded run);
   state provider 183,261 fixtures / 82,277,718 lines per jar (25,053,898 requested
   samples; `.local/rust-state-provider-parity/report.json`, recorded run); noise 6,230
   commands / 6,230 matching lines per jar (output sha256
   `967352ce5deaa0f2fa11bbe1d8f811fcba8c179ce81694801a401441b05fe95e`; 60 native noises;
   earlier 6,266 lines with 64 prepared 26.3 entries is historical); fluid flow
   51,846 fixtures / 1,051,071 lines per jar; worldgen random 300 fixtures / 119,100 ops /
   238,800 lines per jar; biome temperature 385 fixtures / 53,770 ops / 836,585 lines per
   jar. Final report regeneration (fast profile, 2026-12-29 final refresh
   after source freeze, `final-refresh-20261229-115805`): all 22 required
   reports regenerated/current with current sources/fixtures; refresh runs
   3a rc0 268s, 3b rc0 220s, 3c rc0 402s (E3 state_provider 82,277,718
   lines/jar match, report sha256
   `66612c4c56371ff14e24580edb707e2b4ac7eb36c053fc40e4438b2388a3e7ec`,
   60521 B, rust_out `ece37afacda8`), terrain rc0 23s, worldgen rc0 98s;
   optional entity-particles 1/1 (`8cf7d4e67a55…`, 2304 B, out
   `ec34f2d90372`, 9,240 matched lines). Batch5 rc0 1s at 2026-12-29 15:14:56
   MSK (`phase4-logs/report-check-20261229-151456.log`): `expected present
   22/22, missing: none`, optional 1/1, total stale sources 0, total stale
   fixtures 0, `ALL REPORTS CURRENT`, no STALE/ERROR. Key final report hashes:
   worldgen report sha256 `b3941c3e959c…` (127456 B, sources 658, fixtures 7,
   stale 0/0, rust_out `664e1eab4b1b`, 17,526 commands / 1,297,681 matched
   lines); tree-feature report sha256
   `1901a32fcc75b2f282ada69c48c1abc6532c657203a116758f3b7e119c2a4a28` (57436 B,
   rust_out `d768a6920f84`, 8,364 fixtures / 1,018,320 matched lines);
   terrain report sha256
   `8df808f404bb14b29b563d56052fd03065f20aa654d2b4db221c3cfa3e00b516` (55197 B,
   rust_out `022a8b0e5a76`, 114 fixtures, 7,948,872 matched lines); noise
   report sha256 `edb3aa031d33f3442b75edd6f3220a4046af139625653b8953c58d2625afb6fa`
   (13473 B, rust_out `967352ce5dea`, 6,230 matched refs). Batch 4 final
   (`SKIP_DEFAULT=1`; `final-refresh-20261229-115805/batch4.log`): F1 tall rc0
   543s (start 15:14:57 MSK), F2 biome rc0 149s (start 15:24:00 MSK), F3
   skipped `SKIP_DEFAULT=1` not a pass; `Batch 4 finished: all steps passed`.
   Historical/superseded: 2026-12-27 post-fix queue2 refresh
   (`heavy-queue/run2-20261227-071650`): 18 rerun PASS + terrain/worldgen/
   noise/density, all 20 horizon-world-dependent reports refreshed
   11:23:47-11:39:31 +0300 (worldgen-refresh-3a `20261227-112342` rc0 194s,
   3b `20261227-112656` rc0 225s, 3c `20261227-113041` rc0 406s, terrain rc0
   23s, worldgen rc0 101s); Batch4 post-fix run `20261227-114026` F1 tall 563s
   + F2 biome 155s, F3 skipped; batch5 `report-check-20261227-113931.log`
   (sha256 `d329b7d469fa75a7691d8591c143c0a6ae745ad0eac29de272193e2d9a271378`,
   6097 B; rc=0, battery 91%) printed `ALL REPORTS CURRENT` with 0 stale
   sources/fixtures, 22/22 present, optional 1/1; worldgen report sha256 then
   `282559a5afb1d032b6a9a86461f6151d4f722c86d70036f245ef384a552f6a4b` (127456 B);
   earlier post-rollup `loot.rs`/`suffocation.rs` edits (stale_s=40 at
   03:13-05:12Z checks) cleared by that refresh. Battery guard hysteresis
   unchanged: continue while battery >=20% once started, pause/wait to >=90%
   only below 20% (initial/restart gate >=90% by queue); scheduler policy is
   gate-before-job / no mid-run kill; disk gate current **10 GiB**
   (10,485,760 KB; earlier 2026-12-27 runs used 15 GiB, historical).
   `test_worldgen_parity.py` re-passed (output sha `664e1eab…`, 1m26s).
   Datapack worldgen fixture migration to 1.21.5 is complete and default/tall harnesses
   PASS:
   `tools/fixtures/datapacks/horizon_worldgen_test` (pack_format 71, native JSON shapes,
   Horizon-authored compact native settings),
   `tools/fixtures/tall_datapacks/horizon_tall_test` and
   `tools/fixtures/biome_datapacks/horizon_biome_test` are valid 1.21.5 packs.
   `crates/horizon-world/src/worldgen/overrides.rs` keeps `adapt_native_settings` as the
   prepared-26.3 fallback: it translates native 1.21.5 `noise_settings` overrides
   (`surface_rule`, `aquifers_enabled`, `ore_veins_enabled`, 15-field router) into the
   prepared 26.3 form the generator reads (`material_rule` + synthetic rule in the `rules`
   bundle, `aquifers` object with exact 1.21.5 deep-dark exclusion constants
   `-0.22499999403953552`/`0.8999999761581421` and placeholder `surface_level: 0.0`, or
   omits aquifers when disabled, and native `final_density` wrapped in
   `minecraft:add(..., {"type":"minecraft:beardifier"})`); prepared 26.3 settings pass
   through unchanged (dual-shape). It no longer re-inserts prepared 26.3 ore-vein
   material rules; the native `OreVeinifier` path handles `ore_veins_enabled` (see
   above). Unit test
   `native_1215_settings_are_adapted_to_the_prepared_form`; `generator.rs`
   `GeneratorData::load_with` calls `overrides::adapt_native_settings` for
   `settings`/`rules`. (Earlier note: it previously re-inserted
   `minecraft:overworld/copper_ore_vein`, `iron_ore_vein` after bedrock-floor when
   `ore_veins_enabled` was true; that is historical.) `generator_decoration.rs` fixes 1.21.5
   postprocessing marking:
   `BlockBehaviour.Properties.hasPostProcess` is always true for brown/red mushrooms and
   magma_block, marking the written position itself; the incorrect "mark above" heuristic
   for magma/soul sand is removed (needed for full-phase datapack parity). Vanilla 1.21.5
   pack-load proof (oracle with vs without `HORIZON_DATAPACKS`, seed 12345 overworld 0,0
   terrain): default pack with packs 292,770 bytes sha256 021cbcc1… vs plain 298,379 bytes
   sha256 60052b99… → 1 chunk 22,208 blocks differ; tall 1,291,530 bytes → 72,971 blocks
   differ; biome 290,039 bytes → 20,403 blocks + 400 biome cells differ. Default
   `tools/test_datapack_worldgen_parity.py` PASS: 12345-terrain 4 chunks 0 differing
   (without packs 4/4, 73,996 blocks); 4242-terrain 4 chunks 0 differing (without packs
   4/4, 89,537); 12345-full 4 chunks 0 differing (without packs 4/4, 82,375); 4242-full 4
   chunks 0 differing (without packs 4/4, 95,762); final verification all 4 tags × 4
   chunks 0 differing (8m56s). Tall default
   (`HORIZON_PARITY_DATAPACKS=tools/fixtures/tall_datapacks`) PASS: all 4 tags × 4 chunks
   0 differing (9m10s); without packs 272,588/279,216/278,172/283,481 blocks. Biome
   default (`HORIZON_PARITY_DATAPACKS=tools/fixtures/biome_datapacks`, fixture
   `tools/fixtures/biome_datapacks/horizon_biome_test`) residual **resolved**
   (2026-12-25). Historical evidence (earlier run): terrain both seeds 0 differing;
   4242-full 0 differing; 12345-full 1 chunk/6 blocks coal-ore vs stone at (14,76,0),
   (15,76,0), (14,76,1), (14,77,0), (15,77,0), (14,77,1) in chunk (0,0), vanilla
   `minecraft:stone` vs Horizon `minecraft:coal_ore`; 0 biome cells and 0 block
   entities; chunk `(1,0)` 585 blocks + 1 chest BE difference, `(1,1)` 61 blocks,
   `(0,1)`/`(-1,0)` 0; 5x5 terrain rect -2..2 all `minecraft:ocean` with 0 biome/block
   diffs; structure-only vanilla `(1,0)` had no chest BEs and netherrack at (17,108,7),
   while Horizon had a chest at (17,108,7) (template `giant_portal_2` rotation 180
   contains a chest at template (9,1,9), sha256 36bbce07… matching the jar; vanilla
   `ProtectedBlockProcessor` returns KEEP on dirt). The divergence happened after
   `Protected` inside `RuinedPortalPiece.postProcess`.
   Root cause #1: `crates/horizon-world/src/worldgen/structure/ruined_portal.rs`
   guarded `netherrack_or_magma`/`drip_column` with `replaceable()` (world-state check),
   skipping writes and `nextFloat()` magma rolls; vanilla 1.21.5
   `RuinedPortalPiece.placeNetherrackOrMagma` always draws `nextFloat() < 0.07f` when
   `!cold` and always `setBlock(..., 3)`, and drip columns overwrite
   air/obsidian/chests (so `giant_portal_2` chest at (17,108,7) is placed by Protected
   then overwritten, dropping its BE). Horizon's skipped write+float left the chest/BE
   and shifted the RNG stream → 585 block diffs + chest BE in (1,0), 61 in (1,1), and
   the 6 coal_ore cascade in (0,0)/(2,0) via `ore_coal_buried` per-cell float draws.
   Fix: unconditional `place_netherrack_or_magma`, unconditional `drip_column`
   preserving 8-step `while float() < 0.5`, `spread_netherrack` keeps top-block
   replaceable guard only; 4 regression tests
   (`a_drip_column_overwrites_protected_blocks_and_draws_magma_chances`,
   `a_cold_portal_places_netherrack_without_a_magma_draw`,
   `a_drip_column_stops_after_eight_steps`,
   `spread_netherrack_skips_non_replaceable_top_blocks`); targeted `ruined_portal` 4
   pass. Root cause #2: after that fix two `mossy_stone_brick_slab` diffs remained at
   (21,109,3),(21,122,7) chunk (1,0): template `giant_portal_2` stores
   `stone_brick_slab[type=double]`; vanilla 1.21.5 `BlockAgeProcessor` replaces
   slabs/walls with `defaultBlockState()` (no property copy) and stairs copying only
   FACING/HALF; Horizon `processor.rs::block_age` copied all shared props via
   `with_props`. Fix: slab→default `mossy_stone_brick_slab`, wall→default
   `mossy_stone_brick_wall`, stairs via `stairs_with` starting from default copying
   only `facing`/`half` (shape/waterlogged reset); `with_props` removed; 2 tests
   `block_age_slab_wall_and_stairs_reset_like_vanilla`,
   `block_age_random_draws_and_mossiness_are_unchanged`; targeted `block_age` 2 pass.
   Verified: after ruined_portal fix,
   `HORIZON_PARITY_DATAPACKS=tools/fixtures/biome_datapacks python3
   tools/test_datapack_worldgen_parity.py --seed 12345 --phase full --sites 0` PASS:
   `12345-full: 1 chunks with the packs, differing chunks 0 (blocks 0, biome cells 0,
   block entities 0)` (without packs 1/1 chunks/23049 blocks differ). After block_age
   fix, neighbor rect `HORIZON_DATAPACKS=$PWD/tools/fixtures/biome_datapacks python3
   tools/test_chunk_generation_parity.py --phase full --seed 12345 --rect 0,0,2,1
   --dimension overworld` PASS: 1 site, 6 chunks, 12 biomes, differing chunks 0
   (blocks 0, biome cells 0, block entities 0). Final full datapack sweeps ran 2026-12-29 after source freeze via shared queue (Batch 4 final, `SKIP_DEFAULT=1`, log
   `heavy-queue/final-refresh-20261229-115805/batch4.log`) and PASSED: tall
   F1 rc0 543s (start 15:14:57 MSK), biome F2 rc0 149s (start 15:24:00 MSK),
   each 4242-terrain/12345-full/4242-full 4 chunks differing chunks 0 (blocks
   0, biome cells 0, block entities 0); optional default F3 SKIPPED with
   `SKIP_DEFAULT=1` (not a pass); `Batch 4 finished: all steps passed`.
   Historical/superseded: 2026-12-27 Batch 4 post-fix run `20261227-114026`
   (`phase4-logs/batch4-post-fix-20261227-084026.log`, started 08:40:26Z,
   battery 92%) tall F1 rc0 563s battery 93%, biome F2 rc0 155s battery 94%,
   same 4 chunks differing chunks 0; earlier Batch 4 run `20261227-015346`
   (tall F1 568s, biome F2 172s) is earlier evidence. Focused final terrain parity after the
   mark-ordering fix (no datapack; `overworld-12345-terrain`: 3 sites, 27 chunks,
   differing chunks 0 (blocks 0, biome cells 0, block entities 0), 20 biomes) has **0
   differences** (`Differences: 0 chunks, 0 blocks, 0 biome cells, 0 block entities`).
   After the Beardifier-wrap/`noise_column` fix, the all-dimension focused terrain run
   (`overworld-12345-terrain` 3 sites, 27 chunks, differing chunks 0; nether and end
   likewise 0 diffs each) reports `Compared 81 chunks across 22 biomes and 0 structure
   sites`, 0 differences; the prepared-26.3 fallback chunk dump at 114,-303 is
   byte-identical before/after.
   The earlier run's 13 postprocessing-mark-only differing chunks (chunk (1,-1) vanilla
   465 marks vs Horizon 442, 25 not in Horizon e.g. `29 -56 -10`; chunk (0,-1) vanilla 350
   vs Horizon 392, 42 not in vanilla e.g. `10 -60 -10`) are historical. Reports/traces cleaned; final sweep state (2026-12-29 final refresh after source freeze,
   `final-refresh-20261229-115805`; start 11:58:05Z / 14:58:05 MSK, done
   12:26:29Z / 15:26:29 MSK): all 22 required reports present and current,
   optional 1/1, total stale sources 0, total stale fixtures 0,
   `ALL REPORTS CURRENT`; refresh runs 3a rc0 268s, 3b rc0 220s, 3c rc0 402s,
   terrain rc0 23s, worldgen rc0 98s; batch5 rc0 1s at 2026-12-29 15:14:56 MSK
   (`phase4-logs/report-check-20261229-151456.log`: `expected present 22/22,
   missing: none`, optional extra 1/1, total stale 0/0, `ALL REPORTS CURRENT`);
   worldgen report sha `b3941c3e959c…` (127456 B, sources 658, fixtures 7,
   stale 0/0, rust_out `664e1eab4b1b`, 17,526 commands / 1,297,681 matched
   lines); tree-feature report sha
   `1901a32fcc75b2f282ada69c48c1abc6532c657203a116758f3b7e119c2a4a28` (57436 B,
   rust_out `d768a6920f84`, 8,364 fixtures / 1,018,320 matched lines);
   state-provider report sha
   `66612c4c56371ff14e24580edb707e2b4ac7eb36c053fc40e4438b2388a3e7ec`
   (60521 B, rust_out `ece37afacda8`, 82,277,718 lines/jar match); terrain
   report sha `8df808f404bb14b29b563d56052fd03065f20aa654d2b4db221c3cfa3e00b516`
   (55197 B, rust_out `022a8b0e5a76`, 7,948,872 matched lines); noise report
   sha `edb3aa031d33…` (13473 B, rust_out `967352ce5dea`, 6,230 matched refs);
   entity-particles report sha `8cf7d4e67a55…` (2304 B, out `ec34f2d90372`,
   9,240 matched lines); Batch 4 final (`SKIP_DEFAULT=1`, log
   `heavy-queue/final-refresh-20261229-115805/batch4.log`) F1 tall rc0 543s,
   F2 biome rc0 149s, each 4 chunks differing chunks 0; F3 skipped
   `SKIP_DEFAULT=1` not a pass; `Batch 4 finished: all steps passed`; final
   datapack refresh complete, no pending datapack refresh remains).
   Historical/superseded: 2026-12-27 post-fix queue2 refresh
   (`heavy-queue/run2-20261227-071650`): all 20 horizon-world-dependent
   reports refreshed 11:23:47-11:39:31 +0300 (worldgen-refresh-3a run
   `20261227-112342` rc0 194s; 3b run `20261227-112656` rc0 225s; 3c run
   `20261227-113041` rc0 406s; terrain rc0 23s; worldgen rc0 101s);
   `ALL REPORTS CURRENT` at batch5 rerun `report-check-20261227-113931.log`
   (sha256 `d329b7d469fa75a7691d8591c143c0a6ae745ad0eac29de272193e2d9a271378`,
   6097 B) rc=0 1s at 2026-12-27T08:39:31-32Z (battery 91%), no STALE/ERROR;
   tree-feature report sha `1901a32f…` (57436 B, mtime 11:29:55 +0300),
   terrain report sha `8df808f4…` (55197 B, mtime 11:37:50 +0300), worldgen
   report sha then
   `282559a5afb1d032b6a9a86461f6151d4f722c86d70036f245ef384a552f6a4b` (127456 B,
   mtime 11:39:31 +0300); Batch 4 post-fix datapack sweeps PASS (run
   `20261227-114026`, log `phase4-logs/batch4-post-fix-20261227-084026.log`,
   F1 tall 563s, F2 biome 155s, each 4 chunks differing chunks 0; F3 skipped
   `SKIP_DEFAULT=1` not a pass; `Batch 4 finished: all steps passed`); earlier
   post-rollup `loot.rs` + `suffocation.rs` edits caused stale_s=40
   (2 files × 20 horizon-world-dependent reports, historical) at 03:13-05:12Z
   checks and were cleared by that refresh.
   Save roundtrip: item 8. Earlier 26.3-era
   numbers (4,169 density commands / 6,289 lines; 293/348 oracle compile / 55 fail) are
   historical.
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
   chunks). An entity NBT sweep followed (2026-12-23) for 1.21.5: base keys refresh live
   Fire/Air/Invulnerable/PortalCooldown/OnGround/fall_distance and clear stale optional
   keys; mobs save/load `HurtByTimestamp`, last-hurt-by mob/player keys with
   `ticks_since_last_hurt_by_mob`, `sleeping_pos`, `Age`/`ForcedAge` for every ageable mob
   (Parrot/Frog included), live `CanPickUpLoot`/`FallFlying`, and clear stale
   `AgeLocked`/`current_impulse_context_reset_grace_time`/`LoveCause`/`DeathLootTable`/
   seed; tridents save/load Owner UUID, damage, crit, PierceLevel, weapon, SoundEvent,
   HasBeenShot, LeftOwner (only true) and DealtDamage; spectral arrows save/load live
   `Duration` (glowing hit duration); throwables write `Item`; fireworks store any owner
   UUID and `HasBeenShot`; stale projectile `Owner` is cleared; EyeOfEnder preserves `Item`;
   paintings default a missing variant to kebab; TNT reads power numerically; falling
   blocks save/load `Rotation`, `OnGround` and `TileEntityData`; area-effect clouds use a
   shared builder with base keys, `Owner`, 1.21.5 `Particle` and `potion_contents`
   (including `/data get`); display/interaction compounds get 1.21.5 base keys and
   defaults; chest boats/carts restore loot-table state; TNT carts save `explosion_power`
   and `explosion_speed_factor`; the dragon drops `sitting_damage_received` and crystals
   clear stale `beam_target`. Unit regression tests are in
   `crates/horizon-client/src/entity_nbt.rs` (`parity_1_21_5_nbt_tests` and updated
   26.3-pinned tests); a full vanilla-saved entity canonical checker is still future work.
   The user's copy `run/srv1` holds chunks an earlier Horizon wrote in 26.x form
   (bare palette names): vanilla reads those as air, so a world Horizon touched before this
   fix needs the chunks regenerated or restored; IsRespawning is written by
   `level_parts` (the respawn stage itself is not kept, as in 1.21.5).
   Update (2026-12-25, gameplay/save verification): client-file datafixers are 1.21.5's (see
   Done above): `horizon-world --lib datafix` 28 passed/0 failed, `horizon-client-render --lib
   options_fixes` 13 passed/0 failed, `horizon-client-core --lib block_entity_nbt` 14 passed/0
   failed, `be_canonical_check` builds. `options_file.rs` and `tools/test_options_parity.py`
   are done (see Done above); `test_datafix_parity.py`'s oracle `VanillaDataFixOracle.java`
   still uses 26.3-only APIs absent in 1.21.5 (`FileFixerUpper`, `FileFix`,
   `UpgradeProgress`, 26.3 `DataFixTypes.SAVED_DATA_*` constants, 26.3 world layout) and
   `.local/datafix` worlds/servers/JREs are absent, so the harness cannot run until the
   oracle is rewritten to 1.21.5 level.dat/CHUNK/PLAYER/ADVANCEMENTS/STATS/saved-data
   semantics and older server jars/worlds are generated (targeted, not all 41); it has not
   passed. **Dragon and breath clouds** (implemented and compiled; unit
   tests passing): the dragon saves/loads 1.21.5's Living/Mob fields (fresh `Fire:-1s`,
   `Air:300s`, `attributes:[]`, `Brain:{memories:{}}`, `AbsorptionAmount`, `FallFlying`,
   `CanPickUpLoot`, `PersistenceRequired`, `LeftHanded`, `DeathTime` vs `DragonDeathTime`,
   `HurtByTimestamp`, `last_hurt_by_mob`/`ticks_since_last_hurt_by_mob`/`last_hurt_by_player`
   with their memory time, `sleeping_pos`), preserves raw base keys and follows 1.21.5's raw
   preservation/omission of `active_effects`/`equipment`/`drop_chances`/`leash`/`DeathLootTable`/
   seed, clamps health to the loaded `max_health` attribute (at least 1), strips
   `sitting_damage_received` and legacy keys, reads the phase from NBT (out of range → Holding;
   Flaming increments the flame count) and records the live player hurt UUID/memory. The
   inferred `from_dragon` flag is gone: `DragonCloud::{Fireball,Flame}` is derived from the
   saved fields (`Particle:{type:"minecraft:dragon_breath"}` plus
   `potion_contents.custom_effects` with only `minecraft:instant_damage`; fireball
   `{amplifier:1b,duration:1}`, flame amplifier/duration omitted), with 1.21.5's `show_icon:1b`,
   `potion_duration_scale:0.25f`, fireball `RadiusPerTick=(7-3)/600`, `Duration` 600/200,
   `Radius` 3/5, `WaitTime` 20, `ReapplicationDelay` 20, `DurationOnUse` 0, `RadiusOnUse` 0 and
   the full-codec `PotionContents` effect omissions; `AreaEffectCloud` defaults are fixed
   (`Duration:-1`, default `Particle:{type:"minecraft:entity_effect",color:-1}`, fresh
   `Fire:-1s`, bare potion string decode); `PotionCloud::potion_contents_tag` omits amplifier
   and duration 0 and always writes `show_icon`; bottle collection requires the cloud `Owner`
   to be the current dragon (not a flavor flag) and respects `WaitTime`/expiry (fireball and
   flame both collectible). **Entity NBT (item 2A)**: item frame `Facing` uses 1.21.5's 3D
   signed-byte legacy codec (default DOWN = 0), painting `facing` its 2D signed-byte codec
   (default SOUTH = 0); `block_pos` is accepted only strictly within 16 blocks of the block
   derived from `Pos`; item frame `Rotation` is derived from horizontal facing (N 180 / S 0 /
   W 90 / E 270); display/interaction defaults (`transformation` identity,
   `item_display:"none"`, `block_state:{Name:"minecraft:air"}`, `alignment:"center"`,
   `teleport_duration` clamped 0..59) and fresh `Fire:-1s`/raw base preservation; generic `Mob`
   no longer saves or reads `home_pos`/`home_radius` (only Turtle/Creaking `home_pos`; runtime
   restrictions stay unsaved); `MobEffectInstance` omits duration 0 and always writes
   `show_icon` (absent on decode defaults to `show_particles`); stray/bogged arrow effects are
   stored in the pickup item's `minecraft:potion_contents.custom_effects` (slowness 600 /
   poison 100, `show_icon:1b`) and read back (tipped arrow 1/8 scaling preserved); drowned
   `ProjectileKind::Trident` now saves (`id` `minecraft:trident`, `pickup` Disallowed = 0,
   item, `DealtDamage`, `Owner`, ...) and `TridentSave`/`TridentNbt`/`ThrownTrident` model the
   full `Pickup` 0/1/2. Built and tested after item 2A and dragon/cloud: `horizon-client --lib`
   1127 passed/0 failed/36 ignored; `horizon-client-lib --lib` 1996 passed/0 failed/73 ignored
   (`entity_nbt` 103 passed/1 ignored, `arrows` 5/1, `projectiles` 35, `undead` 7, `hotbar` 4),
   all historical after the later fixes. New
   `client_probe entity_canonical_check RESOURCES WORLD_DIR [subdirs]` (like
   `be_canonical_check`; covers mobs, items, orbs, arrows, fireballs, throwables, spit, bullet,
   tridents, falling blocks, TNT, frames, armor stands, clouds, eyes, spawners, cushions, fangs,
   rockets and an other-entity fallback) ran on a real vanilla 1.21.5-saved V0 world and found
   23 diff groups (including raw base `Fire`/`Invulnerable`, passive `anger_end_time:-1`,
   classic `sound_variant`, hoglin `CannotBeHunted`, skeleton `FreezingTime`, frame `Rotation`,
   small_fireball `Fire` and wither skull); those fixes are in. Final `entity_canonical_check`
   on real vanilla 1.21.5 V0: **0 bad groups**; wolf `sound_variant` now matches; WitherSkull
   dispatched through the fireball path; `seen` 61 type keys; skipped 9 groups/15 entities
   (boats/minecarts/chest/furnace/hopper/tnt minecarts need container/game state; end_crystal
   gameplay save; painting variant dimensions registry). **Save scene and harness**:
   `tools/save_roundtrip_scene.py` is adapted to 1.21.5 (no
   `oak_shelf`/`copper_golem_statue`/`potent_sulfur`/`copper_golem`; `oak_chest_boat`; decorated
   pot `sherds` list; `conduit[waterlogged=false]`; `{Name,Properties}` states for
   `falling_block`/`tnt`/`block_display`; zombie/armor_stand `equipment`; painting lower-case
   `facing`; cloud `potion_contents:{potion:"minecraft:poison"}`; red bed block entity;
   `PersistenceRequired:1b` in the common summon NBT; support blocks for frames/painting; TNT
   fuse and cloud `Duration` 20000; a saveable marker placeholder at the same index as the
   leash knot, since 1.21.5's `LeashKnot` is `noSave()`; turtle `home_pos`/`has_egg`). The
   regenerated real vanilla 1.21.5 V0 has zero scene command failures: 93 block entities / 46
   ids, 69 top-level + 6 nested passenger entities (all scene UUIDs present), and
   `be_canonical_check` on V0 sees 93, 0 bad (bed and `keepPacked` included).
   `tools/test_save_roundtrip_parity.py` follows 1.21.5 (gamerules such as `doMobSpawning`,
   `maxEntityCramming` as a level.dat `GameRules` string, `playerdata/` paths, single-player
   `Data.Player` ignored, `command_failed` matching `Can't find element`), and
   `tools/vanilla_login.py` bot login sends select_known_packs id 14. The 31 changed tools
   Python scripts pass `py_compile`. The first full save roundtrip run (before the fixes)
   compared ~1225 chunks: blocks, biomes, light, level.dat, playerdata, scoreboard, raids and
   random_sequences were clean; its 245 diffs were 188 promoted-chunk heightmap diffs from the
   harness rule (stale `_WG` names; Horizon's heightmaps are correct), 13 `chunks.dat`
   ticket-order-only diffs (same multiset), 1 invalid 1.21.5 POI `minecraft:test_instance`
   from `test_instance_block` (removed), cloud `potion_contents` rewrite (loaded compound now
   preserved), 39 entity canonical diffs, 2 ignored timings (`fuse`,
   `active_effects[].duration`) and 1 vanilla log error for the same POI. In
   `test_conversion_water_save_parity.py`
   the real 1.21.5 vanilla reference showed `InWaterTime=37` in the feet-only scene (vanilla
   `Zombie.addAdditionalSaveData` uses `isInWater()`, cached body contact, not eye immersion);
   the harness reference was updated and Horizon's zombie save gate is `fluids.in_water`, with
   conversion semantics updated (once started, conversion continues out of water; starts at
   `conversionTime=300` / counter2 = 301, converting after 301 ticks). **Save roundtrip rerun
   (2026-12-25): FAILED (1 unexplained
   difference)** — all chunks, block entities, blocks, biomes, light, level.dat, playerdata,
   scoreboard and tickets clean; only `entity.sound_variant @minecraft:wolf#5`: vanilla
   writes `"minecraft:classic"`, Horizon wrote `null`. Verified 1.21.5 rule: only wolves
   have sound variants (`wolf_sound_variant` registry; cat/chicken/cow/pig have none);
   `Wolf.addAdditionalSaveData` writes `sound_variant` unconditionally including
   `"minecraft:classic"`, and `Wolf.readAdditionalSaveData` reads it (missing/invalid/unknown
   → classic default). Fixed in `crates/horizon-client/src/entity_nbt.rs`: Horizon now always
   writes `sound_variant` for wolves (None/classic/out-of-range index resolves to
   `minecraft:classic`, overwriting stale raw) and removes/ignores the key for every non-wolf
   species; regression tests added. The earlier claim that default `classic` is omitted for
   all species (based on V0 cat/chicken/cow/pig) was wrong and is replaced by this wolf-only
   rule.

   **Item 2B `/data merge entity`** (2026-12-25, now implemented in
   `Game::apply_entity_nbt`): all missing `Target` arms added — Orb, Painting, Projectile
   (all kinds: Arrow/Spectral/Trident, large/small fireball, wind/breeze charge, wither skull,
   throwables/potions, LlamaSpit/ShulkerBullet; Trident copies arrow state; owner resolution;
   preserves runtime seed/age etc.), Crystal, Dragon (new `Dragon::apply_nbt` with 1.21.5 load
   semantics: base+living/mob fields, health clamp, separate death times, phase only when
   numeric/out-of-range→Holding/same-phase no-op, hurt tracking), TNT, FallingBlock (sand
   fallback, anvil damage, tile data, portal cooldown, `f.saved`), Rocket (`Rocket::apply_nbt`,
   preserves attached state), Trident (`ThrownTrident::apply_nbt`, pickup 0/1/2, runtime
   counters), Spawner (`s.raw`), Cloud (`Game::apply_potion_cloud`/shared cloud template
   classification, exact potion_contents preserved, victims preserved, owner cached/resolved),
   and generic non-marker `Other` entities (display/interaction/marker/text preservation/base
   normalization/teleport_duration clamp). Existing-arm gaps fixed: mob health clamp, item
   discard on absent/empty/air item, frame check_interval preserved, boat leash read/clear,
   cart verified covered, plus `raw_mut` Spawner arm and persist owner-resolution visibility.
   Tests added for apply helpers and Rocket/Trident/Dragon/cloud template behavior.

   **Final build/test counts (fresh after wolf fix + item 2B)**: fresh fast binaries built
   2026-12-25 ~06:55–06:58 MSK (+03:00). `horizon-client --lib` 1159 passed/0 failed/36 ignored;
   `horizon-client-lib --lib` 2009 passed/0 failed/73 ignored; `horizon-client-render`
   `options_fixes` 13 passed; Python syntax pass. `entity_canonical_check` on V0: 0 bad groups
   (above). `test_save_roundtrip_parity.py --vanilla .local/save-roundtrip/run/v0/world
   --bin-dir target/fast --keep`: RC 0, 53.84s, **0 DIFF, 0 KNOWN GAP**, 32 expected ignored
   lines, final line `save round-trip parity ok (0 unexplained differences)` (1225 chunks;
   93 BEs; 69 top-level + 6 nested entities; vanilla reload log clean; POI `test_instance`
   removed; heightmaps/tickets/cloud potion_contents/entity canonical fixes verified).
   `test_conversion_water_save_parity.py --binary target/fast/horizon-client`: RC 0,
   1m21.73s, **primary 56/56 observations match, family 44/44 match** (zombie `InWaterTime`
   1.21.5 `isInWater`/cached body-water rule + conversion 301-tick convention). Artifacts
   `.local/save-roundtrip/run`, log `/tmp/opencode/save-roundtrip-latest.log` (temporary path
   caveat). Earlier counts (`horizon-client-lib --lib` 2006 passed) and the `--bin-dir` run
   (an external WIP in `game/server_mods/player.rs`, `GuestPlay.attack_ticks` private,
   blocked a fresh client build; not ours) are superseded by these fresh binaries.

   **Gameplay harness sweep (2026-12-25)**: 28 harnesses ran before the disk guard stopped
   further runs (disk fell to 1.13 GiB < 1.2 GiB; battery fine): **10 PASS** — lore_tooltip
   (10), tooltip_display (12), server_files (35/3913 lines), chest_load (96),
   zombie_cure_sound (804), spawner (6000), trial_spawner (2500), vault (3000),
   entity_death_loot (1526/20204 lines), enchanting (40992 offer lines). **17 FAIL**,
   categorized as oracle/harness migration or fixture gaps rather than this round's NBT:
   held_item_stack (Java NPE ItemModelResolver), trident (oracle NPE getChunkSource),
   sheep_dye + allay_interaction_state (NoSuchFieldException soundSeedGenerator),
   entity_bound_sound (NPE soundDevice), entity_sound_packet (AIOOB), entity_components
   (harness expects old advancement predicate shape), trading (missing prepared
   `data/minecraft/villager_trade`), command_exec (missing fixture maps/31.dat), squid_client
   (probe hardcodes `.local/horizon-client/26.3`), firework_tooltip (Rust shows unsubstituted
   `item.minecraft.firework_rocket.flight_duration` vs vanilla `Flight Duration: 7`),
   late_entity_pair (Rust missing `,motion:` suffix); behavioral/other-module mismatches:
   scoreboard 45/500 cases + 16 oracle errors (`dump` reset null), team_rules case 568
   spectator ff/si, mob_attributes vanilla 150 vs Horizon 82 types, command_parse permission2
   31,172/32,207 (permission0 32,207/32,207), entity_model zombie_villager right/left arm xRot
   0.4 difference. **1 TIMEOUT/disk stop**: hardcore_respawn (timed out after fast rebuild +
   vanilla side; leftover processes killed). **8 SKIP-setup** (debug/release builds
   unavailable without heavy rebuild: hotbar, creative, player_inventory, spawn_chunks,
   breeze_hook, shulker_space, mob_air, client_arrow, raider_celebration, arrow) and
   `test_options_parity` skipped then (migrated and passing in phase 2 below);
   `test_locator_bar` not runnable (no 1.21.5
   waypoint packets); 20 Batch-2 headless server harnesses deferred by the disk guard
   (server_entities, server_dragon, server_knockback, server_ops_feedback,
   server_player_targets, server_resource_pack, server_dimension_players, armor_stand_frost,
   boat_submerged, boat_paddle_reset, arrow_wind_charge, bed_explosion, fishing_hook_entities,
   spawn_egg_fluid, tick_order, tick_step_network, dragon_no_ai/death_roar/death_outside_end/
   not_the_fights). `test_datafix_parity` remains not runnable (26.3-shaped oracle, missing
   `.local/datafix` worlds/servers/JREs). **Known remaining gaps**: the `test_datafix_parity`
   oracle/worlds above; 24/348 non-compiling/retired Java oracles with `RETIRED 1.21.5:`
   headers and retire/rewrite plans in [port-1.21.5-oracles.md](port-1.21.5-oracles.md)
   (item 6); the gameplay harness migration failures listed above; `entity_canonical_check`
   skips (boats/minecarts/chest/furnace/hopper/tnt minecarts, end_crystal, painting);
   zombie-derived Drowned/ZombieVillager/ZombifiedPiglin `InWaterTime` persistence edge;
   explicit `show_icon:0` with `show_particles:1`; arrow single-effect/amplifier; nested
   hidden-effect chains; the painting default-variant `kebab` assumption; deferred Batch-2
   harnesses due to the disk guard; optional remaining benign `to_radians` render sites
   (item 3); and the worldgen gaps recorded in items 4, 6, 7 (24 non-compiling/retired
   oracles with plans in `port-1.21.5-oracles.md`; pre-existing
   `tools/test_carving_mask_parity.py` failure; the 2026-12-29 final refresh
   after source freeze completed — 22/22 reports current, optional 1/1, 0 stale
   sources/fixtures, `ALL REPORTS CURRENT`,
   `phase4-logs/report-check-20261229-151456.log` rc=0 1s at 15:14:56 MSK,
   3a rc0 268s / 3b rc0 220s / 3c rc0 402s / terrain rc0 23s / worldgen rc0 98s,
   worldgen report sha `b3941c3e959c…` / 127456 B (sources 658, fixtures 7,
   stale 0/0, rust_out `664e1eab4b1b`), tree-feature report sha
   `1901a32fcc75b2f282ada69c48c1abc6532c657203a116758f3b7e119c2a4a28` / 57436 B,
   state-provider report sha
   `66612c4c56371ff14e24580edb707e2b4ac7eb36c053fc40e4438b2388a3e7ec` / 60521 B,
   terrain report sha
   `8df808f404bb14b29b563d56052fd03065f20aa654d2b4db221c3cfa3e00b516` / 55197 B,
   noise report sha `edb3aa031d33…` / 13473 B, entity-particles report sha
   `8cf7d4e67a55…` / 2304 B; Batch 4 final (`SKIP_DEFAULT=1`) F1 tall rc0 543s
   + F2 biome rc0 149s, F3 skipped `SKIP_DEFAULT=1` not a pass; final
   datapack refresh complete, no pending datapack refresh remains). Historical/
   superseded: 2026-12-27 post-fix queue2 refresh (18 rerun PASS, all 20
   horizon-world-dependent reports refreshed 11:23:47-11:39:31 +0300,
   worldgen report sha then `282559a5afb1d032b6a9a86461f6151d4f722c86d70036f245ef384a552f6a4b`
   / 127456 B, batch5 `report-check-20261227-113931.log` rc=0 at 08:39:31Z
   22/22 + 1/1 optional, 0 stale; Batch4 post-fix run `20261227-114026`
   F1 tall 563s + F2 biome 155s PASS, F3 skipped; earlier post-rollup
   `loot.rs`/`suffocation.rs` stale_s=40 at 03:13-05:12Z checks cleared)).
   Resolved
   since: native 1.21.5
   terrain data switch is largely complete in prepare/runtime with prepared-26.3 fallback;
   native 1.21.5 terrain parity harness rewrite verified (7,948,872 matching terrain-fill
   lines per jar); biome datapack residual resolved (`ruined_portal.rs` unconditional
   netherrack/magma+drip-column writes and `processor.rs::block_age` default
   slab/wall/stairs states; 12345-full biome pack 1 chunk 0 differing, neighbor rect
   0,0,2,1 6 chunks 0 differing); terrain postprocessing-mark ordering fixed (focused
   terrain parity 27 chunks, 0 differing); `prepare_output.py` mismatch resolved
   (`OUTPUT_VERSION` 5, 18059 files, digest
   `8766ffb5bad4a120b0b7b8fba1c73f7c2ee28065289132697e038210682afaba`,
   `tools/prepare_output.py check` exits 0; earlier `OUTPUT_VERSION` 4 / `a76cefd6…`
   historical). No material harness, datapack fixture migration, stale unit-test failure
   or open save diff remains. Wolf `sound_variant`, `/data merge entity` (item 2B), save
   roundtrip and conversion-water are verified done.

   **Gameplay harness migration phase 2 (2026-12-25)**: **Verified Group A pass**:
   `held_item_stack` 50 cases/100 lines; `trident` 8 block steps; `sheep_dye` 576
   cases/1,152 lines; `allay_interaction_state` 288 cases/864 lines;
   `entity_bound_sound` 192 steps/673 lines; `entity_sound_packet` 3,600 payloads;
   `squid_client` 1,336 cases/1,336 lines; `firework_tooltip` 3,000 cases/lines;
   `late_entity_pair` 12 cases/37 lines; `entity_components` 32 cases/2,496 lines;
   `trading` 5,369 cases/28,482 lines. Oracle/harness fixes: `ItemModelResolver` non-null
   ModelManager, Arrow stand-in `hasChunk`/`dimensionType`/`getHeight`/`getDifficulty`,
   `Level.threadSafeRandom` (renamed soundSeedGenerator), 1.21.5 `Options.soundDevice`
   stub, 10 `SoundSource` values, advancement condition list + flat predicate keys with
   probe `normalize_1215`, 1.21.5 `map_31.dat` path, probe
   `horizon_core::VANILLA_VERSION` paths, firework key
   `item.minecraft.firework_rocket.flight` + space + number, chicken variant
   `EitherHolder`, trading legacy 1.21.5 path and fixture random stream. Genuine Rust
   fixes: firework tooltip key; `ServerEntity` pairing emits `SetEntityMotion` for
   non-living trackDelta entities (new `EntityState.living`); trading `check_day` full
   day-time restock, deferred 40-tick level-up, special-price reset on close, fixture
   tick fix; `CUSTOM_STATS` 75 entries (removed 3 26.3 stats); WanderingTrader baby 0.5
   scale; species layer prefixes. **Verified Group B pass**: `team_rules` 6,000/6,000
   (oracle sets `Minecraft.cameraEntity`); `mob_attributes` pass (4 oracle
   instantiations skipped: bee/drowned/villager/wither); `scoreboard` 500/500 with
   88,672 operations and 0 oracle errors (oracle color RESET serialization;
   `CUSTOM_STATS`); `entity_model` 1,596 cases over 42 layers (oracle EXTRAS class names
   mapped to 1.21.5; humanoid zombie-arm ordering/1.21.5 `animateZombieArms` after
   crouch, Drowned THROW_SPEAR post-step, piglin baby ear 30°, baby equine ageScale
   formula replacing 26.3 baby overrides); `options` 14,703 cases/2,117,372 lines.
   `command_parse` last verified run: 32,065/32,207 for permission 2/4 (142 mismatches
   per permission) and 32,207/32,207 for permission 0 (284 total), after fixes to loot
   condition/function codecs (`condition`/`function`, Either/List error semantics),
   `resource_or_id` SNBT-first flow, selector type-limited/inverse rules/cursors, recipe
   suggestions, component element/action/NBT source errors, block particle 1.21.5
   block-state/`flash`, block property arg order. Root cause of the 142/permission
   mismatches: packrat `Term::Chars` suppressed the literal error/suggestion at EOF
   where 1.21.5 `TerminalCharacters` always records it; the fix is applied in
   `crates/horizon-command/src/packrat.rs` with updated tests (SNBT EOF/literal errors,
   codec 012, suggestions at end of arguments, `clear`/SNBT suffix suggestions). The
   post-fix rerun in the phase-5 queue (2026-12-27) **passed 32,207/32,207 on each
   permission 4, 2 and 0 (0 mismatches; packrat EOF fix verified)**. Unit tests verified
   **before** the packrat EOF fix (historical): `horizon-command --lib` 56 passed;
   `horizon-client-core --lib` 77 passed/1 ignored; `horizon-client-render` targeted
   filters options 103 passed/2 ignored, sound 35, audio 22, settings 31, graphics 52.
   Historical unit-test run in the shared queue (2026-12-27; superseded by the
   full workspace run 2026-12-29 in "Final P0/P1 verification (2026-12-28/29)"
   below) all **PASS**: `horizon-command
   --lib` 58 passed / 0 failed (log
   `/home/carl/horizon-1.21.5-data/heavy-queue/run3-20261227-154658/horizon-command.attempt1.log`);
   `horizon-client --lib` 1210 passed / 0 failed / 37 ignored (log
   `/home/carl/horizon-1.21.5-data/heavy-queue/run3-20261227-154658/horizon-client.attempt1.log`);
   `horizon-client-lib --lib` final rerun PASS rc=0, 17:52:33–17:55:08 UTC (log
   `/home/carl/horizon-1.21.5-data/heavy-queue/run4-clientlib-20261227-175233.log`:
   `test result: ok. 2040 passed; 0 failed; 73 ignored; 0 measured; 0 filtered out;
   finished in 40.60s`). `horizon-client-lib --lib` retry history: first run3 attempt
   failed to compile at `crates/horizon-client/src/advancements.rs:5405` (lifetime
   error, fixed); second attempt (log
   `/home/carl/horizon-1.21.5-data/heavy-queue/run4-clientlib-20261227-172400.log`)
   compiled and ran 2038 passed / 2 failed
   (`advancements::tests::grant_everythings_rewards_accumulate_in_java_hash_map_order`
   HashMap capacity test + an animation zombie leg expectation, fixed); third/final
   rerun 2040 passed / 0 failed / 73 ignored. Historical fast binaries built
   2026-12-25 23:26/23:35 +03:00 (22:26/22:35 EET):
   `client_probe` 42,852,480 bytes and `horizon-client` 111,726,456 bytes included the
   phase-2/phase-3 source edits including the packrat EOF fix at that time; post-shutdown
   source edits had postdated them (12 `.rs` files, latest 2026-12-26 03:21:39 +03;
   includes other-session edits in horizon-client/mobs, lan, protocol, server_mods and
   horizon-server-mods). The shared-queue phase-5 job (`run_phase5.sh`) rebuilt both fresh
   under the locks first (2026-12-27 00:28:52/00:32:59 +03, build-probe 84s, build-client
   217s rc0), superseding the stale binaries. Sound-source migration
   is verified by unit tests and `entity_bound_sound`; `test_sound_engine_parity` is not
   runnable because prepared resources lack `assets/minecraft/sounds.json` and the
   `sounds/` `.ogg` tree (~323 MB via `horizon-prepare sounds`; none in jars/asset store
   locally).
   `test_datafix_parity` is not runnable: `VanillaDataFixOracle.java` is still
   26.3-shaped (`FileFixerUpper`/`FileFix`/`UpgradeProgress`/26.3 `SAVED_DATA_*` and
   world layout absent in 1.21.5) and `.local/datafix` worlds/servers/JREs are absent.
   Remaining gaps: `entity_model` renderer-pair discovery still expects decompiled
   1.21.5 sources (absent), so only the 42 EXTRAS layers are compared (144 jar-derivable
   layers are follow-up); Horizon-only quality options removed from `options.txt` derive
   from `graphicsMode`/defaults (move to `horizon-graphics.txt` follow-up).
   **Phase-5 gameplay queue executed (2026-12-27)**: shared-queue job `run_phase5.sh`
   finished 2026-12-27 01:41:05 +03 (00:41 EET); 25 rows in
   `.local/phase2-handoff/phase5/run.log`, validator
   `.local/phase2-handoff/validate_phase5_run.py` counts **20 rc0, 5 rc1, 0
   timeout/guard/unrun**; archive snapshot
   `.local/phase2-handoff/phase5/runs/20261227-020529` (471 MiB, 2825+ files, 0 absent;
   4 files >20 MB skipped: command-parse perm2/4 vanilla/rust jsonl). Builds rc0:
   build-probe 84s, build-client 217s (fresh binaries before harnesses). **PASS (20 rc0
   rows incl. both builds)**: `command_parse` 32,207/32,207 on each permission 4, 2, 0
   (0 mismatches; packrat EOF fix verified; 27s); `hardcore_respawn` 2 lines (51s);
   `server_resource_pack` 5 players (80s); `arrow_wind_charge` 2 lines (35s);
   `tick_step_network` 11 native packet observations (32s); `dragon_no_ai` matches vanilla
   (stepped/restarted Pos [8.5d,100.0d,8.5d], NoAI 1b, client_flags 1; 90s);
   `dragon_death_roar` loud roar event 1028 at 8,230,3 data 0 global true (37s);
   `dragon_death_outside_end` egg/end_portal/bedrock 0, experience 500 (67s);
   `dragon_not_the_fights` alone/arriving/won match (235s); `server_dragon` fight started,
   tracked as vanilla (spawn data 0, paired [9,16], entries [(9,3),(16,1)],
   attributes/equipment empty, passengers []; 75s); `server_entities` 34 entities
   identical (72s); `boat_submerged` 20 passenger observations match (158s);
   `fishing_hook_entities` 5 lines (116s); `server_ops_feedback` 17 chat lines (116s);
   `server_dimension_players` 44 lines (232s); `tick_order` 82/82 cells, KNOWN={} (40s);
   `bed_explosion` 12/12 cases identical (128s; no report.json artifact, evidence stdout +
   `.local/bed-explosion-parity/{vanilla,horizon}.txt`); `server_knockback` **24/25 cases
   identical** (369s; known pvp-mace accepted residual, NOT 25/25). **FAIL (5 rc1, pre-fix; all 5 now pass in the targeted rerun below)**:
   `command_exec` (82s; 14,306/14,448 commands match, 142 mismatches in
   `.local/command-exec-parity/mismatches.jsonl`; 16 buckets = 140 genuine Rust + 1
   filtered corpus fixture + 1 permissive Rust parser: predicate normalization 9 (incl.
   selector `entity_properties` `type`), random_chance 1, item modifier shape 37, inline
   loot normalization 9, ItemStackTemplate nested `count: 1` 51, SNBT byte-array `B`
   suffix 19, empty AreaEffectCloud tick 3, effect feedback 1, horse rider rotation after
   cross-dim reload 2, armor stand HurtByTimestamp 1, missing 1.21.5 causes_suffocation
   default 2, scoreboard set-0 message 1, minecart drag double 0.95 2, lingering potion
   cloud hit location 2, progression XP order 1; full 16-bucket table + file:line fixes
   in the results doc); `boat_paddle_reset` (178s; vanilla precondition failed 5/5, 24
   transitions vs EXPECTED 26; deterministic harness tracking artifact — Bob rear seat
   chunk (0,-1) pairs after Alice dismounts, Horizon pairs early as proved by
   `boat_submerged`; fix add `two-riders-sync` step after `two-riders-setup` in
   `tools/test_boat_paddle_reset_parity.py`, keep EXPECTED 26 lines, no Rust/protocol
   change); `spawn_egg_fluid` (161s; vanilla precondition failed 5/5; two harness bugs —
   `shown()` drops red-wrapped component, EXPECTED peaceful stale — plus stale Rust
   peaceful short-circuit `spawn_egg_allowed` at
   `crates/horizon-client/src/game/creatures.rs:7067-7091` vs client prediction
   `game/remote.rs:8841,9384`; remove it so egg spawns/consumes/awards stat then
   check_despawn discards; `cmd_summon` peaceful guard `game/commands.rs:2331-2333` looks
   26.3-only follow-up); `armor_stand_frost` (172s; 0 errors, 7 positive frost checks
   vanilla ice 24/44 vs Horizon 0; `replace_disk` `game/enchant_effects.rs:1293-1307`
   reads only 26.x `block_state.id`, fix use `state_provider_state`
   `enchant_effects.rs:105-140` like `replace_block` 1190-1198; negative controls match);
   `server_player_targets` (153s; 0 errors, 4 transcript diffs at 2 steps × 2 players:
   1.21.5 GiveCommand non-single branch uses `commands.give.success.single` with
   target-count Integer at `game/commands.rs:1547-1555`; effect give/clear feedback uses
   selected target list size/first target while return/error uses changed count at
   `game/commands/effects.rs:47-180`, latent `effect give` mismatch). No source/harness
   fixes were applied during the run; fixes were applied afterwards and verified by the
   targeted rerun (observed PASS; see "Phase-5 targeted rerun and final state" below).
   Remaining gaps (not regressions of the observed PASS): `sound_engine`
   (missing `sounds.json`/`.ogg`), `test_datafix_parity` (26.3-shaped oracle / missing
   worlds), `entity_model` 42 EXTRAS layers only (144 jar-derivable follow-up),
   Horizon-only quality options move. (The updated command unit tests and full
   `horizon-client --lib`/`horizon-client-lib --lib` were later rerun in the shared
   queue on 2026-12-27 and all passed — `horizon-command --lib` 58/0,
   `horizon-client --lib` 1210/0/37 ignored, `horizon-client-lib --lib` 2040/0/73
   ignored; see "Final P0/P1 verification (2026-12-28/29)" and "Historical
   unit-test and Java-host state (2026-12-27)" below.) Full triage:
   `.local/phase2-handoff/PHASE5-RESULTS.md`;
   original archive: `.local/phase2-handoff/phase5/runs/20261227-020529`; targeted rerun
   archive: `.local/phase2-handoff/phase5/runs/20261227-111423-targeted`; validator:
   `.local/phase2-handoff/validate_phase5_run.py`. Key changed areas
   (gameplay/oracles/harnesses/tools fixes, docs) are recorded above; persistent
   handoff notes/reports live under `.local/phase2-handoff/` (`README.md`, `env.txt`,
   `PHASE5-RESULTS.md`, and 9 available pre-phase-5 `report.json` files in `reports/`;
   pre-reboot `/tmp` harness logs were wiped by the machine restart).
   **Post-reboot state (updated 2026-12-27)**: handoff docs/reports intact; phase-5 queue
   executed 2026-12-27 01:41:05 +03 with fresh builds (build-probe 84s, build-client 217s)
   and 25 recorded rows (20 rc0 / 5 rc1 / 0 unrun); the 5 previously failing harnesses
   then passed in targeted rerun attempt 3 (see below). Original queue ran under the
   shared queue/locks with the battery hysteresis rule (initial/restart gate >=90%;
   once started continue while capacity >=20%; pause and wait back to >=90% only if
   below 20%), disk >=15 GiB (historical 2026-12-27 gate; current disk gate is
   **10 GiB** / 10,485,760 KB per user, and the scheduler policy is
   gate-before-job / no mid-run kill), and no source edits during
   `tick_step_network`'s source-hash guard.
   **Phase-5 targeted rerun and final state (2026-12-27, observed PASS)**: targeted rerun
   attempt 3 ran in `.local/phase2-handoff/phase5-targeted/20261227-111423/` — rows
   2026-12-27 11:14:23–11:23:42 +03 (08:14:23–08:23:42 UTC), total 559 s, shared queue 2
   gameplay-targeted attempt=3 rc=0 (queue source
   `/home/carl/horizon-1.21.5-data/heavy-queue/run2-20261227-071650/{queue.log,gameplay-targeted.attempt1-3.log,results.tsv,...}`
   plus `latest-run2.txt`). Attempts 1 (`20261227-110737`) and 2 (`20261227-110940`) were
   historical 90% guard stops at battery 89 (not failures; guards were later patched to
   hysteresis: continue while battery>=20%, pause only below 20% then wait back to
   >=90%; `heavy()` post-lock recheck also uses the >=20% floor; that 2026-12-27
   script's disk check was >=15728640 KB = 15 GiB, historical; the disk gate is now
   lowered to 10 GiB / 10,485,760 KB per user, scheduler policy gate-before-job /
   no mid-run kill).
   Evidence archive:
   `.local/phase2-handoff/phase5/runs/20261227-111423-targeted/` — 763 files,
   116,557,866 bytes (~111.2 MiB), no skipped/absent; includes `logs/`,
   `logs/attempts-110737+110940`, `artifacts/<five names>` (all `report.json` match live
   by sha256), `queue/` (14 queue2 files from `run2-20261227-071650`), `MANIFEST.txt`,
   `env.txt` (built by a helper; preserve this path). Binary facts from archive `env.txt`:
   `target/fast/horizon-client` size 111,874,352, mtime 2026-12-27 11:13:13 +03;
   `examples/client_probe` size 43,018,696, mtime 11:09:00 +03 (fresh; `build-probe`/
   `build-client` rows were 0 s cached because built just before/within queue 2).
   Observed targeted rows: `build-probe` rc0 0 s cached; `build-client` rc0 0 s cached;
   `command_exec` rc0 81 s: `total: 14448/14448 commands match`,
   `.local/command-exec-parity/report.json` commands 14448 / mismatches 0 (3
   `positive_result` overrides remain in report.json — fire fill 31 vs 19, plus two 0/0 —
   a masked presence-only residual, not a mismatch row); `boat_paddle_reset` rc0 77 s:
   `boat paddle resets: 26 metadata transitions match vanilla` (report.json lines 26);
   `spawn_egg_fluid` rc0 75 s: `spawn eggs in fluids: 10 cases, 30 results match vanilla`
   (report.json lines 30); `armor_stand_frost` rc0 173 s: `armor-stand Frost Walker: 17
   results match vanilla` (report.json lines 17); `server_player_targets` rc0 153 s:
   `server player targets: 109 lines identical` (report.json lines 109). Final phase-5
   state: all 25 gameplay rows are now observed PASS across the two runs — the original
   phase-5 queue 20 rc0 rows (archive
   `.local/phase2-handoff/phase5/runs/20261227-020529`) plus the 5 previously failing
   harnesses now rc0 in the targeted rerun. Original counts preserved: `command_parse`
   32,207/32,207 on each permission 4, 2, 0 (0 mismatches); `hardcore_respawn` 2 lines;
   `server_resource_pack` 5 players; `arrow_wind_charge` 2 lines; `tick_step_network` 11
   native packet observations; `dragon_no_ai`/`dragon_death_roar`/
   `dragon_death_outside_end`/`dragon_not_the_fights` match vanilla (4); `server_dragon`
   matches vanilla; `server_entities` 34 entities; `boat_submerged` 20 passenger
   observations; `fishing_hook_entities` 5 lines; `server_ops_feedback` 17 chat lines;
   `server_dimension_players` 44 lines; `tick_order` 82/82 cells (KNOWN={});
   `bed_explosion` 12/12 cases (no report.json; stdout/transcript evidence);
   `server_knockback` 24/25 with the accepted known pvp-mace residual (separate, not full
   25/25). Remaining gaps (not regressions of the observed PASS): `sound_engine`/sound
   harnesses need prepared sounds (missing `assets/minecraft/sounds.json` and `.ogg`
   tree); `test_datafix_parity` not runnable (26.3-shaped oracle, `.local/datafix`
   absent); `entity_model` 42 EXTRAS layers only (144 jar-derivable layers follow-up);
   Horizon-only quality options moved-out follow-up; `server_knockback` pvp-mace known
   residual; `command_exec` positive_result override fire count raw difference 31 vs 19;
   optional default F3 skipped `SKIP_DEFAULT=1` (not a pass). The updated Rust unit tests
   after the fixes and full `horizon-client --lib`/`horizon-client-lib --lib` were rerun
   in the shared queue on 2026-12-27 and all PASS (`horizon-command --lib` 58 passed /
   0 failed; `horizon-client --lib` 1210 passed / 0 failed / 37 ignored;
   `horizon-client-lib --lib` 2040 passed / 0 failed / 73 ignored; see below).
   **Final P0/P1 verification (2026-12-28/29, current; source frozen after these fixes)**:
   - P0 fixes/tests PASS: `launch_api` PASS rc=0 615s (log
     `/home/carl/horizon-1.21.5-data/heavy-queue/p0-verify-20261228-190949/launch_api.attempt1.log`;
     4 passed / 0 failed); `custom_component_wire` PASS rc=0 128s (log
     `/home/carl/horizon-1.21.5-data/heavy-queue/p0b-verify-20261229-075950/custom_component_wire.log`;
     1 passed / 0 failed; after `custom.rs` 1.21.5 container/pot fix);
     `horizon-protocol --lib --tests` PASS rc=0 (log
     `/home/carl/horizon-1.21.5-data/heavy-queue/p0b-protocol-20261229-082836.log`;
     209 passed / 0 failed / 13 ignored + separate 1 passed / 0 failed).
   - Full Rust workspace `cargo test --profile fast --workspace --lib --bins --tests --no-fail-fast`:
     PASS rc=0 1382s, ALL targets green (log
     `/home/carl/horizon-1.21.5-data/heavy-queue/p1-final-20261229-083235/rust-workspace.log`;
     includes `horizon-java-host` 53/0, `horizon-command` 58/0, `horizon-client`
     1210/0/37 ignored, `horizon-client-lib` 2040/0/73 ignored,
     `horizon-client-render` 1525/0/45 ignored). `weighted_provider` 3/3 PASS
     after correcting `weighted.rs`: vanilla decodes all-zero weights OK and
     only sampling errors (reverted our zero-total rejection; test expectations
     corrected). `lan_bot` 18/18 PASS.
   - Python unittest discovery: 673 tests, 1 failure + 17 errors + 1 skipped —
     ALL 18 are documented environment waivers (17 missing
     `.github/workflows/*.yml` + 1 missing `.git` metadata); log
     `/home/carl/horizon-1.21.5-data/heavy-queue/p1-final-20261229-083235/python-unittest.log`
     (`Ran 673 tests in 30.568s`, `FAILED (failures=1, errors=17, skipped=1)`).
     Triage fixed 16 genuine stale-test/fixture drifts across 12 files (54
     pure-Python tests pass); rust-fixture tests ran in the full suite with no
     genuine failures.
   - Java/Fabric host: attempt 10 PASS rc=0 (2026-12-27) remains the latest Java
     runtime run (details in the historical paragraph below; `docs/java-mod-host.md`).
   - Honest P2 gaps kept: `sound_engine` missing `sounds.json`/`.ogg`;
     `test_datafix_parity` not runnable (26.3 oracle / missing worlds);
     `entity_model` 42 EXTRAS layers only; `server_knockback` 24/25 pvp-mace
     residual; `command_exec` positive_result override fire count 31 vs 19;
     optional F3 skipped (`SKIP_DEFAULT=1`, not a pass); ghost print-only
     `ok=false`; rustfmt `INFO-DIFF` informational; single-player/LAN in-game
     Java host unrun; Python 18 environment waivers (not genuine failures).

   **Historical unit-test and Java-host state (2026-12-27; superseded for Rust/Python
   by Final P0/P1 verification above; Java attempt 10 remains latest Java runtime)**:
   Rust unit tests in the shared
   queue all PASS — `horizon-command --lib` 58 passed / 0 failed (run3 log
   `/home/carl/horizon-1.21.5-data/heavy-queue/run3-20261227-154658/horizon-command.attempt1.log`);
   `horizon-client --lib` 1210 passed / 0 failed / 37 ignored (run3
   `.../run3-20261227-154658/horizon-client.attempt1.log`); `horizon-client-lib --lib`
   final rerun rc=0 17:52:33–17:55:08 UTC (log
   `/home/carl/horizon-1.21.5-data/heavy-queue/run4-clientlib-20261227-175233.log`,
   2040 passed / 0 failed / 73 ignored, 40.60 s; retry history above). Java/Fabric host
   attempt 10 PASS rc=0 (2026-12-27 17:10:05–17:13:39 UTC, 214 s): steps 1a–5b PASS,
   normal + GUI smoke `miss_report=EMPTY`, GUI 217 draw ops, MixinAudit 765 rows /
   301 exported classes, `TOTAL 539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED`;
   step 6 rustfmt informational `INFO-DIFF` rc=1 (not a failure, no source edits);
   print-only non-fatal
   `ghost render probe: ok=false stage=create-schematic error=no-schematic-class`;
   source frozen / no more heavy needed for Java;
   single-player/LAN in-game Java host verification unrun (full detail in
   `docs/java-mod-host.md`). Honest residuals kept: optional default F3 skipped
   `SKIP_DEFAULT=1` (not a pass); `sound_engine` missing `sounds.json`/`.ogg`;
   `test_datafix_parity` not runnable (26.3 oracle / missing worlds); `entity_model`
   42 EXTRAS layers only; `server_knockback` 24/25 pvp-mace known residual;
   `command_exec` positive_result override fire count 31 vs 19; ghost print-only
   `ok=false`; rustfmt informational diff.
   Post-rerun static reviewer follow-ups (NOT observed harness failures; source/scripts
   frozen; report to orchestrator): (1) **RESOLVED by orchestrator patch** —
   `.local/phase2-handoff/run_phase5_targeted.sh` (current sha256
   `99e1d3dcf8d840bd17666755b0f8940e6844ba903f3444aa59ee2cf7c7f87255`; orchestrator
   patched guard hysteresis after earlier historical `dbe3831a…`; `bash -n` clean) now
   uses the battery>=20% hysteresis floor in both `guard()` (continue while >=20%,
   pause only below 20% then wait back to >=90%) and the `heavy()` post-lock recheck
   (floor >=20%, not >=90; disk check in that 2026-12-27 script was >=15728640 KB
   = 15 GiB, historical — current disk gate is 10 GiB / 10,485,760 KB per user,
   scheduler policy gate-before-job / no mid-run kill); (2) suffocation global
   `Resources` binding still uses the 26.x compat `causes_suffocation` tag and
   `game/cushions.rs state_suffocating` is still tag-only, while the world_tables path now
   uses the 1.21.5 default (`solid_render && full_collision`) — follow-up to unify/ignore
   the compat tag;
   (3) `horizon-command/src/codec.rs` still accepts the 26.3 `filtered` `on_pass`/`on_fail`
   shape (the corpus now uses 1.21.5 `modifier`) — strict 1.21.5 validation follow-up;
   (4) armor stand `HurtByTimestamp` preserves raw/default 0 on save but is not tracked
   live in session — follow-up; (5) `horizon-items/src/item_data.rs` `canon_tag`
   byte-array format lacks the element `B` suffix (pretty SNBT now `[B; 1B, 2B]`) —
   internal/test-format consistency follow-up; (6) the targeted rerun script runs harnesses
   only, not newly added unit tests (those unit tests were later rerun separately in the
   shared queue on 2026-12-27 and all passed — `horizon-command --lib` 58/0,
   `horizon-client --lib` 1210/0/37 ignored, `horizon-client-lib --lib` 2040/0/73 ignored).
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
    graphics_mode`); the 26.x-only video options live on Horizon Graphics. OptionsScreen is
    1.21.5's: the 61-pixel header (title, FOV and Online/Difficulty at y 29), the two-column
    150-pixel grid of 1.21.5's buttons from y 91 (Skin Customization ... Accessibility, then
    Horizon Settings and Mods in the Telemetry/Credits slots, Credits & Attribution) and Done
    in the 33-pixel footer; 1.21.5's options pages have no search box (the only options search
    is Horizon's own Graphics page). ReceivingLevelScreen is 1.21.5's:
    `multiplayer.downloadingTerrain` 50 above the centre, with no spinner or progress bar, over
    its reason's background (nether portal sprite, End portal shader, or panorama + blur +
    in-world menu background), closing when the player's section is compiled
    (`LevelRenderer.isSectionCompiled(player.blockPosition())`) or after the 30 s wait limit
    (strictly past `createdAt + 30000`), narrating `narrator.ready_to_play` on close; its
    `LevelLoadStatusManager` waits for `LEVEL_CHUNKS_LOAD_START` and then the player's compiled
    section (or outside build height, spectator, dead), and sends `PlayerLoaded` once. It is
    used for singleplayer joins and respawns too; the LevelLoadingScreen chunk map is only the
    single-player server-start wait. Edit Server Info is EditServerScreen's (addServer.*).
    Translation keys the client still uses that 1.21.5's lang lacks (a scan of the sources,
    2026-11-09; sound event ids aside) point at the rest of 26.x's UI: options_ui (40: Graphics
    API, presets, texture filtering, chunk fade, music frequency and toast, Invert Mouse X/Y,
    chat drafts, in-game notifications, Ctrl-click emulation...), the F3 debug options screen
    and entries (debug.options.*, key.debug.debugOptions/fpsCharts/networkCharts...,
    debug.improvedTransparency), BookSignScreen (book.sign.*), book and recipe book
    page button narrations, the pack and buffet search boxes. StatsScreen and the singleplayer
    loading map are 1.21.5's (General/Items/Mobs buttons 120 wide over Done in a 33/58
    HeaderAndFooterLayout; the map's diameter from spawnChunkRadius + 1 + the generation
    pyramid's radius, `ChunkMapSize::from_spawn_chunk_radius`). Since 2026-11-09 also done: Server Links (ServerLinksScreen), clicked
    commands (no confirmation; its plumbing is gone), server dialogs
    (ShowDialog/ClearDialog, /dialog, the Quick Actions key, the dialog registry), the
    code of conduct (screen, packets, `enable-code-of-conduct`), Realms join codes,
    Sound/Chat/Accessibility/Mouse/Controls/Online option lists, loading screen texts, and the F3 screen:
    DebugScreenOverlay's fixed lists (game/debug_lines.rs, formats in debug_overlay.rs) at the
    GUI scale under screens; 26.x's Debug Options screen, entries, profiles and
    debug-profile.json are gone; hitboxes and chunk borders are plain switches. Since 2026-12-22
    the debug keys are 1.21.5's fixed `KeyboardHandler.handleDebugKeys` keys (F3+1/2/3,
    A/B/C/D, G/H/I/L/N/P/Q/S/T/F4, F3+Escape; F3+C crash) plus Horizon's fixed F3+R/E repro
    keys when enabled; `key.debug.*` and the other 26.x-only key mappings (`key.friends`,
    `key.toggleGui`, `key.toggleSpectatorShaderEffects`, `key.spectatorHotbar`) are gone from
    Options, as are 26.x's F3+V version dump and F3+X improved transparency. The keybinding
    table is 1.21.5's `Options.keyMappings` (only sneak/sprint are ToggleKeyMappings; category
    labels use `key.categories.*`). 1.21.5's `KeyboardHandler.handleChunkDebugKeys`
    (E/F/L/O/U/V/W) is dead code never called by `keyPress`, so those keys do nothing in
    vanilla 1.21.5. F3's right column now has a `Java:` line (reporting `Horizon <version>
    (native)`, there is no JVM) and memory lines on Linux, macOS and Windows;
    `Blending: Old` comes from the saved chunk's `blending_data`; GPU backend names are named
    from wgpu's backend (OpenGL/Vulkan/DirectX 12/Metal). F3 still differs: `AS:` is `??`
    (26.x noise data), `pU`/`aB` always 0, no profiler pie, wgpu adapter names instead of GL
    renderer strings, and the `Java:` line has no JVM version.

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
Left: the iOS target only passed `cargo check`, not a real build; WebAssembly mods are gone upstream, server mods
have to be native mods (ChatGPT drafts of WorldEdit's core, Alternate Current-style wire and
Fastback-style backups: horizon-1.21.5-data/chatgpt-tasks). `destroy_oit_stage_*` (26.x) are
not loaded: 1.21.5 uses `destroy_stage_0..9` only.
