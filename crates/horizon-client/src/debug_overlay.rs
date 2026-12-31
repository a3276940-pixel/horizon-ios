//! `DebugScreenOverlay` (1.21.5): the F3 text. The left column is
//! `getGameInformation` and the chart keys, the right one `getSystemInformation`;
//! both are fixed lists, drawn at the normal GUI scale over the world and under
//! any open screen. This module holds the line formats and the drawing; the game
//! fills them in (game/debug_lines.rs).
use crate::{
    font::Font,
    hud_layout::{GuiDraw, fill},
    java_text,
    text::Text,
};

/// `renderLines`' background: -1873784752 (ARGB 0x90505050).
const BACKGROUND: u32 = 0x9050_5050;
/// `COLOR_GREY`: 14737632 (0xE0E0E0), drawn opaque and without a shadow.
const TEXT: u32 = 0xFFE0_E0E0;
/// `Font.lineHeight`.
const LINE_HEIGHT: i32 = 9;

/// `renderLines` for both columns: each non-empty line's background first,
/// then the text, right-aligned in the right column.
pub fn draw(font: &Font, columns: [&[String]; 2], width: i32) -> Vec<GuiDraw> {
    let mut out = Vec::new();
    for (lines, align_left) in [(columns[0], true), (columns[1], false)] {
        let placed: Vec<(&String, i32, i32, i32)> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| !l.is_empty())
            .map(|(i, l)| {
                let w = font.width(l) as i32;
                let left = if align_left { 2 } else { width - 2 - w };
                (l, left, 2 + LINE_HEIGHT * i as i32, w)
            })
            .collect();
        for (_, left, top, w) in &placed {
            out.push(fill(
                left - 1,
                top - 1,
                left + w + 1,
                top + LINE_HEIGHT - 1,
                BACKGROUND,
            ));
        }
        for (line, left, top, _) in placed {
            out.push(GuiDraw::Text {
                // Lines colour their text with formatting codes.
                text: if line.contains('§') {
                    Text::legacy(line)
                } else {
                    Text::literal(line.clone())
                },
                x: left,
                y: top,
                color: TEXT,
                shadow: false,
            });
        }
    }
    out
}

/// `ChatFormatting.UNDERLINE`, `GREEN` and `RED` as formatting codes.
pub const UNDERLINE: &str = "§n";
pub const GREEN: &str = "§a";
pub const RED: &str = "§c";

/// What `Minecraft.fpsString` reads, besides the frame rate.
pub struct FpsInfo<'a> {
    pub fps: i32,
    /// The frame rate limit; 260 is unlimited.
    pub limit: i32,
    pub vsync: bool,
    /// `GraphicsStatus.toString`: `fast`, `fancy` or `fabulous`.
    pub graphics: &'a str,
    /// `CloudStatus`: `false` (off), `fast` or anything else (fancy).
    pub clouds: &'a str,
    pub biome_blend: i32,
    /// `gpuUtilization` (percent); 0 when not measured.
    pub gpu_utilization: f64,
    /// Horizon's own: the frame rate frame generation reaches, after the frame rate.
    pub generated_fps: Option<i32>,
}

/// `Minecraft.fpsString`: `"%d fps T: %s%s%s%s B: %d%s"`.
pub fn fps_line(info: &FpsInfo) -> String {
    let gpu = if info.gpu_utilization > 0.0 {
        format!(
            " GPU: {}",
            if info.gpu_utilization > 100.0 {
                format!("{RED}100%")
            } else {
                format!("{}%", info.gpu_utilization.round() as i64)
            }
        )
    } else {
        String::new()
    };
    format!(
        "{} fps{} T: {}{}{}{} B: {}{gpu}",
        info.fps,
        info.generated_fps
            .map_or(String::new(), |n| format!(" ({n} fps FSR 3.1)")),
        if info.limit == 260 {
            "inf".to_owned()
        } else {
            info.limit.to_string()
        },
        if info.vsync { " vsync " } else { " " },
        info.graphics,
        match info.clouds {
            "false" => "",
            "fast" => " fast-clouds",
            _ => " fancy-clouds",
        },
        info.biome_blend,
    )
}

