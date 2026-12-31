# Java/Fabric mod host

Small **standalone Fabric client mods** (MaLiLib, MiniHUD, Litematica, Tweakeroo, ItemScroller, TweakerMore) can run
inside Horizon as real Java code: an embedded JVM (JDK 21 invocation API), real Fabric Loader and real Mixin over a
generated *facade* game whose classes carry vanilla's intermediary names and are backed by Horizon hooks. It is
opt-in per game folder and completely inert when unused.

This is separate from content mods (`.hmod` data) and native mods (`.hnmod`/trait mods) — see [mods.md](mods.md).

## Requirements

- **JDK 21 or newer** (runtime and build). Found via `HORIZON_JAVA_HOME`, `JAVA_HOME`, `java`/`javac` on `PATH`,
  `/usr/lib/jvm`, `/Library/Java/JavaVirtualMachines`, or the usual Windows install folders.
- The player's **Minecraft 1.21.5 client jar, Mojang mappings (`client.txt`) and Maven-layout libraries**. By default
  `java-host/build.sh` uses the checkout's `.local/minecraft/1.21.5/` prepared files, then `HORIZON_DATA/jars` and
  `~/.minecraft` (or `%APPDATA%/.minecraft`). Override with `MC_CLIENT_JAR`, `MOJMAP` and `MC_LIBRARIES`.
- Missing Fabric/Maven build jars (Fabric Loader 0.17.2, sponge-mixin 0.16.3+mixin.0.8.7, intermediary 1.21.5,
  ASM 9.8/9.6, tiny-remapper 0.10.0, mapping-io 0.5.1) are downloaded once into
  `${XDG_CACHE_HOME:-~/.cache}/horizon-java-host/m2` (override `HORIZON_JAVA_HOST_CACHE`). Set
  `HORIZON_JAVA_HOST_OFFLINE=1` to forbid downloads. The build runs with `bash` (Linux, macOS, Windows Git Bash).

## Install and run

1. Put the Fabric mod jars for 1.21.5 into `<game folder>/javamods/` (Horizon supplies Fabric Loader and Mixin; do
   not put Loader itself in `javamods/`). For example:
   - MaLiLib `0.24.2` (bundles the Fabric API base/networking/resource-loader modules it needs)
   - MiniHUD `0.35.2`
   - Litematica `0.22.1`
   - Tweakeroo `0.24.2`
   - ItemScroller `0.27.2`
   - TweakerMore `3.26.4` (with its conditional-mixin/fabric-command-api modules)

   No full `fabric-api` jar is needed for these six in the verified run (MaLiLib bundles the base modules,
   TweakerMore carries its conditional-mixin/fabric-command-api modules); other mods only need it if they
   require modules MaLiLib does not bundle.
2. Start Horizon with that game folder (`--game-dir DIR`). On the first frame with `javamods/` present, Horizon looks
   for `javahost/` inside the game folder and **builds it automatically** if missing or older than the jars (or than
   `java-host/build.sh`), then boots the JVM on its own thread (~1.3 s) while the game runs.
   To build by hand instead:
   ```sh
   java-host/build.sh <gameDir>
   ```
   This writes `<gameDir>/javahost/{provider.jar,facade.jar,classpath.txt,items.tsv}` (generated from your own
   Minecraft/mod files; never commit it). Rebuild after adding or changing a jar; auto-build detects it by mtime.
3. Environment knobs:
   - `HORIZON_JAVA_HOST_NO_BUILD=1` — require a manual build; show the command instead of building.
   - `HORIZON_JAVA_HOST_BUILD=/path/to/build.sh` — build script to use.
   - `HORIZON_JAVA_LIB_DIRS` — extra library roots, separated by the platform classpath separator.
   - `HORIZON_JAVA_HOST_OPTS` — extra JVM options (e.g. `-Dhorizon.printMiss=true` to log facade misses as they
     happen instead of only in the final report; the smoke example prints `missReport()` too).
   - `HORIZON_JAVA_HOST_CACHE`, `HORIZON_JAVA_HOST_OFFLINE` — see above.

Without the mods, no JVM or host code runs. The host also stops cleanly for the rest of the session if a JNI hook
fails; mod exceptions inside a hook are caught and logged once on the Java side.

## Trying it without starting the game

```sh
cargo run -p horizon-java-host --example java_host_smoke -- <gameDir>
HORIZON_SMOKE_OPEN_GUI=1 cargo run -p horizon-java-host --example java_host_smoke -- <gameDir>
```

The smoke example discovers/builds the host, boots Fabric, joins a world, feeds a 5×5 chunk (snapshot v5) world
snapshot and ticks 400 times with a snapshot, renders HUD frames, opens the inventory, scrolls, and prints
draw ops, outbox ops, timings, JVM stats and the facade miss report. After the tick loop it calls
`Host::render_world` (`Bridge.renderWorld`) once with the window size and depth-far and prints the decoded world
draw ops (`wire::world_draw_ops`,
including any `WorldDrawOp::Text`; in the tested run this is MaLiLib's debug-line mesh: 1 `WORLD_MESH` op,
24 vertices, 649 bytes). It also prints the `render view`, `draw ops`, `durability/cooldown`, `components/nbt`,
`block render` and `recipe/villager` probes and opens the merchant/crafting screens through `Bridge.openScreen`
kinds 2/3. It then
probes the facade's
`Level.getBlockState`/`getFluidState`/`getHeight`/`getMinY`/`getMaxY` at known stone, water, oak log and air
positions and asserts the block ids, properties, fluid state and height values, probes the entity
snapshot (`getAllEntities`, `getEntitiesOfClass`, `getEntities(except, box)`, `players()`, id/UUID lookups,
spectator exclusion and `EntityType.PIG` dimensions) for a player, pig, zombie and second player, probes the
block-entity snapshot (`getBlockEntity`, type/state, sign front/back text/colours/glow/waxed and container
slots/items for a chest and a sign) and probes light/biome queries (`getBrightness` sky/block, `getRawBrightness`,
`getMaxLocalRawBrightness`, `canSeeSky`, `getSkyDarken`, `getBiome`, the biome registry) at known day/night
positions and outside/unloaded chunks.
With `HORIZON_SMOKE_OPEN_GUI=1` it presses MaLiLib's default `A + C` open-config hotkey and also renders the
config screen (217 draw ops in the 2026-12-25 Linux 6-mod run, including 68 textured-mesh, 44 sprite, 32 mesh,
69 text and 4 fill ops; the earlier 2026-12-24 run was 149 draw ops; this also passes with all six mods in
`javamods/`).

## What works today (Java verified on Linux, 2026-12-23, 2026-12-24 and 2026-12-25; Rust slices verified 2026-12-24 and 2026-12-25)

Tested with real jars: **MaLiLib 0.24.2 + MiniHUD 0.35.2 + Litematica 0.22.1 + Tweakeroo 0.24.2 +
ItemScroller 0.27.2 + TweakerMore 3.26.4** on Fabric Loader 0.17.2 / Mixin 0.8.7.

**6-mod verification (2026-12-23):** all six standalone mods boot together in one host JVM through the facade
(including MaLiLib's jar-in-jar Fabric API modules and TweakerMore's conditional-mixin/fabric-command-api
modules; 13 mixin configs relaxed to `required=false`, `defaultRequire=0`). Facade boot takes 2.185 s after JVM
start; the `java_host_smoke` example (also with `HORIZON_SMOKE_OPEN_GUI=1`) exits 0 in 2.211 s, runs 400 ticks
(tick median 50.9 µs, p99 582.8 µs; frame median 137.0 µs, p99 2248.2 µs), opens the inventory and scrolls
(4 `ContainerClick` outbox ops), and passes all built-in probes (blocks/fluids/heights, entities, block
entities, light/biomes). The smoke also calls `Host::render_world` (`Bridge.renderWorld`) once after the tick
loop and decodes the result with `wire::world_draw_ops`: 649 bytes, 1 `WORLD_MESH` op (topology `Lines`, line
width 2, 24 vertices = 12 segments) from pipeline `malilib:pipeline/debug_lines/masa_simple/no_depth/no_cull`,
with no new facade misses from the world render path. After the 6-mod run the smoke miss report had four
single-call stubs: `Block.getFriction()F`, `ClientboundLoginPacket.simulationDistance()I`,
`CommandBuildContext.simple(...)`, `DimensionSpecialEffects.forType(DimensionType)`; after the schematic-world
facade and Tweakeroo/TweakerMore hook slices it was three single-call stubs (`Block.getFriction()F`,
`ClientboundLoginPacket.simulationDistance()I` and `CommandBuildContext.simple(...)`, with
`DimensionSpecialEffects.forType` implemented); after the facade cleanup slice below the miss report is now
empty.

- Fabric Loader discovers the jars from `javamods/`, resolves dependencies (including MaLiLib's jar-in-jar Fabric
  API modules), runs mod initializers and Mixin configs. Missing mixin targets are downgraded to warnings
  (`required=false`, `defaultRequire=0`) so a partial facade does not stop startup.
- All six mods initialize; MiniHUD's default HUD lines render through Horizon's font/quads (time, coordinates,
  facing, background).
