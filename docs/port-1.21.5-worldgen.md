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
