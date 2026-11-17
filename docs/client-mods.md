# Client mods to reproduce in Horizon

What the user's client-side Fabric mods do, what Horizon already has, and the work left, split into
self-contained logic tasks for ChatGPT (numbered from 39; 01-38 exist in `horizon-1.21.5-data/chatgpt-tasks`)
and integration work for Sonnet agents. **Excluded: Axiom, WorldEdit.**

Sources (all read-only): jars in `.minecraft/versions/Server/mods`, decompiled with Vineflower into
`horizon-1.21.5-data/modsrc/<mod>/src` (resources, lang files in `.../<mod>/jar`). Full per-option lists with
defaults and English descriptions: `horizon-1.21.5-data/modsrc/features/{litematica,minihud,tweakeroo,itemscroller,tweakermore}.txt`
(`section|key|default|description`). The user's configs are in `.minecraft/versions/Server/config`.

Marks: **U** = the user has it on or bound (do first). Status: DONE / PARTIAL / MISSING in Horizon.
Needs: C = client only, S = needs Servux, K = needs Carpet.

## 0. Summary

| Mod | Config entries (defs) | User-used | Horizon |
|---|---|---|---|
| MaLiLib 0.24.2 | framework (JSON config, keybinds, GUI, overlays) | all of it | MISSING |
| Litematica 0.22.2 | 144 settings, 66 hotkeys, ~25 renderer/overlay switches | ~60 (see 1) | MISSING (format crate 22 exists) |
| MiniHUD 0.35.2 | 59 info lines, 40 renderer toggles, 140 settings | 15 lines, 4 overlays | MISSING (F3 chunk borders/hitboxes only) |
| Tweakeroo 0.24.2 | 83 tweaks, ~45 disables/fixes, 161 settings, 41 hotkeys | ~25 tweaks, 4 disables | MISSING (zoom/fullbright via other paths) |
| ItemScroller 0.27.2 | 40 settings, 32 hotkeys, 12 feature toggles | all toggles on | PARTIAL (Mouse Tweaks-style + sort) |
| TweakerMore 3.26.4 | ~190 options | ~10 | MISSING |
| Continuity 3.0.1 | 3 toggles + CTM/emissive/layer rules | all on | DONE except block layers (verify) |
| Iris 1.8.11 | shader packs (Complementary Reimagined; user has shaders OFF) | pack picked, off | PARTIAL |
| Sodium 0.6.13 | perf + 3 visible options | FAST leaves/weather | DONE (equivalents) |
| Distant Horizons 3.0.0-b | LOD renderer + server sync | on, 256 chunks | PARTIAL (own LOD, `horizon:lod`) |
| ModMenu 14.0.0-rc.2 | in-game mod list | classic style | PARTIAL (launcher Mods page) |
| tl_skin_cape 1.36 | skins/capes for offline accounts | yes | PARTIAL |
| Carpet / TIS / Servux / ShulkerFix / Lithium (client parts) | see 9 | | mostly server side, done |

## 1. Litematica (U = user's config/hotkeys)

All needs C unless marked S. Status MISSING for everything below except the file format (task 22, server side only; reuse for the client loader).

