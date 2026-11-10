//! LevelLoadingScreen: "Loading terrain..." over the chunk status map and
//! the server's load progress while a world opens or a portal is crossed.
use crate::{
    hud::{HudAtlas, HudBatch},
    text::Text,
};

/// `ChunkStatus`, as far as the chunk status map tells them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Empty,
    StructureStarts,
    StructureReferences,
    Biomes,
    Noise,
    Surface,
    Carvers,
    Features,
    InitializeLight,
    Light,
    Spawn,
    Full,
}
impl Status {
    /// `LevelLoadingScreen.COLORS` (RGB).
    pub fn color(self) -> u32 {
        match self {
            Self::Empty => 0x545454,
            Self::StructureStarts => 0x999999,
            Self::StructureReferences => 0x5F6191,
            Self::Biomes => 0x80B252,
            Self::Noise => 0xD1D1D1,
            Self::Surface => 0x726809,
            Self::Carvers => 0x303572,
            Self::Features => 0x21C600,
            Self::InitializeLight => 0xCCCCCC,
            Self::Light => 0xFFE0A0,
            Self::Spawn => 0xF26060,
            Self::Full => 0xFFFFFF,
        }
    }
}

/// `LevelLoadingScreen.Reason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    NetherPortal,
    EndPortal,
    Other,
}

/// `LevelLoadTracker.CLIENT_WAIT_TIMEOUT_MS`.
pub const CLIENT_WAIT_TIMEOUT_MS: u64 = 30_000;
/// `LevelLoadTracker.LEVEL_LOAD_CLOSE_DELAY_MS`: how long a new world's loading
/// screen stays once the level is ready.
pub const LEVEL_LOAD_CLOSE_DELAY_MS: u64 = 500;

/// `ClientPacketListener.determineLevelLoadingReason`.
pub fn reason_for_respawn(player_died: bool, dimension: &str, old_dimension: &str) -> Reason {
    const NETHER: &str = "minecraft:the_nether";
    const END: &str = "minecraft:the_end";
    if player_died {
        Reason::Other
    } else if dimension == NETHER || old_dimension == NETHER {
        Reason::NetherPortal
    } else if dimension == END || old_dimension == END {
        Reason::EndPortal
    } else {
        Reason::Other
    }
}

/// `LevelLoadTracker.ClientState`, with the times in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClientState {
    /// `WaitingForServer`: until the loading start game event.
    WaitingForServer { timeout_after: u64 },
    /// `WaitingForPlayerChunk`: until the section around the player is shown.
    WaitingForPlayerChunk {
        player_section_ready: bool,
        timeout_after: u64,
    },
    /// `ClientLevelReady`.
    Ready { ready_at: u64 },
}

/// What `WaitingForPlayerChunk.isReady` asks of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerCheck {
    /// `ClientLevel.isOutsideBuildHeight(camera y)`.
    pub outside_build_height: bool,
    pub spectator: bool,
    pub alive: bool,
}

/// The client half of `LevelLoadTracker`: what the loading screen waits for
/// after a login or a respawn, and the screen it is shown on.
#[derive(Clone, Copy, Debug)]
pub struct LevelLoadTracker {
    state: Option<ClientState>,
    close_delay_ms: u64,
    /// `LevelLoadingScreen.reason`.
    pub reason: Reason,
}
impl LevelLoadTracker {
    pub fn new(close_delay_ms: u64) -> Self {
        Self {
            state: None,
            close_delay_ms,
            reason: Reason::Other,
        }
    }
    /// `startClientLoad`, for the screen `reason` (`startWaitingForNewLevel`).
    pub fn start_client_load(&mut self, now: u64, reason: Reason) {
        self.state = Some(ClientState::WaitingForServer {
            timeout_after: now + CLIENT_WAIT_TIMEOUT_MS,
        });
        self.reason = reason;
    }
    /// The tracker's work is over and the screen has closed
    /// (`ClientPacketListener.tick` drops it once the level is ready).
    pub fn finish(&mut self) {
        self.state = None;
    }
    /// A load is under way, so its screen is up.
    pub fn is_active(&self) -> bool {
        self.state.is_some()
    }
    /// `loadingPacketsReceived`: `LEVEL_CHUNKS_LOAD_START` came.
    pub fn loading_packets_received(&mut self) {
        if let Some(ClientState::WaitingForServer { timeout_after }) = self.state {
            self.state = Some(ClientState::WaitingForPlayerChunk {
                player_section_ready: false,
                timeout_after,
            });
        }
    }
    /// `getPlayerCompiledSectionCallback` is not null: the renderer is to say
    /// when the player's section is shown.
    pub fn wants_player_section(&self) -> bool {
        matches!(self.state, Some(ClientState::WaitingForPlayerChunk { .. }))
    }
    /// The callback: the player's section is compiled and visible.
    pub fn player_section_ready(&mut self) {
        if let Some(ClientState::WaitingForPlayerChunk {
            player_section_ready,
            ..
        }) = &mut self.state
        {
            *player_section_ready = true;
        }
    }
    /// `tickClientLoad`.
    pub fn tick_client_load(&mut self, now: u64, player: PlayerCheck) {
        if let Some(ClientState::WaitingForPlayerChunk {
            player_section_ready,
            timeout_after,
        }) = self.state
        {
            let ready = if now > timeout_after {
                log::warn!(
                    "Timed out while waiting for the client to load chunks, letting the player into the world anyway"
                );
                true
            } else if !player.outside_build_height && !player.spectator && player.alive {
                player_section_ready
            } else {
                true
            };
            if ready {
                self.state = Some(ClientState::Ready { ready_at: now });
            }
        }
    }
    /// `isLevelReady`.
    pub fn is_level_ready(&self, now: u64) -> bool {
        matches!(self.state, Some(ClientState::Ready { ready_at }) if now >= ready_at + self.close_delay_ms)
    }
}