- MaLiLib's config GUI opens with `A + C`, renders its title, search/docs tabs, config rows, booleans, sliders and
  text fields (draw ops from `GuiGraphics`, MaLiLib's `RenderUtils` mesh path, and the facade `EditBox`/`AbstractWidget`).
- Litematica initializes, boots its hooks/overlays and coexists with MiniHUD in the HUD; its config loading resolves
  items (`minecraft:stick` tool item) through the facade `BuiltInRegistries`.
- Tweakeroo, ItemScroller and TweakerMore initialize and tick alongside MaLiLib/MiniHUD/Litematica in the 6-mod
  smoke. Tweakeroo/ItemScroller log a first-run "Failed to load config file" (their own missing-file branch) and
  Tweakeroo logs harmless warnings resolving some default item/entity names against facade registries;
  feature-level wiring for these three is still to be verified beyond initialization/ticks/HUD-smoke.
- Facade additions for Tweakeroo/ItemScroller/TweakerMore boot coverage (all in `java-host/facade`, verified by
  the 6-mod smoke): `Options` provides non-null `OptionInstance` values/fields the mods read (gamma 0.5, fov 70,
  sensitivity 0.5, cameraType FIRST_PERSON, languageCode `"en_us"`, resourcePacks list, `LOGGER`, `getCameraType`,
  `getBackgroundColor`) — fixes Tweakeroo gamma callback init; explicit-require mixin targets now exist in the
  facade: `Minecraft.clearResourcePacksOnError(Throwable, Component, GameLoadCookie)` (two `List.clear()` calls,
  TweakerMore resource-pack reset toggle) plus nested `Minecraft.GameLoadCookie`,
  `KeyboardHandler.copyCreateBlockCommand`/`copyCreateEntityCommand` (`String.format` calls for TweakerMore F3+I
  coordinate tweaks) and clipboard methods, `PistonStructureResolver.addBlockLine` (three literal 12 push-limit
  checks for TweakerMore's `pistorder`/push-limit mixin) and its constructor/getters; `GuiSpriteManager` now
  extends `TextureAtlasHolder` (fixes a `VerifyError` from the facade stub superclass); `DebugScreenOverlay` has
  a non-null `tickTimeLogger` (`LocalSampleLogger(240)`) so TweakerMore's `DebugHudMixin` constructor callback
  does not NPE.
- Config files load from and save to `<gameDir>/config` (via `Minecraft.gameDirectory` and Fabric Loader's paths).
- Input is forwarded to the facade `KeyboardHandler`/`MouseHandler`; MaLiLib's own keybind mixin consumes hotkeys
  and mod-opened facade screens (config GUI) receive render/input while playing.
- `Bridge.setItems` preloads Horizon's item registry into the JVM before mod initializers run (`items.tsv`) and fills
  the facade `BuiltInRegistries.ITEM` and `Items.*` constants; `Blocks.*` have placeholder block instances.
- **World snapshot (blocks, fluids, light, biomes, entities and block entities, format v5; the 2026-12-25 slice below grew the region to 5×5 chunks and the buffer to 16 MiB)**: Horizon sends a compact
  snapshot of the player's local 5×5 chunk region (80×80 blocks, at least 32 blocks each way, full dimension build height): one palette
  of block ids with their properties, fluid id/amount/source/falling, flags/light and outline boxes; 16³
  section grids (uniform / RLE / raw palette indices); packed sky/block light per block (`sky << 4 | block`,
  compact uniform / RLE / raw per section; unloaded chunks and missing sections are zero); a biome id palette
  (index 0 is the empty placeholder) and per-section 4×4×4 quart biome grids matching vanilla's
  `ChunkAccess.getNoiseBiome` granularity; `WORLD_SURFACE` and `MOTION_BLOCKING` heightmaps; the dimension's
  min Y, height, logical height, sky/ceiling flags and ambient light; an entity-type palette (all
  `entity-types.json` facts: width/height/eye height, `MobCategory`, fire immunity) and the entities within
  64 blocks of the player (players including self and other/spectator players, living mobs, and items,
  experience orbs, boats, minecarts, projectiles, tridents, rockets, primed TNT, paintings, item frames,
  armor stands, end crystals and interactions; plus any other tracked server entity). Each entity carries its
  network id, type id, position, absolute bounding box, instance width/height/eye height, yaw/pitch/body
  yaw/head yaw, health/max health, UUID, name and state flags (player/living/self/spectator/creative/
  alive/invisible/on-ground/crouching/sprinting/glowing/baby). The list replaces the previous one on every
  snapshot, so removals and spawns appear together. A block-entity type palette (registry ids) and the loaded
  chunks' block entities in the same 5×5 chunk region follow: each record is `(x, y, z, type index,
  payload length, payload)`, the payload starting with `[kind, version]` (version 1) and carrying compact
  kind-specific fields: signs and hanging signs (front/back four lines, dye colour, glowing, waxed), containers
  (chest/trapped chest/barrel/hopper/dispenser/dropper/shulker box, furnace/blast furnace/smoker, brewing stand,
  jukebox, crafter, campfire, chiseled bookshelf, shelf: slot size plus occupied slots as slot index, item
  registry id, count and components hash), banners (base colour, pattern layers, custom name), spawners (next
  entity id), command blocks (command, automatic, powered), beehives (occupant count) and lecterns (book, page);
  other known block entities carry an empty payload. The snapshot is refreshed immediately on
  join/dimension change or when the player's chunk changes, at most every 4 ticks (0.2 s) after a
  block/chunk/entity revision or block-entity state signature change, and every 100 ticks (5 s) as a safety net.
  `Level.getBlockState`/`getFluidState`/`getHeight`/`getMinY`/`getHeight`/`getMaxY`/`hasChunkAt` answer from
  it; `Level.getBlockEntity(BlockPos)` (and the `BlockPos, BlockEntityType` overload),
  `blockEntityCount()` and `getBlockEntityTypes()` answer from the block-entity snapshot, returning canonical
  facade objects (`BlockEntity` with `getBlockPos`/`getType`/`getBlockState`/`getLevel`, `SignBlockEntity`/
  `HangingSignBlockEntity` with `getFrontText`/`getBackText` → `SignText` with `getMessages(boolean)`/
  `getColor`/`hasGlowingText`, `Container`/`BaseContainerBlockEntity`/`RandomizableContainerBlockEntity`
  subclasses with `getContainerSize`/`getItem`/`getItems`/`isEmpty`, plus `BannerBlockEntity`,
  `SpawnerBlockEntity`, `CommandBlockEntity`, `BeehiveBlockEntity`, `LecternBlockEntity`, `JukeboxBlockEntity`,
  `SkullBlockEntity`, `BeaconBlockEntity`, and a generic `WorldBlockEntity` for the rest). `BlockEntityType`
  carries registry ids and `BlockEntityType.*` constants filled by `HorizonBlockEntities` into
  `BuiltInRegistries.BLOCK_ENTITY_TYPE`; container stacks are built as facade `ItemStack`s by `HorizonItems`.
  `Level.getEntities(except, area[, filter])`, `getEntitiesOfClass`, `getEntities(EntityTypeTest, ...)`,
  `players()`, `getAllEntities()`, `getEntity(id/UUID)`, `getNearestPlayer`, `hasNearbyAlivePlayer` and
  `getPlayerByUUID` answer from the entity list, with vanilla class/box/predicate filtering and
  `NO_SPECTATORS` defaults. Entities are canonical facade objects (`LocalPlayer` for self, `RemotePlayer` for
  other players, a generic living entity for mobs, and a generic `Entity` for non-living entities), with
  `EntityType` placeholders filled from the type palette and `BuiltInRegistries.ENTITY_TYPE`. `BlockState`
  carries real air/solid/occlusion/light/outline/fluid/property values; `Blocks.*`, `Fluids.*`,
  `BuiltInRegistries.BLOCK`/`FLUID`, `Block.BLOCK_STATE_REGISTRY` and the `BlockStateProperties.*` constants
  the mods reference are populated (`FacadeGen` emits an intermediary→Mojang field-name table for
  `HorizonBlocks`/`HorizonEntities`). `Level.getBrightness(LightLayer, BlockPos)` (sky/block 0..15),
  `getRawBrightness(pos, skyDarken)` (`max(block, sky - skyDarken)`), `getMaxLocalRawBrightness(pos[, skyDarken])`
  and `canSeeSky(pos)` answer from the light data; `Level.getSkyDarken()` is derived from the snapshot's
  `dayTime` with vanilla's clear-weather formula (0 at noon, 11 at midnight; dimensions without skylight
  return 0, rain/thunder are not carried). `Level.getBiome(BlockPos)`, `getNoiseBiome`,
  `getBiomeManager()` and `Level.registryAccess().lookupOrThrow(Registries.BIOME)` answer with stable keyed
  `Holder<Biome>`/`Biome` facade objects from the biome palette; out-of-region and unloaded positions return
  zero light and an unkeyed empty biome placeholder (air-like). The buffer is the 16 MiB `Bridge.WORLD`
  direct buffer; the Java side publishes each parsed snapshot through a volatile immutable object, so hook
  and mod-thread reads are safe.

**Schematic-world data facade (verified 2026-12-23):** hand-written `LevelHeightAccessor`; section-backed
`ChunkAccess`; `LevelChunk` (`setBlockState` updates sections and creates/removes block entities through
`EntityBlock.newBlockEntity` when the state `hasBlockEntity()`, reading `Level.isClientSide` so Litematica's
`MixinWorldChunk` `@Redirect` applies; nested `EntityCreationType` with `CHECK`); `ChunkSource` with vanilla's
default helpers (`getChunk`/`getChunkNow`/`getChunkForLighting`/`hasChunk`, ...); lighting (`LightEventListener`,
`LayerLightEventListener`, `LayerLightSectionStorage.SectionType`, `LevelLightEngine` with `EMPTY`, mapped
block/sky engines, cached non-null per-layer listeners, `getRawBrightness` and the `LIGHT_ONLY` debug type);
`DimensionSpecialEffects` + `SkyType` + Overworld/Nether/End effects (`forType(DimensionType)`: ceiling →
Nether, no skylight → End, else Overworld); and `EntityBlock` (implemented by `Block`, `newBlockEntity` returns
null). `Level` is now a generic `LevelHeightAccessor` with default chunk/block/fluid/height/light/biome/entity/
block-entity methods driven by `getChunkSource()`/`getChunk()`; `ClientLevel` owns the `HorizonWorld` snapshot
overrides (blocks/fluids/height/light/biome/entities/block entities unchanged), tolerates null data/type in its
10-arg constructor, has nested `ClientLevelData` implementing `WritableLevelData`/`LevelData` (both `()` and
`(Difficulty, boolean, boolean)` constructors, `getHorizonHeight`/`getClearColorScale`) and a `ClientChunkCache`
(`ChunkSource`) whose `LevelLightEngine` answers snapshot light via `HorizonWorld`. Registry fallbacks answer
`Registries.DIMENSION_TYPE` with keyed `Holder.Reference<DimensionType>` and fall back to stable `HorizonBiomes`
holders for biome lookups; `Biomes.PLAINS`/`NETHER_WASTES`/`THE_END` and
`BuiltinDimensionTypes.OVERWORLD`/`NETHER`/`END` key constants exist. The facade build is clean (only pre-existing
hand-written warnings plus the intentionally copied enum classes `LevelChunk$EntityCreationType` and
`LayerLightSectionStorage$SectionType`); the 6-mod smoke (rc=0) with all world/entity/block-entity/light-biome
probes is unchanged; a standalone Java test constructed real Litematica `WorldSchematic` +
`ChunkManagerSchematic` and exercised `ChunkSchematic` block set/get, sections, block entities, height/fluid/biome
queries, `FakeLightingProvider`, `DataLayer`, `WorldUtils` biome fallbacks, `DIMENSION_TYPE` lookup,
`ClientLevel`/`ClientChunkCache` snapshot light engine and `LevelLightEngine.EMPTY` — all passed. Caveats: facade
`ChunkStatus.FULL` is a null stub field, so `LevelChunk.getPersistedStatus()` returns null; `WorldSchematic`
delegates some `ClientLevel` stubs (`getScoreboard`/`recipeAccess`) as before; schematic loading is still
pending and ghost-block rendering has not been verified end to end (world-space block/indexed/text draws and a
first-pass block-model facade landed in the rendering slice below).

**Tweakeroo / TweakerMore client game-loop activation hooks (verified 2026-12-23):** `Minecraft.tick()` now
delegates to a new `runTick(boolean render)` (Tweakeroo's `@Inject` at `runTick` `RETURN` fires); `runTick` calls
a new vanilla-shaped `handleKeybinds()` (`keyAttack`/`keyUse` consume-click → `startAttack`/`startUseItem`) and
`GameRenderer.render(deltaTracker, hasScreen)`, plus level-renderer/GUI ticks. New fields `rightClickDelay`/
`missTime` (vanilla shadow names), `startAttack()` (`MultiPlayerGameMode.attack`/`startDestroyBlock`,
`LocalPlayer.swing` call sites), `startUseItem()` (`ItemStack.getCount`, `useItemOn`/`interact`/`useItem`/`swing`,
`ItemInHandRenderer.itemUsed` call sites) and `allowsMultiplayer()` returning true. `KeyMapping` has static `MAP`
plus `set(InputConstants.Key, boolean)`, `click(InputConstants.Key)` and `get(String)`; `GameRenderer` has
`render(DeltaTracker, boolean)` (stores Horizon's tick delta), `getFov(Camera, float, boolean)` (70.0F constant,
`Minecraft.options` field read) and `getFov(Camera, float)` returning `fovModifier`, and `tick()` passes
`mc.level` to `Camera.setup`; `Camera.getFluidInCamera()` returns a non-null `FogType` (`NONE`/`WATER`/`LAVA`);
`ClientCommonPacketListenerImpl.shouldHandleMessage(Packet)` returns true; `MultiPlayerGameMode` got minimal safe
defaults for `attack`/`startDestroyBlock`/`hasMissTime`/`useItemOn`/`useItem`/`interact`/`interactAt` (existing
inventory click path untouched). `LevelRenderer.renderLevel` now adds profiler `popPush("terrain_setup")`/
`popPush("compile_sections")` around setup and a balanced `Matrix4fStack` `pushMatrix`/`popMatrix`
(`RenderSystem.getModelViewStack()`, `try`/`finally`) around the main render section, activating TweakerMore's
`WorldRendererMixin` world-render-post hook. Mixin audit (`-Dmixin.debug.export=true` + `MixinAudit`) shows
applied injections: Tweakeroo `MixinMinecraftClient` `runTick` RETURN, `startAttack` HEAD + INVOKE
`attack`/`startDestroyBlock`/`swing`, `startUseItem` HEAD + Redirect `useItemOn`, `handleKeybinds` HEAD;
Litematica `MixinMinecraftClient` `startUseItem` INVOKE `ItemStack.getCount` + `tick` HEAD; MaLiLib
`Minecraft.tick` RETURN; TweakerMore `WorldRendererMixin` `popMatrix` `@Local Matrix4fStack`,
`GameRendererMixin` `render` HEAD+TAIL, `fovOverride` `GameRendererMixin` `getFov` FIELD `Minecraft.options`,
`multiplayerForcedEnabled` `allowsMultiplayer` HEAD; Tweakeroo `MixinGameRenderer` `getFov`
HEAD/CONSTANT 70.0/boolean, `renderLevel` HEAD/RETURN, `renderItemInHand` HEAD; Tweakeroo `MixinWorldRenderer`
`popPush` ×2 + `addWeatherPass` HEAD; Tweakeroo `MixinCamera` `getFluidInCamera` HEAD; Tweakeroo/Litematica
network `handleCustomPayload` HEAD. Verification: facade build rc=0; normal smoke rc=0 (boot ~2.6 s, world render
649 bytes, 1 op with the same MaLiLib debug lines, all probes unchanged); `HORIZON_SMOKE_OPEN_GUI=1` rc=0 (`A + C`
keys processed, 149 draw ops). Remaining gaps: `GameRenderer.renderLevel(DeltaTracker)`, `pick(float)`,
`pick(Entity, double, double, float)`, `bobView(PoseStack, float)`; `LevelRenderer.setupRender`
`prevCamX`/`ViewArea.repositionCamera`/`Camera.getEntity` call sites and `collectVisibleEntities`;
`Minecraft.pickBlock()` and `clearClientLevel` `Gui.onDisconnected`; `MultiPlayerGameMode` `useItem`/
`startDestroyBlock` INVOKE call sites (`ensureHasSentCarriedItem`/`getBlockState`) so some Tweakeroo placement
mixins stay inert; `ItemInHandRenderer.itemUsed` is still a stub. (These gaps were closed by the render/pick
slice below; the remaining gaps are listed there.)

**World-space rendering follow-ups (verified 2026-12-23):** hand-written
`com/mojang/blaze3d/systems/RenderPass.java` (interface plus nested `Draw` record with accessors and
`UniformUploader`); `RenderSystem.AutoStorageIndexBuffer` matches vanilla's SHORT/INT growth and sequential
generators; the GPU `RecPass` was rewritten for explicit and sequential SHORT/INT index decode,
`draw`/`drawIndexed`/`drawMultipleIndexed` with per-draw vertex/index buffers and per-draw uniform uploader
(including `ModelOffset`), quad/triangle/strip/fan/line expansion, POSITION/COLOR/UV0
(FLOAT/SHORT/USHORT/BYTE/UBYTE) decode, shader colour + model-view + global/per-draw model offset, and an
indexed-aware HUD DrawList path. `WorldDrawList` now has three ops: op 1 `WORLD_MESH` (untextured), op 2
`WORLD_MESH_UV` (`uv_space` 0/1/2 plus UTF-8 texture id; 1 = global atlas UVs, 2 = sprite-local UV + id), op 3
`WORLD_TEXT` (view-space anchor x,y,z, world blocks per font pixel, argb, flags shadow/see-through/background,
UTF-8 text). `wire.rs` decodes `WorldDrawOp::Mesh { uv: WorldUv::{None,Atlas,Sprite} }` and
`WorldDrawOp::Text { text, pos, unit, argb, flags }` with validation/truncation errors; Rust tests
(`cargo test --profile fast -p horizon-java-host --lib`) 23 passed, including
`world_draw_list_text_round_trips_and_validates`. `java_host_world_geometry` maps world triangles per UV space
(None -> white atlas texel, Atlas -> vertex UV, Sprite -> `ui::texture_atlas_key` + shared atlas rect, missing
-> white + log once) and decodes world text via `game.name_tag_quads` (camera-facing billboard, shadow pass,
background once, through-walls from the see-through flag, `map_patches` extended, existing op/vertex caps).
Block-model/baked-quad facade additions: `HorizonSprites` + `Bridge.setSprites`/`Host::set_sprites` (HudAtlas
sprite rect table synced from Rust), `TextureAtlasSprite`/`TextureAtlas`, `BakedQuad`,
`BlockStateModel`/`BlockModelPart`, `HorizonBlockModel`/`HorizonBlockModelPart` (first-pass geometry from
BlockState VoxelShape AABBs with sprite rect UVs), `BlockModelShaper`, `BlockRenderDispatcher`, `ModelManager`,
`ItemBlockRenderTypes`, `BlockColors`, `LiquidBlockRenderer`, `SpecialBlockModelRenderer`, `LightTexture`;
`Minecraft.getTextureAtlas`/`ModelManager.getAtlas`/`TextureAtlas.getSprite`/`GuiSpriteManager.getSprite` return
cached non-null sprites (missing -> white placeholder). Textures/samplers: `RecTexture` (labelled `GpuTexture`
from `RecDevice.createTexture`), `AbstractTexture`/`ReloadableTexture`/`SimpleTexture`/`TextureContents`/
`DynamicTexture`/`NativeImage` and a rewritten `TextureManager`; `SimpleTexture` loads real mod PNG dimensions
and data from Fabric mod jars via classloader/ImageIO (blank fallback for MiniHUD's light-level texture);
`RecPass.bindSampler`/`RenderType` block layers bind labelled atlas textures so sampler ids reach the wire.
World text Java side: `Font.drawInBatch(String)` routes to `WORLD_TEXT` while `Bridge.worldRenderActive`
using model-view * (matrix*(x,y,0) + modelOffset), unit = length of the transformed x-basis (MaLiLib/
TweakerMore/MiniHUD already scale 0.025/0.02 on the model-view stack); `drawInBatch(FormattedCharSequence)`,
`adjustColor`, `split`, `plainSubstrByWidth` (+3-arg), `getSplitter` and a minimal `StringSplitter`
(`widthProvider`/`WidthProvider.getWidth(int,Style)`) exist; `GuiGraphics` gained `fill(RenderType,...)` (+z),
`renderItem(LivingEntity,Level,ItemStack,IIII)`, `renderFakeItem`, `renderTooltip(Font,Component,II)` plus
`renderTooltipInternal`/`renderComponentHoverEffect` hook points. Verified: a temporary standalone recorder
self-test passed an explicit indexed quad, a bound sampler space-2 texture, `drawMultipleIndexed` sequential
QUADS + per-draw ModelOffset, a BakedQuad `putBulkData` mesh, HorizonBlockModel 6 faces + sprite UVs, and
TextureManager/SimpleTexture loading MiniHUD's `light_level_numbers.png` 256x256; font/facade/text-wire
standalone probes passed; smoke updated to print `WorldDrawOp::Text`; 6-mod smoke rc=0 (world render 649 bytes,
1 op MaLiLib debug lines at default config; empty miss report). Known gaps: block models are approximations from
VoxelShape AABBs (no JSON/rotation/per-face culling); `LiquidBlockRenderer`/`SpecialBlockModelRenderer` are
no-ops; world text is a camera-facing billboard (style/colour segments of `FormattedCharSequence` dropped,
background fixed name-tag 0x3F000000, exact `backgroundColor` not carried); `GuiGraphics.renderTooltipInternal`/
`renderComponentHoverEffect` are hook points/no-ops; mod PNGs are loaded for dimensions/samplers but not yet
extracted into Horizon's shared atlas, so space-2 draws for mod textures map to white + log once;
`Minecraft.getTextureAtlas` now answers block/GUI sprite lookups; `BlockItem.setBlockEntityData`/
DataComponents remain stubs; `Gui.chat` may change after the later `ChatComponent` slice.

**Block-entity / item / entity NBT synthesis (verified 2026-12-23):** new `HorizonNbt` helper plus
`saveWithFullMetadata`/`saveWithId`/`saveWithoutMetadata`/`saveCustomOnly`/`saveCustomAndMetadata`/
`loadWithComponents`/`collectComponents`/`components`/`parseCustomNameSafe` on `BlockEntity` and subclasses:
every block entity gets `id`/`x`/`y`/`z`; containers get `Items` (+`CustomName`, `LootTable`/`LootTableSeed`);
the furnace family gets 1.21.5 cook/burn keys; signs/hanging signs `front_text`/`back_text`
(messages/color/has_glowing_text) + `is_waxed`; banners `Base` + legacy `Patterns` + 1.21.5 `patterns` +
`CustomName`; command blocks `Command`/`SuccessCount`/`TrackOutput`/`LastOutput`/`powered`/`conditionMet`/`auto`;
spawners `Delay`/range defaults/`SpawnData`/`SpawnPotentials`; beehives `bees` entries + reflective Occupant
LIST_CODEC so MaLiLib count parses; lectern `Book`/`Page`; jukebox `RecordItem`; campfire `Items`/cook times;
chiseled bookshelf `Items`/last slot; hopper/crafter cooldown/trigger keys; beacon fields non-null;
`BlockEntityType.create` constructs matching facade factories. `BannerPattern`/`BannerPatternLayers` are now
Java records (fixes a `VerifyError` on construction). `ItemStack.save(Provider)`/`save(Provider,Tag)`/static
`parse`/`CODEC`/`MAP_CODEC` use the `{id,count}` shape (unknown/empty -> `Optional.empty`/air; components
omitted). `Entity`/`LivingEntity`/`Player`: `save`/`saveAsPassenger`/`saveWithoutId`/`load`/
`addAdditionalSaveData`/`readAdditionalSaveData`/`getTags`/`addTag`/`removeTag`/setters plus `Pos`/`Motion`/
`Rotation`/`fall_distance`/`Fire`/`Air`/`OnGround`/`Invulnerable`/`PortalCooldown`/`UUID [I;4]`/`CustomName`/
tags/optional flags, LivingEntity `Health`, Player `Inventory`/`SelectedItemSlot`/`XpP`/`XpLevel`/`XpTotal`.
Partial loading covers the above keys; arbitrary NBT is ignored, component styling is lost (plain-string
fallback) and `LootTable` is not parsed back. Verified: build rc=0, smoke rc=0 with probes unchanged,
standalone probes (`InterProbe`, `AllBeProbe`, `PlayerProbe`, named `NbtProbe`/`EntityProbe`) pass for
save/load roundtrips, keys, ItemStack save/parse/CODEC, SignText/Bee Occupant codecs, the Banner record and
factories; `Util.toMutableList`/`ContainerHelper`/`CustomData` were fixed later in the cleanup slice below.

**Tweakeroo / TweakerMore render/pick/hook activation (verified 2026-12-23):** `GameRenderer` gained
`renderLevel(DeltaTracker)` (calls `pick(float)` + `bobView`), `pick(float)` (camera entity,
`blockInteractionRange`, `hitResult`/`crosshairPickEntity`), `pick(Entity,double,double,float)` containing a
guarded `ProjectileUtil.getEntityHitResult` call, a safe no-op `bobView(PoseStack,float)` and
`renderItemInHand`; tick calls `itemInHandRenderer.tick()`. New `ItemInHandRenderer` facade (vanilla ctor/fields,
`tick` with a `LocalPlayer.getAttackStrengthScale` call site, `itemUsed(InteractionHand)`,
`renderArmWithItem`) and `ViewArea` facade (`repositionCamera(SectionPos)`, `getCameraSectionPos`).
`LevelRenderer`: fields `viewArea`, `lastCameraSectionX/Y/Z`, `prevCamX/Y/Z`; `setupRender` tracks camera
sections, calls `viewArea.repositionCamera(SectionPos.of(cameraPos))` and writes `prevCam`; new
`collectVisibleEntities(Camera,Frustum,List<Entity>)` with four `Camera.getEntity()` invocations (4th ordinal
used by Tweakeroo's Redirect) used by `renderLevel`. `Minecraft` constructs `ItemInHandRenderer`, has
`pickBlock()` (reads `hitResult`, `Screen.hasControlDown`, dispatches
`gameMode.handlePickItemFromBlock/Entity`), `handleKeybinds` consumes `keyPickItem`, and `clearClientLevel`
calls `gui.onDisconnected()`; `Gui` gained `chat`, `getChat`, `onDisconnected` (`chat` is initially null: an
eager `ChatComponent` crashed TweakerMore's constructor; a later slice may change this). `MultiPlayerGameMode`:
`destroyDelay`/`carriedIndex` fields, `useItem` calls `ensureHasSentCarriedItem`, `startDestroyBlock` reads
`level.getBlockState`, `continueDestroyBlock`, safe `handlePickItemFromBlock/Entity`;
`LocalPlayer.getAttackStrengthScale(float)`. Mixin audit (`-Dmixin.debug.export=true` + `MixinAudit`): Tweakeroo
APPLIED 77 -> 88 (NOT APPLIED 28 -> 19; NOT APPLIED only per this report — the later 765-row audit's NOT* column also
counts NOT LOADED and FAILED); TweakerMore APPLIED 69 -> 73 (NOT APPLIED 32 -> 28); 15 rows moved
from NOT APPLIED/NOT LOADED to APPLIED x1 with zero regressions. Newly applied includes Tweakeroo
`renderLevel`/`pick`/`pick(Entity)`/`bobView`/`ItemInHandRenderer` tick+`renderArmWithItem`/`setupRender`
`prevCamX`+`repositionCamera`/`collectVisibleEntities` `Camera.getEntity` ordinal 3/`MultiPlayerGameMode`
`useItem` `ensureHasSentCarriedItem`+`startDestroyBlock` `getBlockState`; TweakerMore `pickEntity`
WrapOperation/ModifyExpressionValue + `keepMessageHistory` `clearClientLevel`/`Gui.onDisconnected` +
`ChatComponent.clearMessages`. Verified: build rc=0; normal and GUI smoke rc=0 with identical probes and world
render. Remaining gaps: `doWorldLoad` `setUsesAuthentication`, `MultiPlayerGameMode` `destroyBlock`/
`Block.destroy`, firework throttler `startupPrediction`/`performUseItemOn`/lambda, `useItemOn` HEAD,
`LocalPlayer` `aiStep`/portal/sprint, `Gui` `renderCrosshair`/`renderTabList`/`displayScoreboardSidebar`,
`LevelRenderer` `doesMobEffectBlockSky` `hasEffect`, `renderHitOutline`/`addParticleInternal` stubs never
called; `Gui.chat` null.

**Snapshot-backed client chunks (verified 2026-12-23):** new `ClientSnapshotChunk extends LevelChunk implements
BiomeManager.NoiseBiomeSource`: block/fluid reads come from `HorizonWorld` (air/empty outside the region),
`getHeight` delegates, `getNoiseBiome` maps chunk-local quart coordinates to world and works through remapped
`method_16359` (desert holder identity verified), `sections[]` is lazily populated on the first
`getSections`/`getSection`/`isEmpty`/`isYSpaceEmpty`/`setBlockState` (non-air only; `hasOnlyAir`/counts/
highest-filled real), an empty-chunk variant handles outside-region `load=true`, block-entity queries are
filtered from `HorizonWorld` without inserting snapshot objects into the mutable map, and
`getBlockEntities`/`Pos` are built per chunk. `ClientChunkCache.getChunk` returns cached snapshot chunks for
loaded chunks, null (`load=false`) or an empty chunk (`load=true`) outside; `getChunkNow`/`forLighting`/
`hasChunk`/loaded count (1 in smoke) updated; the cache is invalidated on `HorizonWorld.players()` identity
token (snapshot replacement/clear), synchronized and bounded to snapshot chunks. Verified: build rc=0; smoke
rc=0 with probes diff-identical to baseline; reproduced MiniHUD's light-level overlay NPE
(`overlayLightLevel=true` -> `WorldUtils.getHighestSectionYOffset` chunk null) before and fixed after (no
exception, rc=0); a standalone chunk probe mod ran 40/40 checks (loaded chunk non-null/cached,
`Level.getChunk`, `WorldUtils.getHighestSectionYOffset=64`, sections 24/highest filled 8 with
stone/water/oak_log/chest, heights 71, biome identity, block entities, loaded count 1). Notes: invalidation
relies on `HorizonWorld.players()` identity (no public sequence accessor); section population fills all 24
sections of a requested chunk lazily from the live snapshot; `setBlockState` on cached sections does not affect
live `getBlockState` (reads `HorizonWorld`).

**Facade cleanup and empty miss report (verified 2026-12-23):** `Minecraft.getTextureAtlas(ResourceLocation)`
is a cached `Function<ResourceLocation,TextureAtlasSprite>` via `ModelManager.getAtlas`;
`TextureAtlas.getSprite` is cached; `TextureAtlasSprite.horizon$of` + non-null `contents()` (name == id so
`GuiGraphics.spriteId` works; missing -> white placeholder); `GuiSpriteManager.getSprite`. `Util.toMutableList()`
is implemented (real `ArrayList`; `NbtOps.createList` works) and `Util.OS` setup is preserved. New
`ContainerHelper` (`loadAllItems(CompoundTag,NonNullList,Provider)`, `saveAllItems` overloads, bounds/null
guarded) and `CustomData` (`of`/`update`/`set`/`isEmpty`/`copyTag`/`getUnsafe`/`contains`/`size`/`EMPTY`, safe
reflection over ItemStack accessors; persistence awaits ItemStack component storage). `Block.getFriction()`
-> 0.6F and `getSpeedFactor`/`getJumpFactor` -> 1.0F. Hand-written `CommandBuildContext` interface +
`simple(...)` non-null safe implementation and a hand-written `ClientboundLoginPacket` 11-component record with
real `simulationDistance()`. `java-host/build.sh` now deletes stale `work/build/hw-named.jar` and
`hw-inter.jar` before rebuilding, so removed hand-written classes cannot survive. Verified: build rc=0, smoke
rc=0 with probes unchanged, and the **miss report is now empty** (`Block.getFriction`,
`ClientboundLoginPacket.simulationDistance`, `CommandBuildContext.simple` all gone); standalone probes passed
for Util/ContainerHelper/CustomData/TextureAtlas/GuiSpriteManager/ModelManager/Minecraft.getTextureAtlas/
Block/CommandBuildContext/ClientboundLoginPacket (`simulationDistance=12`). Remaining:
`BlockItem.setBlockEntityData`/DataComponents/`DataComponentType` stubs; `MobEffectTextureManager.get` stub
null; per-block friction/speed/jump not carried; Rust `sprite_atlas_key` maps DrawList sprite ids as
`gui/sprites/...`, so blocks-atlas sprite ids via `blitSprite(TextureAtlasSprite)` need Rust mapping;
`GuiGraphics` tooltip drawing may be improved later.

**Screen / tooltip / chat / hook slice (verified 2026-12-24):** `Bridge.renderHud` now calls
`mc.screen.renderWithTooltip(GuiGraphics, int, int, float)`; a hand-written `Screen.renderWithTooltip` delegates to
`render`. Hand-written `AbstractContainerScreen.render` calls `super.render` and `renderTooltip` uses a new
`getTooltipFromContainerItem(ItemStack)` returning a non-null list. `InventoryScreen.render` calls `renderBg` (with
the `InventoryScreen.renderEntityInInventoryFollowsMouse` call site), and a new hand-written
`CreativeModeInventoryScreen` provides a `renderBg` call site plus `refreshSearchResults` → `ItemPickerMenu.scrollTo`
(minimal: creative tabs/search contents are not modelled). New hand-written `ChatComponent` uses vanilla field names
(`allMessages`/`trimmedMessages`, both initialised non-null) with `clearMessages`, `addMessage` overloads,
`addMessageToDisplayQueue`/`addMessageToQueue` (constant `100`, bounded list operations), `render` (with a `fill`
call site), `getScale`, and static `getHeight` with the `160.0` constant; a minimal `PlayerTabOverlay` helper exists.
`Gui`'s constructor now creates `chat` and `tabList` (so `Gui.chat` is no longer null) and adds `vignetteBrightness`
plus render hook methods `renderVignette`, `renderCrosshair` (with a `debugOverlay.showDebugScreen` call site),
`renderEffects`, `renderScoreboardSidebar` → `displayScoreboardSidebar` (`getBackgroundColor` call sites, 12 active
int locals), `renderChat`, `renderTabList` (`setVisible`/`keyPlayerList.isDown`) and `getCameraPlayer`;
`onDisconnected` is kept. `LivingEntity.hasEffect(Holder<MobEffect>)` was added (returns false) and
`LevelRenderer.doesMobEffectBlockSky` calls `living.hasEffect(MobEffects.BLINDNESS) || living.hasEffect(MobEffects.DARKNESS)`
with null guards. `GuiGraphics`: null-safe text helpers plus `sequenceToString`, missing `drawString`/
`drawCenteredString` overloads, `renderItem` pose push/pop, `renderItemDecorations` count rendering, and full
tooltip rendering in `renderTooltipInternal` with the `positioner.positionTooltip(guiWidth(), guiHeight(), x, y, w, h)`
hook call, `pose.pushPose`/`popPose` preserved, border/background fill and text lines; `renderComponentHoverEffect`
draws `ShowText`/`ShowItem`. Not implemented: durability/cooldown bars in `renderItemDecorations` and source-region
sprite cropping.

**Java configuration phase, tab-list packets and cheap hooks facade (verified 2026-12-24):** new hand-written
`ClientConfigurationPacketListenerImpl` (extends `ClientCommonPacketListenerImpl`; `private final GameProfile
localGameProfile` built from `Bridge.playerUuid`/`playerName`; `handleConfigurationFinished` creates a
`ClientPacketListener` play listener, calls `Bridge.horizon$setPendingPlay`, and calls
`connection.setupInboundProtocol` with an `@Local RegistryAccess.Frozen immutable`; `protocol()` returns
`CONFIGURATION`; `horizon$disconnect`) and new `ClientboundFinishConfigurationPacket.INSTANCE`, plus packet records
`ClientboundTabListPacket`, `ClientboundSetTimePacket`, `ClientboundSetDefaultSpawnPositionPacket` and
`ClientboundSystemChatPacket`. `Connection` gained vanilla fields `packetListener`/`sentPackets`,
`validateListener`, `setupInboundProtocol`, `getPacketListener`, a `channelInactive` override and `sentPackets++` in
`sendPacket`. `Outbox` gained static volatile `configuring`; custom payloads encode with a plain `FriendlyByteBuf`
while configuring (Fabric `CONFIGURATION_C2S`) and a `RegistryFriendlyByteBuf` otherwise (`PLAY_C2S`). `Bridge`
gained `configConnection`/`pendingPlayConnection` (with a profile setter), `joinWorld` reuses `pendingPlayConnection`,
`beginConfiguration`/`configCustomPayload`/`finishConfiguration`/`abortConfiguration`/`tabList`/`setTime`/`setSpawn`/
`systemChat`; `disconnect` clears config state. `ClientPacketListener` gained `horizon$setProfile`, `protocol()` →
`PLAY`, and empty `handleTabListCustomisation`/`handleSetTime`/`handleSetSpawn`/`handleSystemChat`;
`ClientCommonPacketListenerImpl` implements `PacketListener`. The Java facade build returned rc=0 after one fix (a
local `net` variable in `Bridge` shadowed the `net` package; renamed to `connection`), with only the 5 pre-existing
facadegen warnings. Smoke: normal rc=0 (6 mods, world render 649 bytes / 1 op, all probes unchanged, miss report
empty, no hook errors); `HORIZON_SMOKE_OPEN_GUI=1` rc=0 (149 draw ops, miss report empty, no exceptions). MixinAudit
(765 rows) before → after (these NOT APPLIED counts are the audit's NOT* column = NOT APPLIED + NOT LOADED + FAILED;
the earlier 2026-12-23 audit's Tweakeroo 19 was NOT APPLIED only per its report): Tweakeroo APPLIED 88 → 94 (NOT APPLIED 72 → 66), TweakerMore 73 → 85 (NOT APPLIED 138 → 126),
ItemScroller 25 → 25 (15 → 15), Litematica 31 → 32 (18 → 17), MiniHUD 35 → 36 (33 → 32), MaLiLib 39 → 43 (19 → 15),
Fabric networking 19 → 21 (29 → 27), Fabric command API 4 → 4, Fabric resource loader 2 → 2; 30 rows moved NOT
APPLIED/NOT LOADED → APPLIED ×1 with zero regressions. Expected movements confirmed: `Gui`
`renderCrosshair`/`renderTabList`, `scoreboardSidebarScale`, `disableInventoryScreenPlayerModelRendering`
(`InventoryScreen` + `CreativeModeInventoryScreen` `renderBg`), `disableDarknessEffect` `hasEffect`, Litematica
`MixinHandledScreen` `ACS.render`, `ChatComponent` mixins (TweakerMore `ChatHudMixin` + Tweakeroo `MixinChatHud`),
Fabric `Connection.sendPacket` `sentPackets` + `ClientConfigurationNetworkHandlerMixin` `handleConfigurationFinished`
(new), MaLiLib config `setupInboundProtocol` + `renderTooltipInternal` `popPose`/`positionTooltip` + bundle tooltip,
TweakerMore `HoverTextRenderer` max + `renderItem` `popPose` + widthProvider, Tweakeroo `MixinCreativeInventoryScreen`
`scrollTo`. Disk stayed at 2.7 GB free; scratch dirs retained.

**Rust config-phase, tab-list forwarding and mod-jar asset slices (implemented and Rust-verified 2026-12-24; all Rust slices verified, including the `horizon-client` game tests):**
- Status: the Rust slices below are written and verified for `horizon-java-host`, `horizon-client-render` (`hud.rs`/`ui.rs`), `horizon-client-lib` (`net.rs`), `horizon-client` (`game::java_host`/`game::java_assets`) and the `java_host_smoke` example; all Rust slices of the category are verified 2026-12-24. Verification runs 2026-12-24 (fast profile, `CARGO_INCREMENTAL=0`, no repo-local target; final game-test run battery 40% >= 20, disk 8.3G free, no edits/fixes needed, first run; earlier run battery ~46-48% charging, disk free min ~1.2 GiB observed >= guard):
  - `cargo test --profile fast -p horizon-java-host --lib`: exit 0, **23 passed, 0 failed, 0 ignored**.
  - `horizon-client-render`: new `hud::tests::other_namespaces_texture_folders_pack_under_their_namespace` exit 0, 1 passed; new `ui::tests::sprite_atlas_keys_tries_the_raw_sprite_before_the_gui_fallback` exit 0, 1 passed; full `ui::tests::` exit 0, **155 passed, 0 failed, 2 ignored** (the ignored tests need `HORIZON_TEST_RESOURCES` lang data); `hud::tests::` filter exit 0, **57 passed, 0 failed** (the filter also matches pvp_hud tests).
  - `cargo test --profile fast -p horizon-client-lib --lib net::tests::`: exit 0, **24 passed, 0 failed, 0 ignored**, including the new `net::tests::configuration_forwards_custom_payloads_and_starts_with_configuring` and `net::tests::session_custom_payload_follows_the_connection_phase` (also matches 4 lod_net tests).
  - `cargo build --profile fast -p horizon-java-host --example java_host_smoke`: exit 0; running `java_host_smoke <gameDir>` exit 0 (~4 s): 6 real mods loaded (15 mods incl. dependencies), facade ready 2339 ms, booted 2.372 s, 0 HUD draw ops, world render 649 bytes / 1 op (MaLiLib `debug_lines`, `Lines`, 24 vertices), miss report empty (no misses), all world/entity/block-entity/light-byte probes pass, scroll consumed=false with 4 `ContainerClick` outbox ops, heap 52.0 MB / non-heap 62.8 MB / 7798 classes; only pre-existing non-fatal Tweakeroo/ItemScroller first-run missing config warnings.
  - `rustfmt --edition 2024 --check`: exit 0, 0 diff lines on `crates/horizon-java-host/src/lib.rs`, `wire.rs`, `crates/horizon-client/src/game/java_host.rs`, `game/java_assets.rs`, `game/packs.rs`, `game/remote.rs`, `net.rs`, `crates/horizon-client-render/src/hud.rs`, `ui.rs`; `game.rs` itself has zero rustfmt diffs (plain rustfmt follows child modules and reports pre-existing unrelated sibling drift, untouched).
  - `cargo test --profile fast -p horizon-client --lib game::java_host::tests::pending_config_payloads_keep_order_and_are_bounded`: exit 0, **1 passed; 0 failed; 0 ignored**.
  - `cargo test --profile fast -p horizon-client --lib game::java_assets::tests::`: exit 0, **3 passed; 0 failed** (tests: `no_javamods_folder_gives_no_pack`, `a_broken_jar_leaves_no_stamp`, `assets_are_extracted_and_reused_until_a_jar_changes`).
  - `cargo test --profile fast -p horizon-client --lib game::java_host::tests::`: exit 0, **4 passed; 0 failed** (`pending_config_payloads_keep_order_and_are_bounded`, `world_snapshot_has_blocks_properties_fluids_heightmaps_and_entities`, `world_snapshot_carries_block_entities_and_signature_tracks_edits`, `pending_custom_payloads_drain_in_order_and_are_bounded`).
  - The earlier `horizon-client` compile blockers in sibling `crates/horizon-client/src/game/persist.rs` (E0603 `uuid_from_tag` visibility at line 10, E0689 ambiguous float `Tag::Double(v.to_bits())` at line 3367) were fixed by its owner; `horizon-client` lib tests now compile and pass. No category files were touched in this run; compile output has only pre-existing warnings unrelated to the category.
  - Earlier Java verification (from 2026-12-24) remains verified: facade build rc=0, normal smoke rc=0 with empty misses, `HORIZON_SMOKE_OPEN_GUI=1` smoke rc=0 (149 draw ops), MixinAudit 30 rows moved to APPLIED with zero regressions.
- Package layout: `net.rs`/`save.rs` compile into the `horizon-client-lib` package (lib root
  `crates/horizon-client/src/client_lib.rs`, which declares `pub mod net`, `save`, etc. but not `game/*`); `game/*`
  modules compile into the `horizon-client` package (lib root `crates/horizon-client/src/lib.rs` with `pub mod game`).
- Remote ordering fix: in `game/remote.rs` `Event::Joined` and `Event::Reconfigured`, `java_host_end_configuration()`
  now runs before `r.config_phase = false`, so outbox payloads drained during end_configuration pass the `CustomPayload`
  gate; packet encoding still follows `Session::send_custom_payload`'s `configuring` atomic (play once finish is
  processed).
- Sibling blocker resolved by its owner: the earlier `crates/horizon-client/src/game/persist.rs` errors (E0603 at
  `persist.rs:10:44` importing `horizon_client::save::uuid_from_tag` across the crate boundary while `save.rs:3541`
  defines it `pub(crate)`; E0689 at `persist.rs:3367:48`, `Tag::Double(v.to_bits())` on an ambiguous numeric type)
  were fixed by the persist.rs owner; no edits/fixes were needed in our files. `horizon-client` lib compiles and
  `game::java_host` (4 tests) and `game::java_assets` (3 tests) pass.
- Configuration phase: `crates/horizon-client/src/net.rs` adds `Event::Configuring`/`Event::ConfigPayload`, forwards
  `configure()` events and adds `Session::send_custom_payload` (config vs play by an atomic `configuring` flag) with
  2 tests; `game/remote.rs` adds `Remote` fields `config_phase`/`java_tab_header`/`java_tab_footer`/`java_set_time`/
  `java_set_spawn`/`java_system_chat`, the new event arms, `Remote::send_custom_payload` (with the
  `Joined`/`Reconfigured` ordering fix above), and capture of `TabList`/`SetTime`/`SetDefaultSpawnPosition`/`SystemChat`;
  `game/java_host.rs` adds the CONFIG thread-local `JavaConfig` and pending queue, `java_host_begin_configuration`/
  `java_host_config_payload`/`java_host_end_configuration`/`java_host_abort_configuration`/`java_host_config_step`,
  `java_host_world` flushing of tab list/time/spawn/system chat, the `Outbox` `CustomPayload` phase gate calling
  `remote.send_custom_payload`, the `Sprite` arm using `ui::sprite_atlas_keys`, and test
  `pending_config_payloads_keep_order_and_are_bounded`; `crates/horizon-java-host/src/lib.rs` (`Host`) gains JNI
  methods `begin_configuration`/`config_payload`/`finish_configuration`/`abort_configuration`/`tab_list`/`set_time`/
  `set_spawn`/`system_chat`.
- Mod-jar assets: new `crates/horizon-client/src/game/java_assets.rs` extracts `assets/**` from
  `<gameDir>/javamods/*.jar` into `<gameDir>/.horizon-cache/javamods-assets` with a SHA-256 stamp for reuse/
  invalidation, rejects path traversal/absolute/colon/NUL paths, caps entries at 8 MiB and totals at 64 MiB, and
  serialises extraction with a mutex; the `Pack` has id `"javamods"` (`Source::Dir(cache)`), with tests for
  extraction/reuse/traversal/broken jar/no javamods. `game.rs` declares `mod java_assets;`; `game/packs.rs`
  `startup_root` prepends `assets_pack(current_dir?)` below user/server packs. `horizon-client-render/src/hud.rs`
  `HudAtlas::pack` walks `textures/<folder>` for all non-`minecraft` namespaces across `WALKED_TEXTURE_FOLDERS`
  (covering `minihud:misc/light_level_numbers` and mod GUI textures), `decode_one` strips the namespace for the
  block/item/font checks, and tests were updated/added; `horizon-client-render/src/ui.rs` adds
  `sprite_parts`/`sprite_atlas_keys` (raw normalised key first, then `gui/sprites` fallback) plus a test.
All slices above are verified: `horizon-java-host` 23 tests, `horizon-client-render` hud 57/ui 155 tests
with 2 ignored, `horizon-client-lib` `net::tests::` 24 tests, `horizon-client` `game::java_host::tests::` 4 tests
(including `pending_config_payloads_keep_order_and_are_bounded`) and `game::java_assets::tests::` 3 tests,
`java_host_smoke` example build/run, rustfmt.

**Java/Fabric host continuation slice (verified on Linux 2026-12-25):** six-mod scratch run in
`/tmp/opencode/jh-game-2qkVki` with the same real jars (MaLiLib 0.24.2, MiniHUD 0.35.2, Litematica 0.22.1,
Tweakeroo 0.24.2, ItemScroller 0.27.2, TweakerMore 3.26.4; scratch dirs are temporary and not committed; no
Mojang files are committed).
- **Build/verification:** `bash java-host/build.sh <scratch>` rc=0 (~10–22 s; closure rounds 5, classes copied=540
  stubbed=1305 hw merged=304 hw new=73, jar entries 1921; the same 6 pre-existing facadegen WARNs — `Util$OS`,
  `ChunkPos.<clinit>` folded 12, `LevelChunk$EntityCreationType`, `Minecraft$GameLoadCookie` super Object !=
  Record, `LayerLightSectionStorage$SectionType`, `Holder$Kind` — clinit hazards 47 unchanged).
  `cargo test --profile fast -p horizon-java-host --lib` **27 passed, 0 failed, 0 ignored**;
  `cargo test --profile fast -p horizon-client --lib game::java_host::tests::` **4 passed, 0 failed, 0 ignored**
  (1159 filtered; compiled after world snapshot v5); `cargo build --profile fast -p horizon-java-host --example
  java_host_smoke` rc=0; `rustfmt --edition 2024 --check` clean on the owned files (`lib.rs`, `wire.rs`,
  `java_host_smoke.rs`, `game/java_host.rs`, `names.rs`, `hud.rs`, `ui.rs`, `cooldowns.rs`). The
  `horizon-client-render` hud/ui test filters were attempted earlier and are **blocked by a pre-existing unrelated
  lifetime error in `crates/horizon-client-render/src/options_fixes.rs:372`** (`fn get(raw: &Raw, key: &str) ->
  Option<&str>`), outside the category files; no new hud/ui test counts this round (the 2026-12-24 counts below
  stand). `horizon-client-lib --lib net::tests::` 24 passed in the earlier verified slice (untouched this round).
- **Smoke (normal and `HORIZON_SMOKE_OPEN_GUI=1`):** both rc=0; 6 real mods / 15 incl. dependencies loaded; facade
  ready 2.2–3.3 s (one cold run 13.3 s). Normal run 0 HUD draw ops; GUI run **217 draw ops** (68 textured-mesh, 44
  sprite, 32 mesh, 69 text, 4 fill). World render unchanged (649 bytes, 1 op: MaLiLib `debug_lines`, `Lines`,
  line_width 2, 24 vertices). Miss report **EMPTY** in both; no hook exceptions or stack traces; only the
  pre-existing missing-config warnings. Outbox: 4 `ContainerClick` ops plus real custom payloads (below). Final
  probes are identical in normal and GUI runs:
  - `render view probe: fov=70.00 far=768.00 w=1708 h=960 aspect=1.7792`
  - `draw ops probe: ok=true spriteOk=true styledOk=true op9=9 op4=4 spriteLen=46 text=Hi flags=7 style=33 rgb=FF5555 bg=80000000`
  - `durability/cooldown probe: dmg=50 max=250 damageable=true damaged=true bar=true width=10 colorOk=true onCd=true pct=0.500`
  - `components/nbt probe: ok=true dmg=7 name=true style=true custom=true unknown=true beId=true raw=true beName=true beMeta=true`
  - `block render probe: ok=true stone=6 stoneDirs=true logUp=minecraft:block/oak_log logWest=minecraft:block/oak_log_top batchVerts=24 liquidVerts=16 specialVerts=24`
  - `recipe/villager probe: ok=true recipe=true ingredient=true crafting=true slots=46 merchant=true offers=2`
  - Screens opened through the new `Bridge.openScreen` kinds: `merchant screen draw ops: 103`, `crafting screen
    draw ops: 111`; GUI `A+C` consumed=false / `C` consumed=true; `scroll consumed=false`, 4 `ContainerClick` ops.
  - Outbox in both runs: `CustomPayload` `servux:structures [4,0]`, `servux:debug_service [5,10,0]`,
    `minecraft:register` (six-channel Servux list), then repeated structures/debug payloads, plus 4
    `ContainerClick` ops — the first real client-side MiniHUD Servux payload traffic observed.
- **MixinAudit final (765 rows, GUI export; 0 FAILED, 0 regressions):** Tweakeroo 115 APPLIED / 0 NA / 45 NL;
  TweakerMore 110 / 6 NA / 95 NL + 92 TARGET CLASS NOT IN FACADE; ItemScroller 40 / 0 / 0 (all 40 mixins APPLIED);
  Litematica 35 / 0 / 14; MiniHUD 39 / 5 / 24; MaLiLib 48 / 2 / 8; fabric-networking-api-v1 26 / 2 / 20;
  fabric-command-api-v2 4 / 0 / 4; fabric-resource-loader-v0 2 / 2 / 27; **TOTAL 419 APPLIED / 17 NA / 237 NL / 92
  TNF / 0 FAILED** = **+77 APPLIED / −77 NOT\* on comparable rows since 2026-12-24**. (The old audit's NOT\*
  column counts NOT APPLIED + NOT LOADED + FAILED; 27 fabric-resource-loader server rows now in facade stubs but
  never loaded and 92 TweakerMore cross-mod TNF rows are the 119 non-comparable rows; baseline 2026-12-24 was
  342 APPLIED / 304 NOT\* on 646 comparable rows.)
  - Remaining NOT APPLIED 17: fabric-networking 2 (`ServerConfigurationNetworkHandlerMixin.handleConfigurationFinished`
    INVOKE decorator, `ClientLoginNetworkHandlerMixin.handleCustomQuery` INVOKE accept); fabric-resource-loader 2
    (`MinecraftServerMixin.configurePackRepository`, `ServerConfigurationNetworkHandlerMixin.startConfiguration`);
    MaLiLib 2 (`MinecraftServer.runServer` initServer/buildServerStatus); MiniHUD 5 (`MinecraftServer.prepareLevels`
    square, `BeaconBlockEntity.tick` updateBase/levels, `ConduitBlockEntity.clientTick` updateHunting,
    `ServerLevel.advanceWeatherCycle` setRaining); TweakerMore 6 (`schematicProPlace` useItemOn HEAD and
    `ofUnlockF3FpsLimit` render TAIL are conditional-mixin restrictions conflict/require OptiFabric,
    `LightTexture.updateLightTexture` getEffectBlendFactor, `ChunkBorderDebugRenderer.render` 2
    constants/getMaxY).
  - Newly APPLIED this slice included: `ClientPacketListener` `handleLogin` (MaLiLib setLevel call site,
    MiniHUD/Tweakeroo new ClientLevel/handleRespawn, packet handlers), `handleContainerSetSlot`/`Content`/
    `PlaceRecipe` `ensureRunningOnSameThread`, `handleMerchantOffers` setCanRestock, `handleTagQueryPacket`
    handleResponse; `MultiPlayerGameMode` destroyBlock/startPrediction/performUseItemOn/lambda$useItem$6/
    lambda$useItemOn$4; `LocalPlayer` aiStep/portal/shouldStopRunSprinting/KeyboardInput keyPresses; `LivingEntity`
    aiStep/tickEffects/travelInAir (friction/drag locals); `Entity` moveOrInterpolateTo/jump-speed factors;
    `EntityRenderDispatcher` render/renderHitboxesAndViewVector; `BlockEntityRenderDispatcher` render;
    `KeyboardHandler` copyRecreateCommand/handleDebugKeys; `DebugScreenOverlay` render/renderLines; `ClientLevel`
    getMarkerParticleTarget; `Minecraft` doWorldLoad setUsesAuthentication; `ItemStack`
    addDetailsToTooltip/appendHoverText/addToTooltip; `HopperBlockEntity` inventoryFull/isFullContainer;
    ItemScroller all 40 incl. `MerchantScreen` renderScroller/tradeOfferButtons/TradeOfferButton getX,
    `MerchantMenu` getOffers/setOffers, `ClientRecipeBook` known/add, `Ingredient` values, `CraftingMenu`
    slotsChanged/slotChangedCraftingGrid, `EffectsInInventory` renderEffects, `RecipeBookComponent`; plus
    Litematica/Tweakeroo `BlockItem.getPlacementState` and Tweakeroo `TradeOffer.increaseUses`.
- **Implemented features/files:** window/aspect/depth-far (`Host::render_world(..., window:[i32;2],
  depth_far:f32)` JNI `(FDDDFFFIIF)V`; `Bridge.renderWorld` updates Window sizes, `GameRenderer.horizon$setDepthFar`
  and reversed zero-to-one `Matrix4f.setPerspective(fov, aspect, depthFar, 0.05, true)`; Java
  `java_host_world_geometry` passes the actual renderer size + `camera::depth_far(terrain_distance, cloud_range)`);
  HUD textured draws (`Bridge.hudRenderActive`, `MultiBufferSource` recording during HUD, `RecVertexConsumer.emitHud`,
  `RecPass` recordHud UV/sampler path, `DrawList.MESH_UV` op 8 and `SPRITE_REGION` op 9, `GuiGraphics.flush`/
  `drawSpecial`, Rust `hud::quad_colors`, `ui::blit_sprite_region`, `DrawOp::TexturedMesh`/`SpriteRegion` decode;
  existing `DrawOp::Item` is now model-only so Java `renderItemDecorations` draws count/bar/cooldown; missing
  sprite/texture -> white + log once; HUD line-strip modes still not drawn); durability/cooldown (snapshot `Stack`
  stride 24 with damage/max_damage, cooldown tail tick/group/start/end after slots, header re-laid out non-overlap
  `CARRIED=120, HIT=144, ENTITIES=164, HIT_AT=168, SLOTS=192`, `snapshot_len(41)=1188+cooldowns`, `ItemStack`
  horizonDamage/horizonMaxDamage + damage/bar API, `ItemCooldowns` + `Player.getCooldowns`,
  `horizon-items::cooldowns::snapshot`); source-region sprite crop (`GuiGraphics.blitSprite` source-region overload
  emits op 9; Rust `blit_sprite_region`); world styled text (`WORLD_TEXT_STYLED` op 4: x,y,z,unit,argb,bgArgb,flags,
  runCount; runs style_flags/rgb/shadowArgb/text with bold/italic/underline/strikethrough/obfuscated/color/shadow
  colour; Java `Font` builds runs from `FormattedCharSequence` and emits exact bg when non-zero, plain strings
  without bg keep old `WORLD_TEXT` op 3; Rust `Text` spans + `name_tag_quads_bg` exact background; HUD styled text
  still flattened to the legacy string); components/NBT (new `DataComponentType`/`DataComponentGetter`/
  `DataComponentHolder`/`DataComponentPatch`/`TypedDataComponent`/`DataComponents`/`ItemLore`, rewritten
  `DataComponentMap`; `ItemStack` implements `DataComponentHolder` with sparse component map + raw component tags +
  raw top-level tag preservation + save/parse/copy/compare/damage/bar API; `CustomData` direct stack calls +
  CODEC/CODEC_WITH_ID/loadInto; `BlockItem.setBlockEntityData`/`updateCustomBlockEntityTag`/
  `updateBlockEntityComponents`; `FacadeRegistry` byNameCodec/holderByNameCodec; `IdMapper` throw methods; `Holder`
  expansion; `HorizonNbt` putComponents/getComponents/encode/decode; `SelectorPattern` + `Util.createIndexLookup`/
  `IdentityLookup` so ComponentSerialization styled codecs initialize; `BlockEntity` raw NBT backing + components +
  loot table load; `BaseContainerBlockEntity` setCustomName; `Entity` styled custom-name Component + raw NBT
  backing; `RandomizableContainer` loot parsing); world snapshot v5 (5×5 chunks = 80×80, >=32 blocks each way; u32
  chunk mask at header offset 84 — old offset 52 is zero padding; 16 MiB `Bridge.WORLD`/wire `BUFFER_LEN`; 
  `WORLD_REGION_CHUNKS=5`; `HorizonWorld` VERSION 5; full dimension height, 24 sections/chunk; entities still
  64-block radius; Rust tests updated); network/world-load/UI (`ClientPacketListener` rewritten with real
  `handleLogin` [`ensureRunningOnSameThread`, new ClientLevel bytecode, sets level/serverSimulationDistance, calls
  `mc.setLevel`], `handleRespawn`, container slot/content/placeRecipe handlers, `handleMerchantOffers`
  setCanRestock, `handleTagQueryPacket`/`getDebugQueryHandler`, `EntityEvent` findTotem, combat kill setScreen,
  openScreen/commands/health/block/chunk stubs, close; `PacketUtils` no-op static; `DebugQueryHandler`; new
  hand-written packet classes implementing `Packet.handle` replay [`ContainerSetSlot`/`Content` etc.];
  `ClientboundLoginPacket implements Packet`; `AbstractContainerMenu` setItem/initializeContents/
  addStandardInventorySlots; `InventoryMenu`/`AbstractCraftingMenu`/`CraftingContainer`/`ResultContainer`/`ResultSlot`/
  `CraftingMenu`; `MerchantMenu`/`Offers`/`Offer`/`Merchant`/`ItemCost`/`MerchantResultSlot`; `ClientRecipeBook`/
  `RecipeBookComponent`/`CraftingRecipeBookComponent`/`GhostSlots`/`RecipeDisplay`/`RecipeDisplayId`/
  `RecipeDisplayEntry`/display variants/`SlotDisplay`/`SlotDisplayContext`/`Ingredient`/`HolderSet`/`ContextMap`/
  `RecipeBookCategory`; `MerchantScreen` [+`TradeOfferButton` fields/renderScroller/shopItem package-private]/
  `CraftingScreen`/`EffectsInInventory`/`AbstractRecipeBookScreen`/`InventoryScreen`/`AbstractContainerScreen`
  slot-item-decorations-tooltip rendering; `Bridge.openScreen` kinds 1 inventory, 2 merchant (SampleMerchant 2
  offers), 3 crafting; smoke calls tab_list/system_chat; `Bridge.joinWorld` seeds Fabric `minecraft:register`
  (servux channels) + `carpet:hello` before `handleLogin` so MiniHUD can send Servux requests [verified outbox
  payloads]; `LegacyRandomSource`, `BlockStateData` flattening, `TagKey`/`BlockTags`/`ItemTags`/`FluidTags`,
  `StateHolder`, `BlockState`/`FluidState` equals, `RenderType.WATER_MASK`, `GuiGraphics` default tooltip
  positioner, `BlockEntityRenderDispatcher` prepare/setLevel, `GameProfileCache`); block models Java-only
  (`HorizonBlockModel` per-face sprite selection/orientation for logs/pillars/grass/soil/crafting/furnaces/
  dispensers/observer/pistons/beehive/barrel/loom/tables/bookshelves/TNT/pumpkins/melon/cactus/enchanting/jukebox
  etc, face-aware tintIndex, cull vs unculled quad groups with vanilla `QuadCollection` semantics
  [`getQuads(dir)` = cull group, `getQuads(null)` = unculled; `HorizonBlockModel.allQuads` helper], skip
  animated/invisible/liquid; `LiquidBlockRenderer` real top/bottom/side quads with `water_still`/`lava_still`,
  height/falling, neighbour culling, tint/shade/light; `SpecialBlockModelRenderer` boxes for
  chests/beacon/conduit/pot/banner/sign/shulker/bed/skull with default-model fallback;
  `BlockRenderDispatcher.renderBatched`/`renderSingleBlock` with culling, tint, shade constants, packed light,
  special/liquid fallback; `ModelBlockRenderer` class; `BlockState.getFaceOcclusionShape` from face shape +
  renderShape animated/invisible; `Block.shouldRenderFace`; `BlockColors` tint constants); Tweakeroo/TweakerMore
  (`MultiPlayerGameMode` destroyBlock/startPrediction/performUseItemOn/lambdas/isAlwaysFlying/handlePlaceRecipe;
  `LocalPlayer` input/aiStep [3 sprintTriggerTime writes]/portal/shouldStopRunSprinting/tick/isControlledCamera/
  onSyncedDataUpdated; `ClientInput`/`KeyboardInput`/`Input`; `Player` abilities/food/ender chest/
  tryToStartFallFlying/isStayingOnGroundSurface/isAboveGround/maybeBackOffFromEdge/displayClientMessage; `Entity`
  horizontalCollision/moveOrInterpolateTo/getInterpolation/getBlockJumpFactor/speed/shouldRender/etc; `LivingEntity`
  aiStep/tickEffects/travelInAir with friction/drag locals; `KeyboardHandler` copyRecreateCommand/handleDebugKeys;
  `DebugScreenOverlay` render/renderLines/tpsChart + `AbstractDebugChart`/`TpsDebugChart`; `EntityRenderDispatcher`
  render overloads/renderHitboxesAndViewVector; `BlockEntityRenderDispatcher` render/setupAndRender; `ClientLevel`
  getMarkerParticleTarget/setTimeFromServer/etc; `Minecraft` doWorldLoad + `GameProfileCache.setUsesAuthentication`;
  `HopperBlockEntity` inventoryFull/isFullContainer/canMergeItems; `ItemStack`/`Item` tooltip/use methods
  [addDetailsToTooltip unrolled 22 addToTooltip for MaLiLib ordinal 21]; `Block.destroy`).
- **Remaining after this slice (not fixed):** 17 NOT APPLIED mixins (listed above; two are mod conditional-mixin
  restrictions); many TweakerMore/Tweakeroo handlers NOT LOADED (unopened features); feature-level behaviour
  (freecam, fly presets, placement restriction, ghost rendering end-to-end, chat history/styled HUD) still not
  verified; helper classes contain minimal approximations. Block models are Java-only with no JSON model loading or
  Rust baked-model feed, geometry is still VoxelShape AABBs, colours are static path-based, special renderer boxes
  are minimal, `ModelBlockRenderer` assumes instance-vs-static, no per-face UV rotation beyond placement, culls are
  conservative. Components/NBT remain partial: score/selector/NBT component contents incomplete;
  `Component.Serializer` JSON/RegistryOps not implemented; `DataComponentType.STREAM_CODEC`/`DataComponentPatch`
  stream codecs no-op; `DataComponentMap` CODEC NbtOps-focused; `ItemStack.MAP_CODEC` still id/count only; snapshot
  block-entity container items still only item id/count/components hash (no damage/NBT); arbitrary NBT preserved
  only for mod-local load/save, not carried from the server; names from the snapshot are plain text. World snapshot:
  entity detail is still minimal (no equipment/vehicle/passengers/velocity/pose/effects/absorption/cooldowns in the
  world entity wire; still generic living/entity classes; players from the player list); block-entity snapshot
  unchanged; 5×5 worst-case payload is near 16 MiB (overflow is logged and keeps the previous snapshot).
  Network/UI: system-chat/tab-list component structure is plain text only (Rust remote stores strings);
  translatable seed/spawn/gamerule parsing is not carried; server-side Servux responses/`servux:hud_metadata` data
  and Carpet TPS/mobcap parsing are unverified end-to-end (client requests are now observed; server mods are owned
  separately); TIS MSPT sync is not loaded; Horizon still maps only the inventory screen to the facade
  (merchant/crafting screens are exercised via `Host::open_screen` 2/3/`Bridge.openScreen`; Rust remote-menu
  mapping is not wired); server recipe-book entries, merchant offers and select-trade packets are not forwarded to
  Java (`ClientRecipeBook` stays empty in game; outbox `ServerboundSelectTradePacket` unsupported);
  `CreativeModeInventoryScreen` tabs/search are still minimal; ItemScroller auto-craft/villager-favorites feature
  behaviour beyond UI/hooks is unverified; `RecipeDisplayEntry` resolution supports ItemStack/Item/Composite
  `SlotDisplay` only.

**Phase-3 continuation slice (verified on Linux 2026-12-25):** six-mod scratch run in
`/tmp/opencode/jh-game-phase3` with the same real jars (MaLiLib 0.24.2, MiniHUD 0.35.2, Litematica 0.22.1,
Tweakeroo 0.24.2, ItemScroller 0.27.2, TweakerMore 3.26.4; scratch dirs are temporary and not committed; no
Mojang files are committed).
- **Build/verification:** `HORIZON_JAVA_HOST_OFFLINE=1 bash java-host/build.sh /tmp/opencode/jh-game-phase3` rc=0
  (10–21 s; javac only pre-existing deprecation/unchecked notes, no new warnings). Rust tests:
  `cargo test --profile fast -p horizon-java-host --lib` **35 passed, 0 failed**;
  `cargo test --profile fast -p horizon-client --lib game::java_host::tests::` **6 passed, 0 failed** (1189
  filtered); `cargo test --profile fast -p horizon-client-render --lib hud::tests::` **57 passed, 0 failed**;
  `cargo test --profile fast -p horizon-client-render --lib ui::tests::` **155 passed, 0 failed, 2 ignored**
  (the earlier `options_fixes.rs:372` lifetime error was fixed by its owner; render tests now run and pass);
  `rustfmt --edition 2024 --check` clean on `crates/horizon-java-host/src/lib.rs` and
  `examples/java_host_smoke.rs` (other touched files formatted by their owners).
- **Smoke (normal and `HORIZON_SMOKE_OPEN_GUI=1`):** both rc=0; 6 real mods loaded. Normal run **0 draw ops**;
  world render unchanged 649 bytes / 1 op (MaLiLib `malilib:pipeline/debug_lines/masa_simple/no_depth/no_cull`,
  `Lines`, line_width 2, 24 vertices); `render view probe: fov=70.00 far=768.00 w=1708 h=960 aspect=1.7792`;
  `draw ops probe ok=true` (`op9=9 op4=4 spriteLen=46 ...`); entities probe unchanged; block entities
  `count=3 types=minecraft:chest,minecraft:sign,mymod:widget`; entity detail probe passes; block-entity payloads
  `ok=true item=minecraft:diamond_sword x1 dmg=7 max=250 name=Blade type=mymod:widget rawFoo=bar rawCount=7`;
  `block render probe ok=true`;
  `block models probe ok=true stoneQuads=6 stoneDirs=true logQuads=6 logUp=minecraft:block/oak_log logWest=minecraft:block/oak_log_top`;
  `block colors probe ok=true desertGrass=BFB755 desertWater=112233 plainsGrass=79C05A waterBlock=112233`;
  `structured text probe ok=true contents=TranslatableContents ... key=multiplayer.player.joined arg0="Steve" arg0Color=#FFAA00 arg0Bold=true color=#FFFF55 extraCount=1 str="Steve joined the game!" plain="Hello"`;
  `recipe/villager probe ok=true`; `recipe book probe ok=true count=1 first=minecraft:dirtx2`; `merchant offers
  probe ok=true offers=2 first=minecraft:cobblestonex4->minecraft:dirtx2`; merchant screen **104** draw ops;
  `select trade probe ok=true index=1` plus outbox `SelectTrade { item: 1 }`; crafting screen **111** draw ops;
  MiniHUD probes below; miss report **EMPTY**; no hook exceptions.
  GUI (`HORIZON_SMOKE_OPEN_GUI=1`) rc=0: `key A+C consumed=false`, `key C consumed=true`, **217 draw ops**, same
  probes/world render/miss report empty, merchant 104, crafting 111.
- **MiniHUD / Servux / Carpet end-to-end smoke:** new `Bridge.enableMiniHud()`/`Bridge.probeMiniHud()`
  reflection probes (no hard references) toggle `RendererToggle.OVERLAY_STRUCTURE_MAIN_TOGGLE`, register the
  structure channel (`DataStorage.registerStructureChannel`), enable `HUD_DATA_SYNC` (`Configs$Generic`) +
  `HudDataManager.registerChannel` and `InfoToggle.MOB_CAPS`, and read `DataStorage` (`getStrucutreCount`,
  `structures` boxes, `servuxServer`, `servuxVersion`), `HudDataManager` (spawn/valid/radius/seed/hudServux/
  version), `DataStorage` TPS (`serverTPS`/`MSPT`, valid, carpet) and `MobCapDataHandler`/`MobCapData`
  (`hasValidData`, `data` current/cap compact string). The smoke uses the real `horizon-server-mods`
  dev-dependency to send `servux:structures` metadata (`metadata_nbt()` type 1) + split structure data
  (`split_structure_data(structure_data_nbt(StructureEntry { id: "minecraft:village_plains", pieces:
  [[10,60,-20,30,70,0]] }))` raw type-2 payloads), and `servux:hud_metadata` type-1 network NBT
  `{name:"hud_data", id:"servux:hud_metadata", version:2, servux:"servux-fabric-1.21.5-0.6.1", spawnPosX:123,
  spawnPosY:64, spawnPosZ:-456, spawnChunkRadius:5, worldSeed:9876543210}`; `probeMiniHud` then prints
  `servuxStruct=1 boxes=10,60,-20,30,70,0 spawn=123,64,-456 spawnValid=true radius=5 seed=9876543210
  seedValid=true hudServux=true hudVersion=servux-fabric-1.21.5-0.6.1`. Carpet footer: the smoke builds
  `horizon_server_mods::loggers::footer_message(&[tps_message(17.5,60.0,50.0),
  mobcaps_message("3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0")])`, converts its public `Piece`s to component JSON
  (colours/styles) and calls `tab_list_json`; MiniHUD parses `tps=17.5 mspt=60.0 tpsValid=true carpet=true
  mobcapValid=true mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`.
  - **Server-side coordination gaps (Phase-4 findings; historical: server source since fixed; later normal
    smoke attempts 6-10 observed the four MiniHUD/Servux/Carpet probes passing with `HUD_VERSION=1`
    (HUD metadata packet type 1 and spawn metadata packet type 3) and the compact `mobcap_line`; GUI smoke and
    MixinAudit runtime were UNRUN at the original Phase-3/4 time, later verified by attempt 10 PASS (GUI smoke
    PASS, MixinAudit 539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED, 301 exported classes; the Phase-4
    MixinAudit 451/2/220/92/0 is history)):**
    - `horizon-server-mods::loggers` / `game/server_mods/loggers.rs::mobcap_line` earlier emitted human-readable
      `Overworld: Monster 3/70, ...`, which did not match MiniHUD's `PATTERN_CARPET_MOBCAPS` compact format
      `3/70,1/10,...`; the client footer path was verified with the compact Carpet string. The server source now
      emits the compact `3/70,1/10,...` format (`loggers.rs` + unit test
      `mobcap_line_emits_compact_carpet_minihud_format`), matching `PATTERN_CARPET_MOBCAPS`; historical: runtime
      MiniHUD smoke after these server fixes was UNRUN at the time, and later normal smoke attempts 6-10
      observed all four MiniHUD/Servux/Carpet probes passing (compact `mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`);
      GUI smoke/MixinAudit runtime were UNRUN at that time, later verified by attempt 10 PASS (GUI smoke PASS;
      MixinAudit 539/20/114/92/0; Phase-4 451/2/220/92/0 is history).
    - The server `servux:hud_metadata` builder earlier sent `version=2` while MiniHUD 0.35.2 expects version 1
      (MiniHUD logged `hudDataChannel: Mis-matched protocol version!` once and still parsed spawn/radius/seed);
      the current server source sends `version=1` (`HUD_VERSION=1`) matching MiniHUD 0.35.2's expectation, and
      the version-2 mismatch warning was historical. Historical: runtime MiniHUD smoke after these server fixes
      was UNRUN at the time; later normal smoke attempts 6-10 observed the four MiniHUD/Servux/Carpet
      probes passing with `HUD_VERSION=1` (metadata types 1 and 3; `hudVersion=servux-fabric-1.21.5-0.6.1`); GUI
      smoke/MixinAudit runtime were UNRUN at that time, later verified by attempt 10 PASS (GUI smoke PASS;
      MixinAudit 539/20/114/92/0; Phase-4 451/2/220/92/0 is history).
    - MiniHUD 0.35.2 ignores Servux `hud_metadata` logger types 7/8 (`Loggers` tps/mob_caps in metadata); TIS
      MSPT custom sync is not loaded; Carpet TPS/MSPT via the tab-list footer is parsed instead. The server still
      advertises/supports tps/mob_caps metadata and logger payloads (logger metadata/payload types 7/8 are
      supported/advertised server-side), but the 0.35.2 client lacks 7/8 handling; historical: runtime MiniHUD
      smoke was UNRUN at the time, and later normal smoke attempts 6-10 observed the four
      MiniHUD/Servux/Carpet probes passing (MiniHUD 0.35.2 gets TPS/MSPT/mobcaps from the Carpet tab-list footer
      only); GUI smoke/MixinAudit runtime were UNRUN at that time, later verified by attempt 10 PASS (GUI smoke
      PASS; MixinAudit 539/20/114/92/0; Phase-4 451/2/220/92/0 is history).
- **MixinAudit final (765 rows, GUI export, 0 FAILED):** **434 APPLIED / 2 NA / 237 NL / 92 TARGET CLASS NOT IN
  FACADE / 0 FAILED**; per mod: Tweakeroo 115/0/45; TweakerMore (`tweakermore-v3.26.4-mc1.21.5`) 114 APPLIED /
  2 NA / 95 NL + 92 TNF; MaLiLib 50/0/8; MiniHUD 44/0/24; ItemScroller 40/0/0; Litematica 35/0/14;
  fabric-networking-api-v1 28/0/20; fabric-command-api-v2 4/0/4; fabric-resource-loader-v0 4/0/27. That is
  **+15 APPLIED / −15 NA vs the earlier 2026-12-25 baseline (419/17/237/92/0)**, zero regressions; 196 exported
  classes; audit logs/TSV in `/tmp/opencode/jh-mixin-audit-p3.tsv`, `/tmp/opencode/jh-audit-work-p3`,
  `/tmp/opencode/jh-audit-run-p3`.
  - 15 of the 17 NOT APPLIED rows were closed by adding hand-written facade classes/call sites:
    `MinecraftServer` (`initServer`/`runServer`/`buildServerStatus`/`prepareLevels` square/`configurePackRepository`
    `List.contains`), `ServerLevel.advanceWeatherCycle` (`setRaining`), `ServerConfigurationPacketListenerImpl`
    (`startConfiguration` `SynchronizeRegistriesTask`/`handleConfigurationFinished` `decorator`),
    `ClientHandshakePacketListenerImpl.handleCustomQuery` (`Consumer.accept`), `BeaconBlockEntity.tick`
    (`updateBase` + `levels` field), `ConduitBlockEntity.clientTick` (`updateHunting`), `ChunkBorderRenderer.render`
    (two 16 constants + two `ClientLevel.getMaxY`), `LightTexture.updateLightTexture` (`LocalPlayer`/
    `LivingEntity.getEffectBlendFactor` call). None of the 17 were server-only (server/login/configuration
    target classes loaded and were audited in the GUI smoke).
  - Remaining 2 NOT APPLIED are TweakerMore conditional-mixin restrictions and are not facade-fixable:
    `schematicProPlace` `ClientPlayerInteractionManagerMixin` (`MultiPlayerGameMode.useItemOn` HEAD; conditional
    conflict restriction) and `ofUnlockF3FpsLimit` `DebugHudMixin` (`DebugScreenOverlay.render` TAIL; requires
    OptiFabric).
- **Implemented features/files:**
  - **World snapshot v6** (`crates/horizon-java-host/src/wire.rs`,
    `crates/horizon-client/src/game/java_host.rs`, `java-host/facade/dev/horizon/facade/HorizonWorld.java`):
    entities now carry velocity (3×f64), pose code (0..=17 mapped by Java to `Pose`), absorption, vehicle id
    (-1 none), passenger ids (cap 64), active effects (id/amplifier/duration/flags ambient/visible/show_icon,
    cap 64) and six equipment slots (mainhand/offhand/feet/legs/chest/head; extended item records). Sources:
    player `PlayerMotion` velocity/pose/absorption/riding/potions effects/inventory+offhand+armor; mob
    velocity/pose/absorption/mount/rider/extra.effects/equipment_stacks; vehicle/passenger linking among
    collected entities (including self riding). Java `Entity` gained vehicle/passenger APIs (`getVehicle`,
    `getPassengers`, `getFirstPassenger`, `isVehicle`, `isPassenger`, `getRootVehicle`,
    `getIndirectPassengers`, `hasPassenger`), `LivingEntity` gained absorption/equipment/effects APIs
    (`getActiveEffects`, `getEffect`, `hasEffect`, `getItemBySlot`, `getArmorSlots`, etc.), a new hand-written
    `MobEffectInstance`, and `Player` equipment getters fall back to snapshot equipment when its own inventory
    slot is empty (remote players). Entity wire is v6; poses map via wire codes (standing/crouching/swimming/
    fall_flying/sleeping/spin_attack/dying/long_jumping/sitting/roaring/sniffing/emerging/digging/sliding/
    shooting/inhaling/croaking/using_tongue). Container/lectern/equipment item records are extended
    (`WorldItemStack` adds damage, max_damage and optional network-NBT bytes of the item's
    `{id,count,components}` compound; `Wire` item NBT is encoded with `horizon_world::nbt::write_network`);
    Java `HorizonWorld.readPayloadItem` parses network NBT into `ItemStack.parse`, falls back to wire fields
    (damage/max_damage/components) and fills wire max_damage/components when NBT lacks them; new
    `HorizonNbt.readNetworkNbt` decodes network NBT tags 0..12 strictly (big-endian, modified UTF-8, bounds),
    rejecting malformed input. Block-entity payload version is 2; new payload kind 8 `RawNbt`
    `[8,2,u16 len,network NBT]` loads arbitrary NBT into `BlockEntity` raw backing (`loadWithComponents`);
    Rust emits `RawNbt` for `BlockEntity::Mod` (`mymod:*` block entities; its saved compound), fallback Empty,
    and payload kind 8 allows unknown types. Java `HorizonWorld` applies it; `saveWithFullMetadata` preserves
    unknown keys (smoke verified `Foo=bar`, `Count=7`). Caveat: raw NBT for vanilla modelled block entities is
    still dropped by `remote_block_entity_data` in `remote.rs` (only mod block entities carry raw NBT).
  - **Baked block-model feed + block colours:** new `Bridge.setBlockModels(byte[])`/`Host::set_block_models`,
    parallel to `setSprites`: LE `i32 model_count`; per model `u16 key + UTF-8 key`, `u16 quad_count`; per quad
    `u16 sprite + UTF-8 sprite`, `i8 tint_index`, `i8 cull`, `i8 facing`, `u8 shade`, 4 × (`f32 x,y,z,u,v`).
    Key is `block_model_key(id, sorted properties)` = id or `id[k=v,...]`. Rust (`java_host.rs`) resolves each
    snapshot palette state (skipping air/water/lava/bubble_column) via `BlockRegistry::resolve`, calls
    `render.model_catalog.collect_seeded(state_id, 42)` (`StateModels` baked from JSON/blockstates), maps each
    `BakedFace` to `JavaModelQuad` using `pack.layer_names` sprite ids (re-adds `minecraft:` if absent),
    `quad.{tint_index,cull,facing,shade,positions,uv}`, caps models at 4096 quads / 4 MiB blob, logs once on
    overflow; keyed by `(render generation, palette hash, atlas revision)` and resent after resource
    reload/revision. New `HorizonModels` Java parser (strict; malformed keeps the previous table, version bumps),
    `HorizonBlockModel` builds fed quads (per-quad sprite via `TextureAtlasSprite.horizon$of`, tint index,
    cull/facing grouping, shade; no VoxelShape fallback when fed; VoxelShape AABB fallback remains for unfed
    states; liquids keep `LiquidBlockRenderer`), and `BlockModelShaper` clears its per-state cache when
    `HorizonModels.version()` changes. Smoke verified fed stone (6 cull quads) and `oak_log[axis=x]` (6 quads;
    up/other sides `minecraft:block/oak_log`, west/east `minecraft:block/oak_log_top`) with `block render probe
    ok=true` and the `block models probe` line above. Biome colour feed: new
    `Bridge.setBiomeColors(String[] ids, int[] colors)`/`Host::set_biome_colors` with 3 packed `0xRRGGBB` per
    biome id (grass, foliage, water) from Rust `Biomes` (`BiomeInfo.grass/foliage/water`) for the snapshot biome
    palette; `HorizonBiomes` stores/applies colours to existing/new `Biome`; `Biome` has fed colour getters;
    `BlockColors` resolves biome-aware tints (water, grass_block tintIndex 0, grass family, spruce/birch fixed,
    leaves/vine foliage, leaf_litter dry foliage, lily pad; falls back to default constants via
    `HorizonWorld.getBiome` when the level lacks a biome); `LiquidBlockRenderer` uses the biome water colour at
    the position when available. Smoke fed plains grass `79C05A`, desert grass `BFB755`, water `112233` (exact
    probe line above). Special renderers remain minimal boxes; `neoforge_data.color` is not carried; per-biome
    grass modifiers (dark forest/swamp) are not applied in Java (base `BiomeInfo` colours only).
  - **Structured text components:** `Remote` now stores JSON text components alongside plain text for tab-list
    header/footer (`java_tab_header_json`/`java_tab_footer_json`) and system chat (`java_system_chat:
    VecDeque<(plain, json, overlay)>`) using `horizon_client::scoreboard::tag_to_json`; `java_host.rs` calls new
    `Host::tab_list_json`/`system_chat_json` when JSON is present, else the legacy plain hooks. New
    `Bridge.tabListJson`/`systemChatJson` + `HorizonComponents.parseJson` (Gson): parses `text`, `translate` +
    `with`/`fallback`, `score`, `selector`, `keybind`, `nbt`, `extra` and styles (named colours + `#RRGGBB`,
    bold/italic/underlined/strikethrough/obfuscated); preserves real `TranslatableContents`/`PlainTextContents`
    (`getString()` resolves args/extra); never throws, falls back to a literal. Smoke verified the exact
    `structured text probe` line above. Caveats: click/hover events are ignored; HUD styled text is still
    flattened (world styled text op 4 stays as before).
  - **Remote menu / recipe / merchant / outbox wiring:** `java_host_world` maps Horizon's remote menu to facade
    screens: `inventory` -> kind 1, `minecraft:merchant` -> kind 2, `minecraft:crafting` -> kind 3 (else
    closes); `java_host_input` accepts input for any non-zero facade screen; existing `Host::open_screen` still
    supports 1/2/3 for smoke/tests. Rust captures server `RecipeBookAdd`/`RecipeBookRemove` into
    `Remote.java_recipes: Vec<wire::JavaRecipe>` + version (converted from protocol `RecipeDisplay`/`SlotDisplay`:
    shaped/shapeless/furnace, stonecutter/smithing as shapeless, item ids via `to_stack`; `RecipeBookAdd{replace}`
    clears; login/reconfigure clear; version bumped on change). `Host::set_recipes`/`Bridge.setRecipes` parse and
    create `RecipeDisplayEntry` (`ShapedCraftingRecipeDisplay`/`ShapelessCraftingRecipeDisplay`/
    `FurnaceRecipeDisplay`, `RecipeDisplayId`, `RecipeBookCategory`, `Ingredient` requirements);
    `Bridge.joinWorld` now constructs `LocalPlayer` with a real `ClientRecipeBook` (`LocalPlayer` getter used),
    `setRecipes` clears/adds; staged before join; `ClientRecipeBook` gained `horizon$knownCount`/
    `horizon$firstEntry`/`horizon$knownEntries` (smoke
    `recipe book probe ok=true count=1 first=minecraft:dirtx2`). Merchant offers:
    `Host::set_merchant_offers`/`Bridge.setMerchantOffers` decode wire offers (`JavaMerchantOffer`: cost A,
    optional cost B, result, uses/max uses/reward exp/special price diff/demand/price multiplier/xp), build
    `MerchantOffers` directly (`ItemCost`/`MerchantOffer`) and update an open `MerchantMenu`; Rust builds them
    from `station.merchant.session.offers` and sends when the open merchant menu/offers hash changes;
    `Bridge.openScreen(2)` uses the staged `HorizonMerchant` (fallback `SampleMerchant`); smoke
    `merchant offers probe ok=true offers=2 first=minecraft:cobblestonex4->minecraft:dirtx2`, merchant screen
    104 draw ops, crafting 111. Outbox: new ops `SelectTrade { item }` (op 5 `[5,i32]`) and `PlaceRecipe
    { container, recipe, use_max }` (op 6 `[6,i32,i32,u8]`), hand-written `ServerboundSelectTradePacket`/
    `ServerboundPlaceRecipePacket`; `MerchantMenu.tryMoveItems` sends SelectTrade via connection;
    `MultiPlayerGameMode.handlePlaceRecipe` sends PlaceRecipe; Rust `java_host_outbox` sends
    `Serverbound::SelectTrade` (sets `session.selection_hint`) / `Serverbound::PlaceRecipe` when remote (smoke
    `select trade probe ok=true index=1` and outbox `SelectTrade { item: 1 }`).
  - **ProjectileUtil / entity pick:** new hand-written
    `net/minecraft/world/entity/projectile/ProjectileUtil.getEntityHitResult(Entity, Vec3, Vec3, AABB, Predicate,
    double)` (real ray-AABB nearest entity hit over `Level.getEntities`, 0.3 expansion, tie-break by entity id,
    respects `maxDistanceSq`); `GameRenderer.pick` entity pick is now enabled by default
    (`-Dhorizon.facade.entityPick=false` opt-out). Entity rendering itself is still native Horizon; Java
    `EntityRenderer`/`EntityRenderDispatcher` render matrices remain facade stubs, so mod entity-render hooks do
    not draw geometry.
  - **Files changed (Phase 3):** Rust: `crates/horizon-java-host/src/{wire.rs,lib.rs}`,
    `crates/horizon-java-host/Cargo.toml` (dev-deps `horizon-server-mods`, `serde_json`),
    `crates/horizon-java-host/examples/java_host_smoke.rs`, `crates/horizon-client/src/game/{java_host.rs,remote.rs}`,
    `Cargo.lock` (dev-dep entries only). Java facade added: `dev/horizon/facade/{HorizonComponents,HorizonModels,
    HorizonRecipes}.java`, `net/minecraft/world/effect/MobEffectInstance.java`,
    `net/minecraft/world/level/block/entity/ConduitBlockEntity.java`,
    `net/minecraft/network/protocol/game/{ServerboundSelectTradePacket,ServerboundPlaceRecipePacket}.java`,
    `net/minecraft/world/entity/projectile/ProjectileUtil.java`, `net/minecraft/server/level/ServerLevel.java`,
    `net/minecraft/server/network/ServerConfigurationPacketListenerImpl.java`,
    `net/minecraft/client/multiplayer/ClientHandshakePacketListenerImpl.java`,
    `net/minecraft/client/renderer/debug/ChunkBorderRenderer.java`. Java facade modified:
    `dev/horizon/facade/{HorizonWorld,HorizonNbt,Bridge,HorizonBlockModel,HorizonBiomes,Outbox}.java`,
    `net/minecraft/world/entity/{Entity,LivingEntity}.java`, `net/minecraft/world/entity/player/Player.java`,
    `net/minecraft/world/level/biome/Biome.java`, `net/minecraft/client/color/block/BlockColors.java`,
    `net/minecraft/client/renderer/block/{BlockModelShaper,LiquidBlockRenderer}.java`,
    `net/minecraft/client/renderer/{GameRenderer,LightTexture}.java`,
    `net/minecraft/world/level/block/entity/BeaconBlockEntity.java`, `net/minecraft/server/MinecraftServer.java`,
    `net/minecraft/world/inventory/MerchantMenu.java`,
    `net/minecraft/client/multiplayer/MultiPlayerGameMode.java`, `net/minecraft/client/ClientRecipeBook.java`
    (existing `HorizonItems` etc. unchanged in this slice).
- **Remaining after this slice (not fixed):** entity wire still uses generic living/entity facade classes (no
  per-mob subclasses; players from the player list); snapshot names are plain text; item component
  score/selector/NBT contents are incomplete; `Component.Serializer` JSON/RegistryOps is still not implemented
  (new `HorizonComponents` handles component JSON separately); synthetic effect holders wrap a stub `MobEffect`
  (id/flags/duration/amplifier work; category/colour/attribute are defaults). Raw NBT from the server is carried
  for mod block entities (`RawNbt` kind 8) and item `{id,count,components}` NBT; vanilla modelled block
  entities' raw NBT is still dropped by `remote_block_entity_data` in `remote.rs`; the block-entity snapshot is
  read-only and out-of-region reads return air. Block-model feed: Java uses deterministic
  `StateModels.collect_seeded(state, 42)` variant/multipart selection per state (no per-position random
  variants), excludes liquids/air, skips `neoforge_data.color`; block colours use base biome colours without
  grass modifiers/noise blending; special renderer/Fluid/special boxes remain minimal; the JSON/baked feed is
  Rust-generated from `StateModels` (not runtime JSON model loading in Java); the `ModelBlockRenderer`
  instance-vs-static caveat remains; entity render matrices/`EntityRenderer` are still stubs (Horizon natively
  renders entities). MiniHUD/Servux/Carpet: the server source now uses `servux:hud_metadata` `HUD_VERSION=1`
  (sent for HUD metadata packet type 1 and spawn metadata packet type 3) and the compact `mobcap_line`
  (static/unit-test confirmed; historical Phase-3/4 annotation: runtime MiniHUD smoke after these server fixes
  was UNRUN at the time, and later normal smoke attempts 6-10 observed the four
  MiniHUD/Servux/Carpet probes passing; GUI smoke/MixinAudit runtime were UNRUN at that time, later verified by
  attempt 10 PASS (GUI smoke PASS; MixinAudit 539/20/114/92/0; Phase-4 451/2/220/92/0 is history);
  MiniHUD 0.35.2 still ignores Servux logger types 7/8
  (its packet enum lacks them; the server supports/advertises logger types 7/8) and has no TIS MSPT custom sync;
  Carpet TPS/MSPT via the tab-list footer is verified. Remote UI: only
  inventory/merchant/crafting screens are mapped to the facade (other menus still close it); recipe-book
  settings/ghost-placement protocol is not forwarded; the `PlaceRecipe` outbox op exists and
  `handlePlaceRecipe` sends it, but facade recipe-book click placement/ghost UI wiring is still limited;
  `CreativeModeInventoryScreen` tabs/search are still minimal; ItemScroller auto-craft/villager-favourites
  feature behaviour beyond UI/hooks is unverified. Two TweakerMore conditional-mixin restrictions remain NOT
  APPLIED (need OptiFabric/conflict); many TweakerMore/Tweakeroo handlers are NOT LOADED (unopened features);
  feature-level behaviour (freecam, fly presets, ghost rendering end-to-end, chat history/styled HUD) is still
  unverified; HUD styled text is flattened; click/hover events are ignored in `HorizonComponents`.

**Phase-4 continuation slice (verified on Linux 2026-12-25):** six-mod scratch run in
`/tmp/opencode/jh-game-phase4-eEDlkH` with the same real jars (MaLiLib 0.24.2, MiniHUD 0.35.2, Litematica 0.22.1,
Tweakeroo 0.24.2, ItemScroller 0.27.2, TweakerMore 3.26.4; scratch dirs are temporary and not committed; no
Mojang files are committed).
- **Build/verification:** `HORIZON_JAVA_HOST_OFFLINE=1 bash java-host/build.sh <scratch>` rc=0 (~10 s; closure
  rounds 5; classes copied=556 stubbed=1328 hw merged=385 hw new=92, jar entries 1979; 7 facadegen WARNs: the 6
  pre-existing `Util$OS`, `ChunkPos.<clinit>` folded 12, `LevelChunk$EntityCreationType`, `Minecraft$GameLoadCookie`,
  `LayerLightSectionStorage$SectionType`, `Holder$Kind`, plus the new `ClientboundPlayerInfoUpdatePacket$Action:
  hand-written version ignored, the class is copied from vanilla`). Rust tests (fast profile,
  `CARGO_TARGET_DIR=/home/carl/horizon-1.21.5-data/target RUST_MIN_STACK=268435456 CARGO_INCREMENTAL=0`):
  `cargo test --profile fast -p horizon-java-host --lib` **44 passed, 0 failed** (up from 35; new wire tests
  cover the player list, recipe-book settings/ghost recipe/outbox ops 7/8 and styled HUD op 10);
  `cargo test --profile fast -p horizon-client --lib game::java_host::tests::` **7 passed, 0 failed** (1203
  filtered); `horizon-client-render --lib hud::tests::` **57 passed** and `ui::tests::` **154 passed, 1 unrelated
  failure (`options_ui::tests::exclusive_fullscreen_and_its_tooltips_follow_the_option`, `options.off` vs `Off`;
  `options_ui.rs` was edited later today by another owner; Phase-3 log had 155 passing; with that test skipped:
  154 passed, 2 ignored)** (the 2 ignored are the language-data tests);
  `horizon-assets --lib blockstate::choice::tests` **1 passed** (new
  `entries_report_single_weight_zero_and_weighted_prefix_differences`) and `horizon-client-render --lib
  models::catalog::tests::` **4 passed** (new
  `state_choice_reports_single_zero_weight_weighted_and_multipart_parts`); `java_host_smoke` example builds;
  `rustfmt --edition 2024 --check` clean on the owned/shared Rust files (no diffs).
- **Smoke (normal and `HORIZON_SMOKE_OPEN_GUI=1`):** both rc=0; 6 real mods / 15 incl. dependencies; boot ~2.27 s
  (facade ready 2240 ms). Normal run 4 HUD draw ops (2 fills plus `Steve joined the game`/`Test`); GUI run **217
  draw ops** (`A+C` consumed=false, `C` consumed=true). World render unchanged 649 bytes / 1 op (MaLiLib
  `debug_lines`, `Lines`, 24 vertices). Miss report **EMPTY** in both; no hook exceptions or panics; only benign
  first-run missing-config warnings for Tweakeroo/ItemScroller plus one MiniHUD `hudDataChannel: Mis-matched
  protocol version!` warning from the version-2 test payload. Merchant screen 104 draw ops, crafting 126 (was
  111; ghost recipe/list), creative 33; heap ~71/64 MB, 9186/9257 classes. Probes (normal and GUI identical):
  - `block model variants probe: ok=true grassPartsOk=true grassSprites=2 grassWeighted=true modelTable=true
    color=80FF0000 vertexColor=80FF0000 fenceParts=2 fenceQuads=12 posSeed=125814392094038
    posSeedOther=-130590769065776`
  - `biome modifiers probe: ok=true dark=507A32 darkExpected=507A32 swampHits=6013 baseHits=7911 plains=79C05A
    temp=0.25`
  - `advanced components probe: ok=true click=true hover=true insertion=true font=true roundtrip=true
    serializer=true score=true selector=true nbt=true nbtPath=true itemScore=true itemSelector=true itemNbt=true
    beStyle=true serDetail=-`
  - `player list probe: ok=true online=2 listed=2 tester=true spec=true color=FFAA00`
  - `styled hud probe: ok=true op=10 runs=1 flags=1 style=33 rgb=FF5555 text=Hi`
  - `chat history probe: ok=true count=3 last=Hello drawn=true`
  - `entity subclasses probe: ok=true pig=true zombie=true player=true base=true rng=true rngLong=true cam=true
    disp=true`
  - `recipe book flow probe: ok=true open=true filtering=false ghostPkt=true ghostSlots=2 clicked=true last=7`
    plus outbox `PlaceRecipe { container: 0, recipe: 7, use_max: false }` and `RecipeBookChangeSettings {
    book_type: 0, open: true, filtering: false }`
  - `creative search probe: ok=true all=4 diamond=1 blocks=3 tabs=5`
  - `tweakeroo features probe: ok=true freecam=true fly=true flySpeed=0.050 chat=true placement=true
    tweakeroo=true`; `item scroller features probe: ok=true recipeStorage=true villagerStorage=true`
  - `block render probe: ok=true ... batchVerts=24 liquidVerts=16 specialVerts=72`
  - MiniHUD/Servux/Carpet probes unchanged and pass: structures `servuxStruct=1 boxes=10,60,-20,30,70,0`; HUD
    metadata spawn/radius/seed valid (version-mismatch warning as before); Carpet footer `tps=17.5 mspt=60.0
    tpsValid=true carpet=true mobcapValid=true mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`.
- **MixinAudit final (765 rows, GUI export with `-Dmixin.debug.export=true`; 207 exported classes; 0 FAILED, 0
  regressions):** **451 APPLIED / 2 NOT APPLIED / 220 NOT LOADED (43 + 177 class-never-loaded) / 92 TARGET CLASS
  NOT IN FACADE** = **+17 APPLIED / −17 NOT LOADED vs Phase 3 (434/2/237/92/0)**. Per mod: Tweakeroo 115/0/45;
  TweakerMore 126/2/83 + 92 TNF; MaLiLib 54/0/4; MiniHUD 45/0/23; ItemScroller 40/0/0; Litematica 35/0/14;
  fabric-networking-api-v1 28/0/20; fabric-command-api-v2 4/0/4; fabric-resource-loader-v0 4/0/27. Audit
  artifacts: `/tmp/opencode/jh-mixin-audit-p4.tsv`, `/tmp/opencode/jh-mixin-audit-p4-summary.log`,
  `/tmp/opencode/jh-audit-work-p4`, `/tmp/opencode/jh-audit-run-p4`, `/tmp/opencode/jh-audit-smoke-p4-gui.log`.
  - 17 newly APPLIED: MaLiLib `IMixinAbstractHorseEntity`/`MixinAbstractHorseEntity` (`AbstractHorse.inventory`/
    `createInventory`), `IMixinPiglinEntity`/`MixinPiglinEntity` (`Piglin.inventory`/`<init>`); MiniHUD
    `IMixinSkeletonEntity` (`Skeleton.conversionTime`); TweakerMore `EntitySelectorAccessor` (9 fields + 2 invokers
    on `EntitySelector`) and `BasicInventoryAccessor` (`SimpleContainer.items`).
  - 7 already-applied rows gained merged handler counts: Litematica `handleSystemChat` ×2, `renderEntities` ×5,
    `renderBlockEntities` ×4; MiniHUD `handleSystemChat`/`handleTabListCustomisation`/`handleSetTime`/
    `handleSetSpawn` ×2.
  - The 2 remaining NOT APPLIED are TweakerMore conditional-mixin restrictions: `schematicProPlace` `useItemOn`
    HEAD and `ofUnlockF3FpsLimit` `DebugScreenOverlay.render` TAIL (need OptiFabric/conflict).
- **Implemented features/files:**
  - **World snapshot v7, raw block-entity NBT and per-mob entity classes:** `WorldEntity.name_json` carries
    component JSON after `name` (player tab-list display names from `Remote.tab_players`); new block-entity
    payload kind 9 `RawNbtWithPayload` `[9,2,raw_len,raw NBT, inner payload]`. Rust
    `Remote.java_block_entity_nbt`/version map captures full network NBT (`id`/`x`/`y`/`z`) in
    `remote_block_entity_data` for vanilla modelled block entities and mod merge updates (cleared on
    chunk/dimension/login; the signature includes the version); `wire_block_entity_data` wraps the existing
    compact payload with raw NBT; Java `HorizonWorld` loads raw NBT then applies the inner payload; the smoke
    chest uses the wrapper. Hand-written per-mob entity hierarchy plus a new `HorizonEntityFactory`
    (`Mob`/`PathfinderMob`/`AgeableMob`/`Animal`/`TamableAnimal`/`Monster`/`AbstractSkeleton`/`Skeleton`/
    `AbstractPiglin`/`Piglin`/`Warden`/`Zombie`/`ZombieVillager`/`AbstractVillager`/`Villager`/`AbstractHorse`/
    `Horse`/`Llama`/`AbstractChestedHorse`/`Cow`/`MushroomCow`/`Sheep`/`Pig`/`Chicken`/`Rabbit`/`Fox`/`Panda`/
    `Parrot`/`ShoulderRidingEntity`/`Wolf`/`Cat`/`Axolotl`/`Frog`/`Dolphin`/`WaterAnimal`/`AbstractFish`/
    `AbstractSchoolingFish`/`Salmon`/`TropicalFish`/`ArmorStand`/`HangingEntity`/`Painting`/`ItemFrame`/
    `BlockAttachedEntity`/`LeashFenceKnotEntity`/`ItemEntity`/`ExperienceOrb`/`FallingBlockEntity`/`Display`/
    `VehicleEntity`/`AbstractBoat`/`AbstractChestBoat`/`Boat`/`AbstractMinecart`/`AbstractMinecartContainer`/
    `Minecart`/`MinecartChest`/`MinecartHopper`; `AbstractPiglin` in vanilla's `monster.piglin` package),
    `EntityType.horizon$configure` baseClass mapping and `HorizonWorld.buildEntity` factory. `LegacyRandomSource`
    vanilla seeding/positional factory (`HorizonPositionalRandomFactory` matches Rust `position_seed`).
    Renderer/dispatcher additions: `EntityRenderDispatcher.prepare`/`getPackedLightCoords`/`getItemInHandRenderer`/
    `cameraOrientation`/`setLevel`/`distanceToSqr`, `BlockEntityRenderDispatcher.onResourceManagerReload`,
    `LevelRenderer.renderEntities`/`renderBlockEntities` dispatch under `worldRenderActive`,
    `GameRenderer.setRenderHand`, `Minecraft.smartCull`, `LevelRenderer.setSectionDirty*`, `Camera.setEntity`,
    and `Player.getStats` moved to `LocalPlayer`.
  - **Components:** `HorizonComponents` now uses `ComponentSerialization.CODEC` + `JsonOps` for non-legacy JSON and
    keeps the manual parser for legacy `clickEvent`/`hoverEvent`; supports all click actions, hover
    `ShowText`/`ShowItem`/`ShowEntity`, insertion, font, score/selector, and full `NbtContents` via
    Block/Entity/Storage data sources; adds `toJson`/`fromJson`. New hand-written `DelegatingOps`/`RegistryOps`,
    `RegistryAccess.createSerializationContext` and a proxy case make vanilla
    `Component.Serializer.toJson/fromJson(..., RegistryAccess.EMPTY)` work; item custom-name/`HorizonNbt`
    round-trip score/selector/NBT/click-hover. Minimal `EntitySelectorParser`/`EntitySelector`,
    `NbtPathArgument`/`NbtPath`, `LocalPlayer.getStats` remove the final miss-report entries.
  - **Models, colours and special/liquid renderers:** model feed v2 (baked-model table + per-state
    Single/Weighted/Multipart choices; `neoforge_data.color` carried as `JavaModelQuad.color` and folded into
    BakedQuad vertex colour; per-position seeding `HorizonBlockModel.horizon$positionSeed`); Java `HorizonModels`
    v2 parser; `HorizonBlockModel` implements Rust-matching weighted/multipart selection (`nextLong`/`setSeed`/
    `nextInt`); shared edits in `horizon-assets/src/blockstate/choice.rs` (`Choice::entries`,
    `CompiledChoices::variant_entries`/`multipart_entries`) and `horizon-client-render/src/models/catalog.rs`
    (`StateChoice`, `StateModels::choice`). Biome climate feed (`Bridge.setBiomeClimate`/`Host::set_biome_climate`:
    grass modifier code, temperature, downfall from `BiomeInfo`), `Biome` dark_forest/swamp modifiers with
    `BIOME_INFO_NOISE` (`PerlinSimplexNoise`/`SimplexNoise` ported from Rust 1.21.5 noise) and fed base
    temperature. Special renderer multi-box geometry (chests base/lid/latch, beacon base+core, conduit, pot,
    banners, signs/hanging signs, shulker base/lid, bed+pillow, heads/hat); `LiquidBlockRenderer` per-corner
    heights for top/sides.
  - **UI, protocol and features:** player-list wire (`JavaPlayerInfo`, `encode/decode_player_list`), Remote
    `tab_players`/`listed` -> `Host::set_player_list` -> Java `Bridge.setPlayerList` ->
    `ClientboundPlayerInfoUpdatePacket`/`PlayerInfo`/`handlePlayerInfoRemove`/getters; recipe-book settings
    (`encode_recipe_book_settings`, Remote capture from `RecipeBookSettings`, `Bridge.setRecipeBookSettings`),
    ghost recipe (`encode/decode_ghost_recipe`, Remote converted from `PlaceGhostRecipe.display`,
    `Bridge.setGhostRecipe` -> `ClientPacketListener.handlePlaceRecipe` -> `RecipeBookComponent.fillGhostRecipe`/
    `GhostSlots`), and outbox ops 7/8 (`RecipeBookChangeSettings`/`RecipeBookSeenRecipe` -> serverbound packets).
    `RecipeBookComponent` clickable 2×5 list + ghost render + `sendUpdateSettings`, `AbstractRecipeBookScreen`
    hook, `GhostSlots` render, `MerchantMenu.setSelectionHint`, `CraftingMenu`/`InventoryMenu` book type;
    `CreativeModeInventoryScreen` tabs/search filtering/render/mouse/scroll/char with
    `HorizonItems.horizon$setRegistry` populated by `Bridge.setItems`, `Bridge.openScreen(4)`. `ChatComponent`
    stored history/render, `ChatScreen` minimal, `ClientPacketListener.handleSystemChat`/tab-list/time/spawn
    state. Styled HUD text op 10 (`DrawList.TEXT_STYLED`, style runs, background) + Rust `DrawOp::TextStyled`
    decode + `HudBatch::text_styled` rendering + Java `Font`/`GuiGraphics` preserving
    Component/FormattedCharSequence styles in HUD. Probes `probePlayerList`, `probeRecipeBookFlow`,
    `probeStyledHud`, `probeChatHistory`, `probeCreativeSearch`, `probeTweakerooFeatures`,
    `probeItemScrollerFeatures`, `probeAdvancedComponents`, `probeBlockModelVariants`, `probeBiomeModifiers`,
    `probeEntitySubclasses`; Tweakeroo freecam/fly-speed/chat-timestamp/placement toggles and ItemScroller feature
    singletons exercised via reflection probes.
  - **Server coordination findings (MiniHUD 0.35.2):** MiniHUD 0.35.2 has no TIS MSPT integration and does not
    implement Servux `hud_metadata` logger types 7/8 (its `ServuxHudPacket.Type` lacks them); TPS/MSPT/mobcaps
    come from the Carpet tab-list footer only; it expects `hud_metadata` version 1 (`Mis-matched protocol
    version!` warning with the server's version 2 at the time) and the compact Carpet mobcap string. The
    server-side items were subsequently fixed in source: `mobcap_line` now emits the compact `3/70,1/10,...`
    format, `HUD_VERSION=1`, and logger metadata/payloads for types 7/8 are supported and advertised; historical:
    runtime MiniHUD smoke after these server fixes was UNRUN at the time, and later normal smoke attempts 6-10
    observed the four MiniHUD/Servux/Carpet probes passing with `HUD_VERSION=1` (metadata types 1 and 3)
    and the compact `mobcap_line`; GUI smoke/MixinAudit runtime were UNRUN at that time, later verified by
    attempt 10 PASS (GUI smoke PASS; MixinAudit 539/20/114/92/0; Phase-4 451/2/220/92/0 is history).
  - **Files changed (Phase 4):** Rust: `crates/horizon-java-host/src/{wire.rs,lib.rs}`,
    `crates/horizon-java-host/examples/java_host_smoke.rs`, `crates/horizon-client/src/game/{java_host.rs,remote.rs}`,
    `crates/horizon-client-render/src/hud.rs`; shared edits `crates/horizon-assets/src/blockstate/choice.rs`
    (`Choice::entries`, `CompiledChoices::variant_entries`/`multipart_entries`) and
    `crates/horizon-client-render/src/models/catalog.rs` (`StateChoice`, `StateModels::choice`). Java facade added:
    `dev/horizon/facade/HorizonEntityFactory.java`, the per-mob entity hierarchy under
    `net/minecraft/world/entity/` (classes listed above; `AbstractPiglin` under `monster/piglin/`), serialization
    ops (`DelegatingOps`/`RegistryOps`), `EntitySelectorParser`/`EntitySelector`, `NbtPathArgument`/`NbtPath`, and
    the player-list/recipe-book/ghost-recipe packet classes (`ClientboundPlayerInfoUpdatePacket`, `PlayerInfo`,
    `ClientboundPlayerInfoRemovePacket`, `ClientboundRecipeBookSettingsPacket`, `ClientboundPlaceGhostRecipePacket`,
    `ServerboundRecipeBookChangeSettingsPacket`, `ServerboundRecipeBookSeenRecipePacket`); updated facade:
    `HorizonWorld` (`VERSION 7`, kind 9 loader, `buildEntity`), `HorizonComponents`, `HorizonModels`/
    `HorizonBlockModel`, `HorizonBiomes`/`Biome`, `Bridge`, `HorizonItems`, `DrawList` (`TEXT_STYLED` op 10),
    `Outbox`, `Font`/`GuiGraphics`, `RecipeBookComponent`/`AbstractRecipeBookScreen`/`GhostSlots`, `MerchantMenu`/
    `CraftingMenu`/`InventoryMenu`, `CreativeModeInventoryScreen`, `ChatComponent`/`ChatScreen`,
    `ClientPacketListener`, `EntityRenderDispatcher`/`BlockEntityRenderDispatcher`/`LevelRenderer`/`GameRenderer`/
    `Minecraft`/`Camera`, `Player`/`LocalPlayer`, `LegacyRandomSource`; removed stale comment-only
    `java-host/facade/net/minecraft/world/entity/AgeableWaterCreature.java`. No edits to `recipe_book.rs` or
    server-mods code; docs updated.
- **Remaining after this slice (not fixed):** server-mods coordination for MiniHUD 0.35.2 as above (owned by
  server-mods; not edited here). Entity rendering defaults/render matrices are still stubs: Horizon renders
  entities natively; the dispatchers dispatch hooks but default renderers draw nothing;
  `EntityRenderDispatcher`/`BlockEntityRenderDispatcher` default renderers are null; variant getters/panda genes
  etc. are stubbed; `OwnableEntity`/`Leashable` are not explicitly implemented by mob classes; the projectile
  rendering path is not modeled. The snapshot container `Stack` still lacks raw NBT (container/equipment items
  carry network NBT); the block-entity snapshot is read-only and out-of-region reads return air; raw block-entity
  NBT is only a side map (decorated pots skipped). NBT component resolution/path/selector are minimal;
  `DataComponentType.STREAM_CODEC`/`DataComponentPatch` stream codecs are still no-op; `ItemStack.MAP_CODEC` is
  id/count only. Models are still a Rust-generated feed (no runtime JSON loading in Java); unfed states fall back
  to VoxelShape; `neoforge_data` light/ambient_occlusion fields are not carried (color only); biome blend
  radius/noise blending is not applied; special/liquid renderers remain approximations. Creative tabs are
  heuristic (not vanilla tabs/operator tab) and the search UI is minimal. Recipe-book list/ghost mapping is
  simplified; no container content/slot packet forwarding to Java; crafting result/grid is not simulated;
  merchant payment slots are minimal. `ChatComponent` `GuiMessage` lists are type-only (history lives in its own
  storage); `ChatScreen` is minimal; no command history/suggestions. ItemScroller mass-craft/villager favorite
  behaviour is only classload/singleton verified, not end-to-end. Many Tweakeroo/TweakerMore mixins are still NOT
  LOADED (220 rows) from unopened features; Litematica ghost rendering is still not verified end to end (no
  synthetic schematic render probe); the 2 TweakerMore conditional-mixin restrictions remain.

**Phase-5 continuation slice (implemented 2026-12-26; attempt 10 PASS is the latest observed Java host runtime run
2026-12-27 17:10:05-17:13:39 UTC, 214 s: **STATUS PASS, EXIT_RC 0** — all heavy steps 1a/1b/2/3a/3b/4/5a/5b PASS,
STEP 6 rustfmt informational INFO-DIFF rc=1; MixinAudit 539/20/114/92/0; miss report EMPTY; Java Phase-5 track
complete at attempt 10; source frozen after the final P0 fixes, with full Rust workspace/Python validation run
2026-12-28/29 — see **Final P0/P1 verification** below; no further heavy needed for the Java host):** target setup is the same six real jar versions (MaLiLib 0.24.2, MiniHUD 0.35.2, Litematica 0.22.1, Tweakeroo
0.24.2, ItemScroller 0.27.2, TweakerMore 3.26.4); scratch dirs are temporary and not committed; no Mojang files
are committed. The six mod jars are not committed; a `/tmp` scratch may need them re-downloaded from Modrinth at
these exact versions.

**Attempt 8 (history; 2026-12-27 12:47:18-12:47:40 UTC, 22 s, battery 99% start/end, disk free start
29,106,304 KiB -> end 29,106,288 KiB, scratch `/tmp/opencode/jh-game-phase5-queue-wMAu04`, queue dir
`/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-124718`, logs archived at
`.local/java-host-phase5-logs/attempt8-20261227-1247/`):** **STATUS FAIL, EXIT_RC 20** (`normal smoke failed
(rc=101)`). STEP 1a `horizon-java-host --lib` **PASS rc=0 0 s** (53/0); STEP 1b `horizon-client --lib
game::java_host::tests::` **PASS rc=0 0 s** (12/0, 1235 filtered); STEP 2 fresh-scratch facade build **PASS
rc=0 18 s** (built in 17 s; `classes 9102, members mapped 86583, unmatched 0`; HANDLE 82/1201(6840)/402;
RENDER 46/181(1230)/121; PURE copied 486; closure rounds 6 classes copied=614 stubbed=1382 hw merged=523 hw
new=144 jar entries 2143; widen 43 classes/17 members; 34 WARNs; clinit hazards 47; hw members 1093); STEP 3a
smoke-example build **PASS rc=0 0 s**; STEP 3b normal smoke **FAIL rc=101 4 s** at `java_host_smoke.rs:1745`
only on the `entity variants probe` (`ok=false bad=tropical-pattern,tropical-unpack`; post-attempt-7
`isCommonVariant` reflection fix compiled and the `isCommon()` `NoSuchMethodError` was gone; post-attempt-6
packrat fix validated: `selectors/nbt path probe: ok=true ...`; all earlier probes passed incl. `screen items`,
creative screen/search, all four MiniHUD/Servux/Carpet probes, tweakeroo/item scroller features, snapshot
variants, mixin targets; booted 2.431 s, 4 HUD draw ops, world render 649 bytes / 1 op, merchant 104 / crafting
138 draw ops). Remaining ~28 probes after line 1745, the miss report (not printed/observed; not claimed empty)
and steps 4-6 (GUI smoke, MixinAudit, rustfmt) were **UNRUN/SKIPPED**. Root cause and post-attempt-8 fix are
below (copied vanilla `TropicalFish$Pattern` packedId `base.id | (patternIndex << 8)`/sparse `byId`; the outer
TropicalFish facade and probe expectation were fixed; validated by attempts 9 and 10).

**Attempt 9 (history; 2026-12-27 15:53:48-15:54:11 UTC, 23 s, battery 99%, scratch
`/tmp/opencode/jh-game-phase5-queue-oaDfmX`, queue dir `java-rerun-20261227-155348`, archived
`.local/java-host-phase5-logs/attempt9-20261227-1553/`, marker `/home/carl/horizon-1.21.5-data/java-attempt9-done`):**
**STATUS FAIL, EXIT_RC 20** (`normal smoke failed (rc=101)`). STEP 1a/1b/2/3a **PASS** (53/0 in 1 s, 12/0 / 1235
filtered, facade 18 s with `classes 9102, members mapped 86583, unmatched 0`, HANDLE 82/1201(6840)/402,
RENDER 46/181(1230)/121, PURE 486, closure rounds 6 `classes copied=614 stubbed=1382 ... jar entries 2143`);
STEP 3b normal smoke **FAIL rc=101 4 s** at `java_host_smoke.rs:1928:5` ONLY at the final
missing-facade-members assertion: four missing members `ClientPacketListener.getSuggestionsProvider()ClientSuggestionProvider`
(1), `CraftingInput.of(IIList)CraftingInput` (45), `FeatureFlagSet.of()FeatureFlagSet` (18),
`SharedConstants.getCurrentVersion()WorldVersion` (1). **All probes through the feature classes PASSED**, including
`entity variants probe: ok=true` (tropical=DASHER/RED/BLUE; TropicalFish fix validated), `variant factory probe:
ok=true factory=24`, `entity renderers probe: ok=true`, model light/ao, biome zoom/blend, special liquid, recipe
book fidelity/seen, creative tabs/registry/extra items/feeds, chat screen/hooks/history/feed, tweakeroo/item
scroller behavioral, `feature classes probe: ok=true`, plus all earlier probes; non-fatal diagnostics
`renderers load probe: ok=false loaded=0/29` and `ghost render probe: ok=false stage=create-schematic
error=no-schematic-class`. Steps 4-6 UNRUN/SKIPPED. Fixed post-attempt-9 by four hand-written facade stubs:
`ClientPacketListener.getSuggestionsProvider()` (returns null), new `CraftingInput.java`
(EMPTY/ctor/of/width/height/items/size/isEmpty/getItem), new `FeatureFlagSet.java`
(EMPTY/of/contains/isEmpty/isSubsetOf/intersects/join/subtract), new `SharedConstants.java`
(`getCurrentVersion()`→`DetectedVersion.BUILT_IN`, `getProtocolVersion()`→770).

**Attempt 10 (latest Java host runtime PASS; 2026-12-27 17:10:05-17:13:39 UTC / 19:10:05-19:13:39 EET, elapsed 214 s, battery
90%→89%, disk free start 20,443,132 KiB → end 18,457,752 KiB (queue 18,457,008; gate 15,728,640), scratch
`/tmp/opencode/jh-game-phase5-queue-ysqcqO`, queue dir
`/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-170205`, archived at
`.local/java-host-phase5-logs/attempt10-20261227-1710-PASS/` (complete: 1,047 files incl. `mixin-run/`,
`mixin-work/`, `queue/`, `facadegen.log`, `README.txt`), marker
`/home/carl/horizon-1.21.5-data/java-attempt10-done`; queue one job `attempt=1 rc=0 dur=214s battery=89`):**
**STATUS PASS, EXIT_RC 0** (`EXIT_REASON: none`). STEP 1a `horizon-java-host --lib` **PASS rc=0 0 s** (`53 passed;
0 failed; 0 ignored`); STEP 1b `horizon-client --lib game::java_host::tests::` **PASS rc=0 178 s** (`12 passed;
0 failed; 1235 filtered`); STEP 2 fresh-scratch facade build **PASS rc=0 19 s** (built in 19 s; `classes 9102,
members mapped 86583, unmatched 0`; `HANDLE: copied 82, stubbed 1202 (6863 members), hand-written 405`;
`RENDER: copied 46, stubbed 181 (1230 members), hand-written 121`; `PURE: copied 486, stubbed 0 (0 members),
hand-written 0`; mod refs `[HANDLE/copy=62 classes/163 members, HANDLE/stub=781 classes/2769 members,
PURE/copy=138 classes/614 members, RENDER/copy=33 classes/126 members, RENDER/stub=103 classes/318 members]`;
archived `facadegen.log` 21,279 B, 222 lines, sha256
`d0704c230e788f53e2d0f82ad3d0f84a1929709f514ca9323fcda8f8aecac9e3`; `inherited-name fixes applied: 422`;
`widen cross-class access: 43 classes, 17 members (hand-written facade calls)`; 34 WARN lines (9 adopting
hand-written super, 24 hand-written version ignored because the class is copied from vanilla, 1 folded
build-time constant `ChunkPos.<clinit>: 12`); clinit hazards 47; hand-written members not vanilla 1094;
`closure rounds 6; classes copied=614 stubbed=1383 (stub members 8093) hw merged=526 hw new=144; jar entries
2144`; `java-build-errors.txt` absent); STEP 3a smoke-example build **PASS rc=0 0 s** (`Finished fast profile
[optimized] target(s) in 0.13s`; only `horizon-theme` manifest lints warning); STEP 3b normal smoke **PASS rc=0
4 s** (`miss_report=EMPTY`, booted in 2.610623946 s, 4 HUD draw ops, world render 649 bytes / 1 op, tick median
157.4 us p99 1240.9 us, frame median 172.8 us p99 2460.0 us, render view probe
`fov=70.00 far=768.00 w=1708 h=960 aspect=1.7792`, 49 probes `ok=true`, heap 62.2 MB / non-heap 76.6 MB /
10147 classes, final `missing:` empty); STEP 4 GUI smoke **PASS rc=0 5 s** (`miss_report=EMPTY`, booted in
2.390207417 s, key `A+C` consumed=false, 217 draw ops, 49 probes `ok=true`, heap 71.9 MB / non-heap 78.0 MB /
10226 classes, `missing:` empty); STEP 5a GUI mixin-export **PASS rc=0 5 s** (`exported_classes=301`,
`miss_report=EMPTY`, 49 probes `ok=true`, heap 51.2 MB / non-heap 78.3 MB / 10234 classes, `missing:` empty);
STEP 5b MixinAudit **PASS rc=0 1 s** (`audit rc=0 rows=765 exported_classes=301`, FAILED=0; **TOTAL 539 APPLIED
/ 20 NA / 114 NL / 92 TNF / 0 FAILED**); STEP 6 rustfmt **informational INFO-DIFF rc=1 1 s** (the only diff;
not a gate; pre-existing/sibling drift across 5 files, no formatting edits).
- **All asserted probes PASS in attempt 10**, including `entity variants probe: ok=true` (tropical=DASHER/RED/BLUE;
  panda=LAZY/BROWN, sheep=RED/sheared, cat=black/jellie, leash=ok, wolf=black, frog=warm, pig=warm, cow=warm,
  chicken=cold, mooshroom=RED, parrot=YELLOW_BLUE, salmon=LARGE, rabbit=EVIL, fox=SNOW, axolotl=BLUE/LUCY,
  horse=BROWN/WHITE_FIELD, llama=BROWN/5, villager=savanna/farmer/2, painting=kebab, slime=3, magma=2,
  creeper=charged, golem=created), `variant factory probe: ok=true factory=24`, `renderers load probe: ok=true
  loaded=29/29` (post-attempt-9 diagnostic fixed), `entity renderers probe: ok=true entityRenderers=4
  blockEntityRenderers=4 stateOk=true rotationOk=true`, `model light/ao`, `biome zoom`, `biome blend`, `special
  liquid`, `recipe book fidelity`, `recipe book seen`, `creative tabs`, `creative tab registry`, `creative extra
  items`, `chat screen`, `chat screen hooks`, `chat history helper`, `player chat feed`, `tweakeroo behavioral`,
  `item scroller behavioral`, `feature classes` probes all `ok=true`; plus all earlier probes (`advanced
  components`, `player list`, `styled hud`, `chat history`, `entity subclasses`, `screen items`, creative
  screen/search, all four MiniHUD/Servux/Carpet probes, tweakeroo/item scroller features, snapshot variants,
  mixin targets, selectors/nbt path, components/nbt, block render/models/colors, structured text,
  recipe/villager/book, merchant/select trade, recipe book flow, durability/cooldown, snapshot stack nbt,
  component streams, decorated pot, world/entities/block entities/entity detail/block entity payloads/light-biome).
  ONLY print-only non-fatal diagnostic `ok=false` line remains: `ghost render probe: ok=false
  stage=create-schematic error=no-schematic-class` (not asserted; GUI smoke and MixinAudit passed). Normal/GUI/
  mixin-export miss reports are **EMPTY**.
- **MixinAudit (attempt 10, latest verified; supersedes Phase-4 history 451/2/220/92/0):** `rows=765`,
  `exported_classes=301`, **TOTAL 539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED / 0 OTHER**; per mod
  (APPLIED/NA/NL/TNF/FAILED/total): itemscroller 40/0/0/0/0/40; litematica 44/0/5/0/0/49;
  fabric-networking-api-v1 35/2/11/0/0/48; fabric-resource-loader-v0 6/3/22/0/0/31; malilib 56/1/1/0/0/58;
  minihud 49/0/19/0/0/68; fabric-command-api-v2 7/0/1/0/0/8; tweakermore-v3.26.4-mc1.21.5 167/10/34/92/0/303;
  tweakeroo 135/4/21/0/0/160. (Phase-4 451 APPLIED / 2 NA / 220 NL / 92 TNF / 0 FAILED at 207 exported classes
  is history.)
- **Post-attempt-8/9 fixes all validated by attempt 10:** TropicalFish packedId fix (DASHER=768) + probe;
  Axolotl `isCommon` reflection; packrat `Scan.PURE_PREFIX` + `Util.growByHalf`; `HorizonScreenItems`
  ItemScroller suppression; `DataComponentPatch`/`FacadeGen`/nest fixes; four post-attempt-9 hand-written stubs
  (`ClientPacketListener.getSuggestionsProvider()`, `CraftingInput.java`, `FeatureFlagSet.java`,
  `SharedConstants.java`).
- **Java Phase-5 track complete at attempt 10; source frozen after the final P0 fixes; no further heavy runs
  needed for the Java host** (final P0 tests and full Rust workspace/Python validation ran 2026-12-28/29; see
  **Final P0/P1 verification** below). Single-player/LAN in-game verification and server in-game verification
  remain UNRUN (no full game run).

**Post-attempt-8 light fix (in source; validated in attempts 9 and 10):** root cause of the `tropical-pattern` /
`tropical-unpack` failure: the copied vanilla `TropicalFish$Pattern` (`class_1474$class_1475`) uses
`packedId = base.id | (patternIndex << 8)` (KOB=0, DASHER=768=0x300) and vanilla `Pattern.byId(int)` is a
sparse packedId lookup (`byId(3)` = KOB), while Horizon's snapshot `horizon$variant` stores the pattern index
0..11; hand-written outer `TropicalFish.java` used `Pattern.byId(this.horizon$variant)` and `packVariant`
used `pattern.ordinal()`. Fix in `java-host/facade/net/minecraft/world/entity/animal/TropicalFish.java`:
instance `getPattern()` maps the 0..11 index via bounds-checked `Pattern.values()[id]` (fallback KOB);
static `packVariant` uses `pattern.getPackedId() & 65535` (and masks base/colour ids with `& 255`); static
`getPattern(int)` is unchanged (`Pattern.byId(packedId & 65535)`). Probe
`java-host/facade/dev/horizon/host/HorizonVariantProbe.java` expected packed value updated from
`3 | 14<<16 | 11<<24` to `3<<8 | 14<<16 | 11<<24` (DASHER.getPackedId()=768). Static review done;
validated by attempt 9 (`entity variants probe: ok=true`, tropical=DASHER/RED/BLUE) and attempt 10 PASS. Earlier attempts
(history): attempt 7 (2026-12-27 11:33:09-11:33:32 UTC, 23 s, 99%, scratch
`/tmp/opencode/jh-game-phase5-queue-p9HojR`, queue dir `java-rerun-20261227-113309`, archived
`.local/java-host-phase5-logs/attempt7-20261227-1133/`) passed STEP 1a/1b/2/3a (53/0, 12/0 / 1235 filtered,
facade 19 s) and failed normal smoke rc=101 at `java_host_smoke.rs:1745` only on `entity variants probe`
(`NoSuchMethodError ... class_5762$class_5767.isCommon()`), fixed by the `HorizonVariantProbe.isCommonVariant`
reflection helper built/smoked in attempt 8; attempt 6 (2026-12-27 10:42:08-10:42:30 UTC, 22 s, 100%, scratch
`...-queue-BMUx3k`, queue dir `java-rerun-20261227-104208`) failed normal smoke only on `selectors/nbt path
probe` at `java_host_smoke.rs:1739` (`Unexpected_trailing_data_at_position_0`), fixed by `Scan.java` packrat
`PURE_PREFIX` + `Util.growByHalf`, validated in attempts 7-10; attempt 5 (2026-12-27 08:07:13-08:07:37 UTC,
24 s, 90%, scratch `...-queue-CUHHaF`, archived `.local/java-host-phase5-logs/attempt5-20261227-0807/`)
failed normal smoke only on `screen items probe` at `java_host_smoke.rs:1566`, fixed in
`HorizonScreenItems.java` and validated in attempts 6-10; attempt 4 (2026-12-27 05:46:47-05:47:52 UTC,
65 s, 98%->95%, scratch `...-queue-gvCWxT`, archived `.local/java-host-phase5-logs/attempt4-20261227-0546/`)
passed STEP 1a and the facade build (20 s) but failed STEP 1b rc=101 in 45 s on the unrelated gameplay
`crates/horizon-client/src/game/commands/items.rs` build-script parse error; attempt 3 (2026-12-27
01:26:27-01:26:51 UTC, 24 s, 100%, scratch `...-queue-P7RW69`, archived
`.local/java-host-phase5-logs/attempt3-20261227-0126/`) failed normal smoke at `java_host_smoke.rs:1266` on
`component streams probe` (`DataComponentPatch` cross-class access), fixed in source together with the
post-attempt-3 `FacadeGen` nest/remap/visibility and static-audit fixes; attempt 2 (2026-12-26
23:27:10-23:27:37 UTC, 27 s, scratch `...-queue-0FTOHk`) failed `advanced components probe` at
`java_host_smoke.rs:1036` (three runtime errors fixed); attempt 1 (2026-12-26 21:27:16-21:27:28 UTC, 12 s,
scratch `...-queue-lXYHLe`, queue run `run-20261226-212046`) failed the facade build rc=1 in 11 s with two
javac errors (both fixed; carried in attempts 2 through 10).

> **Observed so far (attempt 10 is the latest observed Java host runtime status: STATUS PASS, EXIT_RC 0; all
> heavy steps 1a, 1b, 2, 3a, 3b, 4, 5a, 5b PASS, STEP 6 rustfmt informational INFO-DIFF rc=1; MixinAudit 539
> APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED on 765 rows, 301 exported classes; miss reports EMPTY; final
> P0/P1 validation 2026-12-28/29 recorded in the **Final P0/P1 verification** note below):** **Attempt 10
> (latest Java host runtime)** ran on 2026-12-27 17:10:05-17:13:39 UTC (19:10:05-19:13:39 EET; 214 s; battery
> 90% -> 89%; disk free start
> 20,443,132 KiB / end 18,457,752 KiB, queue.log JOB-END disk_free_kb=18,457,008, gate 15,728,640 KiB; scratch
> `/tmp/opencode/jh-game-phase5-queue-ysqcqO`; queue dir
> `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-170205`; complete logs archived at
> `.local/java-host-phase5-logs/attempt10-20261227-1710-PASS/` (1,047 files incl. `mixin-run/`, `mixin-work/`,
> `queue/`, `facadegen.log`, `README.txt`); marker `/home/carl/horizon-1.21.5-data/java-attempt10-done`):**
> **STATUS PASS, EXIT_RC 0** (`EXIT_REASON: none`). STEP 1a `horizon-java-host --lib` **PASS rc=0** in 0 s:
> `53 passed; 0 failed`. STEP 1b `horizon-client --lib game::java_host::tests::` **PASS rc=0** in 178 s:
> `12 passed; 0 failed; 1235 filtered`. STEP 2 fresh-scratch facade build **PASS rc=0** in 19 s (built in 19 s;
> `classes 9102, members mapped 86583, unmatched 0`; `HANDLE: copied 82, stubbed 1202 (6863 members),
> hand-written 405`; `RENDER: copied 46, stubbed 181 (1230 members), hand-written 121`; `PURE: copied 486,
> stubbed 0`; closure rounds 6 `classes copied=614 stubbed=1383 (stub members 8093) hw merged=526 hw new=144;
> jar entries 2144`; widen 43 classes/17 members; 34 WARNs; clinit 47; hw members not vanilla 1094; facadegen.log
> 21,279 B / 222 lines, sha256 `d0704c230e788f53e2d0f82ad3d0f84a1929709f514ca9323fcda8f8aecac9e3`). STEP 3a
> smoke-example build **PASS rc=0** in 0 s. STEP 3b normal smoke **PASS rc=0** in 4 s (`miss_report=EMPTY`;
> booted 2.610623946 s; 4 HUD draw ops; world render 649 bytes / 1 op; 49 probes `ok=true` incl. `entity
> variants probe: ok=true` tropical=DASHER/RED/BLUE, `renderers load probe: ok=true loaded=29/29`, `variant
> factory probe: ok=true factory=24`, `entity renderers probe: ok=true`; heap 62.2 MB / 10147 classes; `missing:`
> empty). STEP 4 GUI smoke **PASS rc=0** in 5 s (`miss_report=EMPTY`; 217 draw ops; 49 probes `ok=true`; heap
> 71.9 MB / 10226 classes; `missing:` empty). STEP 5a GUI mixin-export **PASS rc=0** in 5 s
> (`exported_classes=301`, `miss_report=EMPTY`). STEP 5b MixinAudit **PASS rc=0** in 1 s (`rows=765`,
> `exported_classes=301`, FAILED=0; **TOTAL 539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED**; per mod:
> itemscroller 40/0/0, litematica 44/0/5, fabric-networking-api-v1 35/2/11, fabric-resource-loader-v0 6/3/22,
> malilib 56/1/1, minihud 49/0/19, fabric-command-api-v2 7/0/1, tweakermore 167/10/34 + 92 TNF, tweakeroo
> 135/4/21). STEP 6 rustfmt INFO-DIFF rc=1 (informational only, not a gate; pre-existing/sibling drift). The
> ONLY `ok=false` probe line is the print-only non-fatal `ghost render probe: ok=false
> stage=create-schematic error=no-schematic-class` (not asserted; GUI smoke and MixinAudit passed). Post-attempt-8/9
> fixes all validated (TropicalFish packedId DASHER=768 + probe, Axolotl `isCommon` reflection, packrat
> `Scan.PURE_PREFIX` + `Util.growByHalf`, `HorizonScreenItems` suppression, `DataComponentPatch`/`FacadeGen`/nest
> fixes, four post-attempt-9 hand-written stubs `ClientPacketListener.getSuggestionsProvider()`,
> `CraftingInput.java`, `FeatureFlagSet.java`, `SharedConstants.java`). At attempt 10 source was frozen; Java
> Phase-5 track complete; no further heavy needed for the Java host (final P0 fixes/full Rust workspace/Python
> validation ran 2026-12-28/29; see **Final P0/P1 verification** below).
> **Attempt 9 (history)** ran 2026-12-27 15:53:48-15:54:11 UTC (23 s, battery 99%; scratch
> `/tmp/opencode/jh-game-phase5-queue-oaDfmX`; queue dir `java-rerun-20261227-155348`; archived
> `.local/java-host-phase5-logs/attempt9-20261227-1553/`; marker `/home/carl/horizon-1.21.5-data/java-attempt9-done`):
> **STATUS FAIL, EXIT_RC 20** — STEP 1a/1b/2/3a PASS (53/0, 12/0 / 1235 filtered, facade 18 s); STEP 3b normal
> smoke FAIL rc=101 4 s at `java_host_smoke.rs:1928:5` ONLY at the final missing-members assertion (four members:
> `ClientPacketListener.getSuggestionsProvider()ClientSuggestionProvider`, `CraftingInput.of(IIList)CraftingInput`
> (45), `FeatureFlagSet.of()FeatureFlagSet` (18), `SharedConstants.getCurrentVersion()WorldVersion`); all probes
> through the feature classes passed (TropicalFish fix validated, entity variants `ok=true`
> tropical=DASHER/RED/BLUE; renderers load diagnostic `ok=false 0/29`); steps 4-6 SKIPPED/UNRUN.
> **Attempt 8 (history)** ran 2026-12-27 12:47:18-12:47:40 UTC (22 s, battery 99%; scratch
> `/tmp/opencode/jh-game-phase5-queue-wMAu04`; queue dir `java-rerun-20261227-124718`; archived
> `.local/java-host-phase5-logs/attempt8-20261227-1247/`): **STATUS FAIL, EXIT_RC 20** — STEP 1a/1b/2/3a PASS
> (53/0, 12/0 / 1235 filtered, facade 18 s); STEP 3b normal smoke FAIL rc=101 4 s at `java_host_smoke.rs:1745`
> only on `entity variants probe: ok=false bad=tropical-pattern,tropical-unpack` (post-attempt-7 `isCommon`
> error gone; post-attempt-6 packrat fix validated: `selectors/nbt path probe: ok=true`); remaining ~28 probes,
> miss report (not printed) and steps 4-6 UNRUN/SKIPPED.
> **Attempt 7 (history)** ran 2026-12-27 11:33:09-11:33:32 UTC (23 s, 99%; archived
> `.local/java-host-phase5-logs/attempt7-20261227-1133/`): **STATUS FAIL, EXIT_RC 20** — STEP 1a/1b/2/3a PASS
> (53/0, 12/0, facade 19 s); STEP 3b normal smoke FAIL rc=101 4 s at `java_host_smoke.rs:1745` only on
> `entity variants probe` (`NoSuchMethodError ... class_5762$class_5767.isCommon()`), fixed afterwards by
> `HorizonVariantProbe.isCommonVariant` reflection built/smoked by attempt 8; steps 4-6 UNRUN.
> **Earlier attempts (history):** attempt 6 (2026-12-27 10:42:08-10:42:30 UTC, 22 s, battery 100%, scratch
> `/tmp/opencode/jh-game-phase5-queue-BMUx3k`, queue dir `java-rerun-20261227-104208`, archived
> `.local/java-host-phase5-logs/attempt6-20261227-1042/`) passed STEP 1a/1b/2/3a (53/0, 12/0 / 1235 filtered,
> facade 17 s, smoke-example build 0 s) and failed normal smoke rc=101 at `java_host_smoke.rs:1739` only on
> `selectors/nbt path probe` (`Unexpected_trailing_data_at_position_0`), fixed by `Scan.java` packrat
> `PURE_PREFIX` + `Util.growByHalf`, now passing in attempts 7-10; attempt 5 (2026-12-27 08:07:13-08:07:37 UTC,
> 24 s, battery 90%, scratch `/tmp/opencode/jh-game-phase5-queue-CUHHaF`, archived
> `.local/java-host-phase5-logs/attempt5-20261227-0807/`) passed STEP 1a/1b/2/3a and failed normal smoke only on
> `screen items probe` at line 1566 (fixed afterwards in `HorizonScreenItems.java`, passing in attempts 6-10);
> attempt 4 (2026-12-27 05:46:47-05:47:52 UTC, 65 s, battery 98% -> 95%, scratch
> `/tmp/opencode/jh-game-phase5-queue-gvCWxT`, queue dir `java-rerun-20261227-054647`, archived
> `.local/java-host-phase5-logs/attempt4-20261227-0546/`) passed STEP 1a (53/0) and the facade build (20 s) and
> failed STEP 1b on the unrelated gameplay `items.rs` build-script parse error; attempt 3 (2026-12-27
> 01:26:27-01:26:51 UTC, 24 s, battery 100%, scratch `/tmp/opencode/jh-game-phase5-queue-P7RW69`, queue dir
> `java-rerun-20261227-012627`, archived `.local/java-host-phase5-logs/attempt3-20261227-0126/`) passed
> STEP 1a/1b/2/3a (53/0, 12/0, 1230 filtered, facade 18 s, smoke-example build 1 s), then normal smoke failed
> rc=101 at `java_host_smoke.rs:1266` (`component streams probe`, fixed afterwards); attempt 2 (2026-12-26
> 23:27:10-23:27:37 UTC, 27 s, battery 90%, scratch `/tmp/opencode/jh-game-phase5-queue-0FTOHk`) passed the Rust
> tests (53/0, 12/0), facade build (18 s) and smoke-example build (4 s), then normal smoke failed rc=101 at
> `java_host_smoke.rs:1036` (`advanced components probe` `ok=false`, three runtime errors fixed in source);
> attempt 1 (2026-12-26 21:27:16-21:27:28 UTC, 12 s, scratch `/tmp/opencode/jh-game-phase5-queue-lXYHLe`, queue
> run `run-20261226-212046`) passed both Rust test steps, then the fresh-scratch facade build failed rc=1 (11 s)
> with two javac errors (both fixed in source); steps 3a-6 were skipped.

- **Build/verification (attempt 10 latest Java host runtime PASS, executed 2026-12-27 17:10:05-17:13:39 UTC / 19:10:05-19:13:39 EET
  via the shared queue runner, fast profile,
  `CARGO_TARGET_DIR=/home/carl/horizon-1.21.5-data/target`, `RUST_MIN_STACK=268435456`,
  `CARGO_INCREMENTAL=0`, heavy-run/cargo-build flock held by the queue worker, battery 90% -> 89%, disk free
  start 20,443,132 KiB / end 18,457,752 KiB (gate 15,728,640 KiB; queue.log JOB-END records
  disk_free_kb=18,457,008), scratch `/tmp/opencode/jh-game-phase5-queue-ysqcqO`, queue dir
  `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-170205`, 214 s; complete archive at
  `.local/java-host-phase5-logs/attempt10-20261227-1710-PASS/` (1,047 files incl. `mixin-run/`, `mixin-work/`,
  `queue/`, `facadegen.log` 21,279 B / 222 lines / sha256
  `d0704c230e788f53e2d0f82ad3d0f84a1929709f514ca9323fcda8f8aecac9e3`, `smoke-normal-java-latest.log`,
  `smoke-normal-java-actual.log`+`.gz`, `README.txt`); marker
  `/home/carl/horizon-1.21.5-data/java-attempt10-done`; `java-build-errors.txt` absent):**
  - **STATUS PASS, EXIT_RC 0** (`EXIT_REASON: none`); steps 1a, 1b, 2, 3a, 3b, 4, 5a, 5b all PASS; STEP 6
    rustfmt informational INFO-DIFF rc=1 (not a gate).
  - **STEP 1a** `cargo test --profile fast -p horizon-java-host --lib`: **PASS rc=0, 0 s**; `test result: ok. 53
    passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`.
  - **STEP 1b** `cargo test --profile fast -p horizon-client --lib game::java_host::tests::`: **PASS rc=0,
    178 s**; `test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 1235 filtered out; finished in 0.00s`.
  - **STEP 2** fresh-scratch facade build (`HORIZON_JAVA_HOST_OFFLINE=1 bash java-host/build.sh "$SCRATCH"`):
    **PASS rc=0, 19 s** (built in 19 s); exact build log lines observed: `classes 9102, members mapped 86583,
    unmatched 0`; `HANDLE: copied 82, stubbed 1202 (6863 members), hand-written 405`; `RENDER: copied 46, stubbed
    181 (1230 members), hand-written 121`; `PURE: copied 486, stubbed 0 (0 members), hand-written 0`;
    `referenced directly by the mods: [HANDLE/copy=62 classes/163 members, HANDLE/stub=781 classes/2769 members,
    PURE/copy=138 classes/614 members, RENDER/copy=33 classes/126 members, RENDER/stub=103 classes/318 members]`;
    facadegen.log: `inherited-name fixes applied: 422`; `widen cross-class access: 43 classes, 17 members
    (hand-written facade calls)`; 34 WARN lines (9 adopting hand-written super, 24 hand-written version ignored
    because class copied from vanilla, 1 folded build-time constant `ChunkPos.<clinit>: 12`); clinit hazards 47;
    hand-written members not vanilla 1094; `closure rounds 6; classes copied=614 stubbed=1383 (stub members 8093)
    hw merged=526 hw new=144; jar entries 2144`; `PURE: copied 486, stubbed 0 (0 members), hand-written 0`;
    `HANDLE: copied 82, stubbed 1202 (6863 members), hand-written 405`; `RENDER: copied 46, stubbed 181 (1230
    members), hand-written 121`; WARN lines 192-193 `TropicalFish$Pattern`/`TropicalFish$Base`, 196-198
    `CreativeModeTab$TabVisibility`/`$Row`/`$Type`, 211 `Axolotl$Variant` (hand-written ignored, copied from
    vanilla). `[java-host] built /tmp/opencode/jh-game-phase5-queue-ysqcqO/javahost in 19 s`.
  - **STEP 3a** smoke-example build: **PASS rc=0, 0 s** (`Finished fast profile [optimized] target(s) in 0.13s`;
    only horizon-theme manifest lints warning).
  - **STEP 3b** normal smoke: **PASS rc=0, 4 s** (`miss_report=EMPTY`); booted in 2.610623946 s; 4 HUD draw ops;
    world render 649 bytes / 1 op (MaLiLib `debug_lines` `Lines`, 24 vertices); tick median 157.4 us p99 1240.9 us;
    frame median 172.8 us p99 2460.0 us; render view probe `fov=70.00 far=768.00 w=1708 h=960 aspect=1.7792`;
    49 probes `ok=true` (incl. `entity variants probe: ok=true` tropical=DASHER/RED/BLUE, `variant factory probe:
    ok=true factory=24`, `renderers load probe: ok=true loaded=29/29`, `entity renderers probe: ok=true
    entityRenderers=4 blockEntityRenderers=4 stateOk=true rotationOk=true`, `model light/ao`, `biome zoom`, `biome
    blend`, `special liquid`, `recipe book fidelity`, `recipe book seen`, `creative tabs`, `creative tab
    registry`, `creative extra items`, `chat screen`, `chat screen hooks`, `chat history helper`, `player chat
    feed`, `tweakeroo behavioral`, `item scroller behavioral`, `feature classes`, `screen items`, `creative
    search`, all four MiniHUD/Servux/Carpet probes (`hudVersion=servux-fabric-1.21.5-0.6.1`, carpet footer
    `mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`), tweakeroo/item scroller features, snapshot variants, mixin
    targets `loaded=38 failed=0 total=38 rows=43`, selectors/nbt path `ok=true`, components/nbt, block
    render/models/colors, structured text, recipe/villager/book, merchant/select trade, recipe book flow,
    advanced components, player list, styled hud, chat history, entity subclasses, block model variants, biome
    modifiers, durability/cooldown, snapshot stack nbt, component streams, decorated pot, world/entities/block
    entities/entity detail/block entity payloads/light-biome); heap 62.2 MB / non-heap 76.6 MB / 10147 classes;
    final `missing:` empty. ONLY `ok=false` line: print-only non-fatal diagnostic `ghost render probe: ok=false
    stage=create-schematic error=no-schematic-class` (not asserted).
  - **STEP 4** GUI smoke (`HORIZON_SMOKE_OPEN_GUI=1`): **PASS rc=0, 5 s** (`miss_report=EMPTY`; booted
    2.390207417 s; key `A+C` consumed=false; 217 draw ops; 49 probes `ok=true`; same single print-only `ghost
    render probe: ok=false stage=create-schematic error=no-schematic-class`; heap 71.9 MB / non-heap 78.0 MB /
    10226 classes; final `missing:` empty).
  - **STEP 5a** GUI mixin-export: **PASS rc=0, 5 s** (`exported_classes=301`, `miss_report=EMPTY`, 49 probes
    `ok=true`, heap 51.2 MB / non-heap 78.3 MB / 10234 classes, `missing:` empty).
  - **STEP 5b** MixinAudit: **PASS rc=0, 1 s** (`audit rc=0 rows=765 exported_classes=301`, FAILED=0; **TOTAL 539
    APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED / 0 OTHER**; per mod: itemscroller 40/0/0, litematica 44/0/5,
    fabric-networking-api-v1 35/2/11, fabric-resource-loader-v0 6/3/22, malilib 56/1/1, minihud 49/0/19,
    fabric-command-api-v2 7/0/1, tweakermore-v3.26.4-mc1.21.5 167/10/34 + 92 TNF, tweakeroo 135/4/21). Supersedes
    the Phase-4 history count 451/2/220/92/0 (207 exported classes).
  - **STEP 6** rustfmt (`rustfmt --edition 2024 --check`, informational): **INFO-DIFF rc=1, 1 s**; log 42,694 B,
    819 lines, 60 `Diff in` headers = 41 distinct locations across 5 files (`wire.rs`, `game/java_host.rs`,
    `game/remote.rs`, `java_host_smoke.rs`, `src/lib.rs`); pre-existing/sibling drift; no formatting edits, not a
    gate.

- **Attempt 9 build/verification (history):** 2026-12-27 15:53:48-15:54:11 UTC, 23 s, battery 99%, scratch
  `/tmp/opencode/jh-game-phase5-queue-oaDfmX`, queue dir
  `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-155348`, archived
  `.local/java-host-phase5-logs/attempt9-20261227-1553/`, marker
  `/home/carl/horizon-1.21.5-data/java-attempt9-done`: STATUS FAIL, EXIT_RC 20; STEP 1a/1b/2/3a PASS (53/0,
  12/0 / 1235 filtered, facade 18 s, HANDLE 82/1201(6840)/402, RENDER 46/181(1230)/121, PURE 486, closure
  rounds 6, jar entries 2143); STEP 3b normal smoke FAIL rc=101 4 s at `java_host_smoke.rs:1928:5` ONLY at the
  final missing-members assertion: `ClientPacketListener.getSuggestionsProvider()` (1),
  `CraftingInput.of(IIList)` (45), `FeatureFlagSet.of()` (18), `SharedConstants.getCurrentVersion()` (1); all
  probes through the feature classes passed (TropicalFish validated: `entity variants probe: ok=true`
  tropical=DASHER/RED/BLUE; non-fatal `renderers load probe: ok=false loaded=0/29` and `ghost render probe:
  ok=false stage=create-schematic error=no-schematic-class`); steps 4-6 SKIPPED/UNRUN. Fixed after attempt 9 by
  four hand-written stubs (`ClientPacketListener.getSuggestionsProvider()`, `CraftingInput.java`,
  `FeatureFlagSet.java`, `SharedConstants.java`), validated by attempt 10 PASS.

- **Attempt 8 build/verification (history):** 2026-12-27 12:47:18-12:47:40 UTC, 22 s, battery 99%, scratch
  `/tmp/opencode/jh-game-phase5-queue-wMAu04`, queue dir
  `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-124718`, archived
  `.local/java-host-phase5-logs/attempt8-20261227-1247/`: STATUS FAIL, EXIT_RC 20; STEP 1a/1b/2/3a PASS (53/0,
  12/0 / 1235 filtered, facade 18 s, `classes 9102, members mapped 86583, unmatched 0`, HANDLE
  82/1201(6840)/402, RENDER 46/181(1230)/121, PURE 486, closure rounds 6, jar entries 2143); STEP 3b normal
  smoke FAIL rc=101 4 s at `java_host_smoke.rs:1745:5` only on `entity variants probe: ok=false
  bad=tropical-pattern,tropical-unpack` (post-attempt-7 `isCommon` error gone; post-attempt-6 packrat fix
  validated: `selectors/nbt path probe: ok=true`); remaining ~28 probes after line 1745, miss report (not
  printed/observed) and steps 4-6 SKIPPED/UNRUN.

- **Attempt 7 build/verification (history):** 2026-12-27 11:33:09-11:33:32 UTC, 23 s, battery 99%, disk free
  start 29,277,840 KiB / end 29,277,824 KiB, scratch `/tmp/opencode/jh-game-phase5-queue-p9HojR`, queue dir
  `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-113309`, archived
  `.local/java-host-phase5-logs/attempt7-20261227-1133/`: STATUS FAIL, EXIT_RC 20; STEP 1a/1b/2/3a PASS (53/0,
  12/0 / 1235 filtered, facade 19 s built in 18 s, smoke-example build 0 s); STEP 3b normal smoke FAIL rc=101 in
  4 s at `java_host_smoke.rs:1745` only on `entity variants probe` (`ok=false error=NoSuchMethodError:'boolean
  net.minecraft.class_5762$class_5767.isCommon()'`), after `selectors/nbt path probe` passed (`ok=true nbt=ok sel=ok
  pattern=ok minmax=ok wrapped=ok flag=ok entities=4 players=2`); steps 4-6 SKIPPED/UNRUN. Its post-attempt-7 fix
  is in `HorizonVariantProbe.java` (`isCommonVariant`) and was built/smoke-run by attempt 8.

  - **Attempt 6 (history; 2026-12-27 10:42:08-10:42:30 UTC, 22 s, battery 100% start/end, scratch
    `/tmp/opencode/jh-game-phase5-queue-BMUx3k`, queue dir `java-rerun-20261227-104208`, archived in
    `.local/java-host-phase5-logs/attempt6-20261227-1042/`):** STATUS FAIL, EXIT_RC 20. STEP 1a **PASS 53/0**
    (0 s); STEP 1b **PASS 12/0, 1235 filtered** (1 s); STEP 2 fresh-scratch facade build **PASS rc=0, 17 s**
    (exact counts unchanged from attempt 5); STEP 3a **PASS rc=0, 0 s**; STEP 3b normal smoke **FAIL rc=101,
    4 s** at `java_host_smoke.rs:1739` only on the `selectors/nbt path probe` (`ok=false
    error=CommandSyntaxException:Unexpected_trailing_data_at_position_0:_<--[HERE]`; all earlier probes passed,
    including the `screen items probe` fixed after attempt 5). Post-attempt-6 fix in
    `java-host/tools/Scan.java` (add `"net/minecraft/util/parsing/packrat/"` to `PURE_PREFIX` so the packrat
    parser runtime behind pure copied `TagParser`/`SnbtGrammar*` is copied from vanilla instead of stubbed) and
    `java-host/facade/net/minecraft/Util.java` (vanilla `growByHalf(int,int)` added during static review because
    copied packrat parser caches call it) validated in attempts 7-10 (`selectors/nbt path probe: ok=true`). Steps
    4-6 SKIPPED/UNRUN.
  - **Attempt 5 (history; 2026-12-27 08:07:13-08:07:37 UTC / 10:07:13-10:07:37 EET, 24 s, battery 90% start/end,
    disk free start 29,609,748 KiB / end 29,609,656 KiB, scratch `/tmp/opencode/jh-game-phase5-queue-CUHHaF`,
    queue2 run `run2-20261227-071650`, archived in `.local/java-host-phase5-logs/attempt5-20261227-0807/`):**
    STATUS FAIL, EXIT_RC 20. STEP 1a **PASS 53/0** (0 s); STEP 1b **PASS 12/0, 1235 filtered** (0 s); STEP 2
    fresh-scratch facade build **PASS rc=0, 20 s** (exact counts unchanged); STEP 3a **PASS rc=0, 0 s**; STEP 3b
    normal smoke **FAIL rc=101, 4 s** at `java_host_smoke.rs:1566` on the `screen items probe` only (`ok=false
    container=4 state=0 slot0=minecraft:stick*2 slot1=minecraft:oak_planks*4 slot2=empty slot3=empty custom=
    carried=empty invSlot=empty invState=3 invDirect=empty data=-1 applied=0 errors=1 errorTracked=true
    contentOps=0 slotOps=0 cursorOps=0 inventoryOps=0 dataOps=0`; all earlier probes passed). Root cause:
    `HorizonScreenItems.probeScreenItems()` constructed `new CraftingMenu(4, new Inventory(null, null))`, leaving
    `CraftingMenu.player == null`; the first craft-grid slot write calls `CraftingMenu.slotsChanged`, where
    ItemScroller's `MixinCraftingScreenHandler` `@Inject(RETURN)` calls
    `InventoryUtils.onSlotChangedCraftingGrid(null, ...)` -> `updateCraftingOutputSlot` throws NPE at
    `player.getWorld()` (caught by `HorizonScreenItems.apply` after slots 0/1 were set). Fixed afterwards in
    `java-host/facade/dev/horizon/host/HorizonScreenItems.java`: temporarily suppress ItemScroller's crafting-fix
    config via reflection (`fi.dy.masa.itemscroller.config.Configs$Generic` field `CLIENT_CRAFTING_FIX`, fallback
    `MOD_MAIN_TOGGLE`, save/restore in `finally`; helpers
    `horizon$itemScrollerConfig`/`horizon$configBoolGet`/`horizon$configBoolSet`; absent mod safe) and construct
    the probe's isolated inventory with the real player (`new CraftingMenu(4, new Inventory(player, null))`)
    while keeping isolated items; probe state/expectations unchanged; runtime-validated by attempts 6-10's
    passing `screen items probe`. Steps 4-6 SKIPPED/UNRUN.
  - **Attempt 4 (history; 2026-12-27 05:46:47-05:47:52 UTC / 07:46:47-07:47:52 EET, 65 s, battery 98% -> 95%,
    disk free start 29,736,748 KiB / end 29,736,000 KiB (queue log 29,736,004), scratch
    `/tmp/opencode/jh-game-phase5-queue-gvCWxT`, queue dir `java-rerun-20261227-054647`, archived in
    `.local/java-host-phase5-logs/attempt4-20261227-0546/`):** STATUS FAIL, EXIT_RC 11 (`Rust lib tests failed
    (rust-test rc=0; rust-client-test rc=101) while java-build passed`). STEP 1a **PASS 53/0** (0 s); STEP 1b
    **FAIL rc=101, 45 s** (compile aborted, no test result line) on an unrelated gameplay edit, not Java/facade:
    the `horizon-client` custom build script panicked at `crates/horizon-client/build.rs:9:10`
    (`generating native mod API: ".../crates/horizon-client/src/game/commands/items.rs: expected identifier"`;
    `horizon-client-render`'s build script failed on the same parser); STEP 2 fresh-scratch facade build **PASS
    rc=0, 20 s** (exact counts unchanged, no facadegen WARN lines observed in the build log tail — confirming the
    Java source/`FacadeGen` fixes made after attempt 3 compile clean); steps 3a-6 **SKIPPED/UNRUN**.
  - **Attempt 3 (history; 2026-12-27 01:26:27-01:26:51 UTC / 03:26:27-03:26:51 EET, 24 s, battery 100%, disk free
    start 29,939,248 KiB / end 29,939,220 KiB, scratch `/tmp/opencode/jh-game-phase5-queue-P7RW69`, queue dir
    `java-rerun-20261227-012627`, archived in `.local/java-host-phase5-logs/attempt3-20261227-0126/`):** STEP 1a
    **PASS 53 passed, 0 failed** (1 s); STEP 1b **PASS 12 passed, 0 failed, 1230 filtered** (0 s; includes
    `java_facade_screen_maps_inventory_merchant_crafting_and_creative`); STEP 2 **PASS rc=0, 18 s**; STEP 3a
    **PASS rc=0, 1 s**; STEP 3b **FAIL rc=101, 4 s** at `java_host_smoke.rs:1266:5` (`component streams probe
    failed`: `ok=false type=true patch=false delimited=false typed=false map=false`; `IllegalAccessError` on
    `DataComponentPatch(Map)` constructor). The earlier attempt-2 blockers passed in its log (`biome modifiers`,
    `advanced components`, `player list`, `styled hud`, `chat history`, `entity subclasses`,
    `durability/cooldown`, `snapshot stack nbt`, light/biome/block-state probes). The one runtime error class was
    fixed in source afterwards, together with the post-attempt-3 static nest/remap visibility audit fixes and
    follow-up static audit fixes (items below); its `component streams probe` now passes in attempts 5-10.
  - **Earlier attempts (history):** attempt 2 (2026-12-26 23:27:10-23:27:37 UTC, 27 s, battery 90%, disk free
    33,473,664 KiB, scratch `/tmp/opencode/jh-game-phase5-queue-0FTOHk`, rerun dir
    `java-rerun-20261226-214710`) passed STEP 1a/1b (53/0, 12/0), STEP 2 (PASS rc=0, 18 s) and STEP 3a (PASS rc=0,
    4 s), then STEP 3b failed rc=101 at `java_host_smoke.rs:1036` (`advanced components probe` `ok=false`) with
    three runtime errors (chat `GuiMessageTag.Icon`, private `DataComponentType$HorizonIds.NEXT_NUM`,
    `NbtPathArgument` nested-class access) fixed in source afterwards; attempt 1 (2026-12-26 21:27:16-21:27:28 UTC,
    12 s, battery 90%, disk free 37,200,824 KiB, scratch `/tmp/opencode/jh-game-phase5-queue-lXYHLe`, queue run
    `run-20261226-212046`) passed STEP 1a/1b (53/0, 12/0), then STEP 2 **FAIL rc=1, 11 s** with two javac errors
    (`LevelRenderer.BrightnessGetter.DEFAULT` unqualified 2-arg `getLightColor(level, pos)` resolving to the
    3-arg interface method, fixed to `LevelRenderer.getLightColor(level, pos)`; private `ChunkMap.TrackedEntity`
    in `HorizonMixinTargetsProbe`, fixed with `forceLoadNested(ChunkMap.class)`, counts 1 so `TOTAL_CLASSES` stays
    38); steps 3a-6 skipped. Both attempt-1 fixes are carried in attempts 2 through 10.
  - **Observed status / remaining UNRUN:** attempt 10 PASS (latest Java host runtime) observed all heavy steps 1a/1b/2/3a/3b/4/5a/5b
    PASS (normal smoke `miss_report=EMPTY`, booted 2.610 s, 4 HUD draw ops, world render 649 bytes / 1 op, 49
    probes `ok=true`; GUI smoke `miss_report=EMPTY`, 217 draw ops; mixin-export `exported_classes=301`;
    MixinAudit 539/20/114/92/0; rustfmt informational INFO-DIFF rc=1); only print-only non-fatal diagnostic
    `ghost render probe: ok=false stage=create-schematic error=no-schematic-class` remains (not asserted;
    `renderers load probe: ok=true loaded=29/29`). Single-player/LAN in-game verification and server in-game
    verification remain **UNRUN** (no full game run). No attempt-9/10 rerun validation is pending anymore;
    attempts 8 and 9 were superseded by attempt 10 PASS.
- **Static review and attempt-1 compiler findings (history):** the new Java facade, probe and shared `Bridge`
  files were read statically; two confirmed compile errors were fixed before the first heavy run:
  `RenderLayerParent.getTextureLocation` removed to restore vanilla's `getModel()` interface, and the block-model
  wire test fixture (model flags byte, above). The first real `javac` run (STEP 2 of attempt 1) reported exactly
  the two facade errors listed there — `LevelRenderer.BrightnessGetter.DEFAULT` 2-arg vs 3-arg `getLightColor` and
  the private `ChunkMap.TrackedEntity` reference in `HorizonMixinTargetsProbe` — both fixed in source afterwards;
  javac emitted no other errors in that run (only deprecation/unchecked notes, e.g. in `BlockState.java`). Both
  fixes are carried in attempts 2 through 10, whose STEP 2 facade builds passed rc=0 (18 s in attempts 2 and 3, 20 s
  in attempts 4 and 5, 17 s in attempt 6, 19 s in attempt 7, 18 s in attempt 8, 18 s in attempt 9, 19 s in attempt
  10; clean compile confirmed on those runs). (This is not a runtime check.)
- **Independent reviewer pre-attempt-2 fixes (history; runtime results below):** the reviewer found no additional
  javac blockers beyond the two facade errors above, but found four high-confidence smoke assertion failures in the
  new chat probes, all fixed in source before attempt 2:
  1. `HorizonChatProbe.probeChatScreenHooks` required 15 methods while checking 11 and used Mojang-name reflection
     on intermediary-remapped fields/methods; rewritten to type/signature-based checks (threshold
     `fields==5 && methods>=11`).
  2. `HorizonChatProbe.probeChatHistory` reflected `allMessages`/`trimmedMessages` by Mojang name; now uses
     `ChatComponent.horizon$allCount()`/`horizon$trimmedCount()`/`horizon$lastGuiMessage()`.
  3. `Bridge.probePlayerChatFeed` reflected `allMessages` by Mojang name; now uses
     `ChatComponent.horizon$lastGuiMessage()`.
  - New probe accessor `ChatComponent.horizon$lastGuiMessage()` added.
  - Reviewer medium-risk items still to check in the next smoke log: `probeSelectorsAndNbtPath` semantics,
    `HorizonMixinTargetsProbe` `loaded==38`/fields, and print-only
    `HorizonRendererProbe.probeRenderersLoad` may return `ok=false` due to named-string class loading (print-only,
    does not fail smoke).
  - Two further static pre-rerun fixes made before attempt 2: `Bridge.probeBiomeModifiers()` swamp colour
    expectation updated from the old base colour to vanilla `0x6A7039` (matching the `Biome.getGrassColor` swamp
    fix already in source), so `swampHits`/`baseHits` both count the two vanilla swamp colours and the probe can
    return `ok=true`; and `HorizonCreativeProbe.probeCreativeExtraItems()` now passes `List<String>` item ids
    (Tweakeroo 0.24.2 `CreativeExtraItems.setCreativeExtraItems(List)` expects item id strings, not `ItemStack`s;
    binary-inspected), avoiding a `ClassCastException` in the probe.
- **Attempt-2 runtime fixes (history; found in STEP 3b of attempt 2; fixed in source before attempt 3, and the
  corresponding blockers now pass in the attempt-3 and attempts 5-10 logs):** the attempt-2 normal smoke panic (`advanced components
  probe` `ok=false` at `java_host_smoke.rs:1036`) came from three logged-once runtime errors:
  A. `hook systemChat`/`systemChatJson`: `NoSuchFieldError: class_7591$class_7592 does not have member field
     CHAT_NOT_SECURE` — vanilla 1.21.5 `GuiMessageTag$Icon` is an enum with only `CHAT_MODIFIED` (public final
     width/height fields 9x9, no accessors). Fixed source: `GuiMessageTag.java` now defines a compatible enum
     `Icon CHAT_MODIFIED(9, 9)`, null icons for system/not-secure/error per vanilla colours, `chatModified` uses
     `Icon.CHAT_MODIFIED`, and probes read `icon.width`/`icon.height`.
  B. `hook world`: `NoClassDefFoundError class_9334` caused by `IllegalAccessError:
     DataComponentType$HorizonIds.NEXT_NUM` private cross-nest access (NestHost dropped by FacadeGen). Fixed:
     `NEXT_NUM` made `public`.
  C. NBT/advanced-components and `item*` failures: diagnosed as `NbtPathArgument` hand-written-only nested classes
     (`HChild` etc.) staying in the named package while the outer class remaps to `net/minecraft/class_2203` with
     NestHost dropped, causing `IllegalAccessError` in `parse`/`NbtContents.compileNbtPath` swallowed to a
     literal; the `item*` failures were downstream of a poisoned `DataComponents` init from B. Fixed by making
     all cross-class nested types/members and outer helpers of `NbtPathArgument` public (`PathNode`/`H*`/
     `Slot*`/`ElementKind`, `NbtPath` 4-arg constructor, outer static helpers).
- **Attempt-3 runtime fixes (found in STEP 3b normal smoke of attempt 3; fixed in source afterwards, attempts 4-10
  facade builds PASS confirm they compile clean, and attempts 5-10 normal smokes show the `component streams probe`
  now passing (`ok=true type=true patch=true delimited=true typed=true map=true`); attempts 6-10 ran on past
  `screen items probe` line 1566 to the `selectors/nbt path probe` at line 1739 (failed only in attempt 6, passed
  in attempts 7-10); attempts 7-9 reached the `entity variants probe` at line 1745 (failed in 7 and 8, passed in 9
  and 10), and attempt 10 PASS passed every probe):**
  the only attempt-3 failure was `component streams probe` (`ok=false type=true patch=false delimited=false
  typed=false map=false`) at `java_host_smoke.rs:1266:5`, caused by the same nest/remap visibility class as
  earlier attempts: `DataComponentPatch$Builder` (`net.minecraft.class_9326$class_9327`) calling outer
  `DataComponentPatch`'s private `(Map)` constructor (`IllegalAccessError`; NestHost is dropped by FacadeGen).
  1. Fixed four latent cross-class accesses in hand-written
     `java-host/facade/net/minecraft/core/component/DataComponentPatch.java`: the `DataComponentPatch(Map)`
     constructor `private` -> `public`; the `map` field `private final` -> `public final` (read by an anonymous
     codec class); `encodePatch`/`decodePatch` `private static` -> `public static` (called by the anonymous
     `STREAM_CODEC`/`DELIMITED_STREAM_CODEC` classes, which the probe would have hit next). Same-class-only
     private helpers were left private. A component-package audit found no other cross-class private accesses
     (`DataComponentMap`, `DataComponentType`, `DataComponents`, `TypedDataComponent` clean).
  2. Added a systematic `FacadeGen` post-pass `widenHwCrossClassAccess(out)` in `java-host/tools/FacadeGen.java`
     (called after all output classes and `hw-new` classes are collected, before resources): it parses the output
     `.class` bytes, scans hand-written output classes (excluding copied vanilla) for cross-class references
     (`MethodInsn`/`FieldInsn`/`TypeInsn`/`MultiANewArray`/`InvokeDynamic`/`ConstantDynamic`/`LdcInsn` handles
     and types), widens the target class to `ACC_PUBLIC` if non-public, and widens referenced members to `public`
     when `private` (always) or package-private/protected with caller and declaration in different packages; logs
     `widen cross-class access: N classes, M members (hand-written facade calls)`. This covers nested/anonymous
     helpers and partially-remapped named-package nested classes before future smoke probes.
  3. Post-attempt-3 static nest/remap visibility audit (in source; attempts 4-10 facade builds compiled it clean;
     attempts 5-10 normal smokes passed `component streams probe` and `components/nbt probe`, so the
     `DataComponentPatch` fix is runtime-validated; attempts 7-10 normal smokes ran past the `selectors/nbt path
     probe` (now passing) to the `entity variants probe` at line 1745, which passes in attempts 9-10 (post-attempt-8
     TropicalFish fix validated) and every probe passes in attempt 10):
     - Confirmed `DataComponentPatch` had four latent cross-class accesses, all now public as in item 1:
       `Builder.build` → private outer `(Map)` constructor; anonymous `$1`/`$2` stream codecs →
       `encodePatch`/`decodePatch`; anonymous `$3` codec → `map` field. The component-package audit found no
       other cross-class private accesses.
     - `FacadeGen` root fixes (`java-host/tools/FacadeGen.java`): `stub()` now preserves filtered vanilla
       `nestHostClass`/`nestMembers` for classes present in the facade (so copied/merged vanilla nest families,
       e.g. `ClientboundPlayerInfoUpdatePacket$Action` accessing `Entry` private fields, keep valid nest
       membership); `merge()` now propagates hand-written `ACC_PUBLIC` onto merged mapped classes (fixes
       source-public mapped nested classes such as `GhostSlots$GhostSlot` (used by `HorizonRecipeProbe`),
       `EntitySelectorOptions$Option`, `Minecraft$GameLoadCookie`, `MerchantScreen$TradeOfferButton`,
       `FogRenderer$MobEffectFogFunction`, `ItemCooldowns$CooldownInstance`, `DataComponentType$SimpleType`).
       The `widenHwCrossClassAccess(out)` post-pass remains as the systematic private/cross-package widening
       guard for hand-written nested/anonymous helpers.
     - Four high-confidence cross-package source hazards fixed in facade source:
       `SpecialBlockModelRenderer.horizon$yRot(Direction)` replaced its enum switch (synthetic package-private
       `$1` switch-map class left in the named package) with explicit `if` comparisons (null/SOUTH/WEST/NORTH/
       EAST/fallback; values unchanged 0/0/90/180/270/0); `AbstractSignRenderer` nested `LineSplitter` changed
       `private interface` → `public interface`; `Wolf` removed private nested `ClientAssetRef`, with
       `horizon$wolfAsset`/`getTexture()` using `ResourceLocation` directly with identical behavior;
       `CreativeModeTab` replaced anonymous `Output` (package-private `$1` in the named package) with named
       `public static final class HorizonOutput implements Output` with public `HorizonOutput(CreativeModeTab)`
       constructor and same accept/acceptAll behavior.
     - Hand-written new classes in `dev.horizon.*` with private nested constructor accesses are covered by the
       `FacadeGen` widening pass (not enumerated here).
  4. Post-attempt-3 static audit follow-up fixes (in source; attempts 4-10 STEP 2 facade builds compiled them
     clean; attempt 5 normal smoke reached only as far as `screen items probe` at line 1566, attempt 6 reached
     `selectors/nbt path probe` at line 1739, attempts 7-9 reached `entity variants probe` at line 1745 (passing
     in attempt 9), and attempt 10 PASS passed all probes including all lines after 1745):
     - `FacadeGen.merge()` (`java-host/tools/FacadeGen.java`) now adopts the hand-written superclass when it
       differs from vanilla (warning notes `(adopting hand-written)`, also adopts `h.signature`) and regenerates
       kept stub constructor bodies against the new superclass. Fixes VerifyError classes found in the audit:
       `EntityReference` (source record vs vanilla class; immediate `probeEntityVariants` path),
       `HitboxesRenderState`, `ModelLayerLocation`, `PartPose`, `Minecraft$GameLoadCookie` (source class vs
       vanilla record), `ClientboundContainerClosePacket`/`ClientboundContainerSetDataPacket` (source record vs
       vanilla class), `BoatRenderer`/`MinecartRenderer` (source extends `EntityRenderer` vs vanilla
       `AbstractBoatRenderer`/`AbstractMinecartRenderer`). Plus source hierarchy fix:
       `ArmedEntityRenderState extends LivingEntityRenderState` and `HumanoidRenderState extends
       ArmedEntityRenderState` to match vanilla `EntityRenderState <- LivingEntityRenderState <-
       ArmedEntityRenderState <- HumanoidRenderState`.
     - `FacadeGen.widenHwCrossClassAccess` now also scans copied vanilla callers, restricting widening to
       hand-written target classes (`hwTargets`); covers copied `ClientboundPlayerInfoUpdatePacket$Action`
       synthetic lambdas reading private fields of hand-written `Entry` (`comp_3324`/`comp_2889`/`comp_1112`).
     - `Bridge.setItems` now resolves `Items.*` field ids through `HorizonBlocks.namedField(f.getName())`
       instead of raw intermediary names (`field_*`), matching Blocks/Fluids so `Items.*` constants can be
       populated after `setItems`.
  Attempts 4-10 STEP 2 fresh-scratch facade builds (PASS rc=0, 20 s in attempts 4/5, 17 s in attempt 6, 19 s in
  attempt 7, 18 s in attempt 8, 18 s in attempt 9, 19 s in attempt 10) confirm these fixes compile clean; attempt
  5's normal smoke ran past all earlier probes (including `component streams`, `components/nbt`, `block render`,
  `block models`/`colors`, `structured text`, `recipe/villager`, `recipe book`, `merchant offers`, `select trade`,
  `recipe book flow`) and failed only on `screen items probe` at `java_host_smoke.rs:1566` (post-attempt-5 light
  source fix in `HorizonScreenItems.java`, passing in attempts 6-10); attempts 6-10 ran on through `screen items`,
  creative screen/search, all four mini hud probes, tweakeroo/item scroller features, snapshot variants and mixin
  targets (`ok=true loaded=38 failed=0 total=38 rows=43`); attempt 6 failed only on `selectors/nbt path probe` at
  `java_host_smoke.rs:1739` (post-attempt-6 `Scan.java` packrat `PURE_PREFIX` + `Util.growByHalf` fixes, now
  passing in attempts 7-10), and attempts 7-10 passed `selectors/nbt path probe` (`ok=true nbt=ok sel=ok pattern=ok
  minmax=ok wrapped=ok flag=ok entities=4 players=2`); attempts 7-8 failed only on `entity variants probe` at
  `java_host_smoke.rs:1745` (attempt 7: `ok=false error=NoSuchMethodError:'boolean
  net.minecraft.class_5762$class_5767.isCommon()'`; post-attempt-7 `HorizonVariantProbe.java` `isCommonVariant`
  reflection fix built and smoke-run by attempt 8: `ok=false bad=tropical-pattern,tropical-unpack`, the `isCommon()`
  error gone; post-attempt-8 TropicalFish fix validated by attempts 9 and 10: `entity variants probe: ok=true`
  tropical=DASHER/RED/BLUE), attempts 7-9 passed every probe through the feature classes (attempt 9 failed only
  the final missing-members assertion, fixed by four hand-written stubs), and attempt 10 PASS passed every
  asserted probe with EMPTY miss report.
- **Shared queue runner (attempt 10 latest Java host runtime PASS executed via queue dir
  `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-170205`, scratch
  `/tmp/opencode/jh-game-phase5-queue-ysqcqO`, complete archive at
  `.local/java-host-phase5-logs/attempt10-20261227-1710-PASS/` (1,047 files incl. `mixin-run/`, `mixin-work/`,
  `queue/`, `facadegen.log`, `README.txt`), marker `/home/carl/horizon-1.21.5-data/java-attempt10-done`; STATUS
  PASS, EXIT_RC 0, 214 s, battery 90%->89%, disk free 20,443,132 KiB -> 18,457,752 KiB; steps 1a/1b/2/3a/3b/4/5a/5b
  PASS, step 6 rustfmt informational INFO-DIFF rc=1; MixinAudit 539/20/114/92/0 on 765 rows / 301 exported
  classes; attempt 9 and attempt 8 history FAILs are superseded):**
  attempts 1-4 were driven by the shared ASTRA queue script
  `.local/java-host-phase5-logs/run-heavy.sh` with manifest `.local/java-host-phase5-logs/HEAVY-MANIFEST.md`
  (steps 1a/1b/2/3a/3b/4/5a/5b/6, persistent logs in `.local/java-host-phase5-logs/heavy-run/` — archived to
  `.local/java-host-phase5-logs/attempt3-20261227-0126/` after attempt 3 and to
  `.local/java-host-phase5-logs/attempt4-20261227-0546/` after attempt 4 — exit 10 on facade build failure, exit
  11 when Rust lib tests fail while the facade build passes). Attempts 5-10 and the preceding queue2
  attempts were driven by `/home/carl/horizon-1.21.5-data/shared-heavy-queue2.sh` (PID 1051542): queue2 attempt 1
  (08:02-08:06 UTC) passed STEP 1a (53/0) and STEP 1b (`horizon-client game::java_host::tests::` PASS after 221 s)
  and was then paused by the old 90% battery guard at battery 89%; the guards were subsequently patched to
  hysteresis (continue while battery >=20%, pause only below 20% and wait back to >=90%). Queue2 attempt 2
  (08:07:13 UTC, logged as attempt 5 here) passed STEP 1a/1b/2/3a (53/0, 12/0 / 1235 filtered, facade 20 s,
  smoke-example build 0 s) and failed STEP 3b normal smoke rc=101 / script EXIT_RC 20 in 4 s only on `screen items
  probe` (`java_host_smoke.rs:1566`); logs archived to `.local/java-host-phase5-logs/attempt5-20261227-0807/`.
  Attempt 6 (10:42:08 UTC, queue dir `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-104208`, logs
  archived to `.local/java-host-phase5-logs/attempt6-20261227-1042/`) passed STEP 1a/1b/2/3a (53/0, 12/0 / 1235
  filtered, facade 17 s, smoke-example build 0 s) and failed STEP 3b normal smoke rc=101 / script EXIT_RC 20 in
  4 s only on `selectors/nbt path probe` (`java_host_smoke.rs:1739`); its post-run packrat `PURE_PREFIX` +
  `Util.growByHalf` fixes were validated by attempts 7-10. Attempt 7 (11:33:09 UTC, queue dir
  `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-113309`, logs archived to
  `.local/java-host-phase5-logs/attempt7-20261227-1133/`) passed STEP 1a/1b/2/3a (53/0, 12/0 / 1235 filtered,
  facade 19 s, smoke-example build 0 s), passed the `selectors/nbt path probe` (`ok=true nbt=ok sel=ok pattern=ok
  minmax=ok wrapped=ok flag=ok entities=4 players=2`) and failed STEP 3b normal smoke rc=101 / script EXIT_RC 20
  in 4 s only on `entity variants probe` (`java_host_smoke.rs:1745`, `ok=false
  error=NoSuchMethodError:'boolean net.minecraft.class_5762$class_5767.isCommon()'`). Attempt 8 (12:47:18 UTC,
  queue dir `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-124718`, logs archived in
  `.local/java-host-phase5-logs/attempt8-20261227-1247/`) passed STEP 1a/1b/2/3a
  (53/0, 12/0 / 1235 filtered, facade 18 s built in 17 s, smoke-example build 0 s), passed the `selectors/nbt path
  probe` (`ok=true nbt=ok sel=ok pattern=ok minmax=ok wrapped=ok flag=ok entities=4 players=2`) and failed STEP 3b
  normal smoke rc=101 / script EXIT_RC 20 in 4 s only on `entity variants probe` (`java_host_smoke.rs:1745`,
  `ok=false bad=tropical-pattern,tropical-unpack`; the post-attempt-7 `isCommon()` error is gone). Attempt 9
  (15:53:48 UTC, queue dir `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-155348`, logs archived
  to `.local/java-host-phase5-logs/attempt9-20261227-1553/`) passed STEP 1a/1b/2/3a (53/0, 12/0 / 1235 filtered,
  facade 18 s), passed all probes through the feature classes (`entity variants probe: ok=true`
  tropical=DASHER/RED/BLUE) and failed STEP 3b normal smoke rc=101 / script EXIT_RC 20 in 4 s only at the final
  missing-facade-members assertion (`java_host_smoke.rs:1928`, four missing members fixed afterwards by four
  hand-written stubs). Attempt 10 (17:10:05 UTC, queue dir
  `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-170205`, logs archived in
  `.local/java-host-phase5-logs/attempt10-20261227-1710-PASS/`, marker
  `/home/carl/horizon-1.21.5-data/java-attempt10-done`) passed STEP 1a/1b/2/3a/3b/4/5a/5b (PASS rc=0, 214 s;
  53/0, 12/0 / 1235 filtered, facade 19 s, normal smoke 4 s `miss_report=EMPTY`, GUI smoke 5 s `miss_report=EMPTY`,
  mixin-export 5 s `exported_classes=301`, MixinAudit 1 s 539/20/114/92/0; rustfmt INFO-DIFF rc=1 informational).
  The script exits 20 on normal smoke failure (10 on facade build failure, 11 when Rust lib tests fail while the
  facade build passes).
- **Heavy pass commands (reference; attempt 10 PASS is the latest Java host runtime run and no further heavy run
  is needed for the Java host; final P0 tests and full Rust workspace/Python validation ran 2026-12-28/29, see
  **Final P0/P1 verification** below; kept for any future rerun):**
  - Build on a fresh scratch with the six mod jars (not committed; if the `/tmp` scratch is gone, re-download
    the exact Modrinth versions above): `HORIZON_JAVA_HOST_OFFLINE=1 bash java-host/build.sh <fresh-scratch>`
    (drop `OFFLINE=1` if the cached Maven jars need fetching); record rc, time, closure rounds, class counts,
    jar entries, facadegen WARNs.
  - Focused Rust tests (fast profile, `CARGO_TARGET_DIR=/home/carl/horizon-1.21.5-data/target
    RUST_MIN_STACK=268435456 CARGO_INCREMENTAL=0`, under the heavy-run/cargo-build flock):
    `cargo test --profile fast -p horizon-java-host --lib`,
    `cargo test --profile fast -p horizon-client --lib game::java_host::tests::`; plus
    `rustfmt --edition 2024 --check` on the touched Rust files.
  - Normal smoke: `cargo run --profile fast -p horizon-java-host --example java_host_smoke -- <scratch>`; GUI
    smoke: `HORIZON_SMOKE_OPEN_GUI=1 cargo run --profile fast -p horizon-java-host --example java_host_smoke -- <scratch>`
    (record rc, boot, draw ops, world render, miss report, outbox, probe lines).
  - MixinAudit: run the GUI smoke JVM with `-Dmixin.debug.export=true`; stage `workDir` (needs
    `build/facade.jar`, `game/client-intermediary.jar`, `tools/inter2named.tiny`), `<run>/.mixin.out/class`,
    `mixin-errors.txt` and the six mod jars; compile `java-host/tools/MixinAudit.java` against the tool
    classpath (`workDir/bin`, ASM/tool jars from the build) and run
    `java -cp <workDir/bin + tool jars> MixinAudit <workDir> <run>/.mixin.out/class <mixin-errors.txt> <mod jars...>`;
    record rows/exported classes and per-mod APPLIED/NA/NL/TNF/FAILED vs the Phase-4 history count
    (451/2/220/92/0) and the Phase-5 attempt-10 verified count (539/20/114/92/0, 301 exported classes).
  - Record the actual counts in any future rerun entry (attempt-10 PASS counts are recorded above); the old
    placeholder block is retired and replaced by the observed status note above.
- **MixinAudit:** Phase-5 steps 5a/5b are verified by attempt 10 PASS: GUI mixin-export PASS (`exported_classes=301`)
  and MixinAudit PASS (`rows=765`, `exported_classes=301`, **539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED /
  0 OTHER**; per mod itemscroller 40/0/0, litematica 44/0/5, fabric-networking-api-v1 35/2/11,
  fabric-resource-loader-v0 6/3/22, malilib 56/1/1, minihud 49/0/19, fabric-command-api-v2 7/0/1,
  tweakermore-v3.26.4-mc1.21.5 167/10/34 + 92 TNF, tweakeroo 135/4/21; NA breakdown: fabric-networking 2,
  fabric-resource-loader 3, malilib 1, tweakermore 10 = 8 "0 injection points matched" + 2 "no handler merged",
  tweakeroo 4). Steps 5a/5b were UNRUN in attempts 1-9 (attempts 2, 3, 5, 6, 7 and 8 after their STEP 3b normal
  smoke failures, attempt 4 after the STEP 1b compile failure where smoke did not run, attempt 1 after the STEP 2
  facade build failure, and attempt 9 after its final missing-members assertion), then ran and passed in attempt 10.
  The **Phase-4 MixinAudit is history**: 451 APPLIED / 2 NA / 220 NL / 92 TNF / 0 FAILED (765 rows, 207 exported
  classes; per mod Tweakeroo 115/0/45, TweakerMore 126/2/83 + 92 TNF, MaLiLib 54/0/4, MiniHUD 45/0/23, ItemScroller
  40/0/0, Litematica 35/0/14, fabric-networking-api-v1 28/0/20, fabric-command-api-v2 4/0/4,
  fabric-resource-loader-v0 4/0/27; the 2 remaining NOT APPLIED there were TweakerMore conditional-mixin
  restrictions). New `HorizonMixinTargetsProbe` loads the 38 classes behind the 43 bare NOT LOADED rows
  (target-coverage probe, not an audit run); its `ChunkMap.TrackedEntity` load was changed to
  `forceLoadNested(ChunkMap.class)` after the attempt-1 STEP 2 compile error and passes in attempts 6-10: `mixin
  targets probe: ok=true loaded=38 failed=0 total=38 rows=43 baseCommandBlockField=true modelBlockRendererCache=true
  failedClasses=-`.
- **Implemented features/files:** The feature bullets below describe implemented, statically reviewed source;
  attempt 10 PASS (latest Java host runtime) observed all heavy steps PASS (STATUS PASS, EXIT_RC 0, 214 s): STEP 1a
  `horizon-java-host --lib` 53 passed / 0 failed / 0 ignored in 0 s; STEP 1b `horizon-client --lib
  game::java_host::tests::` 12 passed / 0 failed / 1235 filtered in 178 s; fresh-scratch facade build PASS rc=0 in
  19 s (built in 19 s; `classes 9102, members mapped 86583, unmatched 0`; `HANDLE: copied 82, stubbed 1202 (6863
  members), hand-written 405`; `RENDER: copied 46, stubbed 181 (1230 members), hand-written 121`; `PURE: copied
  486, stubbed 0 (0 members), hand-written 0`; referenced directly by the mods: `[HANDLE/copy=62 classes/163
  members, HANDLE/stub=781 classes/2769 members, PURE/copy=138 classes/614 members, RENDER/copy=33 classes/126
  members, RENDER/stub=103 classes/318 members]`; facadegen.log 21,279 B, 222 lines, sha256
  `d0704c230e788f53e2d0f82ad3d0f84a1929709f514ca9323fcda8f8aecac9e3`; `inherited-name fixes applied: 422`; `widen
  cross-class access: 43 classes, 17 members (hand-written facade calls)`; 34 WARN lines (9 adopting hand-written
  super, 24 hand-written version ignored because class copied from vanilla, 1 folded build-time constant); clinit
  hazards 47; hand-written members not vanilla 1094; `closure rounds 6; classes copied=614 stubbed=1383 (stub
  members 8093) hw merged=526 hw new=144; jar entries 2144`; WARN lines 192-193
  `TropicalFish$Pattern`/`TropicalFish$Base`, 196-198 `CreativeModeTab$TabVisibility`/`$Row`/`$Type`, 211
  `Axolotl$Variant`), smoke-example build PASS rc=0 in 0 s (`Finished fast profile [optimized] target(s) in 0.13s`;
  only horizon-theme manifest lints warning), normal smoke PASS rc=0 in 4 s (`miss_report=EMPTY`; booted
  2.610623946 s, 4 HUD draw ops, world render 649 bytes / 1 op, tick median 157.4 us p99 1240.9 us, frame median
  172.8 us p99 2460.0 us, 49 probes `ok=true`, heap 62.2 MB / 10147 classes, `missing:` empty), GUI smoke PASS rc=0
  in 5 s (`miss_report=EMPTY`, 217 draw ops, 49 probes `ok=true`, heap 71.9 MB / 10226 classes, `missing:` empty),
  GUI mixin-export PASS rc=0 in 5 s (`exported_classes=301`, `miss_report=EMPTY`), MixinAudit PASS rc=0 in 1 s
  (`rows=765`, `exported_classes=301`, 539/20/114/92/0, FAILED=0), rustfmt informational INFO-DIFF rc=1. All probes
  pass including `entity variants probe: ok=true` (`tropical=DASHER/RED/BLUE`, `axolotl=BLUE/LUCY`), `variant
  factory probe: ok=true factory=24`, `renderers load probe: ok=true loaded=29/29`, `entity renderers probe:
  ok=true`, and all later probes (model light/ao, biome zoom/blend, special liquid, recipe book fidelity/seen,
  creative tabs/registry/extra items/feeds, chat screen/hooks/history/feed, tweakeroo/item scroller behavioral,
  feature classes). ONLY print-only non-fatal diagnostic: `ghost render probe: ok=false stage=create-schematic
  error=no-schematic-class` (not asserted). Normal/GUI/mixin-export miss reports are EMPTY. Attempt-9's four missing
  facade members are fixed; attempt-7 (Axolotl `isCommon()`), attempt-8 (tropical-pattern/tropical-unpack),
  attempt-9 (missing facade members) failures are all gone. Java Phase-5 track complete at attempt 10; source
  frozen after the final P0 fixes; no further heavy runs needed for the Java host (final P0 tests and full Rust
  workspace/Python validation ran 2026-12-28/29; see **Final P0/P1 verification** below).
  - **Entity rendering and variants (world snapshot v8):** per-entity variant data (`variant/variant2/variant3/
    color`, i16 size, `variant_id` registry keys, owner UUID, leash holder + delayed leash pos, 8 entity flags,
    villager XP) is encoded by Rust (`crates/horizon-java-host/src/wire.rs`,
    `crates/horizon-client/src/game/java_host.rs`) and applied by `HorizonWorld` via
    `Entity.horizon$setVariantData`; per-species real getters/registries: `Panda` genes, `Sheep` colour/sheared,
    `Cat`/`Wolf`/`Frog`/`Pig`/`Cow`/`Chicken` data-driven variants, `Horse` variant/markings, `Llama`
    variant/strength, `MushroomCow`/`Parrot`/`Salmon`/`Rabbit`/`Fox`/`TropicalFish`/`Axolotl` (package fixed to
    `animal.axolotl`), `VillagerData`/`VillagerType`/`VillagerProfession`/`Gossip`/`Brain`, `PaintingVariant`,
    `Creeper`/`Slime`/`MagmaCube`/`IronGolem` fields; `OwnableEntity`/`Leashable`/`EntityReference` implemented by
    `TamableAnimal`/`AbstractHorse`/`Mob`/`AbstractBoat`; `HorizonEntityFactory` updated; probe
    `HorizonVariantProbe` (direct + snapshot pig/zombie fields).
  - **Renderer facades:** hand-written `EntityRenderer`/`LivingEntityRenderer`/`MobRenderer` and render-state
    hierarchy (`EntityRenderState`..`PlayerRenderState`, `ItemEntityRenderState`, `ItemFrameRenderState`,
    `PaintingRenderState`, `HitboxesRenderState`), model skeleton (`Model`, `EntityModel`, `HumanoidModel`/
    `PlayerModel`, `ModelPart`, `ArmedModel`, `HeadedModel`, `RenderLayer`, `RenderLayerParent` trimmed to
    vanilla `getModel()`), `EntityRendererProvider`/`EntityRenderers` registry; special/projectile renderers
    (`PlayerRenderer`, `ArmorStandRenderer`, `ItemEntityRenderer` + its call sites, `ItemFrameRenderer`,
    `PaintingRenderer`, `ArrowRenderer`/`TippableArrowRenderer`/`SpectralArrowRenderer`, `ThrownItemRenderer`,
    `ThrownTridentRenderer`, `BoatRenderer`, `MinecartRenderer`, `TntRenderer`, `FallingBlockRenderer`,
    `ExperienceOrbRenderer`, `EndCrystalRenderer`, `LeashKnotRenderer`, `FireworkEntityRenderer`,
    `WindChargeRenderer`, `FishingHookRenderer`, `EvokerFangsRenderer`, `LightningBoltRenderer`, `NoopRenderer`);
    `EntityRenderDispatcher` renderer maps/prepare/state render chain/shouldRender;
    `BlockEntityRenderer`/`BlockEntityRenderDispatcher` real render/default renderer plus the
    `BlockEntityRenderers`-equivalent map; `BeaconRenderer`/`SpawnerRenderer`/`AbstractSignRenderer`/
    `SignRenderer`; `FogRenderer`/`WeatherEffectRenderer` mixin call sites; `LevelRenderer` uses the collected
    visible entities + `dispatcher.shouldRender`, adds a `renderEntity` hook site, `renderBlockEntities` prepare
    and `countRenderedSections`; schematic/ghost worlds get default box geometry while the main world runs hooks
    without double-drawing (Horizon renders natively); `LivingEntityRenderer.setupRotations` keeps vanilla's
    death-tilt `Mth.sqrt` call. Probes: `HorizonRendererProbe` (renderers load/entity renderers/ghost) and
    `HorizonGhostProbe` (Litematica synthetic schematic placement + config toggles + queued chunks + 3
    `renderWorld` frames + disabled negative frame, Tier A block/overlay counts).
  - **NBT and components:** tick snapshot `Stack` carries raw NBT via version 2 plus a `F_STACK_NBT` sparse tail
    after the cooldowns (index 0 carried, 1+i slots; `Bridge.SNAPSHOT` raised to 2 MiB); Java `Bridge.stack`
    parses network NBT via `ItemStack.parse` with the wire fields as fallback (smoke carried+slot fixture).
    Decorated-pot raw block-entity NBT is remembered from `BlockEntityData`/chunk packets and unioned into
    `collect_world_block_entities` as kind 8 `RawNbt`; the `DecoratedPotBlockEntity` facade preserves
    `sherds`/`item`/loot/unknown keys (smoke fixture pot at (107,70,-207)). `DataComponentType` has numeric ids and a real
    `STREAM_CODEC` (varint ids, NBT fallback value codec); `DataComponentPatch.STREAM_CODEC`/
    `DELIMITED_STREAM_CODEC` (length-prefixed values) and `TypedDataComponent.STREAM_CODEC` are real; real
    `ItemStack.MAP_CODEC` `{id,count,components}`. Smoke probe calls `probeDecoratedPot`,
    `probeSnapshotStackNbt`, `probeComponentStreams` are defined; the decorated-pot probe and `snapshot stack nbt
    probe` pass in attempts 5-10 (`slotOk=true slotDmg=50 slotName=Blade carriedOk=true carriedDmg=12
    carriedName=Carried`), and `probeComponentStreams` (which failed in attempt 3: `ok=false type=true
    patch=false delimited=false typed=false map=false`, `DataComponentPatch` access error fixed in source) now
    passes in attempts 5-10 (`ok=true type=true patch=true delimited=true typed=true map=true`);
    `components/nbt probe: ok=true` as well. The post-attempt-3 static audit confirmed the four latent
    cross-class accesses were the only ones in that class and the component package audit found no other;
    attempts 4-10 STEP 2 facade builds passed, confirming the fix compiles clean; Rust tests for the
    snapshot tail and decorated-pot union/signature are in source.
  - **Selectors and NBT paths:** full `NbtPathArgument` parser/evaluator (Rust-matching child/match-child, quoted
    keys, `[]`, negative `[n]`, SNBT filters, get/countMatching/getOrCreate/set/insert/remove, too-deep 512) and
    `EntitySelectorParser`/`EntitySelector`/`EntitySelectorOptions`/`SelectorPattern`/`MinMaxBounds`/
    `WrappedMinMaxBounds`/`CommandSourceStack` with `@p`/`@a`/`@r`/`@s`/`@e`/`@n`, name/UUID, type/tag/name/AABB/
    distance/limit/sort/gamemode/rotation/NBT filters and custom flags; probe `HorizonSelectorProbe`. Attempt 6
    ran this probe and it failed at its first parser call: `selectors/nbt path probe: ok=false
    error=CommandSyntaxException:Unexpected_trailing_data_at_position_0:_<--[HERE]`
    (`java_host_smoke.rs:1739`). Root cause: pure copied vanilla `net/minecraft/nbt/TagParser`/`SnbtGrammar*`
    call into `net/minecraft/util/parsing/packrat/**`, which `Scan` had classified HANDLE and stubbed; fixed in
    source after attempt 6 by adding `"net/minecraft/util/parsing/packrat/"` to `PURE_PREFIX` in
    `java-host/tools/Scan.java` so those parser classes are copied byte-for-byte from the vanilla client jar
    (static review of that fix also added vanilla `Util.growByHalf(int,int)` to hand-written
    `java-host/facade/net/minecraft/Util.java`, since copied packrat parser caches call it); **attempts 7-10
    validated that fix: `selectors/nbt path probe: ok=true nbt=ok sel=ok pattern=ok minmax=ok wrapped=ok
    flag=ok entities=4 players=2` passes.**
  - **Models and colours:** model feed **v3** (per-model AO flag; per-quad effective AO, block/sky light, colour,
    shade; strict validation; Rust all-registry-state feed + bare-id default entries, 16 MiB cap); `HorizonModels`
    v2/v3 parser, `HorizonBlockModel` per-quad light/AO metadata and `BakedQuad.lightEmission=max`;
    `ModelBlockRenderer`/`BlockRenderDispatcher` 10-arg `putBulkData` (baked colour blend) with gated cubic AO/
    flat shading and fed lights; biome colours 7 per id (grass, foliage, dry foliage, water, sky, fog, water fog);
    `BiomeManager` exact vanilla 8-corner fiddled zoom + SHA-256 `obfuscateSeed`, fed zoom seed/blend radius
    (`Host::set_biome_zoom_seed`/`set_biome_blend` -> `Bridge.setBiomeZoomSeed`/`setBiomeBlend`),
    `ClientLevel.getBlockTint` radius averaging + cache, `BiomeColors`/`BlockColors` averages, swamp grass
    `0x6A7039` fix, `Biome` dry/sky/fog/water-fog feeds; `LiquidBlockRenderer` flow/still sprites, weighted corner
    heights, 0.001 offsets, above/below light and biome water colour; `SpecialBlockModelRenderer` state-aware
    facing/multi-box/chest-bed-skull-shulker-pot geometry, beacon removed from the special path; probe
    `HorizonModelColorsProbe`.
  - **UI, protocol and chat:** container content/slot/cursor/inventory/data ops (`wire::screen`), `Remote` Java
    menu capture + versioned resend in `java_host_world` (which maps Horizon's `Screen::Inventory` menus to
    facade `Bridge.openScreen` kinds 1 inventory / 2 merchant / 3 crafting and `Screen::Creative` to kind 4
    (creative screen draw ops 140 and creative search observed in attempts 6-10) through the helper
    `java_facade_screen`; every other screen closes the facade screen),
    `Host::open_screen_with`/`set_screen_items`,
    `Bridge.openScreen(kind, containerId, titleJson)`/`setScreenItems`,
    `HorizonScreenItems.apply`/`probeScreenItems`, replayable
    `ClientboundSetCursorItemPacket`/`SetPlayerInventoryPacket`/`ContainerSetDataPacket`/
    `ContainerClosePacket`, fixed container 0 vs open menu routing in `ClientPacketListener.handleContainerContent`/
    `handleContainerSetSlot`, `AbstractContainerMenu` data slots + dense `initializeContents`. Creative tabs real
    model (`CreativeModeTab`, 14-tab `CreativeModeTabs`, `BuiltInRegistries.CREATIVE_MODE_TAB`,
    `HorizonCreativeTabs` feed parser + recipe/feed gating, `CreativeModeInventoryScreen` real tabs/54 slots/
    search, legacy 5-tab fallback when unfed) with Rust `wire::creative` feed from `Creative`. (The creative
    screen draw ops 140 / creative search probe were observed in attempts 6-10; the creative tabs/tab
    registry/extra items/feed/behavioral probes after `entity variants probe` all pass in attempt 10 PASS.)
    Recipe book fidelity
    (5×4=20/page paging, `PlaceRecipeHelper` centred shaped ghost, `GhostSlots` cycling + `SlotSelectTime`,
    category filtering, `RecipeBookCategories`/`SearchRecipeBookCategory`/`RecipeCollection`/`RecipeBookPage`,
    `ClientRecipeBook` collections, `SlotDisplay` Tag/WithRemainder/AnyFuel variants, `Ingredient`
    multi-alternative, `horizon$clickRecipe` sends `PlaceRecipe` + `RecipeBookSeenRecipe`), recipe wire **v2**
    (cell option lists, category 0..12 mapping with furnace blocks/food swap, group, requirements, ghost v2) +
    `HorizonRecipes` parser. Chat `GuiMessage`/`GuiMessageTag` records, real `ChatComponent` lists/history, real
    `ChatScreen` EditBox/history/input/hover call site, `CommandHistory` (50 cap), `ChatListener`,
    `ClientPacketListener.sendChat/sendCommand/handlePlayerChat`, Rust outbox Message kinds 1/2 send chat/command,
    `Remote` `java_player_chat` capture + `Host::player_chat_json` -> `Bridge.playerChatJson`; probes
    `HorizonChatProbe`/`Bridge.probePlayerChatFeed`/`probeCreativeFeed`; functional `HorizonFeatureProbe`
    (Tweakeroo freecam/fly/chat timestamp/shulker stacking/placement restriction; ItemScroller click/sort/craft/
    villager favourites) wired print-only in smoke; `HorizonMixinTargetsProbe`; `BaseCommandBlock.updateLastExecution`
    added.
  - **Server integration smoke:** HUD metadata payload updated to `version=1` (matching the existing
    `game/server_mods/servux.rs` `HUD_VERSION=1` / MiniHUD 0.35.2 expectation) with a compact Carpet mobcaps
    exact-token assertion; server-mods fixes confirmed present by static read (and current server source:
    `HUD_VERSION=1` is sent for HUD metadata packet type 1 and spawn metadata packet type 3, `mobcap_line` emits
    the compact `3/70,1/10,...` format, and logger metadata/payload types 7/8 are supported/advertised
    server-side); the footer path uses the real `horizon_server_mods::loggers` builders. Attempts 6-10
    observed all four mini hud probes passing in normal smoke (attempt 5 failed earlier at the `screen items
    probe` before reaching them at the time; GUI smoke and MixinAudit runtime are verified by attempt 10 PASS,
    MixinAudit 539/20/114/92/0; the Phase-4 451/2/220/92/0 count is history): `hud metadata` gives
    `spawn=123,64,-456 spawnValid=true radius=5 seed=9876543210 seedValid=true hudServux=true
    hudVersion=servux-fabric-1.21.5-0.6.1`, and `carpet footer` gives `tps=17.5 mspt=60.0 tpsValid=true
    carpet=true mobcapValid=true mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`. MiniHUD 0.35.2 limitations remain:
    it has no TIS MSPT integration, ignores Servux logger types 7/8 (its packet enum lacks them), expects
    version 1 and the compact mobcap string, and gets TPS/MSPT/mobcaps from the Carpet tab-list footer only;
    it requests only types 2/4/6; loggers 7/8 remain sent for clients that support them.
  - **Files changed (Phase 5):** Rust: `crates/horizon-java-host/src/{wire.rs,lib.rs}`,
    `crates/horizon-java-host/examples/java_host_smoke.rs`,
    `crates/horizon-client/src/game/{java_host.rs,remote.rs}`; shared Rust `crates/horizon-core/src/biome.rs`
    (`BiomeZoom::seed` added); the server-mod helpers in
    `crates/horizon-client/src/game/server_mods/{servux.rs,loggers.rs}` were checked for the smoke and already
    carried the fixes (no server-mod source changes needed). Java facade: new probes/feeds `HorizonVariantProbe`,
    `HorizonRendererProbe`, `HorizonGhostProbe`, `HorizonSelectorProbe`, `HorizonModelColorsProbe`,
    `HorizonScreenItems`, `HorizonCreativeTabs`, `HorizonChatProbe`, `HorizonFeatureProbe`,
    `HorizonMixinTargetsProbe`, plus the modified `HorizonRecipes` (recipe wire v2 parser; not new); hand-written
    entity renderer/render-state/model/renderer-registry and the
    special/projectile/block-entity renderer families under `net/minecraft/client/renderer/`; per-species variant
    getters/registries, `OwnableEntity`/`Leashable`/`EntityReference` and `DecoratedPotBlockEntity` under
    `net/minecraft/world/entity/` and `.../block/entity/`; command/selector/NBT path classes (`NbtPathArgument`,
    `EntitySelectorParser`/`EntitySelector`/`EntitySelectorOptions`/`MinMaxBounds`/`WrappedMinMaxBounds`/
    `CommandSourceStack`); UI/protocol/chat classes (`GuiMessage`, `GuiMessageTag`, `ChatComponent`, `ChatScreen`,
    `CommandHistory`, `ChatListener`, `CreativeModeTab`, `CreativeModeTabs`, recipe-book classes,
    `DataComponentType`/`DataComponentPatch`/`TypedDataComponent`, replayable container packets); the
    `DataComponentPatch` constructor/`map`/`encodePatch`/`decodePatch` visibility fix and the post-attempt-3
    `FacadeGen` fixes in `java-host/tools/FacadeGen.java` (`stub()` vanilla nest membership filtering,
    `merge()` hand-written `ACC_PUBLIC` propagation, hand-written superclass adoption/signature copy with stub
    constructor regeneration, the `widenHwCrossClassAccess` post-pass and its copied-caller scan restricted to
    `hwTargets`); `ArmedEntityRenderState`/`HumanoidRenderState` hierarchy fix and `Bridge.setItems` `Items.*`
    named-field lookup; post-attempt-3 cross-package source-hazard fixes in `SpecialBlockModelRenderer`
    (`horizon$yRot` explicit `if`s),
    `AbstractSignRenderer` (`LineSplitter` public), `Wolf` (no private `ClientAssetRef`; `ResourceLocation`
    direct) and `CreativeModeTab` (named public `HorizonOutput`); updates to
    `HorizonWorld` (v8), `Bridge`, `HorizonModels` (v3), `HorizonBlockModel`, `HorizonBiomes`/`BiomeManager`/
    `Biome`, `ClientLevel`, `BlockColors`/`BiomeColors`, `LiquidBlockRenderer`/`SpecialBlockModelRenderer`/
    `ModelBlockRenderer`/`BlockRenderDispatcher`, `EntityRenderDispatcher`/`BlockEntityRenderDispatcher`/
    `BlockEntityRenderer`/`LevelRenderer`/`FogRenderer`/`WeatherEffectRenderer`, `ItemEntityRenderer`,
    `AbstractContainerMenu`, `ClientPacketListener`, `Outbox`, `BaseCommandBlock` (`updateLastExecution` added);
    `java-host/facade/net/minecraft/util/context/ContextMap.java` already existed before this slice (not newly
    added). No source edits were made during attempt 4 or attempt 5; their STEP 2 fresh-scratch facade builds
    compiled the frozen source clean (PASS rc=0 in 20 s each, same counts, no facadegen WARN lines observed in the
    build log tail). The post-attempt-5 light source edit was in
    `java-host/facade/dev/horizon/host/HorizonScreenItems.java`: temporarily suppress ItemScroller's crafting-fix
    config via reflection (`horizon$itemScrollerConfig`/`horizon$configBoolGet`/`horizon$configBoolSet`;
    `CLIENT_CRAFTING_FIX`, fallback `MOD_MAIN_TOGGLE`; save/restore in `finally`; absent mod safe) and build the
    probe's isolated inventory with the real player (`new CraftingMenu(4, new Inventory(player, null))`), probe
    state/expectations unchanged — compiled clean by attempts 6-10's STEP 2 facade builds and
    runtime-validated by attempts 6-10's passing `screen items probe`. The post-attempt-6 light source edits are in
    `java-host/tools/Scan.java`: add `"net/minecraft/util/parsing/packrat/"` to `PURE_PREFIX` so all packrat
    parser runtime classes behind pure copied `net/minecraft/nbt/TagParser`/`SnbtGrammar*` are copied byte-for-byte
    from the vanilla client jar instead of stubbed; and `java-host/facade/net/minecraft/Util.java`: add the vanilla
    helper `public static int growByHalf(int old, int min) { return Math.max(min, old + (old >> 1)); }` (found
    missing during static review of the packrat `PURE_PREFIX` fix because copied packrat parser caches call
    `net.minecraft.Util.growByHalf(int,int)`, so caches/scopes grow instead of hitting stub 0-capacity arrays in
    `TagParser.parseCompoundFully`/SNBT parsing). Those post-attempt-6 edits were built/smoked by attempt 7
    (STEP 2 facade build PASS rc=0, 19 s, closure rounds 6, `PURE: copied 486`, `HANDLE: copied 82, stubbed 1201
    (6840 members), hand-written 402`, `RENDER: copied 46, stubbed 181 (1230 members), hand-written 121`,
    `classes copied=614 stubbed=1382 hw merged=523 hw new=144; jar entries 2143`, 34 facadegen WARN lines, 47
    clinit hazards; STEP 3b `selectors/nbt path probe: ok=true nbt=ok sel=ok pattern=ok minmax=ok wrapped=ok
    flag=ok entities=4 players=2`) and again by attempts 8-10 (STEP 2 facade builds PASS rc=0; the same
    `selectors/nbt path probe` line passes). The post-attempt-7 light source edit is in
    `java-host/facade/dev/horizon/host/HorizonVariantProbe.java`: added reflection helper `isCommonVariant(Object)`
    that finds the non-static boolean field on the copied vanilla `Axolotl$Variant` enum (`setAccessible(true)`
    -> `getBoolean`) and replaced the two `axo.getVariant().isCommon()` calls with it; variant identity checks
    unchanged. Static-reviewed clean; built and smoke-run by attempts 8-10 (STEP 2 facade builds PASS rc=0;
    attempt 8 got past `isCommon()` and failed only the `entity variants probe` on `bad=tropical-pattern,
    tropical-unpack`; attempts 9-10 passed the `entity variants probe`). The post-attempt-8 TropicalFish fix is in
    `java-host/facade/net/minecraft/world/entity/animal/TropicalFish.java` (instance `getPattern()` maps the
    snapshot `horizon$variant` 0..11 index via bounds-checked `Pattern.values()[id]` fallback KOB; static
    `packVariant` uses `pattern.getPackedId() & 65535` with base/colour ids masked `& 255`; static
    `getPattern(int)` unchanged) and the probe expectation in
    `java-host/facade/dev/horizon/host/HorizonVariantProbe.java` updated from `3 | 14<<16 | 11<<24` to
    `3<<8 | 14<<16 | 11<<24` (DASHER.getPackedId()=768); static review done; validated by attempts 9-10 (`entity
    variants probe: ok=true`, tropical=DASHER/RED/BLUE). Post-attempt-9 fixes: four hand-written facade stubs
    (`ClientPacketListener.getSuggestionsProvider()` returning null, new `CraftingInput.java`, new
    `FeatureFlagSet.java`, new `SharedConstants.java`), validated by attempt 10 PASS. Facadegen (attempt 10 log)
    lines 192-193 still warn `TropicalFish$Pattern`/`TropicalFish$Base` hand-written version ignored (copied from
    vanilla), lines 196-198 `CreativeModeTab$TabVisibility`/`$Row`/`$Type` ignored, and line 211 `Axolotl$Variant`
    ignored. No source edits were made during attempts 4-8 (their STEP 2 fresh-scratch facade builds compiled
    the then-current source clean: PASS rc=0 in 20 s in attempts 4/5, 17 s in attempt 6, 19 s in attempt 7, 18 s
    in attempt 8); attempts 9 and 10 ran on the post-attempt-8/post-attempt-9 frozen source (facade builds PASS
    rc=0 in 18 s and 19 s).
- **Remaining after this slice (not fixed / pending):** **Heavy verification is observed PASS in attempt 10
  (latest Java host runtime run; STATUS PASS, EXIT_RC 0; all heavy steps 1a/1b/2/3a/3b/4/5a/5b PASS, STEP 6 rustfmt
  informational INFO-DIFF rc=1; MixinAudit 539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED on 765 rows, 301
  exported classes; normal/GUI/mixin-export miss reports EMPTY); single-player/LAN in-game verification and
  server in-game verification remain UNRUN (no full game run); source frozen after the final P0 fixes and full
  Rust workspace/Python validation ran 2026-12-28/29 (see **Final P0/P1 verification** above); Java Phase-5
  track complete.**
  Attempt 10 (latest Java host runtime PASS) ran 2026-12-27 17:10:05-17:13:39 UTC (19:10:05-19:13:39 EET), 214 s; battery
  90% -> 89%; disk free start 20,443,132 KiB / end 18,457,752 KiB (gate 15,728,640 KiB; queue.log JOB-END
  disk_free_kb=18,457,008); scratch `/tmp/opencode/jh-game-phase5-queue-ysqcqO`; queue dir
  `/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-170205`; complete archive at
  `.local/java-host-phase5-logs/attempt10-20261227-1710-PASS/` (1,047 files incl. `mixin-run/`, `mixin-work/`,
  `queue/`, `facadegen.log` 21,279 B / 222 lines, `smoke-normal-java-latest.log`,
  `smoke-normal-java-actual.log`+`.gz`, `README.txt`); marker `/home/carl/horizon-1.21.5-data/java-attempt10-done`.
  STEP 1a `horizon-java-host --lib` PASS rc=0 0 s (53 passed, 0 failed); STEP 1b `horizon-client --lib
  game::java_host::tests::` PASS rc=0 178 s (12 passed, 0 failed, 1235 filtered); STEP 2 fresh-scratch facade
  build PASS rc=0 19 s (built in 19 s; `classes 9102, members mapped 86583, unmatched 0`; `HANDLE: copied 82,
  stubbed 1202 (6863 members), hand-written 405`; `RENDER: copied 46, stubbed 181 (1230 members), hand-written
  121`; `PURE: copied 486, stubbed 0 (0 members), hand-written 0`; referenced directly by the mods:
  `[HANDLE/copy=62 classes/163 members, HANDLE/stub=781 classes/2769 members, PURE/copy=138 classes/614 members,
  RENDER/copy=33 classes/126 members, RENDER/stub=103 classes/318 members]`; archived facadegen.log 21,279 B,
  222 lines, sha256 `d0704c230e788f53e2d0f82ad3d0f84a1929709f514ca9323fcda8f8aecac9e3`; `inherited-name fixes
  applied: 422`; `widen cross-class access: 43 classes, 17 members (hand-written facade calls)`; 34 WARN lines (9
  adopting hand-written super, 24 hand-written version ignored because class copied from vanilla, 1 folded
  build-time constant `ChunkPos.<clinit>: 12`); clinit hazards 47; hand-written members not vanilla 1094;
  `closure rounds 6; classes copied=614 stubbed=1383 (stub members 8093) hw merged=526 hw new=144; jar entries
  2144`; WARN lines 192-193 `TropicalFish$Pattern`/`TropicalFish$Base`, 196-198
  `CreativeModeTab$TabVisibility`/`$Row`/`$Type`, 211 `Axolotl$Variant`); STEP 3a smoke-example build PASS rc=0
  0 s (`Finished fast profile [optimized] target(s) in 0.13s`); STEP 3b normal smoke PASS rc=0 4 s
  (`miss_report=EMPTY`; booted 2.610623946 s, 4 HUD draw ops, world render 649 bytes / 1 op (MaLiLib
  `debug_lines` `Lines`, 24 vertices), tick median 157.4 us p99 1240.9 us, frame median 172.8 us p99 2460.0 us,
  49 probes `ok=true`, heap 62.2 MB / 10147 classes, `missing:` empty; only print-only non-fatal `ghost render
  probe: ok=false stage=create-schematic error=no-schematic-class`; `renderers load probe: ok=true loaded=29/29`);
  STEP 4 GUI smoke PASS rc=0 5 s (`miss_report=EMPTY`; 217 draw ops; 49 probes `ok=true`; heap 71.9 MB / 10226
  classes; `missing:` empty); STEP 5a mixin-export PASS rc=0 5 s (`exported_classes=301`, `miss_report=EMPTY`);
  STEP 5b MixinAudit PASS rc=0 1 s (`rows=765`, `exported_classes=301`, 539/20/114/92/0) — details in the
  attempt-10 block above; STEP 6 rustfmt informational INFO-DIFF rc=1.
  Attempt history (brief): attempt 9 (2026-12-27 15:53:48-15:54:11 UTC, 23 s, 99%; archived
  `.local/java-host-phase5-logs/attempt9-20261227-1553/`, marker `/home/carl/horizon-1.21.5-data/java-attempt9-done`)
  passed STEP 1a/1b/2/3a (53/0, 12/0, facade 18 s) and all probes through the feature classes (`entity variants
  probe: ok=true` tropical=DASHER/RED/BLUE; non-fatal `renderers load probe: ok=false 0/29` and `ghost render
  probe: ok=false no-schematic-class`) and failed normal smoke rc=101 only at the final missing-members assertion
  (`java_host_smoke.rs:1928`; four missing members: `ClientPacketListener.getSuggestionsProvider()`,
  `CraftingInput.of(IIList)` (45), `FeatureFlagSet.of()` (18), `SharedConstants.getCurrentVersion()`), fixed
  post-attempt-9 by four hand-written stubs and validated by attempt 10; steps 4-6 UNRUN. Attempt 8
  (2026-12-27 12:47:18-12:47:40 UTC, 22 s, 99%; archived `.local/java-host-phase5-logs/attempt8-20261227-1247/`)
  passed STEP 1a/1b/2/3a (53/0, 12/0, facade 18 s) and failed normal smoke rc=101 at `java_host_smoke.rs:1745`
  only on `entity variants probe` (`ok=false bad=tropical-pattern,tropical-unpack`; post-attempt-7 Axolotl
  `isCommon()` error gone; post-attempt-6 packrat fix validated: `selectors/nbt path probe: ok=true`), with the
  remaining ~28 probes, miss report and steps 4-6 UNRUN/SKIPPED; post-attempt-8 TropicalFish fix validated by
  attempts 9-10. Attempt 7 (2026-12-27 11:33:09-11:33:32 UTC, 23 s, 99%) passed STEP 1a/1b/2/3a (53/0, 12/0,
  facade 19 s) and failed normal smoke rc=101 at `java_host_smoke.rs:1745` only on `entity variants probe`
  (`ok=false error=NoSuchMethodError:'boolean net.minecraft.class_5762$class_5767.isCommon()'`), after passing
  `selectors/nbt path probe`; its post-attempt-7 `HorizonVariantProbe.java` `isCommonVariant` reflection fix was
  built and smoke-run by attempt 8 (the `isCommon()` error is gone). Attempt 6 (2026-12-27 10:42:08-10:42:30 UTC,
  22 s, 100%) passed STEP 1a/1b/2/3a (53/0, 12/0, facade 17 s) and failed normal smoke only on `selectors/nbt path
  probe` at `java_host_smoke.rs:1739` (`Unexpected_trailing_data_at_position_0`), fixed by `Scan.java` packrat
  `PURE_PREFIX` + `Util.growByHalf` and validated in attempts 7-10. Attempt 5 (2026-12-27 08:07:13-08:07:37 UTC,
  24 s, 90%) passed STEP 1a/1b/2/3a (53/0, 12/0, facade 20 s) and failed normal smoke only on `screen items probe`
  at `java_host_smoke.rs:1566`, fixed in `HorizonScreenItems.java` and validated in attempts 6-10. Attempt 4
  (2026-12-27 05:46:47-05:47:52 UTC, 65 s, 98%->95%) passed STEP 1a (53/0) and the facade build (20 s) but
  failed STEP 1b rc=101 in 45 s on the unrelated gameplay `crates/horizon-client/src/game/commands/items.rs`
  build-script parse error. Attempt 3 (2026-12-27 01:26:27-01:26:51 UTC, 24 s, 100%) passed STEP 1a/1b (53/0,
  12/0), STEP 2 (18 s) and STEP 3a (1 s), then normal smoke failed rc=101 at `java_host_smoke.rs:1266` on
  `component streams probe` (`DataComponentPatch` cross-class access), fixed in source afterwards (now passing in
  attempts 5-10); attempts 4-10 passed STEP 2 facade builds confirming the post-attempt-3 `DataComponentPatch`
  visibility fixes, `FacadeGen` `stub()`/`merge()`/`widenHwCrossClassAccess` fixes, hand-written superclass
  adoption/constructor regeneration, `ArmedEntityRenderState`/`HumanoidRenderState` hierarchy, copied-caller
  widening restricted to `hwTargets`, `Bridge.setItems` `Items.*` named-field lookup, four cross-package facade
  source-hazard fixes, post-attempt-5 `HorizonScreenItems.java` fix, post-attempt-6 packrat `PURE_PREFIX` +
  `Util.growByHalf` fixes, post-attempt-7 `HorizonVariantProbe.java` `isCommonVariant` fix and post-attempt-8
  TropicalFish fix compile clean. Attempt 2 failed normal smoke at `java_host_smoke.rs:1036` with three runtime
  errors fixed in source; attempt 1 failed the facade build with two javac errors (both fixed; carried in attempts
  2 through 10). Post-attempt-8 TropicalFish fix (validated in attempts 9-10): copied vanilla `TropicalFish$Pattern`
  (`class_1474$class_1475`) uses `packedId = base.id | (patternIndex << 8)` (KOB=0, DASHER=768=0x300) and
  `Pattern.byId(int)` is sparse packedId lookup (`byId(3)` = KOB), while Horizon snapshot `horizon$variant` stores
  the pattern index 0..11; hand-written outer
  `java-host/facade/net/minecraft/world/entity/animal/TropicalFish.java` used
  `Pattern.byId(this.horizon$variant)` and `packVariant` used `pattern.ordinal()`; fixed to map
  `horizon$variant` via bounds-checked `Pattern.values()[id]` (fallback KOB), `packVariant` uses
  `pattern.getPackedId() & 65535` with base/colour ids `& 255`, static `getPattern(int)` unchanged; probe
  `java-host/facade/dev/horizon/host/HorizonVariantProbe.java` expected packed updated from
  `3 | 14<<16 | 11<<24` to `3<<8 | 14<<16 | 11<<24` (DASHER.getPackedId()=768); validated `entity variants probe:
  ok=true tropical=DASHER/RED/BLUE` in attempts 9 and 10. Post-attempt-9 fixes: four hand-written stubs
  (`ClientPacketListener.getSuggestionsProvider()` returning null, `CraftingInput.java`, `FeatureFlagSet.java`,
  `SharedConstants.java` (`getCurrentVersion()`→`DetectedVersion.BUILT_IN`, `getProtocolVersion()`→770)), validated
  by attempt 10 PASS.
  `HorizonGhostProbe` depends on reflection and is designed for smoke only (Tier A
  block/overlay counts; entity/BE ghost geometry may be partial); in attempt 10 the print-only probe printed
  `ghost render probe: ok=false stage=create-schematic error=no-schematic-class` (non-fatal diagnostic, not
  asserted) and is not claimed passing. Entity render ramps are
  minimal generic boxes for schematic worlds (no per-species models/skins/animations); renderer hooks run but
  real-world geometry remains Horizon-native. The model feed has no runtime JSON loading (all registry states +
  bare-id default entries are fed; the six mods add no block JSON; unfed synthetic states fall back to VoxelShape
  AABBs). Biome blend/zoom is implemented; synthetic-fixture probes all pass in attempt 10 (`biome zoom probe
  ok=true`, `biome blend probe ok=true`, `model light/ao probe ok=true`, `special liquid probe ok=true`, `recipe
  book fidelity/seen probes ok=true`; zoomed biome lookup only when a nonzero seed
  is fed). Liquid/special renderers are improved but still approximations (no chest openness
  animation, sign text, banner patterns or dynamic skin textures). Remote screen mapping covers Horizon's
  inventory, merchant, crafting and creative screens (facade `Bridge.openScreen` kinds 1/2/3/4; creative is
  mapped from `Screen::Creative` by `java_facade_screen` and its screen/search observed in attempts 6-10
  (creative screen draw ops 140 / creative search probe), with creative tabs/tab registry/extra items/feed
  probes all passing in attempt 10); other
  server menu types (chest/furnace/etc.) still
  close the facade screen rather than opening a generic container screen. `HorizonScreenItems` op 6
  CLOSE is parsed but Rust screen wire ops are still 1..5. Recipe wire v2 category mapping is best-effort; the
  creative op tab feed is synthesized when missing; chat click/hover events are still ignored; `GuiMessage` lists
  are minimal. MixinAudit rows still include NOT LOADED/class-never-loaded/TNF rows (latest verified attempt 10
  PASS: 539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED; rows=765, 301 exported classes; the Phase-4
  451/2/220/92/0 at 207 exported classes is history).
  Tweakeroo/ItemScroller behavioural probes are print-only in smoke (both observed `ok=true` in attempt 10).
  Server in-game verification of the server mods still requires a real headless game run.

**Final P0/P1 verification (2026-12-28/29):** Final P0 fixes/tests passed: `launch_api` **PASS rc=0** 615 s
(`/home/carl/horizon-1.21.5-data/heavy-queue/p0-verify-20261228-190949/launch_api.attempt1.log`, 4/0);
`custom_component_wire` **PASS rc=0** 128 s (`.../p0b-verify-20261229-075950/custom_component_wire.log`, 1/0
after the `custom.rs` 1.21.5 container/pot fix); `horizon-protocol --lib --tests` **PASS rc=0**
(`.../p0b-protocol-20261229-082836.log`, 209 passed / 0 failed / 13 ignored + 1 passed). The full Rust workspace
`cargo test --profile fast --workspace --lib --bins --tests --no-fail-fast` was **PASS rc=0** in 1382 s with ALL
targets green (`/home/carl/horizon-1.21.5-data/heavy-queue/p1-final-20261229-083235/rust-workspace.log`),
including `horizon-java-host` 53 passed / 0 failed, `horizon-client` 1210/0/37 ignored, `horizon-client-lib`
2040/0/73 ignored (`game::java_host` tests included), `horizon-client-render` 1525/0/45 ignored and
`horizon-command` 58/0; `weighted_provider` 3/3 PASS after correcting `weighted.rs` (vanilla decodes all-zero
weights OK and only sampling errors; reverted zero-total rejection, expectations corrected); `lan_bot` 18/18 PASS.
Python unittest discovery: 673 tests, 1 failure + 17 errors + 1 skipped; the 18 documented environment waivers
are 17 missing `.github/workflows/*.yml` + 1 missing `.git` metadata; triage fixed 16 genuine stale-test/fixture
drifts across 12 files (54 pure-Python tests pass); rust-fixture tests ran with no genuine failures
(`.../python-unittest.log`). Java/Fabric host attempt 10 PASS rc=0 remains the latest observed Java host runtime
run; source is frozen after the final P0 fixes (no more heavy runs needed for the Java host). The print-only
ghost render probe is still `ok=false` non-fatal; rustfmt is informational INFO-DIFF; single-player/LAN in-game
verification is still UNRUN; MiniHUD 0.35.2 limitations remain unchanged.

## Current limitations

*Note (2026-12-25, Phase 4; updated 2026-12-27 for attempt 10 PASS and 2026-12-28/29 for final P0/P1
verification): this list is historical and some statements are superseded by the **Phase-5 continuation slice**
immediately above (attempt 10 PASS is the latest Java host runtime result: all heavy steps PASS, MixinAudit 539
APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED on 765 rows / 301 exported classes, normal/GUI/mixin-export miss
reports EMPTY, Java Phase-5 track complete) and by the **Final P0/P1 verification (2026-12-28/29)** note above
(P0 tests PASS, full Rust workspace PASS rc=0 with all targets green, Python unittest discovery triaged to 18
documented environment waivers with no genuine failures, source frozen after the final P0 fixes) and by
the **Phase-4 continuation slice** above it (world snapshot v7 entity `name_json` and block-entity payload kind 9
`RawNbtWithPayload`, per-mob entity hierarchy + `HorizonEntityFactory`, `ComponentSerialization`/`JsonOps` +
`RegistryOps` components with click/hover/score/selector/NBT, block-model feed v2 weighted/multipart/position
seeding + `neoforge_data.color`, biome climate modifiers, multi-box special renderers and liquid per-corner
heights, player-list/recipe-book-settings/ghost-recipe/styled-HUD op 10/outbox ops 7/8, creative search and chat
history; the Phase-4 MixinAudit 451 APPLIED / 2 NA / 220 NL / 92 TNF / 0 FAILED at 207 exported classes is
history), and by the **Phase-3 continuation slice** and 2026-12-25 fixes above it (world snapshot v6 entity
fields, extended item records and `RawNbt` kind 8, Rust baked block-model and biome-colour feeds, structured text
components, remote menu/recipe/merchant/outbox wiring, MiniHUD/Servux/Carpet end-to-end smoke; the Phase-3
MixinAudit 434/2/237/92/0 is history; the `options_fixes.rs:372` lifetime blocker is fixed and render tests pass).
The smoke miss report (missing facade members) was **EMPTY** in both normal and GUI Phase-4 runs and is **EMPTY**
again in attempt 10 PASS (normal smoke, GUI smoke and mixin-export). Attempt 10 (latest Java host runtime PASS)
ran 2026-12-27
17:10:05-17:13:39 UTC / 19:10:05-19:13:39 EET, 214 s; battery 90% -> 89%; disk free 20,443,132 KiB -> 18,457,752
KiB, gate 15,728,640 KiB (queue 18,457,008); scratch `/tmp/opencode/jh-game-phase5-queue-ysqcqO`, queue dir
`/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-170205`, complete archive at
`.local/java-host-phase5-logs/attempt10-20261227-1710-PASS/` (1,047 files incl. `mixin-run/`, `mixin-work/`,
`queue/`, `facadegen.log`, `README.txt`), marker `/home/carl/horizon-1.21.5-data/java-attempt10-done`; **STATUS
PASS, EXIT_RC 0**; STEP 1a 53/0 in 0 s; STEP 1b 12/0 / 1235 filtered in 178 s; STEP 2 facade build PASS rc=0 in
19 s (built in 19 s; `classes 9102, members mapped 86583, unmatched 0`, `HANDLE: copied 82, stubbed 1202 (6863
members), hand-written 405`, `RENDER: copied 46, stubbed 181 (1230 members), hand-written 121`, `PURE: copied
486, stubbed 0 (0 members), hand-written 0`, closure rounds 6 / classes copied=614 stubbed=1383 hw merged=526 hw
new=144 / jar entries 2144, facadegen.log 21,279 B / 222 lines, sha256
`d0704c230e788f53e2d0f82ad3d0f84a1929709f514ca9323fcda8f8aecac9e3`, 34 WARNs, clinit 47, hw members 1094);
STEP 3a PASS rc=0 0 s; STEP 3b normal smoke PASS rc=0 4 s (`miss_report=EMPTY`, 49 probes `ok=true`, booted
2.6106 s, 4 HUD draw ops, world render 649 bytes / 1 op, `missing:` empty); STEP 4 GUI smoke PASS rc=0 5 s
(`miss_report=EMPTY`, 217 draw ops, 49 probes `ok=true`); STEP 5a mixin-export PASS rc=0 5 s
(`exported_classes=301`); STEP 5b MixinAudit PASS rc=0 1 s (`rows=765`, 301 exported classes,
539/20/114/92/0); STEP 6 rustfmt informational INFO-DIFF rc=1; only print-only non-fatal diagnostic
`ghost render probe: ok=false stage=create-schematic error=no-schematic-class` (not asserted); `renderers load
probe: ok=true loaded=29/29`. Attempt-9 history: STEP 1a/1b/2/3a PASS, all probes through the feature classes
passed, normal smoke FAIL rc=101 only at the final missing-members assertion (four members, fixed by four
hand-written stubs); steps 4-6 UNRUN. Attempt-8 history: STEP 1a/1b/2/3a PASS, normal smoke FAIL rc=101 at
`java_host_smoke.rs:1745` only on `entity variants probe` (`bad=tropical-pattern,tropical-unpack`), fixed by the
post-attempt-8 TropicalFish fix validated in attempts 9-10. Attempt-7 history: STEP 1a/1b/2/3a PASS, normal smoke
failed rc=101 at `java_host_smoke.rs:1745` only on `entity variants probe` (`isCommon()` `NoSuchMethodError`),
fixed afterwards by the `HorizonVariantProbe.java` `isCommonVariant` change built/smoked by attempt 8.
Attempt-6 history: STEP 1a/1b/2/3a PASS (53/0, 12/0, facade 17 s), normal smoke failed rc=101 at
`java_host_smoke.rs:1739` only on `selectors/nbt path probe`, fixed afterwards by `Scan.java` packrat
`PURE_PREFIX` + `Util.growByHalf` and passing in attempts 7-10. Attempt-5 history: STEP 1a/1b/2/3a PASS (53/0,
12/0, facade 20 s), normal smoke failed rc=101 at `java_host_smoke.rs:1566` only on `screen items probe`, fixed
afterwards in `HorizonScreenItems.java` and passing in attempts 6-10. Attempt-4 history: STEP 1a PASS (53/0) and
facade build PASS (20 s), then STEP 1b failed rc=101 in 45 s on the unrelated gameplay `items.rs` build-script
parse error, so steps 3a-6 were skipped. Attempt-3 history: Rust tests and facade/smoke-example builds passed,
normal smoke failed on the component streams probe with a `DataComponentPatch` cross-class access error fixed
afterwards, followed by post-attempt-3 static nest/remap visibility fixes in `FacadeGen` and four facade source
hazards, then follow-up static audit fixes (`FacadeGen` hand-written superclass adoption/constructor
regeneration, render-state hierarchy, copied-caller widening, `Bridge.setItems` `Items.*` named-field lookup);
attempt 2 failed `advanced components probe` and attempt 1 failed the facade build with two javac errors, both
fixed in source. The post-attempt-8 TropicalFish fix is in
`java-host/facade/net/minecraft/world/entity/animal/TropicalFish.java` and the probe expectation in
`HorizonVariantProbe.java` (copied vanilla `TropicalFish$Pattern` packedId layout `base.id | (patternIndex << 8)`
with sparse `byId`; snapshot `horizon$variant` holds pattern index 0..11; `getPattern()` maps via
`Pattern.values()[id]` fallback KOB and `packVariant` uses `pattern.getPackedId() & 65535` with base/colour ids
`& 255`; probe expected packed updated to `3<<8 | 14<<16 | 11<<24`, DASHER.getPackedId()=768), validated in
attempts 9-10. Post-attempt-9 fixes: four hand-written stubs (`ClientPacketListener.getSuggestionsProvider()`,
`CraftingInput.java`, `FeatureFlagSet.java`, `SharedConstants.java`), validated by attempt 10 PASS. Remaining
unverified/limited: single-player/LAN in-game verification is UNRUN (no full game run), server in-game
verification still requires a real headless game run, the print-only `ghost render probe` remains non-fatal
`ok=false` (`no-schematic-class`, not asserted/not claimed passing), the Phase-5 MixinAudit is verified
(539/20/114/92/0, 301 exported classes) and the Phase-4 MixinAudit (451/2/220/92/0, 207 exported classes) is
history, STEP 6 rustfmt is informational INFO-DIFF rc=1 (not a gate), and MiniHUD 0.35.2 limitations remain.
Where this list conflicts with those sections, the dated sections above are authoritative.*

- **World data**: block, fluid, light and biome states are wired only for the player's local 5×5 chunk
  region (80×80, at least 32 blocks each way, full build height; was 3×3/48×48 before 2026-12-25; 16 MiB
  `Bridge.WORLD`, snapshot v7, was v5); positions outside it read as air, zero light and
  the empty biome placeholder, so far ray traces or schematic verification beyond the region still see air. Entities are wired from a 64-block radius around the player;
  entities farther away are not in the list, and entity details not carried by the snapshot are approximated:
  since Phase 4 there is a hand-written per-mob entity hierarchy + `HorizonEntityFactory` (see the Phase-4
  section above; players still use `LocalPlayer`/`RemotePlayer`), while variant getters/panda genes etc. remain
  stubbed and `OwnableEntity`/`Leashable` are not explicitly implemented by mob classes;
  equipment/inventory, NBT, velocity, effects, vehicle/passengers and pose codes (0..17) are carried since Phase
  3, other players' creative/spectator flags come from the player list when listed (otherwise defaulted), and
  entity names carry component JSON `name_json` after plain `name` (player tab-list display names from
  `Remote.tab_players`). Block entities are sent for that same region from Horizon's live client block-entity
  map (block entities Horizon does not model as `BlockEntity` objects, such as enchanting tables, bells,
  conduits, comparators, daylight detectors and decorated pots, are not present; raw network NBT is carried only
  as a side map, so decorated pots are skipped); Phase 3 kind 8 `RawNbt` loads arbitrary NBT for mod block
  entities and Phase 4 kind 9 `RawNbtWithPayload` wraps the existing compact payload with full network NBT
  (id/x/y/z) for vanilla modelled block entities and mod merge updates, while the compact payload fields remain
  as listed (no sign click events/filtered text, container custom names/loot tables/lock, furnace/brewing
  progress or spawner potentials beyond the next entity id), the facade is read-only (edits do not reach
  Horizon), and out-of-region/unloaded positions return null. The schematic world now owns chunk data:
  hand-written `ChunkAccess`/`LevelChunk`/`ChunkSource` (`LevelChunk.setBlockState` updates sections and
  creates/removes block entities via `EntityBlock.newBlockEntity`, reading `Level.isClientSide` for Litematica's
  `MixinWorldChunk`), so real Litematica `WorldSchematic`/`ChunkManagerSchematic`/`ChunkSchematic` work in
  standalone tests; facade `ChunkStatus.FULL` is still a null stub field, so `LevelChunk.getPersistedStatus()`
  returns null; schematic loading is still unwired, and though world-space block/indexed/text draws and block
  models from the Rust baked-model feed (Phase 3; Phase 4 feed v2 weighted/multipart/position seeding, no runtime
  JSON model loading in Java) now exist, Litematica's
  ghost-block rendering is not yet verified end to end.
  Light and biome data cover only the local 5×5 chunk region: out-of-region or unloaded positions return zero
  light and the empty biome placeholder. `Level.getLightEngine()` is wired on `ClientLevel`/`ClientChunkCache`
  (returns a `LevelLightEngine` whose block/sky layers answer snapshot light via `HorizonWorld`, plus
  `LevelLightEngine.EMPTY`) and on Litematica's `WorldSchematic` (`ChunkManagerSchematic`'s engine with
  `FakeLightingProvider`/`DataLayer`); `Level.getBrightness`/`getRawBrightness` remain the cheap direct path.
  `getSkyDarken()` is derived from day time with clear
  weather (rain/thunder are not carried); facade `Biome` objects carry real registry keys/ids and since Phase
  3/4 fed colours, base temperature/downfall and dark_forest/swamp grass modifiers (`BIOME_INFO_NOISE`); biome
  blend radius/noise blending is not applied and resource/data tags are not carried. The block/fluid/biome/light region snapshot
  refreshes on block/chunk/entity revisions with the same throttle as blocks (light changes from a relight
  follow the block revision or the 100-tick safety net). Properties are approximated:
  booleans, integers and common enums (`facing`/`axis`/`half`/`face`/`type`/`hinge`/`part`/`shape`/
  `attachment`/`leaves`/`mode`/`orientation`) get typed values, other enum values stay strings,
  `setValue`/`rotate`/`mirror` return the same state, and a block's default state is only its first snapshot
  state (or a placeholder before it appears). Shapes use the exported outline boxes (collision is a full cube
  for `full_collision` blocks, otherwise the outline); fluid height/flow/shape are approximated from the
  amount. Heightmap queries map `WORLD_SURFACE*` to the precomputed surface height and
  `OCEAN_FLOOR`/`MOTION_BLOCKING*` to the precomputed motion-blocking height (the no-leaves predicate is not
  carried). `ClientLevel`'s `ClientChunkCache` now answers `getChunk`/`getChunkNow`/`getChunkForLighting`/
  `hasChunk` with snapshot-backed `ClientSnapshotChunk`s (`sections[]` lazily filled from the live snapshot,
  non-air sections, real heights/biomes/block-entity queries; air/empty outside the region), invalidated when
  the snapshot's `players()` identity token changes; MiniHUD's light-level overlay (`overlayLightLevel`) now
  works instead of NPE-ing on a null chunk (standalone chunk probe 40/40). Sections of a cached snapshot chunk
  do not feed mutations back to live reads (`getBlockState` reads `HorizonWorld`) and invalidation relies on
  the `players()` identity because `HorizonWorld` exposes no sequence accessor.
  Litematica's ray trace and block/entity queries inside the region now see real blocks and nearby
  entities; its schematic world now holds chunk data through the facade chunk/lighting classes (standalone
  `WorldSchematic`/`ChunkManagerSchematic`/`ChunkSchematic`/`FakeLightingProvider` test passes), with
  `DIMENSION_TYPE` and biome registry fallbacks; the host now has world-space block/indexed/text draws, styled
  world text and block models from the Rust baked-model feed (Phase 3/4 feed v2: weighted/multipart/position
  seeding, `neoforge_data.color`, biome climate modifiers, multi-box special renderers, liquid per-corner heights;
  no runtime JSON model loading in Java, unfed states still VoxelShape AABBs), but Litematica's
  ghost-block rendering has not been verified end to end (no synthetic schematic render probe).
  Block-entity NBT calls are synthesized (see the NBT slice above: `id`/`x`/`y`/`z`, container `Items` +
  `CustomName`/loot keys, sign/banner/command-block/spawner/beehive/lectern/jukebox/campfire/chiseled-bookshelf/
  furnace keys, `ItemStack`/`Entity`/`LivingEntity`/`Player` save/load) with partial loading only; since
  2026-12-25 `ItemStack` keeps a component map/raw tags, `BlockEntity`/`Entity` keep raw NBT backing and
  `RandomizableContainer` parses loot tables. Phase 3/4 supersede the earlier gaps: `HorizonComponents` uses
  `ComponentSerialization.CODEC` + `JsonOps` with click/hover/insertion/font/score/selector/NBT and
  `toJson`/`fromJson`, hand-written `DelegatingOps`/`RegistryOps` + `RegistryAccess.createSerializationContext`
  make `Component.Serializer` work, item custom-name/`HorizonNbt` round-trips pass, raw NBT from the server is
  carried for vanilla modelled and mod block entities, and snapshot entity names carry `name_json` component
  JSON; remaining: NBT component resolution/path/selector are minimal, `DataComponentType.STREAM_CODEC`/
  `DataComponentPatch` stream codecs are still no-op, `ItemStack.MAP_CODEC` is id/count only, raw block-entity
  NBT is a side map (decorated pots skipped), and the block-entity snapshot stays read-only with the compact
  payload fields above.
  MiniHUD lines depending on local block/fluid/height/light/biome/
  entity/block-entity queries (looking-at block, block info, nearby entities, light level, biome,
  sign/container inspection, …) get real values. Tab-list/time/spawn/system-chat forwarding for MiniHUD is
  implemented 2026-12-24 and verified on both sides: the `net.rs` config phase (`net::tests::` 24 passed,
  untouched 2026-12-25), `horizon-java-host` JNI methods (23 tests passed 2026-12-24; 27 on 2026-12-25; 44 in
  Phase 4), `game/remote.rs`/`game/java_host.rs` (`horizon-client` `game::java_host::tests::` 4 passed on
  2026-12-24 and 2026-12-25, 7 in Phase 4; including `pending_config_payloads_keep_order_and_are_bounded`) and
  the `java_host_smoke` example (rc=0); 2026-12-25 smokes show MiniHUD sending real Servux payloads in the
  outbox (`servux:structures`, `servux:debug_service`, `minecraft:register`; `Bridge.joinWorld` seeds the
  channels + `carpet:hello`). Phase 3 verified Servux structures, `servux:hud_metadata` spawn/radius/seed and
  Carpet tab-list TPS/MSPT/mobcap parsing end to end with the real `horizon-server-mods` builders, and Phase 4
  reconfirmed them; server helpers now use `HUD_VERSION=1` (sent for HUD metadata packet type 1 and spawn
  metadata packet type 3) and the compact `mobcap_line` (static/unit-test confirmed; historical Phase-3/4
  annotation: runtime MiniHUD smoke after these server fixes was UNRUN at the time, and later normal smoke
  attempts 6-10 observed the four MiniHUD/Servux/Carpet probes passing; GUI smoke/MixinAudit runtime
  were UNRUN then, later verified by attempt 10 PASS (GUI smoke PASS; MixinAudit 539/20/114/92/0; Phase-4
  451/2/220/92/0 is history)), while MiniHUD 0.35.2 still lacks TIS MSPT integration and
  ignores `hud_metadata` logger types 7/8 (its
  packet enum lacks them; logger metadata/payload types 7/8 are supported/advertised server-side, and MiniHUD
  0.35.2 gets TPS/MSPT/mobcaps from the Carpet tab-list footer only; see the Phase-4 section).
- **Drawing**: the wire supports text, solid fill, vertical gradients (`GuiGraphics.fillGradient`, top and bottom
  colours), sprites (`GuiGraphics.blitSprite`, mapped to Horizon's GUI sprite atlas and nine-sliced from the
  sprite's metadata), textures (`GuiGraphics.blit`, a source texel region of a GUI texture), meshes
  (quads/triangles rendered as fills with the first vertex colour; other modes logged), and items. Mod-jar assets
  are extracted by the new `game/java_assets.rs` into `<gameDir>/.horizon-cache/javamods-assets` (`javamods` pack),
  `HudAtlas::pack` walks `textures/<folder>` for non-`minecraft` namespaces, and `ui::sprite_atlas_keys` tries the
  raw normalised sprite key before the `gui/sprites` fallback (all implemented and verified 2026-12-24: the
  `horizon-client-render` `hud.rs`/`ui.rs` halves — `hud::tests::other_namespaces_texture_folders_pack_under_their_namespace`
  1 passed, `ui::tests::sprite_atlas_keys_tries_the_raw_sprite_before_the_gui_fallback` 1 passed, full `ui::tests::`
  155 passed / 2 ignored, `hud::tests::` filter 57 passed — and `game/java_assets.rs` — `game::java_assets::tests::`
  3 passed, 0 failed: `no_javamods_folder_gives_no_pack`, `a_broken_jar_leaves_no_stamp`,
  `assets_are_extracted_and_reused_until_a_jar_changes`; `horizon-client` lib tests now compile and pass after the
  sibling `game/persist.rs` fix). Rotated poses are approximated by axis-aligned bounds like Fill/Gradient. Since
  2026-12-25 the `blitSprite` source-region overload emits `SPRITE_REGION` op 9 and Rust `ui::blit_sprite_region`
  crops the source region (previously it drew the whole sprite in the region box), and HUD textured
  vertex-consumer draws via `MultiBufferSource`/`RecVertexConsumer.emitHud`/`RecPass.recordHud` reach DrawList
  `MESH_UV` op 8 and `SPRITE_REGION` op 9 (HUD line-strip modes are still not drawn). Mod PNGs are loaded by
  `SimpleTexture`/`TextureManager` for real dimensions and sampler binding; the
  atlas extraction above is intended to let world space-2 (sprite-local) draws for mod textures resolve in the
  in-game path (which is not yet exercised end to end for mod textures; before the extraction they mapped to white
  and logged once); the render-side sprite-key mapping is tested, and the raw-key candidate covers blocks-atlas
  sprite ids from `blitSprite(TextureAtlasSprite)`. The world-space render hook is exercised (`Bridge.renderWorld` / `Host::render_world`, called once
  by the smoke): the world wire carries `WORLD_MESH` (untextured), `WORLD_MESH_UV` (`uv_space` 0 none / 1
  global atlas UVs / 2 sprite-local UV + UTF-8 texture id), `WORLD_TEXT` (view-space anchor, world blocks
  per font pixel, argb, shadow/see-through/background flags, UTF-8 text) and `WORLD_TEXT_STYLED` op 4 (2026-12-25:
  styled runs carrying bold/italic/underline/strikethrough/obfuscated/colour/shadow-colour and the exact
  background colour; plain strings without a background keep op 3; Rust `Text` spans + `name_tag_quads_bg`); the
  Rust side maps UV spaces per
  triangle (missing textures -> white + log once) and draws world text through `game.name_tag_quads`
  (camera-facing billboard, shadow pass, background once, through-walls flag, existing op/vertex caps).
  Textures/samplers bind labelled atlas textures so sampler ids reach the wire. World-render hooks injected into
  `LevelRenderer.renderLevel` (TweakerMore world-render-post `popMatrix` local, Tweakeroo
  `popPush`/`addWeatherPass`) apply. Block models: Phase 3 added the Rust baked-model and biome-colour feeds
  (`Bridge.setBlockModels`/`setBiomeColors`), and Phase 4 adds feed v2 (baked-model table + per-state
  Single/Weighted/Multipart choices, `neoforge_data.color` folded into vertex colour, per-position seeding in
  `HorizonBlockModel`), the biome climate feed with dark_forest/swamp grass modifiers and `BIOME_INFO_NOISE`,
  multi-box special-renderer geometry and per-corner `LiquidBlockRenderer` heights; models are still fed from
  Rust (no runtime JSON model loading in Java), unfed states fall back to VoxelShape AABBs, `neoforge_data`
  light/ambient_occlusion fields and biome blend radius/noise blending are not carried, and special/liquid
  renderers remain approximations; the `ModelBlockRenderer` instance-vs-static assumption remains, there is no
  per-face UV rotation beyond placement and culls are conservative. World styled text carries
  `FormattedCharSequence` styles/colours and exact background; HUD styled text is now carried by op 10
  (`DrawList.TEXT_STYLED`, Rust `DrawOp::TextStyled`/`HudBatch::text_styled`, Java `Font`/`GuiGraphics` style
  runs). `GuiGraphics.renderTooltipInternal`
  now draws tooltips (border/background fill, text lines,
  `positioner.positionTooltip(guiWidth(), guiHeight(), x, y, w, h)` hook call, `pose.pushPose`/`popPose`) and
  `renderComponentHoverEffect` renders `ShowText`/`ShowItem`; durability/cooldown bars in `renderItemDecorations`
  and source-region sprite cropping were implemented 2026-12-25 (snapshot `Stack` stride 24 with damage/max
  damage + cooldown tail, `ItemStack` horizonDamage/horizonMaxDamage, `ItemCooldowns`/`Player.getCooldowns`,
  `horizon-items::cooldowns::snapshot`; the smoke `durability/cooldown` probe passes). The other world-space render events
  (`DebugRenderer`/MaLiLib world-last hooks) are not called;
  HUD (`Gui.render`) and an open facade screen's `Screen.render` remain the recorded draw paths. Window sizes and
  depth-far now propagate to the facade (2026-12-25: `Host::render_world(..., window:[i32;2], depth_far:f32)`
  JNI `(FDDDFFFIIF)V`; `Bridge.renderWorld` updates Window sizes, `GameRenderer.horizon$setDepthFar` and the
  reversed zero-to-one `Matrix4f.setPerspective(fov, aspect, depthFar, 0.05, true)`; checkpoint
  `render view probe: fov=70.00 far=768.00 w=1708 h=960 aspect=1.7792`).
- **Outbox**: mod container clicks are predicted by Horizon's menu engine and sent (pickup, quick move, swap, clone,
  throw, quick craft, pickup all); action-bar messages go to the overlay message. Chat lines are only logged to the
  host's stderr. Other serverbound packets are logged as unsupported. A mod's custom payload goes out
  as a `ServerboundCustomPayloadPacket` while joined (data up to 32767 bytes, else dropped). The configuration
  phase is wired: `Event::Configuring`/`Event::ConfigPayload` in `net.rs`, a `config_phase`/tab-list/time/spawn/
  system-chat capture in `remote.rs` (`java_host_end_configuration()` runs before `r.config_phase = false` on
  `Event::Joined`/`Event::Reconfigured`, so payloads drained during end_configuration pass the `CustomPayload` gate),
  `java_host.rs` driving `Host.begin_configuration`/`config_payload`/`finish_configuration`/`abort_configuration`
  and flushing tab list/time/spawn/system chat (MiniHUD's `handleTabListCustomisation`/`handleSetTime`/
  `handleSetSpawn`/`handleSystemChat` hooks), and the `Outbox` `CustomPayload` arm sending via
  `Remote::send_custom_payload` (Fabric `CONFIGURATION_C2S` while configuring, `PLAY_C2S` otherwise; packet encoding
  follows `Session::send_custom_payload`'s `configuring` atomic) — implemented and verified 2026-12-24; the `net.rs`
  side is verified by `horizon-client-lib --lib net::tests::` (24 passed, including
  `configuration_forwards_custom_payloads_and_starts_with_configuring` and
  `session_custom_payload_follows_the_connection_phase`), the `horizon-java-host` JNI methods by 23 tests plus the
  `java_host_smoke` example (rc=0), and the `remote.rs`/`java_host.rs` side by the `horizon-client` lib tests
  (`game::java_host::tests::` 4 passed, including `pending_config_payloads_keep_order_and_are_bounded`; sibling
  `game/persist.rs` fixed by its owner, no edits in our files). Server custom payloads
  (Servux, Carpet, ...) go into the facade's `ClientCommonPacketListenerImpl.handleCustomPayload`
  (`Bridge.customPayload`; configuration payloads via `Bridge.configCustomPayload`), queued while the host boots
  or its facade world has not joined yet. 2026-12-25: both smokes now observe real client-side MiniHUD Servux
  payloads in the outbox — `servux:structures [4,0]`, `servux:debug_service [5,10,0]`, `minecraft:register` (a
  six-channel Servux list seeded by `Bridge.joinWorld` together with `carpet:hello` before `handleLogin`), then
  repeated structures/debug payloads — plus 4 `ContainerClick` ops; server-side Servux responses/
  `servux:hud_metadata` data and Carpet TPS/mobcap parsing remain unverified end to end (server mods are owned
  separately), and `ServerboundSelectTradePacket` from the outbox is unsupported.
- **Screens**: Horizon's facade maps the inventory screen to kind 1, and the 2026-12-25 slice adds
  `Bridge.openScreen` kinds 2 (merchant, `SampleMerchant` with 2 offers, 103 draw ops) and 3 (crafting, 111 draw
  ops) alongside 1 (inventory), with hand-written `MerchantMenu`/`Offers`/`Offer`/`Merchant`/`ItemCost`/
  `MerchantResultSlot`, `MerchantScreen`/`CraftingScreen`/`RecipeBookComponent`/`GhostSlots`/`ClientRecipeBook` and
  `AbstractRecipeBookScreen`; Horizon itself still only maps its inventory screen to the facade, so the merchant
  and crafting screens are exercised through `Host::open_screen` 2/3/`Bridge.openScreen` and Rust remote-menu
  mapping is not wired; server recipe-book entries, merchant offers and select-trade packets are not forwarded to
  Java (`ClientRecipeBook` stays empty in game); `RecipeDisplayEntry` resolution supports ItemStack/Item/Composite
  `SlotDisplay` only. Other Horizon screens close
  the facade screen. Mods that open their own facade screen (MaLiLib config GUI) render and take input while playing.
  The 2026-12-24 screen/chat/tooltip slice makes these much more complete: `Screen.renderWithTooltip`,
  `AbstractContainerScreen.render`/`getTooltipFromContainerItem`, `InventoryScreen.renderBg` + hand-written
  `CreativeModeInventoryScreen` (`renderBg`/`refreshSearchResults` call sites only), hand-written `ChatComponent`
  (vanilla `allMessages`/`trimmedMessages`, `clearMessages`, `addMessage*`, bounded queue, `render`/`getScale`/
  `getHeight`; hook/list-only — real chat history and formatting are not modelled), minimal `PlayerTabOverlay`,
  `Gui` `chat`/`tabList` created in the constructor plus `renderVignette`/`renderCrosshair`/`renderEffects`/
  `renderScoreboardSidebar` → `displayScoreboardSidebar`/`renderChat`/`renderTabList`/`getCameraPlayer`, and
  `GuiGraphics` tooltip rendering/`renderComponentHoverEffect`. Not every vanilla widget/GUI member is
  implemented; `host.miss_report()` lists every facade member hit but still stubbed, with call counts. After the
  6-mod run the smoke miss report had four single-call stubs; after the schematic-world facade and
  Tweakeroo/TweakerMore hook slices it was three (`Block.getFriction()F`,
  `ClientboundLoginPacket.simulationDistance()I`, `CommandBuildContext.simple(...)`, with
  `DimensionSpecialEffects.forType` already implemented); after the facade cleanup slice it was empty, and it
  stayed **empty** in both the normal and `HORIZON_SMOKE_OPEN_GUI=1` smoke of the 2026-12-24 slice (149 draw ops,
  no hook errors), and again in both 2026-12-25 runs (GUI 217 draw ops, world render unchanged 649 bytes / 1 op,
  no hook exceptions or stack traces). Closed 2026-12-25: durability/cooldown bars in
  `GuiGraphics.renderItemDecorations`, source-region sprite cropping, `BlockItem.setBlockEntityData`/DataComponents/
  `DataComponentType`. Known gaps/stubs not hit by the current smoke: `CreativeModeInventoryScreen` tabs/search
  are heuristic (Phase 4 wires tabs/search filtering/render/mouse/scroll/char, not vanilla tabs/operator tab; the
  search UI is minimal), `ChatScreen` is minimal (`ChatComponent` stores history and renders; `GuiMessage` lists
  are type-only, no command history/suggestions), `MobEffectTextureManager.get` returns null, per-block
  friction/speed/jump values are only 0.6F/1.0F defaults, uncalled `LevelRenderer.renderHitOutline`/
  `addParticleInternal` stubs remain, recipe-book list/ghost mapping is simplified (no container content/slot
  packet forwarding to Java, crafting result/grid not simulated, merchant payment slots minimal), and TIS MSPT
  sync is not loaded.
- **Tweakeroo / ItemScroller / TweakerMore**: all three initialize and tick in the 6-mod host smoke. For
  Tweakeroo and TweakerMore the client game-loop, render/pick, input, FOV, world-render, GUI/chat and screen hooks
  now apply (`runTick`/`startAttack`/`startUseItem`/`handleKeybinds`, `KeyMapping` `MAP`/`set`/`click`,
  `GameRenderer.render`/`getFov`/`renderLevel`/`pick`/`bobView`/`renderItemInHand`, `ItemInHandRenderer`,
  `Camera.getFluidInCamera`, `LevelRenderer.renderLevel` profiler + model-view-stack hooks, `setupRender` camera
  sections/`prevCam`/`ViewArea.repositionCamera`, `collectVisibleEntities` + `Camera.getEntity` ordinal,
  `Minecraft.pickBlock`/`clearClientLevel`/`Gui.onDisconnected`, `MultiPlayerGameMode` `useItem`/
  `startDestroyBlock` call sites, `LocalPlayer.getAttackStrengthScale`, `allowsMultiplayer`, custom-payload
  handler, `Gui` `renderCrosshair`/`renderTabList`/`displayScoreboardSidebar`/`renderChat`, `ChatComponent`,
  `InventoryScreen`/`CreativeModeInventoryScreen` `renderBg`, `LivingEntity.hasEffect`/`LevelRenderer.doesMobEffectBlockSky`,
  `GuiGraphics.renderTooltipInternal`; latest verified audit is Phase-5 attempt 10 PASS (765 rows, 301 exported
  classes: 539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED; per mod itemscroller 40/0/0, litematica 44/0/5,
  fabric-networking-api-v1 35/2/11, fabric-resource-loader-v0 6/3/22, malilib 56/1/1, minihud 49/0/19,
  fabric-command-api-v2 7/0/1, tweakermore 167/10/34 + 92 TNF, tweakeroo 135/4/21; see the Phase-5 attempt-10
  block above). Historical Phase-4 audit (765 rows, final 2026-12-25 Phase 4, 207 exported classes; NOT APPLIED
  figures are the audit's NOT* column = NOT APPLIED + NOT LOADED + FAILED): Tweakeroo APPLIED 115 / 0 NA / 45 NL,
  TweakerMore 126 / 2 NA / 83 NL (+92 TARGET CLASS NOT IN FACADE), ItemScroller 40 / 0 / 0, Litematica 35 / 0 /
  14, MiniHUD 45 / 0 / 23, MaLiLib 54 / 0 / 4, Fabric networking 28 / 0 / 20, Fabric command API 4 / 0 / 4,
  Fabric resource loader 4 / 0 / 27; total 451 APPLIED / 2 NA / 220 NL (43 + 177 class-never-loaded) / 92 TNF /
  0 FAILED = +17 APPLIED / −17 NOT LOADED vs Phase 3 (434/2/237/92/0), zero regressions; see the Phase-4 slice
  above for the newly APPLIED hooks and the 2 remaining NOT APPLIED), but feature-level behaviour — Tweakeroo's
  tweaks, ItemScroller's scrolling/container actions, TweakerMore's options — is still partly unverified. Phases
  3/4 closed `doWorldLoad` `setUsesAuthentication`, `MultiPlayerGameMode` `destroyBlock`/`Block.destroy`,
  `startPrediction`/`performUseItemOn`/lambda, `LocalPlayer` `aiStep`/portal/sprint, all 40 ItemScroller mixins
  (merchant/crafting/recipe-book/effects-in-inventory screens), `DebugScreenOverlay` render/hooks, the Phase-3
  server/login/beacon/conduit/chunk-border/light-texture rows, the Phase-4 `AbstractHorse`/`Piglin`/`Skeleton`
  rows and the TweakerMore `EntitySelector`/`SimpleContainer` accessors; remaining audit rows in attempt 10 are
  20 NA (incl. TweakerMore conditional-mixin restrictions `schematicProPlace` useItemOn HEAD and
  `ofUnlockF3FpsLimit` `DebugScreenOverlay.render` TAIL; need OptiFabric/conflict), 114 NOT LOADED rows
  (class-never-loaded) from unopened features, 92 TweakerMore TNF rows, uncalled `renderHitOutline`/
  `addParticleInternal` stubs,
  `ChatScreen` minimal (`ChatComponent` now stores history/renders; `GuiMessage` lists are type-only),
  `CreativeModeInventoryScreen` tabs/search heuristic (search UI minimal), ItemScroller mass-craft/villager
  favourite behaviour only classload/singleton verified (reflection probes verify freecam/fly-speed/placement/
  chat-timestamp and ItemScroller recipeStorage/villagerStorage singletons), entity render defaults/render
  matrices still stubs (default renderers null; variant getters/panda genes etc. stubbed; `OwnableEntity`/
  `Leashable` not explicitly implemented by mob classes; projectile rendering not modeled), Litematica ghost
  rendering still not verified end to end, and the remaining snapshot/block-model/component-NBT/server-coordination
  limits listed in the Phase-4 slice. Config-phase payloads, tab-list/time/spawn/system-chat forwarding,
  Servux/Carpet payload paths and mod-PNG extraction into Horizon's shared atlas are implemented and verified
  2026-12-24/25: the `net.rs` config phase (24 `net::tests::` passed; untouched 2026-12-25), the
  `horizon-java-host` (44 tests passed for Phase 4), the `java_host_smoke` example (rc=0 both runs, empty misses,
  4 `ContainerClick` ops, real MiniHUD Servux custom payloads), the render-side `HudAtlas::pack`/
  `ui::sprite_atlas_keys` mapping (hud/ui tests 57/154 passed, with 1 unrelated `options_ui` failure and 2
  language-data ignored in Phase 4; see the Phase-4 verification above) and the `horizon-client`
  `game/*` halves (`game/remote.rs`, `game/java_host.rs`, `game/java_assets.rs`: `game::java_host::tests::` 7
  passed in Phase 4, `game::java_assets::tests::` 3 passed). Still open: ghost-block rendering end-to-end,
  block-model fidelity (Rust-generated feed, no runtime JSON loading in Java, VoxelShape fallback,
  light/ambient_occlusion and biome blend not carried), HUD line-strip modes, snapshot container `Stack` raw NBT
  and stream codecs, container content/slot packet forwarding and crafting/grid simulation, merchant payment
  slots, decorative-pot raw block-entity NBT, and server-mods coordination: MiniHUD 0.35.2 lacks TIS MSPT and
  logger types 7/8 (server now sends `HUD_VERSION=1` for metadata types 1 and 3, compact `mobcap_line` and
  supports/advertises logger types 7/8; runtime MiniHUD probes passed in normal smoke attempts 6-10 and GUI
  smoke/MixinAudit are verified by attempt 10 PASS (539/20/114/92/0; the Phase-4 451/2/220/92/0 count is
  history); the earlier Phase-3/4
  server-source items are superseded/historical).
- **Facade coverage** is generated per `javamods/` contents: adding a mod can introduce new vanilla references that
  become stub methods (logged misses) or need a hand-written class in `java-host/facade/`. `java-host/build.sh`
  recompiles/remaps/rebuilds the facade in ~7–15 s on Linux (~10–22 s in the 2026-12-25 six-mod builds; Phase 3:
  6 pre-existing facadegen WARNs, 47 clinit hazards unchanged, closure rounds 5, classes copied=540
  stubbed=1305 hw merged=304 hw new=73, jar entries 1921; Phase 4: ~10 s, 7 WARNs = the 6 pre-existing plus new
  `ClientboundPlayerInfoUpdatePacket$Action: hand-written version ignored, the class is copied from vanilla`,
  closure rounds 5, classes copied=556 stubbed=1328 hw merged=385 hw new=92, jar entries 1979; Phase 5
  (attempt 10 PASS latest: 19 s / built in 19 s, `classes 9102, members mapped 86583, unmatched 0`, HANDLE
  82/1202 (6863)/405, RENDER 46/181 (1230)/121, PURE copied 486 stubbed 0 (0 members) hand-written 0,
  referenced directly by mods `[HANDLE/copy=62 classes/163 members, HANDLE/stub=781 classes/2769 members,
  PURE/copy=138 classes/614 members, RENDER/copy=33 classes/126 members, RENDER/stub=103 classes/318 members]`,
  archived facadegen.log 21,279 B / 222 lines, sha256
  `d0704c230e788f53e2d0f82ad3d0f84a1929709f514ca9323fcda8f8aecac9e3`, `inherited-name fixes applied: 422`,
  `widen cross-class access: 43 classes, 17 members (hand-written facade calls)`, 34 WARN lines = 24
  hand-written version ignored because class copied from vanilla / 9 adopting hand-written / 1 folded
  build-time constant, clinit hazards 47, hand-written members not vanilla 1094, `closure rounds 6; classes
  copied=614 stubbed=1383 (stub members 8093) hw merged=526 hw new=144; jar entries 2144`, PURE copied 486
  stubbed 0, HANDLE copied 82, stubbed 1202 (6863), hand-written 405, RENDER copied 46, stubbed 181 (1230),
  hand-written 121; facadegen lines 192-193 warn `TropicalFish$Pattern`/`TropicalFish$Base` ignored, lines
  196-198 `CreativeModeTab$TabVisibility`/`$Row`/`$Type` ignored, line 211 `Axolotl$Variant` ignored;
  attempt 9 history: 18 s / built in 18 s, HANDLE 82/1201 (6840)/402, RENDER 46/181 (1230)/121, PURE copied
  486, closure rounds 6 `classes copied=614 stubbed=1382 hw merged=523 hw new=144; jar entries 2143`,
  facadegen.log 21,033 B / 219 lines, sha256
  `f8b87f27fdb05526440551fcf09ff8a05e05c6c6f8682efe06ec1712432c3e9b`, `inherited-name fixes applied: 418`;
  attempt 8 history: 18 s / built in 17 s, HANDLE 82/1201 (6840)/402, RENDER 46/181 (1230)/121, PURE copied
  486, closure rounds 6 `classes copied=614 stubbed=1382 hw merged=523 hw new=144; jar entries 2143`, widen
  43 classes/17 members; attempt 7 history: 19 s / built in 18 s, HANDLE 82/1201 (6840)/402, RENDER 46/181
  (1230)/121, PURE copied 486, closure rounds 6, 34 facadegen WARN lines = 9 adopting hand-written super / 24
  hand-written version ignored because the class is copied from vanilla / 1 folded build-time constant, 47
  clinit hazards, classes copied=614 stubbed=1382 hw merged=523 hw new=144, jar entries 2143, widen 43
  classes/17 members)); it deletes stale
  `work/build/hw-named.jar` and `hw-inter.jar` before rebuilding so removed hand-written classes do not survive.
- **Windows** build support is portable shell (`cygpath`, `;` classpath, JDK discovery) but only Linux was exercised
  in this environment; on Windows run `java-host/build.sh` from Git Bash.

## Where things live

- `crates/horizon-java-host/src/lib.rs` — discovery/auto-build, JDK lookup, JVM boot, snapshot/world/draw/outbox
  buffers (`Bridge.WORLD`/wire 16 MiB, snapshot v7 with `WORLD_REGION_CHUNKS=5`, the u32 chunk mask at header
  offset 84, entity `name_json` and block-entity payload kind 9 `RawNbtWithPayload`), JNI hooks
  (`begin_configuration`/`config_payload`/`finish_configuration`/`abort_configuration`/`tab_list`/`set_time`/
  `set_spawn`/`system_chat` added 2026-12-24; `render_world(..., window:[i32;2], depth_far:f32)` JNI
  `(FDDDFFFIIF)V` and `open_screen` kinds 1/2/3 added 2026-12-25; Phase 4 adds `set_player_list`,
  `set_recipe_book_settings`, `set_ghost_recipe`, `set_biome_climate` and probes
  `probe_player_list`/`probe_recipe_book_flow`/`probe_styled_hud`/`probe_chat_history`/`probe_creative_search`/
  `probe_tweakeroo_features`/`probe_item_scroller_features`/`probe_advanced_components`/`probe_block_model_variants`/
  `probe_biome_modifiers`/`probe_entity_subclasses`; `Bridge.openScreen(4)` opens the creative screen), timings.
  Verified 2026-12-25 Phase 4: `cargo test --profile fast -p horizon-java-host --lib` **44 passed, 0 failed**, and
  the `java_host_smoke` example build/run rc=0 (normal 4 HUD draw ops / GUI 217 draw ops, world render 649 bytes
  / 1 op, miss report empty; merchant 104 / crafting 126 / creative 33 draw ops). Related:
  `crates/horizon-java-host/src/names.rs`, `crates/horizon-items/src/cooldowns.rs`
  (`horizon-items::cooldowns::snapshot` for the snapshot cooldown tail).
- `crates/horizon-java-host/src/wire.rs` — snapshot/world-snapshot/draw-list/outbox wire layouts and tests
  (snapshot v7: `WorldEntity.name_json`, block-entity payload kind 9 `RawNbtWithPayload`
  `[9,2,raw_len,raw NBT, inner payload]`; player-list wire `JavaPlayerInfo`/`encode/decode_player_list`;
  recipe-book settings `encode_recipe_book_settings`, ghost recipe `encode/decode_ghost_recipe`; model feed v2
  with baked-model table + per-state Single/Weighted/Multipart choices and `JavaModelQuad.color`; outbox ops 7/8
  `RecipeBookChangeSettings`/`RecipeBookSeenRecipe`; `WorldDrawOp::Mesh { uv: WorldUv }`, `WorldDrawOp::Text`,
  `WORLD_TEXT_STYLED` op 4; HUD `DrawList.MESH_UV` op 8 / `SPRITE_REGION` op 9 / `TEXT_STYLED` op 10 with Rust
  `DrawOp::TextStyled`; the `Stack` stride-24 damage/max-damage layout and cooldown tail; plus
  `world_draw_list_text_round_trips_and_validates` and the Phase-4 wire tests for the player list, recipe
  settings/ghost recipe/outbox ops 7/8 and styled HUD op 10).
- `crates/horizon-java-host/examples/java_host_smoke.rs` — standalone smoke driver (feeds a v7 world snapshot
  with the raw-NBT chest wrapper and `name_json`, calls `Host::render_world` with the window/depth-far arguments
  and decodes the world draw ops, prints `WorldDrawOp::Text` as well as meshes, opens merchant/crafting/creative
  screens through `Bridge.openScreen` kinds 2/3/4, prints the `render view`, `draw ops`, `durability/cooldown`,
  `components/nbt`, `block render`, `recipe/villager`, `block models`, `block colors`, `structured text` and
  Phase-4 `advanced components`/`block model variants`/`biome modifiers`/`entity subclasses`/`player list`/
  `recipe book flow`/`styled hud`/`chat history`/`creative search`/`tweakeroo features`/`item scroller features`
  probes, and asserts the facade's block/fluid/height/light/biome/entity/block-entity probe results).
- `java-host/build.sh` — portable build (Minecraft remap, provider, facade generation, Fabric deps from cache/Maven);
  deletes stale `work/build/hw-named.jar` and `hw-inter.jar` before rebuilding so removed hand-written classes
  cannot survive.
- `java-host/provider/` — Fabric `GameProvider` for the facade and `MixinReport`.
- `java-host/facade/` — hand-written facade classes (Mojang names; remapped to intermediary) and `Bridge` hooks.
  World data lives in `dev/horizon/facade/HorizonWorld.java` (immutable parsed snapshot and
  block/light/biome/entity/block-entity queries), `HorizonBlocks.java` (block/fluid/state/property registries and
  constants), `HorizonBlockEntities.java` (block entity type registry and `BlockEntityType.*` constants),
  `HorizonItems.java` (container item stacks from item ids), `HorizonEntities.java` (entity type registry and
  `EntityType.*` placeholders) and `HorizonBiomes.java` (stable biome holders/registry entries), with the typed
  property placeholders under `net/minecraft/world/level/block/state/properties/`, the biome placeholders under
  `net/minecraft/world/level/biome/` (`Biome`, `BiomeManager`), the block entity facade classes under
  `net/minecraft/world/level/block/entity/` (`BlockEntity`, `BlockEntityType`, `SignBlockEntity`, `SignText`,
  `BaseContainerBlockEntity`/`RandomizableContainerBlockEntity` and container subclasses, `BannerBlockEntity`/
  `BannerPatternLayers`, `SpawnerBlockEntity`, `CommandBlockEntity`, `BeehiveBlockEntity`, ...), and the entity
  facade classes under `net/minecraft/world/entity/` (`Entity`, `LivingEntity`, `EntityType`, `EntityDimensions`,
  `EntitySelector`, `Level.EntityGetter`/`EntityTypeTest`, plus `RemotePlayer`). Chunk/level facades live under
  `net/minecraft/world/level/` (`LevelHeightAccessor`, `chunk/ChunkAccess`/`LevelChunk`/`ChunkSource`,
  `block/EntityBlock`) and `net/minecraft/world/level/lighting/` (`LightEventListener`, `LayerLightEventListener`,
  `LayerLightSectionStorage.SectionType`, `LevelLightEngine`), with `net/minecraft/client/renderer/`
  `DimensionSpecialEffects` + `SkyType` + Overworld/Nether/End effects and `net/minecraft/client/multiplayer/`
  `ClientLevel`/`ClientChunkCache` (snapshot overrides, nested `ClientLevelData`, snapshot light engine); registry
  fallbacks for `Registries.DIMENSION_TYPE` and biome keys live in `FacadeRegistryAccess`/`FacadeRegistry`/
  `BuiltInRegistries` with `Biomes`/`BuiltinDimensionTypes` constants. `ClientSnapshotChunk` (snapshot-backed
  chunks used by `ClientChunkCache`) lives under `net/minecraft/client/multiplayer/`.
  New facade families added 2026-12-23:
  - GPU/world draws: `com/mojang/blaze3d/systems/RenderPass` (interface + nested `Draw` record +
    `UniformUploader`), `RenderSystem.AutoStorageIndexBuffer`, rewritten `RecPass`/`RecTexture`,
    `AbstractTexture`/`ReloadableTexture`/`SimpleTexture`/`TextureContents`/`DynamicTexture`/`NativeImage`,
    rewritten `TextureManager`, `WorldDrawList` ops 1–3 (`WORLD_MESH`, `WORLD_MESH_UV`, `WORLD_TEXT`).
  - Block models/sprites: `HorizonSprites` (+ `Bridge.setSprites`/`Host::set_sprites`), `TextureAtlasSprite`/
    `TextureAtlas`, `BakedQuad`, `BlockStateModel`/`BlockModelPart`, `HorizonBlockModel`/`HorizonBlockModelPart`,
    `BlockModelShaper`, `BlockRenderDispatcher`, `ModelManager`, `ItemBlockRenderTypes`, `BlockColors`,
    `LiquidBlockRenderer`, `SpecialBlockModelRenderer`, `LightTexture`.
  - NBT: `HorizonNbt`, `ContainerHelper`, `CustomData`, Java-record `BannerPattern`/`BannerPatternLayers`.
  - Render/pick hooks: `ItemInHandRenderer`, `ViewArea`, `GameRenderer.renderLevel`/`pick`/`bobView`,
    `LevelRenderer.collectVisibleEntities`, `LocalPlayer.getAttackStrengthScale`,
    `MultiPlayerGameMode.handlePickItemFromBlock/Entity`.
  - Text: `StringSplitter`/`WidthProvider`, world-text routing in `Font.drawInBatch`/`GuiGraphics`, plus
    `GuiGraphics` `renderItem`/`renderFakeItem`/tooltip hook additions.
  - Misc: hand-written `CommandBuildContext` (+ `simple`), hand-written `ClientboundLoginPacket`,
    `Util.toMutableList`, `Block.getFriction`/`getSpeedFactor`/`getJumpFactor`.
  New facade files added 2026-12-24:
  - Screens/chat/GUI: `Screen.renderWithTooltip`, `AbstractContainerScreen.render`/`getTooltipFromContainerItem`,
    `InventoryScreen.renderBg`, hand-written `CreativeModeInventoryScreen`, hand-written
    `net/minecraft/client/gui/components/ChatComponent` + minimal `PlayerTabOverlay`, `Gui` chat/tab-list creation
    and render hook methods (`renderVignette`/`renderCrosshair`/`renderEffects`/`displayScoreboardSidebar`/
    `renderChat`/`renderTabList`/`getCameraPlayer`), `GuiGraphics` tooltip/`renderComponentHoverEffect` rendering.
  - Configuration/packets: `ClientConfigurationPacketListenerImpl`, `ClientboundFinishConfigurationPacket`,
    packet records `ClientboundTabListPacket`/`ClientboundSetTimePacket`/`ClientboundSetDefaultSpawnPositionPacket`/
    `ClientboundSystemChatPacket`, `Connection` (`packetListener`/`sentPackets`/`validateListener`/
    `setupInboundProtocol`/`getPacketListener`/`channelInactive`), `Outbox.configuring`, `Bridge`
    config/tab-list/time/spawn/system-chat hooks, `LivingEntity.hasEffect`/`LevelRenderer.doesMobEffectBlockSky`.
  New facade families added 2026-12-25:
  - Text/HUD/blocks: `HorizonBlockModel` per-face sprite selection/tint/cull groups + `HorizonBlockModel.allQuads`,
    real `LiquidBlockRenderer` quads, minimal-box `SpecialBlockModelRenderer`, `BlockRenderDispatcher`
    `renderBatched`/`renderSingleBlock`, `ModelBlockRenderer`, `BlockState.getFaceOcclusionShape`/`renderShape`,
    `Block.shouldRenderFace`, `BlockColors` constants; `GuiGraphics.flush`/`drawSpecial` + blitSprite source-region
    overload, `MultiBufferSource` HUD recording, `RecVertexConsumer.emitHud`, `RecPass.recordHud`; world styled
    text runs from `Font` (`WORLD_TEXT_STYLED`), `Bridge.hudRenderActive`; `GuiGraphics` default tooltip
    positioner; `RenderType.WATER_MASK`.
  - Components/NBT: `DataComponentType`/`DataComponentGetter`/`DataComponentHolder`/`DataComponentPatch`/
    `TypedDataComponent`/`DataComponents`/`ItemLore`, rewritten `DataComponentMap`, `ItemStack` component map/raw
    tags/damage/bar API, `CustomData` stack calls + codecs, `BlockItem.setBlockEntityData`/
    `updateCustomBlockEntityTag`/`updateBlockEntityComponents`, `FacadeRegistry` byNameCodec/holderByNameCodec,
    `IdMapper`, `Holder` expansion, `HorizonNbt.putComponents/getComponents/encode/decode`, `SelectorPattern`,
    `Util.createIndexLookup`/`IdentityLookup`, raw NBT backing on `BlockEntity`/`Entity`, `BaseContainerBlockEntity`
    `setCustomName`, `RandomizableContainer` loot parsing.
  - Network/world-load/screens: rewritten `ClientPacketListener` (`handleLogin`/`handleRespawn`/container handlers/
    merchant offers/tag query/`EntityEvent`/kill/`openScreen`), `ClientboundLoginPacket implements Packet`,
    replaying packet classes (`ContainerSetSlot`/`Content` etc.), `PacketUtils`, `DebugQueryHandler`,
    `AbstractContainerMenu`/`InventoryMenu`/`AbstractCraftingMenu`/`CraftingContainer`/`ResultContainer`/
    `ResultSlot`/`CraftingMenu`, `MerchantMenu`/`Offers`/`Offer`/`Merchant`/`ItemCost`/`MerchantResultSlot`,
    `ClientRecipeBook`/`RecipeBookComponent`/`CraftingRecipeBookComponent`/`GhostSlots`/`RecipeDisplay`/
    `RecipeDisplayId`/`RecipeDisplayEntry`/display variants/`SlotDisplay`/`SlotDisplayContext`/`Ingredient`/
    `HolderSet`/`ContextMap`/`RecipeBookCategory`, `MerchantScreen`/`CraftingScreen`/`EffectsInInventory`/
    `AbstractRecipeBookScreen`, `Bridge.openScreen` kinds 1–3, `Bridge.joinWorld` Servux channel seeding;
    `LegacyRandomSource`, `BlockStateData`, `TagKey`/`BlockTags`/`ItemTags`/`FluidTags`, `StateHolder`,
    `BlockState`/`FluidState` equals, `BlockEntityRenderDispatcher` prepare/setLevel, `GameProfileCache`.
  - Tweakeroo/TweakerMore helpers: `ClientInput`/`KeyboardInput`/`Input`, `LocalPlayer`/`Player`/`Entity`/
    `LivingEntity` movement and flight hooks, `EntityRenderDispatcher`/`BlockEntityRenderDispatcher` render
    overloads, `KeyboardHandler.copyRecreateCommand`/`handleDebugKeys`, `DebugScreenOverlay`
    render/renderLines/tpsChart + `AbstractDebugChart`/`TpsDebugChart`, `HopperBlockEntity`
    `inventoryFull`/`isFullContainer`/`canMergeItems`, `Block.destroy`, `TradeOffer.increaseUses`.
  New facade families added 2026-12-25 (Phase 4):
  - World/entities: `dev/horizon/facade/HorizonEntityFactory`, `HorizonWorld` v7 + kind 9 `RawNbtWithPayload`
    loader + `buildEntity`, the per-mob entity hierarchy under `net/minecraft/world/entity/` (`animal/`, `monster/`
    incl. `monster/piglin/`, `npc/`, `decoration/`, `item/`, `vehicle/`, plus `Mob`/`PathfinderMob`/`AgeableMob`/
    `TamableAnimal`/`Display`/`ExperienceOrb`), `EntityType.horizon$configure`,
    `LegacyRandomSource`/`HorizonPositionalRandomFactory`, `EntitySelectorParser`/`EntitySelector`,
    `NbtPathArgument`/`NbtPath`, and `EntityRenderDispatcher` (`prepare`/`getPackedLightCoords`/
    `getItemInHandRenderer`/`cameraOrientation`/`setLevel`/`distanceToSqr`), `BlockEntityRenderDispatcher`
    (`onResourceManagerReload`), `LevelRenderer` (`renderEntities`/`renderBlockEntities`/`setSectionDirty*`),
    `GameRenderer.setRenderHand`, `Minecraft.smartCull`, `Camera.setEntity`, `Player.getStats` → `LocalPlayer`;
    removed stale comment-only `net/minecraft/world/entity/AgeableWaterCreature.java`.
  - Components/serialization: `HorizonComponents` (codec + legacy parser, click/hover, NBT contents,
    `toJson`/`fromJson`), `DelegatingOps`/`RegistryOps`, `RegistryAccess.createSerializationContext` and the proxy
    case for `Component.Serializer(..., RegistryAccess.EMPTY)`.
  - Models/colours/renderers: `HorizonModels` v2 parser, `HorizonBlockModel` weighted/multipart selection +
    `horizon$positionSeed`, `neoforge_data.color` vertex colour, `HorizonBiomes`/`Biome` climate + dark_forest/
    swamp modifiers (`BIOME_INFO_NOISE`, `PerlinSimplexNoise`/`SimplexNoise`), multi-box
    `SpecialBlockModelRenderer` (chest base/lid/latch, beacon base+core, conduit, pot, banners, signs/hanging
    signs, shulker base/lid, bed+pillow, heads/hat), per-corner `LiquidBlockRenderer` heights.
  - UI/protocol: player-list packets (`ClientboundPlayerInfoUpdatePacket`, `PlayerInfo`,
    `ClientboundPlayerInfoRemovePacket`), recipe-book packets (`ClientboundRecipeBookSettingsPacket`,
    `ClientboundPlaceGhostRecipePacket`, `ServerboundRecipeBookChangeSettingsPacket`,
    `ServerboundRecipeBookSeenRecipePacket`), `Bridge.setPlayerList`/`setRecipeBookSettings`/`setGhostRecipe`/
    `setBiomeClimate`/`openScreen(4)`, `Outbox` ops 7/8, `HorizonItems.horizon$setRegistry`, `RecipeBookComponent`
    clickable 2×5 list + ghost render + `sendUpdateSettings`, `AbstractRecipeBookScreen` hook, `GhostSlots`
    render, `MerchantMenu.setSelectionHint`, `CraftingMenu`/`InventoryMenu` book type,
    `CreativeModeInventoryScreen` tabs/search/filter/render/mouse/scroll/char, `ChatComponent` stored
    history/render + minimal `ChatScreen`, `ClientPacketListener.handleSystemChat`/tab-list/time/spawn state,
    `DrawList.TEXT_STYLED` op 10 + `Font`/`GuiGraphics` styled HUD text, and the Phase-4 reflection probes.
- `java-host/tools/` — `Scan`/`FacadeGen`/`Compose`/`MixinAudit` (facade closure and mapping tools; `FacadeGen`
  also writes `dev/horizon/facade/field-names.tsv`, the intermediary→Mojang field-name table used to fill stub
  `Blocks.*`/`Fluids.*`/`BlockStateProperties.*` constants).
- `crates/horizon-client/src/game/java_host.rs` — in-game hooks (tick, frame, input, snapshot, local world snapshot
  region sync — 5×5 chunks, snapshot v7 — outbox, configuration-phase listener driving and tab-list/time/spawn/
  system-chat flush, `java_host_world_geometry` passing the actual renderer window size and
  `camera::depth_far(terrain_distance, cloud_range)`); `java_host_world_geometry` maps world meshes per UV space
  and decodes world text (including styled text through `game.name_tag_quads_bg`/`Text` spans) and the HUD
  textured-mesh/sprite-region ops (`hud::quad_colors`, `ui::blit_sprite_region`, `DrawOp::TexturedMesh`/
  `SpriteRegion`, `DrawOp::Item` model-only). Phase 4 adds world snapshot v7 (`name_json`; kind 9
  `RawNbtWithPayload` chest wrapper), forwarding of the player list (`tab_players`/`listed` ->
  `Host::set_player_list`), recipe-book settings and ghost recipe (`Host::set_recipe_book_settings`/
  `Host::set_ghost_recipe`), biome climate (`Host::set_biome_climate`), block-model feed v2, styled HUD op 10
  (`DrawOp::TextStyled`/`HudBatch::text_styled`) and outbox ops 7/8. Verified 2026-12-25: Phase-3
  `game::java_host::tests::` 4 passed, 0 failed; Phase-4 `game::java_host::tests::` **7 passed, 0 failed**
  (1203 filtered).
- `crates/horizon-client/src/net.rs` and `game/remote.rs` — configuration-phase events (`Event::Configuring`/
  `Event::ConfigPayload`), `Session::send_custom_payload`/`Remote::send_custom_payload` phase selection, the `Remote`
  tab-list/set-time/set-spawn/system-chat capture, and the `Event::Joined`/`Event::Reconfigured` ordering fix
  (`java_host_end_configuration()` before `r.config_phase = false`). Phase 4 adds
  `Remote.java_block_entity_nbt`/version map (full network NBT `id`/`x`/`y`/`z` captured in
  `remote_block_entity_data` for vanilla modelled block entities and mod merge updates, cleared on
  chunk/dimension/login; the signature includes the version), `WorldEntity.name_json` (player tab-list display
  names from `Remote.tab_players`), player-list (`tab_players`/`listed`), recipe-book settings
  (`RecipeBookSettings`) and ghost recipe (`PlaceGhostRecipe.display`) capture, and snapshot v7;
  `wire_block_entity_data` wraps the compact payload with raw NBT (`RawNbtWithPayload` kind 9). Shared Phase-4
  edits: `crates/horizon-client-render/src/hud.rs` (`HudBatch::text_styled` for HUD op 10),
  `crates/horizon-assets/src/blockstate/choice.rs` (`Choice::entries`,
  `CompiledChoices::variant_entries`/`multipart_entries`) and `crates/horizon-client-render/src/models/catalog.rs`
  (`StateChoice`, `StateModels::choice`). Verified 2026-12-24: `net.rs` by `horizon-client-lib --lib net::tests::`
  24 passed; `game/remote.rs` compiles and passes as part of the `horizon-client` lib test build;
  `net.rs` compiles into `horizon-client-lib`, `game/remote.rs` into `horizon-client`.
- `crates/horizon-client/src/game/java_assets.rs` — extracts `assets/**` from `<gameDir>/javamods/*.jar` into
  `<gameDir>/.horizon-cache/javamods-assets` (`javamods` pack used by `game/packs.rs`; implemented and verified
  2026-12-24: `game::java_assets::tests::` 3 passed, 0 failed — `no_javamods_folder_gives_no_pack`,
  `a_broken_jar_leaves_no_stamp`, `assets_are_extracted_and_reused_until_a_jar_changes` — after sibling
  `game/persist.rs` was fixed by its owner); `horizon-client-render/src/hud.rs` `HudAtlas::pack` walks mod namespaces and
  `horizon-client-render/src/ui.rs` `sprite_parts`/`sprite_atlas_keys` add raw-key candidate mapping (verified
  2026-12-24: new hud test 1 passed, new ui test 1 passed, full `ui::tests::` 155 passed / 2 ignored needing
  `HORIZON_TEST_RESOURCES`, `hud::tests::` filter 57 passed). 2026-12-25 adds `hud::quad_colors` and
  `ui::blit_sprite_region` (with `DrawOp::TexturedMesh`/`SpriteRegion` decode and `DrawOp::Item` model-only);
  the 2026-12-25 hud/ui test re-run was blocked before running by a pre-existing unrelated lifetime error in
  `crates/horizon-client-render/src/options_fixes.rs:372`, outside the category files, so no new hud/ui test
  counts this round.
