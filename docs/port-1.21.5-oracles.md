# Java parity oracle audit and 1.21.5 migration (2026-12-25)

Scope: the 348 `mods/horizon/src/test/java/dev/horizonlab/parity/*.java` files
compiled standalone against the pinned Minecraft 1.21.5 named jars
(`.local/minecraft/1.21.5/jars/named/{client.jar,server-game.jar}` plus the 112
libraries under `.local/minecraft/1.21.5/libraries` and
`.local/minecraft/1.21.5/remap/jsr305-3.0.2.jar`).  Passes 1–3 did **not** delete
any oracle, did not edit harnesses or Rust, and did not run cargo.  The audit
script and machine-readable results are in `.local/oracle-audit/`:

```
python3 .local/oracle-audit/audit_oracles.py --workers 2
```

Each `parity/*.java` is compiled in isolation with `javac --release 21
-proc:none -Xlint:none -nowarn -Xmaxerrs 50 -sourcepath
mods/horizon/src/test/java` into a fresh `/tmp` class directory.  A failure is
classified as `own-source` (errors in the target file), `helper-only` (errors
only in another source file pulled in through `-sourcepath`), or `both`.

## Audit counts

| State | Total | Compile | Fail | own-source | helper-only | both |
|---|---:|---:|---:|---:|---:|---:|
| Pass-1 baseline (re-confirmed by fresh audit) | 348 | 306 | 42 | 40 | 0 | 2 |
| After pass 2 | 348 | 316 | 32 | 30 | 0 | 2 |
| After pass 3 (this pass) | 348 | 324 | 24 | 22 | 0 | 2 |

The latest full audit ran 2026-12-25T12:49:20+03:00 with `--workers 2`:
**348 total, 324 compile, 24 fail (own-source=22, helper-only=0, both=2),
0 timeouts, 165.3 s**.  `.local/oracle-audit/{results.json,summary.txt}` are the
authoritative per-file error list from that run.

The two `both` failures are the same pairs reported after pass 1:

* `VanillaBreakingModelOracle` is blocked partly by 38 errors in helper
  `VanillaSectionMeshOracle.java` (it reuses that oracle's model/sprite helper
  classes).
* `VanillaChatScreenOracle` is blocked partly by 19 errors in helper
  `VanillaPackScreenOracle.java` (it reuses `StubGui`/`Capture`/`NoTextInput`/
  `NoSound`/`NoKeyboard`).

All 24 remaining failures are now marked at the top of their file with a
`RETIRED 1.21.5:` header naming the gap and the concrete 1.21.5 replacement
plan; none were deleted.  The 8 pass-3 rewrites below compile standalone and
were runtime-smoke-tested; the 13 pass-1 and 10 pass-2 rewrites also compile
standalone (pass-2 ones were smoke-tested in pass 2).

## Pass-1 rewrites (13 files, from the previous pass)

These already compiled in the fresh baseline audit and are reported by the
previous pass as compile + smoke tested.  This pass only re-confirmed their
standalone compilation, not their runtime smoke.  Their file comments record
the individual 1.21.5 compatibility changes:

| Oracle | 1.21.5-facing change (as implemented in pass 1) |
|---|---|
| `VanillaAttributeOracle` | Uses real 1.21.5 `AttributeInstance`/`AttributeMap`; 1.21.5 save/load round-trips modifiers through its codec as record copies. |
| `VanillaDamageImmunityOracle` | Uses 1.21.5 field-based invulnerability (`Entity.invulnerable`/`invulnerableTime`) instead of 26.3 `isInvulnerableTo` hooks. |
| `VanillaEffectNotificationsOracle` | Drives the 1.21.5 effect notification bodies with real packets and pending sets. |
| `VanillaHeldDropOracle` | Runs the 1.21.5 `LocalPlayer.drop`/Control-key packet path. |
| `VanillaInventoryUseOracle` | Uses real 1.21.5 `Inventory`, `PlayerEquipment`, synchronized flags and `SynchedEntityData`; notes missing 26.3 `UseEffects` component. |
| `VanillaItemUseLifecycleOracle` | Drives the 1.21.5 living tick/release/complete/stop lifecycle with custom items. |
| `VanillaLiveAttributeUpdatesOracle` | Uses the real 1.21.5 registered attribute maps; 26.x-only `Compat1215.addAttributes` entries past the 1.21.5 registry are treated as absent. |
| `VanillaLivingFallOracle` | Calls the 1.21.5 living fall calculation/cause methods and Player impulse-context transitions. |
| `VanillaMipmapOracle` | Calls 1.21.5 `MipmapGenerator.generateMipLevels`; ignores 26.3 per-sprite `mipmap_strategy`/`alpha_cutoff_bias` metadata. |
| `VanillaSlotHoverOracle` | Calls real 1.21.5 `AbstractContainerScreen.getHoveredSlot` with padded boundaries. |
| `VanillaSubtitleOracle` | Drives real 1.21.5 `SubtitleOverlay` and records `GuiGraphics` fill/`drawString` calls with the pose transform. |
| `VanillaToggleKeysOracle` | Drives real 1.21.5 `Options`/`KeyMapping` state; only `toggleCrouch`/`toggleSprint` exist (no 26.3 `toggleAttack`/`toggleUse`/`restoreToggleStatesOnScreenClosed`). |
| `VanillaUseFlagReactionOracle` | Uses the real 1.21.5 use lifecycle flags/inventory/equipment; notes missing `UseEffects` component. |

## Pass-2 rewrites (10 files, previous pass)

All 10 compile standalone under the audit command.  Each was also run by hand
with synthetic fixture rows (classpath = named jars + libraries + jsr305) to
confirm it starts, executes the real 1.21.5 code path, and emits output; this
is a smoke test, not a full harness/Rust parity run.