| Feature | U | Needs | Notes (config key) |
|---|---|---|---|
| Schematic ghost-block rendering, fake lighting, translucent resort, fluids, entities, block entities | U | C | `enableSchematicRendering`, `enableSchematicBlocksRendering`, `renderSchematicEntities/TileEntities`, hotkey M,G / M,R |
| Overlay (missing/extra/wrong block/wrong state/diff block): sides + outlines + model outlines, through-blocks (RIGHT_CONTROL) | U | C | `schematicOverlay*`, colours in config |
| Area selection: boxes, corners/expand mode, nudge (KP_0), grow/shrink, origin, per-world selections, M,S manager | U | C | `areaSelectionsPerWorld`, `changeSelectedCornerOnMove` |
| Tool item (stick): place corner 1/2 (mouse1/2), select element (mouse3), modifiers ALT/SHIFT, toggle M,T | U | C | `toolItem*` |
| Placements: load/rotate/mirror/origin/sub-regions, M,P list, placement settings (KP_SUBTRACT), area settings (KP_MULTIPLY) | U | C | `schematicPlacementRotation/Mirror`, `fixChestMirror/RailRotation/StairsMirror` |
| Layer modes (all/single/range/above/below), UP/DOWN, M,PageUp/Down | U | C | `layerMode*` |
| Schematic Verifier (M,V), error markers, results list | U | C | `verifierOverlayEnabled`, `schematicOverlayType*` |
| Material list (M,L), HUD, save to file, auto-collect (TweakerMore) | U | C | `renderMaterialListInGuis`, `materialListIgnoreState`; a `material_list_*.txt` exists in the user's folder |
| Info overlay + block info lines (I), status HUD auto, tool HUD | U | C | `blockInfoLinesEnabled`, `blockInfoOverlayEnabled`, `statusInfoHudAuto` |
| Easy place (G toggle, BUTTON_2 use, hold), protocol v3, swing hand | U | C (+ server accepts Carpet/Litematica protocol) | `easyPlace*`, `easyPlaceProtocolVersion` |
| Pick block from schematic (mouse3, M+mouse3), shulker search, avoid damageable | U | C | `pickBlock*`, `pickBlockableSlots` |
| Execute operation (M,J): replace-all (KP_6), break/place modes, command-based fill/clone | U | C/S | `schematicEdit*`, `commandFill*`, `commandLimitPerTick` |
| Paste via Servux (`servux:litematics`), no chunk clamp, command fallback (setblock/fill/summon), NBT restore | U | S | `pasteUsingServux`, `paste*` |
| Save area as schematic to file (CTRL+ALT+S) / in memory, .litematic load, Schematica `.schematic`, vanilla `.nbt`, Sponge | U | C | `datafixerMode`; DataFixer for old versions |
| Entity data sync (BE/entity NBT from server) | U | S | `entityDataSync*` |
| Sign text paste | U | C | `signTextPaste` |
| Placement restriction, highlight block in inventory, generate lowercase names, schematic VCS/projects | | C | off or hidden |
| GUIs: main menu (M), loaded schematics, manager, placements, area editor, settings (M,C), material list, verifier | U | C | malilib GUI framework |

## 2. MiniHUD

| Feature | U | Needs | Notes |
|---|---|---|---|
| Info lines ON: FPS, real time, world time, coordinates, block position, facing, speed, server TPS, Servux, mob caps, loaded chunks, region file, looking-at block, comparator output | U | server TPS: Carpet/TIS or Servux; mobcaps: Carpet tab list; Servux line: S | `InfoToggle`; line order in `InfoLineOrders` |
| Info lines ordered but off: weather, bee count, furnace XP, looking-at effects/player XP, zombie conversion, panda gene, dolphin treasure, entity variant, player experience | U | S for entity NBT | order set, toggle off |
| Other lines: memory, particle count, difficulty, entities, tile entities, light level, biome, slime chunk, chunk sections/updates, distance, rotation, block break speed, ping, horse speed/jump, sprinting | | C | |
| Main toggle (T,M), HUD alignment, font scale 0.5, text background, formats (`%.1f`, `yyyy-MM-dd HH:mm:ss`, MC time) | U | C | `Generic` |
| Renderer toggles ON: light level overlay (F7; markers square, numbers block, range 24), structure bounding boxes (main toggle), shape renderer | U | structures: S (`servux:structures`) | `RendererToggle` |
| Other overlays: beacon range, biome border, block grid, conduit range, random ticks (fixed/player), region file, slime chunks, spawnable column heights, spawn chunks (real/player), villager info (offers, price range, conversion ticks) | | C | villager info ON by default |
| Shapes (box, circle, sphere, line, spawn spheres), shape editor | U (renderer on) | C | `ShapeRenderer` |
| Debug data renderers (bees, brain, goal selector, pathfinding, village, structures, game events, raid center, neighbours, chunk loading) | defaults on | S (`servux:hud_metadata`) or single player | |
| Inventory preview (LEFT_ALT, mouse3 toggles screen), shulker/bundle/map previews, bundle tooltips, villager preview colours | U | C | |
| Entity data sync, HUD data sync (Servux), Carpet mob-cap parsing | U | S/K | |

## 3. Tweakeroo

