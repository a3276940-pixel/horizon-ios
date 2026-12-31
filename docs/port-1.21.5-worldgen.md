# World generation on 1.21.5

Horizon's generator is a port of 26.3's. 1.21.5's world generation data and code differ, and a
world must generate as vanilla 1.21.5 generates it (the user's world was made by a 1.21.5 Fabric
server: new chunks next to old ones must match). Horizon never targeted 1.21.x before (its history
starts on 26.3), so 1.21.5's code that 26.x removed has to be written from 1.21.5's classes.

## What differs

Class diff of the named jars (`classes-1.21.5.json` vs `classes-26.3.json`, per package: classes
same / changed / only 26.3 / only 1.21.5):

| package | same | changed | 26.3 only | 1.21.5 only |
|---|---|---|---|---|
| levelgen | 28 | 34 | 9 | 96 (`DensityFunctions$*`, `SurfaceRules$*`) |
| levelgen/densityfunction (+ op, generator) | | | 119 | |
| levelgen/material (+ condition, rule) | 1 | | 41 | 2 |
| levelgen/feature | 1 | 57 | 22 | 24 |
| levelgen/feature/configurations | | | | 41 |
| levelgen/placement | 2 | 19 | 5 | 2 |
| levelgen/carver | 2 | 3 | 2 | 8 |
| levelgen/structure/structures | 70 | 58 | 2 | |
| levelgen/structure/templatesystem | 16 | 23 | 5 | 2 |
| world/level/biome | 13 | 39 | | 6 |

Data (`data/minecraft/worldgen`, same-named files): every biome, noise and noise settings differ,
31 of 35 density functions, 143 of 258 placed features, 36 of 40 processor lists, 8 of 34
structures. 1.21.5 has `configured_carver` and `configured_feature` (26.3 `carver`, `feature`)
with a `config` object, surface rules inline in noise settings (26.3: `material_rule` and
`material_condition` registries) and block state providers inline (26.3: `block_state_provider`).

Two kinds of difference:

- **Codec only**: block states `{Name, Properties}` (26.3 `"id"` or `{id, properties}`),
  density functions `argument`/`argument1`/`argument2` (26.3 `input`/`left`/`right`),
  `y_clamped_gradient` `from_y`/`to_y`, noises `firstOctave` + `amplitudes` (26.3 `base_octave`,
  `octave_count`, `amplitude_modifiers` and a precomputed `base_amplitude`), biome colours as
  ints (26.3 `"#rrggbb"`), structure spawn `minCount`/`maxCount` (26.3 `count`), placement
  `random_offset` `xz_spread`/`y_spread` (26.3 `x`/`y`/`z`), `matching_blocks` `blocks`,
  `would_survive` states. These can be written in 26.3's forms by horizon-prepare, as long as
  26.3's code computes the same from them; Rust also has native decoders for these 1.21.5
  shapes and keeps dual-shape acceptance of prepared 26.3 aliases for game bundles (verified
  by worldgen parity below).
- **Algorithm**: 1.21.5 feature types 26.x removed or reshaped (`random_patch`, `flower`,
  `seagrass`, `kelp`, `sea_pickle`, `twisting_vines`, `weeping_vines`,
  `nether_forest_vegetation`, `glowstone_blob`, `basalt_columns`, `basalt_pillar`,
  `desert_well`, `sculk_patch`, `ice_spike`, `forest_rock`, `dripstone_cluster`; trees with
  `dirt_provider`/`force_dirt` where 26.3 has `below_trunk_provider`), placement modifiers, and
  the changed methods of the shared classes. Example: 1.21.5's `random_patch` draws offsets
  `nextInt(xz+1) - nextInt(xz+1)`; 26.3's replacement (`count` + `random_offset` with a
  trapezoid) draws `min + nextInt(a) + nextInt(b)`, different numbers from the same random.
  These need 1.21.5's code in Rust.

## Plan

1. **The generator loads 1.21.5's data**: horizon-prepare writes the bundle (`worldgen/*.json`)
   in 26.3's forms where the meaning is the same, and keeps 1.21.5's own forms (new decoders)
   where it is not. The worlds open; `chunkgen_bench` and the game load the bundle.
2. **The chunk oracle on 1.21.5** (`VanillaChunkGenerationOracle`, `test_chunk_generation_parity.py`
   and the stage harnesses: noise, density, material surface, carving, decoration, structures):
   compile against 1.21.5's API.
3. **Area by area, against the oracle**: terrain (density functions, aquifers, ore veins), surface
   rules, carvers, biomes, features and placements (the 1.21.5-only types first), structures.

## Tools

- `tools/worldgen_diff.py 1.21.5/data/minecraft/worldgen 26.3/...`: structural differences of
  same-named files, by type.
- `tools/worldgen_types.py DIR`: every `type`/`predicate_type`/`processor_type` by field.

## Status (2026-10-31 baseline; later updates below)

- **Terrain data (2026-10-31 baseline: 26.3's data; native 1.21.5 switch now largely
  complete)**: baseline horizon-prepare (`worldgen1215/mod.rs`) took noises, density
  functions, noise settings, material rules and conditions and carvers from 26.3's
  `server-game.jar` (sha1 cc396445..., at `.local/minecraft/26.3/jars/`), with 26.x's biomes
  (sulfur_caves, dappled_forest) dropped from `biome_is` and their blocks (sulfur, cinnabar) made
  air. The carvers get 1.21.5's `replaceable` tag (26.x carves all but `#uncarvable`) and the
  nether's a `cave_air` flag (NetherWorldCarver fills with cave air); Horizon builds each
  dimension's carvable blocks from them (`CarveRule`). Update (2026-12-25): the terrain data
  source is now native 1.21.5 (see "Native 1.21.5 terrain data switch" below):
  horizon-prepare reads 60 noises, 35 density functions, 7 noise settings (inline surface
  rules) and 4 configured carvers from the pinned 1.21.5 named jars, with empty
  rules/conditions bundles; the 26.3 reference-jar path is removed. Native 1.21.5 decoder
  support is verified by worldgen parity (all 35 density functions/noise settings
  accepted), and the prepared 26.3 fallback keeps exact 1.21.5 double constant patches.
- **Features are 1.21.5's** (`worldgen1215/features.rs`): `config` unwrapped, `{Name}` states as
  `{id}`, the `*_state_provider` types renamed, `{firstOctave, amplitudes}` noises as 26.3's legacy
  normalization, `random_offset` as `offset`, tree `dirt_provider`/`force_dirt` as a rule-based
  `below_trunk_provider`, lakes moved 8 blocks (1.21.5 builds from the origin, 26.3 around it),
  `alter_ground` limited to dirt, forest rocks, ice spikes and dripstone as 26.3's general types
  with 1.21.5's checks as predicates. 1.21.5-only types are Rust ports of 1.21.5's classes
  (`features_1215.rs`: seagrass, kelp, sea pickles, coral tree/claw/mushroom, twisting and weeping
  vines, nether forest vegetation, glowstone, basalt columns and pillars, desert wells;
  `random_patch`/`flower`/`no_bonemeal_flower` in `feature_graph`). Shared types changed back to
  1.21.5's code: simple-block double plants (air above only), large dripstone (radius to 60,
  unclamped wind), root systems (no surface check), underwater magma (water/air test), sculk
  patches (catalyst and shriekers), place-on-ground (no heightmap test), rotated providers (a
  random axis). Nether fungi and roots survive on 1.21.5's blocks (`survival.rs`).
- **Compared with vanilla 1.21.5** (seed 12345, chunks 100..111 of a frozen world, see below):
  overworld 99.954% of 14.2 M blocks equal, nether 99.996%, end 99.999%. Nearly all of the rest
  depends on the order chunks are decorated (Horizon against itself with the phases reversed
  differs by 21 k blocks of the same kinds: ore blobs, sand/gravel disks across chunk borders).
  Order-independent differences: overworld 166 blocks (61 grass/dirt at a lake edge, 25 single
  water blocks on aquifer surfaces at y=16, a dripstone cluster at a chunk border, a few
  others), nether 18 (gravel/magma), end 0. Update (2026-12-25): the preliminary-surface,
  prepared-constant, Blender, EndIsland, WeirdScaledSampler and aquifer fixes below were made
  after this frozen-world comparison and target those residuals; the focused terrain-only
  chunk comparison now reports 0 differences across 27 chunks/20 biomes (see below).
- **Noise precision** (2026-12-23): 26.x samples Perlin noise in float, 1.21.5 in double. The new
  verified 1.21.5 double-precision module `crates/horizon-core/src/noise/v1215/` implements
  1.21.5's `ImprovedNoise`, `PerlinNoise`, `NormalNoise` (`NoiseParameters`), `SimplexNoise`,
  `PerlinSimplexNoise`, `BlendedNoise`, `PerlinNoise.wrap`, `Mth.floor`/`lfloor` wrap semantics
  and `NoiseUtils.biasTowardsExtreme` in f64. The old 26.3-style f32 module
  (`horizon-core::noise`) remains temporarily for other callers while density/worldgen migrate.
  The rewritten 1.21.5 noise oracle/harness is
  `mods/horizon/src/test/java/dev/horizonlab/parity/VanillaNoiseOracle.java`,
  `tools/test_noise_parity.py` (fast-profile build) and `crates/horizon-core/src/bin/noise_parity.rs`:
  verified against both 1.21.5 JARs; report at `.local/rust-noise-parity/report.json`;
  `test_noise_parity.py` now reports exactly 6,230 commands / 6,230 matching output lines per
  jar from all 60 native jar noise definitions, output sha256
  `967352ce5deaa0f2fa11bbe1d8f811fcba8c179ce81694801a401441b05fe95e`, report sha256
  `edb3aa031d33f3442b75edd6f3220a4046af139625653b8953c58d2625afb6fa` (the earlier
  6,266/6,266 run with 64 prepared 26.3 entries, output sha `7d8336da…`, 7.2s, is
  historical); 12/12 `noise::v1215` unit tests pass. Scope: wrap
  specials, ImprovedNoise,
  PerlinNoise modern/legacy, SimplexNoise, PerlinSimplexNoise, NormalNoise from all 60 jar noise
  definitions + synthetics, BlendedNoise, bias. The aquifer and surface differences above fit the
  float/double difference; the noise state providers (flower patterns) also compare noise in
  double in 1.21.5.

### Density/worldgen double widening (Stage 1 verified)

Research findings:

- Prepared 26.3 noise JSON maps to 1.21.5 `(firstOctave, amplitudes)` for all 64 prepared
  entries; `base_amplitude` is 26.3 normalization compensation and is ignored.