| Oracle | What changed to call real 1.21.5 behavior | Runtime smoke |
|---|---|---|
| `VanillaBlockStateModelOracle` | Uses 1.21.5 `BlockModelDefinition.CODEC`, `BlockStateModel.Unbaked`, `SingleVariant.Unbaked`, `WeightedVariants.Unbaked`, `Variant`, and `multipart.Condition`. 1.21.5 has only x/y variant rotations, so `rotations` now has two elements; parses with `JsonParser` (no `StrictJsonParser`). | Variants, multipart, malformed row. |
| `VanillaModelChoiceOracle` | Uses 1.21.5 `BlockStateModel`/`BlockModelPart`, `WeightedVariants`, `multipart.MultiPartModel`/`Selector`/`SharedBakedState` (reflective constructors) and `LegacyRandomSource`/`XoroshiroRandomSource`. Output shape unchanged (`models`, `next_long`, `next_int`). | Single, weighted, multipart collections. |
| `VanillaModelResolutionOracle` | Uses 1.21.5 `BlockModel.fromStream`, `MissingBlockModel.missingModel`, `ModelDiscovery`, `ResolvedModel.getTop*`, `SimpleUnbakedGeometry`, `TextureSlots` and `Material.texture()`; `translucent` is false because 1.21.5 `Material` has no force-translucent field. Output shape unchanged. | Parent/child inheritance, missing model, slot queries. |
| `VanillaModelBakingOracle` | Calls 1.21.5 `FaceBakery.bakeQuad` with real `BlockModel` elements and a unit-atlas `Sprite` built from `SpriteContents` + `ResourceMetadata`. 1.21.5 `BlockElementRotation` has no matrix accessor and `BlockElement` has only boolean `shade`, so output uses `rotations` (origin/axis/angle/rescale) instead of `matrices` and boolean `shade`; non-zero z blockstate transform is reported as an error. | Element rotation, x/y block transform, z-transform rejection, missing model. |
| `VanillaSpriteAnimationOracle` | Uses 1.21.5 `SpriteContents` (with a `ResourceMetadata` carrying the real `AnimationMetadataSection`) and the real `SpriteTicker` from `createTicker()`. 1.21.5's ticker has only `frame`/`subFrame` (no 26.3 dirty/needsToDraw), so samples are `[index, subFrame, current, next, blend]`; GPU upload is attempted by the real `tickAndUpload` after state advance and its headless failure is ignored. | Default, multi-frame interpolated, long-duration, malformed. |
| `VanillaTextDisplayRenderOracle` | Calls real 1.21.5 `DisplayRenderer.TextDisplayRenderer.renderInner` with an identity `PoseStack` and a recording `MultiBufferSource`/`VertexConsumer`; real entity data is encoded through `ClientboundSetEntityDataPacket`; a `FontSet` backed by the real `space`/`default` glyph providers stitches bounds without a GPU and renders through real `Font.drawInBatch`. Captures the pose matrix and local text-unit quads; 26.3 `SubmitNodeCollector`/`TextFeatureRenderer`/`modes` are gone. | Colored/bold/shadow, multiline, underline, opacity/fade, empty text. |
| `VanillaSituationalMusicOracle` | Calls real 1.21.5 `Minecraft.getSituationalMusic()` (returns `MusicInfo`) with real worldgen registries/biome tags loaded from the vanilla data pack, `Gui`/`BossHealthOverlay`/`WinScreen`, `MusicManager`, and `level.random` freshly seeded with 0 per line. Output keeps the `line music=... volume=%08x` shape; 1.21.5 has no `EnvironmentAttributeProbe`, `getMusicVolume` or `Hud`. | Menu, credits, overworld plains/ocean/lush caves/swamp, End boss/end, Nether, creative/underwater; real data pack. |
| `VanillaAudioAttributesOracle` | Reads 1.21.5 `BiomeSpecialEffects` audio fields from worldgen registries (`getBackgroundMusic` weighted list, `getBackgroundMusicVolume`, `getAmbientLoop`, `getAmbientMood`, `getAmbientAdditions`) plus the `Musics` constants. 1.21.5 has no `EnvironmentAttributeSystem`; output changes from 26.3 `default/creative/underwater/select` attributes to `background=/volume=/loop=/mood=/addition=`. Dimension and ticks are validated but do not affect 1.21.5 audio data. | Plains, ocean, lush caves, crimson forest, end; real data pack. |
| `VanillaEntityMoveOracle` | Calls real 1.21.5 `Entity.move`; removes 26.3-only `getBounceRestitution`/`SUPPRESSES_BOUNCE`/`recordMovement`/`MoveSimulationType`/`getEntityBounciness`/`getEffectiveGravity` hooks. Tracks the actual 1.21.5 block `updateEntityMovementAfterFallOn` callback (`block-after-fall`) and flattens the real `List<List<Entity.Movement>>` history (2-field `from/to` moves, no `original`/axis-dependent field). | Empty scene, block collision scene, seeded history, client/local/emitter flags, failure injection. |
| `VanillaPlayerTravelOracle` | Calls real 1.21.5 `Player.travel` and `LivingEntity.travel` branch selection (`isInWater` from `wasTouchingWater` set per case, `isLava` false, `isAffectedByFluids`, `canStandOnFluid`, `isFallFlying`), with 1.21.5 hooks (`hasEffect`/`getEffect`, `getAttributeValue`, `getEffectiveGravity`, `onClimbable`, `getBlockPosBelowThatAffectsMyMovement`, `move` boundary). Real swimming look pitch/advection, flying Y damping, fluid/air arithmetic, `getFlyingSpeed` and `isAffectedByFluids` run; `shouldTravelInFluid`/`travelInFluid` overrides do not exist in 1.21.5. Query trace changes accordingly. | Travel in air/water, swimming, flying, speed, affected, failure and mutation cases. |

### Required follow-ups for the pass-2 rewrites (Rust/harness side)