| Feature | U | Needs | Horizon |
|---|---|---|---|
| Flexible block placement (BUTTON_4 rotation, BUTTON_5 offset), accurate placement protocol auto, client placement rotation, remember from click, overlay colour | U | C (+ Carpet/Litematica protocol on server) | MISSING |
| Free camera (V), player inputs in freecam | U | C | MISSING (spectator cameras exist, `lan_camera.rs`, `remote_camera.rs`) |
| Fly speed presets (B; EQUAL, BACKSPACE, NUM_LOCK, KP_DIVIDE), custom deceleration | U | C | MISSING |
| Zoom (BUTTON_3, FOV 30, mouse sensitivity scaling) | U | C | DONE (native mod Zoom, `docs/native-mods.md`) |
| Gamma override (F8, value 16) | U | C | DONE-equivalent (`fullbright` extra, `extras.rs`) |
| Hand restock (+ pre-restock threshold 6), swap almost-broken tools (threshold 20) | U | C | MISSING |
| Hotbar scroll (T,Y), hotbar swap overlay | U | C | MISSING |
| Fast left/right click (KP_7/KP_8, 10/tick), periodic use (F6, interval 1), fast block placement (count 2) | U | C | MISSING |
| Shulker box display + bundle display + map preview, inventory preview | U | C | MISSING |
| Auto switch elytra, elytra camera, render invisible entities, server data sync (Servux) | U | S for sync | MISSING |
| Placement restriction (diagonal), breaking restriction (line), grid, limit, first/hand, Y mirror, angel block, fake sneak placement, after clicker | U (modes set) | C | MISSING |
| Tool switch/weapon switch + tool-swap rules (silk touch first, shears first, bamboo sword) | U (rules set) | C | MISSING |
| Snap aim (yaw 45, pitch 12.5) + indicator, aim lock | U (settings set) | C | MISSING |
| Disables ON: constant chunk saving (N/A, Horizon storage), portal GUI closing, rain effects, sky darkness | U | C | MISSING (rain: weather option exists) |
| Other disables (~40): armor stands, beacon beam, boss bar/fog, entity/tile rendering/ticking, particles, nausea, scoreboard, status effect HUD, sign GUI, slime slowdown, view bob, offhand, ... | | C | MISSING |
| Chat: timestamp, background colour, persistent text; potion warning; death coordinates; command block fields; fill/clone and structure-block limits; reach overrides; sculk pulse length; map-as-image dump; pets sit/stand | | C | MISSING |
| Hotkeys: config GUI X,C; area selector, selective block rendering, etc. (TweakFork additions) | | C | MISSING |

## 4. ItemScroller

| Feature | U | Horizon |
|---|---|---|
| Scroll over slot: single, stacks, matching, everything, villager; reverse direction; slot-position-aware direction | U | PARTIAL: wheel over a slot moves one item (`game/tweaks.rs`, Mouse Tweaks style); no stacks/matching/everything |
| Drag-move: stacks (SHIFT+mouse1), leave-one, matching (ALT+mouse1), one (CTRL+mouse1); drag-drop (Q+mouse) | U | PARTIAL: right/left drag and shift-drag exist; no matching/leave-one/drop |
| W/S + mouse move up/down (single/stacks/matching/leave one) | U | MISSING |
| Shift-drop, drop-key drop matching (CTRL+SHIFT+Q), shift-place | U | MISSING |
| Crafting: recipe storage (18 recipes), recipe view (A), store (mouse3), craft everything (CTRL+C), mass craft (CTRL+ALT+C, recipe-book protocol), move/throw craft results (CTRL+M, CTRL+T), right-click craft one stack, Carpet CTRL+Q | U | MISSING |
| Villager: trade favorites (global), quick trade (scroll), remember scroll position | U | MISSING |
| Sort inventory (R), shulkers/bundles at end, category order | U | PARTIAL (`inv_sort.rs`: creative-tab order then name; no category methods/inversion) |
| Rate limit, packet limit options | | MISSING (no need on Horizon servers) |

## 5. TweakerMore (~190 options; U = used)

| Group | Options | U |
|---|---|---|
| Container automation | `autoCleanContainer` (O), `autoFillContainer` (P) with list types, ender-chest ignore, threshold; `autoCollectMaterialListItem` (+close GUI); `autoPutBackExistedItem`; `refreshInventory`; `safeAfk`; `autoRespawn`; `autoPickSchematicBlock`; `autoVillagerTradeFavorites` | U: first three |
| InfoView (looked-at block text) | beacon, comparator, hopper, command block, growth speed, structure block, respawn-block explosion, redstone dust update order | U: beacon, comparator, hopper |
| `pistorder` | shows piston push order (simulation, push limit 12) | |
| Litematica helpers | `schematicBlockPlacementRestriction` (+ facing/slab checks, strict), `schematicProPlace`, `lm*` options, `lmOriginOverride000` | U: restriction, check facing, check slab, strict |
| Visual / UI hooks | `fovOverrideEnabled`, F3 tweaks, hover text scale, shulker item content hint, tooltip hints, boss bar scale, scoreboard scale, particle limit, weather/daytime override, fake night vision, window size, sign multiline paste, entity-render distance, preciseItemEntityModel | U: `fovOverrideEnabled` |
| Throttlers and QoL | `fireworkRocketThrottler`, `blockEventThrottler`, `chatMessageLimit`, `commandHistoryLimit`, `tickFreezeAutoReplaceWithUnfreeze`, `multiplayerForcedEnabled`, `spectatorTeleport*` | U: tick-freeze replace, multiplayer forced |
| Mod interop (Replay, Xaero, OptiFine ports, Iris) | `ofSantaHat`, `ofWitchHat`, `shaderGameTimeAsWorldTime`, `replay*`, `xmap*` | |

