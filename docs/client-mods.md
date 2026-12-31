# Client mods to reproduce in Horizon

What the user's client-side Fabric mods do, what Horizon already has, and the work left, split into
self-contained logic tasks for ChatGPT (numbered from 39; 01-38 exist in `horizon-1.21.5-data/chatgpt-tasks`)
and integration work for Sonnet agents. **Excluded: Axiom, WorldEdit.**

**Decision:** MaLiLib, Litematica, MiniHUD, Tweakeroo, ItemScroller and TweakerMore are standalone Fabric
mods loaded through the Java/Fabric mod host (`crates/horizon-java-host`, `java-host/`), not hard-wired into
Horizon's Rust code. The native MaLiLib runtime/UI slice was removed from the Rust tree; native MaLiLib
tasks and integration items below are superseded by the Java/Fabric host. The feature notes remain as the
behavioural reference. Installation, build/launch steps, current status and limitations are in
[java-mod-host.md](java-mod-host.md).

**Status (2026-12-24):** All six real mods — MaLiLib 0.24.2, MiniHUD 0.35.2, Litematica 0.22.1, Tweakeroo 0.24.2,
ItemScroller 0.27.2 and TweakerMore 3.26.4 — boot together on Linux in the Java/Fabric host: MaLiLib's `A + C`
config GUI renders and receives input (149 draw ops in the GUI smoke), MiniHUD's default HUD lines render, and
Litematica initializes (hooks/overlays, config load) with its schematic-world data facade done (standalone Java
test with real `WorldSchematic` + `ChunkManagerSchematic` + `ChunkSchematic` + `FakeLightingProvider`/`DataLayer`
verified block set/get, sections, block entities, height/fluid/biome queries, biome fallbacks and the light
engines). The 2026-12-24 verified Java slices add the screen/tooltip/chat/GUI hooks (`Screen.renderWithTooltip`,
`AbstractContainerScreen.render`/`getTooltipFromContainerItem`, hand-written `InventoryScreen`/`CreativeModeInventoryScreen`
`renderBg`/`scrollTo`, hand-written `ChatComponent` + minimal `PlayerTabOverlay`, `Gui.chat`/`tabList` created in
the constructor plus `renderCrosshair`/`renderTabList`/`displayScoreboardSidebar`/`renderChat`/`renderEffects`/
`renderVignette`/`getCameraPlayer`, `GuiGraphics` tooltip/`renderComponentHoverEffect` rendering,
`LivingEntity.hasEffect`/`LevelRenderer.doesMobEffectBlockSky`) and the Java configuration phase/tab-list facade
(`ClientConfigurationPacketListenerImpl`, `ClientboundFinishConfigurationPacket`, `ClientboundTabListPacket`/
`SetTime`/`SetDefaultSpawnPosition`/`SystemChat`, `Connection.packetListener`/`sentPackets`/`setupInboundProtocol`,
`Outbox.configuring`, `Bridge` config/tab-list/time/spawn/system-chat hooks). Java facade build rc=0 (only 5
pre-existing facadegen warnings); normal and `HORIZON_SMOKE_OPEN_GUI=1` smoke rc=0 (6 mods, 400 ticks, opens the
inventory and scrolls, world render 649 bytes / 1 op MaLiLib debug lines, all probes unchanged, miss report still
EMPTY, 149 draw ops in GUI smoke, no hook errors).
MixinAudit (765 rows; its NOT* column = NOT APPLIED + NOT LOADED + FAILED, so the NOT APPLIED figures here include
NOT LOADED rows, while the earlier 2026-12-23 report's Tweakeroo 19 was NOT APPLIED only): Tweakeroo APPLIED 88 → 94 (NOT APPLIED 72 → 66), TweakerMore 73 → 85 (NOT APPLIED 138 → 126),
ItemScroller 25 → 25 (15 → 15), Litematica 31 → 32 (18 → 17), MiniHUD 35 → 36 (33 → 32), MaLiLib 39 → 43 (19 → 15),
Fabric networking 19 → 21 (29 → 27), Fabric command API 4 → 4, Fabric resource loader 2 → 2; 30 rows moved
NOT APPLIED/NOT LOADED → APPLIED ×1, zero regressions. World-space rendering carries indexed/textured meshes and
world text (`WORLD_MESH`, `WORLD_MESH_UV`, `WORLD_TEXT`) plus a first-pass block-model/baked-quad facade
(`HorizonSprites`, `HorizonBlockModel` from VoxelShape AABBs); ghost-block rendering is not yet verified end to end
and block-model fidelity is approximate. Block-entity, item and entity NBT calls are synthesized (partial load);
`ClientLevel`'s `ClientChunkCache` returns snapshot-backed `ClientSnapshotChunk`s; block/fluid/light/biome data is
wired for the local 3×3 chunk region, the entity snapshot covers 64 blocks, and block entities are answered in the
same region (superseded in part 2026-12-25: 5×5 chunks / 80×80, styled world text and Java-only per-face block
models — see the 2026-12-25 status below). **Rust implemented 2026-12-24 and all slices verified (including the `horizon-client` `game::java_host`/
`game::java_assets` tests)** (verified 2026-12-24, fast profile, `CARGO_INCREMENTAL=0`, no repo-local target; final
game-test run battery 40% >= 20, disk 8.3G free, no edits/fixes needed, first run; earlier run battery ~46-48%
charging, disk free min ~1.2 GiB): configuration-phase custom-payload events and
`Session::send_custom_payload`/`Remote` capture (including the `Event::Joined`/`Event::Reconfigured` ordering fix:
`java_host_end_configuration()` now runs before `r.config_phase = false`, so outbox payloads drained during
end_configuration pass the `CustomPayload` gate), tab-list/set-time/set-spawn/system-chat forwarding to the Java host,
and mod-jar `assets/**` extraction (`game/java_assets.rs`, `javamods` pack, `HudAtlas::pack` mod namespaces,
`ui::sprite_atlas_keys` raw-key candidates). Verified results: `cargo test --profile fast -p horizon-java-host --lib`
exit 0, **23 passed, 0 failed, 0 ignored**; `horizon-client-render` new
`hud::tests::other_namespaces_texture_folders_pack_under_their_namespace` 1 passed and new
`ui::tests::sprite_atlas_keys_tries_the_raw_sprite_before_the_gui_fallback` 1 passed, full `ui::tests::` **155 passed,
0 failed, 2 ignored** (ignored need `HORIZON_TEST_RESOURCES` lang data), `hud::tests::` filter **57 passed, 0 failed**
(also matches pvp_hud tests); `cargo test --profile fast -p horizon-client-lib --lib net::tests::` exit 0, **24 passed,
0 failed, 0 ignored** (including `configuration_forwards_custom_payloads_and_starts_with_configuring` and
`session_custom_payload_follows_the_connection_phase`, plus 4 lod_net tests); `cargo build --profile fast -p
horizon-java-host --example java_host_smoke` exit 0 and the example run (~4 s) exit 0: 6 real mods loaded (15 incl.
dependencies), facade ready 2339 ms, booted 2.372 s, 0 HUD draw ops, world render 649 bytes / 1 op (MaLiLib
`debug_lines`, `Lines`, 24 vertices), miss report empty, all world/entity/block-entity/light-byte probes pass, scroll
consumed=false with 4 `ContainerClick` outbox ops, heap 52.0 MB / non-heap 62.8 MB / 7798 classes (only pre-existing
non-fatal Tweakeroo/ItemScroller first-run missing config warnings); `rustfmt --edition 2024 --check` exit 0 with 0
diff lines on `horizon-java-host/src/lib.rs`/`wire.rs`, `game/java_host.rs`/`java_assets.rs`/`packs.rs`/`remote.rs`,
`net.rs`, `horizon-client-render/src/hud.rs`/`ui.rs` (`game.rs` zero rustfmt diffs; plain rustfmt follows child
modules and reports pre-existing unrelated sibling drift, untouched). **Game-side tests verified later the same day
(after the sibling `game/persist.rs` errors E0603/E0689 were fixed by its owner; no edits/fixes needed in our files,
first run, fast profile, `CARGO_INCREMENTAL=0`, battery 40% >= 20, disk 8.3G free):** `cargo test --profile fast -p
horizon-client --lib game::java_host::tests::pending_config_payloads_keep_order_and_are_bounded` exit 0, **1 passed,
0 failed, 0 ignored**; `cargo test --profile fast -p horizon-client --lib game::java_assets::tests::` exit 0, **3
passed, 0 failed** (`no_javamods_folder_gives_no_pack`, `a_broken_jar_leaves_no_stamp`,
`assets_are_extracted_and_reused_until_a_jar_changes`); `cargo test --profile fast -p horizon-client --lib
game::java_host::tests::` exit 0, **4 passed, 0 failed** (`pending_config_payloads_keep_order_and_are_bounded`,
`world_snapshot_has_blocks_properties_fluids_heightmaps_and_entities`,
`world_snapshot_carries_block_entities_and_signature_tracks_edits`,
`pending_custom_payloads_drain_in_order_and_are_bounded`); `horizon-client` lib tests now compile and pass (compile
output only pre-existing warnings unrelated to the category). Package layout: `net.rs`/`save.rs` compile into
`horizon-client-lib` (lib root `crates/horizon-client/src/client_lib.rs`, no `game/*`); `game/*` compiles into
`horizon-client` (lib root `lib.rs`).
Remaining Java gaps as of 2026-12-24 (several closed 2026-12-25 — see the 2026-12-25 status below):
durability/cooldown bars and source-region sprite crop in `GuiGraphics`, hook/list-only `ChatComponent`,
minimal `CreativeModeInventoryScreen`, block-model fidelity, ghost-block rendering verification, ItemScroller
recipe/villager UI, Servux/Carpet mod-level data exchange, first-run config-file warnings.
Java verified on Linux 2026-12-23/24/25 for all six mods (then-latest build/smoke/GUI/MixinAudit 2026-12-25, run
in scratch `/tmp/opencode/jh-game-2qkVki`; scratch dirs are temporary and not committed, no Mojang files are
committed); the 2026-12-24 Rust slices are verified as listed above and the 2026-12-25 Rust checks are listed
in the next paragraph. See [java-mod-host.md](java-mod-host.md#current-limitations).

**Status (2026-12-25):** Java/Fabric host continuation slice verified on Linux in scratch
`/tmp/opencode/jh-game-2qkVki` with the same six real jar versions. Facade build (`bash java-host/build.sh
<scratch>`) rc=0 (~10–22 s; 6 pre-existing facadegen WARNs: `Util$OS`, `ChunkPos.<clinit>` folded 12,
`LevelChunk$EntityCreationType`, `Minecraft$GameLoadCookie` super Object != Record,
`LayerLightSectionStorage$SectionType`, `Holder$Kind`; clinit hazards 47 unchanged; closure rounds 5, classes
copied=540 stubbed=1305 hw merged=304 hw new=73, jar entries 1921). Normal and `HORIZON_SMOKE_OPEN_GUI=1` smokes
both rc=0: 6 real mods / 15 incl. deps, facade ready 2.2–3.3 s (one cold 13.3 s), world render unchanged 649 bytes
/ 1 op (MaLiLib `debug_lines`, `Lines`, line_width 2, 24 vertices), miss report **EMPTY** in both, no hook
exceptions/stack traces, only pre-existing missing-config warnings; normal 0 HUD draw ops, GUI **217 draw ops**
(68 textured-mesh, 44 sprite, 32 mesh, 69 text, 4 fill); `Bridge.openScreen` kind 2 merchant = 103 draw ops, kind 3
crafting = 111; GUI `A+C` consumed=false / `C` consumed=true, scroll consumed=false; outbox carries real MiniHUD
Servux custom payloads (`servux:structures [4,0]`, `servux:debug_service [5,10,0]`, `minecraft:register` six-channel
list, then repeated structures/debug payloads — the first real client-side MiniHUD Servux traffic observed) plus
4 `ContainerClick` ops; final `render view`/`draw ops`/`durability-cooldown`/`components-nbt`/`block render`/
`recipe-villager` probes identical in normal and GUI runs. Rust verification 2026-12-25:
`cargo test --profile fast -p horizon-java-host --lib` **27 passed, 0 failed, 0 ignored**;
`cargo test --profile fast -p horizon-client --lib game::java_host::tests::` **4 passed, 0 failed, 0 ignored**
(1159 filtered; compiled after world snapshot v5); `cargo build --profile fast -p horizon-java-host --example
java_host_smoke` rc=0; `rustfmt --edition 2024 --check` clean on owned files (`lib.rs`, `wire.rs`,
`java_host_smoke.rs`, `game/java_host.rs`, `names.rs`, `hud.rs`, `ui.rs`, `cooldowns.rs`). The
`horizon-client-render` hud/ui tests were attempted earlier and are **blocked by a pre-existing unrelated lifetime
error in `crates/horizon-client-render/src/options_fixes.rs:372`** (`fn get(raw: &Raw, key: &str) ->
Option<&str>`), outside the category files; no new hud/ui test counts this round (the 2026-12-24 counts above
stand). `horizon-client-lib --lib net::tests::` 24 passed in the earlier slice (untouched this round).
New verified features (2026-12-25): window/aspect/depth-far propagation (`Host::render_world(..., window,
depth_far)`, `Bridge.renderWorld` window sizes, `GameRenderer.horizon$setDepthFar`, reversed zero-to-one
perspective); HUD textured draws (`Bridge.hudRenderActive`, `MultiBufferSource`/`RecVertexConsumer.emitHud`/
`RecPass.recordHud`, DrawList `MESH_UV` op 8 + `SPRITE_REGION` op 9, Rust `hud::quad_colors`/`ui::blit_sprite_region`,
`DrawOp::Item` now model-only); durability/cooldown bars + source-region sprite crop (snapshot `Stack` stride 24
with damage/max damage + cooldown tail, header re-layout, `ItemStack` damage/bar API, `ItemCooldowns`/
`Player.getCooldowns`, `horizon-items::cooldowns::snapshot`); world styled text (`WORLD_TEXT_STYLED` op 4 with
styled runs + exact background, Rust `Text` spans + `name_tag_quads_bg`; HUD styled text still flattened);
Java-only block models (`HorizonBlockModel` per-face sprite selection/tint/cull vs unculled quad groups with
`QuadCollection` semantics, real `LiquidBlockRenderer` quads, minimal-box `SpecialBlockModelRenderer`,
`BlockRenderDispatcher.renderBatched`/`renderSingleBlock`, `ModelBlockRenderer`, `BlockState.getFaceOcclusionShape`,
`Block.shouldRenderFace`, `BlockColors` constants); components/NBT (`DataComponentType`/`DataComponentGetter`/
`DataComponentHolder`/`DataComponentPatch`/`TypedDataComponent`/`DataComponents`/`ItemLore`, rewritten
`DataComponentMap`, `ItemStack` component map + raw tags + damage/bar API, `CustomData` stack calls/codecs,
`BlockItem.setBlockEntityData`/`updateCustomBlockEntityTag`/`updateBlockEntityComponents`, `FacadeRegistry`
codecs, `HorizonNbt` put/get components, raw NBT backing on `BlockEntity`/`Entity`); world snapshot v5 (5×5 chunks
= 80×80, >=32 blocks each way, u32 chunk mask at offset 84, 16 MiB `Bridge.WORLD`/wire buffer,
`WORLD_REGION_CHUNKS=5`, `HorizonWorld` VERSION 5; entities still 64 blocks); network/world-load/UI (rewritten
`ClientPacketListener` with real `handleLogin`/`handleRespawn`/container/merchant/tag-query handlers,
`ClientboundLoginPacket implements Packet`, replaying packet classes, `AbstractContainerMenu`/`InventoryMenu`/
`CraftingMenu`, `MerchantMenu`/`Offers`/`MerchantResultSlot`, `ClientRecipeBook`/`RecipeBookComponent`/
`CraftingRecipeBookComponent`/`GhostSlots`/`SlotDisplay`/`Ingredient`/`RecipeBookCategory`, `MerchantScreen`/
`CraftingScreen`/`EffectsInInventory`/`AbstractRecipeBookScreen`, `Bridge.openScreen` kinds 1 inventory / 2
merchant / 3 crafting, `Bridge.joinWorld` Servux channel seeding); Tweakeroo/TweakerMore hooks
(`MultiPlayerGameMode` destroyBlock/startPrediction/performUseItemOn/lambdas, `LocalPlayer` input/aiStep/portal/
sprint, `Player` abilities/food/fall-flying, `Entity` moveOrInterpolateTo/jump factors, `LivingEntity`
aiStep/tickEffects/travelInAir, `KeyboardHandler` copyRecreateCommand/handleDebugKeys, `DebugScreenOverlay`
render/renderLines/tpsChart, `EntityRenderDispatcher`/`BlockEntityRenderDispatcher` render, `ClientLevel`
getMarkerParticleTarget/setTimeFromServer, `Minecraft` doWorldLoad + `GameProfileCache.setUsesAuthentication`,
`HopperBlockEntity` inventoryFull/isFullContainer/canMergeItems, `ItemStack`/`Item` tooltip/use methods,
`Block.destroy`).
MixinAudit final (765 rows, GUI export, 0 FAILED, 0 regressions): Tweakeroo 115 APPLIED / 0 NA / 45 NL;
TweakerMore 110 / 6 NA / 95 NL + 92 TARGET CLASS NOT IN FACADE; ItemScroller 40 / 0 / 0 (all 40 mixins APPLIED);
Litematica 35 / 0 / 14; MiniHUD 39 / 5 / 24; MaLiLib 48 / 2 / 8; fabric-networking-api-v1 26 / 2 / 20;
fabric-command-api-v2 4 / 0 / 4; fabric-resource-loader-v0 2 / 2 / 27; **TOTAL 419 APPLIED / 17 NA / 237 NL / 92
TNF / 0 FAILED** = **+77 APPLIED / −77 NOT\* on comparable rows since 2026-12-24**, zero regressions (the NOT*
baseline column counts NOT APPLIED + NOT LOADED + FAILED; 27 fabric-resource-loader server rows now in facade
stubs but never loaded and 92 TweakerMore cross-mod TNF are the 119 non-comparable rows; baseline 2026-12-24 was
342 APPLIED / 304 NOT* on 646 comparable rows). Remaining NOT APPLIED 17: fabric-networking 2
(`ServerConfigurationNetworkHandlerMixin.handleConfigurationFinished` INVOKE decorator,
`ClientLoginNetworkHandlerMixin.handleCustomQuery` INVOKE accept); fabric-resource-loader 2
(`MinecraftServerMixin.configurePackRepository`, `ServerConfigurationNetworkHandlerMixin.startConfiguration`);
MaLiLib 2 (`MinecraftServer.runServer` initServer/buildServerStatus); MiniHUD 5 (`MinecraftServer.prepareLevels`
square, `BeaconBlockEntity.tick` updateBase/levels, `ConduitBlockEntity.clientTick` updateHunting,
`ServerLevel.advanceWeatherCycle` setRaining); TweakerMore 6 (two are conditional-mixin restrictions:
`schematicProPlace` useItemOn HEAD and `ofUnlockF3FpsLimit` render TAIL conflict/require OptiFabric;
`LightTexture.updateLightTexture` getEffectBlendFactor; `ChunkBorderDebugRenderer.render` 2 constants/getMaxY).
Remaining gaps (not fixed): block models are Java-only with no JSON model loading/Rust baked-model feed,
geometry is still VoxelShape AABBs, colours static path-based, special renderer boxes minimal,
`ModelBlockRenderer` instance-vs-static assumption, no per-face UV rotation beyond placement, conservative culls;
components/NBT partial (score/selector/NBT component contents incomplete, `Component.Serializer` JSON/RegistryOps
not implemented, `DataComponentType.STREAM_CODEC`/`DataComponentPatch` stream codecs no-op, `DataComponentMap`
CODEC NbtOps-focused, `ItemStack.MAP_CODEC` id/count only, snapshot block-entity container items still only
item id/count/components hash [no damage/NBT], arbitrary NBT only mod-local, snapshot names plain text); snapshot
entity wire still minimal (no equipment/vehicle/passengers/velocity/pose/effects/absorption/cooldowns, generic
living/entity classes, players from player list), block-entity snapshot unchanged, 5×5 payload near 16 MiB worst
case (logged overflow keeps previous snapshot); system-chat/tab-list component structure is plain text only,
translatable seed/spawn/gamerule parsing not carried; server-side Servux responses/`servux:hud_metadata` data and
Carpet TPS/mobcap parsing unverified end-to-end (client requests now observed; server mods owned separately); TIS
MSPT sync not loaded; Horizon still maps only the inventory screen to the facade (merchant/crafting exercised via
`Host::open_screen` 2/3/`Bridge.openScreen`; Rust remote-menu mapping not wired); server recipe-book entries,
merchant offers and select-trade packets not forwarded to Java (`ClientRecipeBook` empty in game; outbox
`ServerboundSelectTradePacket` unsupported); `CreativeModeInventoryScreen` tabs/search still minimal;
ItemScroller auto-craft/villager-favorites feature behaviour beyond UI/hooks unverified; `RecipeDisplayEntry`
resolution supports ItemStack/Item/Composite `SlotDisplay` only; many TweakerMore/Tweakeroo handlers NOT LOADED
and feature-level behaviour (freecam, fly presets, placement restriction, ghost rendering end-to-end, chat
history/styled HUD) still unverified.

**Status (2026-12-25, Phase 3):** Java/Fabric host Phase-3 continuation slice verified on Linux in scratch
`/tmp/opencode/jh-game-phase3` with the same six real jar versions; full detail, exact probes and file list are
in [java-mod-host.md](java-mod-host.md) (the Phase-3 section before `Current limitations`). Facade build rc=0
(10–21 s, only pre-existing javac deprecation/unchecked notes, no new warnings); normal and
`HORIZON_SMOKE_OPEN_GUI=1` smokes both rc=0 (6 real mods, world render unchanged 649 bytes / 1 op MaLiLib debug
lines, miss report **EMPTY**, no hook exceptions; normal 0 HUD draw ops, GUI 217 draw ops, `A+C` consumed=false
/ `C` consumed=true, merchant 104 draw ops, crafting 111). Rust verification: `horizon-java-host --lib` **35
passed, 0 failed**; `horizon-client --lib game::java_host::tests::` **6 passed, 0 failed** (1189 filtered);
`horizon-client-render --lib hud::tests::` **57 passed, 0 failed** and `ui::tests::` **155 passed, 0 failed,
2 ignored** (the earlier pre-existing `options_fixes.rs:372` lifetime error was fixed by its owner, so render
tests now compile and pass); `rustfmt --edition 2024 --check` clean on `crates/horizon-java-host/src/lib.rs` and
`examples/java_host_smoke.rs`. New verified features: world snapshot v6 (entity wire v6 carries velocity, pose
code 0..=17, absorption, vehicle id, passenger ids cap 64, active effects cap 64 and six equipment slots with
extended item records; block-entity payload v2 with `RawNbt` kind 8 for mod block-entity NBT and item
`{id,count,components}` network NBT via `HorizonNbt.readNetworkNbt`; `Entity`/`LivingEntity`/`MobEffectInstance`
APIs; entities probe unchanged plus entity detail probe passes, block entities `count=3
types=minecraft:chest,minecraft:sign,mymod:widget`, block-entity payloads `ok=true item=minecraft:diamond_sword
x1 dmg=7 max=250 name=Blade type=mymod:widget rawFoo=bar rawCount=7`); Rust baked block-model feed + biome
colour feed (`Bridge.setBlockModels`/`Host::set_block_models`, `HorizonModels`, `HorizonBlockModel` fed quads,
`BlockModelShaper` version cache clear; `Bridge.setBiomeColors`/`Host::set_biome_colors`, biome-aware
`BlockColors`/`LiquidBlockRenderer`; smoke `block render probe ok=true`, `block models probe ok=true
stoneQuads=6 stoneDirs=true logQuads=6 logUp=minecraft:block/oak_log logWest=minecraft:block/oak_log_top`,
`block colors probe ok=true desertGrass=BFB755 desertWater=112233 plainsGrass=79C05A waterBlock=112233`);
structured text components (`Remote` tab-list header/footer + system-chat JSON via `tag_to_json`,
`Host::tab_list_json`/`system_chat_json`, `Bridge.tabListJson`/`systemChatJson`, `HorizonComponents.parseJson`
with real `TranslatableContents`/`PlainTextContents`; smoke `structured text probe ok=true
contents=TranslatableContents ... key=multiplayer.player.joined arg0="Steve" arg0Color=#FFAA00 arg0Bold=true
color=#FFFF55 extraCount=1 str="Steve joined the game!" plain="Hello"`); remote menu/recipe/merchant/outbox
wiring (remote `inventory`/`minecraft:merchant`/`minecraft:crafting` mapped to facade kinds 1/2/3; server
`RecipeBookAdd`/`RecipeBookRemove` -> `Remote.java_recipes` -> `Host::set_recipes`/`Bridge.setRecipes` ->
`ClientRecipeBook`, smoke `recipe book probe ok=true count=1 first=minecraft:dirtx2`; `Host::set_merchant_offers`/
`Bridge.setMerchantOffers` -> `MerchantOffers` from `station.merchant.session.offers`, smoke `merchant offers
probe ok=true offers=2 first=minecraft:cobblestonex4->minecraft:dirtx2`; outbox ops `SelectTrade` op 5 and
`PlaceRecipe` op 6 with hand-written `ServerboundSelectTradePacket`/`ServerboundPlaceRecipePacket` -> Rust
`Serverbound::SelectTrade`/`Serverbound::PlaceRecipe`, smoke `select trade probe ok=true index=1` and outbox
`SelectTrade { item: 1 }`); `ProjectileUtil.getEntityHitResult` real ray-AABB entity pick and `GameRenderer.pick`
entity pick enabled by default (`-Dhorizon.facade.entityPick=false` opt-out). MiniHUD/Servux/Carpet verified end
to end in the smoke using the real `horizon-server-mods` dev-dependency: `servux:structures` metadata + split
structure data and `servux:hud_metadata` give `servuxStruct=1 boxes=10,60,-20,30,70,0 spawn=123,64,-456
spawnValid=true radius=5 seed=9876543210 seedValid=true hudServux=true hudVersion=servux-fabric-1.21.5-0.6.1`;
the Carpet `footer_message(&[tps_message(17.5,60.0,50.0),
mobcaps_message("3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0")])` graph parsed through `tab_list_json` gives `tps=17.5
mspt=60.0 tpsValid=true carpet=true mobcapValid=true mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`. MixinAudit
final (765 rows, GUI export, 0 FAILED): **434 APPLIED / 2 NA / 237 NL / 92 TARGET CLASS NOT IN FACADE** across
196 exported classes (Tweakeroo 115/0/45, TweakerMore 114/2/95 + 92 TNF, MaLiLib 50/0/8, MiniHUD 44/0/24,
ItemScroller 40/0/0, Litematica 35/0/14, fabric-networking 28/0/20, fabric-command-api 4/0/4,
fabric-resource-loader 4/0/27) = +15 APPLIED / −15 NA vs the 419/17 baseline; 15 rows were closed by
hand-written `MinecraftServer`, `ServerLevel`, `ServerConfigurationPacketListenerImpl`,
`ClientHandshakePacketListenerImpl`, `BeaconBlockEntity`, `ConduitBlockEntity`, `ChunkBorderRenderer` and
`LightTexture` facade classes/call sites, and the only 2 remaining NOT APPLIED are the TweakerMore
conditional-mixin restrictions (`schematicProPlace` useItemOn HEAD, `ofUnlockF3FpsLimit` render TAIL; need
OptiFabric/conflict). Remaining Phase-3 gaps/coordination notes (historical Phase-3 finding;
superseded/contradicted by current server source as noted below): server-side
`horizon-server-mods::loggers`/`game/server_mods/loggers.rs::mobcap_line` emitted human-readable `Overworld:
Monster 3/70, ...` instead of MiniHUD's compact `PATTERN_CARPET_MOBCAPS` format (`3/70,1/10,...`; client path
verified with the compact string; owned by server-mods), and the server `servux:hud_metadata` builder sent
`version=2` while MiniHUD 0.35.2 expects version 1 (MiniHUD logged `hudDataChannel: Mis-matched protocol
version!` once and still parses spawn/radius/seed); MiniHUD ignores Servux `hud_metadata` logger types 7/8 and
TIS MSPT custom sync is not loaded (Carpet TPS/MSPT parsed via the tab-list footer). (Superseded by current
server source: `HUD_VERSION=1` is sent for HUD metadata packet type 1 and spawn metadata packet type 3,
`mobcap_line` emits the compact `3/70,1/10,...` format, and logger types 7/8 are supported/advertised
server-side; MiniHUD 0.35.2 limitations remain — no TIS MSPT integration, ignores Servux `hud_metadata` logger
types 7/8, expects version 1 and the compact Carpet mobcap string, and gets TPS/MSPT/mobcaps from the Carpet
tab-list footer only; runtime MiniHUD probes passed in normal smoke attempts 6, 7, 8, 9 and 10 (attempt 5
stopped at the `screen items probe` before reaching them), and GUI smoke/Mixin runtime is verified by attempt 10
PASS (latest verified MixinAudit: 539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED, 765 rows, 301 exported
classes; attempt 8 failed only the `entity variants probe`, the post-attempt-8 TropicalFish fix passed in
attempt 9 and attempt 10 is the latest PASS).) Still open: entity wire
generic living/entity classes (no per-mob subclasses; players from player list), snapshot names plain text,
score/selector/NBT component contents incomplete and `Component.Serializer` JSON/RegistryOps still missing
(`HorizonComponents` handles component JSON separately), synthetic effect holders wrap stub `MobEffect`
(category/colour/attribute defaults), raw NBT only for mod block entities (`RawNbt` kind 8; vanilla modelled
block entities still dropped by `remote_block_entity_data` in `remote.rs`), block-entity snapshot read-only /
out-of-region air, deterministic `collect_seeded(state, 42)` variant/multipart selection with no per-position
random variants and no `neoforge_data.color`, base biome colours without grass modifiers/noise blending, special
renderer boxes minimal, Rust-fed models are not runtime JSON loading in Java, `EntityRenderer`/render matrices
still stubs (entity rendering native), remote UI only maps inventory/merchant/crafting screens (other menus
close it) and recipe-book settings/ghost placement protocol is not forwarded (click placement/ghost UI wiring
limited; `CreativeModeInventoryScreen` tabs/search minimal), ItemScroller auto-craft/villager-favourites beyond
UI/hooks unverified, many TweakerMore/Tweakeroo handlers NOT LOADED and feature-level behaviour (freecam, fly
presets, ghost rendering end-to-end, chat history/styled HUD) unverified, HUD styled text flattened, click/hover
events ignored in `HorizonComponents`.

**Status (2026-12-25, Phase 4):** Java/Fabric host Phase-4 continuation slice verified on Linux in scratch
`/tmp/opencode/jh-game-phase4-eEDlkH` with the same six real jar versions; full detail, exact probe lines and the
grouped file list are in [java-mod-host.md](java-mod-host.md) (the Phase-4 section before `Current
limitations`). Facade build `HORIZON_JAVA_HOST_OFFLINE=1 bash java-host/build.sh <scratch>` rc=0 (~10 s; closure
rounds 5; classes copied=556 stubbed=1328 hw merged=385 hw new=92, jar entries 1979; 7 facadegen WARNs = the 6
pre-existing plus new `ClientboundPlayerInfoUpdatePacket$Action: hand-written version ignored, the class is
copied from vanilla`). Normal and `HORIZON_SMOKE_OPEN_GUI=1` smokes both rc=0: 6 real mods / 15 incl. deps; boot
~2.27 s (facade ready 2240 ms); normal 4 HUD draw ops (2 fills + `Steve joined the game`/`Test`), GUI **217 draw
ops** (`A+C` consumed=false, `C` consumed=true); world render unchanged 649 bytes / 1 op (MaLiLib `debug_lines`,
`Lines`, 24 vertices); miss report **EMPTY** in both; no hook exceptions/panics; only benign first-run
missing-config warnings plus one MiniHUD `hudDataChannel: Mis-matched protocol version!` warning from the
version-2 test payload (historical Phase-4: later normal smoke attempts 6, 7, 8, 9 and 10 ran against version-1 metadata
with `hudVersion=servux-fabric-1.21.5-0.6.1`; server source uses `HUD_VERSION=1`, and MiniHUD 0.35.2 expects
version 1). Merchant screen 104 draw ops, crafting 126 (was 111; ghost recipe/list), creative 33;
heap ~71/64 MB, 9186/9257 classes. Key probes: `block model variants probe: ok=true ... color=80FF0000
vertexColor=80FF0000 fenceParts=2 fenceQuads=12 posSeed=125814392094038 ...`; `biome modifiers probe: ok=true
dark=507A32 darkExpected=507A32 swampHits=6013 baseHits=7911 plains=79C05A temp=0.25`; `advanced components
probe: ok=true ... serializer=true score=true selector=true nbt=true nbtPath=true ... beStyle=true serDetail=-`;
`player list probe: ok=true online=2 listed=2 tester=true spec=true color=FFAA00`; `styled hud probe: ok=true
op=10 runs=1 flags=1 style=33 rgb=FF5555 text=Hi`; `chat history probe: ok=true count=3 last=Hello drawn=true`;
`entity subclasses probe: ok=true pig=true zombie=true player=true base=true rng=true rngLong=true cam=true
disp=true`; `block render probe ... batchVerts=24 liquidVerts=16 specialVerts=72`; MiniHUD/Servux/Carpet probes
unchanged and pass (structures `servuxStruct=1 boxes=10,60,-20,30,70,0`; HUD metadata spawn/radius/seed valid
with the version-2 warning (historical Phase-4: later normal smoke attempts 6, 7, 8, 9 and 10 ran against version-1
metadata `hudVersion=servux-fabric-1.21.5-0.6.1`; server source uses `HUD_VERSION=1`, and MiniHUD 0.35.2 expects
version 1); Carpet footer `tps=17.5 mspt=60.0 tpsValid=true carpet=true mobcapValid=true
mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`). Rust verification (fast profile,
`CARGO_TARGET_DIR=/home/carl/horizon-1.21.5-data/target RUST_MIN_STACK=268435456 CARGO_INCREMENTAL=0`):
`horizon-java-host --lib` **44 passed, 0 failed** (up from 35; new wire tests cover the player list, recipe-book
settings/ghost recipe/outbox ops 7/8 and styled HUD op 10); `horizon-client --lib game::java_host::tests::`
**7 passed, 0 failed** (1203 filtered); `horizon-client-render --lib hud::tests::` **57 passed** and
`ui::tests::` **154 passed, 1 unrelated failure (`options_ui::tests::exclusive_fullscreen_and_its_tooltips_follow_the_option`,
`options.off` vs `Off`; `options_ui.rs` was edited later today by another owner; Phase-3 log had 155 passing; with
that test skipped: 154 passed, 2 ignored)** (the 2 ignored are the language-data tests); `horizon-assets --lib
blockstate::choice::tests` **1 passed** (new
`entries_report_single_weight_zero_and_weighted_prefix_differences`); `horizon-client-render --lib
models::catalog::tests::` **4 passed** (new
`state_choice_reports_single_zero_weight_weighted_and_multipart_parts`); `java_host_smoke` example builds;
`rustfmt --edition 2024 --check` clean on the owned/shared Rust files. New verified features: world snapshot v7
(`WorldEntity.name_json` component JSON after `name`, player tab-list display names from `Remote.tab_players`;
block-entity payload kind 9 `RawNbtWithPayload` wrapping the compact payload with full network NBT
`id`/`x`/`y`/`z`; smoke chest uses the wrapper); hand-written per-mob entity hierarchy + `HorizonEntityFactory`,
`EntityType.horizon$configure` base classes, `LegacyRandomSource`/`HorizonPositionalRandomFactory`, and
`EntityRenderDispatcher`/`BlockEntityRenderDispatcher`/`LevelRenderer` render hooks; components
(`HorizonComponents` `ComponentSerialization.CODEC` + `JsonOps` with legacy click/hover parser, all click
actions, hover ShowText/ShowItem/ShowEntity, insertion, font, score/selector, full `NbtContents`,
`toJson`/`fromJson`; `DelegatingOps`/`RegistryOps` + `RegistryAccess.createSerializationContext` make
`Component.Serializer` work with `RegistryAccess.EMPTY`; `EntitySelectorParser`/`EntitySelector`,
`NbtPathArgument`/`NbtPath`, `LocalPlayer.getStats`); model feed v2 (baked-model table + per-state
Single/Weighted/Multipart choices, `neoforge_data.color` vertex colour, per-position seeding, Rust-matching
weighted/multipart selection; shared `choice.rs`/`catalog.rs` edits), biome climate feed + dark_forest/swamp
modifiers (`BIOME_INFO_NOISE`), multi-box special-renderer geometry and liquid per-corner heights; player-list
wire/`ClientboundPlayerInfoUpdatePacket`/`PlayerInfo`; recipe-book settings/ghost recipe wire + outbox ops 7/8,
clickable recipe-book list/ghost render, creative tabs/search filtering/render/mouse/scroll/char, stored chat
history + minimal `ChatScreen`, styled HUD text op 10 (`DrawList.TEXT_STYLED`, Rust `DrawOp::TextStyled`/
`HudBatch::text_styled`, Java `Font`/`GuiGraphics`); Tweakeroo freecam/fly-speed/chat-timestamp/placement and
ItemScroller recipeStorage/villagerStorage feature singletons verified via reflection probes (`tweakeroo
features probe: ok=true freecam=true fly=true flySpeed=0.050 chat=true placement=true tweakeroo=true`; `item
scroller features probe: ok=true recipeStorage=true villagerStorage=true`; `recipe book flow probe: ok=true
open=true filtering=false ghostPkt=true ghostSlots=2 clicked=true last=7` with outbox `PlaceRecipe { container:
0, recipe: 7, use_max: false }` / `RecipeBookChangeSettings { book_type: 0, open: true, filtering: false }`;
`creative search probe: ok=true all=4 diamond=1 blocks=3 tabs=5`). MixinAudit final (765 rows, GUI export, 207
exported classes, 0 FAILED, 0 regressions): **451 APPLIED / 2 NA / 220 NL (43 + 177 class-never-loaded) / 92
TARGET CLASS NOT IN FACADE** = **+17 APPLIED / −17 NOT LOADED vs Phase 3 (434/2/237/92/0)**; per mod Tweakeroo
115/0/45, TweakerMore 126/2/83 + 92 TNF, MaLiLib 54/0/4, MiniHUD 45/0/23, ItemScroller 40/0/0, Litematica
35/0/14, fabric-networking-api-v1 28/0/20, fabric-command-api-v2 4/0/4, fabric-resource-loader-v0 4/0/27; the 2
remaining NOT APPLIED are the TweakerMore conditional-mixin restrictions (`schematicProPlace` useItemOn HEAD,
`ofUnlockF3FpsLimit` `DebugScreenOverlay.render` TAIL; need OptiFabric/conflict). Remaining gaps: MiniHUD 0.35.2
limitations (no TIS MSPT integration; does not implement Servux `hud_metadata` logger types 7/8; expects
`hud_metadata` version 1 and the compact Carpet mobcap string) — server source now matches (`HUD_VERSION=1`;
`mobcap_line` emits compact `3/70,...` format, unit test confirmed; logger types 7/8 supported and advertised in
metadata); runtime MiniHUD smoke after these server fixes was UNRUN at the time of this Phase-4 paragraph
(historical annotation: later normal smoke attempts 6, 7, 8, 9 and 10 observed the four MiniHUD probes passing;
attempt 5 stopped at the `screen items probe` before reaching them; GUI smoke/Mixin runtime was UNRUN then and
is now verified by attempt 10 PASS (latest verified MixinAudit: 539 APPLIED / 20 NA / 114 NL / 92 TNF /
0 FAILED, 765 rows, 301 exported classes); MiniHUD 0.35.2 limitations remain — no TIS MSPT integration, ignores Servux
`hud_metadata` logger types 7/8, TPS/MSPT/mobcaps from the Carpet tab-list footer only, expects version 1 and the
compact mobcap string — while current server source uses `HUD_VERSION=1` for HUD metadata packet type 1 and spawn
metadata packet type 3, emits compact `mobcap_line` and supports/advertises logger types 7/8); entity render
defaults/render matrices still stubs (Horizon renders entities natively; default renderers draw nothing/null;
variant getters/panda genes etc. stubbed; `OwnableEntity`/`Leashable` not explicitly implemented by mob classes;
projectile rendering not modeled); snapshot container `Stack` lacks raw NBT (container/equipment items carry
network NBT); block-entity snapshot read-only/out-of-region air and raw BE NBT only a side map (decorated pots
skipped); NBT component resolution/path/selector minimal, `DataComponentType.STREAM_CODEC`/`DataComponentPatch`
stream codecs no-op, `ItemStack.MAP_CODEC` id/count only; models still Rust-generated feed (no runtime JSON
loading in Java), unfed VoxelShape fallback, `neoforge_data` light/ambient_occlusion not carried (color only),
biome blend radius/noise blending not applied, special/liquid approximations; creative tabs heuristic and search
UI minimal; recipe-book list/ghost mapping simplified (no container content/slot packet forwarding to Java,
crafting result/grid not simulated, merchant payment slots minimal); `ChatComponent` `GuiMessage` lists
type-only, `ChatScreen` minimal, no command history/suggestions; ItemScroller mass-craft/villager favourite
behaviour only classload/singleton verified (not end-to-end); 220 TweakerMore/Tweakeroo mixins NOT LOADED from
unopened features; Litematica ghost rendering still not verified end to end (no synthetic schematic render
probe).

**Status (2026-12-27, Phase 5; attempt 10 latest observed Java/Fabric host run — PASS, EXIT_RC 0: Rust tests PASS 53/0 (STEP 1a) and
12/0 / 1235 filtered (STEP 1b), fresh-scratch facade build PASS rc=0 in 19 s (`classes 9102, members mapped
86583, unmatched 0`; HANDLE copied 82, stubbed 1202 (6863 members), hand-written 405; RENDER copied 46, stubbed
181 (1230 members), hand-written 121; PURE copied 486, stubbed 0 (0 members), hand-written 0; referenced directly
by mods `[HANDLE/copy=62 classes/163 members, HANDLE/stub=781 classes/2769 members, PURE/copy=138 classes/614
members, RENDER/copy=33 classes/126 members, RENDER/stub=103 classes/318 members]`; closure rounds 6, classes
copied=614 stubbed=1383 (stub members 8093) hw merged=526 hw new=144, jar entries 2144, facadegen.log 21,279 B /
222 lines, 34 WARNs, widen cross-class access 43 classes / 17 members, clinit hazards 47, hand-written members not
vanilla 1094), smoke-example build PASS rc=0 in 0 s, normal smoke PASS rc=0 in 4 s with `miss_report=EMPTY`
(booted 2.611 s, 4 draw ops, world render 649 bytes / 1 op, crafting 138 / merchant 104 draw ops; 49 probes
`ok=true` including screen items, creative screen 140/search, all four mini hud probes, tweakeroo/item scroller
features and behavioural probes, feature classes, entity variants incl. `tropical=DASHER/RED/BLUE`, snapshot
variants, mixin targets and `renderers load probe: ok=true loaded=29/29`), GUI smoke PASS rc=0 in 5 s
(`miss_report=EMPTY`, `A+C consumed=false`, 217 draw ops, 49 probes `ok=true`, renderers 29/29), mixin-export PASS
rc=0 in 5 s (`exported_classes=301`, `miss_report=EMPTY`), MixinAudit PASS rc=0 in 1 s (rows=765,
exported_classes=301, **539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED**; itemscroller 40/0/0, litematica
44/0/5, malilib 56/1/1, minihud 49/0/19, tweakeroo 135/4/21, tweakermore 167/10/34/92 TNF, fabric-networking-api-v1
35/2/11, fabric-resource-loader-v0 6/3/22, fabric-command-api-v2 7/0/1), rustfmt STEP 6 informational
INFO-DIFF rc=1 (not a gate). All asserted probes PASS; the only `ok=false` line in the smokes is the print-only
non-fatal `ghost render probe: ok=false stage=create-schematic error=no-schematic-class` (not asserted; GUI and
MixinAudit passed). Attempt 10 validated the TropicalFish packedId fix, Axolotl `isCommon` reflection, packrat
`Scan.PURE_PREFIX` + `Util.growByHalf`, `HorizonScreenItems` ItemScroller suppression, `DataComponentPatch`/
`FacadeGen`/nest fixes, and the post-attempt-9 four hand-written facade implementations
(`ClientPacketListener.getSuggestionsProvider()`, new `CraftingInput.java`, new `FeatureFlagSet.java`, new
`SharedConstants.java`). Run 2026-12-27 17:10:05-17:13:39 UTC, 214 s, battery 90% -> 89%, disk free start
20,443,132 KiB -> end 18,457,752 KiB (queue.log JOB-END disk_free_kb=18,457,008; gate 15,728,640 KiB), scratch
`/tmp/opencode/jh-game-phase5-queue-ysqcqO`, queue dir
`/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-170205`, archive
`.local/java-host-phase5-logs/attempt10-20261227-1710-PASS/` complete, marker
`/home/carl/horizon-1.21.5-data/java-attempt10-done`. Java Phase-5 track complete; source frozen; no further heavy
needed for Java. Single-player/LAN in-game verification remains UNRUN.** Java/Fabric
host Phase-5 continuation slice implemented; full detail, claimed class/probe names, file summary and the exact
commands used are in [java-mod-host.md](java-mod-host.md) (the Phase-5 section before `Current
limitations`).
**Attempt 10 (latest; 2026-12-27 17:10:05-17:13:39 UTC / 19:10:05-19:13:39 EET, 214 s, battery 90% -> 89%, disk
free start 20,443,132 KiB -> end 18,457,752 KiB (gate 15,728,640 KiB; queue.log JOB-END records
disk_free_kb=18,457,008), scratch `/tmp/opencode/jh-game-phase5-queue-ysqcqO`, queue dir
`/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-170205`, archive
`.local/java-host-phase5-logs/attempt10-20261227-1710-PASS/` (complete archive: 1,047 files incl. 1,039 heavy-run
files, `mixin-run/` with 301 exported class files, `mixin-work/`, queue logs, `facadegen.log` 21,279 B / 222 lines,
smoke JVM logs and `README.txt`), marker `/home/carl/horizon-1.21.5-data/java-attempt10-done`):** **STATUS PASS,
EXIT_RC 0**. STEP 1a `horizon-java-host --lib` **PASS rc=0** in 0 s (**53 passed / 0 failed / 0 ignored / 0 measured
/ 0 filtered**, finished 0.01s); STEP 1b `horizon-client --lib game::java_host::tests::` **PASS rc=0** in 178 s
(**12 passed / 0 failed / 0 ignored / 0 measured / 1235 filtered**, finished 0.00s); STEP 2 fresh-scratch facade
build **PASS rc=0** in 19 s (`classes 9102, members mapped 86583, unmatched 0`; HANDLE copied 82, stubbed 1202
(6863 members), hand-written 405; RENDER copied 46, stubbed 181 (1230 members), hand-written 121; PURE copied 486,
stubbed 0 (0 members), hand-written 0; closure rounds 6, classes copied=614 stubbed=1383 (stub members 8093) hw
merged=526 hw new=144, jar entries 2144; widen cross-class access 43 classes / 17 members; 34 WARNs; clinit
hazards 47; hand-written members not vanilla 1094; `java-build-errors.txt` absent); STEP 3a smoke-example build
**PASS rc=0** in 0 s (`Finished fast profile ... in 0.13s`); STEP 3b normal smoke **PASS rc=0** in 4 s with
`miss_report=EMPTY` (booted 2.611 s, 4 draw ops, world render 649 bytes / 1 op, crafting 138 / merchant 104 draw
ops, all 49 probes `ok=true` incl. screen items, creative screen 140/search, all four mini hud probes,
tweakeroo/item scroller features, snapshot variants, mixin targets and `renderers load probe: ok=true loaded=29/29`;
only print-only non-fatal `ghost render probe: ok=false stage=create-schematic error=no-schematic-class`; final
`missing:` EMPTY); STEP 4 GUI smoke (`HORIZON_SMOKE_OPEN_GUI=1`) **PASS rc=0** in 5 s (`miss_report=EMPTY`,
`A+C consumed=false`, 217 draw ops, 49 probes `ok=true`, renderers 29/29, only the same print-only ghost probe;
final `missing:` EMPTY); STEP 5a mixin-export **PASS rc=0** in 5 s (`exported_classes=301`, `miss_report=EMPTY`);
STEP 5b MixinAudit **PASS rc=0** in 1 s (**rows=765, exported_classes=301, 539 APPLIED / 20 NA / 114 NL / 92 TNF /
0 FAILED**: itemscroller 40/0/0, litematica 44/0/5, fabric-networking-api-v1 35/2/11, fabric-resource-loader-v0
6/3/22, malilib 56/1/1, minihud 49/0/19, fabric-command-api-v2 7/0/1, tweakermore 167/10/34/92 TNF, tweakeroo
135/4/21; NA breakdown: fabric-networking 2, fabric-resource-loader 3, malilib 1, tweakeroo 4, tweakermore 10 =
8 "0 injection points matched" + 2 "no handler merged"); STEP 6 rustfmt **informational INFO-DIFF rc=1** (not a
gate; 60 `Diff in` headers across 5 files, no formatting edits, source frozen). All asserted probes PASS: entity
variants ok incl. `tropical=DASHER/RED/BLUE` (and all species/axolotl/panda/sheep/etc.), creative/chat/behavioural/
feature/model/biome/etc.; only print-only non-fatal `ghost render probe: ok=false stage=create-schematic
error=no-schematic-class` remains (not asserted; GUI/MixinAudit passed); miss reports empty. Fixes validated in
attempt 10: TropicalFish packedId, Axolotl `isCommon` reflection, packrat `Scan.PURE_PREFIX` + `Util.growByHalf`,
`HorizonScreenItems` ItemScroller suppression, `DataComponentPatch`/`FacadeGen`/nest fixes, and the post-attempt-9
four hand-written facade implementations (`ClientPacketListener.getSuggestionsProvider()`, new `CraftingInput.java`,
new `FeatureFlagSet.java`, new `SharedConstants.java`). Java Phase-5 track complete; source frozen; no further
heavy needed for Java.
**Final P0/P1 verification (2026-12-28/29):** Final P0 fixes/tests after attempt 10: `launch_api` **PASS rc=0**
615 s (**4 passed / 0 failed**;
`/home/carl/horizon-1.21.5-data/heavy-queue/p0-verify-20261228-190949/launch_api.attempt1.log`);
`custom_component_wire` **PASS rc=0** 128 s (**1 passed / 0 failed** after the `custom.rs` 1.21.5 container/pot fix;
`.../p0b-verify-20261229-075950/custom_component_wire.log`); `horizon-protocol --lib --tests` **PASS rc=0** (**209
passed / 0 failed / 13 ignored + 1 passed**; `.../p0b-protocol-20261229-082836.log`). Full Rust workspace `cargo
test --profile fast --workspace --lib --bins --tests --no-fail-fast`: **PASS rc=0** in 1382 s, **all targets green**
(`/home/carl/horizon-1.21.5-data/heavy-queue/p1-final-20261229-083235/rust-workspace.log`), including
`horizon-java-host` **53 passed / 0 failed**, `horizon-client` **1210 / 0 / 37 ignored**, `horizon-client-lib`
**2040 / 0 / 73 ignored**, `horizon-client-render` **1525 / 0 / 45 ignored**, `horizon-command` **58 / 0**;
`weighted_provider` **3/3 PASS** after correcting `weighted.rs` (vanilla decodes all-zero weights OK and only
sampling errors; reverted the zero-total rejection and corrected expectations); `lan_bot` **18/18 PASS**. Python
unittest discovery: 673 tests, 1 failure + 17 errors + 1 skipped = 18 documented environment waivers (17 missing
`.github/workflows/*.yml` + 1 missing `.git` metadata); triage fixed 16 genuine stale-test/fixture drifts across 12
files (54 pure-Python tests pass), and the rust-fixture tests ran with no genuine failures
(`.../python-unittest.log`). Java/Fabric host attempt 10 PASS rc=0 remains the latest observed Java host runtime
run (source frozen after the P0 fixes; no further heavy run needed for the Java host); the print-only `ghost render
probe` remains non-fatal `ok=false stage=create-schematic error=no-schematic-class`, rustfmt remains informational
INFO-DIFF, single-player/LAN in-game verification is still UNRUN, and the MiniHUD 0.35.2 limitations plus the
server/Servux/Carpet unverified server-side behaviour remain honest P2 gaps. No new Java runtime results are
claimed here.
**Attempt 9 (history; 2026-12-27 15:53:48-15:54:11 UTC, 23 s, battery 99%, disk free start 20,489,072 KiB ->
end 20,489,032 KiB (queue.log JOB-END records disk_free_kb=20,489,016; gate 15,728,640 KiB), scratch
`/tmp/opencode/jh-game-phase5-queue-oaDfmX`, queue dir
`/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-155348`, archived in
`.local/java-host-phase5-logs/attempt9-20261227-1553/`):** STATUS FAIL, EXIT_RC 20; STEP 1a/1b/2/3a PASS (53/0,
12/0 / 1235 filtered, facade build 18 s with HANDLE copied 82, stubbed 1201 (6840 members), hand-written 402;
RENDER 46/181 (1230 members)/121; PURE 486; closure rounds 6, classes copied=614 stubbed=1382 (stub members 8070)
hw merged=523 hw new=144, jar entries 2143; smoke-example build 0 s); STEP 3b normal smoke FAIL rc=101 in 4 s at
`java_host_smoke.rs:1928` ONLY at the final missing facade members assertion after all probes through the feature
classes passed (entity variants probe `ok=true` with `tropical=DASHER/RED/BLUE`, validating the post-attempt-8
TropicalFish fix; `selectors/nbt path probe: ok=true`; print-only diagnostics `renderers load probe: ok=false
loaded=0/29` and `ghost render probe: ok=false stage=create-schematic error=no-schematic-class` were non-fatal).
Four missing members listed: `ClientPacketListener.getSuggestionsProvider()ClientSuggestionProvider`,
`CraftingInput.of(IIList)CraftingInput`, `FeatureFlagSet.of()FeatureFlagSet`,
`SharedConstants.getCurrentVersion()WorldVersion`; fixed afterwards in source by four hand-written facade
additions (`ClientPacketListener.getSuggestionsProvider()`, new `CraftingInput.java`, new `FeatureFlagSet.java`,
new `SharedConstants.java`), validated in attempt 10. Steps 4 GUI smoke, 5a/5b MixinAudit and 6 rustfmt
SKIPPED/UNRUN.
**Attempt 8 (history; 2026-12-27 12:47:18-12:47:40 UTC / 14:47:18-14:47:40 EET, 22 s, battery 99% start/end, disk
free start 29,106,304 KiB -> end 29,106,288 KiB (gate 15,728,640 KiB; queue.log JOB-END records
disk_free_kb=29,106,280), scratch `/tmp/opencode/jh-game-phase5-queue-wMAu04`, queue dir
`/home/carl/horizon-1.21.5-data/heavy-queue/java-rerun-20261227-124718`, archive
`.local/java-host-phase5-logs/attempt8-20261227-1247/`):** **STATUS FAIL, EXIT_RC 20** (normal smoke failed
rc=101). STEP 1a `horizon-java-host --lib` **PASS rc=0** in 0 s (**53 passed / 0 failed / 0 ignored / 0 measured /
0 filtered**, finished 0.01s); STEP 1b `horizon-client --lib game::java_host::tests::` **PASS rc=0** in 0 s
(**12 passed / 0 failed / 0 ignored / 0 measured / 1235 filtered**, finished 0.00s); STEP 2 fresh-scratch facade
build **PASS rc=0** in 18 s (built in 17 s; counts above); STEP 3a smoke-example build **PASS rc=0** in 0 s
(`Finished fast profile ... in 0.06s`); STEP 3b normal smoke **FAIL rc=101** in 4 s (script EXIT_RC 20) at
`java_host_smoke.rs:1745:5` only on `entity variants probe: ok=false bad=tropical-pattern,tropical-unpack`. The
post-attempt-7 `isCommonVariant` reflection fix is built and the `isCommon()` `NoSuchMethodError` is gone. Steps 4
GUI smoke, 5a/5b MixinAudit and 6 rustfmt were SKIPPED/UNRUN. Post-attempt-8 TropicalFish fix (in source; validated
by attempt 9's passing `entity variants probe` and attempt 10 PASS): copied vanilla `TropicalFish$Pattern`
(`class_1474$class_1475`) uses `packedId = base.id | (patternIndex << 8)` (KOB=0, DASHER=768=0x300) and
`Pattern.byId(int)` is sparse packedId lookup (`byId(3)` = KOB), while Horizon snapshot `horizon$variant` stores
the pattern index 0..11; hand-written outer `TropicalFish.java` used `Pattern.byId(this.horizon$variant)` and
`packVariant` used `pattern.ordinal()`; fix in
`java-host/facade/net/minecraft/world/entity/animal/TropicalFish.java`: instance `getPattern()` maps 0..11 via
bounds-checked `Pattern.values()[id]` (fallback KOB), static `packVariant` uses `pattern.getPackedId() & 65535`
(base/colour ids masked `& 255`), static `getPattern(int)` unchanged; probe `HorizonVariantProbe.java` expected
packed updated from `3 | 14<<16 | 11<<24` to `3<<8 | 14<<16 | 11<<24` (DASHER.getPackedId()=768).
**Attempt 7 (history; 2026-12-27 11:33:09-11:33:32 UTC, 23 s, battery 99%, scratch
`/tmp/opencode/jh-game-phase5-queue-p9HojR`, queue dir `java-rerun-20261227-113309`, archive
`.local/java-host-phase5-logs/attempt7-20261227-1133/`):** STATUS FAIL, EXIT_RC 20; STEP 1a/1b/2/3a PASS (53/0,
12/0 / 1235 filtered, facade 19 s, smoke build 0 s); STEP 3b normal smoke FAIL rc=101 in 4 s at
`java_host_smoke.rs:1745` only on `entity variants probe` (`ok=false error=NoSuchMethodError:'boolean
net.minecraft.class_5762$class_5767.isCommon()'`), after passing `selectors/nbt path probe`; post-attempt-7 light fix
in `java-host/facade/dev/horizon/host/HorizonVariantProbe.java`: added reflection helper `isCommonVariant(Object)`
finding the non-static boolean field on the copied enum (`setAccessible(true)` -> `getBoolean`) and replaced the two
`isCommon()` calls (variant identity checks unchanged), built/smoked by attempt 8 (the `isCommon()` error is gone;
it failed only `tropical-pattern`/`tropical-unpack`), then validated in attempt 9 (`entity variants probe: ok=true`)
and attempt 10 PASS; steps 4-6 SKIPPED/UNRUN in attempts 7/8.
**Attempt 6 (history; 2026-12-27 10:42:08-10:42:30 UTC, 22 s, battery 100%, scratch
`/tmp/opencode/jh-game-phase5-queue-BMUx3k`, queue dir `java-rerun-20261227-104208`, archived in
`.local/java-host-phase5-logs/attempt6-20261227-1042/`):** STATUS FAIL, EXIT_RC 20. STEP 1a/1b/2/3a PASS (53/0,
12/0 / 1235 filtered, facade 17 s, smoke-example build 0 s); STEP 3b normal smoke FAIL rc=101 at
`java_host_smoke.rs:1739` only on `selectors/nbt path probe` (`Unexpected_trailing_data_at_position_0`), with
the post-attempt-5 `HorizonScreenItems.java` fix validated (`screen items probe: ok=true ...`) and all earlier
probes passing. Post-attempt-6 fix in `java-host/tools/Scan.java` (add `"net/minecraft/util/parsing/packrat/"`
to `PURE_PREFIX` so the packrat parser runtime behind pure copied `TagParser`/`SnbtGrammar*` is copied instead
of stubbed) and `java-host/facade/net/minecraft/Util.java` (vanilla `growByHalf(int,int)` added during static
review because copied packrat parser caches call it), validated in attempts 7, 8, 9 and 10 (`selectors/nbt path probe: ok=true`).
**Attempt 5 (history; 2026-12-27 08:07:13-08:07:37 UTC, 24 s, battery 90%, scratch
`/tmp/opencode/jh-game-phase5-queue-CUHHaF`, archived in `.local/java-host-phase5-logs/attempt5-20261227-0807/`):**
STEP 1a/1b/2/3a PASS (53/0, 12/0 / 1235 filtered, facade 20 s, smoke-example build 0 s); normal smoke FAIL rc=101
at `java_host_smoke.rs:1566` only on `screen items probe`, fixed afterwards in `HorizonScreenItems.java`
(ItemScroller crafting-fix suppression via reflection + real-player `CraftingMenu`; validated in attempts 6, 7, 8, 9 and 10).
**Attempt 4 (history; 2026-12-27 05:46:47-05:47:52 UTC, 65 s, battery 98% -> 95%, scratch
`/tmp/opencode/jh-game-phase5-queue-gvCWxT`, queue dir `java-rerun-20261227-054647`, archived in
`.local/java-host-phase5-logs/attempt4-20261227-0546/`):** STATUS FAIL, EXIT_RC 11. STEP 1a PASS (53/0) and
STEP 2 fresh-scratch facade build PASS rc=0 in 20 s (exact counts unchanged) confirmed the post-attempt-3
Java/`FacadeGen` fixes compile clean; STEP 1b FAIL rc=101 in 45 s (compile aborted, no test result line) on an
unrelated gameplay edit, not Java/facade: the `horizon-client` build script panicked at
`crates/horizon-client/build.rs:9:10` (`generating native mod API:
".../crates/horizon-client/src/game/commands/items.rs: expected identifier"`); steps 3a-6 skipped.
**Attempt 3 (history; 2026-12-27 01:26:27-01:26:51 UTC, 24 s, battery 100%, scratch `/tmp/opencode/jh-game-phase5-queue-P7RW69`,
queue dir `java-rerun-20261227-012627`, archived in `.local/java-host-phase5-logs/attempt3-20261227-0126/`):**
Rust tests PASS (53/0; 12/0, 1230 filtered); STEP 2 facade build PASS rc=0 in 18 s; STEP 3a smoke-example build
PASS rc=0 in 1 s; normal smoke failed rc=101 in 4 s at `java_host_smoke.rs:1266` on `component streams probe`
(`ok=false type=true patch=false delimited=false typed=false map=false`, `IllegalAccessError` on private
`DataComponentPatch(Map)` constructor); fixed afterwards in `DataComponentPatch.java` (four cross-class accesses
made public) plus static `FacadeGen` nest/remap/visibility fixes and follow-up static audit fixes (below). The
attempt-2 blockers passed in its log, and `component streams probe` now passes in attempts 5, 6, 7 and 8. **Attempts 2/1
(history):** attempt 2 (2026-12-26 23:27:10-23:27:37 UTC, 27 s, scratch `/tmp/opencode/jh-game-phase5-queue-0FTOHk`)
passed Rust tests (53/0, 12/0), facade build (18 s) and smoke-example build (4 s), then normal smoke failed
rc=101 at `java_host_smoke.rs:1036` (`advanced components probe` `ok=false`) with three runtime errors fixed in
source (chat `GuiMessageTag.Icon`, private `DataComponentType$HorizonIds.NEXT_NUM`, `NbtPathArgument`
nested-class access); attempt 1 (2026-12-26 21:27:16-21:27:28 UTC, 12 s, scratch
`/tmp/opencode/jh-game-phase5-queue-lXYHLe`, queue run `run-20261226-212046`) passed both Rust test steps, then
the fresh-scratch facade build failed rc=1 in 11 s with two javac errors
(`LevelRenderer.BrightnessGetter.DEFAULT` unqualified 2-arg `getLightColor(level, pos)` now
`LevelRenderer.getLightColor(level, pos)`; private `ChunkMap.TrackedEntity` in `HorizonMixinTargetsProbe` now
`forceLoadNested(ChunkMap.class)`, counts 1 so `TOTAL_CLASSES` stays 38); steps 3a-6 skipped. Both fixes are
carried in attempts 2 through 10. **Post-attempt-3 source fixes** (confirmed to compile clean by attempts 4 through
10 STEP 2 facade builds; `component streams` and the earlier probes now pass in attempts 5, 6, 7, 8, 9 and 10): **A.** four latent
cross-class accesses in hand-written
`java-host/facade/net/minecraft/core/component/DataComponentPatch.java` made public — `DataComponentPatch(Map)`
constructor (called by `DataComponentPatch$Builder`), `map` field (read by the anonymous codec class) and
`encodePatch`/`decodePatch` (called by the anonymous `STREAM_CODEC`/`DELIMITED_STREAM_CODEC` classes);
same-class private helpers left private; the static audit confirmed all four (`Builder.build` → outer `(Map)`
constructor, anonymous `$1`/`$2` stream codecs → `encodePatch`/`decodePatch`, anonymous `$3` codec → `map`
field) were the only cross-class accesses there, and the component-package audit found no other cross-class
private accesses. **B.** `FacadeGen` root fixes in `java-host/tools/FacadeGen.java`: `stub()` preserves filtered
vanilla `nestHostClass`/`nestMembers` for classes present in the facade (copied/merged vanilla nest families
such as `ClientboundPlayerInfoUpdatePacket$Action` accessing `Entry` private fields keep valid nest
membership), and `merge()` propagates hand-written `ACC_PUBLIC` onto merged mapped classes (fixes source-public
mapped nested classes such as `GhostSlots$GhostSlot` used by `HorizonRecipeProbe`,
`EntitySelectorOptions$Option`, `Minecraft$GameLoadCookie`, `MerchantScreen$TradeOfferButton`,
`FogRenderer$MobEffectFogFunction`, `ItemCooldowns$CooldownInstance`, `DataComponentType$SimpleType`); the
systematic `FacadeGen` post-pass `widenHwCrossClassAccess(out)` remains as the private/cross-package widening
guard: it parses output `.class` bytes, scans hand-written output classes (excluding copied vanilla) for
cross-class references (`MethodInsn`/`FieldInsn`/`TypeInsn`/`MultiANewArray`/`InvokeDynamic`/`ConstantDynamic`/
`LdcInsn` handles and types), widens the target class to `ACC_PUBLIC` if non-public and widens referenced
members to `public` when `private` (always) or package-private/protected across packages; logs `widen
cross-class access: N classes, M members (hand-written facade calls)`; hand-written new classes in
`dev.horizon.*` with private nested constructor accesses are covered by this widening pass. **C.** four
high-confidence cross-package facade source hazards fixed: `SpecialBlockModelRenderer.horizon$yRot(Direction)`
replaced an enum switch (synthetic package-private `$1` switch-map class left in the named package) with
explicit `if` comparisons (null/SOUTH/WEST/NORTH/EAST/fallback; values unchanged 0/0/90/180/270/0);
`AbstractSignRenderer` nested `LineSplitter` changed `private interface` → `public interface`; `Wolf` removed
private nested `ClientAssetRef` with `horizon$wolfAsset`/`getTexture()` using `ResourceLocation` directly and
identical behavior; `CreativeModeTab` replaced anonymous `Output` (package-private `$1` in the named package)
with named `public static final class HorizonOutput implements Output` with public
`HorizonOutput(CreativeModeTab)` constructor and same accept/acceptAll behavior. **D.** follow-up post-attempt-3
static audit fixes (in source; attempts 4 through 10 STEP 2 facade builds compiled them clean; attempt 5's normal smoke
reached `screen items probe` at line 1566, attempt 6's ran on to `selectors/nbt path probe` at line 1739, attempt 7
passed it and failed at `entity variants probe` at line 1745, attempt 8 (with the post-attempt-7 fix) passed it
and failed only at `entity variants probe` with `ok=false bad=tropical-pattern,tropical-unpack`, attempt 9 validated
the post-attempt-8 TropicalFish fix and passed all probes through the feature classes before failing at the final
missing facade members assertion, and attempt 10 fixed those four members and PASSED with all asserted probes
passing):
`FacadeGen.merge()`
now adopts the hand-written superclass
when it differs from vanilla (warning notes `(adopting hand-written)`, also adopts `h.signature`) and
regenerates kept stub constructor bodies against the new superclass, fixing VerifyError classes `EntityReference`
(source record vs vanilla class; immediate `probeEntityVariants` path), `HitboxesRenderState`,
`ModelLayerLocation`, `PartPose`, `Minecraft$GameLoadCookie` (source class vs vanilla record),
`ClientboundContainerClosePacket`/`ClientboundContainerSetDataPacket` (source record vs vanilla class) and
`BoatRenderer`/`MinecartRenderer` (source extends `EntityRenderer` vs vanilla
`AbstractBoatRenderer`/`AbstractMinecartRenderer`), plus source hierarchy fix `ArmedEntityRenderState extends
LivingEntityRenderState` and `HumanoidRenderState extends ArmedEntityRenderState` matching vanilla
`EntityRenderState <- LivingEntityRenderState <- ArmedEntityRenderState <- HumanoidRenderState`;
`FacadeGen.widenHwCrossClassAccess` now also scans copied vanilla callers, restricting widening to hand-written
target classes (`hwTargets`) and covering copied `ClientboundPlayerInfoUpdatePacket$Action` synthetic lambdas
reading private fields of hand-written `Entry` (`comp_3324`/`comp_2889`/`comp_1112`); `Bridge.setItems` now
resolves `Items.*` field ids through `HorizonBlocks.namedField(f.getName())` instead of raw intermediary names
(`field_*`), matching Blocks/Fluids so `Items.*` constants can be populated after `setItems`. Attempt 5's normal
smoke ran past these fixes (all earlier probes pass, including `component streams` and `components/nbt`) and
failed only on the `screen items probe` (`java_host_smoke.rs:1566`); its post-attempt-5 light source fix in
`HorizonScreenItems.java` (ItemScroller crafting-fix config suppression via reflection + real-player
`CraftingMenu`) was compiled clean by attempts 6, 7, 8, 9 and 10's STEP 2 facade builds and runtime-validated by
attempts 6, 7, 8, 9 and 10's passing `screen items probe` (`ok=true container=4 state=8 slot0=minecraft:stick*2 slot1=minecraft:oak_planks*4
slot2=minecraft:cobblestone*5 slot3=minecraft:diamond_sword*1 custom=Blade carried=minecraft:apple*3
invSlot=minecraft:dirt*6 invState=9 invDirect=minecraft:stone*7 data=123 applied=6 errors=0 errorTracked=true
contentOps=2 slotOps=1 cursorOps=1 inventoryOps=1 dataOps=1`). Attempts 6, 7, 8, 9 and 10's normal smokes then ran on through
creative screen draw ops 140 / creative search, all four mini hud probes, tweakeroo/item scroller features,
snapshot variants and mixin targets (`ok=true loaded=38 failed=0 total=38 rows=43`); attempt 6 failed only on
`selectors/nbt path probe` at `java_host_smoke.rs:1739` (post-attempt-6 light source fixes in
`java-host/tools/Scan.java`: add `"net/minecraft/util/parsing/packrat/"` to `PURE_PREFIX` so the packrat parser
runtime behind pure copied vanilla `TagParser`/`SnbtGrammar*` is copied from the client jar instead of stubbed;
static review of that fix also added vanilla `Util.growByHalf(int,int)` to hand-written
`java-host/facade/net/minecraft/Util.java` so copied packrat parser caches/scopes grow correctly; built/smoked
and validated by attempts 7, 8, 9 and 10: `selectors/nbt path probe: ok=true nbt=ok sel=ok pattern=ok minmax=ok wrapped=ok
flag=ok entities=4 players=2`), attempt 7 passed the `selectors/nbt path probe` and failed only on
`entity variants probe` at `java_host_smoke.rs:1745` (`ok=false error=NoSuchMethodError:'boolean
net.minecraft.class_5762$class_5767.isCommon()'`, root cause `Axolotl$Variant` copied vanilla enum without
`isCommon()`; post-attempt-7 light fix in `java-host/facade/dev/horizon/host/HorizonVariantProbe.java` adds
reflection helper `isCommonVariant(Object)` finding the non-static boolean field on the copied enum with
`setAccessible(true)` -> `getBoolean` and replaces the two `isCommon()` calls; variant identity checks
unchanged; static-reviewed clean), and attempt 8 built/smoked that fix: the `isCommon()` `NoSuchMethodError` is
gone, `selectors/nbt path probe` passes (`ok=true nbt=ok sel=ok pattern=ok minmax=ok wrapped=ok flag=ok
entities=4 players=2`), and normal smoke failed only on `entity variants probe` at `java_host_smoke.rs:1745`
(`ok=false bad=tropical-pattern,tropical-unpack`; everything after that probe line in the attempt-8 smoke was
not reached because the smoke panics before the end). Post-attempt-8 TropicalFish fix (in source; validated by
attempt 9's passing `entity variants probe: ok=true` with `tropical=DASHER/RED/BLUE` and attempt 10 PASS): copied
vanilla `TropicalFish$Pattern` (`class_1474$class_1475`) uses `packedId = base.id | (patternIndex << 8)` (KOB=0,
DASHER=768=0x300) and `Pattern.byId(int)` is sparse packedId lookup (`byId(3)` = KOB), while Horizon snapshot
`horizon$variant` stores pattern index 0..11; outer `TropicalFish.java` fixed so instance `getPattern()` maps 0..11
via bounds-checked `Pattern.values()[id]` (fallback KOB), static `packVariant` uses `pattern.getPackedId() & 65535`
(base/colour ids `& 255`), static `getPattern(int)` unchanged; probe `HorizonVariantProbe.java` expected packed
updated from `3 | 14<<16 | 11<<24` to `3<<8 | 14<<16 | 11<<24` (DASHER.getPackedId()=768). At attempts 1-9, GUI
smoke (`HORIZON_SMOKE_OPEN_GUI=1`), MixinAudit and rustfmt were skipped after their earlier failures; attempt 10
PASSed all steps: GUI smoke rc=0 (217 draw ops, `miss_report=EMPTY`), mixin-export `exported_classes=301`,
MixinAudit 765 rows / 301 exported classes / **539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED**, rustfmt
informational INFO-DIFF rc=1. All probes through the feature classes passed in attempts 9 and 10 (incl.
`renderers load probe: ok=true loaded=29/29` in attempt 10; `ghost render probe` remains print-only non-fatal
`ok=false stage=create-schematic error=no-schematic-class`, not asserted); single-player/LAN in-game verification
remains UNRUN. **Earlier attempts (history):** attempt 2 (2026-12-26 23:27:10-23:27:37 UTC,
27 s; scratch `/tmp/opencode/jh-game-phase5-queue-0FTOHk`) passed Rust tests (53/0, 12/0), facade build (18 s)
and smoke-example build (4 s), then normal smoke failed rc=101 at `java_host_smoke.rs:1036` (`advanced components
probe` `ok=false`) with three runtime errors fixed in source (chat `GuiMessageTag.Icon`, private
`DataComponentType$HorizonIds.NEXT_NUM`, `NbtPathArgument` nested-class access); attempt 1 (2026-12-26
21:27:16-21:27:28 UTC, 12 s; scratch `/tmp/opencode/jh-game-phase5-queue-lXYHLe`; queue run `run-20261226-212046`)
passed both Rust test steps (53/0, 12/0), then the fresh-scratch facade build failed rc=1 in 11 s with two javac
errors, both fixed in source and carried into attempts 2 through 10: `LevelRenderer.BrightnessGetter.DEFAULT`'s
unqualified 2-arg `getLightColor(level, pos)` resolved to the 3-arg interface method (now
`LevelRenderer.getLightColor(level, pos)`), and `HorizonMixinTargetsProbe` referenced private
`ChunkMap.TrackedEntity` (now `forceLoadNested(ChunkMap.class)`, `getDeclaredClasses()` +
`Class.forName(name, false, loader)`, counts 1 so `TOTAL_CLASSES` stays 38); steps 3a-6 were skipped. Static review
(light, no compiler) fixed two confirmed compile errors before attempt 1 (`RenderLayerParent.getTextureLocation`
removed to restore vanilla `getModel()`, and the v3 block-model wire test fixture
`block_model_wire_round_trips_and_rejects_malformed`, model flags byte; now passes in STEP 1a). **Reviewer
pre-attempt-2 fixes (in source):** the reviewer found no additional javac blockers beyond the two facade errors,
but found four high-confidence smoke assertion failures in the new chat probes, fixed before attempt 2:
`HorizonChatProbe.probeChatScreenHooks` (required 15 methods while checking 11; Mojang-name reflection on
intermediary-remapped members) rewritten to type/signature checks (`fields==5 && methods>=11`);
`HorizonChatProbe.probeChatHistory` and `Bridge.probePlayerChatFeed` no longer reflect `allMessages`/
`trimmedMessages` by Mojang name, now using the new `ChatComponent.horizon$lastGuiMessage()` (plus
`horizon$allCount()`/`horizon$trimmedCount()` for history); `Bridge.probeBiomeModifiers()` swamp colour
expectation updated to vanilla `0x6A7039`; `HorizonCreativeProbe.probeCreativeExtraItems()` now passes
`List<String>` item ids (Tweakeroo 0.24.2 `CreativeExtraItems.setCreativeExtraItems(List)` expects item id
strings, not `ItemStack`s; binary-inspected). Historical note: the `VERIFY_TBD` fields became `UNRUN`
placeholders in java-mod-host.md; attempt 10 PASS replaced the placeholders with verified results (49 probes
`ok=true` in normal/GUI/mixin-export smokes, `miss_report=EMPTY`, MixinAudit 539/20/114/92/0, rustfmt
informational INFO-DIFF; only the print-only non-fatal `ghost render probe` remains `ok=false`). Medium-risk items:
`probeSelectorsAndNbtPath` failed in attempt 6 with
`CommandSyntaxException:Unexpected_trailing_data_at_position_0:_<--[HERE]` (packrat parser classes stubbed; fixed
in `Scan.java` `PURE_PREFIX` + `Util.growByHalf`) and NOW PASSES in attempts 7, 8, 9 and 10
(`selectors/nbt path probe: ok=true nbt=ok sel=ok pattern=ok minmax=ok wrapped=ok flag=ok entities=4 players=2`);
`HorizonMixinTargetsProbe` passed in attempts 6, 7, 8, 9 and 10 (`ok=true
loaded=38 failed=0 total=38 rows=43 baseCommandBlockField=true modelBlockRendererCache=true failedClasses=-`);
print-only `HorizonRendererProbe.probeRenderersLoad` passed in attempt 10 (`ok=true loaded=29/29`; it printed
`ok=false loaded=0/29` in attempt 9 and was fixed by the post-attempt-9 facade additions).
Earlier context: the lock-built run
~23:30 MSK 2026-12-25 (before the fixture fix; fast profile, `CARGO_TARGET_DIR=/home/carl/horizon-1.21.5-data/target`,
`RUST_MIN_STACK=268435456`, `CARGO_INCREMENTAL=0`, heavy-run/cargo-build flock) had 52 passed / 1 failed on that
fixture and `java_host_smoke` example build rc=0. Implemented in source this slice (attempt 10 PASS validated
all asserted probes in normal/GUI/mixin-export smokes: 49 probes `ok=true` each, `missing:` report EMPTY in all
three smokes, GUI smoke 217 draw ops, MixinAudit PASS 539/20/114/92/0, rustfmt informational INFO-DIFF; the
post-attempt-9 four hand-written facade additions `ClientPacketListener.getSuggestionsProvider()`,
`CraftingInput.java`, `FeatureFlagSet.java` and `SharedConstants.java` fixed attempt 9's missing-members
assertion; only the print-only non-fatal `ghost render probe` remains `ok=false stage=create-schematic
error=no-schematic-class`):
world snapshot v8 per-entity variant data and per-species variant
getters/registries; hand-written entity/renderer facades (render states, models,
`EntityRendererProvider`/`EntityRenderers`, special/projectile renderers, `BlockEntityRenderer` + special BE
renderers, dispatcher prepare/shouldRender chain, ghost-world box geometry and the Litematica synthetic schematic
probe `HorizonGhostProbe`); snapshot `Stack` raw NBT and decorated-pot raw block-entity NBT, real
`DataComponentType`/`DataComponentPatch` stream codecs and `ItemStack.MAP_CODEC`; full `NbtPathArgument` and
`EntitySelector` parsers; model feed v3 (per-model/per-quad AO/light/shade, 7 biome colours, exact `BiomeManager`
zoom/blend, `BiomeColors`/`BlockColors` averages) and improved liquid/special renderers; container
content/slot/cursor/inventory/data forwarding, real creative tabs, recipe wire v2 (`HorizonRecipes` modified)
and recipe-book fidelity, real chat/command history and `GuiMessage`; HUD metadata version 1 and compact Carpet
mobcaps in the server-mods smoke (server-mod helpers `mobcap_line`, `HUD_VERSION=1`, `footer_message` confirmed
present by static read; no server-mod source edits by this category; attempts 6, 7, 8, 9 and 10 observed the four
mini hud probes passing, `hudVersion=servux-fabric-1.21.5-0.6.1`, and the compact carpet mobcaps
`3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`). Remaining gaps/next steps: attempt 10 remains the latest Java/Fabric host runtime run (PASS, EXIT_RC 0,
2026-12-27 17:10:05-17:13:39 UTC, 214 s, archive `.local/java-host-phase5-logs/attempt10-20261227-1710-PASS/`,
marker `/home/carl/horizon-1.21.5-data/java-attempt10-done`; details in the attempt-10 block above). It passed
STEP 1a/1b/2/3a/3b/4/5a/5b (53/0; 12/0 / 1235 filtered; fresh-scratch facade build 19 s, `classes 9102, members
mapped 86583, unmatched 0`, HANDLE copied 82, stubbed 1202 (6863 members), hand-written 405; RENDER copied 46,
stubbed 181 (1230 members), hand-written 121; PURE copied 486, stubbed 0 (0 members), hand-written 0; referenced
directly by mods `[HANDLE/copy=62 classes/163 members, HANDLE/stub=781 classes/2769 members, PURE/copy=138
classes/614 members, RENDER/copy=33 classes/126 members, RENDER/stub=103 classes/318 members]`; closure rounds 6,
classes copied=614 stubbed=1383 (stub members 8093) hw merged=526 hw new=144, jar entries 2144, facadegen.log
21,279 B / 222 lines, 34 WARNs, widen 43/17, clinit hazards 47, hand-written members not vanilla 1094;
smoke-example build 0 s; normal smoke PASS 4 s `miss_report=EMPTY`; GUI smoke PASS 5 s `miss_report=EMPTY` 217
draw ops; mixin-export PASS 5 s `exported_classes=301`; MixinAudit PASS 1 s rows=765, exported_classes=301, 539
APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED; STEP 6 rustfmt informational INFO-DIFF rc=1, not a gate). All
asserted probes PASS in normal, GUI and mixin-export smokes (49 probes `ok=true` each, incl. screen items, creative
screen 140/search, all four mini hud probes, tweakeroo/item scroller features and behavioural probes, feature
classes, entity variants `tropical=DASHER/RED/BLUE`, snapshot variants, mixin targets `ok=true loaded=38 failed=0
total=38 rows=43`, selectors/nbt path `ok=true`, `renderers load probe: ok=true loaded=29/29`); the only `ok=false`
line is the print-only non-fatal `ghost render probe: ok=false stage=create-schematic error=no-schematic-class`
(not asserted; GUI/MixinAudit passed), and `missing:` is EMPTY in all three smokes.
Attempt 9 (history) passed STEP 1a/1b/2/3a (53/0, 12/0 / 1235 filtered, facade 18 s, smoke-example build 0 s) and
normal smoke failed only at the final missing-facade-members assertion (four members:
`ClientPacketListener.getSuggestionsProvider()`, `CraftingInput.of(IIList)`, `FeatureFlagSet.of()`,
`SharedConstants.getCurrentVersion()`), after all probes through the feature classes passed (TropicalFish fix
validated, `tropical=DASHER/RED/BLUE`; print-only renderers load `ok=false loaded=0/29`); the four members were
added afterwards and validated in attempt 10. Attempt 8 (history) failed only `entity variants probe: ok=false
bad=tropical-pattern,tropical-unpack` (fixed by the TropicalFish fix validated in attempts 9 and 10). Attempt 6
(history) passed STEP 1a/1b/2/3a (53/0, 12/0, facade 17 s, smoke-example
build 0 s) and failed normal smoke only on `selectors/nbt path probe` at line 1739 (fixed afterwards by
`Scan.java` packrat `PURE_PREFIX` + `Util.growByHalf`, now passing in attempts 7, 8, 9 and 10); attempt 5 (history) passed
STEP 1a/1b/2/3a and failed normal smoke only on `screen items probe` at line 1566 (fixed afterwards in
`HorizonScreenItems.java`, now passing in attempts 6, 7, 8, 9 and 10); attempt 4 (history) passed STEP 1a and the facade
build (20 s) and failed STEP 1b on the unrelated gameplay `items.rs` build-script parse error; attempt 3
(history) failed normal smoke on the `component streams probe` (`DataComponentPatch` cross-class access) fixed
afterwards, plus the post-attempt-3 `FacadeGen` `stub()`/`merge()`/`widenHwCrossClassAccess` fixes, four
cross-package facade source hazards and follow-up static audit fixes (`FacadeGen` hand-written superclass
adoption/constructor regeneration, `ArmedEntityRenderState`/`HumanoidRenderState` hierarchy, copied-caller
widening restricted to `hwTargets`, `Bridge.setItems` `Items.*` named-field lookup; attempts 4 through 10
STEP 2 facade builds confirmed compile clean). Not yet verified: single-player/LAN in-game verification was not
run; the print-only `ghost render probe` remains non-fatal `ok=false stage=create-schematic error=no-schematic-class`
(not asserted; not claimed passing); Litematica ghost
rendering end-to-end is still unverified; entity render ramps are minimal generic boxes in schematic worlds (no per-species
models/skins/animations), no runtime JSON model loading in Java, unfed synthetic states fall back to VoxelShape
AABBs, liquid/special renderers remain approximations, remote screen mapping only covers Horizon's
inventory/crafting/merchant/creative screens (`Screen::Creative` maps to facade `Bridge.openScreen(4)`,
kinds 1/2/3/4; creative screen/search observed in attempts 6, 7, 8, 9 and 10), recipe-wire category mapping is best-effort, chat
click/hover events are ignored. Latest verified MixinAudit is attempt 10: 539 APPLIED / 20 NA / 114 NL / 92 TNF
/ 0 FAILED on 765 rows and 301 exported classes (0 failed everywhere; 20 NA = fabric-networking 2,
fabric-resource-loader 3, malilib 1, tweakeroo 4, tweakermore 10 = 8 `0 injection points matched` + 2 `no handler
merged`; 114 NL; 92 TNF). Java Phase-5 track complete; source frozen; single-player/LAN in-game verification
remains UNRUN.

Sources (all read-only): jars in `.minecraft/versions/Server/mods`, decompiled with Vineflower into
`horizon-1.21.5-data/modsrc/<mod>/src` (resources, lang files in `.../<mod>/jar`). Full per-option lists with
defaults and English descriptions: `horizon-1.21.5-data/modsrc/features/{litematica,minihud,tweakeroo,itemscroller,tweakermore}.txt`
(`section|key|default|description`). The user's configs are in `.minecraft/versions/Server/config`.

Marks: **U** = the user has it on or bound (do first). Status: DONE / PARTIAL / MISSING in Horizon.
Needs: C = client only, S = needs Servux, K = needs Carpet.

## 0. Summary

| Mod | Config entries (defs) | User-used | Horizon |
|---|---|---|---|
| MaLiLib 0.24.2 | framework (JSON config, keybinds, GUI, overlays) | all of it | Loaded as a Fabric mod via the Java/Fabric host; config GUI renders and takes input; config `setupInboundProtocol` + `renderTooltipInternal` `popPose`/`positionTooltip` mixins, the `handleLogin` `setLevel` call site and packet handlers now apply (MixinAudit 2026-12-25 Phase 4: **54 APPLIED / 0 NA / 4 NL**; the Phase-4 +17 APPLIED rows include MaLiLib `IMixinAbstractHorseEntity`/`MixinAbstractHorseEntity` (`AbstractHorse.inventory`/`createInventory`) and `IMixinPiglinEntity`/`MixinPiglinEntity` (`Piglin.inventory`/`<init>`); audit total 451 APPLIED / 2 NA / 220 NL / 92 TNF / 0 FAILED; Phase-5 attempt 10 (2026-12-27): **56 APPLIED / 1 NA / 1 NL**; latest audit total **539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED**, 765 rows, 301 exported classes) |
| Litematica 0.22.1 | 144 settings, 66 hotkeys, ~25 renderer/overlay switches | ~60 (see 1) | PARTIAL: Java/Fabric host initializes it (hooks/overlays, config); local block/fluid/height/light/biome and nearby-entity snapshots wired now (ray trace/block/entity queries inside the 5×5-chunk / 80×80 region and 64-block entity radius see real states and entities as of 2026-12-25; `Level.getBlockEntity` answers signs, banners, containers, spawners, ... in that region); schematic-world data facade done (`WorldSchematic`/`ChunkSchematic`/`ChunkManagerSchematic`/`FakeLightingProvider` verified standalone) and client chunks are snapshot-backed (`ClientSnapshotChunk`); host supports world-space indexed/textured draws, styled world text (`WORLD_TEXT_STYLED`), and block models from the Rust baked-model feed since Phase 3 (`HorizonBlockModel` with cull/unculled quad groups, real liquid quads, minimal special boxes; Phase 4 feed v2 adds per-state Single/Weighted/Multipart choices, per-position seeding, `neoforge_data.color` vertex colour, biome climate feed with dark_forest/swamp modifiers, multi-box special renderers and liquid per-corner heights; no runtime JSON model loading in Java and unfed states still fall back to VoxelShape AABBs), and `MixinHandledScreen` `ACS.render` + `BlockItem.getPlacementState` now apply (MixinAudit 2026-12-25: 35 APPLIED / 0 NA / 14 NL; Phase 4 merged handler counts `renderEntities` ×5, `renderBlockEntities` ×4, `handleSystemChat` ×2; Phase-5 attempt 10 (2026-12-27): **44 APPLIED / 0 NA / 5 NL**; latest audit total **539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED**, 765 rows, 301 exported classes), but ghost-block rendering is not yet verified end to end (no synthetic schematic render probe in Phase 4; Phase-5 attempt 10's print-only `ghost render probe` remains `ok=false stage=create-schematic error=no-schematic-class`, not asserted); format crate 22 exists |
| MiniHUD 0.35.2 | 59 info lines, 40 renderer toggles, 140 settings | 15 lines, 4 overlays | PARTIAL: Java/Fabric host renders default HUD lines and HUD textured draws (GUI smoke 217 draw ops incl. 68 textured-mesh ops, 2026-12-25); local block/fluid/height/light/biome and nearby-entity queries answer from the world/entity snapshot (local region is now 5×5 chunks / 80×80, snapshot v5); light-level overlay NPE fixed via snapshot-backed client chunks; tab-list/time/spawn/system-chat forwarding implemented and verified 2026-12-24; 2026-12-25 smokes show the first real client-side MiniHUD Servux `CustomPayload` outbox traffic (`servux:structures`, `servux:debug_service`, `minecraft:register`), with `handleTagQueryPacket`/`handleDebugQueryHandler` and `handleLogin` now applying (MixinAudit 39 APPLIED / 5 NA / 24 NL); server (TPS/Servux/Carpet) info lines still need server-side data and TPS/mobcap parsing is unverified (client requests observed; server mods owned separately; native F3 chunk borders/hitboxes only). Phase 3 (2026-12-25): snapshot v6 + structured text components (`Bridge.tabListJson`/`systemChatJson`, `HorizonComponents`, real `TranslatableContents`) and end-to-end smoke with real `horizon-server-mods` payload builders verify Servux structures (`servuxStruct=1 boxes=10,60,-20,30,70,0`), `servux:hud_metadata` spawn/radius/seed (`spawn=123,64,-456 spawnValid=true radius=5 seed=9876543210 seedValid=true hudServux=true hudVersion=servux-fabric-1.21.5-0.6.1`) and Carpet footer parsing (`tps=17.5 mspt=60.0 tpsValid=true carpet=true mobcapValid=true mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`); MixinAudit 44 APPLIED / 0 NA / 24 NL (audit total 434 APPLIED / 2 NA / 0 FAILED); remaining server-side coordination (historical Phase-3 note; superseded by current server source: `mobcap_line` emits the compact `3/70,1/10,...` format, `HUD_VERSION=1` is sent for HUD metadata packet type 1 and spawn metadata packet type 3, and logger types 7/8 are supported/advertised): `mobcap_line` human-readable vs MiniHUD compact `PATTERN_CARPET_MOBCAPS`, `servux:hud_metadata` version 2 vs MiniHUD 1 warning, MiniHUD ignores Servux logger types 7/8, TIS MSPT not loaded. Phase 4 (2026-12-25): MixinAudit **45 APPLIED / 0 NA / 23 NL** (newly APPLIED `IMixinSkeletonEntity` `Skeleton.conversionTime`; merged handler counts `handleSystemChat`/`handleTabListCustomisation`/`handleSetTime`/`handleSetSpawn` ×2; audit total 451 APPLIED / 2 NA / 220 NL / 92 TNF / 0 FAILED); MiniHUD/Servux/Carpet probes unchanged and pass (structures `servuxStruct=1 boxes=10,60,-20,30,70,0`; HUD metadata spawn/radius/seed valid with the version-2 warning (historical Phase-4: attempts 6, 7, 8, 9 and 10 ran against version-1 metadata with `hudVersion=servux-fabric-1.21.5-0.6.1`); Carpet footer `tps=17.5 mspt=60.0 tpsValid=true carpet=true mobcapValid=true mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`); MiniHUD 0.35.2 has no TIS MSPT integration and does not implement Servux `hud_metadata` logger types 7/8 (its `ServuxHudPacket.Type` lacks them), TPS/MSPT/mobcaps come from the Carpet tab-list footer only, and it expects `hud_metadata` version 1 and the compact Carpet mobcap string; historical Phase-4 statements contradicted by current source: server `mobcap_line` is no longer human-readable (emits compact `3/70,1/10,...`), server `hud_metadata` is no longer version 2 (`HUD_VERSION=1` for HUD metadata packet type 1 and spawn metadata packet type 3) and logger types 7/8 are supported/advertised server-side (owned by server-mods; not edited here); runtime MiniHUD probes passed in normal smoke attempts 6, 7, 8, 9 and 10 (attempt 5 stopped at the `screen items probe` before reaching them), and GUI smoke/Mixin runtime is verified by attempt 10 PASS (Phase-5 attempt 10 MixinAudit: **49 APPLIED / 0 NA / 19 NL**; latest audit total **539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED**, 765 rows, 301 exported classes; runtime MiniHUD probes passed in attempt 10's normal/GUI/mixin-export smokes with `hudVersion=servux-fabric-1.21.5-0.6.1` and carpet footer `tps=17.5 mspt=60.0 mobcapValid=true mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`) |
| Tweakeroo 0.24.2 | 83 tweaks, ~45 disables/fixes, 161 settings, 41 hotkeys | ~25 tweaks, 4 disables | PARTIAL: Java/Fabric host initializes it in the 6-mod smoke and its game-loop/input/FOV/render/pick/GUI hook mixins now apply (runTick RETURN, startAttack/startUseItem/handleKeybinds, GameRenderer.getFov/renderLevel/pick/bobView/renderItemInHand, ItemInHandRenderer, Camera.getFluidInCamera, MixinWorldRenderer, LevelRenderer setupRender/collectVisibleEntities, Minecraft.pickBlock, MultiPlayerGameMode useItem/startDestroyBlock/destroyBlock/startPrediction/performUseItemOn/lambdas, LocalPlayer aiStep/portal/sprint/input, LivingEntity aiStep/tickEffects/travelInAir, Entity moveOrInterpolateTo/jump factors, EntityRenderDispatcher/BlockEntityRenderDispatcher render, DebugScreenOverlay render/hooks, KeyboardHandler debug keys, Gui renderCrosshair/renderTabList/displayScoreboardSidebar/renderChat, ChatComponent, CreativeModeInventoryScreen, hasEffect, doWorldLoad setUsesAuthentication, Block.destroy, BlockItem.getPlacementState, TradeOffer.increaseUses; MixinAudit 2026-12-25: 115 APPLIED / 0 NA / 45 NL); feature behaviour (freecam, fly presets, placement restriction, chat history/styled HUD) is still partly unverified; remaining `useItemOn` HEAD is a TweakerMore conditional-mixin restriction and `ChatComponent` is hook/list-only with minimal `CreativeModeInventoryScreen`; Phase 3 (2026-12-25): new hand-written `ProjectileUtil.getEntityHitResult` gives real ray-AABB entity pick over `Level.getEntities` (0.3 expansion, tie-break by entity id) and `GameRenderer.pick` entity pick is on by default (`-Dhorizon.facade.entityPick=false` opt-out); snapshot v6 adds entity velocity/pose/absorption/vehicle/passengers/effects/equipment; MixinAudit unchanged 115/0/45; entity render matrices/`EntityRenderer` remain facade stubs (Horizon renders entities natively). Phase 4 (2026-12-25): reflection probe verifies freecam/fly-speed/chat-timestamp/placement toggles (`tweakeroo features probe: ok=true freecam=true fly=true flySpeed=0.050 chat=true placement=true tweakeroo=true`); styled HUD text op 10 and stored chat history (`chat history probe: ok=true count=3 last=Hello drawn=true`) verified; player-list wire (`ClientboundPlayerInfoUpdatePacket`/`PlayerInfo`, tab-list display names from `Remote.tab_players`); MixinAudit unchanged 115 APPLIED / 0 NA / 45 NL (audit total 451/2/220/92/0); entity render defaults/render matrices still stubs (dispatchers dispatch hooks but default renderers draw nothing and `EntityRenderDispatcher`/`BlockEntityRenderDispatcher` default renderers are null; variant getters/panda genes etc. stubbed; `OwnableEntity`/`Leashable` not explicitly implemented by mob classes; projectile rendering path not modeled); `ChatComponent` now stores history/renders and `ChatScreen` is minimal (no command history/suggestions); `CreativeModeInventoryScreen` tabs/search filtering/render/mouse/scroll/char wired (heuristic tabs, search UI minimal); Phase 5 attempt 10 (2026-12-27): MixinAudit **135 APPLIED / 4 NA / 21 NL** (4 NA `0 injection points matched`; latest audit total **539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED**, 765 rows, 301 exported classes; `tweakeroo behavioral probe: ok=true`, `tweakeroo features probe: ok=true`); 21 NOT LOADED handlers remain |
| ItemScroller 0.27.2 | 40 settings, 32 hotkeys, 12 feature toggles | all toggles on | PARTIAL native (Mouse Tweaks-style + sort); Java/Fabric host initializes it in the 6-mod smoke and **all 40 ItemScroller mixins now APPLY** (MixinAudit 2026-12-25: 40 APPLIED / 0 NA / 0 NL) after the 2026-12-25 slice: `MerchantScreen` renderScroller/tradeOfferButtons/TradeOfferButton getX, `MerchantMenu` getOffers/setOffers, `ClientRecipeBook` known/add, `Ingredient` values, `CraftingMenu` slotsChanged/slotChangedCraftingGrid, `EffectsInInventory` renderEffects, `RecipeBookComponent`, `AbstractContainerScreen`/`InventoryScreen`/`CraftingScreen`/`MerchantScreen` rendering, durability/cooldown bars and source-region sprite cropping in `GuiGraphics`, `handleLogin`/`handleContainerSetSlot`/`handleMerchantOffers` handlers; feature behaviour beyond UI/hooks (auto-craft, villager favourites, mass craft, sort) is unverified and Rust remote-menu/recipe-book/merchant-offer forwarding is not wired; Phase 3 (2026-12-25) wires the Rust remote menu mapping (inventory/merchant/crafting -> facade kinds 1/2/3), server `RecipeBookAdd`/`RecipeBookRemove` -> `Remote.java_recipes` -> `ClientRecipeBook` (`recipe book probe ok=true count=1 first=minecraft:dirtx2`), merchant offers -> `MerchantOffers` (`merchant offers probe ok=true offers=2 first=minecraft:cobblestonex4->minecraft:dirtx2`; merchant screen 104 draw ops, crafting 111) and outbox ops `SelectTrade`/`PlaceRecipe` (`ServerboundSelectTradePacket`/`ServerboundPlaceRecipePacket`; `select trade probe ok=true index=1`, outbox `SelectTrade { item: 1 }`); MixinAudit unchanged 40 APPLIED / 0 NA / 0 NL; feature behaviour beyond UI/hooks is still unverified. Phase 4 (2026-12-25): reflection probe verifies feature singletons (`item scroller features probe: ok=true recipeStorage=true villagerStorage=true`); recipe-book settings/ghost recipe wire + outbox ops 7/8 (`recipe book flow probe: ok=true open=true filtering=false ghostPkt=true ghostSlots=2 clicked=true last=7`, outbox `PlaceRecipe { container: 0, recipe: 7, use_max: false }` and `RecipeBookChangeSettings { book_type: 0, open: true, filtering: false }`) and creative tabs/search (`creative search probe: ok=true all=4 diamond=1 blocks=3 tabs=5`); MixinAudit unchanged 40/0/0 (audit total 451/2/220/92/0); Phase 5 attempt 10 (2026-12-27): MixinAudit **40 APPLIED / 0 NA / 0 NL** (latest audit total **539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED**, 765 rows, 301 exported classes; `item scroller behavioral probe: ok=true`, `item scroller features probe: ok=true`); mass-craft/villager favourite behaviour is only classload/singleton verified, not end-to-end, recipe-book list/ghost mapping is simplified (no container content/slot packet forwarding to Java, crafting result/grid not simulated, merchant payment slots minimal) |
| TweakerMore 3.26.4 | ~190 options | ~10 | PARTIAL: Java/Fabric host initializes it in the 6-mod smoke; world-render-post (`WorldRendererMixin`), `GameRendererMixin` render, `fovOverride`, `multiplayerForcedEnabled`, pickEntity, keepMessageHistory (`Gui.onDisconnected`/`ChatComponent.clearMessages`/`ChatHudMixin`), tooltip/hover hooks, and the 2026-12-25 input/movement/debug hooks apply (MixinAudit 2026-12-25: 110 APPLIED / 6 NA / 95 NL + 92 TARGET CLASS NOT IN FACADE); the 6 remaining NOT APPLIED are `LightTexture.updateLightTexture` getEffectBlendFactor, `ChunkBorderDebugRenderer.render` 2 constants/getMaxY and two conditional-mixin restrictions (`schematicProPlace` useItemOn HEAD, `ofUnlockF3FpsLimit` render TAIL conflict/require OptiFabric); many handlers are NOT LOADED (unopened features), feature behaviour is partly unverified and `ChatComponent` is hook/list-only; Phase 3 (2026-12-25) closes 4 more rows (`LightTexture.updateLightTexture` getEffectBlendFactor, `ChunkBorderRenderer.render` 2 constants/getMaxY): MixinAudit 114 APPLIED / 2 NA / 95 NL + 92 TNF, leaving only the two conditional-mixin restrictions (`schematicProPlace` useItemOn HEAD, `ofUnlockF3FpsLimit` render TAIL; require OptiFabric/conflict); `ProjectileUtil.getEntityHitResult` gives real entity pick; audit total 434 APPLIED / 2 NA / 0 FAILED. Phase 4 (2026-12-25): +12 APPLIED rows (`EntitySelectorAccessor`: 9 fields + 2 invokers on `EntitySelector`; `BasicInventoryAccessor`: `SimpleContainer.items`) -> MixinAudit **126 APPLIED / 2 NA / 83 NL + 92 TARGET CLASS NOT IN FACADE**, still leaving only the two conditional-mixin restrictions (`schematicProPlace` useItemOn HEAD, `ofUnlockF3FpsLimit` `DebugScreenOverlay.render` TAIL; need OptiFabric/conflict); audit total 451 APPLIED / 2 NA / 220 NL / 92 TNF / 0 FAILED; 220 NOT LOADED rows remain after Phase 4 (43 + 177 class-never-loaded, unopened features); Phase 5 attempt 10 (2026-12-27): MixinAudit **167 APPLIED / 10 NA / 34 NL + 92 TARGET CLASS NOT IN FACADE** (10 NA = 8 `0 injection points matched` + 2 `no handler merged`; latest audit total **539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED**, 765 rows, 301 exported classes; 34 TweakerMore NL remain); `advanced components probe: ok=true ... serializer=true score=true selector=true nbt=true nbtPath=true ... beStyle=true serDetail=-` (click/hover/font/score/selector/NBT, `Component.Serializer` via `RegistryOps`), styled HUD op 10, `entity subclasses probe: ok=true ...`, `block model variants probe`/`biome modifiers probe`, `ChatComponent` stored history + minimal `ChatScreen`, Tweakeroo/ItemScroller reflection probes |
| Continuity 3.0.1 | 3 toggles + CTM/emissive/layer rules | all on | DONE except block layers (verify) |
| Iris 1.8.11 | shader packs (Complementary Reimagined; user has shaders OFF) | pack picked, off | PARTIAL |
| Sodium 0.6.13 | perf + 3 visible options | FAST leaves/weather | DONE (equivalents) |
| Distant Horizons 3.0.0-b | LOD renderer + server sync | on, 256 chunks | PARTIAL (own LOD, `horizon:lod`) |
| ModMenu 14.0.0-rc.2 | in-game mod list | classic style | PARTIAL (launcher Mods page) |
| tl_skin_cape 1.36 | skins/capes for offline accounts | yes | PARTIAL |
| Carpet / TIS / Servux / ShulkerFix / Lithium (client parts) | see 9 | | mostly server side, done |

## 1. Litematica (U = user's config/hotkeys)

All needs C unless marked S. Litematica is loaded as the 0.22.1 Fabric mod through the Java/Fabric host: it initializes and loads configs, and the facade now answers `Level.getBlockState`/`getFluidState`/`getHeight` for the local 5×5 chunk region around the player (80×80, at least 32 blocks each way since 2026-12-25; real block ids, properties, fluids and heightmaps), so ray trace/block-info queries there see real states, and `Level.getEntities*`/`getEntitiesOfClass`/`players()` from the 64-block entity snapshot, so nearby entity queries see players, mobs and other entities. `Level.getBlockEntity(BlockPos)` answers the local region's block entities (signs with front/back text, banners with patterns, containers with item stacks, spawners, command blocks, beehives, lecterns). The schematic-world data facade is now done (hand-written `LevelHeightAccessor`/`ChunkAccess`/`LevelChunk`/`ChunkSource`, lighting/`LevelLightEngine` with `EMPTY`, `DimensionSpecialEffects`, `EntityBlock`, generic `Level` defaults with `ClientLevel`/`ClientChunkCache` snapshot overrides and `Registries.DIMENSION_TYPE`/biome fallbacks), so Litematica's schematic world owns chunk data: a standalone Java test with real `WorldSchematic`/`ChunkManagerSchematic`/`ChunkSchematic`/`FakeLightingProvider`/`DataLayer` passed (block set/get, sections, block entities, height/fluid/biome, biome fallbacks, light engines); facade `ChunkStatus.FULL` is a null stub field so `LevelChunk.getPersistedStatus()` returns null. Schematic loading is still unwired; the host supports world-space indexed/textured mesh draws (`WORLD_MESH_UV`), world text (`WORLD_TEXT`) and styled world text (`WORLD_TEXT_STYLED` op 4, 2026-12-25), and Java-only per-face block models (`HorizonSprites`/`HorizonBlockModel`: per-face sprite selection/orientation, face-aware `tintIndex`, cull vs unculled quad groups with vanilla `QuadCollection` semantics, real `LiquidBlockRenderer` top/bottom/side quads and minimal-box `SpecialBlockModelRenderer`; geometry is still VoxelShape AABBs, colours static path-based, no JSON model loading/blockstate rotation beyond placement/Rust baked-model feed, culls conservative), and client chunks are snapshot-backed (`ClientSnapshotChunk`), but Litematica's ghost-block rendering has not been verified end to end, so the features below are not fully functional in Horizon yet and this table remains the behavioural reference. MixinAudit 2026-12-25: APPLIED 35 / 0 NA / 14 NL (`MixinHandledScreen` `ACS.render` and `BlockItem.getPlacementState` apply); Phase-5 attempt 10 (2026-12-27): Litematica **44 APPLIED / 0 NA / 5 NL** (latest audit total 539/20/114/92/0, 765 rows, 301 exported classes; print-only `ghost render probe` still `ok=false stage=create-schematic error=no-schematic-class`, not asserted); mod-jar asset extraction into Horizon's shared atlas is implemented 2026-12-24 (as verified then): the render-side `HudAtlas::pack` mod-namespace walk and `ui::sprite_atlas_keys` mapping are verified by `horizon-client-render` tests (hud 57, ui 155 passed / 2 ignored) and `game::java_assets::tests::` are verified (3 passed, 0 failed); the 2026-12-25 hud/ui test re-run is blocked by the pre-existing unrelated `options_fixes.rs:372` lifetime error. The native file format (task 22, server side only) exists.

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

Via the Java/Fabric host MiniHUD initializes and its default HUD lines render (time, coordinates, facing, background); local block/fluid/height/light/biome queries (looking-at block, block info, light level, biome, spawnable/height columns), nearby-entity queries and local block-entity lookups (sign/container contents) answer from the local 5×5-chunk world snapshot (80×80 since 2026-12-25, snapshot v5), 64-block entity snapshot and block-entity snapshot. Snapshot-backed `ClientSnapshotChunk`s in `ClientChunkCache` fixed the light-level overlay (`overlayLightLevel`) NPE, block entities now synthesize NBT, and world text renders as camera-facing billboards. The 2026-12-24 Java slice adds the tab-list/time/spawn/system-chat facade hooks and `InventoryScreen`/`CreativeModeInventoryScreen` `renderBg` targets; Rust forwarding of tab-list/time/spawn/system-chat packets to the host is implemented and verified 2026-12-24. The 2026-12-25 slice adds the `handleLogin` `setLevel` call site, `handleTagQueryPacket`/`getDebugQueryHandler`, `handleContainerSetSlot`/`Content` handlers, entity/target rendering hooks, HUD textured draws (GUI smoke 217 draw ops) and `Bridge.joinWorld` Servux channel seeding: both 2026-12-25 smokes show MiniHUD emitting real Servux custom payloads (`servux:structures [4,0]`, `servux:debug_service [5,10,0]`, `minecraft:register`) in the outbox while the server side (Servux responses/`servux:hud_metadata`, Carpet TPS/mobcap parsing) remains unverified end-to-end (server mods owned separately). MixinAudit 2026-12-25: 39 APPLIED / 5 NA / 24 NL; Phase-5 attempt 10 (2026-12-27): MiniHUD **49 APPLIED / 0 NA / 19 NL** (latest audit total 539/20/114/92/0, 765 rows, 301 exported classes; the four MiniHUD/Servux/Carpet probes pass in attempt 10's normal/GUI/mixin-export smokes with `hudVersion=servux-fabric-1.21.5-0.6.1` and carpet footer `tps=17.5 mspt=60.0 mobcapValid=true mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`). Mod-jar texture extraction into Horizon's shared atlas is implemented and verified 2026-12-24 (render-side `HudAtlas::pack` mod-namespace walk and `ui::sprite_atlas_keys` verified by `horizon-client-render` tests: 57 `hud::tests::`, 155 `ui::tests::` passed / 2 ignored; `game::java_assets::tests::` 3 passed; the 2026-12-25 hud/ui re-run is blocked by the pre-existing unrelated `options_fixes.rs:372` lifetime error); server/Servux/Carpet data and TPS/mobcap parsing remain unverified placeholders (see [java-mod-host.md](java-mod-host.md#current-limitations)).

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

Initializes and ticks in the 6-mod Java/Fabric host smoke, and its client game-loop/input/FOV/render/pick/GUI hook mixins now apply (`runTick` RETURN, `startAttack`/`startUseItem`/`handleKeybinds`, `GameRenderer.getFov`/`renderLevel`/`pick`/`bobView`/`renderItemInHand`, `ItemInHandRenderer`, `Camera.getFluidInCamera`, `MixinWorldRenderer`, `LevelRenderer.setupRender` camera sections/`ViewArea.repositionCamera`, `collectVisibleEntities` + `Camera.getEntity` ordinal, `Minecraft.pickBlock`/`doWorldLoad` `setUsesAuthentication`, `MultiPlayerGameMode` useItem/startDestroyBlock/destroyBlock/startPrediction/performUseItemOn/lambdas, `LocalPlayer` getAttackStrengthScale/aiStep/portal/sprint/input, `LivingEntity` aiStep/tickEffects/travelInAir, `Entity` moveOrInterpolateTo/jump factors, `EntityRenderDispatcher`/`BlockEntityRenderDispatcher` render, `DebugScreenOverlay` render/renderLines/tpsChart, `KeyboardHandler` copyRecreateCommand/handleDebugKeys, `Gui` `renderCrosshair`/`renderTabList`/`displayScoreboardSidebar`/`renderChat`, `ChatComponent`, `CreativeModeInventoryScreen` `renderBg`/`scrollTo`, `LivingEntity.hasEffect`/`LevelRenderer.doesMobEffectBlockSky`, `GuiGraphics.renderTooltipInternal`/`renderItemDecorations` durability/cooldown bars, `Block.destroy`, `BlockItem.getPlacementState`, `TradeOffer.increaseUses`; MixinAudit 2026-12-25: 115 APPLIED / 0 NA / 45 NL, zero regressions; Phase-5 attempt 10 (2026-12-27): **135 APPLIED / 4 NA / 21 NL** (4 NA `0 injection points matched`; latest audit total 539/20/114/92/0, 765 rows, 301 exported classes; `tweakeroo behavioral probe: ok=true` exercises freecam/fly presets/chat timestamp/placement protocol V2, `tweakeroo features probe: ok=true`); feature-level host wiring/verification is still partly pending (remaining gaps: 21 NOT LOADED handlers from unopened features, ghost rendering end-to-end not verified, `ChatComponent` hook/list-only, minimal `CreativeModeInventoryScreen`, uncalled `renderHitOutline`/`addParticleInternal` stubs; the two TweakerMore conditional-mixin restrictions `schematicProPlace` useItemOn HEAD and `ofUnlockF3FpsLimit` render TAIL remain NA). Horizon status below is native.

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

Initializes and ticks in the 6-mod Java/Fabric host smoke, and **all 40 ItemScroller mixins now apply** (MixinAudit 2026-12-25: 40 APPLIED / 0 NA / 0 NL): the 2026-12-24 slice added `AbstractContainerScreen.render`/`getTooltipFromContainerItem`, `GuiGraphics` tooltip rendering/`renderItem` pose push/pop/`renderItemDecorations` count, `ChatComponent` + `Gui.chat`, `InventoryScreen`/`CreativeModeInventoryScreen` `renderBg`, `MixinCreativeInventoryScreen` `scrollTo`; the 2026-12-25 slice closed the remaining hooks — `handleLogin`/`handleContainerSetSlot`/`Content`/`PlaceRecipe`/`handleMerchantOffers` packet handlers with `ensureRunningOnSameThread`, `MerchantScreen` renderScroller/tradeOfferButtons/TradeOfferButton getX, `MerchantMenu` getOffers/setOffers, `ClientRecipeBook` known/add, `Ingredient` values, `CraftingMenu` slotsChanged/slotChangedCraftingGrid, `EffectsInInventory` renderEffects, `RecipeBookComponent`, `CraftingScreen`/`MerchantScreen`/`AbstractRecipeBookScreen`, durability/cooldown bars and source-region sprite cropping in `GuiGraphics` (merchant screen 103 draw ops, crafting 111 in the smoke). Feature-level behaviour beyond UI/hooks (auto-craft, villager favourites, mass craft, sort) is verified via the Phase-5 attempt 10 `item scroller behavioral probe: ok=true` (clicks/sort/craft/villager/favorite/trade) and `item scroller features probe: ok=true`, though end-to-end in-game behaviour remains unverified; Phase-3 Rust remote-menu/recipe-book/merchant-offer forwarding is wired. Phase-5 attempt 10 (2026-12-27): MixinAudit **40 APPLIED / 0 NA / 0 NL** (latest audit total 539/20/114/92/0, 765 rows, 301 exported classes). Horizon status below is native.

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

Horizon: all MISSING natively; the mod initializes and ticks in the 6-mod Java/Fabric host smoke, and its world-render-post (`WorldRendererMixin` `popMatrix` local), `GameRendererMixin` render HEAD/TAIL, `fovOverride` (`GameRenderer.getFov` `Minecraft.options`), `multiplayerForcedEnabled` (`allowsMultiplayer`), `pickEntity` (WrapOperation/ModifyExpressionValue), `keepMessageHistory` (`clearClientLevel` → `Gui.onDisconnected`, `ChatComponent.clearMessages`, `ChatHudMixin`), `renderTooltipInternal` (`popPose`/`positionTooltip` + bundle tooltip), `HoverTextRenderer` max + `renderItem` `popPose` + widthProvider, `scoreboardSidebarScale`, and the 2026-12-25 input/movement/debug hooks (MultiPlayerGameMode, LocalPlayer, LivingEntity, Entity, EntityRenderDispatcher, BlockEntityRenderDispatcher, DebugScreenOverlay) mixins now apply (MixinAudit 2026-12-25: 110 APPLIED / 6 NA / 95 NL + 92 TARGET CLASS NOT IN FACADE; Phase-5 attempt 10 (2026-12-27): **167 APPLIED / 10 NA / 34 NL + 92 TARGET CLASS NOT IN FACADE**, latest audit total 539/20/114/92/0, 765 rows, 301 exported classes; 10 NA = 8 `0 injection points matched` + 2 `no handler merged`, the latter the two conditional-mixin restrictions `schematicProPlace` useItemOn HEAD and `ofUnlockF3FpsLimit` render TAIL requiring OptiFabric); feature-level host wiring/verification is still pending (`ChatComponent` is hook/list-only for now; 34 TweakerMore NOT LOADED handlers belong to unopened features). Several are protocol-level (Servux/Carpet) or already vanilla in Horizon (multiplayer, sign editing).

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
inventory overlay, NBT/block-state/tag utils, DataDump tables, per-world/per-server config directories. Status: provided by the standalone MaLiLib Fabric mod through the Java/Fabric host; the native Horizon runtime/UI was removed (tasks 39, 40; remaining work is Java/Fabric host integration, section 12).
User's malilib.json: action bar messages on, config switcher on.

## 9. Client parts of Carpet, TIS, Servux, ShulkerFix, Lithium

Client mods above run via the Java/Fabric host; the facade has `ClientCommonPacketListenerImpl.handleCustomPayload` (`Bridge.customPayload`/`configCustomPayload`) and configuration-phase payload support, and Rust play/config payload forwarding is implemented and verified 2026-12-24 for `net.rs` (`horizon-client-lib` `net::tests::` 24 passed, untouched 2026-12-25), `horizon-java-host` (27 tests passed 2026-12-25), the `java_host_smoke` example (rc=0) and the `horizon-client` `game/remote.rs`/`game/java_host.rs` forwarding (`game::java_host::tests::` 4 passed 2026-12-25, including `pending_config_payloads_keep_order_and_are_bounded`). 2026-12-25: both smokes observe the first real client-side MiniHUD Servux payload traffic in the outbox — `servux:structures [4,0]`, `servux:debug_service [5,10,0]`, `minecraft:register` (a six-channel Servux list; `Bridge.joinWorld` seeds it and `carpet:hello` before `handleLogin`), then repeated structures/debug payloads — so the client→server request path through the facade is verified; server-side responses/`servux:hud_metadata` data and Carpet TPS/mobcap parsing are still unverified end to end in Horizon (server mods owned separately; I8).

| Mod | Client-side parts | Status |
|---|---|---|
| Carpet 1.4.169 | `carpet.hello` handshake, tab-list header/footer loggers (display only), custom packets for scarpet shapes (not used), creative no-clip fix, fog off, piston/structure-block render fixes | server logic DONE (task 28 + `horizon-server-mods`); tab-list header/footer captured by the facade and forwarded to the host (implemented and verified 2026-12-24; `horizon-java-host` 27 tests 2026-12-25); `Bridge.joinWorld` seeds `carpet:hello` (with the Servux channels) before `handleLogin`, and both 2026-12-25 smokes route MiniHUD's real Servux custom payloads, but `carpet.hello` server responses, mod-level mob-cap parsing/TPS lines and the real Servux/Carpet data exchange remain unverified end to end |
| Carpet TIS Addition 1.69.0 | MSPT metrics to the F3 tick chart (`syncServerMsptMetricsData`), chat length limit unlock, structure block outline distance, debug NBT query without permission, shape text hack | MISSING (small); TIS MSPT sync is not loaded in the 2026-12-25 host slice |
| Servux 0.6.1 | server only (`environment: server`); clients are Litematica/MiniHUD/Tweakeroo, which implement their own Servux client code inside the Java/Fabric host (old tasks 79-80 are superseded as native Rust work) | server DONE/in progress (13, 14, 29, 30); 2026-12-25 smokes observe MiniHUD sending `servux:structures`/`servux:debug_service` requests and `minecraft:register` through the facade outbox; server-side responses/`servux:hud_metadata` data exchange remains unverified end to end |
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

## 11. Task plan for ChatGPT (native crates, spec + tests generated from the Java; superseded by the Java/Fabric host except task 82)

Each task: one crate, no deps, `src/lib.rs` up to about 45 KB with tests; oracle from the decompiled class named. Priority P0 = user uses it.

**Superseded status (2026-12-21):** Under the Java/Fabric host decision all six mods run as real Fabric mods, so the native Rust reimplementation tasks 41–81 and 83 are no longer the implementation path; keep them (and the batch tables) only as behavioural/spec reference. Tasks 39 and 40 are removed/superseded. Task 82 (Continuity oracle) still applies to the native Continuity work (section 6). Tasks 79–81 (Servux/Carpet client halves) are superseded as mod logic (the Java mods implement their own clients). The host-side gap they imply — routing custom payloads such as `servux:*` and `carpet.hello` into/out of the facade — was implemented in the 2026-12-24 facade/forwarding slices and verified in the client→server direction on 2026-12-25 (both smokes observe MiniHUD's `servux:structures`/`servux:debug_service`/`minecraft:register` payloads in the outbox; `Bridge.joinWorld` seeds the Servux channels and `carpet:hello`), while server-side Servux/Carpet responses (structures, `servux:hud_metadata`, TPS/mobcap data) remain unverified end to end (see [java-mod-host.md](java-mod-host.md#current-limitations) and I8 below). Remaining client-mod work is the Java/Fabric host facade/coverage work in section 12, not these crates.

### Batch 1 (39-48): foundation and Litematica core

Native MaLiLib tasks 39 and 40 are superseded (MaLiLib loads as a Fabric mod through the Java/Fabric host,
`crates/horizon-java-host`, `java-host/`); they are kept here only as a reference to its behaviour.

| Id | Title | Source classes | P |
|---|---|---|---|
| 39 | **removed/superseded:** malilib-config-format: JSON read/write of all config types, groups, hotkey entries, version, unknown-key preserve; tests on the user's real `litematica.json`, `tweakeroo.json`, `minihud.json`, `itemscroller.json` | `config/*`, `JsonUtils`, `ConfigUtils` | — |
| 40 | **removed/superseded:** malilib-keybinds: key-name table, parse/format, KeybindSettings (context, activate-on, extra keys, order, exclusive, cancel), multi-key matching, hotkey manager state machine | `hotkeys/KeybindMulti`, `KeybindSettings`, `KeybindManager` | — |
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
| I1 | ~~Mod config + hotkey framework in the client~~ — superseded: MaLiLib is a Fabric mod loaded through the Java/Fabric host (`crates/horizon-java-host`, `java-host/`) | — |
| I2 | ~~MaLiLib-style GUI: config screens, main menu M, "Mods" screen~~ — superseded: MaLiLib's config GUI is provided by the MaLiLib Fabric mod through the Java/Fabric host (verified); in-game Mods list (ModMenu) not yet wired | — |
| I3 | **Superseded as native work** — Java/Fabric host: call world-space render events (`WorldRenderer`/`DebugRenderer`/MaLiLib world-last hooks) and supply block/fluid/entity data so Litematica/MiniHUD render schematic ghosts, overlays/outlines/markers, shapes, light level numbers, structures, selection boxes; local block/fluid/light/biome, entity and block-entity data now come from the snapshots (2026-12-25: 5×5 chunks / 80×80, snapshot v5, 16 MiB buffer), `ClientChunkCache` returns snapshot-backed chunks, `LevelRenderer.renderLevel` hooks and the world-space draw path (untextured/indexed/UV meshes, world text, 2026-12-25 styled `WORLD_TEXT_STYLED` op 4, window/aspect/depth-far propagation, Java-only per-face block models with cull/unculled quad groups, real liquid quads and minimal special boxes) exist; the 2026-12-24 screen/GUI/chat/tooltip hooks and mod-jar atlas extraction (render-side `HudAtlas::pack`/`ui::sprite_atlas_keys` test-verified 2026-12-24 and `game::java_assets::tests::` 3 passed; 2026-12-25 hud/ui re-run blocked by the pre-existing unrelated `options_fixes.rs:372` lifetime error) were added; `DebugRenderer`/MaLiLib world-last hooks are still not called and ghost-block/schematic/overlay rendering has not been verified end to end (block models still VoxelShape AABB geometry, no JSON model loading/Rust baked-model feed) | host facade/world data (old 41, 42, 52, 57, 58) |
| I4 | **Superseded as native work** — Java/Fabric host: Litematica loads/manages schematics and the verifier itself; local block/fluid states are wired so verifier/ray-trace block queries see real states inside the 5×5-chunk snapshot region (80×80 since 2026-12-25), the schematic-world data facade is done (real `WorldSchematic`/`ChunkManagerSchematic`/`ChunkSchematic`/`FakeLightingProvider` test passed), client chunks are snapshot-backed, block-entity/item/entity NBT calls are synthesized (2026-12-25: `ItemStack` component map/raw tags, raw NBT backing on `BlockEntity`/`Entity`, `BlockItem.setBlockEntityData`/`updateCustomBlockEntityTag`), and the host has world-space indexed/textured draws, styled world text and Java-only per-face block models (still VoxelShape AABB geometry, no JSON model loading/Rust baked-model feed); mod-jar `assets/**` extraction (`game/java_assets.rs` → `javamods` pack) and mod-namespace `HudAtlas::pack` walking are implemented 2026-12-24 (verified then: 57 `hud::tests::`, 155 `ui::tests::` passed / 2 ignored; `game::java_assets::tests::` 3 passed); `BlockItem.getPlacementState` now applies (MixinAudit 2026-12-25: Litematica 35 APPLIED / 0 NA / 14 NL; Phase-5 attempt 10 (2026-12-27): 44 APPLIED / 0 NA / 5 NL); ghost-block rendering is still unverified end to end (2026-12-25 smokes: block render probe passes, world render still 649 bytes / 1 op MaLiLib debug lines; Phase-5 attempt 10 print-only `ghost render probe` remains `ok=false stage=create-schematic error=no-schematic-class`, not asserted) | host facade/world data (old 22, 42-46) |
| I5 | **Superseded as native work** — Java/Fabric host: MiniHUD default HUD lines already render and local block/fluid/height/light/biome/entity/block-entity queries get snapshot data (2026-12-25: 5×5 chunks / 80×80, snapshot v5); snapshot-backed client chunks fixed the light-level overlay NPE, block entities synthesize NBT, and world text renders as billboards; the 2026-12-24 slice adds tab-list/time/spawn/system-chat facade hooks with Rust forwarding implemented and verified 2026-12-24 (`net.rs` config phase 24 `net::tests::` passed, `horizon-java-host` 27 tests 2026-12-25, smoke rc=0, `game::java_host.tests` 4 passed); the 2026-12-25 slice adds HUD textured draws (GUI smoke 217 draw ops), `handleLogin` setLevel + `handleTagQueryPacket`/`getDebugQueryHandler`, and both smokes now show MiniHUD's first real Servux `CustomPayload` outbox traffic (`servux:structures`, `servux:debug_service`, `minecraft:register`; MixinAudit 39 APPLIED / 5 NA / 24 NL; Phase-5 attempt 10 (2026-12-27): MiniHUD 49 APPLIED / 0 NA / 19 NL and the four MiniHUD/Servux/Carpet probes pass in normal/GUI/mixin-export smokes), plus mod-jar atlas extraction/mod-namespace walking/`sprite_atlas_keys` candidates (verified 2026-12-24; 2026-12-25 hud/ui re-run blocked by pre-existing `options_fixes.rs:372` error); remaining: server/Servux responses (`servux:hud_metadata`) and Carpet TPS/mobcap parsing unverified end to end (client requests observed; server mods owned separately), entity-NBT sync data, Litematica HUDs, styled HUD text (still flattened; world styled text is carried via `WORLD_TEXT_STYLED`) | host facade/draw ops (old 53-56, 68) |
| I6 | **Superseded as native work** — Java/Fabric host: easy place, fast click, periodic use, restrictions, hand restock, tool swap, free camera, fly speed, snap aim, hotbar scroll are implemented by the Java mods; Tweakeroo initializes and ticks in the 6-mod smoke and its game-loop/input/FOV/render/pick/GUI hook mixins now apply (`GameRenderer.renderLevel`/`pick`/`bobView`, `ItemInHandRenderer`, `LevelRenderer.setupRender` camera sections/`collectVisibleEntities`, `Minecraft.pickBlock`/`doWorldLoad` `setUsesAuthentication`, `MultiPlayerGameMode` useItem/startDestroyBlock/destroyBlock/startPrediction/performUseItemOn/lambdas, `LocalPlayer` getAttackStrengthScale/aiStep/portal/sprint/input, `LivingEntity` aiStep/tickEffects/travelInAir, `Entity` moveOrInterpolateTo/jump factors, `EntityRenderDispatcher`/`BlockEntityRenderDispatcher` render, `DebugScreenOverlay` render/hooks, `KeyboardHandler` debug keys, `Gui` `renderCrosshair`/`renderTabList`/`displayScoreboardSidebar`/`renderChat`, `ChatComponent`, `CreativeModeInventoryScreen`, `LivingEntity.hasEffect`/`LevelRenderer.doesMobEffectBlockSky`, `Block.destroy`, `BlockItem.getPlacementState`, `TradeOffer.increaseUses`; MixinAudit 2026-12-25: Tweakeroo 115 APPLIED / 0 NA / 45 NL; Phase-5 attempt 10 (2026-12-27): 135 APPLIED / 4 NA / 21 NL); remaining: Tweakeroo feature-level host verification (ghost rendering end-to-end) and 21 NOT LOADED handlers from unopened features, `ChatComponent` hook/list-only, minimal `CreativeModeInventoryScreen`, uncalled `renderHitOutline`/`addParticleInternal` stubs | host input hooks/facade (old 47, 48, 63-67) |
| I7 | **Superseded as native work** — Java/Fabric host: ItemScroller screen hooks come from the Java mod; ItemScroller initializes and ticks in the 6-mod smoke and **all 40 ItemScroller mixins now apply** (MixinAudit 2026-12-25: 40 APPLIED / 0 NA / 0 NL): 2026-12-24 `AbstractContainerScreen.render`/`getTooltipFromContainerItem`, `GuiGraphics` tooltip rendering/`renderItem` pose/`renderItemDecorations` count, `ChatComponent` + `Gui.chat`, `InventoryScreen`/`CreativeModeInventoryScreen` `renderBg`, `MixinCreativeInventoryScreen` `scrollTo`; 2026-12-25 `handleLogin`/container/`handleMerchantOffers` handlers, `MerchantScreen` renderScroller/tradeOfferButtons/TradeOfferButton getX, `MerchantMenu` getOffers/setOffers, `ClientRecipeBook` known/add, `Ingredient` values, `CraftingMenu` slotsChanged/slotChangedCraftingGrid, `EffectsInInventory` renderEffects, `RecipeBookComponent`, `CraftingScreen`/`MerchantScreen`/`AbstractRecipeBookScreen`, durability/cooldown bars + source-region sprite crop in `GuiGraphics`; remaining: ItemScroller feature-level host verification (auto-craft, villager favourites, mass craft beyond UI/hooks) and end-to-end in-game behaviour; Phase-5 attempt 10 (2026-12-27): `item scroller behavioral probe: ok=true`, `item scroller features probe: ok=true`, MixinAudit 40 APPLIED / 0 NA / 0 NL; Phase-3 Rust remote-menu/recipe-book/merchant-offer forwarding is wired | host menu/screen hooks (old 69-74) |
| I8 | **Superseded as native work** — Java/Fabric host: custom payload routing is implemented — server play payloads go to `ClientCommonPacketListenerImpl.handleCustomPayload` (`Bridge.customPayload`), configuration-phase payloads use `ClientConfigurationPacketListenerImpl`/`Bridge.configCustomPayload`, and custom payloads go out through `Outbox` (`Outbox.configuring` → plain `FriendlyByteBuf` Fabric `CONFIGURATION_C2S` vs `RegistryFriendlyByteBuf` `PLAY_C2S`; Java verified); Rust configuration-phase events, `Session::send_custom_payload`/`Remote::send_custom_payload` and `Host` config JNI methods are implemented 2026-12-24: `horizon-java-host` 27 tests (2026-12-25), `horizon-client-lib` `net::tests::` 24 tests, the `java_host_smoke` example (rc=0) and the `horizon-client` `game::java_host::tests::` 4 tests pass; 2026-12-25 smokes show the first real client-side MiniHUD Servux `CustomPayload` outbox traffic (`servux:structures`, `servux:debug_service`, `minecraft:register`; `Bridge.joinWorld` seeds the Servux channels + `carpet:hello` before `handleLogin`), while mod-level server responses (`servux:hud_metadata`, Servux structures data) and Carpet client exchanges/TPS/mobcap parsing remain unverified end to end, and TIS MSPT sync is not loaded | host custom-payload routing (old 61, 62, 79, 80) |
| I9 | **Superseded as native work** — Java/Fabric host: Tweakeroo initializes and ticks in the 6-mod smoke and its client game-loop/input/FOV/render/pick/GUI hook mixins apply (MixinAudit 2026-12-25: 115 APPLIED / 0 NA / 45 NL; Phase-5 attempt 10 (2026-12-27): 135 APPLIED / 4 NA / 21 NL); its disable/visual toggles need feature-level host wiring and remaining facade coverage (see I6; `ChatComponent` hook/list-only, minimal `CreativeModeInventoryScreen`, uncalled `renderHitOutline`/`addParticleInternal`) or mapping to Horizon graphics options (rain already has a weather option) | host integration |
| I10 | Verify Complementary Reimagined on the Iris loader; Continuity block layers; offline skins/capes for TL accounts | n/a |

Order by usage after the Java/Fabric host decision: I1/I2 are superseded; open work is host-side — facade world data and world-space render events (I3, I4), HUD/draw-op and snapshot coverage (I5), custom payload exchange verification (I8), then Tweakeroo/ItemScroller/TweakerMore feature-level host verification and facade coverage (I6, I7, I9; all three initialize and tick in the 6-mod smoke; Tweakeroo/TweakerMore game-loop/FOV/render/pick/GUI hooks and all 40 ItemScroller mixins apply; latest verified MixinAudit is Phase-5 attempt 10 (2026-12-27): Tweakeroo 135/4/21, TweakerMore 167/10/34 (+92 TNF), ItemScroller 40/0/0, total **539 APPLIED / 20 NA / 114 NL / 92 TNF / 0 FAILED** on 765 rows and 301 exported classes, and the miss report is EMPTY; Phase-5 attempt 10 PASS also verified the facade build, normal/GUI/mixin-export smokes and all 49 probes `ok=true`; world-space indexed/textured/world-text/styled-text draws, window/aspect/depth-far propagation, Java-only per-face block models, 5×5 snapshot v5/v8, HUD textured draws, merchant/crafting screens, snapshot-backed client chunks, screen/chat/tooltip hooks and the Java config-phase/tab-list facade exist, while the matching Rust config-phase/tab-list/mod-jar-asset slices are verified, including the `horizon-client` `game::java_host`/`game::java_assets` tests; ghost-block rendering end-to-end (print-only `ghost render probe` still `ok=false stage=create-schematic error=no-schematic-class`), block-model fidelity, component/NBT streaming and single-player/LAN in-game verification remain open); I10 is independent.


### Integration progress (2026-11-16, updated 2026-12-25)
- 2026-12-25 (Java/Fabric host continuation slice; verified on Linux in scratch `/tmp/opencode/jh-game-2qkVki` — scratch dirs are temporary and not committed, no Mojang files committed; same six real mod jars): Java facade build rc=0 (~10–22 s; 6 pre-existing facadegen WARNs `Util$OS`, `ChunkPos.<clinit>` folded 12, `LevelChunk$EntityCreationType`, `Minecraft$GameLoadCookie` super Object != Record, `LayerLightSectionStorage$SectionType`, `Holder$Kind`; clinit hazards 47 unchanged; closure rounds 5, classes copied=540 stubbed=1305 hw merged=304 hw new=73, jar entries 1921). Rust: `cargo test --profile fast -p horizon-java-host --lib` **27 passed, 0 failed, 0 ignored**; `cargo test --profile fast -p horizon-client --lib game::java_host::tests::` **4 passed, 0 failed, 0 ignored** (1159 filtered; compiled after world snapshot v5); `cargo build --profile fast -p horizon-java-host --example java_host_smoke` rc=0; `rustfmt --edition 2024 --check` clean on owned files (`lib.rs`, `wire.rs`, `java_host_smoke.rs`, `game/java_host.rs`, `names.rs`, `hud.rs`, `ui.rs`, `cooldowns.rs`); `horizon-client-render` hud/ui tests were attempted earlier and are **blocked by a pre-existing unrelated lifetime error in `crates/horizon-client-render/src/options_fixes.rs:372`** (`fn get(raw: &Raw, key: &str) -> Option<&str>`), outside the category files, so no new hud/ui test counts this round; `horizon-client-lib net::tests::` 24 passed in the earlier slice (untouched). Smokes normal and `HORIZON_SMOKE_OPEN_GUI=1`: both rc=0, 6 real mods / 15 incl. deps, facade ready 2.2–3.3 s (one cold 13.3 s), normal 0 HUD draw ops, GUI **217 draw ops** (68 textured-mesh, 44 sprite, 32 mesh, 69 text, 4 fill), world render unchanged **649 bytes / 1 op** (MaLiLib `debug_lines`, `Lines`, line_width 2, 24 vertices), miss report **EMPTY** in both, no hook exceptions/stack traces, only pre-existing missing-config warnings; outbox has real custom payloads plus 4 `ContainerClick` ops — `CustomPayload servux:structures [4,0]`, `servux:debug_service [5,10,0]`, `minecraft:register` (six-channel Servux list) then repeated structures/debug payloads, the first real client-side MiniHUD Servux payload traffic observed; final probes identical in normal/GUI: `render view probe: fov=70.00 far=768.00 w=1708 h=960 aspect=1.7792`; `draw ops probe: ok=true spriteOk=true styledOk=true op9=9 op4=4 spriteLen=46 text=Hi flags=7 style=33 rgb=FF5555 bg=80000000`; `durability/cooldown probe: dmg=50 max=250 damageable=true damaged=true bar=true width=10 colorOk=true onCd=true pct=0.500`; `components/nbt probe: ok=true dmg=7 name=true style=true custom=true unknown=true beId=true raw=true beName=true beMeta=true`; `block render probe: ok=true stone=6 stoneDirs=true logUp=minecraft:block/oak_log logWest=minecraft:block/oak_log_top batchVerts=24 liquidVerts=16 specialVerts=24`; `recipe/villager probe: ok=true recipe=true ingredient=true crafting=true slots=46 merchant=true offers=2`; `Bridge.openScreen` kinds: merchant=103 draw ops, crafting=111; GUI `A+C` consumed=false / `C` consumed=true; scroll consumed=false, 4 `ContainerClick` ops. MixinAudit final (765 rows, GUI export, 0 FAILED, 0 regressions): Tweakeroo 115 APPLIED / 0 NA / 45 NL; TweakerMore 110 / 6 NA / 95 NL + 92 TARGET CLASS NOT IN FACADE; ItemScroller 40 / 0 / 0; Litematica 35 / 0 / 14; MiniHUD 39 / 5 / 24; MaLiLib 48 / 2 / 8; fabric-networking-api-v1 26 / 2 / 20; fabric-command-api-v2 4 / 0 / 4; fabric-resource-loader-v0 2 / 2 / 27; TOTAL 419 APPLIED / 17 NA / 237 NL / 92 TNF / 0 FAILED = +77 APPLIED / −77 NOT* on comparable rows since 2026-12-24 (NOT* counts NOT APPLIED + NOT LOADED + FAILED; 27 fabric-resource-loader server rows never loaded + 92 TweakerMore cross-mod TNF = 119 non-comparable rows; baseline 342/304 on 646 rows). Remaining NOT APPLIED 17: fabric-networking 2, fabric-resource-loader 2, MaLiLib 2, MiniHUD 5, TweakerMore 6 (two are conditional-mixin restrictions: `schematicProPlace` useItemOn HEAD, `ofUnlockF3FpsLimit` render TAIL conflict/require OptiFabric). Feature notes: window/aspect/depth-far (`Host::render_world` window/depth_far + `Bridge.renderWorld` window sizes + `GameRenderer.horizon$setDepthFar` + reversed zero-to-one perspective); HUD textured draws (`Bridge.hudRenderActive`, `MultiBufferSource`, `RecVertexConsumer.emitHud`, `RecPass.recordHud`, `DrawList.MESH_UV` op 8 / `SPRITE_REGION` op 9, `hud::quad_colors`, `ui::blit_sprite_region`, `DrawOp::TexturedMesh`/`SpriteRegion`, `DrawOp::Item` model-only); durability/cooldown (snapshot `Stack` stride 24 + cooldown tail, header re-layout `CARRIED=120, HIT=144, ENTITIES=164, HIT_AT=168, SLOTS=192`, `snapshot_len(41)=1188+cooldowns`, `ItemStack` damage/bar API, `ItemCooldowns`, `horizon-items::cooldowns::snapshot`); source-region sprite crop; world styled text (`WORLD_TEXT_STYLED` op 4, `FormattedCharSequence` runs, exact bg, Rust `Text` spans + `name_tag_quads_bg`); Java-only block models (`HorizonBlockModel` per-face sprite/tint/cull groups, `LiquidBlockRenderer` quads, minimal-box `SpecialBlockModelRenderer`, `BlockRenderDispatcher.renderBatched`/`renderSingleBlock`, `ModelBlockRenderer`, `BlockState.getFaceOcclusionShape`/`renderShape`, `Block.shouldRenderFace`, `BlockColors` constants); components/NBT (`DataComponentType`/`DataComponentGetter`/`DataComponentHolder`/`DataComponentPatch`/`TypedDataComponent`/`DataComponents`/`ItemLore`, rewritten `DataComponentMap`, `ItemStack` component map/raw tags/damage/bar, `CustomData` codecs, `BlockItem.setBlockEntityData`/`updateCustomBlockEntityTag`/`updateBlockEntityComponents`, `FacadeRegistry` codecs, `HorizonNbt` components, raw NBT backing, loot parsing, `SelectorPattern`); world snapshot v5 (5×5 chunks = 80×80, >=32 blocks each way, u32 chunk mask at offset 84, 16 MiB `Bridge.WORLD`/wire, `WORLD_REGION_CHUNKS=5`, `HorizonWorld` VERSION 5); network/world-load/UI (rewritten `ClientPacketListener` with `handleLogin`/`handleRespawn`/container/merchant/tag-query handlers, `ClientboundLoginPacket implements Packet`, replaying packet classes, `AbstractContainerMenu`/`InventoryMenu`/`CraftingMenu`, `MerchantMenu`/`Offers`/`MerchantResultSlot`, `ClientRecipeBook`/`RecipeBookComponent`/`CraftingRecipeBookComponent`/`GhostSlots`/`RecipeDisplay*`/`SlotDisplay`/`Ingredient`/`HolderSet`/`ContextMap`/`RecipeBookCategory`, `MerchantScreen`/`CraftingScreen`/`EffectsInInventory`/`AbstractRecipeBookScreen`, `Bridge.openScreen` kinds 1/2/3, `Bridge.joinWorld` Servux channel seeding); Tweakeroo/TweakerMore hooks (`MultiPlayerGameMode` destroyBlock/startPrediction/performUseItemOn/lambdas, `LocalPlayer` input/aiStep/portal/sprint, `Player` abilities/food/fall-flying, `Entity` moveOrInterpolateTo/jump factors, `LivingEntity` aiStep/tickEffects/travelInAir, `KeyboardHandler` copyRecreateCommand/handleDebugKeys, `DebugScreenOverlay` render/renderLines/tpsChart, `EntityRenderDispatcher`/`BlockEntityRenderDispatcher` render, `ClientLevel` getMarkerParticleTarget/setTimeFromServer, `Minecraft` doWorldLoad + `GameProfileCache.setUsesAuthentication`, `HopperBlockEntity` inventoryFull/isFullContainer/canMergeItems, `ItemStack`/`Item` tooltip/use methods, `Block.destroy`, `TradeOffer.increaseUses`). Remaining (not fixed): 17 NOT APPLIED mixins (two conditional-mixin restrictions need OptiFabric); many TweakerMore/Tweakeroo NOT LOADED handlers (unopened features); feature-level behaviour (freecam, fly presets, placement restriction, ghost rendering end-to-end, chat history/styled HUD) unverified; block models Java-only (no JSON loading/Rust baked-model feed, VoxelShape AABB geometry, static path colours, minimal special boxes, `ModelBlockRenderer` instance-vs-static assumption, no per-face UV rotation beyond placement, conservative culls); components/NBT partial (score/selector/NBT component contents incomplete, `Component.Serializer` JSON/RegistryOps missing, `DataComponentType.STREAM_CODEC`/`DataComponentPatch` stream codecs no-op, `DataComponentMap` CODEC NbtOps-focused, `ItemStack.MAP_CODEC` id/count only, snapshot block-entity items only id/count/components hash, arbitrary NBT only mod-local, snapshot names plain text); snapshot entities minimal, block-entity snapshot unchanged, 5×5 near 16 MiB worst case (logged overflow keeps previous snapshot); system-chat/tab-list plain text, translatable seed/spawn/gamerule not carried; server Servux responses/`servux:hud_metadata` and Carpet TPS/mobcap parsing unverified end-to-end (client requests observed; server mods owned separately); TIS MSPT not loaded; Horizon maps only the inventory screen to the facade (merchant/crafting via `Host::open_screen`/`Bridge.openScreen`; Rust remote-menu mapping not wired); server recipe-book entries/merchant offers/select-trade packets not forwarded (`ClientRecipeBook` empty in game; outbox `ServerboundSelectTradePacket` unsupported); `CreativeModeInventoryScreen` tabs/search minimal; ItemScroller auto-craft/villager favourites beyond UI/hooks unverified; `RecipeDisplayEntry` supports ItemStack/Item/Composite `SlotDisplay` only.
- 2026-12-24 (screen/tooltip/chat/hook slice, Java configuration-phase/tab-list facade, Rust config-phase/asset slices; Java verified on Linux in scratch dirs — disk stayed at 2.7 GB free — Rust verified 2026-12-24 (all slices, including `horizon-client` `game::java_host`/`game::java_assets` tests): run 2026-12-24, fast profile, `CARGO_INCREMENTAL=0`, no repo-local target, battery ~46-48% charging, disk free min ~1.2 GiB — `cargo test --profile fast -p horizon-java-host --lib` exit 0, **23 passed, 0 failed, 0 ignored**; `horizon-client-render` new hud `other_namespaces_texture_folders_pack_under_their_namespace` exit 0 (1 passed) and new ui `sprite_atlas_keys_tries_the_raw_sprite_before_the_gui_fallback` exit 0 (1 passed), full `ui::tests::` exit 0, **155 passed, 0 failed, 2 ignored** (ignored need `HORIZON_TEST_RESOURCES` lang data), `hud::tests::` filter exit 0, **57 passed, 0 failed**; `cargo test --profile fast -p horizon-client-lib --lib net::tests::` exit 0, **24 passed, 0 failed, 0 ignored** (including `configuration_forwards_custom_payloads_and_starts_with_configuring` and `session_custom_payload_follows_the_connection_phase`, plus 4 lod_net tests); `java_host_smoke` example build exit 0 and run exit 0 (~4 s: 6 real mods loaded / 15 incl. deps, facade ready 2339 ms, booted 2.372 s, 0 HUD draw ops, world render 649 bytes / 1 op MaLiLib `debug_lines` `Lines` 24 vertices, miss report empty, all world/entity/block-entity/light-byte probes pass, scroll consumed=false with 4 `ContainerClick` outbox ops, heap 52.0 MB / non-heap 62.8 MB / 7798 classes, only pre-existing non-fatal Tweakeroo/ItemScroller first-run missing config warnings); `rustfmt --edition 2024 --check` exit 0 / 0 diff lines on `horizon-java-host/src/lib.rs`/`wire.rs`, `game/java_host.rs`/`java_assets.rs`/`packs.rs`/`remote.rs`, `net.rs`, `horizon-client-render/src/hud.rs`/`ui.rs` (`game.rs` zero rustfmt diffs; plain rustfmt follows child modules and reports pre-existing unrelated sibling drift, untouched); **game-side tests verified later the same day (after the sibling `game/persist.rs` errors E0603/E0689 were fixed by its owner; no edits/fixes needed in our files, first run, fast profile, `CARGO_INCREMENTAL=0`, battery 40% >= 20, disk 8.3G free):** `cargo test --profile fast -p horizon-client --lib game::java_host::tests::pending_config_payloads_keep_order_and_are_bounded` exit 0, **1 passed; 0 failed; 0 ignored**; `cargo test --profile fast -p horizon-client --lib game::java_assets::tests::` exit 0, **3 passed; 0 failed** (`no_javamods_folder_gives_no_pack`, `a_broken_jar_leaves_no_stamp`, `assets_are_extracted_and_reused_until_a_jar_changes`); `cargo test --profile fast -p horizon-client --lib game::java_host::tests::` exit 0, **4 passed; 0 failed** (`pending_config_payloads_keep_order_and_are_bounded`, `world_snapshot_has_blocks_properties_fluids_heightmaps_and_entities`, `world_snapshot_carries_block_entities_and_signature_tracks_edits`, `pending_custom_payloads_drain_in_order_and_are_bounded`); `horizon-client` lib tests now compile and pass (only pre-existing warnings unrelated to the category); remote ordering fix: `java_host_end_configuration()` before `r.config_phase = false` in `Event::Joined`/`Event::Reconfigured` so outbox payloads drained in end_configuration pass the `CustomPayload` gate; package layout: `net.rs`/`save.rs` in `horizon-client-lib`, `game/*` in `horizon-client`; MixinAudit NOT* = NOT APPLIED + NOT LOADED + FAILED, earlier 2026-12-23 NOT APPLIED counted NOT APPLIED only; note: smoke counts are unchanged from the Java slice (normal rc=0, 6 mods, world render 649 bytes / 1 op, empty miss report; GUI rc=0, 149 draw ops) and the earlier MixinAudit remains (765 rows, 30 rows moved NOT APPLIED/NOT LOADED → APPLIED ×1, zero regressions; the Rust slices change no facade Java code)):
  - **Java verified — screen / tooltip / chat / hooks**: `Bridge.renderHud` now calls `mc.screen.renderWithTooltip(GuiGraphics,int,int,float)`; `Screen.renderWithTooltip` (delegates to `render`); hand-written `AbstractContainerScreen.render` (calls `super.render`) and `renderTooltip` via new `getTooltipFromContainerItem(ItemStack)` (non-null list); `InventoryScreen.render` calls `renderBg` (with `InventoryScreen.renderEntityInInventoryFollowsMouse` call site); new hand-written `CreativeModeInventoryScreen` (`renderBg` call site, `refreshSearchResults` → `ItemPickerMenu.scrollTo`; minimal, no creative tab/search contents). New hand-written `ChatComponent` with vanilla field names (`allMessages`/`trimmedMessages` initialised non-null, `clearMessages`, `addMessage*`, `addMessageToDisplayQueue`/`addMessageToQueue` with constant `100` and bounded list ops, `render` with `fill` call site, `getScale`, static `getHeight` with `160.0` constant) and minimal `PlayerTabOverlay`; `Gui` constructor creates `chat` and `tabList` (so `Gui.chat` is no longer null), added `vignetteBrightness` and hook methods `renderVignette`, `renderCrosshair` (`debugOverlay.showDebugScreen` call site), `renderEffects`, `renderScoreboardSidebar` → `displayScoreboardSidebar` (`getBackgroundColor` call sites, 12 active int locals), `renderChat`, `renderTabList` (`setVisible`/`keyPlayerList.isDown`), `getCameraPlayer`; `onDisconnected` kept. `LivingEntity.hasEffect(Holder<MobEffect>)` added (returns false); `LevelRenderer.doesMobEffectBlockSky` calls `living.hasEffect(MobEffects.BLINDNESS) || living.hasEffect(MobEffects.DARKNESS)` with null guards. `GuiGraphics`: null-safe text helpers + `sequenceToString`, missing `drawString`/`drawCenteredString` overloads, `renderItem` pose push/pop, `renderItemDecorations` count rendering, full tooltip rendering in `renderTooltipInternal` with `positioner.positionTooltip(guiWidth(),guiHeight(),x,y,w,h)` hook call, `pose.pushPose`/`popPose` preserved, border/background fill + text lines, and `renderComponentHoverEffect` drawing `ShowText`/`ShowItem`; durability/cooldown bars and source-region sprite crop are not implemented.
  - **Java verified — configuration phase / tab-list facade**: new `ClientConfigurationPacketListenerImpl` (extends `ClientCommonPacketListenerImpl`; `localGameProfile` from `Bridge.playerUuid`/`playerName`; `handleConfigurationFinished` creates play `ClientPacketListener`, calls `Bridge.horizon$setPendingPlay`, `connection.setupInboundProtocol` with `@Local RegistryAccess.Frozen immutable`; `protocol()` `CONFIGURATION`; `horizon$disconnect`), `ClientboundFinishConfigurationPacket.INSTANCE`, and packet records `ClientboundTabListPacket`/`ClientboundSetTimePacket`/`ClientboundSetDefaultSpawnPositionPacket`/`ClientboundSystemChatPacket`; `Connection` `packetListener`/`sentPackets`/`validateListener`/`setupInboundProtocol`/`getPacketListener`/`channelInactive`/`sentPackets++`; `Outbox.configuring` (plain `FriendlyByteBuf`/Fabric `CONFIGURATION_C2S` while configuring vs `RegistryFriendlyByteBuf`/`PLAY_C2S`); `Bridge` `configConnection`/`pendingPlayConnection`/`joinWorld` reuse/profile setter/`beginConfiguration`/`configCustomPayload`/`finishConfiguration`/`abortConfiguration`/`tabList`/`setTime`/`setSpawn`/`systemChat` (`disconnect` clears config state); `ClientPacketListener` `horizon$setProfile`/`protocol()` PLAY/empty `handleTabListCustomisation`/`handleSetTime`/`handleSetSpawn`/`handleSystemChat`; `ClientCommonPacketListenerImpl implements PacketListener`. Verification: facade build rc=0 after one fix (Bridge local `net` shadowed the `net` package, renamed to `connection`; only 5 pre-existing facadegen warnings); normal smoke rc=0 (6 mods, world render 649 bytes / 1 op, probes unchanged, miss report empty, no hook errors); `HORIZON_SMOKE_OPEN_GUI=1` rc=0 (149 draw ops, miss report empty, no exceptions). MixinAudit (765 rows) before→after: Tweakeroo APPLIED 88→94 (NOT APPLIED 72→66), TweakerMore 73→85 (NOT APPLIED 138→126), ItemScroller 25→25 (15→15), Litematica 31→32 (18→17), MiniHUD 35→36 (33→32), MaLiLib 39→43 (19→15), Fabric networking 19→21 (29→27), Fabric command API 4→4, Fabric resource loader 2→2; 30 rows moved NOT APPLIED/NOT LOADED → APPLIED ×1, zero regressions. Confirmed moves: `Gui` `renderCrosshair`/`renderTabList`, `scoreboardSidebarScale`, `disableInventoryScreenPlayerModelRendering` (`InventoryScreen` + `CreativeModeInventoryScreen` `renderBg`), `disableDarknessEffect` `hasEffect`, Litematica `MixinHandledScreen` `ACS.render`, `ChatComponent` mixins (TweakerMore `ChatHudMixin` + Tweakeroo `MixinChatHud`), Fabric `Connection.sendPacket` `sentPackets` + `ClientConfigurationNetworkHandlerMixin` `handleConfigurationFinished` (new), MaLiLib config `setupInboundProtocol` + `renderTooltipInternal` `popPose`/`positionTooltip` + bundle tooltip, TweakerMore `HoverTextRenderer` max + `renderItem` `popPose` + widthProvider, Tweakeroo `MixinCreativeInventoryScreen` `scrollTo`.
  - **Rust implemented and verified 2026-12-24 (all slices, including the `horizon-client` game tests)**: `net.rs` `Event::Configuring`/`Event::ConfigPayload`, `configure()` forwarding, `Session::send_custom_payload` (config vs play atomic `configuring`) + 2 tests; `game/remote.rs` `config_phase`/`java_tab_header`/`java_tab_footer`/`java_set_time`/`java_set_spawn`/`java_system_chat` fields, event arms, `Remote::send_custom_payload`, capture of `TabList`/`SetTime`/`SetDefaultSpawnPosition`/`SystemChat`, and the ordering fix in `Event::Joined`/`Event::Reconfigured` (`java_host_end_configuration()` before `r.config_phase = false`, so outbox payloads drained during end_configuration pass the `CustomPayload` gate; packet encoding still follows `Session::send_custom_payload`'s `configuring` atomic); `game/java_host.rs` CONFIG thread-local `JavaConfig` + pending queue, `java_host_begin_configuration`/`config_payload`/`end_configuration`/`abort_configuration`/`config_step`, `java_host_world` flush of tab list/time/spawn/system chat, `Outbox` `CustomPayload` phase gate, `Sprite` arm using `ui::sprite_atlas_keys`, test `pending_config_payloads_keep_order_and_are_bounded`; `horizon-java-host` `Host` JNI `begin_configuration`/`config_payload`/`finish_configuration`/`abort_configuration`/`tab_list`/`set_time`/`set_spawn`/`system_chat`. New `game/java_assets.rs` extracts `assets/**` from `<gameDir>/javamods/*.jar` into `<gameDir>/.horizon-cache/javamods-assets` (SHA-256 stamp reuse/invalidation, traversal/absolute/colon/NUL rejection, 8 MiB entry/64 MiB total caps, mutex-serialised extraction, `Pack` id `javamods`, `Source::Dir`, tests for extraction/reuse/traversal/broken jar/no javamods); `game.rs` `mod java_assets;`; `game/packs.rs` `startup_root` prepends `assets_pack(current_dir?)` below user/server packs; `horizon-client-render/src/hud.rs` `HudAtlas::pack` walks `textures/<folder>` for all non-`minecraft` namespaces across `WALKED_TEXTURE_FOLDERS` and `decode_one` strips the namespace for block/item/font checks; `horizon-client-render/src/ui.rs` `sprite_parts`/`sprite_atlas_keys` (raw normalised key first then `gui/sprites` fallback) + test. Verification status: `cargo test --profile fast -p horizon-java-host --lib` exit 0, **23 passed, 0 failed, 0 ignored**; `horizon-client-render` hud test `other_namespaces_texture_folders_pack_under_their_namespace` 1 passed and ui test `sprite_atlas_keys_tries_the_raw_sprite_before_the_gui_fallback` 1 passed, full `ui::tests::` **155 passed, 0 failed, 2 ignored** (ignored need `HORIZON_TEST_RESOURCES` lang data), `hud::tests::` filter **57 passed, 0 failed** (also matches pvp_hud tests); `cargo test --profile fast -p horizon-client-lib --lib net::tests::` exit 0, **24 passed, 0 failed, 0 ignored** (includes `configuration_forwards_custom_payloads_and_starts_with_configuring` and `session_custom_payload_follows_the_connection_phase`, plus 4 lod_net tests); `cargo build --profile fast -p horizon-java-host --example java_host_smoke` exit 0 and the example run (~4 s) exit 0: 6 real mods loaded (15 incl. dependencies), facade ready 2339 ms, booted 2.372 s, 0 HUD draw ops, world render 649 bytes / 1 op (MaLiLib `debug_lines`, `Lines`, 24 vertices), miss report empty, all world/entity/block-entity/light-byte probes pass, scroll consumed=false with 4 `ContainerClick` outbox ops, heap 52.0 MB / non-heap 62.8 MB / 7798 classes (only pre-existing non-fatal Tweakeroo/ItemScroller first-run missing config warnings); `rustfmt --edition 2024 --check` exit 0 with 0 diff lines on `horizon-java-host/src/lib.rs`/`wire.rs`, `game/java_host.rs`/`java_assets.rs`/`packs.rs`/`remote.rs`, `net.rs`, `horizon-client-render/src/hud.rs`/`ui.rs` (`game.rs` zero rustfmt diffs; plain rustfmt follows child modules and reports pre-existing unrelated sibling drift, untouched). **Game-side tests verified later the same day** (after the sibling `game/persist.rs` errors E0603/E0689 were fixed by its owner; no edits/fixes needed in our files, first run, fast profile, `CARGO_INCREMENTAL=0`, battery 40% >= 20, disk 8.3G free): `cargo test --profile fast -p horizon-client --lib game::java_host::tests::pending_config_payloads_keep_order_and_are_bounded` exit 0, **1 passed; 0 failed; 0 ignored**; `cargo test --profile fast -p horizon-client --lib game::java_assets::tests::` exit 0, **3 passed; 0 failed** (`no_javamods_folder_gives_no_pack`, `a_broken_jar_leaves_no_stamp`, `assets_are_extracted_and_reused_until_a_jar_changes`); `cargo test --profile fast -p horizon-client --lib game::java_host::tests::` exit 0, **4 passed; 0 failed** (`pending_config_payloads_keep_order_and_are_bounded`, `world_snapshot_has_blocks_properties_fluids_heightmaps_and_entities`, `world_snapshot_carries_block_entities_and_signature_tracks_edits`, `pending_custom_payloads_drain_in_order_and_are_bounded`); `horizon-client` lib tests now compile and pass (only pre-existing warnings unrelated to the category). `net.rs`/`save.rs` compile into `horizon-client-lib` (lib root `client_lib.rs`, no `game/*`); `game/*` compiles into `horizon-client` (lib root `lib.rs`). Earlier Java verification remains (facade build rc=0, normal smoke rc=0 with empty misses, GUI smoke rc=0 149 draw ops, MixinAudit 30 rows moved to APPLIED zero regressions); the smoke counts from this Rust run (6 mods, world render 649 bytes / 1 op MaLiLib debug lines, empty misses, 4 `ContainerClick` ops) match the Java slice. All Rust slices of this category are verified.
- 2026-12-23 (world-space rendering follow-ups, NBT synthesis, Tweakeroo/TweakerMore render/pick hooks, snapshot client chunks, facade cleanup; all tested on Linux in scratch game dirs, no Rust workspace breakage in our files; smoke binary rc=0 with all 6 real mods, probes unchanged, miss report now EMPTY):
  - **World-space rendering follow-ups**: hand-written `com/mojang/blaze3d/systems/RenderPass.java` (interface + nested `Draw` record with accessors, `UniformUploader`); `RenderSystem.AutoStorageIndexBuffer` matches vanilla SHORT/INT growth/sequential generators; `RecPass` rewrite: explicit and sequential SHORT/INT index decode, `draw`/`drawIndexed`/`drawMultipleIndexed` with per-draw vertex/index buffers and per-draw uniform uploader (including `ModelOffset`), quad/triangle/strip/fan/line expansion, POSITION/COLOR/UV0 (FLOAT/SHORT/USHORT/BYTE/UBYTE) decode, shader colour + model-view + global/per-draw model offset, HUD DrawList path indexed-aware. `WorldDrawList` ops: op 1 `WORLD_MESH` (untextured), op 2 `WORLD_MESH_UV` (`uv_space` 0/1/2 + UTF-8 texture id; 1 = global atlas UVs, 2 = sprite-local UV + id), op 3 `WORLD_TEXT` (float view-space x,y,z anchor, float unit world blocks per font pixel, int argb, byte flags shadow/see-through/background, short UTF-8 length + bytes); `wire.rs` decodes `WorldDrawOp::Mesh { .. uv: WorldUv::{None,Atlas,Sprite} }` and `WorldDrawOp::Text { text, pos, unit, argb, flags }` with validation/truncation errors; Rust `cargo test --profile fast -p horizon-java-host --lib` 23 passed (including `world_draw_list_text_round_trips_and_validates`); `java_host_world_geometry` maps world triangles per UV space (None -> white atlas texel, Atlas -> vertex UV, Sprite -> `ui::texture_atlas_key` + shared atlas rect, missing -> white + log once) and decodes world text via `game.name_tag_quads` (camera-facing billboard, shadow pass, background once, through-walls from see-through flag, `map_patches` extended, existing op/vertex caps). Block-model/baked-quad facade: `HorizonSprites` + `Bridge.setSprites`/`Host::set_sprites` (HudAtlas sprite rect table synced from Rust), `TextureAtlasSprite`/`TextureAtlas`, `BakedQuad`, `BlockStateModel`/`BlockModelPart`, `HorizonBlockModel`/`HorizonBlockModelPart` (first-pass geometry from BlockState VoxelShape AABBs with sprite rect UVs), `BlockModelShaper`, `BlockRenderDispatcher`, `ModelManager`, `ItemBlockRenderTypes`, `BlockColors`, `LiquidBlockRenderer`, `SpecialBlockModelRenderer`, `LightTexture`; `Minecraft.getTextureAtlas`/`ModelManager.getAtlas`/`TextureAtlas.getSprite`/`GuiSpriteManager.getSprite` return cached non-null sprites (missing -> white placeholder). Textures/samplers: `RecTexture` (labelled `GpuTexture` from `RecDevice.createTexture`), `AbstractTexture`/`ReloadableTexture`/`SimpleTexture`/`TextureContents`/`DynamicTexture`/`NativeImage`, rewritten `TextureManager`; `SimpleTexture` loads real mod PNG dimensions/data from Fabric mod jars via classloader/ImageIO (blank fallback for MiniHUD light-level texture); `RecPass.bindSampler`/`RenderType` block layers bind labelled atlas textures so sampler ids reach the wire. World text Java side: `Font.drawInBatch(String)` routes to `WORLD_TEXT` while `Bridge.worldRenderActive` using model-view * (matrix*(x,y,0) + modelOffset), unit = length of transformed x-basis (MaLiLib/TweakerMore/MiniHUD already scale 0.025/0.02 on the model-view stack); `drawInBatch(FormattedCharSequence)`, `adjustColor`, `split`, `plainSubstrByWidth` (+3-arg), `getSplitter`, new minimal `StringSplitter` (`widthProvider`/`WidthProvider.getWidth(int,Style)`); `GuiGraphics` additions `fill(RenderType,...)` (+z), `renderItem(LivingEntity,Level,ItemStack,IIII)`, `renderFakeItem`, `renderTooltip(Font,Component,II)`, `renderTooltipInternal`/`renderComponentHoverEffect` hooks. Verification: temporary standalone recorder self-test passed explicit indexed quad, bound sampler space-2 texture, `drawMultipleIndexed` sequential QUADS + per-draw ModelOffset, BakedQuad `putBulkData` mesh, HorizonBlockModel 6 faces + sprite UVs, TextureManager/SimpleTexture loading MiniHUD `light_level_numbers.png` 256x256; Font/Facade/TextWire standalone probes passed; smoke prints `WorldDrawOp::Text`; 6-mod smoke rc=0 (world render 649 bytes, 1 op MaLiLib debug lines at default config; empty miss report). Known gaps: block models approximate from VoxelShape AABBs (no JSON/rotation/per-face culling); `LiquidBlockRenderer`/`SpecialBlockModelRenderer` no-ops; world text is a camera-facing billboard (`FormattedCharSequence` style/colour segments dropped, background fixed name-tag 0x3F000000, exact backgroundColor not carried); `GuiGraphics.renderTooltipInternal`/`renderComponentHoverEffect` hook points/no-ops; mod PNGs loaded for dimensions/samplers but not extracted into Horizon's shared atlas (space-2 mod textures -> white + log once); `BlockItem.setBlockEntityData`/DataComponents remain stubs; `Gui.chat` may change after the later `ChatComponent` slice.
  - **Block-entity / item / entity NBT synthesis**: new `HorizonNbt` helper plus `saveWithFullMetadata`/`saveWithId`/`saveWithoutMetadata`/`saveCustomOnly`/`saveCustomAndMetadata`/`loadWithComponents`/`collectComponents`/`components`/`parseCustomNameSafe` on `BlockEntity` and subclasses: every block entity gets `id`/`x`/`y`/`z`; containers `Items` (+`CustomName`, `LootTable`/`LootTableSeed`); furnace family 1.21.5 cook/burn keys; signs/hanging signs `front_text`/`back_text` (messages/color/has_glowing_text) + `is_waxed`; banners `Base` + legacy `Patterns` + 1.21.5 `patterns` + `CustomName`; command blocks `Command`/`SuccessCount`/`TrackOutput`/`LastOutput`/`powered`/`conditionMet`/`auto`; spawners `Delay`/range defaults/`SpawnData`/`SpawnPotentials`; beehives `bees` entries + reflective Occupant LIST_CODEC so MaLiLib count parses; lectern `Book`/`Page`; jukebox `RecordItem`; campfire `Items`/cook times; chiseled bookshelf `Items`/last slot; hopper/crafter cooldown/trigger keys; beacon fields non-null; `BlockEntityType.create` constructs matching facade factories; `BannerPattern`/`BannerPatternLayers` converted to Java records (fixes VerifyError on construction). `ItemStack.save(Provider)`/`save(Provider,Tag)`/static `parse`/`CODEC`/`MAP_CODEC` with `{id,count}` shape (unknown/empty -> Optional.empty/air; components omitted); `Entity`/`LivingEntity`/`Player`: `save`/`saveAsPassenger`/`saveWithoutId`/`load`/`addAdditionalSaveData`/`readAdditionalSaveData`/`getTags`/`addTag`/`removeTag`/setters + `Pos`/`Motion`/`Rotation`/`fall_distance`/`Fire`/`Air`/`OnGround`/`Invulnerable`/`PortalCooldown`/`UUID [I;4]`/`CustomName`/tags/optional flags, LivingEntity `Health`, Player `Inventory`/`SelectedItemSlot`/`XpP`/`XpLevel`/`XpTotal`; partial loading for these keys, arbitrary NBT ignored, component styling lost/plain-string fallback, LootTable not parsed back. Verification: build rc=0; smoke rc=0 probes unchanged; standalone probes (`InterProbe`, `AllBeProbe`, `PlayerProbe`, named `NbtProbe`/`EntityProbe`) all pass (save/load roundtrips, keys, ItemStack save/parse/CODEC, SignText/Bee Occupant codecs, Banner record, factory).
  - **Tweakeroo/TweakerMore render/pick/hook activation (building on the earlier game-loop activation)**: `GameRenderer` added `renderLevel(DeltaTracker)` (calls `pick(float)` + `bobView`), `pick(float)` (camera entity, blockInteractionRange, hitResult/crosshairPickEntity), `pick(Entity,double,double,float)` with guarded `ProjectileUtil.getEntityHitResult` call, `bobView(PoseStack,float)` safe no-op, `renderItemInHand`; tick calls `itemInHandRenderer.tick()`; new `ItemInHandRenderer` facade (vanilla ctor/fields, `tick` with `LocalPlayer.getAttackStrengthScale` call site, `itemUsed(InteractionHand)`, `renderArmWithItem`) and `ViewArea` facade (`repositionCamera(SectionPos)`, `getCameraSectionPos`). `LevelRenderer`: fields `viewArea`, `lastCameraSectionX/Y/Z`, `prevCamX/Y/Z`; `setupRender` tracks camera sections, calls `viewArea.repositionCamera(SectionPos.of(cameraPos))`, writes prevCam; new `collectVisibleEntities(Camera,Frustum,List<Entity>)` with four `Camera.getEntity()` invocations (4th ordinal used by Tweakeroo Redirect) used by renderLevel. `Minecraft`: constructs `ItemInHandRenderer`, `pickBlock()` (reads hitResult, `Screen.hasControlDown`, dispatches `gameMode.handlePickItemFromBlock/Entity`), `handleKeybinds` consumes keyPickItem; `clearClientLevel` calls `gui.onDisconnected()`; `Gui` gained `chat`, `getChat`, `onDisconnected` (chat initially null because eager ChatComponent crashed TweakerMore constructor; a later ChatComponent slice may change this). `MultiPlayerGameMode`: destroyDelay/carriedIndex fields, `useItem` calls `ensureHasSentCarriedItem`, `startDestroyBlock` reads `level.getBlockState`, `continueDestroyBlock`, safe `handlePickItemFromBlock/Entity`; `LocalPlayer.getAttackStrengthScale(float)`. Mixin audit (`-Dmixin.debug.export=true` + MixinAudit): Tweakeroo APPLIED 77->88 (NOT APPLIED 28->19); TweakerMore APPLIED 69->73 (NOT APPLIED 32->28); 15 rows moved from NOT APPLIED/NOT LOADED to APPLIED x1, zero regressions; newly applied include Tweakeroo renderLevel/pick/pick(Entity)/bobView/ItemInHandRenderer tick+renderArmWithItem/setupRender prevCamX+repositionCamera/collectVisibleEntities Camera.getEntity ordinal 3/MultiPlayerGameMode useItem ensureHasSentCarriedItem+startDestroyBlock getBlockState; TweakerMore pickEntity WrapOperation/ModifyExpressionValue + keepMessageHistory clearClientLevel/Gui.onDisconnected + ChatComponent.clearMessages. Verification: build rc=0; normal and GUI smoke rc=0, probes identical, world render same. Remaining gaps: doWorldLoad setUsesAuthentication, MultiPlayerGameMode destroyBlock/Block.destroy, firework throttler startupPrediction/performUseItemOn/lambda, useItemOn HEAD, LocalPlayer aiStep/portal/sprint, Gui renderCrosshair/renderTabList/displayScoreboardSidebar, LevelRenderer doesMobEffectBlockSky hasEffect, renderHitOutline/addParticleInternal stubs never called; Gui.chat null.
  - **Snapshot-backed client chunks**: new `ClientSnapshotChunk extends LevelChunk implements BiomeManager.NoiseBiomeSource`: block/fluid reads from HorizonWorld (air/empty outside region), getHeight delegates, getNoiseBiome maps chunk-local quart coords to world and works via remapped `method_16359` (desert holder identity verified), sections[] lazily populated on first getSections/getSection/isEmpty/isYSpaceEmpty/setBlockState (non-air only; hasOnlyAir/counts/highest-filled real), empty-chunk variant for outside-region load=true, block entity queries filtered from HorizonWorld without inserting snapshot objects into the mutable map, getBlockEntities/Pos built per chunk. `ClientChunkCache.getChunk` returns cached snapshot chunks for loaded chunks, null (load=false) or empty chunk (load=true) outside; getChunkNow/forLighting/hasChunk/loaded count (1 in smoke) updated; cache invalidated on `HorizonWorld.players()` identity token (snapshot replacement/clear), synchronized, bounded to snapshot chunks. Verification: build rc=0; smoke rc=0 probes diff-identical to baseline; reproduced MiniHUD light-level overlay NPE (`overlayLightLevel=true` -> WorldUtils.getHighestSectionYOffset chunk null) before and fixed after (no exception, rc=0); standalone chunk probe mod ran 40/40 checks (loaded chunk non-null/cached, Level.getChunk, WorldUtils.getHighestSectionYOffset=64, sections 24/highest filled 8 with stone/water/oak_log/chest, heights 71, biome identity, block entities, loaded count 1). Notes: snapshot invalidation relies on HorizonWorld.players() identity (no public sequence accessor); section population fills all 24 sections of a requested chunk lazily from the live snapshot; setBlockState mutations on cached sections don't affect live getBlockState (reads HorizonWorld).
  - **Facade cleanup / remaining miss stubs resolved**: `Minecraft.getTextureAtlas(ResourceLocation)` cached Function<ResourceLocation,TextureAtlasSprite> via `ModelManager.getAtlas`; `TextureAtlas.getSprite` cached; `TextureAtlasSprite.horizon$of` + non-null `contents()` (name == id so GuiGraphics.spriteId works; missing -> white placeholder); `GuiSpriteManager.getSprite`; `Util.toMutableList()` implemented (real ArrayList; NbtOps.createList works; Util.OS setup preserved); new `ContainerHelper` (`loadAllItems(CompoundTag,NonNullList,Provider)`, `saveAllItems` overloads, bounds/null guarded) and `CustomData` (of/update/set/isEmpty/copyTag/getUnsafe/contains/size/EMPTY, safe reflection over ItemStack accessors; persistence awaits ItemStack component storage); `Block.getFriction()` -> 0.6F, getSpeedFactor/getJumpFactor -> 1.0F; hand-written `CommandBuildContext` interface + `simple(...)` non-null safe implementation; hand-written `ClientboundLoginPacket` 11-component record with real `simulationDistance()`; `java-host/build.sh` now deletes stale `work/build/hw-named.jar` and `hw-inter.jar` before rebuilding so removed hand-written classes cannot survive. Verification: build rc=0, smoke rc=0 probes unchanged, **miss report now EMPTY** (Block.getFriction, ClientboundLoginPacket.simulationDistance, CommandBuildContext.simple all gone); standalone probes passed for Util/ContainerHelper/CustomData/TextureAtlas/GuiSpriteManager/ModelManager/Minecraft.getTextureAtlas/Block/CommandBuildContext/ClientboundLoginPacket (simulationDistance=12). Remaining: BlockItem.setBlockEntityData/DataComponents/DataComponentType stubs; MobEffectTextureManager.get stub null; Block per-block friction/speed/jump not carried; Rust `sprite_atlas_key` maps DrawList sprite ids as gui/sprites/... so blocks-atlas sprite ids via blitSprite(TextureAtlasSprite) need Rust mapping; GuiGraphics tooltip drawing may be improved later. Across these slices, still pending: ghost-block rendering verification, block-model fidelity, mod-PNG extraction into the shared atlas, config payloads, Servux/Carpet lines, recipe/villager UI, Gui.chat null.
- 2026-12-23 (schematic-world data facade + Tweakeroo/TweakerMore client game-loop hooks; Linux, scratch builds `/tmp/opencode/jh-game-b` and `/tmp/opencode/jh-game-f`, no Rust changes for these two slices): **Schematic-world data facade (Litematica)** — new hand-written facade: `LevelHeightAccessor`; section-backed `ChunkAccess` (fields `chunkPos`/`levelHeightAccessor`/non-null `sections[]`/protected `blockEntities` map, block/fluid/height/emptiness/structure helpers); `LevelChunk` (`setBlockState` updates sections, removes/creates block entities via `EntityBlock.newBlockEntity` when `state.hasBlockEntity()`, reads `Level.isClientSide` so Litematica's `MixinWorldChunk` `@Redirect` applies; nested `EntityCreationType` enum with `CHECK`); `ChunkSource` (vanilla default `getChunk`/`getChunkNow`/`getChunkForLighting`/`hasChunk` helpers); lighting `LightEventListener`/`LayerLightEventListener`/`LayerLightSectionStorage.SectionType`/`LevelLightEngine` (`EMPTY`, mapped `blockEngine`/`skyEngine` fields, cached non-null per-layer listeners, `getRawBrightness`, `LIGHT_ONLY` debug type); `DimensionSpecialEffects` + `SkyType` + `OverworldEffects`/`NetherEffects`/`EndEffects` with `forType(DimensionType)` (ceiling → Nether, no skylight → End, else Overworld); `EntityBlock` interface + `Block implements EntityBlock` (`newBlockEntity` returns null). Generic `Level` refactor: `Level implements LevelHeightAccessor` with generic chunk/block/fluid/height/light/biome/entity/block-entity defaults driven by `getChunkSource()`/`getChunk()`; `ClientLevel` now owns all `HorizonWorld` snapshot overrides (blocks/fluids/height/light/biome/entities/block entities unchanged), tolerates null data/type in its 10-arg constructor, has nested `ClientLevelData` implementing `WritableLevelData`/`LevelData` (`()` and `(Difficulty, boolean, boolean)` constructors, `getHorizonHeight`/`getClearColorScale`) and a `ClientChunkCache` (`ChunkSource`) whose `LevelLightEngine` answers snapshot light via `HorizonWorld`. Registry fallbacks: `FacadeRegistryAccess`/`FacadeRegistry`/`BuiltInRegistries` answer lookup/lookupOrThrow for `Registries.DIMENSION_TYPE` with a registry proxy whose `get(ResourceKey)` returns keyed `Holder.Reference<DimensionType>`; biome `get`/`getOrThrow` fall back to stable `HorizonBiomes` holders; `Biomes.PLAINS`/`NETHER_WASTES`/`THE_END` and `BuiltinDimensionTypes.OVERWORLD`/`NETHER`/`END` key constants exist for MaLiLib `WorldUtils`/Litematica. Verified: facade build clean (only pre-existing hand-written warnings plus the intentional copied enum classes `LevelChunk$EntityCreationType` and `LayerLightSectionStorage$SectionType`); 6-mod smoke rc=0 with all world/entity/block-entity/light-biome probes unchanged; standalone Java test constructed real Litematica `WorldSchematic` + `ChunkManagerSchematic` and exercised `ChunkSchematic` block set/get, sections, block entities, height/fluid/biome queries, `FakeLightingProvider`, `DataLayer`, `WorldUtils` biome fallbacks, `DIMENSION_TYPE` lookup, `ClientLevel`/`ClientChunkCache` snapshot light engine and `LevelLightEngine.EMPTY` — all passed. Caveats: facade `ChunkStatus.FULL` is a null stub field so `LevelChunk.getPersistedStatus()` returns null; `WorldSchematic` delegates some `ClientLevel` stubs (`getScoreboard`/`recipeAccess`) as before; schematic loading/ghost-block rendering still needs world-space block/indexed draw support (in progress). **Tweakeroo / TweakerMore client game-loop activation hooks (Java facade)** — `Minecraft.tick()` now delegates to new `runTick(boolean render)` (Tweakeroo `@Inject` at `runTick` RETURN fires); `runTick` calls new `handleKeybinds()` (vanilla-shaped `keyAttack`/`keyUse` consume-click → `startAttack`/`startUseItem`) and `GameRenderer.render(deltaTracker, hasScreen)`, plus levelRenderer/gui ticks. New fields `rightClickDelay`/`missTime` (vanilla shadow names), `startAttack()` with `MultiPlayerGameMode.attack`/`startDestroyBlock`/`LocalPlayer.swing` call sites, `startUseItem()` with `ItemStack.getCount` + `useItemOn`/`interact`/`useItem`/`swing`/`itemInHandRenderer.itemUsed` call sites, `allowsMultiplayer()` returning true. `KeyMapping`: static `MAP` + `set(InputConstants.Key, boolean)`, `click(InputConstants.Key)`, `get(String)`. `GameRenderer`: `render(DeltaTracker, boolean)` storing Horizon tick delta; `getFov(Camera, float, boolean)` (with 70.0F constant, `Minecraft.options` field read, useFovSetting load) and `getFov(Camera, float)` returning `fovModifier`; `tick()` passes `mc.level` to `Camera.setup`. `LevelRenderer.renderLevel`: added profiler `popPush("terrain_setup")`/`popPush("compile_sections")` around setupRender and `Matrix4fStack` `pushMatrix`/`popMatrix` (`RenderSystem.getModelViewStack()`) around the main render section (`try`/`finally` balanced), activating TweakerMore's `WorldRendererMixin` world-render-post hook. `Camera.getFluidInCamera()` returns non-null `FogType` (`NONE`/`WATER`/`LAVA`); `ClientCommonPacketListenerImpl.shouldHandleMessage(Packet)` returns true; `MultiPlayerGameMode` got minimal safe defaults for `attack`/`startDestroyBlock`/`hasMissTime`/`useItemOn`/`useItem`/`interact`/`interactAt` (existing inventory click path untouched) so hand-written `Minecraft` compiles. Mixin audit (facade built with `-Dmixin.debug.export=true` + `MixinAudit`): APPLIED injections include Tweakeroo `MixinMinecraftClient` `runTick` RETURN, `startAttack` HEAD + INVOKE `attack`/`startDestroyBlock`/`swing`, `startUseItem` HEAD + Redirect `useItemOn`, `handleKeybinds` HEAD; Litematica `MixinMinecraftClient` `startUseItem` INVOKE `ItemStack.getCount` + `tick` HEAD; MaLiLib `Minecraft.tick` RETURN; TweakerMore `WorldRendererMixin` `popMatrix` `@Local Matrix4fStack`, `GameRendererMixin` `render` HEAD+TAIL, `fovOverride` `GameRendererMixin` `getFov` FIELD `Minecraft.options`, `multiplayerForcedEnabled` `allowsMultiplayer` HEAD; Tweakeroo `MixinGameRenderer` `getFov` HEAD/CONSTANT 70.0/boolean, `renderLevel` HEAD/RETURN, `renderItemInHand` HEAD; Tweakeroo `MixinWorldRenderer` `popPush` ×2 + `addWeatherPass` HEAD; Tweakeroo `MixinCamera` `getFluidInCamera` HEAD; Tweakeroo/Litematica network `handleCustomPayload` HEAD. Still NOT applied / remaining gaps: `GameRenderer.renderLevel(DeltaTracker)`, `pick(float)`, `pick(Entity, double, double, float)`, `bobView(PoseStack, float)`; `LevelRenderer.setupRender` `prevCamX`/`ViewArea.repositionCamera`/`Camera.getEntity` call sites and `collectVisibleEntities`; `Minecraft.pickBlock()` and `clearClientLevel` `Gui.onDisconnected`; `MultiPlayerGameMode` `useItem`/`startDestroyBlock` INVOKE call sites (`ensureHasSentCarriedItem`/`getBlockState`) so some Tweakeroo placement mixins stay inert; `ItemInHandRenderer.itemUsed` is still a stub. Verified: facade build rc=0; smoke normal rc=0 (boot ~2.6 s, world render 649 bytes 1 op, same malilib debug lines, all probes unchanged); `HORIZON_SMOKE_OPEN_GUI=1` rc=0 (`A + C` keys processed, 149 draw ops). Current miss list is three entries: `Block.getFriction()F`, `ClientboundLoginPacket.simulationDistance()I`, `CommandBuildContext.simple(...)` (`DimensionSpecialEffects.forType` is now implemented). Ghost-block rendering, config payloads, mod PNG loading, recipe/villager UI, etc. remain pending.
- 2026-12-23: Java/Fabric host 6-mod boot verified on Linux with real Fabric 1.21.5 jars: MaLiLib 0.24.2, MiniHUD 0.35.2, Litematica 0.22.1, Tweakeroo 0.24.2, ItemScroller 0.27.2 and TweakerMore 3.26.4 all initialize together in one JVM (Fabric Loader 0.17.2 / Mixin 0.8.7; 13 mixin configs relaxed to `required=false`/`defaultRequire=0`; MaLiLib's jar-in-jar Fabric API modules and TweakerMore's conditional-mixin/fabric-command-api modules). Facade boot 2.185 s after JVM start; `java_host_smoke` (also with `HORIZON_SMOKE_OPEN_GUI=1`) exits 0 in 2.211 s, runs 400 ticks (tick median 50.9 µs, p99 582.8 µs; frame median 137.0 µs, p99 2248.2 µs), opens the inventory and scrolls (4 `ContainerClick` outbox ops) and passes all built-in probes (blocks/fluids/heights, entities, block entities, light/biomes). The smoke now also calls `Host::render_world` (`Bridge.renderWorld`) once after the tick loop and decodes the result with `wire::world_draw_ops`: 649 bytes, 1 `WORLD_MESH` op (topology Lines, line width 2, 24 vertices / 12 segments) from pipeline `malilib:pipeline/debug_lines/masa_simple/no_depth/no_cull`, with no new facade misses from the world render path. Facade additions for Tweakeroo/ItemScroller/TweakerMore boot coverage (all in `java-host/facade`, verified by the 6-mod smoke): `Options` non-null `OptionInstance` values/fields the mods read (gamma 0.5, fov 70, sensitivity 0.5, cameraType FIRST_PERSON, languageCode "en_us", resourcePacks list, `LOGGER`, `getCameraType`, `getBackgroundColor` — fixes Tweakeroo gamma callback init); explicit-require mixin targets `Minecraft.clearResourcePacksOnError(Throwable, Component, GameLoadCookie)` (two `List.clear()` calls, TweakerMore resource-pack reset toggle) plus nested `Minecraft.GameLoadCookie`, `KeyboardHandler.copyCreateBlockCommand`/`copyCreateEntityCommand` (`String.format` calls for TweakerMore F3+I coordinate tweaks) and clipboard methods, `PistonStructureResolver.addBlockLine` (three literal 12 push-limit checks for TweakerMore's pistorder/push-limit mixin) and its constructor/getters; `GuiSpriteManager` now extends `TextureAtlasHolder` (fixes a `VerifyError` from the facade stub superclass); `DebugScreenOverlay` has a non-null `tickTimeLogger` (`LocalSampleLogger(240)`) so TweakerMore's DebugHudMixin constructor callback does not NPE. Tweakeroo/ItemScroller log a first-run "Failed to load config file" (their own missing-file branch) and Tweakeroo logs harmless warnings resolving some default item/entity names against facade registries; feature-level wiring for Tweakeroo/ItemScroller/TweakerMore is still to be verified beyond initialization/ticks/HUD-smoke. Current smoke miss report (after the 6-mod run, before the in-progress schematic facade lands) is only four single-call stubs: `Block.getFriction()F`, `ClientboundLoginPacket.simulationDistance()I`, `CommandBuildContext.simple(...)`, `DimensionSpecialEffects.forType(DimensionType)`.
- 2026-12-22: Java/Fabric host world snapshot format v4 — block entities added for the same 3×3 chunk region: a block-entity-type id palette plus `(x, y, z, type index, payload length, payload)` records with `[kind, version]` payloads for signs/hanging signs (front/back lines, dye colour, glowing, waxed), containers (chests/barrels/hoppers/dispensers/droppers/shulker boxes/furnaces/brewing stands/jukeboxes/crafters/campfires/chiseled bookshelves/shelves: slot count + occupied slots as slot index, item id, count, components hash), banners (base colour, pattern layers, custom name), spawners (next entity id), command blocks (command, automatic, powered), beehives (occupants) and lecterns (book, page). The sync loop hashes the region's block-entity state so container/sign/banner edits resync on the same throttled cadence. Facade `Level.getBlockEntity(BlockPos)` (and type overload), `blockEntityCount()`, `getBlockEntityTypes()` and `BlockEntityType`/`BuiltInRegistries.BLOCK_ENTITY_TYPE` constants answer from it, with facade `BlockEntity`, `SignBlockEntity`/`HangingSignBlockEntity`/`SignText`, `Container`/`BaseContainerBlockEntity`/`RandomizableContainerBlockEntity` container subclasses, `BannerBlockEntity`/`BannerPatternLayers`, `SpawnerBlockEntity`, `CommandBlockEntity`, `BeehiveBlockEntity`, `LecternBlockEntity`, `JukeboxBlockEntity`, ... classes. Verified by wire round-trip/truncation/malformed tests, a `horizon-client` snapshot + signature test (chest items, sign front/back, banner, spawner), clippy on `horizon-java-host`, a rebuilt `java-host/build.sh` facade and the `java_host_smoke` block-entity probe (lookup/type/state/sign text/container items); remaining: block entity NBT/custom payloads, types Horizon does not model, world-space draws.
- 2026-12-22: Java/Fabric host world snapshot format v3 — light and biomes added for the same 3×3 chunk region: packed sky/block light (`sky << 4 | block`) per 16³ section (uniform/RLE/raw, unloaded sections zero) and a biome-id palette (index 0 empty placeholder) with 4×4×4 quart biome grids per section. Facade `Level.getBrightness(LightLayer, BlockPos)`/`getRawBrightness`/`getMaxLocalRawBrightness`/`getSkyDarken`/`canSeeSky` answer from the light data; `Level.getSkyDarken` derives 0..11 from snapshot day time with vanilla's clear-weather formula (no rain/thunder carried). `Level.getBiome`/`getNoiseBiome`/`getBiomeManager()` and `Level.registryAccess().lookupOrThrow(Registries.BIOME)` return stable keyed `Holder<Biome>`/`Biome` placeholders (`HorizonBiomes`, `Biome`, `BiomeManager`; ids/keys real, climate/colours placeholder); out-of-region/unloaded positions return zero light and an unkeyed empty biome. Verified by wire round-trip/truncation tests, a `horizon-client` snapshot test with known sky/block light and biome cells, clippy on `horizon-java-host`, a rebuilt `java-host/build.sh` facade and the `java_host_smoke` probe (day/night sky darkening, sky/block/raw/max brightness, `canSeeSky`, biomes, registry lookup, outside/unloaded). Remaining: block entities, light engine object/tags, biome metadata, schematic data, world-space draws, custom payloads; `getLightEngine()` still unwired.
- 2026-12-22: Java/Fabric host world-data slice 1 — compact local world snapshot (`Bridge.WORLD`, 4 MiB) sends the player's 3×3 chunk region (48×48 blocks, full build height) with a block-state/fluid palette (id, properties, fluid amount/source/falling, flags/light, outline boxes), uniform/RLE/raw 16³ sections, `WORLD_SURFACE`/`MOTION_BLOCKING` heightmaps and dimension shape. Synced on join/dimension/player-chunk changes, throttled (≥4 ticks) on block/chunk revisions, periodic 100 ticks. Facade `Level.getBlockState/getFluidState/getHeight/getMinY/getHeight/getMaxY/hasChunkAt` answer from it (volatile immutable snapshot, thread-safe reads); `BlockState` carries real air/solid/light/outline/fluid/property values; `Blocks`/`Fluids`/`BuiltInRegistries.BLOCK/FLUID`/`Block.BLOCK_STATE_REGISTRY`/`BlockStateProperties` constants are populated using a `FacadeGen` field-name table. Verified with Rust wire/builder tests and a built host smoke run with a minimal Fabric mod probing stone/water/oak_log[axis=x]/air and constants. Remaining: entities, block entities, biomes/light, schematic data, world-space draws, custom payloads; property/heightmap/fluid approximations documented in [java-mod-host.md](java-mod-host.md#current-limitations).
- 2026-12-21: Java/Fabric host implemented and verified on Linux with real MaLiLib 0.24.2 + MiniHUD 0.35.2 + Litematica 0.22.1: MaLiLib's `A + C` config GUI renders and receives input (105 draw ops), MiniHUD's default HUD lines render, Litematica initializes. World data, textured/world-space draw ops and custom payload routing remain limits; Tweakeroo, ItemScroller and TweakerMore have no host integration yet ([java-mod-host.md](java-mod-host.md)). Native task plan 41–81, 83 and integration I3–I9 are superseded as native implementations (reference/facade-gap list only); task 82 remains applicable.
- Superseded/removed: the native MaLiLib JSON runtime, config-driven key dispatch and in-game Mods screen/UI slice were removed from Horizon's Rust code. MaLiLib and the five mods above are standalone Fabric mods loaded through the Java/Fabric host (`crates/horizon-java-host`, `java-host/`); do not re-implement their runtime or UI natively. The old "Step 1 in progress", "Step 2 first slice" and Mods-screen notes are retired, and their focused MaLiLib test/validation claims are obsolete.
- Vanilla issue review: upstream issue [#14371](https://github.com/horizon-rust/horizon/issues/14371) matched a farm-visible 1.21.5 parity bug and is fixed locally with an experiment-off regression test. Issue [#14358](https://github.com/horizon-rust/horizon/issues/14358) identified an 8-block breeding radius gap; code and a boundary regression are added; `cargo test -p horizon-client-lib --lib breeding_partner_must_be_within_the_eight_block_radius` passes (1/1). Upstream issue [#10349](https://github.com/horizon-rust/horizon/issues/10349) did not reveal a standard-farm failure: the ordinary 1.21.5 thresholds and spawn search match. Its review exposed a separate world-border check gap; the fix now rejects out-of-border candidates before searching and passes the golem_spawn_skips_candidates_outside_the_world_border test (1/1). The upstream report was closed after non-reproduction on a newer version.
- MiniHUD task 59b slime-chunk core now matches the standalone 1.21.5 Java-oracle harness (4/4 test groups; strict Clippy passes). It is not yet connected to Horizon's live world renderer. The port (`crates/horizon-client/src/game/slime_chunks.rs`) is left in place as a standalone oracle port, not part of the removed MaLiLib runtime/UI.