/// The first line of `getGameInformation`: `"Minecraft " + version + " (" +
/// launchedVersion + "/" + clientModName + type + ")"`, the type (`/snapshot`...)
/// only unless it is `release` and only in the full list.
pub fn version_line(
    version: &str,
    launched: &str,
    brand: &str,
    version_type: &str,
    reduced: bool,
) -> String {
    let kind = if reduced || version_type.eq_ignore_ascii_case("release") {
        String::new()
    } else {
        format!("/{version_type}")
    };
    format!("Minecraft {version} ({launched}/{brand}{kind})")
}

/// How the connection line reports the server (`getGameInformation`).
pub enum ServerKind<'a> {
    /// `IntegratedServer.getCurrentSmoothedTickTime`, and whether it sprints.
    Integrated { smoothed_ms: f32, sprinting: bool },
    /// `ClientPacketListener.serverBrand`.
    Remote { brand: &'a str },
}

/// The server line of `getGameInformation`: `"Integrated server @ %.1f/%s ms%s, %.0f tx,
/// %.0f rx"` or `"\"%s\" server%s, %.0f tx, %.0f rx"`. `mspt` is the tick rate's
/// milliseconds per tick; `stepping` and `frozen` the tick rate manager's state.
pub fn server_line(
    kind: &ServerKind,
    mspt: f32,
    stepping: bool,
    frozen: bool,
    packets: [f32; 2],
) -> String {
    let mut status = if stepping {
        " (frozen - stepping)"
    } else if frozen {
        " (frozen)"
    } else {
        ""
    };
    let rates = format!(
        "{} tx, {} rx",
        java_text::format_fixed(f64::from(packets[0]), 0),
        java_text::format_fixed(f64::from(packets[1]), 0),
    );
    match kind {
        ServerKind::Integrated {
            smoothed_ms,
            sprinting,
        } => {
            if *sprinting {
                status = " (sprinting)";
            }
            let target = if *sprinting {
                "-".to_owned()
            } else {
                java_text::format_fixed(f64::from(mspt), 1)
            };
            format!(
                "Integrated server @ {}/{target} ms{status}, {rates}",
                java_text::format_fixed(f64::from(*smoothed_ms), 1),
            )
        }
        ServerKind::Remote { brand } => format!("\"{brand}\" server{status}, {rates}"),
    }
}

/// `LevelRenderer.getSectionStatistics` with `SectionRenderDispatcher.getStats`:
/// `"C: %d/%d %sD: %d, pC: %03d, pU: %02d, aB: %02d"`.
pub fn section_statistics(
    rendered: usize,
    total: usize,
    smart_cull: bool,
    distance: i32,
    to_batch: usize,
    to_upload: usize,
    free_buffers: usize,
) -> String {
    format!(
        "C: {rendered}/{total} {}D: {distance}, pC: {to_batch:03}, pU: {to_upload:02}, aB: {free_buffers:02}",
        if smart_cull { "(s) " } else { "" },
    )
}

/// `LevelRenderer.getEntityStatistics`.
pub fn entity_statistics(rendered: usize, total: usize, simulation_distance: i32) -> String {
    format!("E: {rendered}/{total}, SD: {simulation_distance}")
}

/// `"P: " + countParticles() + ". T: " + level.getEntityCount()`.
pub fn particles_line(particles: usize, entities: usize) -> String {
    format!("P: {particles}. T: {entities}")
}

/// `ClientLevel.gatherChunkSourceStats` with `ClientChunkCache.gatherStats` and
/// `TransientEntitySectionManager.gatherStats`.
pub fn client_chunk_stats(
    storage: usize,
    loaded: usize,
    entities: usize,
    sections: usize,
    ticking: usize,
) -> String {
    format!("Chunks[C] W: {storage}, {loaded} E: {entities},{sections},{ticking}")
}

/// `ServerLevel.gatherChunkSourceStats` with `ServerChunkCache.gatherStats` and
/// `PersistentEntitySectionManager.gatherStats` (its seven counts).
pub fn server_chunk_stats(loaded: usize, entity_stats: [usize; 7]) -> String {
    let [a, b, c, d, e, f, g] = entity_stats;
    format!("Chunks[S] W: {loaded} E: {a},{b},{c},{d},{e},{f},{g}")
}

/// The reduced list's last line: `"Chunk-relative: %d %d %d"`.
pub fn chunk_relative_line(block: [i32; 3]) -> String {
    format!(
        "Chunk-relative: {} {} {}",
        block[0] & 15,
        block[1] & 15,
        block[2] & 15
    )
}