Horizon: all MISSING. Several are protocol-level (Servux/Carpet) or already vanilla in Horizon (multiplayer, sign editing).

## 6. Continuity 3.0.1 (config: all three toggles on)

| Feature | Horizon |
|---|---|
| Connected textures: ctm, ctm_compact, horizontal, vertical, h+v, v+h, top, random, repeat, fixed, overlay variants, `connect`, `tiles`, `matchBlocks/Tiles`, `faces`, `biomes`, `heights`, `weights`, `symmetry`, `innerSeams`, `layer` | DONE: `horizon-optifine/src/ctm.rs`, `ctm/connect.rs`, `horizon-client-render/src/connected.rs` (+ `fusion.rs` for Fusion) |
| Emissive textures (`_e` suffix, `emissive.properties`) | DONE: `horizon-optifine/src/emissive.rs`, `native_emissive.rs` |
| Custom block layers (`block.properties` `layer.cutout` etc.) | PARTIAL / not found in grep: verify (integration) |
| Config toggles, Mod Menu screen | MISSING (small) |

## 7. Iris, Sodium, Distant Horizons, ModMenu, skins

| Mod | Visible features | Horizon |
|---|---|---|
| Iris | OptiFine-format shader packs (`shaders/`), shadow map, composite/deferred/final, pack options screen, colour space, `enableShaders` (user: false) | PARTIAL: `horizon-shaders` (properties, options, screens, GLSL to naga, post/gbuffers/shadow, textures), `game/shader_packs.rs`, `gfx/pack_draw`, `shader_options.rs`, `shader_pack_list.rs`; compatibility with Complementary Reimagined unverified |
| Sodium | Perf only. Visible: leaves quality, weather quality, vignette, fog occlusion off, block-face culling, entity culling, animate only visible textures | DONE-equivalent: Horizon graphics options (cave/leaf/entity culling, weather, animated textures; `docs/graphics.md`). Nothing to port |
| Lithium | none client side | n/a |
| Distant Horizons (client) | LOD far terrain, detail/quality, real-time updates, server LOD sync/generation | PARTIAL: Horizon's own LOD (LOD distance up to world, BlueMap fill, `horizon:lod` from Horizon servers, `lod_net.rs`, `game/lan_far.rs`). The DH network protocol (tasks 18/19/33/34) was dropped on the server; no DH renderer needed |
| ModMenu | in-game mod list, configs, update badges, game-menu button | PARTIAL: launcher Mods page; in-game list MISSING (integration) |
| tl_skin_cape | skins/capes for offline (TLauncher) accounts via TLauncher service | PARTIAL: `horizon-client-render/src/skins.rs`, `horizon-cosmetics`, `game/skin_models.rs`; remote offline-account skin source not verified |

## 8. MaLiLib (framework used by the five mods above)

Needed by all: JSON config files (`config/<mod>.json`, groups, `{enabled,hotkey:{keys}}`, option lists, colour `#AARRGGBB`, string lists,
`config_version`, unknown-entry preservation), keybinds (`"LEFT_CONTROL,C"`, `BUTTON_n`, `KP_*`, context/activate-on/exclusive/cancel/order-sensitive),
hotkey manager, GUI framework (config screens with search, hotkey editor, colour editor, list widgets, text input, buttons, tooltips),
actionbar messages (`enableActionbarMessages`), in-game message timeout, world-position render utilities (lines, boxes, text in world),
inventory overlay, NBT/block-state/tag utils, DataDump tables, per-world/per-server config directories. Status: MISSING (tasks 39, 40, 68; the rest is integration).
User's malilib.json: action bar messages on, config switcher on.

