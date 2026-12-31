//! The F3 overlay's text (1.21.5 `DebugScreenOverlay.getGameInformation` and
//! `getSystemInformation`): the fixed lists, in vanilla's order. The lines that read the
//! server's level ask the integrated server for them (`ServerDebug`); on another server they
//! show what vanilla shows there, nothing or `??`.
use super::Game;
use horizon_client::debug_overlay as overlay;
use horizon_world::{
    heightmap::{HeightmapState, HeightmapType},
    worldgen::terrain::TerrainBlockStates,
};
use std::collections::{HashMap, HashSet};

/// `Entity.pick(20.0, 0.0F, ...)`, as `DebugScreenOverlay.render` calls it.
const LOOKING_AT_RANGE: f64 = 20.0;

/// What the server thread reports for the window's player
/// (`DebugScreenOverlay.getServerChunk` and its `ServerLevel`).
#[derive(Clone, Debug, Default)]
pub(super) struct ServerDebug {
    /// The server chunk's heightmaps at the feet (`keepAfterWorldgen`).
    pub heights: Option<[i32; 4]>,
    /// The local difficulty's effective value at the feet.
    pub difficulty: Option<f32>,
    /// `SC: ...` (`ServerChunkCache.getLastSpawnState`).
    pub spawn_counts: Option<String>,
    /// `ServerLevel.gatherChunkSourceStats`.
    pub chunks: Option<String>,
    /// `LevelChunk.isOldNoiseGeneration`: the server chunk has blending data.
    pub blending_old: bool,
}