/// `drawGameInformation`'s chart keys: `"Debug charts: [F3+1] Profiler ..."`. The keys are
/// fixed text in 1.21.5. `singleplayer`: `getSingleplayerServer() != null`;
/// `local_server`: `isLocalServer`.
pub fn charts_line(
    profiler: bool,
    fps: bool,
    network: bool,
    singleplayer: bool,
    local_server: bool,
) -> String {
    let state = |on: bool| if on { "visible" } else { "hidden" };
    format!(
        "Debug charts: [F3+1] Profiler {}; [F3+2] {}{}; [F3+3] {}{}",
        state(profiler),
        if singleplayer { "FPS + TPS " } else { "FPS " },
        state(fps),
        if local_server {
            "Ping"
        } else {
            "Bandwidth + Ping"
        },
        if network { " visible" } else { " hidden" },
    )
}

/// `getGameInformation`'s `"XYZ: %.3f / %.5f / %.3f"`, `"Block: %d %d %d [%d %d %d]"`,
/// `"Chunk: %d %d %d [%d %d in r.%d.%d.mca]"` and `"Facing: %s (%s) (%.1f / %.1f)"` for a
/// camera at `pos` looking `yaw`/`pitch`.
pub fn position_lines(pos: [f64; 3], yaw: f32, pitch: f32) -> [String; 4] {
    let block = pos.map(|v| v.floor() as i32);
    let (cx, sy, cz) = (block[0] >> 4, block[1] >> 4, block[2] >> 4);
    // Direction.fromYRot: floor(yRot / 90 + 0.5) & 3 as a 2D data value.
    let (direction, towards) = match ((f64::from(yaw) / 90.0 + 0.5).floor() as i32) & 3 {
        0 => ("south", "Towards positive Z"),
        1 => ("west", "Towards negative X"),
        2 => ("north", "Towards negative Z"),
        _ => ("east", "Towards positive X"),
    };
    [
        format!(
            "XYZ: {} / {} / {}",
            java_text::format_fixed(pos[0], 3),
            java_text::format_fixed(pos[1], 5),
            java_text::format_fixed(pos[2], 3),
        ),
        format!(
            "Block: {} {} {} [{} {} {}]",
            block[0],
            block[1],
            block[2],
            block[0] & 15,
            block[1] & 15,
            block[2] & 15
        ),
        format!(
            "Chunk: {cx} {sy} {cz} [{} {} in r.{}.{}.mca]",
            cx & 31,
            cz & 31,
            cx >> 5,
            cz >> 5
        ),
        format!(
            "Facing: {direction} ({towards}) ({} / {})",
            java_text::format_fixed(f64::from(wrap_degrees(yaw)), 1),
            java_text::format_fixed(f64::from(wrap_degrees(pitch)), 1),
        ),
    ]
}

/// `dimension().location() + " FC: " + forceLoadedChunks.size()`.
pub fn dimension_line(dimension: &str, forced: usize) -> String {
    format!("{dimension} FC: {forced}")
}

/// `Mth.wrapDegrees`.
fn wrap_degrees(angle: f32) -> f32 {
    let wrapped = angle % 360.0;
    if wrapped >= 180.0 {
        wrapped - 360.0
    } else if wrapped < -180.0 {
        wrapped + 360.0
    } else {
        wrapped
    }
}

/// `"Client Light: " + raw + " (" + sky + " sky, " + block + " block)"`; the raw
/// brightness (`getRawBrightness(pos, 0)`) is the brighter of the two.
pub fn light_line(sky: u8, block: u8) -> String {
    format!(
        "Client Light: {} ({sky} sky, {block} block)",
        sky.max(block)
    )
}

/// `HEIGHTMAP_NAMES`.
fn heightmap_name(kind: horizon_world::heightmap::HeightmapType) -> &'static str {
    use horizon_world::heightmap::HeightmapType::*;
    match kind {
        WorldSurfaceWg => "SW",
        WorldSurface => "S",
        OceanFloorWg => "OW",
        OceanFloor => "O",
        MotionBlocking => "M",
        MotionBlockingNoLeaves => "ML",
    }
}