/// `ChunkLevel.RADIUS_AROUND_FULL_CHUNK`: the radius of the generation
/// pyramid's FULL step (`ChunkPyramid.GENERATION_PYRAMID`: structure starts
/// 8 out, noise/carvers/features add one each, initialize light and light
/// one more, which accumulates to 11).
pub const RADIUS_AROUND_FULL_CHUNK: i32 = 11;
/// `GameRules.RULE_SPAWN_CHUNK_RADIUS`'s default.
pub const DEFAULT_SPAWN_CHUNK_RADIUS: i32 = 2;

/// The sizes `StoringChunkProgressListener` is made with
/// (`createFromGameruleRadius`, which `MinecraftServer.loadLevel` calls with
/// the `spawnChunkRadius` game rule): the chunks that must be full, and the
/// map drawn around them with the pyramid's radius on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkMapSize {
    /// `getFullDiameter`: `ChunkProgressListener.calculateDiameter(rule + 1)`.
    pub full_diameter: i32,
    /// `radius`: `rule + 1 + RADIUS_AROUND_FULL_CHUNK`.
    pub radius: i32,
    /// `getDiameter`: `calculateDiameter(radius)`, the map's width in chunks.
    pub diameter: i32,
}
impl ChunkMapSize {
    /// `StoringChunkProgressListener.createFromGameruleRadius`: a rule of 0
    /// (or less) is `createCompleted`, a map of nothing.
    pub const fn from_spawn_chunk_radius(rule: i32) -> Self {
        if rule > 0 {
            let full = rule + 1;
            let radius = full + RADIUS_AROUND_FULL_CHUNK;
            Self {
                full_diameter: 2 * full + 1,
                radius,
                diameter: 2 * radius + 1,
            }
        } else {
            Self {
                full_diameter: 0,
                radius: 0,
                diameter: 0,
            }
        }
    }
    /// `LoggerChunkProgressListener.getProgress` after `full` chunks reached
    /// FULL: `Mth.floor(count * 100.0F / maxCount)`, 100 for a map of nothing.
    pub fn percent(self, full: usize) -> i32 {
        let max = self.full_diameter * self.full_diameter;
        if max == 0 {
            100
        } else {
            (full as f32 * 100.0 / max as f32).floor() as i32
        }
    }
}
impl Default for ChunkMapSize {
    fn default() -> Self {
        Self::from_spawn_chunk_radius(DEFAULT_SPAWN_CHUNK_RADIUS)
    }
}