impl Game<'_> {
    /// `getGameInformation` and the chart keys under it (`drawGameInformation`): the left
    /// column.
    pub(super) fn game_information(&self) -> Vec<String> {
        let Some(feet) = self.debug_feet() else {
            return Vec::new();
        };
        let reduced = self.reduced_debug_info();
        let server = self.server_debug(!reduced);
        let mut lines = vec![
            overlay::version_line(
                horizon_client::save::VERSION_NAME,
                horizon_client::save::VERSION_NAME,
                // ClientBrandRetriever.getClientModName: the brand Horizon sends (net.rs).
                "vanilla",
                "release",
                reduced,
            ),
            self.debug_fps_line(),
            self.debug_server_line(),
            self.debug_section_statistics(),
            self.debug_entity_statistics(),
            overlay::particles_line(self.particles.len(), self.debug_entity_count()),
            self.debug_client_chunk_stats(),
        ];
        if reduced {
            lines.push(String::new());
            lines.push(overlay::chunk_relative_line(feet));
        } else {
            self.debug_full_game_information(&mut lines, feet, server.as_ref());
        }
        lines.push(String::new());
        lines.push(overlay::charts_line(
            self.debug_charts.profiler,
            self.debug_charts.fps,
            self.debug_charts.network,
            self.has_singleplayer_server(),
            // Minecraft.isLocalServer.
            self.has_singleplayer_server(),
        ));
        lines.push("For help: press F3 + Q".to_owned());
        lines
    }

    /// The full list's lines after `Chunks[C]`, up to the sounds.
    fn debug_full_game_information(
        &self,
        lines: &mut Vec<String>,
        feet: [i32; 3],
        server: Option<&ServerDebug>,
    ) {
        let Some(p) = self.player.as_ref() else {
            return;
        };
        if let Some(chunks) = server.and_then(|s| s.chunks.clone()) {
            lines.push(chunks);
        }
        // ServerLevel.getForceLoadedChunks: only the integrated server's level has any.
        let forced = if self.integrated.is_some() {
            self.streaming.forced.len()
        } else {
            0
        };
        lines.push(overlay::dimension_line(self.dim.id(), forced));
        lines.push(String::new());
        lines.extend(overlay::position_lines(
            [p.position.x, p.position.y, p.position.z],
            self.yaw,
            self.pitch,
        ));
        let [x, y, z] = feet;
        if !self.world.loaded(x, z) {
            lines.push("Waiting for chunk...".to_owned());
        } else {
            let light = self.world.light(x, y, z);
            lines.push(overlay::light_line(light >> 4, light & 15));
            lines.extend(self.debug_heightmap_lines(feet, server));
            if y >= self.world.bottom_y() && y < self.world.top_y() {
                if let Some(chunk) = self.world.chunks.get(&(x >> 4, z >> 4))
                    && let Some(biome) = self.res.biomes().list.get(chunk.biome(x, y, z) as usize)
                {
                    lines.push(format!("Biome: {}", biome.name));
                }
                // Without the server chunk (another server, or its chunk not there) `??`.
                lines.push(match server.and_then(|s| s.difficulty) {
                    Some(effective) => overlay::local_difficulty_line(
                        effective,
                        self.world.day_time.div_euclid(24000),
                    ),
                    None => "Local Difficulty: ??".to_owned(),
                });
            }
            if server.is_some_and(|s| s.blending_old) {
                lines.push("Blending: Old".to_owned());
            }
        }
        if self.integrated.is_some() {
            // ServerLevel's generator: `NoiseBasedChunkGenerator.addDebugScreenInfo` and
            // `MultiNoiseBiomeSource.addDebugInfo`.
            if let Some(terrain) = self
                .integrated
                .as_ref()
                .and_then(|server| server.terrain(self.dim.id()))
            {
                lines.extend(terrain.debug_screen_lines(feet));
            }
            if let Some(counts) = server.and_then(|s| s.spawn_counts.clone()) {
                lines.push(counts);
            }
        }
        // GameRenderer.currentPostEffect: only the spectated mob's effect sets it in 1.21.5
        // (not 26.x's end_of_frame or server-sent chains).
        if let Some(effect) = self.spectated_post_effect {
            lines.push(format!("Post: {effect}"));
        }
        lines.push(overlay::sound_mood_line(
            self.audio.engine.used_channels(),
            [
                horizon_client::sound_engine::STATIC_CHANNELS,
                horizon_client::sound_engine::STREAMING_CHANNELS,
            ],
            self.ambience.moodiness,
        ));
    }

    /// `getSystemInformation`: the right column.
    pub(super) fn system_information(&self, framebuffer: [i32; 2]) -> Vec<String> {
        static JAVA: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let mut lines = vec![JAVA
            .get_or_init(|| {
                // Horizon has no JVM; report what the client is instead of a Java version.
                overlay::java_line(&format!(
                    "Horizon {} (native)",
                    horizon_core::release::VERSION
                ))
            })
            .clone()];
        // Mem, Allocation rate, Allocated: the process's memory where the
        // system tells.
        if let Some(memory) = self.memory_meter.borrow_mut().lines() {
            lines.extend(memory);
            lines.push(String::new());
        }
        if let Some(r) = self.renderer.as_ref() {
            static CPU: std::sync::OnceLock<String> = std::sync::OnceLock::new();
            lines.push(format!(
                "CPU: {}",
                CPU.get_or_init(horizon_client::crash::cpu)
            ));
            lines.push(String::new());
            let info = &r.info;
            lines.push(overlay::display_line(
                framebuffer[0],
                framebuffer[1],
                // Metal adapters report no PCI vendor.
                &if info.vendor == 0 && info.backend == wgpu::Backend::Metal {
                    "Apple".into()
                } else {
                    overlay::vendor_name(info.vendor)
                },
            ));
            // GpuDevice.getRenderer, then "backend version".
            lines.push(info.name.clone());
            let driver = format!("{} {}", info.driver, info.driver_info);
            lines.push(
                format!(
                    "{} {}",
                    overlay::backend_name(info.backend),
                    driver.trim().lines().next().unwrap_or("")
                )
                .trim_end()
                .to_owned(),
            );
            // Horizon's own, under the GPU lines: the shader pack's GPU time per pass, and
            // Horizon's passes.
            lines.extend(overlay::shader_pass_lines(&r.shader_pass_times()));
            lines.extend(overlay::labelled_pass_lines(
                "Horizon GPU",
                &r.own_pass_times(),
            ));
            // HDR's output while the setting is on.
            if self.settings.horizon.hdr {
                lines.push(r.hdr_line());
            }
        }
        if self.reduced_debug_info() {
            return lines;
        }
        lines.extend(self.debug_looking_at_block());
        lines.extend(self.debug_looking_at_fluid());
        if let Some(kind) = self.crosshair_entity_type() {
            lines.extend(overlay::entity_lines(&kind));
        }
        lines
    }

    /// `Minecraft.fpsString` (Horizon's frame generation note after the frame rate).
    fn debug_fps_line(&self) -> String {
        let s = &self.settings;
        let generated_fps = self
            .renderer
            .as_ref()
            .and_then(|r| r.frame_generation_share())
            .map(|share| (self.fps * (1.0 + share)).round() as i32);
        overlay::fps_line(&overlay::FpsInfo {
            fps: self.fps.round() as i32,
            limit: self.framerate_limit(),
            vsync: s.vsync,
            graphics: ["fast", "fancy", "fabulous"][usize::from(s.graphics_mode().min(2))],
            clouds: s.clouds.as_str(),
            biome_blend: s.biome_blend,
            gpu_utilization: self.gpu_utilization,
            generated_fps,
        })
    }

    /// The server line of `getGameInformation`, for local and remote connections.
    fn debug_server_line(&self) -> String {
        let [tx, rx] = self.debug_charts.packet_rates;
        let (sprinting, stepping, frozen) = (
            self.clock.sprinting(),
            self.clock.stepping(),
            self.clock.frozen(),
        );
        let mspt = 1000.0 / self.clock.rate();
        if self.remote.is_none() || self.integrated.is_some() {
            let smoothed_ms = self
                .integrated
                .as_ref()
                .map_or(self.debug_charts.smoothed_tick_ms, |server| {
                    server.smoothed_tick_ms()
                });
            overlay::server_line(
                &overlay::ServerKind::Integrated {
                    smoothed_ms,
                    sprinting,
                },
                mspt,
                stepping,
                frozen,
                [tx, rx],
            )
        } else {
            let brand = self.remote.as_ref().map_or("", |r| r.brand.as_str());
            overlay::server_line(
                &overlay::ServerKind::Remote { brand },
                mspt,
                stepping,
                frozen,
                [tx, rx],
            )
        }
    }

    /// `LevelRenderer.getSectionStatistics`: the sections drawn of the view area's, smart
    /// culling (always on), the render distance and `SectionRenderDispatcher.getStats`.
    fn debug_section_statistics(&self) -> String {
        let distance = self.settings.render_distance;
        let side = (distance * 2 + 1) as usize;
        let total = side * side * (self.world.layout().height() / 16) as usize;
        // pU (meshes waiting to upload) and aB (free buffers in the pool) have no
        // counterpart: meshes upload when built, and there is no buffer pool.
        overlay::section_statistics(
            self.renderer.as_ref().map_or(0, |r| r.drawn_sections),
            total,
            true,
            distance,
            self.streaming.pending(),
            0,
            0,
        )
    }

    /// `LevelRenderer.getEntityStatistics`: the mobs drawn last frame of the level's
    /// entities, and the server's simulation distance.
    fn debug_entity_statistics(&self) -> String {
        let simulation = self
            .remote
            .as_ref()
            .map_or(self.settings.simulation_distance, |r| r.simulation_distance);
        overlay::entity_statistics(
            self.rendered_mobs.get(),
            self.debug_entity_count(),
            simulation,
        )
    }

    /// The camera's feet (`Entity.blockPosition`).
    fn debug_feet(&self) -> Option<[i32; 3]> {
        let p = self.player.as_ref()?;
        Some([p.position.x, p.position.y, p.position.z].map(|v| v.floor() as i32))
    }

    /// The integrated server's lines when the full list wants them; the request (the
    /// dimension and the feet) goes with it, for the next server tick.
    fn server_debug(&self, wanted: bool) -> Option<ServerDebug> {
        let server = self.integrated.as_ref()?;
        let at = self
            .debug_feet()
            .filter(|_| wanted)
            .map(|feet| (self.dim, feet));
        server.request_debug(at);
        at.map(|_| server.debug())
    }

    /// The integrated server stops being asked for its lines.
    pub(super) fn stop_server_debug(&self) {
        if let Some(server) = self.integrated.as_ref() {
            server.request_debug(None);
        }
    }

    /// `Level.getEntityCount` over the entities Horizon keeps.
    fn debug_entity_count(&self) -> usize {
        self.mobs.iter().filter(|m| !m.removed).count()
            + self.dropped.len()
            + self.orbs.len()
            + self.paintings.len()
            + self.item_frames.len()
            + self.armor_stands.len()
            + self.boats.len()
            + self.carts.len()
            + self.crystals.len()
            + self.creatures.projectiles.len()
    }

    /// The sections holding a mob, an item or an orb
    /// (`EntitySectionStorage.count`).
    fn debug_entity_sections(&self) -> usize {
        let sections: HashSet<[i32; 3]> = self
            .mobs
            .iter()
            .filter(|m| !m.removed)
            .map(|m| [m.position.x, m.position.y, m.position.z])
            .chain(
                self.dropped
                    .iter()
                    .map(|i| [i.position.x, i.position.y, i.position.z]),
            )
            .chain(
                self.orbs
                    .iter()
                    .map(|o| [o.position.x, o.position.y, o.position.z]),
            )
            .map(|p| p.map(|v| (v.floor() as i32) >> 4))
            .collect();
        sections.len()
    }

    /// `ClientLevel.gatherChunkSourceStats`: the chunk storage's size and its loaded chunks,
    /// then the entities, the sections holding them and the chunks that tick them.
    fn debug_client_chunk_stats(&self) -> String {
        let range = self
            .remote
            .as_ref()
            .map_or(self.settings.render_distance, |r| r.view_distance);
        let side = (2 * (range.max(2) + 3) + 1) as usize;
        let loaded = self.world.chunks.len();
        overlay::client_chunk_stats(
            side * side,
            loaded,
            self.debug_entity_count(),
            self.debug_entity_sections(),
            loaded,
        )
    }

    /// The `CH` and `SH` lines: the client chunk's heightmaps at the feet, and the server
    /// chunk's.
    fn debug_heightmap_lines(&self, feet: [i32; 3], server: Option<&ServerDebug>) -> [String; 2] {
        let [x, _, z] = feet;
        let heights = server.and_then(|s| s.heights);
        let server_height = |kind: HeightmapType| {
            let i = [
                HeightmapType::WorldSurface,
                HeightmapType::OceanFloor,
                HeightmapType::MotionBlocking,
                HeightmapType::MotionBlockingNoLeaves,
            ]
            .iter()
            .position(|k| *k == kind)
            .unwrap_or(0);
            heights.map_or(0, |h| h[i])
        };
        overlay::heightmap_lines(
            |kind| self.column_height(kind, x, z),
            heights
                .is_some()
                .then_some(&server_height as &dyn Fn(_) -> i32),
        )
    }

    /// `Heightmap.getFirstAvailable`: one above the highest block the
    /// heightmap counts. The chunk keeps WORLD_SURFACE; every other type is
    /// at or under it, scanned down from there.
    pub(super) fn column_height(&self, kind: HeightmapType, x: i32, z: i32) -> i32 {
        let properties = &self.pack.assets.properties;
        let surface = self
            .world
            .world_surface(x, z, |s| properties.heightmap_state(s).is_air());
        if kind == HeightmapType::WorldSurface {
            return surface;
        }
        (self.world.bottom_y()..surface)
            .rev()
            .find(|&y| kind.is_opaque(properties.heightmap_state(self.world.block(x, y, z))))
            .map_or(self.world.bottom_y(), |y| y + 1)
    }

    /// `Entity.pick(20, 0, false)` from the camera: the block outline hit.
    fn debug_block_hit(&self) -> Option<[i32; 3]> {
        let (origin, dir) = self.aim()?;
        Some(self.clip_ray(origin, dir, LOOKING_AT_RANGE)?.pos)
    }

    /// The targeted block's section: its name, properties and tags.
    fn debug_looking_at_block(&self) -> Vec<String> {
        let Some(pos) = self.debug_block_hit() else {
            return Vec::new();
        };
        let id = self.world.block(pos[0], pos[1], pos[2]);
        let Some(s) = self.pack.assets.registry.state(id) else {
            return Vec::new();
        };
        let mut lines = overlay::state_lines(
            "Targeted Block",
            pos,
            &s.name,
            s.properties.iter().map(|(k, v)| (k.as_str(), v.as_str())),
        );
        lines.extend(overlay::tag_lines(&self.items().block_tags, &s.name));
        lines
    }

    /// `Entity.pick(20, 0, true)` (`ClipContext.Fluid.ANY`): the first fluid
    /// along the view, under its surface, before the block outline hit.
    fn debug_fluid_hit(&self) -> Option<[i32; 3]> {
        let (origin, dir) = self.aim()?;
        let block = self.clip_ray(origin, dir, LOOKING_AT_RANGE);
        let reach = block.map_or(LOOKING_AT_RANGE, |h| {
            (0..3)
                .map(|i| (h.point[i] - origin[i]).powi(2))
                .sum::<f64>()
                .sqrt()
        });
        let mut t = 0.0;
        while t <= reach {
            let p: [f64; 3] = std::array::from_fn(|i| origin[i] + dir[i] * t);
            let b = p.map(|v| v.floor() as i32);
            if let Some((height, _)) = self.fluid_height_of(b[0], b[1], b[2], None)
                && p[1] - f64::from(b[1]) <= f64::from(height)
            {
                return Some(b);
            }
            t += 0.05;
        }
        block.map(|h| h.pos)
    }

    /// `FluidState`'s registered name and properties at `pos`: a source is
    /// `water`/`lava` with `falling`, a flowing one `flowing_*` with `level`.
    fn fluid_state(&self, pos: [i32; 3]) -> (String, Vec<(&'static str, String)>) {
        use horizon_client::blocks::Fluid;
        let f = self
            .res
            .facts()
            .get(self.world.block(pos[0], pos[1], pos[2]));
        let kind = match f.fluid {
            Fluid::None => return ("minecraft:empty".into(), Vec::new()),
            Fluid::Water => "water",
            Fluid::Lava => "lava",
        };
        let falling = ("falling", f.fluid_falling.to_string());
        if f.fluid_level == 8 && !f.fluid_falling {
            (format!("minecraft:{kind}"), vec![falling])
        } else {
            (
                format!("minecraft:flowing_{kind}"),
                vec![falling, ("level", f.fluid_level.to_string())],
            )
        }
    }

    /// The targeted fluid's section: shown for any block the fluid ray hits, `minecraft:empty`
    /// when there is no fluid in it.
    fn debug_looking_at_fluid(&self) -> Vec<String> {
        let Some(pos) = self.debug_fluid_hit() else {
            return Vec::new();
        };
        let (name, properties) = self.fluid_state(pos);
        let mut lines = overlay::state_lines(
            "Targeted Fluid",
            pos,
            &name,
            properties.iter().map(|(k, v)| (*k, v.as_str())),
        );
        lines.extend(overlay::tag_lines(
            fluid_tags(&self.options.resources),
            &name,
        ));
        lines
    }

    /// `Minecraft.crosshairPickEntity`'s type: the nearest entity under the
    /// crosshair before any block.
    fn crosshair_entity_type(&self) -> Option<String> {
        let mut best: Option<(f64, String)> = None;
        let mut offer = |hit: Option<(f64, String)>| {
            if let Some((distance, kind)) = hit
                && self.before_block(distance)
                && best.as_ref().is_none_or(|b| distance < b.0)
            {
                best = Some((distance, kind));
            }
        };
        offer(
            self.mob_hit()
                .map(|(i, d)| (d, self.mobs[i].kind.id.to_string())),
        );
        offer(
            self.boat_hit()
                .map(|(i, d)| (d, self.boats[i].entity_type())),
        );
        offer(
            self.cart_hit()
                .map(|(i, d)| (d, self.carts[i].kind.id().to_owned())),
        );
        offer(
            self.armor_stand_hit()
                .map(|(_, d, _)| (d, "minecraft:armor_stand".to_owned())),
        );
        offer(
            self.frame_hit()
                .map(|(i, d)| (d, self.item_frames[i].kind().to_owned())),
        );
        offer(
            self.painting_hit()
                .map(|(_, d)| (d, "minecraft:painting".to_owned())),
        );
        offer(
            self.dragon_hit()
                .map(|(_, d)| (d, "minecraft:ender_dragon".to_owned())),
        );
        best.map(|b| b.1)
    }

    /// The server thread's half of the game information, in the level of
    /// `dim` while it is in place: the server chunk's heightmaps, the local
    /// difficulty, the last spawn state and the chunk source's counts.
    pub(super) fn server_debug_lines(&self, feet: [i32; 3]) -> ServerDebug {
        let [x, y, z] = feet;
        let key = (x >> 4, z >> 4);
        let loaded = self.world.chunks.contains_key(&key);
        let inside = y >= self.world.bottom_y() && y < self.world.top_y();
        let heights = loaded.then(|| {
            [
                HeightmapType::WorldSurface,
                HeightmapType::OceanFloor,
                HeightmapType::MotionBlocking,
                HeightmapType::MotionBlockingNoLeaves,
            ]
            .map(|kind| self.column_height(kind, x, z))
        });
        let difficulty = (loaded && inside).then(|| {
            let at = [f64::from(x), f64::from(y), f64::from(z)];
            self.local_difficulty(at).effective
        });
        let spawn_counts = Some(overlay::spawn_counts_line(
            self.spawn_counts
                .as_ref()
                .map(|(chunks, counts)| (*chunks, counts)),
        ));
        // ServerLevel.gatherChunkSourceStats: the chunk map's size, then
        // PersistentEntitySectionManager's known and visible entities, its
        // sections, the chunks it loaded and sees, and its two queues
        // (Horizon loads a chunk's entities with it: both stay empty).
        let (entities, loaded) = (self.debug_entity_count(), self.world.chunks.len());
        let chunks = Some(overlay::server_chunk_stats(
            loaded,
            [
                entities,
                entities,
                self.debug_entity_sections(),
                loaded,
                loaded,
                0,
                0,
            ],
        ));
        let blending_old = self
            .world
            .chunks
            .get(&key)
            .is_some_and(|chunk| old_noise_generation(chunk));
        ServerDebug {
            heights,
            difficulty,
            spawn_counts,
            chunks,
            blending_old,
        }
    }
}