## 9. Client parts of Carpet, TIS, Servux, ShulkerFix, Lithium

| Mod | Client-side parts | Status |
|---|---|---|
| Carpet 1.4.169 | `carpet.hello` handshake, tab-list header/footer loggers (display only), custom packets for scarpet shapes (not used), creative no-clip fix, fog off, piston/structure-block render fixes | server logic DONE (task 28 + `horizon-server-mods`); client shows tab header/footer if vanilla does; handshake/MiniHUD mob-cap parsing MISSING |
| Carpet TIS Addition 1.69.0 | MSPT metrics to the F3 tick chart (`syncServerMsptMetricsData`), chat length limit unlock, structure block outline distance, debug NBT query without permission, shape text hack | MISSING (small) |
| Servux 0.6.1 | server only (`environment: server`); clients are Litematica/MiniHUD/Tweakeroo | server DONE/in progress (13, 14, 29, 30); client halves MISSING (tasks 79-80) |
| ShulkerFix 1.7.4 | stackable shulker boxes on the client (item stack size sync) | DONE (task 20) |
| Lithium 0.16.3 | none | n/a |

## 10. Reusable verified crates (`horizon-1.21.5-data/chatgpt-answers`)

| Crate | Reused by |
|---|---|
| 22 litematica-format (`.litematic` NBT, bit array, palettes, regions) | schematic load/save on the client: tasks 42, 45, 46, 51, 80 build on its `Schematic`/`Container` |
| 28 carpet-hud-loggers (tab-list footer text model `Seg`, mobcaps, counters) | task 81 (parse mobcaps for MiniHUD), HUD logger display |
| 29 servux-litematics-transfer (packet codec, bulk BE/entity request, file transmit) | task 80 (client side of the same protocol), paste via Servux in tasks 49/50 |
| 30 servux-entity-hud-data (entity data + HUD metadata) | tasks 54, 55, 62, 79: same packet codecs, client side adds cache/rate limit |
| 13 servux-protocol, 14 servux-structures (packet splitter, `servux:structures`, `hud_metadata`) | tasks 61, 62, 79 |
| 27 carpet-player-actions, 20 shulker-fix | server side only; not needed on the client |

## 11. Task plan for ChatGPT (self-contained crates, spec + tests generated from the Java)

Each task: one crate, no deps, `src/lib.rs` up to about 45 KB with tests; oracle from the decompiled class named. Priority P0 = user uses it.

### Batch 1 (39-48): foundation and Litematica core

| Id | Title | Source classes | P |
|---|---|---|---|
| 39 | malilib-config-format: JSON read/write of all config types, groups, hotkey entries, version, unknown-key preserve; tests on the user's real `litematica.json`, `tweakeroo.json`, `minihud.json`, `itemscroller.json` | `config/*`, `JsonUtils`, `ConfigUtils` | P0 |
| 40 | malilib-keybinds: key-name table, parse/format, KeybindSettings (context, activate-on, extra keys, order, exclusive, cancel), multi-key matching, hotkey manager state machine | `hotkeys/KeybindMulti`, `KeybindSettings`, `KeybindManager` | P0 |
| 41 | litematica-blockstate-transform: rotate/mirror tables for all 1.21.5 block properties incl. stairs/chest/rail/door fixes | `PositionUtils`, `SchematicPlacingUtils`, mixins | P0 |
| 42 | litematica-placement-math: SubRegion placement, origin, rotation, mirror, enclosing box, transformed positions, region-to-chunk maps | `SchematicPlacement`, `SubRegionPlacement`, `PositionUtils` | P0 |
| 43 | litematica-area-selection: Box, AreaSelection, corner/expand modes, nudge, grow/shrink, sub-region names, JSON (`area_selections_per_world`) | `selection/*` | P0 |
| 44 | litematica-layer-range: layer modes, bounds checks, nudge, follow player, JSON | `malilib util/LayerRange`, `DataManager` | P0 |
| 45 | litematica-verifier: per-chunk compare, classification (missing/extra/wrong block/wrong state/diff), ignore lists, counts, grouping, results list ordering | `SchematicVerifier`, `ItemUtils` | P0 |
| 46 | litematica-material-list: block to item mapping (doors, beds, slabs, banners, fluids), counts, missing/available, sort, ignore-state, text export, HUD lines | `materials/*` | P0 |
| 47 | placement-protocol: accurate placement protocol v2/v3 encode/decode (hit position x offset, facing, rotation, properties), flexible-placement zones; shared by Litematica easy place and Tweakeroo | `PlacementHandler`, `EasyPlaceProtocol`, `EasyPlaceUtils` | P0 |
| 48 | litematica-easy-place-and-pick-block: which schematic block to place next, reach, first-only, hold, swap interval, hotbar slot choice, shulker search, damageable avoidance | `EasyPlaceUtils`, `WorldUtils`, `InventoryUtils` | P0 |

