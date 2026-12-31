//! Apply ordered carving-mask intervals to pre-lighting terrain.
use super::{
    material_condition::{
        CompiledSurfaceRule, MaterialConditions, MaterialDensitySources, MaterialRule,
        MaterialSurfaceQueries,
    },
    material_stage::{SurfaceError, TopMaterialInputs, top_material_cell},
    terrain::{TerrainAquifer, TerrainBlockStates, TerrainChunk, TerrainError},
};
use crate::{
    heightmap::HeightmapState,
    registry::{BlockRegistry, BlockStateId},
};
use horizon_core::{
    carving::CarvingMask, density::SamplerContext, noise::DensityVolume, position::BlockPos,
    random::RandomSource,
};
use std::collections::BTreeSet;

/// Per-state predicates resolved once from the world's block registry and
/// `minecraft:uncarvable` tag. Keep these bound to the same registry as the chunk.
pub struct CarvingBlocks {
    flags: Vec<u8>,
    /// The aquifer's air and what carving writes instead (1.21.5's nether carver: cave air).
    carved_air: Option<(BlockStateId, BlockStateId)>,
    /// Default lava state, when the registry has one: 1.21.5 carvers use fixed
    /// lava levels (cave/canyon above_bottom 8; nether carver minY + 31).
    lava: Option<BlockStateId>,
}
impl CarvingBlocks {
    pub fn from_registry(
        registry: &BlockRegistry,
        uncarvable: &BTreeSet<String>,
    ) -> Result<Self, TerrainError> {
        for name in uncarvable.iter().map(String::as_str).chain([
            "minecraft:grass_block",
            "minecraft:mycelium",
            "minecraft:dirt",
        ]) {
            if registry.default_state(name).is_none() {
                return Err(TerrainError::InvalidState);
            }
        }
        let flags = (0..registry.len())
            .map(|index| {
                let name = &registry.state(BlockStateId(index as u32)).unwrap().name;
                u8::from(uncarvable.contains(name))
                    | (u8::from(matches!(
                        name.as_str(),
                        "minecraft:grass_block" | "minecraft:mycelium"
                    )) << 1)
                    | (u8::from(name == "minecraft:dirt") << 2)
            })
            .collect();
        Ok(Self {
            flags,
            carved_air: None,
            lava: registry.default_state("minecraft:lava"),
        })
    }
    /// Carving writes `with` where the aquifer gives `air`.
    pub fn with_carved_air(mut self, air: BlockStateId, with: BlockStateId) -> Self {
        self.carved_air = Some((air, with));
        self
    }
    fn flags(&self, state: BlockStateId) -> Result<u8, TerrainError> {
        self.flags
            .get(state.0 as usize)
            .copied()
            .ok_or(TerrainError::InvalidState)
    }
}

/// Visit mask runs in packed order and each interval top to bottom. The filter
/// receives local X/Z and absolute Y before any block or aquifer lookup. A run
/// remembers grass/mycelium even if its aquifer returns no replacement. Exposed
/// dirt below subsequent carved cells is restored through `top_material`.
/// Earlier writes, aquifer state and fluid postprocessing survive later errors.
pub fn apply_carving_mask<R: RandomSource, S: MaterialSurfaceQueries, B: TerrainBlockStates>(
    chunk: &mut TerrainChunk<'_, B>,
    mask: &CarvingMask,
    rule: MaterialRule,
    inputs: TopMaterialInputs<'_, R, S>,
    aquifer: &mut (impl TerrainAquifer + ?Sized),
    blocks: &CarvingBlocks,
    filter: impl FnMut([i32; 3]) -> bool,
) -> Result<(), SurfaceError>
where
    R::Positional: Clone,
{
    apply_carving_mask_shared(
        chunk, mask, &rule, &mut None, inputs, aquifer, blocks, filter,
    )
}
/// `apply_carving_mask` with the rule compiled once for the chunks `shared`
/// serves (`MaterialConditions::add_shared_rule`).
pub fn apply_carving_mask_shared<
    R: RandomSource,
    S: MaterialSurfaceQueries,
    B: TerrainBlockStates,