- Prepared 26.3 density/settings values are not bit-exact to native 1.21.5 double data
  (float-shortened constants), and several 26.3 rewrites diverge semantically from 1.21.5:
  EndIsland main term blockX/8 vs block coords; preliminary surface scan + 4-corner bilinear;
  weird_scaled_sampler vs interval_select; aquifer exclusion/preliminary surface; ore veins;
  cache marker lifetimes; lerp expansion.
- Native 1.21.5 worldgen JSON exists in the named server jar
  (`data/minecraft/worldgen/{noise,noise_settings,density_function}`).

Stage 1 is complete and verified: `horizon-core::density/**` widened to f64 using
`noise::v1215`; `horizon-world/src/worldgen/**` callers, buffers and tests widened
(terrain, aquifer, blending, surface, material, state providers, climate, biome
temperature, placement, cave, generator, `decode_noise`); `horizon-client-render/src/biome.rs`
info noise switched to v1215. Float boundaries are kept where 1.21.5 keeps them: spline f32;
`Climate` `quantizeCoord`/sampler cast f32; state provider scale/threshold/slow-coordinate
f32; `EndIsland` inner f32 + `-0.9F` threshold; `BlendingData`/`Blender`/`Aquifer`/
`Beardifier`/`Surface` double; `Mth.floor`/`lfloor`; Java long round clay bands.

Verified 2026-12-23T20:57:55Z: `cargo check --profile fast -p horizon-core -p horizon-world
--all-targets` passed; `cargo test --profile fast -p horizon-core --lib` 141 passed / 0
failed / 3 ignored; `cargo test --profile fast -p horizon-world --lib -- --test-threads=1`
428 passed / 0 failed / 2 ignored; `horizon-client-render --lib --tests` check passed.
Current verified test counts (2026-12-25, final): `horizon-core --lib` 152 passed / 0
failed / 3 ignored; `horizon-core --tests` 8 passed (`carving_bounds` 2,
`density_world_fields` 6); `horizon-world --lib -- --test-threads=1` 483 passed / 0 failed
/ 2 ignored (485 run; the earlier 477 was before the 6 new `ruined_portal`/`block_age`
regression tests; `material_rule_specialization` updated to 1.21.5
TemperatureHelperCondition/LazyYCondition cached semantics; new
`native_final_density_includes_the_beardifier` and
`height_queries_use_the_preliminary_surface_for_aquifers`); `horizon-prepare --lib` 69
passed; `material_rule_specialization` integration 5 passed; `material_stage` 2,
`carving_stage` 1 and `carver_generation` 3 passed (all 0 failed). Python unittests
(final): `tests.test_terrain_parity` 2 OK; `python3 -m unittest discover -s tests -p
'test_*worldgen*.py'` Ran 13 OK; `-p 'test_material_*.py'` Ran 16 OK;
`tests.test_noise_parity` 2 OK. Earlier counts (141/428, 146/450/67 and 3
material_stage+carving_stage) are historical. The 6 new regression tests (4
`ruined_portal`, 2 `block_age`) are included in the 483 count.

Update (2026-12-25): the follow-ups listed here are closed. Prepared 26.3 JSON constants
that originated as Java float literals are patched at runtime (`Pipeline::new`) and in
prepare (`worldgen1215/mod.rs`) to their exact 1.21.5 doubles (deep-dark `-0.225F`/`0.9F`,
ore-vein thresholds `0.4F`/`0.6F`/`-0.3F`/`0.08F`/`0.7F`, offset, ridges folded and others;
exact values below). Blender uses `Mth.length(int,int)`'s float overload
`(float)Math.sqrt(lengthSquared((double)(float)x,(double)(float)z))` for height/biome
blending and the double 3-arg overload for density blending (`blending.rs`; 4 oracle-derived
tests). EndIsland implements 1.21.5's full main+outer composition with NaN-propagating
clamp/Mth semantics and threshold `!(noise < -0.9F-promoted)` (`OuterOnly` is kept for
prepared 26.3 graphs). Preliminary surface is 1.21.5's quart-snapped scan and 4-corner lerp
(14,364/14,364 oracle values), and `density_parity.rs`/`worldgen_parity.rs` are migrated and
verified (below). Native 1.21.5 terrain decoder/data is verified for decoding and parity,
and the game/prepare bundle now uses it as primary source with the prepared-26.3 fallback
retained (below).

### Density parity harness (1.21.5, verified 2026-12-25)

`VanillaDensityOracle.java`, `tools/test_density_parity.py` and
`crates/horizon-core/src/bin/density_parity.rs` run on 1.21.5 classes and the f64-v1215
core. Verified 2026-12-25: **6,669 input commands (31 resets), 10,607 matching output lines
per jar**, output sha
`dfbffc05a2991bb1124fc7426953674c02daba00e5aa354736b8b1ee06a58117` (confirmed final
sweep), report `.local/rust-density-parity/report.json`. Earlier 6,693 commands / 10,631
lines runs (output sha `5d8aa5ae…`, 7.3s) are historical (60 native noises instead of 64
prepared 26.3 entries). Earlier run breakdown: 1,122 `info`, 3,699 `query`, 423 `volume`,
84 `weird_scaled_sampler`, 8 `end_islands`, 25 `shifted3`, etc.
Gaps closed: weird_scaled_sampler type_1/type_2; direct full end_islands main+outer (found
and fixed a NaN clamping divergence in `EndIslandSampler`); arbitrary Y-shifted
shifted_noise via `shifted3`; declared metadata via `declared_range` for constants/NaNs/
signed zeros, Mapped conservative ranges, Clamp raw bounds, BlendDensity ±inf, RangeChoice,
BlendAlpha/BlendOffset/BeardifierMarker, Noise/Shift/ShiftedNoise/WeirdScaledSampler/
BlendedNoise, legacy substitutions and spline Multipoint bounds; scalar/bulk Ap2 semantics
(MUL zero shortcut, strict MIN/MAX shortcuts using mapped bounds, bulk per-index right
evaluation, UnaryOp min/max java_min/max, RangeChoice bulk order, ShiftA literal 0.0 Y,
1.21.5 Marker nodes); the spline oracle uses vanilla `Multipoint.create` reflectively;
top-level NaN constant spline accepted. `Beardifier::new(..., None)` now matches 1.21.5's
no-affected-box constructor (computes all supplied pieces/junctions/kernels, bulk fills
full volume; `Some(bounds)` remains the internal chunk-generator optimization envelope);
the density parity fixture constructs `None` and 24 Beardifier fixtures match.
`horizon-core/tests` added: short/tail buffer contracts, raw `MarkerKind::Interpolated`
pass-through vs explicit interpolation, Beardifier None/unbounded and bulk-vs-scalar tests;
horizon-core lib is 152 passed/0 failed/3 ignored (confirmed final). Remaining documented
exclusions/bounded contracts: 26.3-only nodes (round/floor/ceil/truncate, pow, generic
gradient tiling/slice, interval_select, distance_to_point, find_top_surface,
sub/div/negate, standalone lerp, end_outer_islands/OuterOnly; prepared compatibility);
generic cache lifetimes/26.3 cache counts vs worldgen parity axes/marker metadata; the
Interval API cannot represent NaN/inverted bounds (declared metadata bypasses; NaN/inverted
coordinate splines metadata-only; unsorted/dup/NaN spline points are compared); nonempty
old-world Blender/WorldFields provider values outside density parity (horizon-core
`density_world_fields` tests + `test_blending_parity`); raw interpolated markers
pass-through (explicit nodes roots only); short/tail/error-side writes bounded Rust
contracts unit-tested (differential exact-sized buffers). Earlier 26.3-era counts (4,169
commands / 6,289 matching lines) are historical.

### Worldgen parity harness (native 1.21.5 JSON, verified 2026-12-25)

`tools/test_worldgen_parity.py` and its oracle/probe were migrated to native 1.21.5 JSON.
Verified 2026-12-25: **17,526 commands, 1,297,681 matching output lines per jar**, with the
client and server jars producing the same output SHA-256
`664e1eab4b1b2efd50496355fa53921f122cbcf3bd8c91f35c3b69767b6a03ed`; report
`.local/rust-worldgen-parity/report.json` (final verification pass: pass, output sha
`664e1eab…`, report sha256
`59594c9d821e1a50edcbcae3e9dbeca1d811837cfcacec7dea7e97c716ed1b5e`, 1m26s). Coverage:
60 jar noises + 2 synthetic, 35 jar
density functions + 45 synthetic, 7 settings, 191 block tags and 1,104 block identifiers;
commands by family: noise 2,009, density_function 329, quantize 4,116, index 245,
climate_parameter 25, climate_point 183, noise_settings 271, settings_create 182, tag_entry
32, tag_file 226, tags 200, tag_registry 1, aquifer 9,136, noise_aquifer 379, registry 24,
router 168; noise_aquifer injects failures 3 per field 0..5. Migrated from 26.3 shapes:
`firstOctave`/`amplitudes` and unbounded amplitudes; 1.21.5 density aliases/types
(`argument`/`argument1`/`argument2`, `from_y`/`to_y`, shifted_noise, weird_scaled_sampler
type_1/type_2, old_blended_noise, end_islands full, inline NoiseParameters holders
codec-only); 4-field NoiseSettings codec; 15-field router selecting 8 fields with
initial_density_without_jaggedness relabelled chunk_surface_level; fixed six-child climate
RTree index; chunk-scoped noise_aquifer sizes/chunk-aligned ±30M origins; f64 bit outputs
everywhere. Rust decoders keep dual-shape acceptance of prepared 26.3 aliases for game
bundles. `test_worldgen_parity.py` was re-run after the aquifer changes and still matches
1,297,681 lines per jar (final verification pass, 1m26s). Its unit-test corpus in
`tests/test_worldgen_parity.py` had 3 stale corpus-expectation tests after the 1.21.5
corpus migration; they are updated to 1.21.5 invariants (corpus count 593 with edge tokens
`2147483648`, `1e999`, `-1e999`, `1e-999` and native noise fixture; index ordering
assertion now at commands[2] empty entries after command[1] 40 duplicates; settings count
447 and four-field `noise_settings {"min_y":16.9999999999999999999,"height":16,
"size_horizontal":1,"size_vertical":2}`), and `python3 -m unittest discover -s tests -p
'test_*worldgen*.py'` is Ran 13 OK.

### Native terrain parity harness rewrite (1.21.5, verified 2026-12-25)