### Batch 2 (49-58): rest of Litematica, MiniHUD

| Id | Title | Source | P |
|---|---|---|---|
| 49 | litematica-edit-operations: replace/break/place modes (`schematicEdit*`), execute operation, rebuild plans | `SchematicUtils`, `ToolMode` | P0 |
| 50 | litematica-paste-planner: command-based paste/fill/delete batches (`commandFillMaxVolume`, per-chunk boxes, limit per tick, NBT restore, replace behaviours) and Servux paste request | `TaskPasteSchematicPerChunkCommand`, `TaskFillArea`, `TaskDeleteArea` | P1 |
| 51 | schematic-import: vanilla `.nbt` structure, Schematica `.schematic` (legacy ids), Sponge `.schem` into one model (builds on 10 and 22) | `SchematicaSchematic`, `SchematicConversionMaps`, `SchematicDowngradeConverter` | P1 |
| 52 | litematica-overlay-geometry: overlay sides/outlines per block (reduced inner sides), placement boxes, selection boxes, error markers, colours per overlay type | `OverlayRenderer`, `ChunkRendererSchematicVbo` | P0 |
| 53 | litematica-hud-text: block info lines/overlay, tool HUD, status HUD, material list HUD, messages | `render/infohud/*`, `RenderUtils`, lang | P0 |
| 54 | minihud-info-lines-world: FPS, IRL time, world time (+formatted/modulo), coordinates, block/chunk position, facing, rotation, speed (+axis/HV), TPS/MSPT, ping, weather, region file, slime chunk, light, biome, chunk counters, memory | `event/RenderHandler`, `InfoToggle` | P0 |
| 55 | minihud-info-lines-targets: looking-at block/entity lines, comparator output, bee/honey, furnace XP, effects, player XP, zombie conversion, horse stats, panda gene, dolphin treasure, entity variant | `info/*`, `InfoLineEntityVariant` | P0 |
| 56 | minihud-format-and-layout: Java `Formatter` subset (`%d`, `%.1f`), `SimpleDateFormat` subset, duration/MC-time formats, line ordering, alignment, scaling, status-effect shift | `RenderHandler`, `MiscUtils` | P0 |
| 57 | minihud-light-level: spawnable/dark/dim/safe thresholds, marker and number placement, colours, range scan over a block-access trait | `OverlayRendererLightLevel`, `LightLevelMarkerMode` | P0 |
| 58 | minihud-shapes: box, circle, sphere, blocky sphere/line, spawn spheres, shape JSON, editor commands | `renderer/shapes/*`, `SphereUtils` | P0 |

### Batch 3 (59-68): MiniHUD overlays, Tweakeroo

| Id | Title | Source | P |
|---|---|---|---|
| 59 | minihud-chunk-overlays: region file, slime chunks (Java Random seed formula), spawn chunks real/player, random-tick areas, spawnable column heights, block grid | `OverlayRenderer*`, `DataStorage` | P1 |
| 60 | minihud-range-overlays: beacon range levels, conduit range, biome borders | `OverlayRendererBeaconRange`, `ConduitRange`, `BiomeBorders` | P2 |
| 61 | minihud-structures-client: `servux:structures` decode to bounding boxes, type colours, main toggle (reuses 13/14) | `StructureStorage`, `OverlayRendererStructures` | P0 |
| 62 | minihud-debug-data: Servux/vanilla debug payloads to renderable markers (bees, goals, paths, village, neighbours, game events) (reuses 30) | `DebugDataManager` | P2 |
| 63 | tweakeroo-flexible-placement: rotation/offset zones, overlay geometry, remember-from-click, `clientPlacementRotation`, Y mirror, fake sneak placement (uses 47) | `PlacementTweaks`, `RenderUtils`, `PlacementHandler` | P0 |
| 64 | tweakeroo-fast-click-and-periodic: fast left/right click, fast block placement, hold/periodic use and attack, after clicker, placement limit, hotbar slot cycle/randomizer, slot-sync workaround, pre-restock flow | `PlacementTweaks`, `MiscTweaks`, `ClientPlayerEntity` mixins | P0 |
| 65 | tweakeroo-restrictions: placement/breaking restriction modes (plane, layer, face, column, line, diagonal), grid, first/hand, angel block, block type and entity type lists | `PlacementTweaks`, `Callbacks` | P0 |
| 66 | tweakeroo-hand-restock-tool-swap: hand restock, almost-broken swap, repair mode, tool/weapon switch rules (silk touch, shears, bamboo, enchant compare), elytra swap, unstacking protection | `InventoryUtils`, `Configs` | P0 |
| 67 | tweakeroo-camera-and-movement: free camera, fly presets/increments/deceleration, zoom FOV/scroll/sensitivity, snap aim, aim lock, elytra camera, gamma, hotbar scroll/swap rows | `CameraUtils`, `MiscUtils`, `RenderTweaks`, `InputHandler` | P0 |
| 68 | inventory-overlay-layout: shulker/bundle/ender/villager/map preview geometry, dye background colours, row width, shift gating; shared by Tweakeroo, MiniHUD, TweakerMore | `InventoryOverlay`, `InventoryOverlayHandler` | P0 |