/// `LevelChunk.isOldNoiseGeneration`: `ChunkAccess.getBlendingData() != null`.
/// Horizon keeps the saved chunk's `blending_data` root key in `ChunkExtras`.
fn old_noise_generation(chunk: &horizon_client::chunk::Chunk) -> bool {
    chunk.saved.as_ref().is_some_and(|extras| {
        extras
            .root
            .contains_key(&horizon_world::nbt::JavaString::from("blending_data"))
    })
}

/// The fluid tags (`data/*/tags/fluid`), loaded once.
fn fluid_tags(root: &std::path::Path) -> &'static HashMap<String, HashSet<String>> {
    static TAGS: std::sync::OnceLock<HashMap<String, HashSet<String>>> = std::sync::OnceLock::new();
    TAGS.get_or_init(|| {
        horizon_client::items::load_tags(root, "fluid", &horizon_world::loot::PackOverlay::NONE)
            .unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_client::chunk::{Chunk, ChunkExtras};
    use horizon_world::nbt::Tag;
    use std::sync::Arc;

    #[test]
    fn blending_old_comes_from_the_chunks_saved_blending_data() {
        let mut chunk = Chunk::empty(0, 0);
        assert!(!old_noise_generation(&chunk));
        let mut extras = ChunkExtras::default();
        extras.root.insert("blending_data".into(), Tag::Int(1));
        chunk.saved = Some(Arc::new(extras));
        assert!(old_noise_generation(&chunk));
    }
}