/// The `CH` and `SH` lines of `getGameInformation`: the client chunk's heightmaps
/// (`sendToClient`), then the server chunk's (`keepAfterWorldgen`, `??` without one),
/// each type's height from `client` and `server`.
pub fn heightmap_lines(
    client: impl Fn(horizon_world::heightmap::HeightmapType) -> i32,
    server: Option<&dyn Fn(horizon_world::heightmap::HeightmapType) -> i32>,
) -> [String; 2] {
    use horizon_world::heightmap::HeightmapType;
    let mut ch = String::from("CH");
    for kind in HeightmapType::ALL
        .into_iter()
        .filter(|k| k.send_to_client())
    {
        ch.push_str(&format!(" {}: {}", heightmap_name(kind), client(kind)));
    }
    let mut sh = String::from("SH");
    for kind in HeightmapType::ALL
        .into_iter()
        .filter(|k| k.keep_after_worldgen())
    {
        let height = server.map_or_else(|| "??".to_owned(), |h| h(kind).to_string());
        sh.push_str(&format!(" {}: {height}", heightmap_name(kind)));
    }
    [ch, sh]
}

/// `"Local Difficulty: %.2f // %.2f (Day %d)"` with `DifficultyInstance.getSpecialMultiplier`;
/// `day` is the client level's `getDayTime() / 24000`.
pub fn local_difficulty_line(effective: f32, day: i64) -> String {
    let special = if effective < 2.0 {
        0.0
    } else if effective > 4.0 {
        1.0
    } else {
        (effective - 2.0) / 2.0
    };
    format!(
        "Local Difficulty: {} // {} (Day {day})",
        java_text::format_fixed(f64::from(effective), 2),
        java_text::format_fixed(f64::from(special), 2),
    )
}

/// `MobCategory.getName().charAt(0)` in upper case, in `MobCategory.values()` order
/// (monster, creature, ambient, axolotls, underground_water_creature, water_creature,
/// water_ambient, misc): the letters repeat.
const CATEGORY_LETTERS: [char; 8] = ['M', 'C', 'A', 'A', 'U', 'W', 'W', 'M'];

/// `"SC: " + spawnableChunkCount + ", " + each category's count`, or `SC: N/A` without a
/// spawn state yet.
pub fn spawn_counts_line(state: Option<(i32, &[i32; 8])>) -> String {
    let Some((chunks, counts)) = state else {
        return "SC: N/A".to_owned();
    };
    let categories: Vec<String> = CATEGORY_LETTERS
        .iter()
        .zip(counts)
        .map(|(letter, n)| format!("{letter}: {n}"))
        .collect();
    format!("SC: {chunks}, {}", categories.join(", "))
}

/// `SoundManager.getDebugString` and the mood: `"Sounds: %d/%d + %d/%d (Mood %d%%)"`.
pub fn sound_mood_line(used: [usize; 2], max: [usize; 2], mood: f32) -> String {
    format!(
        "Sounds: {}/{} + {}/{} (Mood {}%)",
        used[0],
        max[0],
        used[1],
        max[1],
        (mood * 100.0).round() as i32
    )
}

/// `"Display: %dx%d (%s)"`.
pub fn display_line(width: i32, height: i32, vendor: &str) -> String {
    format!("Display: {width}x{height} ({vendor})")
}

/// `GpuDevice.getVendor` for a PCI vendor id.
pub fn vendor_name(id: u32) -> String {
    match id {
        0x10de => "NVIDIA Corporation".into(),
        0x1002 | 0x1022 => "AMD".into(),
        0x8086 => "Intel".into(),
        0x106b => "Apple".into(),
        0x5143 => "Qualcomm".into(),
        0x13b5 => "ARM".into(),
        0x10005 => "Mesa".into(),
        0 => "unknown".into(),
        other => format!("{other:#06x}"),
    }
}

/// Horizon's own lines: the shader pack's GPU time, then its costliest passes (`passes`: each
/// pass's median milliseconds, in the order they run).
pub fn shader_pass_lines(passes: &[(String, f32)]) -> Vec<String> {
    labelled_pass_lines("Shader pack GPU", passes)
}