The Java compile block is green for these files, but the harnesses/Rust fixtures
still reflect 26.3 schemas in several places.  These are follow-ups for the
agents owning `tools/` and `crates/` (this pass intentionally did not edit them):

* `VanillaBlockStateModelOracle`: 1.21.5 has no z rotation; update
  `tools/test_blockstate_model_parity.py` corpus/schema to two rotations or
  expect rows with non-zero `z` to be ignored/rejected by the 1.21.5 codec, and
  align the Rust `blockstate_model_fixture`.
* `VanillaModelResolutionOracle`/`VanillaModelChoiceOracle`: output shape is
  unchanged, so existing harnesses can run directly once Rust changes are in;
  verify `translucent` is always false in 1.21.5.
* `VanillaModelBakingOracle`: `tools/test_model_baking_parity.py` and
  `test_blockstate_transform_parity.py` still generate z transforms and expect
  `matrices`/`shade` direction; update the Rust bake fixture to `rotations` and
  boolean `shade`, and stop generating unsupported z blockstate transforms.
* `VanillaSpriteAnimationOracle`: `tools/test_sprite_animation_parity.py` and
  the Rust `sprite_animation_fixture` still emit/expect 7-field samples with
  `dirty`/`needs_draw`; update to the 5-field 1.21.5 ticker sample or add those
  as Rust-only state.
* `VanillaTextDisplayRenderOracle`: harness comparison uses pose/quads; verify
  Rust `text_display.rs`/`text_display_render_fixture` against 1.21.5 background
  z=0 and glyph depth/order produced by direct `Font.drawInBatch` (26.3
  `prepareBackground` used -0.01). The JSON `modes` key is no longer emitted.