>(
    chunk: &mut TerrainChunk<'_, B>,
    mask: &CarvingMask,
    rule: &MaterialRule,
    shared: &mut Option<CompiledSurfaceRule<R>>,
    inputs: TopMaterialInputs<'_, R, S>,
    aquifer: &mut (impl TerrainAquifer + ?Sized),
    blocks: &CarvingBlocks,
    mut filter: impl FnMut([i32; 3]) -> bool,
) -> Result<(), SurfaceError>
where
    R::Positional: Clone,
{
    if mask.is_empty() {
        return Ok(());
    }
    // Restoring the dirt under a carved cell used to build a fresh material
    // worker, compile the whole surface rule and allocate its bindings for every
    // cell. One worker now serves the pass; only the 1x1x1 bindings move.
    let TopMaterialInputs {
        generation,
        root,
        surface,
        preliminary_surface,
        density_context,
    } = inputs;
    let volume =
        DensityVolume::new([1; 3], [0; 3], [1; 3]).map_err(|_| SurfaceError::InvalidVolume)?;
    let sources = MaterialDensitySources::new(
        surface,
        volume,
        preliminary_surface,
        SamplerContext::default(),
    )?;
    let mut worker =
        MaterialConditions::<R, _>::with_possible_biomes(generation, root, sources, None);
    let rule = worker.add_shared_rule(rule, shared)?;
    let cx = chunk.position().x.wrapping_shl(4);
    let cz = chunk.position().z.wrapping_shl(4);
    let mut apply_column = |lx: i32,
                            lz: i32,
                            ys: &mut dyn Iterator<Item = i32>|
     -> Result<(), SurfaceError> {
        // 1.21.5 WorldCarver.carveBlock allocates one foundSurface flag per
        // (ellipsoid call, column) and observes grass/mycelium before its
        // replaceable check, so an uncarvable surface block can still let
        // lower cells in the same column restore dirt.
        let mut found_surface = false;
        let x = cx.wrapping_add(lx);
        let z = cz.wrapping_add(lz);
        for y in ys {
            if !filter([lx, y, lz]) {
                continue;
            }
            let flags = blocks.flags(chunk.block(x, y, z))?;
            if flags & 2 != 0 {
                found_surface = true;
            }
            if flags & 1 != 0 {
                continue;
            }
            if let (Some((_, cave_air)), Some(lava)) = (blocks.carved_air, blocks.lava) {
                // 1.21.5 NetherWorldCarver.carveBlock replaces replaceable
                // blocks directly: lava at/below minGenY+31, otherwise cave
                // air. It consults neither the aquifer nor surface restoration.
                let state = if y <= generation.min_y.wrapping_add(31) {
                    lava
                } else {
                    cave_air
                };
                chunk.set_block_worldgen(x, y, z, state)?;
                continue;
            }
            // 1.21.5 WorldCarver.getCarveState returns lava at/below the
            // configured lava_level (above_bottom 8 for cave and canyon)
            // before consulting the aquifer.
            let lava_level = blocks.lava.map(|_| generation.min_y.wrapping_add(8));
            let state = if lava_level.is_some_and(|level| y <= level) {
                blocks.lava.unwrap()
            } else {
                let Some(state) = aquifer
                    .compute_substance(density_context, [x, y, z], 0.)
                    .map_err(TerrainError::from)?
                else {
                    continue;
                };
                state
            };
            chunk.set_block_worldgen(x, y, z, state)?;
            if aquifer.should_schedule_fluid_update() && chunk.block_properties(state).has_fluid() {
                chunk.mark_postprocessing(x, y, z);
            }
            let below = y.wrapping_sub(1);
            if found_surface && blocks.flags(chunk.block(x, below, z))? & 4 != 0 {
                let submerged = chunk.block_properties(state).has_fluid();
                worker.retarget_surface_densities([x, below, z])?;
                let replacement = top_material_cell(
                    &mut worker,
                    chunk,
                    rule,
                    BlockPos::new(x, below, z),
                    submerged,
                )?;
                if let Some(replacement) = replacement {
                    chunk.set_block_worldgen(x, below, z, replacement)?;
                    if chunk.block_properties(replacement).has_fluid() {
                        chunk.mark_postprocessing(x, below, z);
                    }
                }
            }
        }
        Ok(())
    };
    if let Some(ordered) = mask.ordered_columns() {
        // Carvers fed this mask, so replay their first-set cells in the exact
        // chronological carveBlock order with vanilla's per-column flag scope.
        for column in ordered {
            let mut ys = column.ys();
            apply_column(column.x, column.z, &mut ys)?;
        }
    } else {
        // A bare CarvingMask has no chronology: keep the packed column-run
        // traversal that the material-stage harness pins.
        for column in mask.columns() {
            let mut ys = (column.min_y..=column.max_y).rev();
            apply_column(column.x, column.z, &mut ys)?;
        }
    }
    Ok(())
}