### Batch 4 (69-78): ItemScroller and TweakerMore

| Id | Title | Source | P |
|---|---|---|---|
| 69 | itemscroller-move-and-drop: scroll single/stack/matching/everything, W/S moves, leave-one, drop matching, shift-drop/place, slot-aware direction; output = slot click plan over an abstract menu | `InventoryUtils`, `MouseScrollCallback` | P0 |
| 70 | itemscroller-drag: drag-move/drag-drop modes and the visited-slot state machine | `InputHandler`, `InventoryUtils` | P0 |
| 71 | itemscroller-recipes: RecipePattern/Storage (18 recipes), match, save file format, recipe view | `recipes/*` | P0 |
| 72 | itemscroller-mass-craft: craft everything, mass craft (swaps-only, recipe-book, hold), move/throw results, right-click one stack, Carpet CTRL+Q | `InventoryUtils` | P0 |
| 73 | itemscroller-villager: favorites (global/per-villager), quick trade, scroll position memory | `villager/*`, `MixinMerchantScreen` | P0 |
| 74 | itemscroller-sort: sort methods/categories/inversion, shulker and bundle placement; reconcile with `inv_sort.rs` | `InventorySorter` | P1 |
| 75 | tweakermore-container-automation: autoClean/autoFill rules, thresholds, lists, ender ignore, auto collect/put back, safeAfk, throttlers | `impl/features/*` | P0 |
| 76 | tweakermore-info-view: beacon, comparator, hopper, command block, structure block, growth speed, respawn-block explosion text and strategies | `impl/features/infoView/*` | P0 |
| 77 | tweakermore-pistorder: piston push-order simulation, push limit, redstone dust update order | `impl/features/pistorder/*` | P2 |
| 78 | tweakermore-misc-table: option table with defaults (all ~190), fovOverride, schematicBlockPlacementRestriction, tick-freeze replace, small decision functions | `config/TweakerMoreConfigs` | P1 |

### Batch 5 (79-83): Servux/Carpet client halves, validation

| Id | Title | Source | P |
|---|---|---|---|
| 79 | servux-client-entity-data: request queue, rate limit, cache refresh/timeout, NBT fallback (reuses 30) | `EntitiesDataStorage`, `ServerDataSyncer`, `EntitiesDataManager` | P0 |
| 80 | servux-client-litematics: send schematic (transmit file, splitter), bulk BE/entity requests, paste request (reuses 29) | `LitematicaSchematic.sendTransmitFile`, `ServuxLitematicaHandler` | P0 |
| 81 | carpet-client: `carpet.hello`, tab-list mobcap/TPS parsing for MiniHUD (reuses 28), TIS MSPT sync | `carpet/...`, TIS client mixins | P1 |
| 82 | continuity-oracle: test vectors from Continuity's `CompactCtmQuadProcessor` and overlay processor to verify `horizon-optifine` | `client/processor/*` | P2 |
| 83 | litematica-datafixer-lite: schematic data version upgrade for block states/BEs (`datafixerMode`), 1.12 to 1.21.5 flattening table | `SchematicConversionMaps`, `Fixers` | P2 |

Split rule if a task exceeds 45 KB: 54 into (time/system, position/rotation), 69 into (scroll, key moves), 45 into (compare, results grouping).