* `VanillaSituationalMusicOracle`: `crates/horizon-client/src/music.rs` and
  `situational_music_fixture` still read 26.3 environment attributes and
  `BackgroundMusic.select`; port to 1.21.5 `BiomeSpecialEffects`/
  `Minecraft.getSituationalMusic` semantics (including weighted-list selection
  with the fixture's seeded level random) and update the harness scope text.
* `VanillaAudioAttributesOracle`: `music.rs`/`ambience.rs` and
  `audio_attributes_fixture`/`test_audio_attributes_parity.py` still expect
  26.3 attribute fields; update the Rust fixture and harness to the new
  `background/volume/loop/mood/addition` schema.
* `VanillaEntityMoveOracle`: `world_probe`/`entity_move_fixture` and
  `test_entity_move_parity.py` expect removed trace queries and `original`
  history lines; port to the 1.21.5 `block-after-fall`/flattened-batch schema.
* `VanillaPlayerTravelOracle`: `player_travel_fixture` and
  `test_player_travel_parity.py` expect `should-fluid`/`base` traces; port to
  the 1.21.5 `move`/fluid/air branch trace and 0-query
  `isAffectedByFluids` behavior.

## Pass-3 rewrites (8 files, this pass)

All 8 compile standalone under the audit command and were run by hand with
synthetic fixtures (classpath = named client+server jars + libraries + jsr305;
container/oracle commands serialized with `flock`).  Each replaces 26.3-only
APIs with real 1.21.5 calls and, where the schema had to change, documents the
new shape in its header and below.

| Oracle | 1.21.5 rewrite (real calls / schema) | Runtime smoke result |
|---|---|---|
| `VanillaWorldOptionsOracle` | Encodes and decodes the real `ServerboundChangeDifficultyPacket.STREAM_CODEC` (one byte difficulty id) and `ServerboundLockDifficultyPacket.STREAM_CODEC` (boolean), checking the decoded value; writes payload hex lines as before.  `SetGameRule`/`GameRuleValues` (and `Registries.GAME_RULE`) do not exist in 1.21.5 and are rejected with `IllegalArgumentException`. | 6 cases (`difficulty 0..3`, `lock false/true`) produced `00 01 02 03 00 01`. |
| `VanillaGeometryOracle` | Real 1.21.5 `VoxelShape`/`Shapes`/`AABB`/`Vec3`/`Mth`/`BlockGetter`/`Entity.collide` calls.  Dropped/moved 26.3 extensions: no `betweenCornersInDirection` (`closed` positions only), void `BlockStepVisitor` (`sweep <count>` only, no completed flag), float `Mth.sin/cos`, no `Vec3.rotateClockwise90/rotation()/isFinite`, no `Direction.axisStepOrder`, no `AABB.nextDeflated` or `AABB.distanceToSqr(AABB)`, and `CubeVoxelShape` built via reflection (protected constructor). | 25-line corpus exercising all retained commands (including `step-motion` via Unsafe-allocated stand-in level/entity, 65,536-row `trig-table`, joins/optimize, grid/query/many/motion, traversal/sweep, box/vec/rotation/floor-height) -> 66,107 output lines, no errors. |
| `VanillaBlockTransformerOracle` | Drives real 1.21.5 paths: `AxeItem.evaluateNewBlockState` (via reflection; uses `AxeItem.STRIPPABLES`, `WeatheringCopper.getPrevious`, `HoneycombItem.WAX_OFF_BY_BLOCK`, plays `AXE_STRIP`/`AXE_SCRAPE`/`AXE_WAX_OFF` and events 3005/3004), `HoneycombItem.useOn` (`WAXABLES`, event 3003), `HoeItem.useOn` (`TILLABLES`), `ShovelItem.useOn` (`FLATTENABLES`, lit campfire douse 1009).  New 5-field line `channel TAB state TAB sound TAB level-event TAB set-flags` (or `none`); honeycomb is no longer state-only. | `dump` wrote 27,914 states.  10 cases covered strip/scrape/wax_off/wax/till (up/down/blocked above)/flatten/campfire_dowse/none with expected sounds/events/flags (11). |
| `VanillaSteppedInterpolationOracle` | Real 1.21.5 `InterpolationHandler` on a real `ArmorStand` (attached handler, `setInterpolationLength`, `Entity.moveOrInterpolateTo` -> `interpolateTo`, `interpolate`, `hasActiveInterpolation`, `cancel`).  Input keeps `case`, `move L`, `move N`, `tick`; `move S` (26.3 `PositionPath`/`PositionStep`) is rejected.  Output keeps `what x y z yRot xRot` raw-hex shape (`what` = `c`/`i`/`t`/`n`/`s`; no `k`). | `case 3` linear target/retarget/rotation-only/snap and `case 0` snap produced the expected `c/i/t/n/s` values; `tick` after completion cancels and leaves the last target. |
| `VanillaContainerScreenOracle` | Real 1.21.5 `AbstractContainerScreen.mouseClicked(double,double,int)`/`mouseReleased(double,double,int)`/`getHoveredSlot`/5-arg `hasClickedOutside`/`slotClicked(..., ClickType)`; fixture button ids map 1->left(0), 3->right(1), 2->middle(2); output still `click <slot> <1.21.5 button> <ClickType>`.  Creates a hidden GLFW window for `InputConstants.isKeyDown` so non-Shift cases work; event modifier field ignored; `lastClickSlot` cleared per event to model no double-click.  **Shift-via-GLFW limitation:** Shift cannot be synthesized headlessly, and a display/Xvfb is required for the physical key lookup. | 4 JSONL cases over chest and inventory/recipe-book screens: slot left press -> `click 7 0 PICKUP`, outside right press -> `click -999 1 THROW`, creative middle press -> `click 7 2 CLONE`, point/hasClickedOutside with book visible/hovered; releases correctly skipped by `skipNextRelease`. |
| `VanillaEnvironmentOracle` | Loads the 1.21.5 vanilla data pack into `DIMENSION_TYPE`/`BIOME`; prints flat JSON scalar keys `dimension.*` (`DimensionType` constants, `timeOfDay(ticks)`, `moonPhase(ticks)`), `effects.*` (`DimensionSpecialEffects.forType` sky/cloud/ground/lightmap/fog/sunrise), and `biome.*` (`Biome` temperature/precipitation/colors + visual `BiomeSpecialEffects` fields, grass modifier, ambient particle type/probability; audio fields omitted because `VanillaAudioAttributesOracle` covers them).  `rain`/`thunder` are validated but unused by 1.21.5 static data. | 3 cases (overworld plains, the_nether crimson_forest, the_end the_end) produced full JSON rows from the real data pack.  Uses `DimensionSpecialEffects`, which is in `client.jar` (not `server-game.jar`). |
| `VanillaDataFixOracle` | Reduced 1.21.5 world-upgrade oracle: no 26.3 `FileFixerUpper` folder fixes; `level.dat` uses `DataFixTypes.LEVEL.updateToCurrentVersion` plus nested `Player`/`WorldGenSettings` as `LevelStorageSource.readLevelDataTagFixed` does; chunks use `ChunkStorage.injectDatafixingContext` (dimension + generator type read from level.dat) and `DataFixTypes.CHUNK.update` (with the 1493 pre-step, no legacy structures.dat handler); entities/poi use `ENTITY_CHUNK`/`POI_CHUNK` (`-1`/`1945` defaults); handles 1.21.5 root/DIM-1/DIM1 + `dimensions/<ns>/<path>` layout, `playerdata/advancements/stats`, and the 1.21.5 saved-data types.  Band mode accepts targets <= 1.21.5 DataVersion 4325 only. | Synthetic 1.21.4 (DataVersion 4189) world with level.dat, chunk/entities/poi regions, playerdata, advancements, stats and scoreboard upgraded to 4325: every file has DataVersion 4325, level `Player` gained `equipment`, chunk gained `blending_data`; band 4200 produced DataVersion 4200 files; target 9999 rejected. |
| `VanillaCollisionContextOracle` | Real 1.21.5 factories `empty()`, `of(entity)`, `of(entity,boolean)` (boolean = can-stand-on-fluid predicate), `placementContext(entity|null)`; real powder-snow, `LiquidBlock` and scaffolding `getCollisionShape`; `isAbove` and five-fluid `canStandOnFluid` matrices.  Unsupported 26.3 modes (`position`, `with_*`, `with_falling`, `emptyWithFluidCollisions`) are rejected; output context line drops `alwaysCollideWithFluid` (`context descending placement entity held`); liquid shape index ignored; `walkable_tag`/`feet` traced lazily through a stand-in `EntityType`; item stacks set the 1.21.5 `ItemStack.item` `Item` field. | 150 JSONL rows over all supported modes, powder (fall/tag/boots/descending/failure), liquid (water/lava/levels/stand/failure), scaffolding (distance/bottom/water/descending), air registry and above/fluid matrices -> 1,671 output lines; expected `context`/trace/shape/cache/above/fluid lines; trace failure injected `shape error`. |

### Required follow-ups for the pass-3 rewrites (Rust/harness side)

These are for the agents owning `tools/` and `crates/`; pass 3 intentionally did
not edit them.

* `VanillaWorldOptionsOracle`: `tools/test_world_options_parity.py` still
  generates 18 cases including the 12 26.3 `set`/`values` (game-rule) cases and
  expects 18 lines; reduce `cases()` to the 6 `difficulty`/`lock` cases and
  `expected_lines=6`, and remove the `set`/`values` branches from
  `crates/horizon-client/examples/probe/world_options_fixture.rs` (or keep the
  game-rule codec tests as Rust-only unit tests; 1.21.5 has no such packets).
  The hex-line encoding (payload without packet-id) is unchanged.
* `VanillaGeometryOracle`: update `tools/test_geometry_parity.py` and the Rust
  `geometry_parity` bin / `crates/horizon-core/src/geometry/*` to the reduced
  1.21.5 schema: drop `direction` lines from block/box iteration, `sweep` no
  longer prints the completion flag, `rotation` no longer prints `clockwise`/
  `rotation` and `trig` uses float `Mth.sin/cos`, `vec` flags lose the
  `isFinite` slot and the `order` line is gone, `box` loses `next` and the
  second distance term.  The 26.3-only commands/extensions should not be
  generated in the 1.21.5 gate (keep them only as Rust-only extensions or drop).
* `VanillaBlockTransformerOracle`: `tools/test_block_transformer_parity.py`
  currently scans `data/minecraft/block_transformer/*.json` and parses the old
  10-column result; that registry is absent in 1.21.5.  Rewrite the corpus to
  derive cases from the static 1.21.5 maps (`AxeItem.STRIPPABLES`,
  `WeatheringCopper`, `HoneycombItem.WAXABLES`, `HoeItem.TILLABLES`,
  `ShovelItem.FLATTENABLES`, campfire) and compare the new 5-field line
  (`channel`, state, sound, level-event, set-flags) or `none`; port
  `crates/horizon-client/src/block_transform.rs` and
  `examples/probe/block_transform_fixture.rs` from the 26.3 data-driven
  registry to the 1.21.5 static interaction rules and sound/event/flags.
* `VanillaSteppedInterpolationOracle`: `tools/test_stepped_interpolation_parity.py`
  still emits 26.3 `move S` stepped paths and interval-phase knockback cases;
  drop `move S`, update the description/expected semantics to 1.21.5
  `InterpolationHandler` (default/step length set on the handler, linear
  `Mth.lerp`/`rotLerp`, retarget resets `previousTickPosition`/rotation and
  length, `cancel` on inactive tick), and add rotation-only/retarget/cancel
  coverage.  Port `crates/horizon-world/src/stepped_interpolation.rs` and
  `world_probe stepped_interpolation_fixture` from 26.3
  `SteppedInterpolationHandler`/`PositionPath` to 1.21.5 `InterpolationHandler`
  math.
* `VanillaContainerScreenOracle`: document/ensure the 1.21.5 harness only
  generates non-Shift events (`ev[4]==0`) or drives real GLFW input, because
  1.21.5 reads physical Shift through GLFW; update the scope text and add the
  display/Xvfb requirement for the hidden window.  Rust
  `container_screen.rs`/`container_screen_probe` currently models 26.3
  Shift-from-event behavior; port it to 1.21.5 (event has no Shift, button
  mapping and `ClickType` names/output 0/1/2 already match the oracle).  The
  oracle deterministically clears `lastClickSlot` (no double-click), so keep
  the Rust no-double-click model.
* `VanillaEnvironmentOracle`: `tools/test_environment_render_parity.py` still
  compiles/runs with `jars['server']` (server-game.jar has no
  `DimensionSpecialEffects`) and compares 26.3 attribute keys; switch it to
  `jars['client']` (or both named jars) and the new flat `dimension.*`/
  `effects.*`/`biome.*` JSON keys.  Port `environment.rs`/`fog.rs` and
  `environment_fixture` from 26.3 `EnvironmentAttributeSystem` to these 1.21.5
  data sources (or split fog/sky tests); the audio subset stays in
  `VanillaAudioAttributesOracle`.
* `VanillaDataFixOracle`: restrict `tools/test_datafix_parity.py` fixtures to
  1.21.5-representable worlds/versions and targets (<= DataVersion 4325; 1.18+
  chunks without legacy `structures.dat`) and compare the 1.21.5 layout
  (`playerdata/advancements/stats`, no 26.3-only saved-data types, no
  FileFixerUpper stage).  `crates/horizon-world/src/datafix/` and the
  `datafix_world` probe must target DataVersion 4325 and drop 26.x-only fixes/
  file-fixer behavior; generated 26.x sample worlds from `datafix_worlds.py`
  cannot be used for 1.21.5 targets.
* `VanillaCollisionContextOracle`: the five harnesses
  (`test_collision_context_parity.py`, `test_contextual_collision_parity.py`,
  `test_liquid_collision_parity.py`, `test_powder_snow_collision_parity.py`,
  `test_scaffolding_collision_parity.py`) and Rust
  `collision_context_fixture`/`collision_context.rs`/`liquid_collision.rs`/
  `powder_snow_collision.rs`/`block_collision*.rs` still use 26.3 modes
  (`position`, `with_*`, `with_falling`) and the `always` fluid-collision flag;
  replace with 1.21.5 modes (`player_stand`/`marker_stand`/`falling_stand` for
  `of(entity,true)`), drop `alwaysCollideWithFluid` from the context line, drop
  the liquid-shape index (use real LiquidBlock `canStandOnFluid`), and update
  the registry/contextual 27,914-state corpus and powder trace expectations to
  the 1.21.5 lazy tag/boots order.

## Remaining failures (24 files, all RETIRED)

After pass 3, 24 files fail the standalone javac audit: 22 `own-source` and the
same 2 `both` helper pairs (`VanillaBreakingModelOracle` +
`VanillaSectionMeshOracle`; `VanillaChatScreenOracle` +
`VanillaPackScreenOracle`).  `VanillaModelBakingOracle` moved out in pass 2 and
the 8 pass-3 rewrites moved out in pass 3.  Every remaining file carries a
`RETIRED 1.21.5:` header at the top with the reason and concrete replacement
plan; no file was deleted.  They must stay excluded from the 1.21.5 parity gate
until their replacement oracles and Rust/harness fixtures are built.

The group spans two kinds of gaps: 1.21.5-missing 26.3 features/tooling
(Cushion, FloatLog, FluidBox, FrameLimiter, InlineObject, Restitution,
WorldBorder, etc.) and renderer/model/UI/pipeline oracles tied to 26.3
render-state extraction, `renderpearl`, `model.dispatch`/sprite packages or
`SubmitNodeCollector`.  All 24 are listed below with their gap, harness/Rust
dependencies and replacement plan.

### Retired oracles (24): gap, dependencies and 1.21.5 replacement plans

| Oracle | 1.21.5 gap / reason | Harness & Rust dependencies | Concrete 1.21.5 replacement plan |
|---|---|---|---|
| `VanillaBlockEntityAnimOracle` | No `extractRenderState`/`client.renderer.blockentity.state`; no `client.model.object.*`, `ClockManager`, `EnvironmentAttributeSystem`, `Level.RespawnData` or 26.3 `Player`/`Level` constructors. | `tools/test_block_entity_anim_parity.py` (`block_entity_anim_fixture`), Rust `horizon-client-render/src/block_entity_anim.rs`. | Retire; write a 1.21.5 ticking-only oracle driving real `BlockEntityTicker`s/block-entity fields and level callbacks, split by block family; keep render-state derivation in Rust unit tests or a new renderer oracle. |
| `VanillaBlockEntityRenderOracle` | No `SubmitNodeCollector`, `extractRenderState`, `rendertype.RenderType`, `UvMapping`, `SpriteGetter`/`SpriteId`, `ItemStackTemplate`, `CameraRenderState` or `client.model.object.*`; old renderers use `BlockEntityRenderer.render(..., PoseStack, MultiBufferSource, int, int)`. | `tools/test_block_entity_render_parity.py` (`block_entity_render_fixture`), Rust `horizon-client-render/src/block_entity_render.rs`. | Retire; capture vertices/text/items from a recording `MultiBufferSource` around the 1.21.5 renderers and redesign the Rust fixture; substantial redesign required. |
| `VanillaBreakingModelOracle` | Needs 26.3 `BlockModelFeatureRenderer`/`QuadInstance`/`ChunkSectionLayer`/sheeted decal/`renderer.feature`/sprite/`block.dispatch`; also 38 errors in helper `VanillaSectionMeshOracle` (`both`). | `tools/test_breaking_model_parity.py`, Rust `breaking.rs`, `mesher.rs`, `models/catalog.rs`. | Retire with `VanillaSectionMeshOracle`; if breaking decals survive the backport, write a standalone 1.21.5 oracle around `ModelBlockRenderer`/`SheetedDecalTextureGenerator` and a recording `VertexConsumer`. |
| `VanillaCameraOracle` | No `ClientAvatarState`, `GameRenderState`, `CameraRenderState`, `Camera.alignWithEntity`/`setEntity`/`position`/`forwardVector`/`upVector`/`leftVector`/`xRot` or `Attributes.CAMERA_DISTANCE`; FOV/bob are private or old-signature. | `tools/test_camera_parity.py` (`camera_probe`), Rust `crates/horizon-client-render/src/camera.rs`. | Retire 25k-case 26.3 corpus; optional smaller 1.21.5 oracle around `Camera.setup/tick`, `GameRenderer.getProjectionMatrix(float)`, `AbstractClientPlayer.getFieldOfViewModifier(boolean,float)` and reflected private `bobHurt`/`bobView` with a new fixture schema. |
| `VanillaChatScreenOracle` | No `client.input` (`CharacterEvent`/`KeyEvent`/`MouseButtonEvent`), `GuiGraphicsExtractor`, `Hud`, `ActiveTextCollector`, `TextAlignment`, `ChatAbilities`, `server.permissions`, `renderpearl`; also 19 errors in helper `VanillaPackScreenOracle` (`both`). | `tools/test_chat_screen_parity.py` (`chat_screen_fixture`), Rust `game/chat.rs`, `horizon-client-render/src/chat.rs`. | Retire; rebuild a 1.21.5 input-only oracle over `ChatScreen.keyPressed(int,int,int)`/`mouseClicked(double,double,int)`/`mouseScrolled(...)` with the client command tree and a separate small `GuiGraphics` render-capture oracle, using `EditBox`/`CommandSuggestions`; decouple from `VanillaPackScreenOracle` stubs. |
| `VanillaCushionPlacementOracle` | No `Cushion` entity or `world.level.blockscan` `BlockMatcher`/`Continuation`/`BlockStateConsumer` in 1.21.5. | `tools/test_cushion_placement_parity.py` (`cushion_placement_probe`), Rust `cushion.rs`, `game/cushions.rs` (and `horizon-core` geometry). | Retire; if cushions remain a Horizon backport, test placement/support with a Horizon-side unit fixture against independent expected values rather than a 1.21.5 vanilla oracle. |
| `VanillaFirstPersonOracle` | No `FirstPersonHandsAndItems`, `SwingAnimation`, `itemUsed(InteractionHand)` or 26.3 `LocalPlayer` constructor/state; 1.21.5 uses `ItemInHandRenderer` and old LivingEntity/player swing fields. | `tools/test_first_person_parity.py` (`first_person_probe`), Rust `first_person.rs`, `camera.rs`. | Retire; focused 1.21.5 `ItemInHandRenderer`/swing oracle recording pose/hand state and a new fixture schema. |
| `VanillaFloatLogOracle` | No `densityfunction.op` package, `UnaryFunction`/`LogSampler`, `SamplerContext`/`DensityBuffer`/`DensityVolume`; `DensityFunctions.Mapped.Type` has no `LOG`. | `tools/test_float_log_parity.py` (Rust `horizon-float-log-parity`). | Retire from 1.21.5 jar parity; if the log density op is retained as a 26.3 backport, test it with an independent Rust reference/unit test and do not claim 1.21.5 jar parity. |
| `VanillaFluidBoxOracle` | No `vehicle.boat` package, `Entity.getFluidInteractionBox` or `AbstractBoat.modifyPassengerFluidInteractionBox`; boats use `rideHeight`/`getPassengerAttachmentPoint`/`getSinglePassengerXOffset`/`isUnderWater`. | `tools/test_fluid_box_parity.py` (`fluid_box_fixture`), Rust `horizon-world/src/fluid_box.rs`. | Retire; replace with a 1.21.5 boat passenger attachment/riding geometry oracle driving the real `AbstractBoat` methods. |
| `VanillaFrameLimiterOracle` | No 1.21.5 `FramerateLimiter.limitDisplayFPS`; JDK 21 cannot compile `java.lang.classfile` for the clock-rewrite fixture; 1.21.5 has `FramerateLimitTracker` and `RenderSystem.limitDisplayFPS` (GLFW timers). | `tools/test_frame_limiter_parity.py` (`frame_limiter_probe`), Rust `horizon-client-input/src/window.rs`. | Retire; cover the smooth limiter algorithm with Rust unit tests; optional separate 1.21.5 `FramerateLimitTracker` policy oracle using real option/mock state (no bytecode clock rewrite). |
| `VanillaGallerySelectionOracle` | No 26.3 `block.dispatch`, `resources.model.geometry/cuboid/sprite`, `ModelBaker` sprites, `StrictJsonParser` or dispatch material baker. | `tools/test_native_client.py` gallery scene; Rust `models/`/`mesher` gallery selection. | Retire; rebuild a 1.21.5 gallery selection oracle with `BlockStateModelLoader` + `BlockModel` + `ModelDiscovery` and adjust expected model signatures/selection totals. |
| `VanillaHudOracle` | No `Hud`, `GuiGraphicsExtractor`, `renderpearl` `RenderPipeline`, `client.gui.contextualbar` or `entity.animal.equine`; 1.21.5 `Gui` renders through `GuiGraphics`. | `tools/test_hud_parity.py` (`hud_fixture`), Rust `horizon-client-render/src/hud*`, `extras_hud.rs`. | Retire 630-line oracle; split into small 1.21.5 `Gui`/`GuiGraphics` recording oracles (hotbar, chat, boss bar, titles, sidebar) using a real `GuiGraphics` capture and update `hud_fixture`. |
| `VanillaInlineObjectOracle` | No `AtlasGlyphProvider`, `GlyphSource`, `TextRenderable`, `EffectGlyph`, `BakedSheetGlyph`, `Font.Provider`, `GlyphInfo.simple` or inline-object component/contents API (26.3 feature). | `tools/test_inline_object_parity.py` (`inline_object_fixture`), Rust `hud.rs`. | Retire from 1.21.5 gate; Rust-only unit test if Horizon implements inline objects, otherwise drop the feature test. |
| `VanillaItemModelOracle` | No `resources.model.sprite/geometry/cuboid`, `StrictJsonParser`, `ItemOwner`, `DiscardableLoader`, 26.3 `BakedQuad`, `BakingContext` or `SubmitNodeCollector`; 1.21.5 uses older item-model/ModelBakery/sprite types. | `tools/test_item_model_parity.py` (`item_model_fixture`), Rust `horizon-assets/src/item_model*`. | Retire 463-line 26.3 pipeline oracle; rebuild targeted 1.21.5 decode/resolve/bake oracles using the real 1.21.5 `BlockModel`/`FaceBakery` helpers and `ItemStackRenderState` APIs. |
| `VanillaLoomScreenOracle` | No `LoomScreen.extractBackground`/`CrafterScreen` extraction, `GuiGraphicsExtractor`, `RenderPipeline`, `SpriteId`, `CursorType` or 26.3 `BannerFlagModel` package (`client.model.BannerFlagModel`); screens render via `GuiGraphics`. | `tools/test_screen_layout_parity.py` (`screen_layout_fixture`), Rust screen modules. | Retire; rebuild a 1.21.5 `GuiGraphics` screen-render capture oracle for `LoomScreen`/`CrafterScreen` if layout parity is retained and update the fixture schema. |
| `VanillaPackScreenOracle` | No `GuiGraphicsExtractor`, renderpearl/`RenderPipeline`, `CursorType`, `ActiveTextCollector`, `TextAlignment` or `client.input`; `PackSelectionScreen` is in `client.gui.screens.packs` and uses `GuiGraphics`/old widgets. Also blocks `VanillaChatScreenOracle` through shared stubs (`both`). | `tools/test_pack_screen_parity.py` (`pack_screen_fixture`), `test_chat_screen_parity.py` (helper), Rust `pack_screen.rs`/fixture. | Retire; rebuild 1.21.5 pack-screen oracle with real `PackSelectionScreen` and `GuiGraphics` capture; relocate/replace `StubGui`/`Capture`/`NoTextInput`/`NoSound`/`NoKeyboard` so ChatScreen can rebuild independently. |
| `VanillaParticleProvidersOracle` | No `BlockStateModelSet`, `resources.model.sprite`/`Material`, `ItemOwner`, `ItemStackTemplate`, jspecify annotations or `SpellParticleOption`/`GeyserParticleOptions`; 1.21.5 has older `ParticleEngine`/`ParticleProvider`/`SpriteSet`. | `tools/test_particle_providers_parity.py` (`particle_providers_probe`), Rust `horizon-client-render/src/particles.rs`. | Retire; if required, write a 1.21.5 particle-provider oracle over the 1.21.5 particle types using `ParticleEngine`/`ParticleProvider`/`SpriteSet` and update the probe. |
| `VanillaRecipeBookScreenOracle` | No `RecipeBookComponent.extractRenderState`/`GhostSlots.extractRenderState`, `GuiGraphicsExtractor`, `RenderPipeline`, `TextInputManager` or `CursorType`; 1.21.5 uses `render(GuiGraphics,int,int,float)` and old tooltip paths. | `tools/test_recipe_book_render_parity.py` (`recipe_book_render_fixture`), Rust `recipe_book_screen.rs`. | Retire; rebuild a smaller 1.21.5 oracle around `RecipeBookComponent.render(GuiGraphics,...)` and a small `GuiGraphics` capture if recipe-book parity is retained. |
| `VanillaRestitutionOracle` | No `Entity.restituteMovementAfterCollisions`, `Block.getBounceRestitution`, `BlockTags.SUPPRESSES_BOUNCE`, `GameEvent.BOUNCE`, `Entity.syncPosition` or bounce callbacks; 1.21.5 hard-codes `SlimeBlock`/`BedBlock.updateEntityMovementAfterFallOn` and fall damage. | `tools/test_restitution_parity.py` (`restitution_fixture`), Rust `horizon-world/src/movement_restitution.rs`. | Retire; if bounce parity is needed, write a block-level 1.21.5 oracle driving real `SlimeBlock`/`BedBlock.updateEntityMovementAfterFallOn` and `Entity` movement/fall restoration, and update the Rust fixture. |
| `VanillaSceneMotionOracle` | No `MoveSimulationType`, `world.level.gamerules` registry, `server.waypoints`/`world.waypoints`, `world.attribute`, `ClientboundLevelParticlesPacket.RandomizationType` or 26.3 `ServerPlayer`/`LivingEntity` tick helpers. | `tools/test_native_scene_motion.py` (`scene_motion_probe`), Rust client movement/combat modules. | Retire 511-line coupled fixture; keep focused 1.21.5 `LivingFall`, rewritten `EntityMove`/`PlayerTravel` and attribute/health oracles and add narrow server-tick oracles only for remaining gaps; update the probe separately. |
| `VanillaSectionMeshOracle` | No 26.3 `SectionCompiler`-style model/geometry pipeline (`QuadInstance`, `ChunkSectionLayer`, `CardinalLighting`, `FluidStateModelSet`, `resources.model.geometry`, `StrictJsonParser`); helper for `VanillaBreakingModelOracle`. | `tools/test_section_mesh_parity.py` (`section_mesh_fixture`), `test_breaking_model_parity.py`, Rust `mesher.rs`, `models/catalog.rs`. | Retire 354-line helper; build a standalone 1.21.5 section-mesh oracle around 1.21.5 `SectionCompiler`/`ModelBlockRenderer`/`FluidRenderer` and a recording `VertexConsumer` (no shared helper with BreakingModel). |
| `VanillaTabListOracle` | authlib 6.0.58 has no `com.mojang.authlib.services`/`response.discovery`; no `renderpearl`/`GuiGraphicsExtractor`/`Hud`, no `world.scores.TeamColor` (1.21.5 has `client.color.item.TeamColor`); `PlayerTabOverlay` renders via `GuiGraphics`. | `tools/test_tab_list_parity.py` (`tab_list_fixture`, `skin_image_fixture`), Rust `tab_list.rs`. | Retire; rebuild a smaller 1.21.5 oracle around `PlayerTabOverlay.getNameForDisplay`/`render(GuiGraphics,...)` and `PlayerInfo`/`PlayerSkin` without authlib discovery services if player-list parity is required, and update fixtures. |
| `VanillaTranslucencyOracle` | No `renderpearl.api.pipeline.IndexType`, `chunk.TranslucencyPointOfView`, `CompactVectorArray`, `writeSortedIndexBuffer` or 26.3 `VertexSorting`; 1.21.5 only has `SectionRenderDispatcher$TranslucencyPointOfView` and old `VertexSorting`/buffer sorting. | `tools/test_translucency_parity.py` (`translucency_fixture`), Rust `gfx/translucency.rs`. | Retire; if sorting parity is required, write a smaller 1.21.5 oracle around the actual `SectionRenderDispatcher`/`VertexSorting` entry points reachable headlessly and update the fixture. |
| `VanillaWorldBorderRenderOracle` | No 26.3 `WorldBorderRenderer.extract/prepare/prepareDynamicTransforms`, `DynamicGpuData`, `GuiGraphicsExtractor`/`Hud` or renderpearl buffer classes; 1.21.5 `WorldBorderRenderer.render(WorldBorder,Vec3,double,double)` uses `GpuBuffer`/auto-storage index buffers. | `tools/test_world_border_render_parity.py` (`world_border_render_fixture`), Rust `border_render.rs`. | Retire; replace with a headless 1.21.5 `WorldBorder` math/size/lerp/color oracle and only add GPU-buffer capture if a real device/mocking strategy is available; update fixture. |

### Audit limitations and follow-ups

* The audit is a **compile-only** standalone javac check plus the 8 pass-3
  runtime smoke tests and the 10 pass-2 smoke tests listed above (the 13 pass-1
  rewrites are compile-only re-confirmed; pass-2 runtime smoke was not rerun in
  pass 3).  It does not establish full runtime behavior or run any
  `tools/test_*_parity.py` harness, and did not run Rust/cargo (other agents
  own those concurrently).
* `VanillaBreakingModelOracle` and `VanillaChatScreenOracle` remain `both`
  failures because of helper classes in `VanillaSectionMeshOracle.java` and
  `VanillaPackScreenOracle.java`; both helpers are themselves retired with
  headers.  Rebuilding or removing those helpers from the 1.21.5 gate will
  change the classification/compile state of the dependent files.
* `VanillaContainerScreenOracle` needs a display/GLFW hidden window for 1.21.5's
  physical Shift lookup and cannot synthesize Shift headlessly; only non-Shift
  fixture cases are meaningful.  `VanillaEnvironmentOracle` needs
  `client.jar` on the runtime classpath for `DimensionSpecialEffects`.
* No oracle files were deleted and no 26.3 behavior was stubbed or replaced
  with invented expected values.  Retired files remain in place and must be
  excluded from the 1.21.5 gate (or replaced by the smaller 1.21.5 oracles
  described above) until their Rust/harness counterparts are ported.
