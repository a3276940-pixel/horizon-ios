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
  26.3's code computes the same from them.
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

## Status (2026-10-31)

- **Terrain is 26.3's data**: horizon-prepare (`worldgen1215/mod.rs`) takes noises, density
  functions, noise settings, material rules and conditions and carvers from 26.3's
  `server-game.jar` (sha1 cc396445..., at `.local/minecraft/26.3/jars/`), with 26.x's biomes
  (sulfur_caves, dappled_forest) dropped from `biome_is` and their blocks (sulfur, cinnabar) made
  air. The carvers get 1.21.5's `replaceable` tag (26.x carves all but `#uncarvable`) and the
  nether's a `cave_air` flag (NetherWorldCarver fills with cave air); Horizon builds each
  dimension's carvable blocks from them (`CarveRule`).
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
  others), nether 18 (gravel/magma), end 0.
- **Noise precision**: 26.x samples Perlin noise in float (Horizon too: `horizon-core::noise`
  returns `f32`), 1.21.5 in double. The aquifer and surface differences above fit that; the
  noise state providers (flower patterns) also compare noise in double in 1.21.5.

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

## Next

1. The order-independent differences above: double-precision noise (aquifers, surface,
   noise providers) is the likely cause of most; check the dripstone and nether gravel ones.
2. Port `VanillaChunkGenerationOracle` to 1.21.5 for structure and per-stage checks.
3. Bugs seen on opening the world: the player drowns while the world loads (the client's player
   waits at the placeholder (0, -1, 0), underground, with its air running out, for ~25 s before
   the server's position arrives); the integrated server sends `recipe_book_add` (slot display
   851) and `update_advancements` (bad UTF-8) the 1.21.5 client cannot read.