`tools/test_terrain_parity.py`, `crates/horizon-world/examples/probe/terrain_fixture.rs`
and `VanillaTerrainOracle.java` are rewritten to native-shaped 1.21.5 fixtures and verified.

- **Corpus (`tools/test_terrain_parity.py`)**: fixtures now carry the full 15-field 1.21.5
  `NoiseRouter`, `noise_size_horizontal`/`noise_size_vertical` and `ore_veins_enabled`;
  `native_aquifers` mirrors `overrides.rs` (`surface_level: 0.0`, exact deep-dark
  exclusion `min(sub(-0.22499999403953552, erosion), max(sub(depth,
  0.8999999761581421), 0.0))`); synthetic scenarios and structure-kind fixtures migrated
  to native router fields (`argument1`/`argument2`, `initial_density_without_jaggedness`
  gradient / `add(0.390625, beardifier)`, `cache_once`, `beardifier`); row counts are
  unchanged (real 7 settings: 42+48+14+10=114; fake 1-setting unit test 66).
  `tests/test_terrain_parity.py` 2 tests OK.
- **Probe (`terrain_fixture.rs`)**: state motion/no-leaves comes from exported facts
  fields [5]/[6] (all 27,914 states have 7 entries; native jar tags lack the old motion
  tags); reconstructs settings and calls production `overrides::adapt_native_settings`
  (beardifier wrap + aquifer synthesis); decodes vein roots before
  `resolve_interpolated_markers(cell_width, cell_height)`; compiles the router via
  `router.compile`; uses chunk-scoped `NoiseBasedAquifer::new_chunk` with
  `ScanPreliminary` (quart cache, scan > 0.390625, `i32::MAX` fallback) replacing
  `SurfaceLevel`; builds `OreVeinifier` when `ore_veins_enabled`; always attaches
  Beardifier (empty if no structure); fills via `fill_noise_cells_with_veinifier` cell
  traversal.
- **Oracle (`VanillaTerrainOracle.java`)**: `normalizedRouter` always emits the canonical
  15-field router preserving native barrier/fluid/lava/initial_density/vein fields (plus
  `chunk_surface_level` alias fallback); fixture reads `noise_size_horizontal`/
  `noise_size_vertical` into `NoiseSettings.create` and `ore_veins_enabled` into
  `NoiseGeneratorSettings`; `NoiseChunk` handles beardifier wrap/markers/cell sizes.
- **Verified results**: `server: 7,948,872 terrain-fill output lines match Rust` and
  `client: 7,948,872 ...` (both jars), `Scoped terrain-fill parity passed`; report
  `.local/rust-terrain-parity/report.json`: 114 fixtures, 200 fill_calls, 61
  noise_aquifer_fixtures, 24 structure_density_fixtures, 27,914 block_states, 191
  block_tag_files; output sha256
  `022a8b0e5a7638b704177772529cbdd89b3032abfc7b698b90a6ca06a7c4b047`; report sha256
  `2e976136411dbe7652e700c7b130bb5626dd0473cc1b5b36d42a266609c56390`; 78s final rerun
  (130s historical); source/fixture hashes current at run. Older 7,950,873 lines / 35,723
  block states wording is historical. 1.21.5 `ore_veins_enabled` native settings (overworld,
  amplified, large_biomes) now exercise the Rust `OreVeinifier` in this harness too (not
  just synthetic/other harnesses).

### Terrain divergence fixes (2026-12-25)

- **Blender**: `Mth.length(int,int)` uses the float overload
  `(float)Math.sqrt(lengthSquared((double)(float)x,(double)(float)z))` for height/biome
  blending, and the double 3-arg overload for density blending (`blending.rs`; 4
  oracle-derived tests).
- **EndIsland**: full 1.21.5 main+outer composition, NaN-propagating clamp/Mth semantics,
  threshold `!(noise < -0.9F-promoted)`; legacy `OuterOnly` is retained for prepared 26.3
  graphs.
- **WeirdScaledSampler**: core node and mappers.
- **Preliminary surface**: `NoiseChunk.preliminarySurfaceLevel` quart snap (`x & ~3`),
  per-quart-column cache, y from minY+height down to minY inclusive step
  cellHeight=`size_vertical*4`, threshold `> 0.390625`, else `i32::MAX`; surface rules
  `Context.getMinSurfaceLevel` uses 4 corner 16-block cell values,
  `Mth.lerp2((x&15)/16.0F,(z&15)/16.0F,...)`, `Mth.floor`, wrapping `+surfaceDepth-8`, with
  a shared per-chunk scanner for aquifer/carving/material; native-form settings use
  `initial_density_without_jaggedness`, prepared 26.3 bundles extract `find_top_surface`
  density (right `-0.390625`) and `cell_height`; dimensions with constant 0
  `chunk_surface_level` yield `i32::MAX`. Java 1.21.5 oracle matches 14,364/14,364 values;
  tests in `generator.rs`/`material_condition.rs`.
- **Aquifer**: `NoiseBasedAquifer::new_chunk` 1.21.5 chunk-scoped grid (chunk±1 cell,
  `floorDiv` minY/12..), no eager preliminary-surface precompute, no above-surface skip;
  `status()` unpacks the stored 26-bit `BlockPos` and recomputes the cache index/cell
  (26-bit boundary/reindex behavior and outside-grid errors) like 1.21.5
  `getAquiferStatus`; Java oracle matches 3,437/3,437 lines including 1,960 boundary
  errors; the existing `new(volume,..)` is retained for worldgen parity fixtures.
- **Prepared 26.3 constants**: patched at runtime (`Pipeline::new`) and in prepare
  (`worldgen1215/mod.rs`) to exact 1.21.5 doubles: deep-dark
  `-0.22499999403953552`/`0.8999999761581421`; offset `-0.5037500262260437`;
  ridges_folded `-0.6666666666666666`/`-0.3333333333333333`;
  spaghetti_2d_thickness_modulator `-0.35000000000000003`; noodle `-0.07500000000000001`;
  entrances `-0.011499999999999996`; ore_vein `0.4000000059604645`,
  `-0.4000000059604645`, `0.6000000238418579`, `-0.30000001192092896`,
  `0.07999999821186066`, `0.699999988079071`; ore-vein inclusive y bounds: iron outer
  max_exclusive -8→-7, copper 50→51 (inner clamps unchanged).