/// `label` and the passes' total, then the costliest passes by GPU time.
pub fn labelled_pass_lines(label: &str, passes: &[(String, f32)]) -> Vec<String> {
    const SHOWN: usize = 8;
    if passes.is_empty() {
        return Vec::new();
    }
    let total: f32 = passes.iter().map(|p| p.1).sum();
    let mut lines = vec![format!("{label}: {total:.2} ms in {} passes", passes.len())];
    let mut costliest: Vec<&(String, f32)> = passes.iter().collect();
    costliest.sort_by(|a, b| b.1.total_cmp(&a.1));
    lines.extend(
        costliest
            .iter()
            .take(SHOWN)
            .map(|(name, ms)| format!("{name}: {ms:.2} ms")),
    );
    if costliest.len() > SHOWN {
        let rest: f32 = costliest[SHOWN..].iter().map(|p| p.1).sum();
        lines.push(format!("{} more: {rest:.2} ms", costliest.len() - SHOWN));
    }
    lines
}

/// `getSystemInformation`'s targeted section: a blank line, the underlined heading with the
/// position, the registered name, then one line per property (`true` green, `false` red,
/// `getPropertyValueString`). The heading is `"Targeted Block"` or `"Targeted Fluid"`.
pub fn state_lines<'a>(
    prefix: &str,
    pos: [i32; 3],
    name: &str,
    properties: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<String> {
    let mut out = vec![
        String::new(),
        format!("{UNDERLINE}{prefix}: {}, {}, {}", pos[0], pos[1], pos[2]),
        name.to_owned(),
    ];
    out.extend(properties.into_iter().map(|(key, value)| {
        let color = match value {
            "true" => GREEN,
            "false" => RED,
            _ => "",
        };
        format!("{key}: {color}{value}")
    }));
    out
}

/// `getSystemInformation`'s tag lines: `#` and each tag holding `id`.
/// Vanilla walks a hash set; these are sorted, so the order holds still.
pub fn tag_lines<'a>(
    tags: impl IntoIterator<Item = (&'a String, &'a std::collections::HashSet<String>)>,
    id: &str,
) -> Vec<String> {
    let mut out: Vec<String> = tags
        .into_iter()
        .filter(|(_, members)| members.contains(id))
        .map(|(tag, _)| format!("#{tag}"))
        .collect();
    out.sort();
    out
}

/// The targeted entity section: a blank line, `"Targeted Entity"` underlined and the
/// entity type's registered name.
pub fn entity_lines(kind: &str) -> [String; 3] {
    [
        String::new(),
        format!("{UNDERLINE}Targeted Entity"),
        kind.to_owned(),
    ]
}

/// What the process holds, for the memory lines (Horizon has no JVM heap):
/// anonymous resident memory for the heap's used part, all resident memory
/// for its committed part, the machine's memory for its maximum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessMemory {
    pub used: u64,
    pub allocated: u64,
    pub max: u64,
}

impl ProcessMemory {
    /// From `/proc/self/status` and `/proc/meminfo` on Linux/Android; elsewhere
    /// the process's resident memory and the machine's physical memory, where
    /// `horizon_threads::process_memory` knows them.
    pub fn read() -> Option<Self> {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            let status = std::fs::read_to_string("/proc/self/status").ok()?;
            let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
            Self::parse(&status, &meminfo)
        }
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        {
            let resident = horizon_threads::process_memory::resident_bytes()?;
            let max = horizon_threads::process_memory::total_bytes()?.max(1);
            Some(Self {
                used: resident,
                allocated: resident,
                max,
            })
        }
    }
    fn parse(status: &str, meminfo: &str) -> Option<Self> {
        let kib = |text: &str, key: &str| -> Option<u64> {
            let line = text.lines().find(|l| l.starts_with(key))?;
            Some(line.split_whitespace().nth(1)?.parse::<u64>().ok()? * 1024)
        };
        Some(Self {
            used: kib(status, "RssAnon:")?,
            allocated: kib(status, "VmRSS:")?,
            max: kib(meminfo, "MemTotal:")?.max(1),
        })
    }
}

/// `AllocationRateCalculator`: read twice a second; a drop in use (a GC in
/// vanilla) keeps the last rate.
#[derive(Debug, Default)]
pub struct MemoryMeter {
    last: Option<(std::time::Instant, ProcessMemory)>,
    rate: i64,
}

impl MemoryMeter {
    pub fn lines(&mut self) -> Option<[String; 3]> {
        let now = std::time::Instant::now();
        let memory = match self.last {
            Some((at, memory)) if now.duration_since(at).as_millis() < 500 => memory,
            last => {
                let memory = ProcessMemory::read()?;
                if let Some((at, before)) = last
                    && memory.used >= before.used
                {
                    let seconds = now.duration_since(at).as_secs_f64();
                    self.rate = ((memory.used - before.used) as f64 / seconds).round() as i64;
                }
                self.last = Some((now, memory));
                memory
            }
        };
        Some(memory_lines(memory, self.rate))
    }
}

