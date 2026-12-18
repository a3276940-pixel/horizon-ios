//! A level's blocks and time for native server mods, through a `LevelRef`
//! (docs/native-mods.md, "Entity and level handles", #7387). They read any
//! level the server has loaded, the one in place or another, and return
//! `None` (or `false`) on a client, for a handle of an earlier open, or for a
//! block in a chunk that isn't loaded.
use super::Game;
use horizon_client::mod_api::LevelRef;
use horizon_client::world::World;

fn light_layer(packed: u8, layer: &str) -> Option<u8> {
    match layer {
        "block" => Some(packed & 15),
        "sky" => Some((packed >> 4) & 15),
        _ => None,
    }
}

impl Game<'_> {
    /// The world a handle names now, or None for a stale or foreign one.
    fn native_level_world(&self, level: LevelRef) -> Option<&World> {
        if self.remote.is_some() || self.native_lifecycle.epoch() != Some(level.epoch()) {
            return None;
        }
        if level.dimension() == self.dim.id() {
            return Some(&self.world);
        }
        let dim = self
            .levels
            .parked_dims()
            .into_iter()
            .find(|d| d.id() == level.dimension())?;
        self.levels.parked_world(dim)
    }
    /// Resolve a level for brightness reads. Client handles name only the
    /// currently visible level; server handles retain the existing in-place
    /// and parked-level lookup.
    fn native_level_view_world(&self, level: LevelRef) -> Option<&World> {
        if let Some(remote) = &self.remote {
            return (remote.native_epoch() == Some(level.epoch())
                && level.dimension() == self.dim.id())
            .then_some(&self.world);
        }
        self.native_level_world(level)
    }
    /// The state at `pos`, if its chunk is loaded and `y` is inside the world.
    fn native_level_state(
        &self,
        level: LevelRef,
        pos: [i32; 3],
    ) -> Option<horizon_world::registry::BlockStateId> {
        let world = self.native_level_world(level)?;
        let [x, y, z] = pos;
        let inside = (world.bottom_y()..world.top_y()).contains(&y);
        (inside && world.chunks.contains_key(&(x >> 4, z >> 4))).then(|| world.block(x, y, z))
    }
    /// The block state at `pos` (`Level.getBlockState`) as `/setblock` takes
    /// it: `minecraft:oak_stairs[facing=east,half=bottom,shape=straight,waterlogged=false]`.
    /// None for a chunk that isn't loaded or a `y` outside the world. API
    /// 381.
    pub(super) fn native_level_block_state(
        &self,
        level: LevelRef,
        pos: [i32; 3],
    ) -> Option<String> {
        self.native_level_state(level, pos)
            .map(|state| self.state_string(state))
    }
    /// The block at `pos` without its properties: `minecraft:oak_stairs`.
    /// None as for `block_state`. API 381.
    pub(super) fn native_level_block(&self, level: LevelRef, pos: [i32; 3]) -> Option<String> {
        self.native_level_state(level, pos)
            .map(|state| self.res.facts().get(state).name.to_string())
    }
    /// Property `key` of the block state at `pos` (`BlockState.getValue`):
    /// `east` for `facing`. None for a block without it, or as for
    /// `block_state`. API 381.
    pub(super) fn native_level_block_property(
        &self,
        level: LevelRef,
        pos: [i32; 3],
        key: &str,
    ) -> Option<String> {
        let state = self.native_level_state(level, pos)?;
        self.pack
            .assets
            .registry
            .state(state)?
            .properties
            .get(key)
            .cloned()
    }
    /// Whether `pos` is inside the world's height and its chunk is loaded
    /// (`Level.isLoaded`, which is false outside `isInValidBounds`): a block
    /// read or write there finds the world. API 381.
    pub(super) fn native_level_is_loaded(&self, level: LevelRef, pos: [i32; 3]) -> bool {
        self.native_level_world(level).is_some_and(|w| {
            (w.bottom_y()..w.top_y()).contains(&pos[1])
                && w.chunks.contains_key(&(pos[0] >> 4, pos[2] >> 4))
        })
    }
    /// The lowest block `y` and the height of the level
    /// (`LevelHeightAccessor.getMinY`, `getHeight`). API 381.
    pub(super) fn native_level_height(&self, level: LevelRef) -> Option<(i32, i32)> {
        self.native_level_world(level)
            .map(|w| (w.shape.min_y, w.shape.height))
    }
    /// The selected light layer at a loaded position in this level. On a
    /// client, LevelRef names only the currently visible level; on a server it
    /// may name the in-place or a parked loaded level. `layer` is `"block"`
    /// or `"sky"`. Returns None for stale/foreign handles, unsupported layers,
    /// out-of-height positions, or unloaded chunks. API 430.
    pub(super) fn native_level_brightness(
        &self,
        level: LevelRef,
        layer: &str,
        pos: [i32; 3],
    ) -> Option<u8> {
        let world = self.native_level_view_world(level)?;
        let [x, y, z] = pos;
        if !(world.bottom_y()..world.top_y()).contains(&y) || !world.loaded(x, z) {
            return None;
        }
        let packed = world.light(x, y, z);
        light_layer(packed, layer)
    }
    /// The ticks the server has run (`Level.getGameTime`), shared by every
    /// level as in vanilla. API 381.
    pub(super) fn native_level_game_time(&self, level: LevelRef) -> Option<i64> {
        self.native_level_world(level)?;
        Some(self.world.game_time)
    }
    /// The time of day in ticks (`Level.getOverworldClockTime`), shared by
    /// every level; it keeps counting past 24000. API 381.
    pub(super) fn native_level_day_time(&self, level: LevelRef) -> Option<i64> {
        self.native_level_world(level)?;
        Some(self.world.day_time)
    }
}

#[cfg(test)]
mod tests {
    use super::light_layer;

    #[test]
    fn decodes_block_and_sky_layers_and_rejects_other_names() {
        assert_eq!(light_layer(0xA7, "block"), Some(7));
        assert_eq!(light_layer(0xA7, "sky"), Some(10));
        assert_eq!(light_layer(0xA7, "other"), None);
    }
}