- **Focused chunk generation (final, after mark-ordering fix)**:
  `test_chunk_generation_parity.py --phase terrain --terrain-only --seed 12345 --sites 2
  --radius 1 --dimension overworld` exact summary: **27 chunks, differing chunks 0 (blocks
  0, biome cells 0, block entities 0)**, `Differences: 0 chunks, 0 blocks, 0 biome cells, 0
  block entities` (vanilla 11s, both sides 22s). The earlier final run's 13
  postprocessing-mark-only differing chunks are historical (see "Postprocessing-mark
  ordering fix" below).

### Postprocessing-mark ordering fix (2026-12-25)

Root cause: vanilla `WorldCarver.carveEllipsoid`/`carveBlock` visits cells chronologically
(x asc, z asc, y desc per ellipsoid call) and checks stale
`aquifer.shouldScheduleFluidUpdate()` after carved lava at/below lava level
(`min_y+8=-56`), so postprocessing-mark sets/order depend on carve call chronology and
`foundSurface` per `(ellipsoid call, column)` (set on grass/mycelium before the
replaceable check). Horizon previously applied a union mask in packed column order with
one `found_surface` per mask run, causing 25 missing marks in chunk (1,-1), 42 extra in
chunk (0,-1), and 13 postprocessing-mark-only differing chunks in the focused run.

Fix: `CarverOutput::begin_column` hook called per visited local column in
`carve_ellipsoid_with_budget`; `CarvingMask` records first-set cells in ordered
per-(ellipsoid,column) groups (`CarvingOrderColumn`/`ordered_columns()`);
`apply_carving_mask_shared` replays `ordered_columns()` when present (bare/synthetic masks
keep the packed column path for the material-stage harness); `found_surface` is reset per
ordered group and grass/mycelium observed before the uncarvable check; the nether branch
is unchanged. `material_stage_fixture` copies the generated mask into a bare mask for its
oracle emulation; the `carving_stage` test is updated. Verified: focused command
`python3 tools/test_chunk_generation_parity.py --phase terrain --terrain-only --seed 12345
--sites 2 --radius 1 --dimension overworld` -> **27 chunks, differing chunks 0 (blocks 0,
biome cells 0, block entities 0)**, `Differences: 0 chunks, 0 blocks, 0 biome cells, 0
block entities` (vanilla 11s, both sides 22s). `material_stage` functional output
4,290,763 lines/jar (an earlier run's stale source hash came from concurrent edits; final
verification reruns clean). `carving_stage` 1 passed + `carver_generation` 3 passed.

### Native 1.21.5 terrain data switch (2026-12-25)

The terrain data source switch is largely complete. `horizon-prepare`
(`crates/horizon-prepare/src/worldgen1215/mod.rs`, `lib.rs`) now reads all worldgen
terrain data from the pinned 1.21.5 named server/client jars: native **60 noises**, **35
density functions**, **7 noise settings** (inline `surface_rule`, `aquifers_enabled`,
`ore_veins_enabled`, native 15-field router, native `spawn_target`, four-field noise
sizes), empty `rules.json`/`conditions.json` (`{}`), and converts the 4 native
`configured_carver` definitions to the prepared `CarverCatalog` form (hard-coded 1.21.5
cave/nether/canyon constants). The 26.3 reference-jar path (`REFERENCE_VERSION`/
`open_reference`) is removed; `translate` only converts carvers and
features/placed_features.

Runtime keeps the prepared-26.3 fallback: `overrides::adapt_native_settings` translates
native inline `surface_rule` into the rules map, synthesizes the native aquifer config
(exact deep-dark constants `-0.22499999403953552`, `0.8999999761581421`; placeholder
`surface_level: 0.0`) or omits aquifers when disabled, and no longer re-inserts prepared
26.3 ore-vein material rules. Runtime `rules`/`conditions` empty bundles load; all 7
native settings load/`Pipeline::new` test added.

- **Native `final_density` Beardifier wrap**: native 1.21.5 `noise_router.final_density`
  omits the Beardifier add that vanilla 1.21.5 `NoiseChunk` applies
  (`DensityFunctions.add(router.finalDensity(), BeardifierMarker.INSTANCE)`), while the
  old prepared 26.3 `final_density` included `add(..., beardifier)`.
  `crates/horizon-world/src/worldgen/overrides.rs::adapt_native_setting` now wraps native
  `final_density` in `minecraft:add(..., {"type":"minecraft:beardifier"})`. This fixed
  the focused terrain regression (seed 12345 site 114,-303, trial-chamber beardifier at
  chunk (118,-303): 1061 blocks deepslate vs water/air across 6 chunks). Unit test
  `native_final_density_includes_the_beardifier`.
- **Aquifer `SurfaceLevel` in `Pipeline::noise_column`**: `generator.rs::noise_column`
  now substitutes the native aquifer `SurfaceLevel` placeholder `0.0` with a fresh
  `PreliminarySurfaceSampler` (same as chunk generation), fixing latent
  height-query/base-height/base-column aquifer surface levels for structures; no other
  `self.aquifer` use exists besides `generate` and `noise_column`. Unit test
  `height_queries_use_the_preliminary_surface_for_aquifers`.
- **Verified focused terrain after the fix**: `overworld-12345-terrain`: 3 sites, 27
  chunks, differing chunks 0 (blocks 0, biome cells 0, block entities 0); nether and end
  likewise 0 diffs each → `Compared 81 chunks across 22 biomes and 0 structure sites`, 0
  differences; prepared-26.3 fallback chunk dump at 114,-303 byte-identical before/after.
  New unit tests `native_final_density_includes_the_beardifier`,
  `height_queries_use_the_preliminary_surface_for_aquifers`;
  `horizon-world --lib -- --test-threads=1` 483 passed / 0 failed / 2 ignored (485 run;
  earlier 477 before the 6 new `ruined_portal`/`block_age` regression tests);
  `horizon-core` unchanged 152 passed / 0 failed / 3 ignored; `horizon-prepare` 69 passed.

- **`OreVeinifier` port** (`crates/horizon-world/src/worldgen/ore_veinifier.rs` + the
  `TerrainVeinifier` hook in `terrain.rs`, `fill_noise_cells_with_veinifier`/
  `fill_noise_with_veinifier`): exact 1.21.5 constants (`0.4000000059604645`,
  `0.699999988079071`, richness `0.10000000149011612..0.30000001192092896`, threshold
  `0.6000000238418579`, gap `-0.30000001192092896`, raw chance `0.02f`), copper `[0,50]`
  / iron `[-60,-8]` inclusive, copper_ore/raw_copper_block/granite and
  deepslate_iron_ore/raw_iron_block/tuff, exact toggle→bounds/edge roundoff→draw #1→ridged
  →draw #2→gap→draw #3 order/short-circuits, NaN toggle→iron. Pipeline decodes
  `vein_toggle`/`vein_ridged`/`vein_gap` when `ore_veins_enabled`, compiles with the shared
  compiler/context, and applies the veinifier for **any default-block base** (positive
  density OR aquifer `computeSubstance == None` pressure-solid) but not fluid/air aquifer
  results; the legacy solid-run shortcut is disabled when the veinifier is active; 17 unit
  tests.
- **Native interpolated markers**: `DensityGraph::resolve_interpolated_markers` rewrites
  `MarkerKind::Interpolated` (`{"type":"interpolated","argument":...}`) to explicit
  `GraphNode::Interpolated { xz: cell_width, y: cell_height }` in `Pipeline::new` using
  `4*size_horizontal`/`4*size_vertical`; raw density parity/defaults preserved; explicit
  prepared nodes unchanged.
- **`spawn_target` mapping**: native keys temperature→`RouterField::Temperature`,
  humidity→Vegetation, continentalness→Continents, erosion→Erosion, weirdness→Ridges;
  depth fixed target 0 (`Option<sampler>`), offset quantized and added squared
  (`Mkt.square`-equivalent wrapping long) to fitness; prepared 26.3 density-id path
  retained. `spawn_finder.rs` tests added; manual fast oracle/probe origin check matched
  10/10 seeds.
- **Output version**: `OUTPUT_VERSION` **5**, prepared output 18059 files, digest
  `8766ffb5bad4a120b0b7b8fba1c73f7c2ee28065289132697e038210682afaba` appended to
  `crates/horizon-prepare/output-versions.txt` (block_tags prepared bundle regenerated at
  302 tags per current repo compat_tags); `python3 tools/prepare_output.py check` exits 0.
  Earlier `OUTPUT_VERSION` 4 (18059 files, digest
  `a76cefd65d53a2992e8bdf3770f8b91416b017795863b2b7369571b0a595ce73`) is historical; the
  earlier candidate-stage plan items (1)-(6) recorded here are now done.
- **Verified results**: focused native terrain parity 15 overworld + 4 nether + 4 end
  chunks 0 diffs; documented focused command (27 chunks/20 biomes) 0 diffs after the
  carving/mark-ordering fix; focused terrain after the Beardifier-wrap/`noise_column`
  fix: `overworld-12345-terrain` 3 sites, 27 chunks, differing chunks 0 (blocks 0, biome
  cells 0, block entities 0), nether and end likewise 0 diffs each → `Compared 81 chunks
  across 22 biomes and 0 structure sites`, 0 differences; prepared-26.3 fallback chunk
  dump at 114,-303 byte-identical before/after; worldgen parity 17,526
  commands/1,297,681 lines per jar unchanged; `test_noise_parity.py` exact 6,230 commands /
  6,230 matching lines per jar, output sha256
  `967352ce5deaa0f2fa11bbe1d8f811fcba8c179ce81694801a401441b05fe95e` (60 native noises
  instead of 64 prepared 26.3 entries); `test_density_parity.py` now 6,669 commands (31
  resets)/ 10,607 lines per jar, output sha
  `dfbffc05a2991bb1124fc7426953674c02daba00e5aa354736b8b1ee06a58117` (confirmed final
  sweep); material-stage 4,290,763 lines both sides; spawn origins 10/10 (final
  `test_world_spawn_parity.py --origins-only --random 0`: `Origins: 10/10 seeds match
  (column x z, chunk x z) in 8s`); native terrain
  parity harness rewrite verified (`server: 7,948,872 terrain-fill output lines match Rust`,
  `client: 7,948,872 ...`, `Scoped terrain-fill parity passed`; 114 fixtures, 200
  fill_calls; output sha256 `022a8b0e…`, report sha256 `2e976136…`, 78s final rerun
  (130s historical); see "Native terrain parity harness rewrite" above). Native
  `ore_veins_enabled` settings (overworld,
  amplified, large_biomes) now exercise the Rust `OreVeinifier` in the terrain harness
  too. All 22 required worldgen-family `report.json` were regenerated with
  current sources/fixtures in the FINAL 2026-12-29 refresh after source freeze
  (terrain, worldgen, noise, density plus the other 18: feature-graph,
  feature-region, tree-feature, simple-block, state-provider, block-survival,
  entity-fluid, entity-fluid-tick, registered-entity-fluid, fluid-flow,
  worldgen-random, biome-temperature, material-condition, material-surface,
  material-rule-library, material-extension, material-stage, carving-geometry;
  C1 optional entity-particles also PASS, present 1/1). Earlier 2026-12-27
  shared-queue run (Batch 3a C2-C11, Batch 3b D1-D4, Batch 3c E1-E4) reran all
  18 report harnesses PASS and regenerated them from then-current
  sources/fixtures; exact measured counts/hashes in `phase4-verify.md` Batch
  3a/3b/3c sections. Earlier Batch 4 datapack sweeps PASS: tall F1 568s and
  biome F2 172s, each 4 cases x 4 chunks, differing chunks 0; optional default
  F3 skipped with `SKIP_DEFAULT=1` (not a pass). Initial `batch5` run rc=1
  reported `total stale fixtures: 16` from `rust-tree-feature-parity` fixture
  keys stored as bare filenames while the files existed and hash-matched in
  `.local/rust-tree-feature-parity/`; root cause was `fixture_hashes` emitting
  `path.name` instead of repo-relative keys. Fixed in
  `tools/test_tree_feature_parity.py` (`fixture_hashes` ->
  `base.source_hashes(paths)`; sha256 `36c022ecfe7f...`). Earlier post-fix
  refresh (2026-12-27 queue2 `heavy-queue/run2-20261227-071650`, now superseded
  by the 2026-12-29 final refresh): worldgen-refresh-3a run `20261227-112342`
  rc0 194s; 3b run `20261227-112656` rc0 225s (D2 tree-feature 139s; 8,364
  fixtures, 1,018,320 lines/jar match Rust, report sha256
  `1901a32fcc75b2f282ada69c48c1abc6532c657203a116758f3b7e119c2a4a28`, 57436 B,
  sources 442 stale_s=0, fixtures 16 stale_f=0, rust_out `d768a6920f84`,
  report mtime 2026-12-27 11:29:55 +0300); 3c run `20261227-113041` rc0 406s;
  terrain rc0 23s (7,948,872 lines/jar match Rust, report sha256
  `8df808f404bb14b29b563d56052fd03065f20aa654d2b4db221c3cfa3e00b516`, 55197 B,
  mtime 11:37:50 +0300); worldgen rc0 101s (17,526 commands / 1,297,681
  lines/jar, report sha256
  `282559a5afb1d032b6a9a86461f6151d4f722c86d70036f245ef384a552f6a4b`, 127456 B,
  mtime 11:39:31 +0300). That 2026-12-27 run refreshed its
  20 horizon-world-dependent reports 11:23:47-11:39:31 +0300 and passed batch5 rc0
  1s at 2026-12-27T08:39:31-32Z (battery 91%; log
  `phase4-logs/report-check-20261227-113931.log`, sha256
  `d329b7d469fa75a7691d8591c143c0a6ae745ad0eac29de272193e2d9a271378`, 6097 B):
  `expected present 22/22, missing: none`; `optional extra present 1/1`;
  `total stale sources: 0`; `total stale fixtures: 0`; `ALL REPORTS CURRENT`;
  no STALE/ERROR. Its Batch 4 post-fix datapack refresh PASSED (run
  `20261227-114026`, log `phase4-logs/batch4-post-fix-20261227-084026.log`,
  started 08:40:26Z `SKIP_DEFAULT=1` battery 92%): tall F1 rc0 563s battery
  93%, biome F2 rc0 155s battery 94% (each 4242-terrain/12345-full/4242-full:
  4 chunks, differing chunks 0, blocks 0, biome cells 0, block entities 0);
  optional default F3 SKIPPED `SKIP_DEFAULT=1` (not a pass); `Batch 4
  finished: all steps passed`. Those 2026-12-27 numbers are historical.

  FINAL sweep state (2026-12-29 refresh after source freeze,
  `/home/carl/horizon-1.21.5-data/heavy-queue/final-refresh-20261229-115805`,
  2026-12-29 11:58:05Z-12:26:29Z = 14:58:05-15:26:29 MSK): 3a rc0 268s, 3b rc0
  220s, 3c rc0 402s (E3 state-provider 82,277,718 lines/jar match; report
  sha256 `66612c4c56371ff14e24580edb707e2b4ac7eb36c053fc40e4438b2388a3e7ec`,
  60521 B, sources 447, fixtures 18, rust_out
  `ece37afacda8d5331db7d0d4ef9121f0089ba26065b5ae4623a12c5668326c37`,
  requested_samples 25,053,898, block_states 27,914); terrain rc0 23s; worldgen
  rc0 98s; batch5 rc0 1s at 15:14:56 MSK (log
  `/home/carl/horizon-1.21.5-data/phase4-logs/report-check-20261229-151456.log`):
  `expected present 22/22, missing: none`; `optional extra present 1/1`;
  `total stale sources: 0`; `total stale fixtures: 0`; `ALL REPORTS CURRENT`.
  Key final report hashes from the report-check/step logs:
  `rust-worldgen-parity` `b3941c3e959c` (127456 B, sources 658, fixtures 7,
  stale 0/0, rust_out `664e1eab4b1b`, 17,526 commands, 1,297,681 refs matched
  both); `rust-tree-feature-parity`
  `1901a32fcc75b2f282ada69c48c1abc6532c657203a116758f3b7e119c2a4a28` (57436 B,
  sources 442, fixtures 16, rust_out
  `d768a6920f8433ef97c6b285c37d1ccd517a1043acb06a2181a36362523cecda`, 8,364
  fixtures, 1,018,320 refs matched); `rust-state-provider-parity` above
  (82,277,718 refs matched); `rust-terrain-parity` `8df808f404bb` (55197 B,
  rust_out `022a8b0e5a76`, 114 fixtures, 7,948,872 refs matched);
  `rust-noise-parity` `edb3aa031d33` (13473 B, rust_out `967352ce5dea`, 6,230
  refs matched); `rust-feature-graph-parity` `b209b7a2767a` (55350 B, rust_out
  `fe9d20839f0f`, 700,443 refs matched); `rust-feature-region-parity`
  `4c2897718efc` (58435 B, rust_out `22791f5a8f7f`, 29,146,722 refs matched);
  `rust-simple-block-parity` `951120b39e22` (57950 B, rust_out `cf195ee950e1`,
  8,278,160 refs matched); `rust-block-survival-parity` `c6e197f1ac7e`
  (56692 B, rust_out `3aa36d27432f`, 28,812,050 refs matched);
  `rust-entity-particles-parity` `8cf7d4e67a55` (2304 B, out `ec34f2d90372`,
  9,240 matched lines, 5 libm tolerated). All 22 lines are in the 2026-12-29
  report-check log. Final Batch 4 (`SKIP_DEFAULT=1`): tall F1 rc0 543s (start
  15:14:57 MSK), biome F2 rc0 149s (start 15:24:00 MSK), each 4 chunks
  differing chunks 0, blocks 0, biome cells 0, block entities 0; optional
  default F3 SKIPPED `SKIP_DEFAULT=1` (not a pass); log
  `/home/carl/horizon-1.21.5-data/heavy-queue/final-refresh-20261229-115805/batch4.log`
  (`Batch 4 finished: all steps passed`). Final validation context: full
  workspace `cargo test --profile fast --workspace --lib --bins --tests
  --no-fail-fast` PASS rc=0 1382s, all targets green (log
  `/home/carl/horizon-1.21.5-data/heavy-queue/p1-final-20261229-083235/rust-workspace.log`);
  Python unittest discovery 673 tests, 1 failure + 17 errors + 1 skipped = 18
  documented environment waivers (17 missing `.github/workflows/*.yml` + 1
  missing `.git` metadata), after fixing 16 stale test/fixture drifts across 12
  files (54 pure-Python tests pass; log `.../python-unittest.log`). Policy:
  disk gate lowered to 10 GiB per user (10,485,760 KB; earlier runs
  used 15 GiB); scheduler policy gate-before-job, no mid-run kill; battery hysteresis
  unchanged (initial/restart >=90%, continue >=20%, pause/wait back to >=90%
  only below 20%). Historical: earlier post-rollup concurrent
  `loot.rs`/`suffocation.rs` edits caused stale_s=40 (2 files x
  20 horizon-world-dependent reports) at the 2026-12-27 03:13-05:12Z checks;
  cleared by the 2026-12-27 queue2 refresh and superseded by the 2026-12-29
  final refresh. No pending datapack refresh or worldgen heavy item remains
  (optional F3 remains skipped, not a pass).

### Other harness PASS results (2026-12-25)

Feature graph: 4,551 fixtures, 700,443 lines per jar
(`.local/rust-feature-graph-parity/report.json`, final verification output sha `fe9d2083…`;
1m14s). Feature region: 192 fixtures, 29,146,722
lines per jar (`.local/rust-feature-region-parity/report.json`, recorded run). Tree
feature: 8,364 fixtures, 1,018,320 lines per jar
(`.local/rust-tree-feature-parity/report.json`, final verification output sha `d768a692…`;
3m15s). Simple block: 401,249 fixtures, 8,278,160 lines per jar
(`.local/rust-simple-block-parity/report.json`, recorded run). State
provider: 183,261 fixtures, 82,277,718 lines per jar (25,053,898 requested samples;
`.local/rust-state-provider-parity/report.json`, recorded run). Entity fluid: 8,043
fixtures, 918,765
lines per jar. Entity fluid tick: PASS — 17,743 fixtures, **1,042,180 matching lines per
jar** (`.local/rust-entity-fluid-tick-parity/report.json`); harness on fast profile,
`VanillaEntityFluidOracle` per-row `registered` flag, tick composition from 1.21.5
`Entity.updateInWaterStateAndDoFluidPushing()` + `updateFluidOnEyes()`; `entity-fluid-tick.rs`
legacy API unchanged (migrated harness exercises 1.21.5 `EntityFluidState` APIs in
`entity_fluid.rs`). Registered entity fluid: PASS — 63,284 fixtures, 27,914 registry
states, **8,312,238 matching lines per jar**
(`.local/rust-registered-entity-fluid-parity/report.json`);
`tools/test_registered_entity_fluid_parity.py` fast profile + 1.21.5 `{Name,Properties}`
state discovery, `entity_fluid_fixture.rs` registered mode using BlockRegistry/
FluidRegistry/BlockSupportRegistry; 1.21.5 has no 26.3 trackers/current accumulators
(schema uses `trackers 0`, per-tag fluidHeight/eyes, final velocity). Entity particles:
1,080 entity events, 7,080 particles, 9,240 matched lines + 5 libm-tolerated lines. Noise:
6,230 commands / 6,230 matching lines per jar, output sha256
`967352ce5deaa0f2fa11bbe1d8f811fcba8c179ce81694801a401441b05fe95e` (60 native noises;
earlier 6,266 with 64 prepared 26.3 entries is historical). Fluid flow: 51,846 fixtures,
1,051,071 lines per jar. Worldgen random:
300 fixtures / 119,100 ops / 238,800 lines per jar. Biome temperature: 385 fixtures /
53,770 ops / 836,585 lines per jar. Batch 3a/3b/3c (2026-12-27 shared queue,
fast profile) reran all 18 report harnesses PASS and regenerated their reports
from then-current sources/fixtures; optional C1 entity-particles PASS (present
1/1). Batch 4 tall/biome sweeps PASS (F3 skipped via `SKIP_DEFAULT=1`).
FINAL 2026-12-29 refresh after source freeze re-ran all harnesses and reports
(`/home/carl/horizon-1.21.5-data/heavy-queue/final-refresh-20261229-115805`,
11:58:05Z-12:26:29Z = 14:58:05-15:26:29 MSK): 3a rc0 268s, 3b rc0 220s, 3c rc0
402s (E3 state-provider 82,277,718 lines/jar match), terrain rc0 23s, worldgen
rc0 98s, batch5 rc0 1s at 15:14:56 MSK (log
`/home/carl/horizon-1.21.5-data/phase4-logs/report-check-20261229-151456.log`):
`ALL REPORTS CURRENT` (22/22 required, missing none, optional 1/1, 0 stale
sources/fixtures; tree-feature report sha256 `1901a32f…`, 57436 B; final
Batch 4 tall F1 543s / biome F2 149s, F3 skipped); see FINAL sweep state
above. Earlier 2026-12-27 post-fix D2 tree-feature rerun + batch5 rerun
completed 2026-12-27T08:39:31Z with `ALL REPORTS CURRENT` (0 stale
sources/fixtures; tree-feature report sha256 `1901a32f…`, 57436 B) and its 20
horizon-world-dependent reports refreshed, now historical/superseded; earlier
post-rollup `loot.rs` + `suffocation.rs` edits (stale_s=40 at 03:13-05:12Z
checks) are historical and were cleared. See
`phase4-verify.md` for exact counts/hashes. Large traces were
deleted after each recorded PASS.

Save roundtrip (2026-12-25): **PASS** — final fresh-binary run (`--bin-dir target/fast
--keep`) RC 0, 53.84s, **0 DIFF, 0 KNOWN GAP**, 32 expected ignored lines, final line
`save round-trip parity ok (0 unexplained differences)` (1225 chunks; 93 BEs; 69
top-level + 6 nested entities; vanilla reload log clean; POI `test_instance` removed;
heightmaps/tickets/cloud potion_contents/entity canonical fixes verified). The earlier
1-diff run's only difference, `entity.sound_variant @minecraft:wolf#5`, was fixed in
`crates/horizon-client/src/entity_nbt.rs`: 1.21.5 `Wolf.addAdditionalSaveData` writes
`sound_variant` unconditionally including `"minecraft:classic"`; only wolves have sound
variants, and non-wolf species drop the key. `test_conversion_water_save_parity.py` also
passes: **primary 56/56 observations match, family 44/44 match** (zombie `InWaterTime`
1.21.5 `isInWater`/cached body-water rule + conversion 301-tick convention). Final build
counts: `horizon-client --lib` 1159 passed/0 failed/36 ignored; `horizon-client-lib --lib`
2009 passed/0 failed/73 ignored; `horizon-client-render` `options_fixes` 13 passed;
`entity_canonical_check` on V0 has 0 bad groups. Artifacts `.local/save-roundtrip/run`,
log `/tmp/opencode/save-roundtrip-latest.log` (temporary path caveat); the earlier
`--bin-dir` run was superseded by fresh binaries (an external WIP in `player.rs`,
`GuestPlay.attack_ticks` private, had blocked a fresh client build; not ours).

### Material-system parity (2026-12-25)

All six material-system parity harnesses PASS on 1.21.5 named jars, fast profile:
`tools/test_material_condition_parity.py` **4,175,777 matching lines per jar**
(client/server), report `.local/rust-material-condition-parity/report.json`;
`tools/test_material_surface_parity.py` **122,988** lines/jar
(`.local/rust-material-surface-parity/report.json`);
`tools/test_material_rule_library_parity.py` **186,034** lines/jar
(`.local/rust-material-rule-library-parity/report.json`);
`tools/test_material_extension_parity.py` **236,563** lines/jar
(`.local/rust-material-extension-parity/report.json`);
`tools/test_material_stage_parity.py` **4,290,763** lines/jar
(`.local/rust-material-stage-parity/report.json`);
`tools/test_carving_geometry_parity.py` **118,400** lines/jar
(`.local/rust-carving-geometry-parity/report.json`). FINAL 2026-12-29 refresh
after source freeze (fast profile): all six material reports were regenerated
from current sources and PASS (all 22 report-check lines in
`report-check-20261229-151456.log`: 22/22 required, optional 1/1, 0 stale
sources/fixtures, `ALL REPORTS CURRENT`; see FINAL sweep state above). Earlier
2026-12-27 Batch 3b/3c rerun (historical, superseded) recorded: all six
material reports regenerated from then-current sources and PASS:
material-condition 4,175,777 lines/jar (report sha256 `7099e32f…`),
material-surface 122,988 (`046a998a…`), material-rule-library 186,034
(`67d7ffc1…`), material-extension 236,563 (`3af577d7…`), material-stage
4,290,763 (`69307dc1…`), carving-geometry 118,400 (`60fac72b…`; cleanup
preserves `reach.txt`). Initial `batch5` reported 0 stale sources and 16
tree-feature false-stale fixture entries from bare-name keys; after the harness
fix and D2 rerun, the post-fix batch5 rerun rc=0 reported 0 stale
sources/fixtures and `ALL REPORTS CURRENT` (2026-12-27T08:39:31Z, log
`report-check-20261227-113931.log`, historical/superseded by the 2026-12-29
final refresh; earlier post-rollup `loot.rs` + `suffocation.rs` stale_s=40 at
03:13-05:12Z is historical and cleared). Large traces were deleted after each recorded PASS. Tests: `cargo test --profile fast -p horizon-world --lib --
--test-threads=1` 483 passed / 0 failed / 2 ignored (485 run; the earlier 477 was before
the 6 new `ruined_portal`/`block_age` regression tests; `material_rule_specialization`
updated to 1.21.5 TemperatureHelperCondition/LazyYCondition cached semantics; new
`native_final_density_includes_the_beardifier` and
`height_queries_use_the_preliminary_surface_for_aquifers`; earlier 450
runs historical); `--test material_rule_specialization` 5 passed; `material_stage` 2,
`carving_stage` 1 and `carver_generation` 3 passed (all 0 failed); Python unittests:
`python3 -m unittest discover -s tests -p 'test_material_*.py'` Ran 16 OK. The 6 new
regression tests (4 `ruined_portal`, 2 `block_age`) are included in the 483 count.

Files changed: material harnesses
(`tools/test_material_{condition,surface,rule_library,extension,stage}_parity.py`,
`tools/test_carving_geometry_parity.py`); probes
`crates/horizon-world/examples/probe/{material_condition_fixture,material_surface_fixture,carving_geometry_fixture,material_stage_fixture}.rs`;
Java oracles `VanillaMaterialConditionOracle`, `VanillaMaterialExtensionOracle`,
`VanillaMaterialStageOracle`; Rust runtime `material_condition.rs`,
`material_condition/{codec.rs,rule.rs}`, `anchor.rs`, `material_extensions.rs`,
`material_stage.rs`, `carving.rs`, `heightmap.rs`, `terrain.rs`, `generator.rs`,
`climate/index.rs`; corpus tests `tests/test_material_{condition,rule_library,stage}_parity.py`.

Genuine 1.21.5 divergences fixed: inline 1.21.5 condition/rule codecs (`biome_is` arrays,
`{Name,Properties}` block states, no condition/rule holders/cycles, no biome-tag
conditions or `ore_vein` rule) and 1.21.5 `SurfaceRules.Context`
biome/temperature/lazy noise caching plus anchor semantics; `VerticalAnchor` 1.21.5
alternatives (no `relative_to_sea_level`; reject ambiguous multi-field anchors);
frozen-ocean extension 1.21.5 loop runs even when height <= 2.0 (top=bottom=0); carving:
configured lava-level shortcut, nether carver `cave_air`/lava-at-minY+31 behavior and
replaceable/uncarvable handling; surface stage: legacy random source passes y=0 for
initial biome lookup, rule evaluation only for default block, same-state rule writes
still prime missing stage heightmaps as Java `ProtoChunk.setBlockState` does, and
`Heightmap.prime` matches 1.21.5 accumulated heightmap-list behavior; terrain fill: 1.21.5
`doFill` cell traversal order for postprocessing offsets (`fill_noise_cells` with cell
sizes `4*size_horizontal`/`4*size_vertical`), wired into generator and stage fixture;
`ClimateIndex` default branching corrected from 19 to 1.21.5 `CHILDREN_PER_NODE = 6`
(fixed a distant-coordinate biome tie between `dripstone_caves` and `savanna`). Carver
postprocessing-mark ordering is fixed as detailed in "Postprocessing-mark ordering fix"
above.

### Datapack worldgen parity (2026-12-25)

Fixture migration to 1.21.5 is complete and default/tall harnesses PASS:
`tools/fixtures/datapacks/horizon_worldgen_test` (pack_format 71, native JSON shapes,
Horizon-authored compact native settings),
`tools/fixtures/tall_datapacks/horizon_tall_test` and
`tools/fixtures/biome_datapacks/horizon_biome_test` are valid 1.21.5 packs.
`crates/horizon-world/src/worldgen/overrides.rs` keeps `adapt_native_settings` as the
prepared-26.3 fallback: it translates native 1.21.5 `noise_settings` overrides
(`surface_rule`, `aquifers_enabled`, `ore_veins_enabled`, 15-field router) into the
prepared 26.3 form the generator reads (`material_rule` + synthetic rule in the `rules`
bundle, `aquifers` object with exact 1.21.5 deep-dark exclusion constants
`-0.22499999403953552`/`0.8999999761581421` and placeholder `surface_level: 0.0`, or omits
aquifers when disabled); prepared 26.3 settings pass through unchanged (dual-shape). It
no longer re-inserts prepared 26.3 ore-vein material rules; the native `OreVeinifier` path
handles `ore_veins_enabled` (see "Native 1.21.5 terrain data switch"). Unit test
`native_1215_settings_are_adapted_to_the_prepared_form`; `generator.rs`
`GeneratorData::load_with` calls `overrides::adapt_native_settings` for `settings`/`rules`.
(Earlier note: it previously re-inserted `minecraft:overworld/copper_ore_vein`,
`iron_ore_vein` after bedrock-floor when `ore_veins_enabled` was true; that is historical.)
`generator_decoration.rs` fixes 1.21.5 postprocessing marking:
`BlockBehaviour.Properties.hasPostProcess` is always true for brown/red mushrooms and
magma_block, marking the written position itself; the incorrect "mark above" heuristic for
magma/soul sand is removed (needed for full-phase datapack parity). Vanilla 1.21.5
pack-load proof (oracle with vs without `HORIZON_DATAPACKS`, seed 12345 overworld 0,0
terrain): default pack with packs 292,770 bytes sha256 021cbcc1… vs plain 298,379 bytes
sha256 60052b99… → 1 chunk 22,208 blocks differ; tall 1,291,530 bytes → 72,971 blocks
differ; biome 290,039 bytes → 20,403 blocks + 400 biome cells differ.

Default `tools/test_datapack_worldgen_parity.py` PASS: 12345-terrain 4 chunks 0 differing
(without packs 4/4, 73,996 blocks); 4242-terrain 4 chunks 0 differing (without packs 4/4,
89,537); 12345-full 4 chunks 0 differing (without packs 4/4, 82,375); 4242-full 4 chunks 0
differing (without packs 4/4, 95,762); final verification all 4 tags × 4 chunks 0
differing (8m56s). Tall default
(`HORIZON_PARITY_DATAPACKS=tools/fixtures/tall_datapacks`) PASS: all 4 tags × 4 chunks 0
differing (9m10s); without packs 272,588/279,216/278,172/283,481 blocks. Biome default
(`HORIZON_PARITY_DATAPACKS=tools/fixtures/biome_datapacks`, fixture
`tools/fixtures/biome_datapacks/horizon_biome_test`) residual **resolved**
(2026-12-25). Historical evidence (earlier run): terrain both seeds 0 differing;
4242-full 0 differing; 12345-full 1 chunk/6 blocks: coal-ore vs stone at (14,76,0),
(15,76,0), (14,76,1), (14,77,0), (15,77,0), (14,77,1) in chunk (0,0), vanilla
`minecraft:stone` vs Horizon `minecraft:coal_ore`; 0 biome cells and 0 block entities;
neighbors chunk `(1,0)` 585 blocks + 1 chest BE diff, `(1,1)` 61 blocks, `(0,1)`/`(-1,0)`
0; 5x5 terrain rect -2..2 all `minecraft:ocean` with 0 biome/block diffs; structure-only
vanilla `(1,0)` had no chest BEs and netherrack at (17,108,7), while Horizon had a chest
at (17,108,7) (template `giant_portal_2` rotation 180 contains a chest at template
(9,1,9), sha256 36bbce07… matching the jar; vanilla `ProtectedBlockProcessor` returns
KEEP on dirt). The divergence happened after `Protected` inside
`RuinedPortalPiece.postProcess`.
Root cause #1: `crates/horizon-world/src/worldgen/structure/ruined_portal.rs` guarded
`netherrack_or_magma`/`drip_column` with `replaceable()` (world-state check), skipping
writes and `nextFloat()` magma rolls; vanilla 1.21.5
`RuinedPortalPiece.placeNetherrackOrMagma` always draws `nextFloat() < 0.07f` when
`!cold` and always `setBlock(..., 3)`, and drip columns overwrite
air/obsidian/chests (so `giant_portal_2` chest at (17,108,7) is placed by Protected then
overwritten, dropping its BE). Horizon's skipped write+float left the chest/BE and shifted
the RNG stream → 585 block diffs + chest BE in (1,0), 61 in (1,1), and the 6 coal_ore
cascade in (0,0)/(2,0) via `ore_coal_buried` per-cell float draws. Fix: unconditional
`place_netherrack_or_magma`, unconditional `drip_column` preserving 8-step
`while float() < 0.5`, `spread_netherrack` keeps top-block replaceable guard only; 4
regression tests (`a_drip_column_overwrites_protected_blocks_and_draws_magma_chances`,
`a_cold_portal_places_netherrack_without_a_magma_draw`,
`a_drip_column_stops_after_eight_steps`,
`spread_netherrack_skips_non_replaceable_top_blocks`); targeted `ruined_portal` 4 pass.
Root cause #2: after that fix two `mossy_stone_brick_slab` diffs remained at
(21,109,3),(21,122,7) chunk (1,0): template `giant_portal_2` stores
`stone_brick_slab[type=double]`; vanilla 1.21.5 `BlockAgeProcessor` replaces slabs/walls
with `defaultBlockState()` (no property copy) and stairs copying only FACING/HALF;
Horizon `processor.rs::block_age` copied all shared props via `with_props`. Fix:
slab→default `mossy_stone_brick_slab`, wall→default `mossy_stone_brick_wall`, stairs via
`stairs_with` starting from default copying only `facing`/`half` (shape/waterlogged
reset); `with_props` removed; 2 tests
`block_age_slab_wall_and_stairs_reset_like_vanilla`,
`block_age_random_draws_and_mossiness_are_unchanged`; targeted `block_age` 2 pass.
Verified: after ruined_portal fix,
`HORIZON_PARITY_DATAPACKS=tools/fixtures/biome_datapacks python3
tools/test_datapack_worldgen_parity.py --seed 12345 --phase full --sites 0` PASS:
`12345-full: 1 chunks with the packs, differing chunks 0 (blocks 0, biome cells 0, block
entities 0)` (without packs 1/1 chunks/23049 blocks differ). After block_age fix,
neighbor rect `HORIZON_DATAPACKS=$PWD/tools/fixtures/biome_datapacks python3
tools/test_chunk_generation_parity.py --phase full --seed 12345 --rect 0,0,2,1
--dimension overworld` PASS: 1 site, 6 chunks, 12 biomes, differing chunks 0 (blocks 0,
biome cells 0, block entities 0). Final full datapack sweeps (FINAL 2026-12-29
refresh after source freeze,
`/home/carl/horizon-1.21.5-data/heavy-queue/final-refresh-20261229-115805/batch4.log`,
`SKIP_DEFAULT=1`): tall F1 PASS (rc0 543s, start 15:14:57 MSK) and biome F2
PASS (rc0 149s, start 15:24:00 MSK), each 4242-terrain/12345-full/4242-full 4
chunks differing chunks 0 (blocks 0, biome cells 0, block entities 0);
optional default F3 SKIPPED with `SKIP_DEFAULT=1` (not a pass); `Batch 4
finished: all steps passed`. Earlier 2026-12-27 shared-queue Batch 4 post-fix
run `20261227-114026` (log `phase4-logs/batch4-post-fix-20261227-084026.log`,
started 08:40:26Z `SKIP_DEFAULT=1` battery 92%; tall F1 rc0 563s battery 93%,
biome F2 rc0 155s battery 94%, F3 skipped) and earlier Batch 4 run
`20261227-015346` (tall F1 568s, biome F2 172s), default/tall full sweeps and
targeted biome runs above are historical/earlier evidence.

Recorded verification: `test_worldgen_parity.py` pass (17,526 commands, 1,297,681
lines/jar, output sha `664e1eab…`, 1m26s); focused terrain parity after the mark fix
(`overworld-12345-terrain`: 3 sites, 27 chunks, differing chunks 0 (blocks 0, biome cells
0, block entities 0), 20 biomes) is **0 differences** (`Differences: 0 chunks, 0 blocks, 0
biome cells, 0 block entities`). The earlier 13-chunk postprocessing-mark-only run (chunk
(1,-1) vanilla 465 marks vs Horizon 442 (25 not in Horizon, e.g. `29 -56 -10`), chunk
(0,-1) vanilla 350 vs Horizon 392 (42 not in vanilla, e.g. `10 -60 -10`)) is historical.
Reports/traces cleaned (cleanup keeps `report.json`, fixture
`*.json`/`*.nbt`, `inputs.txt` and `reach.txt`; logs/classes removed after
PASS). FINAL sweep state (2026-12-29 refresh after source freeze,
`/home/carl/horizon-1.21.5-data/heavy-queue/final-refresh-20261229-115805`,
2026-12-29 11:58:05Z-12:26:29Z = 14:58:05-15:26:29 MSK): all 22 required
reports present and regenerated PASS, optional entity-particles 1/1,
`total stale sources: 0`, `total stale fixtures: 0`, `ALL REPORTS CURRENT` at
final batch5 rc0 1s 15:14:56 MSK (log
`/home/carl/horizon-1.21.5-data/phase4-logs/report-check-20261229-151456.log`:
`expected present 22/22, missing: none`, `optional extra present 1/1`; no
STALE/ERROR). Refresh steps: 3a rc0 268s, 3b rc0 220s, 3c rc0 402s (E3
state-provider 82,277,718 lines/jar match; report sha256
`66612c4c56371ff14e24580edb707e2b4ac7eb36c053fc40e4438b2388a3e7ec`, 60521 B,
sources 447, fixtures 18, rust_out
`ece37afacda8d5331db7d0d4ef9121f0089ba26065b5ae4623a12c5668326c37`,
requested_samples 25,053,898, block_states 27,914), terrain rc0 23s (7,948,872
refs matched; report sha256 `8df808f404bb…`, 55197 B, rust_out
`022a8b0e5a76`, 114 fixtures), worldgen rc0 98s (17,526 commands / 1,297,681
refs matched both; report sha256 `b3941c3e959c…`, 127456 B, sources 658,
fixtures 7, stale 0/0, rust_out `664e1eab4b1b`). Final key report hashes:
tree-feature
`1901a32fcc75b2f282ada69c48c1abc6532c657203a116758f3b7e119c2a4a28` (57436 B,
sources 442, fixtures 16, rust_out
`d768a6920f8433ef97c6b285c37d1ccd517a1043acb06a2181a36362523cecda`, 8,364
fixtures / 1,018,320 refs matched); noise `edb3aa031d33…` (13473 B, rust_out
`967352ce5dea…`, 6,230 refs matched); feature-graph `b209b7a2767a…` (55350 B,
rust_out `fe9d20839f0f…`, 700,443 refs matched); feature-region
`4c2897718efc…` (58435 B, rust_out `22791f5a8f7f…`, 29,146,722 refs matched);
simple-block `951120b39e22…` (57950 B, rust_out `cf195ee950e1…`, 8,278,160
refs matched); block-survival `c6e197f1ac7e…` (56692 B, rust_out
`3aa36d27432f…`, 28,812,050 refs matched); entity-particles `8cf7d4e67a55…`
(2304 B, out `ec34f2d90372…`, 9,240 matched lines, 5 libm tolerated). All 22
lines are in the 2026-12-29 report-check log. Final Batch 4 (`SKIP_DEFAULT=1`;
log
`/home/carl/horizon-1.21.5-data/heavy-queue/final-refresh-20261229-115805/batch4.log`):
tall F1 rc0 543s (start 15:14:57 MSK), biome F2 rc0 149s (start 15:24:00
MSK), each 4242-terrain/12345-full/4242-full 4 chunks differing chunks 0
(blocks 0, biome cells 0, block entities 0); optional default F3 SKIPPED
`SKIP_DEFAULT=1` (not a pass); `Batch 4 finished: all steps passed`. Policy:
disk gate lowered to 10 GiB per user (10,485,760 KB; earlier runs
used 15 GiB); scheduler policy gate-before-job, no mid-run kill; battery guard
hysteresis unchanged (continue while battery >=20% once started, pause/wait to
>=90% only below 20%; initial/restart gate >=90% by queue). Historical
(2026-12-27 post-fix queue2 refresh, now superseded by the 2026-12-29 final
refresh): all 22 required reports present, optional 1/1, `ALL REPORTS CURRENT`
at batch5 2026-12-27T08:39:31Z (battery 91%; log
`phase4-logs/report-check-20261227-113931.log`, sha256
`d329b7d469fa75a7691d8591c143c0a6ae745ad0eac29de272193e2d9a271378`, 6097 B);
its 20 horizon-world-dependent reports refreshed 11:23:47-11:39:31 +0300 in
queue2 `heavy-queue/run2-20261227-071650` (3a rc0 194s, 3b rc0 225s, 3c rc0
406s, terrain rc0 23s, worldgen rc0 101s); tree-feature report sha256
`1901a32f…`, terrain report sha256 `8df808f4…`, worldgen report sha256
`282559a5afb1d032b6a9a86461f6151d4f722c86d70036f245ef384a552f6a4b` (127456 B,
mtime 11:39:31 +0300; 17,526 commands / 1,297,681 lines/jar); Batch 4 post-fix
run `20261227-114026` (tall F1 563s battery 93%, biome F2 155s battery 94%, F3
skipped). Earlier historical post-rollup concurrent `loot.rs` edits (latest
observed 2026-12-27 06:38:22 +0300, sha256 `40306523…`, 194211 B) and
`suffocation.rs` edit (latest observed mtime 2026-12-27 07:57:18 +0300 =
04:57:18Z, sha256 `e1114f2f…`, 10526 B) caused total stale sources 40 (2 files
x 20 horizon-world-dependent reports) at checks 03:13-05:12Z; cleared by the
2026-12-27 queue2 refresh and superseded by the 2026-12-29 final refresh. No
pending datapack refresh or worldgen heavy item remains (optional F3 remains
skipped). Final full unit-test counts are recorded above; final 2026-12-29
validation: full workspace `cargo test --profile fast --workspace --lib --bins
--tests --no-fail-fast` PASS rc=0 1382s all targets green (log
`/home/carl/horizon-1.21.5-data/heavy-queue/p1-final-20261229-083235/rust-workspace.log`);
Python unittest discovery 673 tests, 1 failure + 17 errors + 1 skipped = 18
documented environment waivers (17 missing `.github/workflows/*.yml` + 1
missing `.git` metadata), 16 stale test/fixture drifts fixed across 12 files
(54 pure-Python tests pass; log `.../python-unittest.log`).

### Oracle and harness migration status (2026-12-25)

Standalone `javac` audit of all 348
`mods/horizon/src/test/java/dev/horizonlab/parity/*.java` against the pinned 1.21.5 named
jars (artifacts `.local/oracle-audit/`: `audit_oracles.py`, `results.json`, `summary.txt`):
latest full audit ran 2026-12-25T12:49:20+03:00 with 2 workers: **348 total — 324 compile,
24 fail (own-source 22, helper-only 0, both 2: `VanillaBreakingModelOracle` via helper
`VanillaSectionMeshOracle`, `VanillaChatScreenOracle` via helper `VanillaPackScreenOracle`),
0 timeouts**, 165.3 s, 115 classpath jars. 31 oracles were rewritten across 3 passes and
all compile: 13 pass-1 (Attribute, DamageImmunity, EffectNotifications, HeldDrop,
InventoryUse, ItemUseLifecycle, LiveAttributeUpdates, LivingFall, Mipmap, SlotHover,
Subtitle, ToggleKeys, UseFlagReaction), 10 pass-2 (BlockStateModel, ModelChoice,
ModelResolution, ModelBaking, SpriteAnimation, TextDisplayRender, SituationalMusic,
AudioAttributes, EntityMove, PlayerTravel) and 8 pass-3 (`VanillaWorldOptionsOracle`,
`VanillaGeometryOracle`, `VanillaBlockTransformerOracle`,
`VanillaSteppedInterpolationOracle`, `VanillaContainerScreenOracle`,
`VanillaEnvironmentOracle`, `VanillaDataFixOracle`,
`VanillaCollisionContextOracle`). The 8 pass-3 rewrites were runtime-smoke-tested;
`VanillaContainerScreenOracle` needs a display/Xvfb for GLFW non-Shift cases and
`VanillaEnvironmentOracle` needs `client.jar` for `DimensionSpecialEffects`.
`VanillaSubtitleOracle`'s runtime is blocked headless by 1.21.5's FontSet/RenderSystem
device (compile verified). All 24 remaining failures are marked at the top of their file
with `RETIRED 1.21.5:` headers and per-file retire/replace plans in
[port-1.21.5-oracles.md](port-1.21.5-oracles.md); no oracle was deleted. They stay
excluded from the 1.21.5 parity gate until replacements/fixtures are built.
`VanillaDensityOracle` compiles and runs standalone and in the density parity harness.
Worldgen oracle fixtures/tools are migrated to 1.21.5 JSON and verified (above);
`VanillaEntityFluidOracle` and `VanillaEntityParticlesOracle` compile and their harnesses
pass on 1.21.5 (fluid, fluid tick and registered fluid; see "Other harness PASS results").
Parity harnesses are not deleted (AGENTS rule). Earlier audit counts (316/32 in a 189.8 s
run; 293/348 compile, 55 fail) are historical.

## Comparing with vanilla

A live vanilla world is no reference: fluids flow, grass spreads, leaves change. Make one that
was decorated but never ticked: a fresh 1.21.5 server (seed, `pause-when-empty-seconds=-1`),
`tick freeze`, `forceload add 1600 1600 1791 1791` (and `execute in minecraft:the_nether run
...`, `the_end`), `save-all flush`. Then

    chunkgen_bench RES --size 16 --center 106 106 --seed 12345 --dimension D --dump-blocks a.dump
    HORIZON_REVERSE_PHASES=1 chunkgen_bench ... --dump-blocks b.dump
    tools/worldgen_compare.py WORLD/region a.dump b.dump 100 100 111 111

`HORIZON_FEATURE_ERRORS=1` (and `HORIZON_LIST_UNSUPPORTED=1`) make chunkgen_bench list feature
roots that fail or cannot be decoded.

## Next (2026-12-25)

Genuinely remaining items:

1. Final harness sweep (2026-12-29 FINAL refresh after source freeze;
   `/home/carl/horizon-1.21.5-data/heavy-queue/final-refresh-20261229-115805`):
   COMPLETE. All 22 required reports present and regenerated PASS (18 rerun +
   terrain/worldgen/noise/density); optional entity-particles PASS (1/1).
   Refresh 11:58:05Z-12:26:29Z (14:58:05-15:26:29 MSK): 3a rc0 268s, 3b rc0
   220s, 3c rc0 402s (E3 state-provider 82,277,718 lines/jar, report sha
   `66612c4c56371ff14e24580edb707e2b4ac7eb36c053fc40e4438b2388a3e7ec`, 60521 B,
   sources 447, fixtures 18, rust_out
   `ece37afacda8d5331db7d0d4ef9121f0089ba26065b5ae4623a12c5668326c37`,
   requested_samples 25,053,898, block_states 27,914), terrain rc0 23s, worldgen
   rc0 98s. Batch5 rc0 1s at 15:14:56 MSK (log
   `/home/carl/horizon-1.21.5-data/phase4-logs/report-check-20261229-151456.log`):
   22/22 present, missing none, optional 1/1, 0 stale sources, 0 stale
   fixtures, `ALL REPORTS CURRENT`. Key report hashes: tree-feature
   `1901a32fcc75b2f282ada69c48c1abc6532c657203a116758f3b7e119c2a4a28`
   (57436 B, sources 442, fixtures 16, rust_out
   `d768a6920f8433ef97c6b285c37d1ccd517a1043acb06a2181a36362523cecda`, 8,364
   fixtures, 1,018,320 refs matched); terrain `8df808f404bb` (55197 B, rust_out
   `022a8b0e5a76`, 114 fixtures, 7,948,872 refs matched); worldgen
   `b3941c3e959c` (127456 B, sources 658, fixtures 7, stale 0/0, rust_out
   `664e1eab4b1b`, 17,526 commands, 1,297,681 refs matched both); noise
   `edb3aa031d33` (13473 B, rust_out `967352ce5dea`, 6,230 refs matched);
   feature-graph `b209b7a2767a` (55350 B, rust_out `fe9d20839f0f`, 700,443 refs
   matched); feature-region `4c2897718efc` (58435 B, rust_out `22791f5a8f7f`,
   29,146,722 refs matched); simple-block `951120b39e22` (57950 B, rust_out
   `cf195ee950e1`, 8,278,160 refs matched); block-survival `c6e197f1ac7e`
   (56692 B, rust_out `3aa36d27432f`, 28,812,050 refs matched);
   entity-particles `8cf7d4e67a55` (2304 B, out `ec34f2d90372`, 9,240 matched
   lines, 5 libm tolerated). Final Batch 4 (`SKIP_DEFAULT=1`; log
   `/home/carl/horizon-1.21.5-data/heavy-queue/final-refresh-20261229-115805/batch4.log`):
   tall F1 rc0 543s (start 15:14:57 MSK), biome F2 rc0 149s (start 15:24:00
   MSK), each 4 chunks differing chunks 0, blocks 0, biome cells 0, block
   entities 0; optional default F3 SKIPPED `SKIP_DEFAULT=1` (not a pass);
   `Batch 4 finished: all steps passed`. No remaining final-sweep items (F3
   optional skipped). Earlier 2026-12-27 queue2 refresh (all
   20 horizon-world-dependent reports refreshed, batch5 at 2026-12-27T08:39:31Z,
   Batch 4 post-fix run `20261227-114026` tall F1 563s / biome F2 155s, and
   historical post-rollup `loot.rs`/`suffocation.rs` stale_s=40 at
   03:13-05:12Z checks) is historical/superseded. Final validation: full
   workspace `cargo test --profile fast --workspace --lib --bins --tests
   --no-fail-fast` PASS rc=0 1382s all targets green
   (`heavy-queue/p1-final-20261229-083235/rust-workspace.log`); Python unittest
   discovery 673 tests, 18 documented environment waivers (17 missing
   `.github/workflows/*.yml` + 1 missing `.git` metadata), 16 stale
   test/fixture drifts fixed across 12 files (54 pure-Python tests pass;
   `.../python-unittest.log`). Native
   1.21.5 terrain parity harness rewrite verified (server/client 7,948,872 matching
   terrain-fill lines per jar, 114 fixtures / 200 fills; see above); native terrain
   data switch largely complete in prepare/runtime with prepared-26.3 fallback
   retained (above).
2. The 24 non-compiling/retired oracles with `RETIRED 1.21.5:` headers and concrete
   retire/rewrite plans in
   [port-1.21.5-oracles.md](port-1.21.5-oracles.md), plus the follow-ups for rewritten
   oracles listed there.
3. Pre-existing `tools/test_carving_mask_parity.py` failure remains; the previously listed
   terrain postprocessing-mark ordering is fixed (focused terrain parity 27 chunks, 0
   differing). Resolved (2026-12-25): the biome datapack residual (`ruined_portal.rs`
   unconditional netherrack/magma+drip-column writes, `processor.rs::block_age` default
   slab/wall/stairs states; 12345-full biome pack 1 chunk 0 differing, neighbor rect
   0,0,2,1 6 chunks 0 differing).
4. Feature-region (192 fixtures/29,146,722 lines per jar), simple-block
   (401,249/8,278,160) and state-provider (82,277,718 lines/jar; 25,053,898
   requested samples; 27,914 block_states) were re-verified PASS in the
   2026-12-29 FINAL refresh (report sha prefixes `4c2897718efc…`,
   `951120b39e22…`, `66612c4c5637…`); their report dirs are present with
   current sources; tree-feature report
   `1901a32fcc75b2f282ada69c48c1abc6532c657203a116758f3b7e119c2a4a28` (57436 B,
   8,364 fixtures / 1,018,320 refs matched, 16 fixtures, sources 442, rust_out
   `d768a6920f8433ef97c6b285c37d1ccd517a1043acb06a2181a36362523cecda`); all 22
   required reports current at final batch5 rc0 1s 2026-12-29 15:14:56 MSK
   (`report-check-20261229-151456.log`, 22/22, optional 1/1, 0 stale
   sources/fixtures, `ALL REPORTS CURRENT`; see FINAL sweep state above).
   Earlier 2026-12-27 run (tree-feature report mtime 11:29:55 +0300, batch5
   2026-12-27T08:39:31Z) is historical/superseded.
5. Extend `VanillaChunkGenerationOracle`/`test_chunk_generation_parity.py` beyond the
   terrain phase to structure checks and the remaining ordered-decoration differences.
6. Previously seen on opening the world (verify if still present): the player drowns while
   the world loads (the client's player waits at the placeholder (0, -1, 0), underground,
   with its air running out, for ~25 s before the server's position arrives); the
   integrated server sends `recipe_book_add` (slot display 851) and `update_advancements`
   (bad UTF-8) the 1.21.5 client cannot read.