/// The integrated server's side of the loading screen: whether it has begun
/// (`hasProgress`), and the `StoringChunkProgressListener`'s map of chunk
/// statuses around the spawn and its progress, which the server thread writes
/// and the window's loading screen reads.
#[derive(Debug, Default)]
pub struct ServerLoadView {
    has_progress: std::sync::atomic::AtomicBool,
    size: std::sync::Mutex<ChunkMapSize>,
    /// `getStatus(x, z)` for x and z in `0..diameter`, column-major.
    cells: std::sync::Mutex<Vec<Option<Status>>>,
    /// `getProgress`, 0 to 100.
    percent: std::sync::atomic::AtomicI32,
}
impl ServerLoadView {
    /// The listener is made for this `spawnChunkRadius`.
    pub fn set_spawn_chunk_radius(&self, rule: i32) {
        let size = ChunkMapSize::from_spawn_chunk_radius(rule);
        *Self::lock(&self.size) = size;
        Self::lock(&self.cells).clear();
        self.percent
            .store(size.percent(0), std::sync::atomic::Ordering::Relaxed);
    }
    /// `ChunkProgressListener.start`: the server has begun to load chunks.
    pub fn begin(&self) {
        self.has_progress
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    /// `LevelLoadTracker.hasProgress`.
    pub fn has_progress(&self) -> bool {
        self.has_progress.load(std::sync::atomic::Ordering::Relaxed)
    }
    /// `StoringChunkProgressListener.getDiameter`.
    pub fn diameter(&self) -> i32 {
        Self::lock(&self.size).diameter
    }
    /// `StoringChunkProgressListener.getFullDiameter`.
    pub fn full_diameter(&self) -> i32 {
        Self::lock(&self.size).full_diameter
    }
    /// `getRadius` of the map around the spawn.
    pub fn radius(&self) -> i32 {
        Self::lock(&self.size).radius
    }
    /// `getProgress`, 0 to 100.
    pub fn percent(&self) -> i32 {
        self.percent.load(std::sync::atomic::Ordering::Relaxed)
    }
    /// The progress as a fraction whose `floor(100 * p)` and rounding are both
    /// [`Self::percent`] (the screens show whole percents).
    pub fn server_progress(&self) -> f32 {
        (self.percent() as f32 + 0.25) / 100.0
    }
    /// The map the listener holds, replaced as a whole; the chunks that
    /// reached FULL give the progress.
    pub fn set_status(&self, cells: Vec<Option<Status>>) {
        let full = cells.iter().filter(|c| **c == Some(Status::Full)).count();
        let percent = Self::lock(&self.size).percent(full);
        self.percent
            .store(percent.clamp(0, 100), std::sync::atomic::Ordering::Relaxed);
        *Self::lock(&self.cells) = cells;
    }
    /// `StoringChunkProgressListener.getStatus`.
    pub fn status(&self, x: i32, z: i32) -> Option<Status> {
        let diameter = self.diameter();
        let (x, z) = (usize::try_from(x).ok()?, usize::try_from(z).ok()?);
        if x >= diameter as usize || z >= diameter as usize {
            return None;
        }
        Self::lock(&self.cells)
            .get(x * diameter as usize + z)
            .copied()
            .flatten()
    }
    fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// `ARGB.opaque` as the batch's RGBA.
pub const fn opaque(rgb: u32) -> u32 {
    0xFF00_0000 | (rgb & 0xFF) << 16 | (rgb & 0xFF00) | (rgb >> 16 & 0xFF)
}

/// `LoadingOverlay.LOGO_BACKGROUND_COLOR` (RGB: 239, 50, 61).
pub const LOGO_BACKGROUND_COLOR: u32 = opaque(0xEF323D);
/// `LoadingOverlay.LOGO_BACKGROUND_COLOR_DARK` (black).
pub const LOGO_BACKGROUND_COLOR_DARK: u32 = opaque(0x000000);

/// `LoadingOverlay.BRAND_BACKGROUND`: black when `darkMojangStudiosBackground` is set,
/// Mojang red otherwise.
pub fn brand_background(dark: bool) -> u32 {
    if dark {
        LOGO_BACKGROUND_COLOR_DARK
    } else {
        LOGO_BACKGROUND_COLOR
    }
}

/// 1.21.5's loading screens over their background. With the chunk map of
/// `diameter` chunks (`StoringChunkProgressListener.getDiameter`: the
/// `spawnChunkRadius` rule plus 1 plus 11, doubled, plus 1, 29 by default)
/// (`status(x, z)` for x and z in `0..diameter`, from its north-west
/// corner): LevelLoadingScreen.render, the map centred (renderChunks, size 2,
/// margin 0) under the progress, `loading.progress` ("N%", the listener's
/// floored percentage), `getDiameter() + 9 + 2` above the centre. Without it:
/// ReceivingLevelScreen, "Loading terrain..." 50 above the centre. Neither has
/// a progress bar (26.x's LevelLoadingScreen added one).
pub fn draw(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    status: Option<&dyn Fn(i32, i32) -> Option<Status>>,
    diameter: i32,
    progress: Option<f32>,
) {
    let (x_center, y_center) = ((batch.width as i32) / 2, (batch.height as i32) / 2);
    let (text, text_top) = match status {
        Some(status) => {
            let start = (x_center - diameter, y_center - diameter);
            for x in 0..diameter {
                for z in 0..diameter {
                    let color = opaque(status(x, z).map_or(0, Status::color));
                    let (cx, cy) = (start.0 + x * 2, start.1 + z * 2);
                    batch.fill(atlas, cx as f32, cy as f32, 2.0, 2.0, color);
                }
            }
            // LoggerChunkProgressListener.getProgress, clamped to 0..=100.
            let percent = (progress.unwrap_or(0.0) * 100.0).floor().clamp(0.0, 100.0) as i32;
            (
                Text::translate("loading.progress", &[Text::literal(percent.to_string())]),
                y_center - (diameter + 9 + 2),
            )
        }
        None => (
            Text::translate("multiplayer.downloadingTerrain", &[]),
            y_center - 50,
        ),
    };
    let tw = atlas.font.width_text(&text) as i32;
    batch.text_styled(
        atlas,
        &text,
        (x_center - tw / 2) as f32,
        text_top as f32,
        u32::MAX,
        true,
    );
}

/// `LoadingOverlay.MOJANG_STUDIOS_LOGO_LOCATION`, from the player's own resources.
pub const MOJANG_STUDIOS_LOGO: &str = "gui/title/mojangstudios";

/// `LoadingOverlay.extractRenderState`'s logo on a GUI `w` x `h`: the left
/// half's corner, then each half's width and height.
pub fn logo_layout(w: f32, h: f32) -> (i32, i32, i32, i32) {
    let (w, h) = (f64::from(w), f64::from(h));
    let (content_x, logo_y) = ((w * 0.5) as i32, (h * 0.5) as i32);
    let logo_height = (w * 0.75).min(h) * 0.25;
    let half_height = (logo_height * 0.5) as i32;
    let half_width = (logo_height * 4.0 * 0.5) as i32;
    (
        content_x - half_width,
        logo_y - half_height,
        half_width,
        logo_height as i32,
    )
}

/// `GuiGraphicsExtractor.fill(x0, y0, x1, y1, color)`: the corners in either order.
fn fill_corners(batch: &mut HudBatch, atlas: &HudAtlas, [x0, y0, x1, y1]: [i32; 4], color: u32) {
    let (left, right) = (x0.min(x1), x0.max(x1));
    let (top, bottom) = (y0.min(y1), y0.max(y1));
    let (w, h) = ((right - left) as f32, (bottom - top) as f32);
    batch.fill(atlas, left as f32, top as f32, w, h, color);
}

/// `LoadingOverlay.extractRenderState`: fills the frame with `BRAND_BACKGROUND`
/// (Mojang red, or black when `darkMojangStudiosBackground` is set), draws the
/// Mojang Studios logo as its two halves side by side, and the progress bar
/// at 83.25% of the height (`extractProgressBar`, unfaded), with the stage's
/// line above it. The logo's `MOJANG_LOGO` pipeline adds it (`SRC_ALPHA, ONE`):
/// its texels are white, which alpha blending matches but for the red channel
/// of the logo's soft edges, a 16/255 difference at most.
pub fn draw_loading_overlay(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    line: &str,
    progress: f32,
    dark: bool,
) {
    let (w, h) = (batch.width, batch.height);
    batch.fill(atlas, 0.0, 0.0, w, h, brand_background(dark));
    let (x, y, half_width, logo_height) = logo_layout(w, h);
    if let Some(r) = atlas.sprites.get(MOJANG_STUDIOS_LOGO).copied() {
        // blit(.., u, v, width, height, 120, 60, 120, 120): the left half
        // samples the texture's top half from u = -0.0625, the right half its
        // bottom half from u = 0.0625 (clamped, as the logo's sampler is).
        let at = |u: f32, v: f32| {
            let (u, v) = ((u / 120.0).clamp(0.0, 1.0), v / 120.0);
            (r.u0 + (r.u1 - r.u0) * u, r.v0 + (r.v1 - r.v0) * v)
        };
        for (i, (u, v)) in [(-0.0625, 0.0), (0.0625, 60.0)].into_iter().enumerate() {
            let (u0, v0) = at(u, v);
            let (u1, v1) = at(u + 120.0, v + 60.0);
            let half = crate::hud::Rect {
                u0,
                v0,
                u1,
                v1,
                ..r
            };
            let left = x + i as i32 * half_width;
            let (lw, lh) = (half_width as f32, logo_height as f32);
            batch.rect_uv(left as f32, y as f32, lw, lh, half, u32::MAX);
        }
    }
    let bar_y = (f64::from(h) * 0.8325) as i32;
    let x_center = (w as i32) / 2;
    let [x0, y0, x1, y1] = [
        x_center - half_width,
        bar_y - 5,
        x_center + half_width,
        bar_y + 5,
    ];
    let filled = (((x1 - x0) - 2) as f32 * progress.clamp(0.0, 1.0)).ceil() as i32;
    let white = u32::MAX;
    fill_corners(batch, atlas, [x0 + 2, y0 + 2, x0 + filled, y1 - 2], white);
    fill_corners(batch, atlas, [x0 + 1, y0, x1 - 1, y0 + 1], white);
    fill_corners(batch, atlas, [x0 + 1, y1, x1 - 1, y1 - 1], white);
    fill_corners(batch, atlas, [x0, y0, x0 + 1, y1], white);
    fill_corners(batch, atlas, [x1, y0, x1 - 1, y1], white);
    let text = Text::literal(line);
    let tw = atlas.font.width_text(&text) as i32;
    let text_top = (y0 - 9 - 3) as f32;
    batch.text_styled(
        atlas,
        &text,
        (x_center - tw / 2) as f32,
        text_top,
        white,
        true,
    );
}

/// The startup loading screen: the stage's line and a progress bar, centred
/// like `LevelLoadingScreen`'s text and bar.
pub fn draw_progress(batch: &mut HudBatch, atlas: &HudAtlas, line: &str, progress: f32) {
    let (x_center, y_center) = ((batch.width as i32) / 2, (batch.height as i32) / 2);
    let text_top = y_center - 50;
    let text = Text::literal(line);
    let tw = atlas.font.width_text(&text) as i32;
    batch.text_styled(
        atlas,
        &text,
        (x_center - tw / 2) as f32,
        text_top as f32,
        u32::MAX,
        true,
    );
    let (left, top) = ((x_center - 100) as f32, (text_top + 9 + 3) as f32);
    batch.fill(atlas, left, top, 200.0, 2.0, opaque(0));
    let done = (progress.clamp(0.0, 1.0) * 200.0).round();
    batch.fill(atlas, left, top, done, 2.0, opaque(0x00FF00));
}

/// `ConnectScreen`'s Cancel button corner on a GUI `w` x `h`:
/// (width / 2 - 100, height / 4 + 120 + 12), 200 x 20.
pub fn connect_cancel(w: f32, h: f32) -> (f32, f32) {
    ((w / 2.0).trunc() - 100.0, (h / 4.0).trunc() + 132.0)
}

/// `ConnectScreen.extractRenderState` over the menu background: the status
/// centred at (width / 2, height / 2 - 50) and, while the connection can
/// still be cancelled, Cancel.
pub fn draw_connecting(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    status: &Text,
    cursor: (f32, f32),
    cancel: bool,
) {
    let (w, h) = (batch.width, batch.height);
    crate::ui::menu_background(batch, atlas, 0.0, 0.0, w, h, false);
    let tw = atlas.font.width_text(status);
    let (x, y) = (((w - tw) / 2.0).trunc(), (h / 2.0).trunc() - 50.0);
    batch.text_styled(atlas, status, x, y, u32::MAX, true);
    if cancel {
        let (x, y) = connect_cancel(w, h);
        let hover = crate::ui::hovered(cursor, x, y, 200.0, 20.0);
        let label = Text::translate("gui.cancel", &[]);
        crate::ui::button(batch, atlas, x, y, 200.0, 20.0, &label, true, hover);
    }
}

/// `FileFixerProgressScreen`'s Cancel button corner on a GUI `w` x `h`:
/// ((width - 200) / 2, height / 2 + 100), 200 x 20.
pub fn file_fixer_cancel(w: f32, h: f32) -> (f32, f32) {
    (((w as i32 - 200) / 2) as f32, (h as i32 / 2 + 100) as f32)
}

/// `GuiGraphicsExtractor.centeredText` with the screen's grey (`-6250336`) or white.
fn centered_line(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    text: &Text,
    x_center: i32,
    y: i32,
    color: u32,
) {
    let tw = atlas.font.width_text(text) as i32;
    batch.text_styled(
        atlas,
        text,
        (x_center - tw / 2) as f32,
        y as f32,
        color,
        true,
    );
}

/// `FileFixerProgressScreen.extractProgressBar`.
fn file_fixer_bar(batch: &mut HudBatch, atlas: &HudAtlas, x_center: i32, y: i32, progress: f32) {
    let left = x_center - 100;
    batch.fill(atlas, left as f32, y as f32, 200.0, 2.0, opaque(0));
    batch.fill(
        atlas,
        left as f32,
        y as f32,
        (progress * 200.0).round(),
        2.0,
        opaque(0x00FF00),
    );
}

/// `FileFixerProgressScreen.extractRenderState` (with `extractProgress`,
/// `extractProgressBar`, `extractFileStats`, `extractFileFixerCount`,
/// `extractTypeText`, `extractTypeProgress` and `extractScanning`) over the menu background: the
/// title, then either the scanning line or the running fixer's bar, the
/// totals, the stage, the type's label and its bar and percentage; and
/// Cancel, inactive once pressed.
pub fn draw_file_fixer(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    progress: &horizon_world::datafix::progress::UpgradeProgress,
    cursor: (f32, f32),
) {
    const GREY: u32 = 0xFFA0_A0A0;
    let (w, h) = (batch.width, batch.height);
    crate::ui::menu_background(batch, atlas, 0.0, 0.0, w, h, false);
    let (x_center, y_center) = ((w as i32) / 2, (h as i32) / 2);
    let text_top = y_center - 50;
    centered_line(
        batch,
        atlas,
        &Text::translate("upgradeWorld.title", &[]),
        x_center,
        text_top,
        u32::MAX,
    );
    let total = progress.total_file_fix_stats();
    if total.total_operations() > 0 {
        let of_type = progress.type_file_fix_stats();
        let running = progress.running_file_fixer_stats();
        let mut y = text_top + 9 + 3;
        file_fixer_bar(batch, atlas, x_center, y, running.progress());
        y += 7;
        // extractFileStats
        let converted = Text::tr(
            "upgradeWorld.info.converted",
            &[&total.finished_operations()],
        );
        centered_line(batch, atlas, &converted, x_center, y, GREY);
        let sum = Text::tr("upgradeWorld.info.total", &[&total.total_operations()]);
        centered_line(batch, atlas, &sum, x_center, y + 9 + 3, GREY);
        y += 9 * 2 + 6;
        // extractFileFixerCount
        let stage = Text::tr(
            "upgradeWorld.info.file_fix_stage",
            &[&running.finished_operations(), &running.total_operations()],
        );
        centered_line(batch, atlas, &stage, x_center, y, GREY);
        y += 9 + 30 - 5;
        // extractTypeText
        if let Some(ty) = progress.upgrade_type() {
            let label = Text::translate(&ty.label_key(), &[]);
            centered_line(batch, atlas, &label, x_center, y, GREY);
        }
        y += 9 + 3;
        file_fixer_bar(batch, atlas, x_center, y, of_type.progress());
        y += 7;
        // extractTypeProgress: Mth.floor(progress * 100)
        let percent = (of_type.progress() * 100.0).floor() as i32;
        let text = Text::tr("upgradeWorld.progress.percentage", &[&percent]);
        centered_line(batch, atlas, &text, x_center, y, GREY);
    } else {
        // extractScanning
        let scanning = Text::translate("upgradeWorld.info.scanning", &[]);
        centered_line(batch, atlas, &scanning, x_center, text_top + 9 + 3, GREY);
    }
    let (x, y) = file_fixer_cancel(w, h);
    let active = !progress.is_canceled();
    let hover = crate::ui::hovered(cursor, x, y, 200.0, 20.0);
    let label = Text::translate("gui.cancel", &[]);
    crate::ui::button(batch, atlas, x, y, 200.0, 20.0, &label, active, hover);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mojang_logo_is_a_quarter_of_the_shorter_side_and_four_times_as_wide() {
        // 320x240: min(240, 240) / 4 = 60 high, two halves of 120.
        assert_eq!(logo_layout(320.0, 240.0), (40, 90, 120, 60));
        // A tall frame sizes the logo by three quarters of its width.
        assert_eq!(logo_layout(400.0, 500.0), (50, 213, 150, 75));
    }

    #[test]
    fn brand_background_matches_dark_mojang_studios_setting() {
        assert_eq!(brand_background(true), LOGO_BACKGROUND_COLOR_DARK);
        assert_eq!(brand_background(false), LOGO_BACKGROUND_COLOR);
        assert_eq!(LOGO_BACKGROUND_COLOR_DARK, 0xFF00_0000);
        assert_eq!(LOGO_BACKGROUND_COLOR, crate::hud::rgba(239, 50, 61, 255));
    }

    #[test]
    fn file_fixer_cancel_sits_below_the_centre() {
        assert_eq!(file_fixer_cancel(427.0, 240.0), (113.0, 220.0));
        assert_eq!(file_fixer_cancel(426.0, 241.0), (113.0, 220.0));
    }

    #[test]
    fn colours_are_opaque_rgba() {
        assert_eq!(opaque(Status::Full.color()), u32::MAX);
        assert_eq!(opaque(0), 0xFF00_0000);
        assert_eq!(opaque(0x00FF00), crate::hud::rgba(0, 255, 0, 255));
        assert_eq!(
            opaque(Status::Biomes.color()),
            crate::hud::rgba(0x80, 0xB2, 0x52, 255)
        );
    }
}

#[cfg(test)]
mod tracker_tests {
    use super::*;

    const ALIVE: PlayerCheck = PlayerCheck {
        outside_build_height: false,
        spectator: false,
        alive: true,
    };

    /// `StoringChunkProgressListener.createFromGameruleRadius`: the default
    /// rule of 2 makes `create(3)`: a full diameter of 7, a radius of
    /// 3 + `ChunkLevel.RADIUS_AROUND_FULL_CHUNK` and a diameter of 29.
    #[test]
    fn the_map_size_comes_from_the_spawn_chunk_radius_rule() {
        assert_eq!(
            ChunkMapSize::default(),
            ChunkMapSize {
                full_diameter: 7,
                radius: 14,
                diameter: 29
            }
        );
        assert_eq!(
            ChunkMapSize::from_spawn_chunk_radius(1),
            ChunkMapSize {
                full_diameter: 5,
                radius: 13,
                diameter: 27
            }
        );
        let big = ChunkMapSize::from_spawn_chunk_radius(32);
        assert_eq!((big.full_diameter, big.radius, big.diameter), (67, 44, 89));
        // A rule of 0 is `createCompleted`: no map, and progress is done.
        let none = ChunkMapSize::from_spawn_chunk_radius(0);
        assert_eq!((none.full_diameter, none.radius, none.diameter), (0, 0, 0));
        assert_eq!(none.percent(0), 100);
        assert_eq!(ChunkMapSize::from_spawn_chunk_radius(-3), none);
    }

    /// `LoggerChunkProgressListener.getProgress`: the FULL chunks over the
    /// full diameter squared (49 by default), floored.
    #[test]
    fn progress_counts_full_chunks_over_the_full_diameter_squared() {
        let size = ChunkMapSize::default();
        assert_eq!(size.percent(0), 0);
        assert_eq!(size.percent(1), 2);
        assert_eq!(size.percent(25), 51);
        assert_eq!(size.percent(48), 97);
        assert_eq!(size.percent(49), 100);
    }

    #[test]
    fn the_server_view_reads_the_map_from_the_north_west_corner() {
        let view = ServerLoadView::default();
        assert!(!view.has_progress() && view.percent() == 0);
        view.begin();
        assert!(view.has_progress());
        assert_eq!(view.diameter(), 29);
        assert_eq!(view.status(0, 0), None);
        let diameter = view.diameter() as usize;
        let mut cells = vec![None; diameter * diameter];
        cells[3 * diameter + 5] = Some(Status::Full);
        cells[7 * diameter + 7] = Some(Status::Carvers);
        view.set_status(cells);
        assert_eq!(view.status(3, 5), Some(Status::Full));
        assert_eq!(view.status(7, 7), Some(Status::Carvers));
        assert_eq!(view.status(5, 3), None);
        assert_eq!(view.status(-1, 0), None);
        assert_eq!(view.status(diameter as i32, 0), None);
        // One chunk of 49 is full: 2%, and the fraction reads back as 2.
        assert_eq!(view.percent(), 2);
        assert_eq!((view.server_progress() * 100.0).floor() as i32, 2);
        assert_eq!((view.server_progress() * 100.0).round() as i32, 2);
        // The game rule resizes the map.
        view.set_spawn_chunk_radius(0);
        assert_eq!((view.diameter(), view.percent()), (0, 100));
        assert_eq!(view.status(0, 0), None);
    }

    /// `LevelLoadingScreen.COLORS` for the statuses 1.21.5 tells apart.
    #[test]
    fn the_status_colours_are_the_1215_ones() {
        assert_eq!(Status::Noise.color(), 13_750_737);
        assert_eq!(Status::Surface.color(), 7_497_737);
        assert_eq!(Status::Carvers.color(), 3_159_410);
    }

    #[test]
    fn the_load_waits_for_the_server_then_the_players_section() {
        let mut tracker = LevelLoadTracker::new(0);
        assert!(!tracker.is_active());
        tracker.start_client_load(1_000, Reason::NetherPortal);
        assert!(tracker.is_active() && tracker.reason == Reason::NetherPortal);
        // Nothing is asked of the renderer before the start event, and a
        // section shown early counts for nothing.
        assert!(!tracker.wants_player_section());
        tracker.player_section_ready();
        tracker.tick_client_load(1_050, ALIVE);
        assert!(!tracker.is_level_ready(1_050));
        tracker.loading_packets_received();
        assert!(tracker.wants_player_section());
        tracker.tick_client_load(1_100, ALIVE);
        assert!(!tracker.is_level_ready(1_100));
        tracker.player_section_ready();
        tracker.tick_client_load(1_150, ALIVE);
        assert!(tracker.is_level_ready(1_150));
        tracker.finish();
        assert!(!tracker.is_active() && !tracker.is_level_ready(2_000));
    }

    #[test]
    fn a_player_who_cannot_see_the_section_does_not_wait_for_it() {
        for player in [
            PlayerCheck {
                outside_build_height: true,
                ..ALIVE
            },
            PlayerCheck {
                spectator: true,
                ..ALIVE
            },
            PlayerCheck {
                alive: false,
                ..ALIVE
            },
        ] {
            let mut tracker = LevelLoadTracker::new(0);
            tracker.start_client_load(0, Reason::Other);
            tracker.loading_packets_received();
            tracker.tick_client_load(10, player);
            assert!(tracker.is_level_ready(10));
        }
    }

    #[test]
    fn the_wait_times_out_after_thirty_seconds_but_only_once_the_server_has_started() {
        let mut tracker = LevelLoadTracker::new(0);
        tracker.start_client_load(0, Reason::Other);
        tracker.tick_client_load(CLIENT_WAIT_TIMEOUT_MS + 1, ALIVE);
        assert!(!tracker.is_level_ready(CLIENT_WAIT_TIMEOUT_MS + 1));
        tracker.loading_packets_received();
        tracker.tick_client_load(CLIENT_WAIT_TIMEOUT_MS, ALIVE);
        assert!(!tracker.is_level_ready(CLIENT_WAIT_TIMEOUT_MS));
        tracker.tick_client_load(CLIENT_WAIT_TIMEOUT_MS + 1, ALIVE);
        assert!(tracker.is_level_ready(CLIENT_WAIT_TIMEOUT_MS + 1));
    }

    #[test]
    fn a_new_worlds_screen_stays_for_the_close_delay() {
        let mut tracker = LevelLoadTracker::new(LEVEL_LOAD_CLOSE_DELAY_MS);
        tracker.start_client_load(0, Reason::Other);
        tracker.loading_packets_received();
        tracker.player_section_ready();
        tracker.tick_client_load(100, ALIVE);
        assert!(!tracker.is_level_ready(599));
        assert!(tracker.is_level_ready(600));
    }

    #[test]
    fn a_respawn_names_its_screen_by_the_dimensions() {
        let (overworld, nether, end) = (
            "minecraft:overworld",
            "minecraft:the_nether",
            "minecraft:the_end",
        );
        assert_eq!(
            reason_for_respawn(false, nether, overworld),
            Reason::NetherPortal
        );
        assert_eq!(
            reason_for_respawn(false, overworld, nether),
            Reason::NetherPortal
        );
        assert_eq!(reason_for_respawn(false, end, overworld), Reason::EndPortal);
        assert_eq!(reason_for_respawn(false, end, nether), Reason::NetherPortal);
        assert_eq!(
            reason_for_respawn(false, overworld, overworld),
            Reason::Other
        );
        // A death never shows a portal.
        assert_eq!(reason_for_respawn(true, nether, overworld), Reason::Other);
    }
}