/// `GpuDevice.getBackendName` for a wgpu backend.
pub fn backend_name(backend: wgpu::Backend) -> &'static str {
    match backend {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Dx12 => "DirectX 12",
        wgpu::Backend::Gl => "OpenGL",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::BrowserWebGpu => "WebGPU",
        _ => "unknown",
    }
}

/// `getSystemInformation`'s first line: `"Java: %s"` in vanilla. Horizon
/// runs no JVM; its caller passes what this client runs as instead.
pub fn java_line(version: &str) -> String {
    format!("Java: {version}")
}

/// `getSystemInformation`'s memory lines: `"Mem: %2d%% %03d/%03dMB"`,
/// `"Allocation rate: %03dMB/s"` and `"Allocated: %2d%% %03dMB"`.
pub fn memory_lines(m: ProcessMemory, rate: i64) -> [String; 3] {
    let mb = |bytes: u64| bytes / 1024 / 1024;
    [
        format!(
            "Mem: {:2}% {:03}/{:03}MB",
            m.used * 100 / m.max,
            mb(m.used),
            mb(m.max)
        ),
        format!("Allocation rate: {:03}MB/s", rate / 1024 / 1024),
        format!(
            "Allocated: {:2}% {:03}MB",
            m.allocated * 100 / m.max,
            mb(m.allocated)
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn targeted_sections_match_vanilla() {
        let props = [
            ("facing", "north"),
            ("lit", "true"),
            ("waterlogged", "false"),
        ];
        assert_eq!(
            state_lines("Targeted Block", [1, -2, 3], "minecraft:furnace", props),
            lines(&[
                "",
                "§nTargeted Block: 1, -2, 3",
                "minecraft:furnace",
                "facing: north",
                "lit: §atrue",
                "waterlogged: §cfalse",
            ])
        );
        assert_eq!(
            entity_lines("minecraft:cow").to_vec(),
            lines(&["", "§nTargeted Entity", "minecraft:cow"])
        );
        let tags: std::collections::HashMap<String, std::collections::HashSet<String>> = [
            ("minecraft:logs", vec!["minecraft:oak_log"]),
            ("minecraft:dirt", vec!["minecraft:dirt"]),
            ("minecraft:burnable", vec!["minecraft:oak_log"]),
        ]
        .into_iter()
        .map(|(t, m)| (t.to_owned(), m.into_iter().map(str::to_owned).collect()))
        .collect();
        assert_eq!(
            tag_lines(&tags, "minecraft:oak_log"),
            lines(&["#minecraft:burnable", "#minecraft:logs"])
        );
    }

    #[test]
    fn world_lines_match_vanilla() {
        use horizon_world::heightmap::HeightmapType::*;
        let heights = |k| match k {
            WorldSurface => 70,
            OceanFloor => 64,
            MotionBlocking => 69,
            _ => 68,
        };
        assert_eq!(
            heightmap_lines(heights, Some(&heights)),
            [
                "CH S: 70 M: 69 ML: 68".to_owned(),
                "SH S: 70 O: 64 M: 69 ML: 68".to_owned()
            ]
        );
        assert_eq!(
            heightmap_lines(heights, None)[1],
            "SH S: ?? O: ?? M: ?? ML: ??"
        );
        // The mob categories' first letters repeat (A, A and W, W and M, M).
        assert_eq!(
            spawn_counts_line(Some((289, &[3, 10, 1, 0, 0, 2, 4, 0]))),
            "SC: 289, M: 3, C: 10, A: 1, A: 0, U: 0, W: 2, W: 4, M: 0"
        );
        assert_eq!(spawn_counts_line(None), "SC: N/A");
        assert_eq!(
            local_difficulty_line(1.5, 0),
            "Local Difficulty: 1.50 // 0.00 (Day 0)"
        );
        assert_eq!(
            local_difficulty_line(2.25, 12),
            "Local Difficulty: 2.25 // 0.13 (Day 12)"
        );
        assert_eq!(
            local_difficulty_line(5.0, 3),
            "Local Difficulty: 5.00 // 1.00 (Day 3)"
        );
        assert_eq!(light_line(12, 14), "Client Light: 14 (12 sky, 14 block)");
    }

    #[test]
    fn the_fps_line_follows_minecraft_fps_string() {
        let mut info = FpsInfo {
            fps: 112,
            limit: 120,
            vsync: true,
            graphics: "fancy",
            clouds: "true",
            biome_blend: 2,
            gpu_utilization: 0.0,
            generated_fps: None,
        };
        assert_eq!(
            fps_line(&info),
            "112 fps T: 120 vsync fancy fancy-clouds B: 2"
        );
        info.limit = 260;
        info.vsync = false;
        info.graphics = "fast";
        info.clouds = "fast";
        info.gpu_utilization = 42.4;
        assert_eq!(
            fps_line(&info),
            "112 fps T: inf fast fast-clouds B: 2 GPU: 42%"
        );
        info.clouds = "false";
        info.gpu_utilization = 130.0;
        assert_eq!(fps_line(&info), "112 fps T: inf fast B: 2 GPU: §c100%");
        info.generated_fps = Some(180);
        assert_eq!(
            fps_line(&info),
            "112 fps (180 fps FSR 3.1) T: inf fast B: 2 GPU: §c100%"
        );
    }

    #[test]
    fn game_information_lines_match_vanilla() {
        assert_eq!(
            version_line("1.21.5", "1.21.5", "vanilla", "release", false),
            "Minecraft 1.21.5 (1.21.5/vanilla)"
        );
        assert_eq!(
            version_line("1.21.6", "1.21.6", "vanilla", "snapshot", false),
            "Minecraft 1.21.6 (1.21.6/vanilla/snapshot)"
        );
        // The reduced list leaves the type out.
        assert_eq!(
            version_line("1.21.6", "1.21.6", "vanilla", "snapshot", true),
            "Minecraft 1.21.6 (1.21.6/vanilla)"
        );
        let integrated = ServerKind::Integrated {
            smoothed_ms: 6.64,
            sprinting: false,
        };
        assert_eq!(
            server_line(&integrated, 50.0, false, false, [28.4, 491.6]),
            "Integrated server @ 6.6/50.0 ms, 28 tx, 492 rx"
        );
        assert_eq!(
            server_line(&integrated, 50.0, true, true, [0.0, 0.0]),
            "Integrated server @ 6.6/50.0 ms (frozen - stepping), 0 tx, 0 rx"
        );
        assert_eq!(
            server_line(&integrated, 50.0, false, true, [0.0, 0.0]),
            "Integrated server @ 6.6/50.0 ms (frozen), 0 tx, 0 rx"
        );
        let sprint = ServerKind::Integrated {
            smoothed_ms: 12.0,
            sprinting: true,
        };
        assert_eq!(
            server_line(&sprint, 50.0, false, false, [1.0, 2.0]),
            "Integrated server @ 12.0/- ms (sprinting), 1 tx, 2 rx"
        );
        assert_eq!(
            server_line(
                &ServerKind::Remote { brand: "paper" },
                50.0,
                false,
                true,
                [3.0, 4.0]
            ),
            "\"paper\" server (frozen), 3 tx, 4 rx"
        );
        assert_eq!(
            section_statistics(120, 6936, true, 12, 7, 3, 0),
            "C: 120/6936 (s) D: 12, pC: 007, pU: 03, aB: 00"
        );
        assert_eq!(
            section_statistics(1, 2, false, 2, 1234, 12, 5),
            "C: 1/2 D: 2, pC: 1234, pU: 12, aB: 05"
        );
        assert_eq!(entity_statistics(12, 40, 10), "E: 12/40, SD: 10");
        assert_eq!(particles_line(0, 41), "P: 0. T: 41");
        assert_eq!(
            client_chunk_stats(625, 441, 12, 5, 441),
            "Chunks[C] W: 625, 441 E: 12,5,441"
        );
        assert_eq!(
            server_chunk_stats(441, [12, 12, 5, 441, 441, 0, 0]),
            "Chunks[S] W: 441 E: 12,12,5,441,441,0,0"
        );
        assert_eq!(chunk_relative_line([-1, 70, 17]), "Chunk-relative: 15 6 1");
        assert_eq!(
            dimension_line("minecraft:overworld", 0),
            "minecraft:overworld FC: 0"
        );
    }

    #[test]
    fn the_chart_keys_line_follows_draw_game_information() {
        assert_eq!(
            charts_line(false, false, false, true, true),
            "Debug charts: [F3+1] Profiler hidden; [F3+2] FPS + TPS hidden; [F3+3] Ping hidden"
        );
        assert_eq!(
            charts_line(true, true, true, false, false),
            "Debug charts: [F3+1] Profiler visible; [F3+2] FPS visible; [F3+3] Bandwidth + Ping visible"
        );
    }

    #[test]
    fn memory_lines_follow_get_system_information() {
        assert_eq!(java_line("21.0.5"), "Java: 21.0.5");
        assert_eq!(java_line("Horizon 0.1.0 (native)"), "Java: Horizon 0.1.0 (native)");
        assert_eq!(backend_name(wgpu::Backend::Gl), "OpenGL");
        assert_eq!(backend_name(wgpu::Backend::Vulkan), "Vulkan");
        assert_eq!(backend_name(wgpu::Backend::Dx12), "DirectX 12");
        assert_eq!(backend_name(wgpu::Backend::Metal), "Metal");
        let mib = 1024 * 1024;
        let memory = ProcessMemory {
            used: 512 * mib,
            allocated: 900 * mib,
            max: 16384 * mib,
        };
        assert_eq!(
            memory_lines(memory, 40 * mib as i64),
            [
                "Mem:  3% 512/16384MB".to_owned(),
                "Allocation rate: 040MB/s".to_owned(),
                "Allocated:  5% 900MB".to_owned(),
            ]
        );
        let small = ProcessMemory {
            used: 5 * mib,
            allocated: 7 * mib,
            max: 100 * mib,
        };
        assert_eq!(memory_lines(small, 0)[0], "Mem:  5% 005/100MB");
        let status = "Name:\thorizon\nVmRSS:\t  2048 kB\nRssAnon:\t  1024 kB\n";
        assert_eq!(
            ProcessMemory::parse(status, "MemTotal:       8192 kB\n"),
            Some(ProcessMemory {
                used: 1024 * 1024,
                allocated: 2048 * 1024,
                max: 8192 * 1024,
            })
        );
        assert_eq!(
            display_line(854, 709, "NVIDIA Corporation"),
            "Display: 854x709 (NVIDIA Corporation)"
        );
        assert_eq!(
            sound_mood_line([3, 1], [247, 8], 0.256),
            "Sounds: 3/247 + 1/8 (Mood 26%)"
        );
    }

    #[test]
    fn process_memory_reads_where_the_platform_reports_it() {
        #[cfg(any(target_os = "linux", target_os = "android", windows, target_os = "macos"))]
        {
            let memory = ProcessMemory::read().expect("platform memory counters");
            assert!(memory.max > 0);
            assert!(memory.used <= memory.allocated);
            assert!(memory.allocated <= memory.max);
        }
    }

    #[test]
    fn position_lines_match_vanilla() {
        // The issue's vanilla screenshot (#376).
        assert_eq!(
            position_lines([108.5, 104.0, -51.5], -1.0, 7.1).to_vec(),
            lines(&[
                "XYZ: 108.500 / 104.00000 / -51.500",
                "Block: 108 104 -52 [12 8 12]",
                "Chunk: 6 6 -4 [6 28 in r.0.-1.mca]",
                "Facing: south (Towards positive Z) (-1.0 / 7.1)",
            ])
        );
        assert_eq!(
            position_lines([1.0005, 64.0, 0.0], 0.0, 0.0)[0],
            "XYZ: 1.001 / 64.00000 / 0.000"
        );
        assert_eq!(
            position_lines([0.0, 64.0, 0.0], 450.0, 0.0)[3],
            "Facing: west (Towards negative X) (90.0 / 0.0)"
        );
    }

    #[test]
    fn shader_pass_lines_list_the_costliest_passes_first() {
        assert!(shader_pass_lines(&[]).is_empty());
        let passes: Vec<(String, f32)> = (0..10).map(|i| (format!("p{i}"), i as f32)).collect();
        let lines = shader_pass_lines(&passes);
        assert_eq!(lines[0], "Shader pack GPU: 45.00 ms in 10 passes");
        assert_eq!(lines[1], "p9: 9.00 ms");
        assert_eq!(lines[8], "p2: 2.00 ms");
        assert_eq!(lines[9], "2 more: 1.00 ms");
    }
}