## 12. Integration work for Sonnet agents (not ChatGPT)

| # | Piece | Depends on |
|---|---|---|
| I1 | Mod config + hotkey framework in the client: load/save the `config/*.json` set, in-game hotkey dispatch for the Horizon input layer (desktop and iPad touch) | 39, 40 |
| I2 | MaLiLib-style GUI: config screens (tabs, search, hotkey/colour editors), main menu M, opened from a new in-game "Mods" screen (ModMenu equivalent) | I1 |
| I3 | World-space render passes: ghost schematic chunks (separate schematic world + mesher), overlays/outlines/markers, shapes, light level numbers, structures, selection boxes | 41, 42, 52, 57, 58 |
| I4 | Schematic world layer: `.litematic` loading, placement manager, layer clipping, verifier running per chunk, rebuild when world changes | 22, 42-46 |
| I5 | HUD: MiniHUD info lines (top-left), Litematica HUDs, inventory/shulker/bundle/map previews, action bar messages | 53-56, 68 |
| I6 | Input behaviours: easy place, fast click, periodic use, restrictions, hand restock, tool swap, free camera, fly speed, zoom (reuse the native Zoom mod), snap aim, hotbar scroll | 47, 48, 63-67 |
| I7 | ItemScroller screens hooks: wheel/drag/key handlers on container screens, recipe view overlay, villager screen buttons; fold `game/tweaks.rs` into it | 69-74 |
| I8 | Servux client: connect `servux:*` channels (structures, hud_metadata, entity data, litematics) via `native_client_packet`/custom payload; Servux status HUD line | 61, 62, 79, 80 |
| I9 | Disable toggles and visual hooks (rain, sky darkness, portal GUI, particles, fog) mapped to Horizon graphics options | I1 |
| I10 | Verify Complementary Reimagined on the Iris loader; Continuity block layers; offline skins/capes for TL accounts | n/a |

Order by usage: I1, I3 (Litematica rendering), I4, I5 (MiniHUD lines), I8 (Servux, needed for paste/structures/TPS), I6, I7, I2, I9, I10.


### Integration progress (2026-11-16)
- Step 1 in progress: MaLiLib JSON runtime loads all six client mod config files from the shared game `config/` directory, including TweakerMore. It parses the real category layout, preserves unknown JSON fields, and has typed access for an initial subset plus boolean updates that preserve nested hotkey objects and save on exit. Loaded MaLiLib key names map to GLFW codes for future feature dispatch. Most setting schemas and config-driven callback registration remain.
- Step 2 first slice complete: the pause menu opens a Mods list for all six client mods; selecting one shows its currently registered boolean settings and toggles them through the config runtime. Keyboard/controller navigation, scrolling, and existing touch controls are wired. Tabs, search, hotkey/colour editors, and the main-menu shortcut remain.
- Validation: the new `horizon-client-input` tests pass (6/6) and strict input-crate Clippy passes. Focused client MaLiLib tests pass (13/13); the 1.21.5 lightning-rod, breeding-radius, and golem-border regressions pass (1/1 each). Client and client-library Clippy pass with existing vanilla style warnings and temporarily unused framework APIs.
- Vanilla issue review: upstream issue [#14371](https://github.com/horizon-rust/horizon/issues/14371) matched a farm-visible 1.21.5 parity bug and is fixed locally with an experiment-off regression test. Issue [#14358](https://github.com/horizon-rust/horizon/issues/14358) identified an 8-block breeding radius gap; code and a boundary regression are added; `cargo test -p horizon-client-lib --lib breeding_partner_must_be_within_the_eight_block_radius` passes (1/1). Upstream issue [#10349](https://github.com/horizon-rust/horizon/issues/10349) did not reveal a standard-farm failure: the ordinary 1.21.5 thresholds and spawn search match. Its review exposed a separate world-border check gap; the fix now rejects out-of-border candidates before searching and passes the golem_spawn_skips_candidates_outside_the_world_border test (1/1). The upstream report was closed after non-reproduction on a newer version.
- MiniHUD task 59b slime-chunk core now matches the standalone 1.21.5 Java-oracle harness (4/4 test groups; strict Clippy passes). It is not yet connected to Horizon's live world renderer.
- The Mods screen is now a visible first UI integration (focused tests 2/2; formatting passes). World overlays, schematic rendering/placement, HUD content, and mod input behaviors are still outstanding; all mod behavior must remain opt-in so vanilla is unchanged when mods are disabled.
