//! The Java mod host in the client (crate `horizon-java-host`, `java-host/`): small Fabric client mods run as
//! their own Java code, and Horizon calls their hooks where vanilla runs the matching code.
//!
//! Strictly opt-in: on the first frame the game folder is checked once for `javamods/*.jar`; without them
//! nothing else happens, ever (no JVM, no calls, no allocations per frame). With them, and a built
//! `javahost/` and a JDK 21, the JVM boots on its own thread while the game runs, and from then on:
//! - each client tick (`tick_remote`): the player, world and inventory go into the snapshot, then
//!   `Minecraft.tick` runs the mods' tick hooks;
//! - each frame, after Horizon's HUD and its native mods' (`render`): `Gui.render` (or, in the inventory, the
//!   facade screen's render) and Horizon draws what the mods drew with its own font and quads;
//! - input while playing or in the inventory (`window_event`): keys, buttons, wheel and cursor go through the
//!   facade's `KeyboardHandler`/`MouseHandler`, where the mods' mixins may consume them;
//! - server custom payloads (`handle_packet`): plugin channels such as Servux's and Carpet's go to the
//!   facade's `ClientCommonPacketListenerImpl.handleCustomPayload`, queued while the host boots or joins;
//! - after every hook, the outbox: clicks a mod made (ItemScroller) are predicted again by Horizon's own menu
//!   engine and sent with the real state id (`remote_menu_slot_clicks`), messages go to the action bar.
//!
//! An error from the host (a JNI failure; the mods' own exceptions are caught on the Java side) stops it for
//! the rest of the session and the game goes on without it.
use super::world_primitives::PrimitiveGeometry;
use super::{Game, Screen};
use horizon_client::biome::{Biomes, GrassModifier};
use horizon_client::block_entity_render::DYES;
use horizon_client::blocks::{BlockFacts, Fluid};
use horizon_client::chunk::{Chunk, LevelShape, Light};
use horizon_client::containers::BlockEntity;
use horizon_client::gizmos::Line;
use horizon_client::hud::{HudBatch, rgba};
use horizon_client::items::{ItemStack, Items};
use horizon_client::lan::chunks::block_entity_type;
use horizon_client::menu::Input;
use horizon_client::mesher::Vertex;
use horizon_client::mobs::EntityTypeFact;
use horizon_client::mobs::spawner::{SpawnDataExt, SpawnerExt};
use horizon_client::models::catalog::{BakedModel, StateChoice};
use horizon_client::ui;
use horizon_client::world::World;
use horizon_client::world_primitives::{
    camera_relative_from_view, vertex_color, world_pipeline_through_walls,
};
use horizon_client_input::events::Event as WindowEvent;
use horizon_java_host::wire::{
    self, DrawOp, JavaBakedModel, JavaBlockModels, JavaCreativeItem, JavaCreativeTab,
    JavaMerchantOffer, JavaModelChoice, JavaModelChoiceGroup, JavaModelQuad, JavaRecipe,
    JavaStateModel, MeshMode, OutboxOp, Snapshot, Stack, Target, WorldBanner, WorldBannerLayer,
    WorldBeehive, WorldBiomeSection, WorldBlock, WorldBlockEntity, WorldBlockEntityData,
    WorldCommandBlock, WorldContainer, WorldContainerSlot, WorldDrawOp, WorldEffect, WorldEntity,
    WorldEntityType, WorldEquipment, WorldFluid, WorldItemStack, WorldLectern, WorldLightSection,
    WorldSection, WorldSign, WorldSignSide, WorldSnapshot, WorldSpawner, WorldTopology, WorldUv,
};
use horizon_protocol::packets::recipes::{
    HolderSet, RecipeBookAdd, RecipeBookRemove, RecipeDisplay, SlotDisplay,
};
use horizon_protocol::quiet;
use horizon_world::registry::{BlockRegistry, BlockStateId};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::PhysicalKey;

enum State {
    /// The game folder was not looked at yet.
    Unchecked,
    /// Not opted in, or stopped.
    Off,
    Booting(horizon_java_host::Booting),
    Running(Box<Running>),
    /// Lent to a hook call (`Game::with_java_host`).
    Busy,
}

/// Server custom payloads waiting for the Java host (or its facade world) to be ready: a mod's
/// login handshake (Servux, Carpet) can arrive while the JVM is still booting, or before the
/// facade's player and connection exist.
struct PendingPayloads {
    entries: VecDeque<(String, Vec<u8>)>,
    bytes: usize,
}

/// Caps on [`PendingPayloads`]: a login handshake is a handful of small payloads. Past either
/// cap a payload is dropped, as the Java outbox drops one on a full buffer.
const PENDING_PAYLOAD_MAX_ENTRIES: usize = 256;
const PENDING_PAYLOAD_MAX_BYTES: usize = 8 << 20;
/// Caps on one frame's Java world draw list: operations and total vertices. Past either, the rest
/// is skipped (logged once).
const WORLD_DRAW_MAX_OPS: usize = 4096;
const WORLD_DRAW_MAX_VERTICES: usize = 131_072;

impl PendingPayloads {
    fn new() -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
        }
    }
    /// Queues `channel`/`data` when both caps allow it; false when it was dropped.
    fn push(&mut self, channel: &str, data: &[u8]) -> bool {
        let len = channel.len().saturating_add(data.len());
        if self.entries.len() >= PENDING_PAYLOAD_MAX_ENTRIES
            || self.bytes.saturating_add(len) > PENDING_PAYLOAD_MAX_BYTES
        {
            return false;
        }
        self.bytes += len;
        self.entries.push_back((channel.to_owned(), data.to_vec()));
        true
    }
    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// The queued payloads, oldest first, emptying the queue.
    fn drain(&mut self) -> Vec<(String, Vec<u8>)> {
        self.bytes = 0;
        self.entries.drain(..).collect()
    }
    fn clear(&mut self) {
        self.bytes = 0;
        self.entries.clear();
    }
}

/// Configuration-phase payloads for the Java host (`Event::Configuring` up to
/// `Event::Joined`/`Reconfigured`): the listener starts on a running host, gets
/// the payloads in order, and finishes with the connection's configuration.
struct JavaConfig {
    /// The connection is in configuration.
    active: bool,
    /// `beginConfiguration` went to the running host for this phase.
    started: bool,
    pending: PendingPayloads,
}
impl JavaConfig {
    fn new() -> Self {
        Self {
            active: false,
            started: false,
            pending: PendingPayloads::new(),
        }
    }
    fn clear(&mut self) {
        self.active = false;
        self.started = false;
        self.pending.clear();
    }
}

thread_local! {
    static HOST: RefCell<State> = const { RefCell::new(State::Unchecked) };
    static PENDING_PAYLOADS: RefCell<PendingPayloads> = RefCell::new(PendingPayloads::new());
    static CONFIG: RefCell<JavaConfig> = RefCell::new(JavaConfig::new());
}

fn clear_config() {
    CONFIG.with(|c| c.borrow_mut().clear());
}

fn queue_pending_payload(channel: &str, data: &[u8]) {
    PENDING_PAYLOADS.with(|p| {
        p.borrow_mut().push(channel, data);
    });
}

fn clear_pending_payloads() {
    PENDING_PAYLOADS.with(|p| p.borrow_mut().clear());
}

fn take_pending_payloads() -> Vec<(String, Vec<u8>)> {
    PENDING_PAYLOADS.with(|p| {
        let mut p = p.borrow_mut();
        if p.is_empty() { Vec::new() } else { p.drain() }
    })
}

struct Running {
    host: horizon_java_host::Host,
    /// Horizon's item ids to the facade's item indices (`Bridge.setItems`).
    items: HashMap<Arc<str>, i32>,
    /// The same registry order, for item draw operations coming back from the facade.
    item_ids: Vec<Arc<str>>,
    /// The dimension the facade's level is in, while in a world.
    level: Option<String>,
    /// The facade screen open: 1 inventory, 2 merchant, 3 crafting table, 4 creative inventory.
    screen: i32,
    pipelines: HashMap<i32, String>,
    /// What was logged once (unsupported packets, ops Horizon does not draw yet).
    logged: HashSet<String>,
    stats_at: Instant,
    world_sync: WorldSync,
    /// The `HudAtlas.revision` of the sprites last sent to the facade (`Bridge.setSprites`).
    sprites_revision: Option<u64>,
    /// The tab list header and footer last sent (`Bridge.tabList`/`tabListJson`): plain
    /// header, plain footer, component JSON header, component JSON footer.
    tab_list_sent: Option<(String, String, String, String)>,
    /// The game time last sent (`Bridge.setTime`).
    time_sent: Option<i64>,
    /// The spawn position last sent (`Bridge.setSpawn`).
    spawn_sent: Option<[i32; 3]>,
    /// The block models last sent (`Bridge.setBlockModels`): render generation, palette hash
    /// and `HudAtlas.revision`.
    models_sent: Option<(u64, u64, u64)>,
    /// The biome palette ids whose colours were last sent (`Bridge.setBiomeColors`).
    biome_colors_sent: Option<Vec<String>>,
    /// The biome zoom seed last sent (`Bridge.setBiomeZoomSeed`).
    zoom_seed_sent: Option<i64>,
    /// The biome blend radius last sent (`Bridge.setBiomeBlend`).
    biome_blend_sent: Option<i32>,
    /// The `Remote.java_recipes_version` last sent (`Bridge.setRecipes`).
    recipes_version: Option<u64>,
    /// A hash of the merchant offers last sent (`Bridge.setMerchantOffers`).
    merchant_sent: Option<u64>,
    /// The `Remote.java_player_list_version` last sent (`Bridge.setPlayerList`).
    player_list_sent: Option<u64>,
    /// The recipe-book settings last sent (`Bridge.setRecipeBookSettings`).
    recipe_book_settings_sent: Option<[(bool, bool); 4]>,
    /// The `Remote.java_ghost_recipe_version` last sent (`Bridge.setGhostRecipe`).
    ghost_recipe_sent: Option<u64>,
    /// The Java screen capture last sent (`Bridge.setScreenItems`): open container id and the
    /// `Remote.java_screen_{open,content,cursor,data,inventory}_version` values sent with it.
    screen_items_sent: Option<(i32, u64, u64, u64, u64, u64)>,
    /// A hash of the creative tabs and permissions last sent (`Bridge.setCreativeTabs`).
    creative_tabs_sent: Option<u64>,
}

/// How often the facade's local world region is refreshed: immediately when the player enters another
/// chunk or dimension, at most once per [`WORLD_CHANGE_MIN_TICKS`] after a block or chunk change, and at
/// least every [`WORLD_RESYNC_TICKS`] as a safety net.
const WORLD_CHANGE_MIN_TICKS: u64 = 4;
const WORLD_RESYNC_TICKS: u64 = 100;
/// Chunks across the snapshot region (5×5 around the player's chunk = 80×80 blocks, ≥32 blocks each way).
const WORLD_REGION_CHUNKS: i32 = 5;
/// Horizontal/vertical radius around the player whose entities go into the snapshot.
const ENTITY_SNAPSHOT_RADIUS: f64 = 64.0;
/// Largest encoded block-model blob sent to the facade; past it the feed is skipped (logged once).
const MAX_BLOCK_MODELS_BYTES: usize = 16 << 20;
/// Most quads one model may carry (`wire::encode_block_models` asserts the 4096 cap).
const MAX_MODEL_QUADS: usize = 4096;
/// Blocks the facade renders without a baked block model.
const MODEL_FEED_SKIP_BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:cave_air",
    "minecraft:void_air",
    "minecraft:water",
    "minecraft:flowing_water",
    "minecraft:lava",
    "minecraft:flowing_lava",
    "minecraft:bubble_column",
];

struct WorldSync {
    sequence: u64,
    last_chunk: Option<(i32, i32)>,
    last_revision: u64,
    last_membership: u64,
    last_entity_sig: u64,
    last_block_entity_sig: u64,
    ticks_since_sync: u64,
    logged_overflow: bool,
}
impl Default for WorldSync {
    fn default() -> Self {
        Self {
            sequence: 0,
            last_chunk: None,
            last_revision: 0,
            last_membership: 0,
            last_entity_sig: 0,
            last_block_entity_sig: 0,
            ticks_since_sync: u64::MAX,
            logged_overflow: false,
        }
    }
}
impl WorldSync {
    /// A dimension changed or the world was left: the next tick writes a fresh region snapshot.
    fn reset(&mut self) {
        self.last_chunk = None;
        self.last_revision = 0;
        self.last_membership = 0;
        self.last_entity_sig = 0;
        self.last_block_entity_sig = 0;
        self.ticks_since_sync = u64::MAX;
    }
}

/// The GLFW key code of a winit key (`events::glfw_key` read backwards), -1 for none.
fn glfw_code(code: winit::keyboard::KeyCode) -> i32 {
    static TABLE: std::sync::OnceLock<HashMap<winit::keyboard::KeyCode, i32>> =
        std::sync::OnceLock::new();
    TABLE
        .get_or_init(|| {
            (0..400)
                .filter_map(|c| horizon_client_input::events::glfw_key(c).map(|k| (k, c)))
                .collect()
        })
        .get(&code)
        .copied()
        .unwrap_or(-1)
}

/// `Font.adjustColor`: a colour with no alpha bits is opaque.
fn adjust_color(argb: u32) -> u32 {
    if argb & 0xFC00_0000 == 0 {
        argb | 0xFF00_0000
    } else {
        argb
    }
}

fn hud_color(argb: u32) -> u32 {
    let [a, r, g, b] = argb.to_be_bytes();
    rgba(r, g, b, a)
}

/// One line segment of a Java world mesh: view-space endpoints mapped back to camera-relative
/// world axes, the first vertex's ARGB colour and the mesh's line width in pixels.
fn java_world_line(
    from: &wire::WorldVertex,
    to: &wire::WorldVertex,
    inv_view: glam::Mat4,
    width: f32,
) -> Line {
    Line {
        start: camera_relative_from_view(inv_view, from.pos).map(f64::from),
        end: camera_relative_from_view(inv_view, to.pos).map(f64::from),
        color: from.argb,
        width,
    }
}

/// The facade `Bridge.openScreen` kind for Horizon's current screen: 1 inventory, 2 merchant,
/// 3 crafting table, 4 creative inventory; 0 closes the facade screen.
fn java_facade_screen(screen: Screen, menu_name: &str) -> i32 {
    match screen {
        Screen::Creative => 4,
        Screen::Inventory => match menu_name {
            "inventory" => 1,
            "minecraft:merchant" => 2,
            "minecraft:crafting" => 3,
            _ => 0,
        },
        _ => 0,
    }
}

impl Game<'_> {
    /// Takes the host out of its cell for one call; None when it is not running (or already lent).
    fn with_java_host<R>(
        &mut self,
        f: impl FnOnce(&mut Game, &mut Running) -> Result<R, String>,
    ) -> Option<R> {
        let state = HOST.with(|h| {
            let mut h = h.borrow_mut();
            match &*h {
                State::Running(_) => Some(std::mem::replace(&mut *h, State::Busy)),
                _ => None,
            }
        })?;
        let State::Running(mut running) = state else {
            return None;
        };
        let r = f(self, &mut running);
        let back = match r {
            Ok(_) => State::Running(running),
            Err(ref e) => {
                eprintln!("[java-host] stopped: {e}");
                clear_pending_payloads();
                clear_config();
                State::Off
            }
        };
        HOST.with(|h| *h.borrow_mut() = back);
        r.ok()
    }

    /// Sends Horizon's shared-atlas sprite rects (`HudAtlas.sprites`) to the facade's
    /// `TextureAtlasSprite` / block-model code; returns the atlas revision sent.
    fn java_host_send_sprites(&self, host: &horizon_java_host::Host) -> Result<u64, String> {
        let atlas = &self.gui.atlas;
        let mut ids: Vec<String> = Vec::with_capacity(atlas.sprites.len());
        let mut rects: Vec<f32> = Vec::with_capacity(atlas.sprites.len() * 6);
        for (id, r) in &atlas.sprites {
            ids.push(id.clone());
            rects.extend_from_slice(&[r.u0, r.v0, r.u1, r.v1, r.w as f32, r.h as f32]);
        }
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        host.set_sprites(&refs, &rects)?;
        Ok(atlas.revision)
    }

    /// Starts the host on the first call if the game folder opted in, and attaches it once it has booted.
    fn java_host_poll(&mut self) {
        let attach = HOST.with(|h| {
            let mut h = h.borrow_mut();
            match &mut *h {
                State::Unchecked => {
                    let dir = std::env::current_dir().unwrap_or_default();
                    *h = match horizon_java_host::discover(&dir) {
                        None => {
                            clear_pending_payloads();
                            clear_config();
                            State::Off
                        }
                        Some(Err(e)) => {
                            eprintln!("[java-host] not started: {e}");
                            clear_pending_payloads();
                            clear_config();
                            State::Off
                        }
                        Some(Ok(mut cfg)) => {
                            let items = self.items();
                            cfg.initial_items = items
                                .registry_order
                                .iter()
                                .map(|id| {
                                    let max =
                                        items.items.get(id).map_or(64, |i| i.max_stack as i32);
                                    (id.to_string(), max)
                                })
                                .collect();
                            eprintln!(
                                "[java-host] starting: {} with JDK {}",
                                cfg.mods_dir.display(),
                                cfg.jdk.display()
                            );
                            State::Booting(horizon_java_host::start(cfg))
                        }
                    };
                    None
                }
                State::Booting(b) => match b.poll() {
                    None => None,
                    Some(Err(e)) => {
                        eprintln!("[java-host] did not start: {e}");
                        clear_pending_payloads();
                        clear_config();
                        *h = State::Off;
                        None
                    }
                    Some(Ok(host)) => {
                        *h = State::Busy;
                        Some(host)
                    }
                },
                _ => None,
            }
        });
        let Some(mut host) = attach else {
            return;
        };
        let attached = (|| -> Result<Running, String> {
            host.attach()?;
            let items = self.items();
            let item_ids = items.registry_order.clone();
            let ids: Vec<&str> = item_ids.iter().map(|i| &**i).collect();
            let max: Vec<i32> = items
                .registry_order
                .iter()
                .map(|i| items.items.get(i).map_or(64, |info| info.max_stack as i32))
                .collect();
            host.set_items(&ids, &max)?;
            let font = &self.gui.atlas.font;
            let style = horizon_client::text::Style::default();
            let advances: Vec<f32> = (0u32..0x0530)
                .map(|c| char::from_u32(c).map_or(6.0, |c| font.advance(c, &style)))
                .collect();
            host.set_font(&advances)?;
            let sprites_revision = self.java_host_send_sprites(&host)?;
            let index = items
                .registry_order
                .iter()
                .enumerate()
                .map(|(i, id)| (id.clone(), i as i32))
                .collect();
            eprintln!(
                "[java-host] running: booted in {:.2} s; {}",
                host.boot_time.as_secs_f64(),
                host.stats().unwrap_or_default()
            );
            Ok(Running {
                host,
                items: index,
                item_ids,
                level: None,
                screen: 0,
                pipelines: HashMap::new(),
                logged: HashSet::new(),
                stats_at: Instant::now(),
                world_sync: WorldSync::default(),
                sprites_revision: Some(sprites_revision),
                tab_list_sent: None,
                time_sent: None,
                spawn_sent: None,
                models_sent: None,
                biome_colors_sent: None,
                zoom_seed_sent: None,
                biome_blend_sent: None,
                recipes_version: None,
                merchant_sent: None,
                player_list_sent: None,
                recipe_book_settings_sent: None,
                ghost_recipe_sent: None,
                screen_items_sent: None,
                creative_tabs_sent: None,
            })
        })();
        HOST.with(|h| {
            *h.borrow_mut() = match attached {
                Ok(r) => State::Running(Box::new(r)),
                Err(e) => {
                    eprintln!("[java-host] could not attach: {e}");
                    clear_pending_payloads();
                    clear_config();
                    State::Off
                }
            }
        });
    }

    /// The server entered configuration (`Event::Configuring`/`Reconfiguring`): the mods'
    /// Fabric configuration listener starts on the running host, or as soon as it runs.
    pub(super) fn java_host_begin_configuration(&mut self) {
        CONFIG.with(|c| {
            let mut c = c.borrow_mut();
            if !c.active {
                c.clear();
                c.active = true;
            }
        });
        let _ = self.with_java_host(|game, running| game.java_host_config_step(running));
    }

    /// A configuration-phase custom payload from the server (Fabric mods' configuration
    /// channels, brand included): queued for the host's listener, draining at once if it runs.
    pub(super) fn java_host_config_payload(&mut self, channel: &str, data: &[u8]) {
        CONFIG.with(|c| {
            let mut c = c.borrow_mut();
            c.active = true;
            c.pending.push(channel, data);
        });
        let _ = self.with_java_host(|game, running| game.java_host_config_step(running));
    }

    /// The connection left configuration (`Event::Joined`/`Reconfigured`): finish the mods'
    /// configuration listener once the running host has taken what was queued.
    pub(super) fn java_host_end_configuration(&mut self) {
        let active = CONFIG.with(|c| c.borrow().active);
        if active {
            let _ = self.with_java_host(|game, running| {
                game.java_host_config_step(running)?;
                let started = CONFIG.with(|c| c.borrow().started);
                if started {
                    running.host.finish_configuration()?;
                    game.java_host_outbox(running)?;
                }
                Ok(())
            });
        }
        clear_config();
    }

    /// The connection ended before configuration finished (`Event::Disconnected`): abort
    /// the mods' configuration listener and drop what was queued for it.
    pub(super) fn java_host_abort_configuration(&mut self) {
        let active = CONFIG.with(|c| c.borrow().active);
        if active {
            let _ = self.with_java_host(|game, running| {
                let started = CONFIG.with(|c| c.borrow().started);
                if started {
                    running.host.abort_configuration()?;
                    game.java_host_outbox(running)?;
                }
                Ok(())
            });
        }
        clear_config();
    }

    /// Advances the Java configuration phase on a running host: starts the listener lazily,
    /// hands it the queued configuration payloads in order, and drains the mods' outbox.
    fn java_host_config_step(&mut self, running: &mut Running) -> Result<(), String> {
        let active = CONFIG.with(|c| c.borrow().active);
        if !active {
            return Ok(());
        }
        let started = CONFIG.with(|c| c.borrow().started);
        if !started {
            running.host.begin_configuration()?;
            CONFIG.with(|c| {
                let mut c = c.borrow_mut();
                if c.active {
                    c.started = true;
                }
            });
        }
        let pending = CONFIG.with(|c| {
            let mut c = c.borrow_mut();
            if c.active {
                c.pending.drain()
            } else {
                Vec::new()
            }
        });
        for (channel, data) in pending {
            running.host.config_payload(&channel, &data)?;
        }
        self.java_host_outbox(running)?;
        Ok(())
    }

    /// A play custom payload from the server for the Java mods (Servux, Carpet): the facade's
    /// `ClientCommonPacketListenerImpl.handleCustomPayload` (`Bridge.customPayload`). The facade
    /// takes one only while its player and connection exist, so a payload that arrives while the
    /// host is not opted in is dropped, and one that arrives while it boots or before its facade
    /// joined the world waits in [`PENDING_PAYLOADS`] and goes out from [`Self::java_host_world`]
    /// once it has joined.
    pub(super) fn java_host_custom_payload(&mut self, channel: &str, data: &[u8]) {
        enum Route {
            /// The host is running with a facade level: hand it over now.
            Host,
            /// Not ready yet: keep it for when the host has joined the world.
            Queue,
            /// Not opted in, or stopped: nothing will ever read it.
            Drop,
        }
        let route = HOST.with(|h| match &*h.borrow() {
            State::Running(r) if r.level.is_some() => Route::Host,
            State::Running(_) | State::Booting(_) | State::Unchecked | State::Busy => Route::Queue,
            State::Off => Route::Drop,
        });
        match route {
            Route::Host => {
                // An error stops the host, as with every other hook.
                let _ =
                    self.with_java_host(|_, running| running.host.custom_payload(channel, data));
            }
            Route::Queue => queue_pending_payload(channel, data),
            Route::Drop => {}
        }
    }

    fn java_stack(&self, running: &Running, s: &Option<ItemStack>) -> Stack {
        let Some(s) = s.as_ref().filter(|s| s.count > 0) else {
            return Stack::EMPTY;
        };
        let Some(&item) = running.items.get(&s.item) else {
            return Stack::EMPTY;
        };
        let item_max = self.items().items.get(&s.item).map_or(0, |i| i.max_damage);
        let max_damage = horizon_client::item_render::cit::stack_max_damage(s, item_max);
        Stack {
            item,
            count: s.count as i32,
            max_stack: s.max_stack_size(self.items()) as i32,
            components: item_stack_components_hash(s),
            damage: s.damage.min(i32::MAX as u32) as i32,
            max_damage: if item_max == 0 {
                0
            } else {
                max_damage.min(i32::MAX as u32) as i32
            },
        }
    }

    /// The raw network NBT of a non-empty stack whose item is in the facade's item list, for the
    /// snapshot's sparse stack NBT tail; None for an empty or unregistered stack.
    fn java_stack_nbt(&self, running: &Running, s: &Option<ItemStack>) -> Option<Vec<u8>> {
        stack_nbt_for(&running.items, s)
    }

    /// The facade's world follows Horizon's: joined, changed dimension, left.
    fn java_host_world(&mut self, running: &mut Running) -> Result<(), String> {
        // Resource reloads replace the atlas: send the new sprite rects once.
        if running.sprites_revision != Some(self.gui.atlas.revision) {
            let revision = self.java_host_send_sprites(&running.host)?;
            running.sprites_revision = Some(revision);
        }
        // Not connected to a server: payloads queued before the last leave can never be answered.
        if self.remote.is_none() {
            clear_pending_payloads();
            clear_config();
        }
        // The mods' configuration phase (`Bridge.beginConfiguration`): on a running host
        // this starts lazily, sends the queued configuration payloads and their outbox.
        self.java_host_config_step(running)?;
        let now = self
            .remote
            .as_ref()
            .filter(|r| r.has_level() && self.player.is_some())
            .map(|r| (r.level.clone(), r.java_host_view().0));
        match (now, running.level.clone()) {
            (Some((dim, uuid)), None) => {
                let name = self
                    .remote
                    .as_ref()
                    .map(|r| r.profile_name.clone())
                    .unwrap_or_default();
                let u = format!("{uuid:032x}");
                let uuid = format!(
                    "{}-{}-{}-{}-{}",
                    &u[0..8],
                    &u[8..12],
                    &u[12..16],
                    &u[16..20],
                    &u[20..32]
                );
                running.host.join_world(&dim, &name, &uuid)?;
                running.level = Some(dim);
                running.world_sync.reset();
                running.tab_list_sent = None;
                running.time_sent = None;
                running.spawn_sent = None;
                running.models_sent = None;
                running.biome_colors_sent = None;
                running.zoom_seed_sent = None;
                running.biome_blend_sent = None;
                running.recipes_version = None;
                running.merchant_sent = None;
                running.player_list_sent = None;
                running.recipe_book_settings_sent = None;
                running.ghost_recipe_sent = None;
                running.screen_items_sent = None;
                running.creative_tabs_sent = None;
            }
            (Some((dim, _)), Some(was)) if dim != was => {
                running.host.set_level(&dim)?;
                running.level = Some(dim);
                running.world_sync.reset();
                running.player_list_sent = None;
                running.recipe_book_settings_sent = None;
                running.ghost_recipe_sent = None;
                running.screen_items_sent = None;
                running.zoom_seed_sent = None;
                running.biome_blend_sent = None;
                running.creative_tabs_sent = None;
            }
            (None, Some(_)) => {
                running.host.disconnect()?;
                running.level = None;
                running.screen = 0;
                running.world_sync.reset();
                running.tab_list_sent = None;
                running.time_sent = None;
                running.spawn_sent = None;
                running.models_sent = None;
                running.biome_colors_sent = None;
                running.zoom_seed_sent = None;
                running.biome_blend_sent = None;
                running.recipes_version = None;
                running.merchant_sent = None;
                running.player_list_sent = None;
                running.recipe_book_settings_sent = None;
                running.ghost_recipe_sent = None;
                running.screen_items_sent = None;
                running.creative_tabs_sent = None;
                // Payloads from the server just left have nowhere to go.
                clear_pending_payloads();
                clear_config();
            }
            _ => {}
        }
        // Custom payloads that arrived before the host or its facade world was ready
        // (`java_host_custom_payload`): the facade wants a player and connection first.
        if running.level.is_some() {
            // The biome zoom seed and blend radius the facade's Level uses for zoomed biome
            // lookups and tint averaging follow Horizon's streaming settings.
            let zoom_seed = self.streaming.biome_zoom.seed();
            if running.zoom_seed_sent != Some(zoom_seed) {
                running.host.set_biome_zoom_seed(zoom_seed)?;
                running.zoom_seed_sent = Some(zoom_seed);
            }
            let biome_blend = self.settings.biome_blend;
            if running.biome_blend_sent != Some(biome_blend) {
                running.host.set_biome_blend(biome_blend)?;
                running.biome_blend_sent = Some(biome_blend);
            }
            for (channel, data) in take_pending_payloads() {
                running.host.custom_payload(&channel, &data)?;
            }
            // The crafting recipes the server's recipe book sent follow its edits.
            if let Some(r) = self.remote.as_ref() {
                let version = r.java_recipes_version;
                if running.recipes_version != Some(version) {
                    let data = wire::encode_recipes(&r.java_recipes);
                    running.host.set_recipes(&data)?;
                    running.recipes_version = Some(version);
                }
            }
            // The player list the tab overlay and HUDs read follows the server's PlayerInfo
            // packets.
            if let Some(r) = self.remote.as_ref() {
                let version = r.java_player_list_version;
                if running.player_list_sent != Some(version) {
                    let entries = r.java_player_list();
                    let data = wire::encode_player_list(&entries);
                    running.host.set_player_list(&data)?;
                    running.player_list_sent = Some(version);
                }
            }
            // The recipe book's open and filtering flags and the open menu's ghost recipe.
            if let Some(r) = self.remote.as_ref() {
                if let Some(books) = r.java_recipe_book_settings
                    && running.recipe_book_settings_sent != Some(books)
                {
                    let data = wire::encode_recipe_book_settings(&books);
                    running.host.set_recipe_book_settings(&data)?;
                    running.recipe_book_settings_sent = Some(books);
                }
                if r.java_recipe_book_settings.is_none() {
                    running.recipe_book_settings_sent = None;
                }
                let version = r.java_ghost_recipe_version;
                if running.ghost_recipe_sent != Some(version) {
                    if let Some((container, recipe)) = &r.java_ghost_recipe
                        && let Some(data) = wire::encode_ghost_recipe(*container, recipe)
                    {
                        running.host.set_ghost_recipe(&data)?;
                    }
                    running.ghost_recipe_sent = Some(version);
                }
            }
            // The tab list, time, spawn and system chat the HUDs read follow the server.
            let want = self.remote.as_ref().map(|r| {
                (
                    r.java_tab_header.clone(),
                    r.java_tab_footer.clone(),
                    r.java_tab_header_json.clone(),
                    r.java_tab_footer_json.clone(),
                )
            });
            if let Some(want) = want
                && running.tab_list_sent.as_ref() != Some(&want)
            {
                if !want.2.is_empty() || !want.3.is_empty() {
                    running.host.tab_list_json(&want.2, &want.3)?;
                } else {
                    running.host.tab_list(&want.0, &want.1)?;
                }
                running.tab_list_sent = Some(want);
            }
            if let Some(time) = self.remote.as_ref().and_then(|r| r.java_set_time)
                && running.time_sent != Some(time)
            {
                running.host.set_time(time)?;
                running.time_sent = Some(time);
            }
            if let Some([x, y, z]) = self.remote.as_ref().and_then(|r| r.java_set_spawn)
                && running.spawn_sent != Some([x, y, z])
            {
                running.host.set_spawn(x, y, z)?;
                running.spawn_sent = Some([x, y, z]);
            }
            let chat: Vec<(String, String, bool)> = self
                .remote
                .as_mut()
                .map(|r| r.java_system_chat.drain(..).collect())
                .unwrap_or_default();
            for (text, json, overlay) in chat {
                if !json.is_empty() {
                    running.host.system_chat_json(&json, overlay)?;
                } else {
                    running.host.system_chat(&text, overlay)?;
                }
            }
            let player_chat: Vec<_> = self
                .remote
                .as_mut()
                .map(|r| r.java_player_chat.drain(..).collect())
                .unwrap_or_default();
            for entry in player_chat {
                if !entry.json.is_empty() {
                    running.host.player_chat_json(
                        &entry.json,
                        &entry.signature,
                        i32::from(entry.tag),
                    )?;
                }
            }
            // The creative tabs and operator-item permissions the facade's creative screen reads.
            let (creative_tabs, has_permissions, creative_hash) = self.java_host_creative_tabs();
            if running.creative_tabs_sent != Some(creative_hash) {
                match wire::encode_creative_tabs(&creative_tabs, has_permissions) {
                    Some(data) => running.host.set_creative_tabs(&data)?,
                    None => {
                        if running.logged.insert("creative tabs".into()) {
                            eprintln!(
                                "[java-host] creative tabs do not fit the wire layout; skipped"
                            );
                        }
                    }
                }
                running.creative_tabs_sent = Some(creative_hash);
            }
        }
        // The facade screen follows Horizon's: the player's inventory, the merchant or crafting
        // menu a server opened over it, the creative inventory, or none.
        let (menu_container, menu_name) = self.remote_menu();
        let want = if running.level.is_some() {
            java_facade_screen(self.screen, menu_name.as_str())
        } else {
            0
        };
        if want == 2 {
            let offers = self
                .station
                .as_ref()
                .and_then(|s| s.merchant.as_ref())
                .map(|m| m.session.offers.as_slice())
                .unwrap_or(&[]);
            let (offers, hash) = wire_merchant_offers(offers);
            if running.merchant_sent != Some(hash) || running.screen != 2 {
                let data = wire::encode_merchant_offers(&offers);
                running.host.set_merchant_offers(&data)?;
                running.merchant_sent = Some(hash);
            }
        } else {
            running.merchant_sent = None;
        }
        if want != running.screen {
            if want == 0 {
                running.host.close_screen()?;
            } else {
                let (x, y) = self.cursor;
                running.host.mouse_move(f64::from(x), f64::from(y))?;
                running.host.open_screen_with(want, menu_container, "")?;
            }
            running.screen = want;
            running.screen_items_sent = None;
        }
        // Screen item capture: forward the open menu's content, slots, cursor, data, the
        // inventory menu and player inventory slots to the facade as they change.
        if running.level.is_some()
            && let Some(r) = self.remote.as_ref()
        {
            let key = (
                r.java_screen_open,
                r.java_screen_open_version,
                r.java_screen_content_version,
                r.java_screen_cursor_version,
                r.java_screen_data_version,
                r.java_screen_inventory_version,
            );
            if running.screen_items_sent != Some(key) {
                let items = Some(self.items());
                let to_wire = |stack: &Option<ItemStack>| -> Option<WorldItemStack> {
                    stack
                        .as_ref()
                        .filter(|s| s.count > 0)
                        .map(|s| wire_item_stack(s, items))
                };
                let dense = |slots: &[Option<ItemStack>]| -> Vec<Option<WorldItemStack>> {
                    slots
                        .iter()
                        .take(wire::screen::MAX_SLOTS)
                        .map(|stack| {
                            stack
                                .as_ref()
                                .filter(|s| s.count > 0)
                                .map(|s| wire_item_stack(s, items))
                        })
                        .collect()
                };
                let mut ops = Vec::new();
                let open = r.java_screen_open;
                let open_slots = if open == 0 {
                    &r.java_inv_slots
                } else {
                    &r.java_screen_slots
                };
                let open_carried = if open == 0 {
                    &r.java_inv_carried
                } else {
                    &r.java_screen_carried
                };
                let open_state = if open == 0 {
                    r.java_inv_state
                } else {
                    r.java_screen_state
                };
                if open != 0 || !open_slots.is_empty() {
                    ops.push(wire::ScreenOp::Content {
                        container_id: open,
                        state_id: open_state,
                        slots: dense(open_slots),
                        carried: to_wire(open_carried),
                    });
                    ops.push(wire::ScreenOp::Cursor {
                        stack: to_wire(open_carried),
                    });
                    for (&data_id, &value) in &r.java_screen_data {
                        ops.push(wire::ScreenOp::Data {
                            container_id: open,
                            data_id,
                            value,
                        });
                    }
                }
                if open != 0 && !r.java_inv_slots.is_empty() {
                    ops.push(wire::ScreenOp::Content {
                        container_id: 0,
                        state_id: r.java_inv_state,
                        slots: dense(&r.java_inv_slots),
                        carried: to_wire(&r.java_inv_carried),
                    });
                }
                if !r.java_player_inventory.is_empty() {
                    for (slot, stack) in r
                        .java_player_inventory
                        .iter()
                        .take((wire::screen::MAX_INVENTORY_SLOT + 1) as usize)
                        .enumerate()
                    {
                        ops.push(wire::ScreenOp::Inventory {
                            slot: slot as i32,
                            stack: to_wire(stack),
                        });
                    }
                }
                if !ops.is_empty() {
                    match wire::encode_screen_ops(&ops) {
                        Some(data) => running.host.set_screen_items(&data)?,
                        None => {
                            if running.logged.insert("screen items".into()) {
                                eprintln!(
                                    "[java-host] screen items do not fit the wire layout; skipped"
                                );
                            }
                        }
                    }
                }
                running.screen_items_sent = Some(key);
            }
        }
        Ok(())
    }

    /// The client tick (`Minecraft.tick`): the snapshot, then the mods' tick hooks.
    pub(super) fn java_host_tick(&mut self) {
        self.with_java_host(|game, running| {
            game.java_host_world(running)?;
            if running.level.is_none() {
                return Ok(());
            }
            game.java_host_sync_world(running);
            let snapshot = game.java_snapshot(running);
            running.host.write_snapshot(&snapshot);
            running.host.tick()?;
            game.java_host_outbox(running)?;
            if running.stats_at.elapsed() > Duration::from_secs(60) {
                running.stats_at = Instant::now();
                let (tm, tp) = horizon_java_host::Timings::summary(&running.host.timings.tick);
                let (fm, fp) = horizon_java_host::Timings::summary(&running.host.timings.frame);
                eprintln!(
                    "[java-host] tick median {tm:.1} us p99 {tp:.1} us; frame median {fm:.1} us p99 {fp:.1} us; {}",
                    running.host.stats().unwrap_or_default()
                );
            }
            Ok(())
        });
    }

    fn java_snapshot(&self, running: &Running) -> Snapshot {
        let mut s = Snapshot::default();
        if let Some(p) = self.player.as_ref() {
            s.flags = if p.ground.on_ground {
                wire::snap::F_GROUND
            } else {
                0
            } | if p.pose == horizon_client::pose::Pose::Crouching {
                wire::snap::F_CROUCH
            } else {
                0
            } | if p.sprinting { wire::snap::F_SPRINT } else { 0 };
            s.pos = [p.position.x, p.position.y, p.position.z];
            s.velocity = [p.velocity.x, p.velocity.y, p.velocity.z];
        }
        s.old = [
            self.previous_position.x,
            self.previous_position.y,
            self.previous_position.z,
        ];
        s.rot = [self.yaw, self.pitch];
        s.game_time = self.world.game_time;
        s.day_time = self.world.day_time;
        s.game_mode = match self.mode {
            horizon_client::command::args::GameMode::Survival => 0,
            horizon_client::command::args::GameMode::Creative => 1,
            horizon_client::command::args::GameMode::Adventure => 2,
            horizon_client::command::args::GameMode::Spectator => 3,
        };
        s.selected = self.selected as i32;
        s.container = self.remote_menu().0;
        s.state_id = self.remote.as_ref().map_or(0, |r| r.java_host_view().1);
        s.carried = self.java_stack(running, &self.carried);
        if let Some(nbt) = self.java_stack_nbt(running, &self.carried) {
            s.stack_nbt.push((0, nbt));
        }
        if let Some(hit) = self.pick() {
            let face = match hit.face {
                [0, -1, 0] => 0,
                [0, 1, 0] => 1,
                [0, 0, -1] => 2,
                [0, 0, 1] => 3,
                [-1, 0, 0] => 4,
                _ => 5,
            };
            s.target = Target {
                kind: 1,
                pos: hit.pos,
                face,
                point: hit.point,
            };
        }
        // Inventory slots: 0-35 as Horizon keeps them, 36-39 feet to head, 40 the off hand.
        // `stack_nbt` index 0 is the carried stack and 1+i is `slots[i]`, strictly increasing.
        s.slots.reserve(41);
        for i in 0..36 {
            let slot = self.inventory.get(i).unwrap_or(&None);
            s.slots.push(self.java_stack(running, slot));
            if let Some(nbt) = self.java_stack_nbt(running, slot) {
                s.stack_nbt.push(((i + 1) as u16, nbt));
            }
        }
        for i in 0..4 {
            let slot = &self.armor[3 - i];
            s.slots.push(self.java_stack(running, slot));
            if let Some(nbt) = self.java_stack_nbt(running, slot) {
                s.stack_nbt.push(((37 + i) as u16, nbt));
            }
        }
        let slot = &self.offhand;
        s.slots.push(self.java_stack(running, slot));
        if let Some(nbt) = self.java_stack_nbt(running, slot) {
            s.stack_nbt.push((41, nbt));
        }
        let (tick, entries) = self.cooldowns.snapshot();
        s.cooldown_tick = tick;
        s.cooldowns = entries
            .into_iter()
            .map(|(group, start, end)| wire::Cooldown {
                group: group.to_string(),
                start,
                end,
            })
            .collect();
        s
    }

    /// Sends the player's local 5×5 chunk region (80×80 blocks) and nearby entities to the facade when
    /// they moved to another chunk or dimension, when a block, chunk or entity changed (at most every
    /// [`WORLD_CHANGE_MIN_TICKS`]), and as a periodic safety net.
    fn java_host_sync_world(&self, running: &mut Running) {
        let Some(p) = self.player.as_ref() else {
            return;
        };
        let chunk = (
            (p.position.x.floor() as i32) >> 4,
            (p.position.z.floor() as i32) >> 4,
        );
        let revision = self.world.revision;
        let membership = self.world.chunks.membership_revision();
        let entity_sig = self.java_host_entity_signature();
        let raw_block_entity_nbt = self.remote.as_ref().map(|r| &r.java_block_entity_nbt);
        let block_entity_nbt_version = self
            .remote
            .as_ref()
            .map_or(0, |r| r.java_block_entity_nbt_version);
        let radius = WORLD_REGION_CHUNKS / 2;
        let region_size = WORLD_REGION_CHUNKS * 16;
        let (region_x, region_z) = ((chunk.0 - radius) * 16, (chunk.1 - radius) * 16);
        let block_entity_sig = world_block_entity_signature(
            &self.world,
            self.pack.assets.registry,
            Some(self.items()),
            raw_block_entity_nbt,
            block_entity_nbt_version,
            region_x,
            region_z,
            region_size,
            region_size,
        );
        // A resource reload changes the baked models (generation) or the atlas (revision):
        // rebuild the snapshot so the model feed runs again.
        let models_stale = running.models_sent.is_some_and(|(g, _, rev)| {
            g != self.pack.render.generation || rev != self.gui.atlas.revision
        });
        let sync = &mut running.world_sync;
        sync.ticks_since_sync = sync.ticks_since_sync.saturating_add(1);
        let moved_chunk = sync.last_chunk != Some(chunk);
        let changed = sync.last_revision != revision
            || sync.last_membership != membership
            || sync.last_entity_sig != entity_sig
            || sync.last_block_entity_sig != block_entity_sig;
        let due = moved_chunk
            || (changed && sync.ticks_since_sync >= WORLD_CHANGE_MIN_TICKS)
            || models_stale
            || sync.ticks_since_sync >= WORLD_RESYNC_TICKS;
        if !due {
            return;
        }
        let sequence = sync.sequence.wrapping_add(1);
        let ambient_light = self
            .remote
            .as_ref()
            .map_or(0.0, |r| r.dimension.ambient_light);
        let (entity_types, entities) = build_world_entities(
            self,
            [p.position.x, p.position.y, p.position.z],
            self.res.entity_facts(),
        );
        let Some(snapshot) = build_world_snapshot(
            &self.world,
            self.pack.assets.registry,
            self.res.facts(),
            Some(self.items()),
            raw_block_entity_nbt,
            world_biomes!(self),
            chunk,
            sequence,
            ambient_light,
            entity_types,
            entities,
        ) else {
            if !sync.logged_overflow {
                sync.logged_overflow = true;
                eprintln!(
                    "[java-host] world snapshot does not fit the {} byte buffer; keeping the previous one",
                    wire::world::BUFFER_LEN
                );
            }
            sync.last_chunk = Some(chunk);
            sync.last_revision = revision;
            sync.last_membership = membership;
            sync.last_entity_sig = entity_sig;
            sync.last_block_entity_sig = block_entity_sig;
            sync.ticks_since_sync = 0;
            return;
        };
        let wrote = running.host.write_world(&snapshot);
        if wrote {
            sync.sequence = sequence;
            sync.last_chunk = Some(chunk);
            sync.last_revision = revision;
            sync.last_membership = membership;
            sync.last_entity_sig = entity_sig;
            sync.last_block_entity_sig = block_entity_sig;
            sync.ticks_since_sync = 0;
            sync.logged_overflow = false;
        } else if !sync.logged_overflow {
            sync.logged_overflow = true;
            eprintln!(
                "[java-host] world snapshot does not fit the {} byte buffer; keeping the previous one",
                wire::world::BUFFER_LEN
            );
        }
        if wrote {
            self.java_host_send_models(running, &snapshot);
            self.java_host_send_biome_colors(running, &snapshot);
        }
    }

        /// Sends the registry's baked block models to the facade when the resource generation, the
    /// palette or the atlas changed.
    fn java_host_send_models(&self, running: &mut Running, snapshot: &WorldSnapshot) {
        let generation = self.pack.render.generation;
        let atlas_revision = self.gui.atlas.revision;
        let palette_hash = palette_signature(&snapshot.palette);
        let key = (generation, palette_hash, atlas_revision);
        if running.models_sent == Some(key) {
            return;
        }
        let models = build_block_models(self);
        let data = wire::encode_block_models(&models);
        if data.len() > MAX_BLOCK_MODELS_BYTES {
            if running.logged.insert("block models too large".into()) {
                eprintln!(
                    "[java-host] block models are {} bytes, past the {} byte cap; not sent",
                    data.len(),
                    MAX_BLOCK_MODELS_BYTES
                );
            }
            running.models_sent = Some(key);
            return;
        }
        match running.host.set_block_models(&data) {
            Ok(()) => {}
            Err(e) => {
                if running.logged.insert("block models".into()) {
                    eprintln!("[java-host] setBlockModels failed: {e}");
                }
            }
        }
        running.models_sent = Some(key);
    }

    /// Sends the biome colours of the snapshot's biome palette to the facade when the palette
    /// changed.
    fn java_host_send_biome_colors(&self, running: &mut Running, snapshot: &WorldSnapshot) {
        if running.biome_colors_sent.as_deref() == Some(snapshot.biome_palette.as_slice()) {
            return;
        }
        let biomes: &Biomes = world_biomes!(self);
        let mut ids: Vec<String> = Vec::new();
        let mut colors: Vec<i32> = Vec::new();
        let mut modifiers: Vec<u8> = Vec::new();
        let mut temperatures: Vec<f32> = Vec::new();
        let mut downfalls: Vec<f32> = Vec::new();
        for name in &snapshot.biome_palette {
            if name.is_empty() {
                continue;
            }
            let Some(&id) = biomes.index.get(name) else {
                continue;
            };
            let Some(info) = biomes.list.get(usize::from(id)) else {
                continue;
            };
            ids.push(name.clone());
            colors.extend_from_slice(&[
                info.grass as i32,
                info.foliage as i32,
                info.dry_foliage as i32,
                info.water as i32,
                info.sky.unwrap_or(0) as i32,
                info.fog.unwrap_or(0) as i32,
                info.water_fog as i32,
            ]);
            modifiers.push(match info.modifier {
                GrassModifier::None => 0,
                GrassModifier::DarkForest => 1,
                GrassModifier::Swamp => 2,
            });
            temperatures.push(info.temperature);
            downfalls.push(info.downfall);
        }
        if !ids.is_empty() {
            let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
            match running.host.set_biome_colors(&refs, &colors) {
                Ok(()) => {}
                Err(e) => {
                    if running.logged.insert("biome colors".into()) {
                        eprintln!("[java-host] setBiomeColors failed: {e}");
                    }
                }
            }
            match running
                .host
                .set_biome_climate(&refs, &modifiers, &temperatures, &downfalls)
            {
                Ok(()) => {}
                Err(e) => {
                    if running.logged.insert("biome climate".into()) {
                        eprintln!("[java-host] setBiomeClimate failed: {e}");
                    }
                }
            }
        }
        running.biome_colors_sent = Some(snapshot.biome_palette.clone());
    }

    /// A cheap hash of what the entity snapshot carries, so entity movement triggers a resync on the
    /// same throttled cadence as block changes.
    fn java_host_entity_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        if let Some(p) = self.player.as_ref() {
            p.entity_id.hash(&mut h);
            self.record_entity_flags().hash(&mut h);
            p.position.x.to_bits().hash(&mut h);
            p.position.y.to_bits().hash(&mut h);
            p.position.z.to_bits().hash(&mut h);
            self.yaw.to_bits().hash(&mut h);
            self.pitch.to_bits().hash(&mut h);
            p.head_yaw.to_bits().hash(&mut h);
            p.dimensions.width.to_bits().hash(&mut h);
            p.dimensions.height.to_bits().hash(&mut h);
            p.dimensions.eye_height.to_bits().hash(&mut h);
            p.health.health().to_bits().hash(&mut h);
            p.health.absorption().to_bits().hash(&mut h);
            p.velocity.x.to_bits().hash(&mut h);
            p.velocity.y.to_bits().hash(&mut h);
            p.velocity.z.to_bits().hash(&mut h);
            (p.pose as u8, self.riding).hash(&mut h);
            (
                p.sprinting,
                p.shift_key_down,
                p.swimming,
                p.spectator,
                p.sleeping,
                p.fall_flying,
            )
                .hash(&mut h);
            self.potions.effects.list.len().hash(&mut h);
            for fx in &self.potions.effects.list {
                fx.id.hash(&mut h);
                fx.amplifier.hash(&mut h);
                fx.duration.hash(&mut h);
                (fx.ambient, fx.visible).hash(&mut h);
            }
            hash_equipment_slot(
                &mut h,
                self.inventory.get(self.selected).and_then(|s| s.as_ref()),
            );
            hash_equipment_slot(&mut h, self.offhand.as_ref());
            for slot in &self.armor {
                hash_equipment_slot(&mut h, slot.as_ref());
            }
        }
        self.mobs.len().hash(&mut h);
        for m in &self.mobs {
            m.id.hash(&mut h);
            m.kind.id.hash(&mut h);
            m.position.x.to_bits().hash(&mut h);
            m.position.y.to_bits().hash(&mut h);
            m.position.z.to_bits().hash(&mut h);
            m.velocity.x.to_bits().hash(&mut h);
            m.velocity.y.to_bits().hash(&mut h);
            m.velocity.z.to_bits().hash(&mut h);
            m.yaw.to_bits().hash(&mut h);
            m.head_pitch.to_bits().hash(&mut h);
            m.body_yaw.to_bits().hash(&mut h);
            m.head_yaw.to_bits().hash(&mut h);
            m.health.to_bits().hash(&mut h);
            m.absorption.to_bits().hash(&mut h);
            (
                m.invisible,
                m.glowing,
                m.on_ground,
                m.removed,
                m.extra.crouching,
                m.extra.sprinting,
            )
                .hash(&mut h);
            (m.extra.pose, m.extra.synced_pose).hash(&mut h);
            (m.extra.mount, m.extra.rider).hash(&mut h);
            (
                m.extra.variant,
                m.extra.variant2,
                m.extra.variant3,
                m.extra.color,
                m.extra.size,
            )
                .hash(&mut h);
            (
                m.extra.tame,
                m.extra.sitting,
                m.extra.sheared,
                m.extra.saddled,
                m.extra.chested,
                m.extra.player_created,
                m.extra.charged,
                m.extra.flag,
                m.extra.relax_one,
            )
                .hash(&mut h);
            m.extra.owner.hash(&mut h);
            hash_mob_leash(&mut h, m.extra.leash, m.extra.leash_pending);
            horizon_client::mobs::villager::xp(m).hash(&mut h);
            (m.extra.effects.len(), m.extra.effect_ambient).hash(&mut h);
            for &(id, _, amplifier) in &m.extra.effects {
                id.hash(&mut h);
                amplifier.hash(&mut h);
            }
            m.extra.main_hand.as_deref().hash(&mut h);
            hash_equipment_slot(&mut h, m.extra.main_hand_stack());
            m.extra.off_hand.as_deref().hash(&mut h);
            (m.extra.head.as_deref(), m.extra.chest.as_deref()).hash(&mut h);
            (m.extra.legs.as_deref(), m.extra.feet.as_deref()).hash(&mut h);
            for armor in &m.extra.armor {
                hash_equipment_slot(&mut h, armor.as_ref());
            }
        }
        if let Some(r) = self.remote.as_ref() {
            r.entities_len().hash(&mut h);
            r.java_player_list_version.hash(&mut h);
            r.java_block_entity_nbt_version.hash(&mut h);
            r.for_each_tracked(|id, kind, position| {
                id.hash(&mut h);
                kind.hash(&mut h);
                for v in position {
                    v.to_bits().hash(&mut h);
                }
            });
        }
        h.finish()
    }

    fn record_entity_flags(&self) -> u32 {
        let mut flags = 0u32;
        let mode = self.mode;
        if mode == horizon_client::command::args::GameMode::Creative {
            flags |= wire::world::ENT_CREATIVE;
        }
        if mode == horizon_client::command::args::GameMode::Spectator {
            flags |= wire::world::ENT_SPECTATOR;
        }
        flags
    }

    /// What the mods asked for: clicks go through Horizon's own menu engine and connection.
    fn java_host_outbox(&mut self, running: &mut Running) -> Result<(), String> {
        for op in running.host.take_outbox()? {
            match op {
                OutboxOp::ContainerClick {
                    container,
                    slot,
                    button,
                    click_type,
                    ..
                } => {
                    let input = match click_type {
                        0 => Input::Pickup,
                        1 => Input::QuickMove,
                        2 => Input::Swap,
                        3 => Input::Clone,
                        4 => Input::Throw,
                        5 => Input::QuickCraft,
                        _ => Input::PickupAll,
                    };
                    // MultiPlayerGameMode.handleInventoryMouseClick: only the open menu's clicks.
                    if self.remote.is_some() && container == self.remote_menu().0 {
                        self.remote_menu_slot_clicks(
                            container,
                            &[(slot, i32::from(button), input)],
                        );
                    }
                }
                OutboxOp::Message { kind: 0, text } => {
                    self.titles
                        .set_overlay(horizon_client::text::Text::legacy(&text), false);
                }
                OutboxOp::Message { kind: 1, text } => {
                    if self.remote.is_some() {
                        self.send_chat(&text);
                    } else {
                        eprintln!("[java-host] {text}");
                    }
                }
                OutboxOp::Message { kind: 2, text } => {
                    if self.remote.is_some() {
                        self.send_chat(&format!("/{text}"));
                    } else {
                        eprintln!("[java-host] {text}");
                    }
                }
                OutboxOp::Message { text, .. } => eprintln!("[java-host] {text}"),
                OutboxOp::CustomPayload { channel, data } => {
                    // ClientPacketListener.send: play packets go out only while joined (and not
                    // during a reconfiguration), configuration payloads while the connection is
                    // in configuration; a payload past
                    // ServerboundCustomPayloadPacket.MAX_PAYLOAD_SIZE disconnects the player.
                    let (joined, configuring) = self.remote.as_ref().map_or((false, false), |r| {
                        (r.joined && r.reconfiguring.is_none(), r.config_phase)
                    });
                    let dropped = if !joined && !configuring {
                        Some(format!(
                            "the {channel} custom payload before joining a server"
                        ))
                    } else if data.len() > quiet::MAX_PAYLOAD {
                        Some(format!(
                            "the {channel} custom payload ({} bytes, past the {} byte limit)",
                            data.len(),
                            quiet::MAX_PAYLOAD
                        ))
                    } else {
                        None
                    };
                    match dropped {
                        Some(what) => {
                            if running.logged.insert(what.clone()) {
                                eprintln!("[java-host] a mod sent {what}; dropped");
                            }
                        }
                        None => {
                            if let Some(remote) = self.remote.as_ref() {
                                remote.send_custom_payload(&channel, &data);
                            }
                        }
                    }
                }
                OutboxOp::SelectTrade { item } => {
                    if self.remote.is_some() {
                        if let Some(m) = self.station.as_mut().and_then(|s| s.merchant.as_mut()) {
                            m.session.selection_hint = item.max(0) as usize;
                        }
                        self.send(horizon_protocol::packets::play::Serverbound::SelectTrade(
                            horizon_protocol::packets::play::SelectTrade { item },
                        ));
                    }
                }
                OutboxOp::PlaceRecipe {
                    container,
                    recipe,
                    use_max,
                } => {
                    if self.remote.is_some() && container == self.remote_menu().0 {
                        self.send(horizon_protocol::packets::play::Serverbound::PlaceRecipe(
                            horizon_protocol::packets::recipes::PlaceRecipe {
                                container,
                                recipe,
                                use_max,
                            },
                        ));
                    }
                }
                OutboxOp::RecipeBookChangeSettings {
                    book_type,
                    open,
                    filtering,
                } => {
                    if self.remote.is_some() {
                        self.send(
                            horizon_protocol::packets::play::Serverbound::RecipeBookChangeSettings(
                                horizon_protocol::packets::recipes::RecipeBookChangeSettings {
                                    book_type,
                                    open,
                                    filtering,
                                },
                            ),
                        );
                    }
                }
                OutboxOp::RecipeBookSeenRecipe { recipe } => {
                    if self.remote.is_some() {
                        self.send(
                            horizon_protocol::packets::play::Serverbound::RecipeBookSeenRecipe(
                                horizon_protocol::packets::recipes::RecipeBookSeenRecipe { recipe },
                            ),
                        );
                    }
                }
                OutboxOp::Unsupported(what) => {
                    if running.logged.insert(what.clone()) {
                        eprintln!(
                            "[java-host] a mod sent {what}, which Horizon does not send for it yet"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    /// After Horizon's HUD: the mods' HUD, or the open facade screen's overlays.
    pub(super) fn java_host_frame(&mut self, hud: &mut HudBatch) {
        self.java_host_poll();
        self.with_java_host(|game, running| {
            game.java_host_world(running)?;
            if running.level.is_none() {
                return Ok(());
            }
            if game.ui.hide_gui {
                return Ok(());
            }
            // Gui.render runs only while playing (the facade hides its HUD under screens); the inventory
            // gets its screen's render.
            if game.screen != Screen::Playing && running.screen == 0 {
                return Ok(());
            }
            let window = game
                .renderer
                .as_ref()
                .map_or([0, 0], |r| [r.config.width as i32, r.config.height as i32]);
            let gui = [hud.width.round() as i32, hud.height.round() as i32];
            let fps = game.fps.round() as i32;
            let buf = running
                .host
                .render_hud(1.0, gui, f64::from(hud.scale), window, fps)?;
            let ops = wire::draw_ops(buf)?;
            let atlas = &game.gui.atlas;
            let mut unknown_pipelines = Vec::new();
            for op in ops {
                match op {
                    DrawOp::Text {
                        x,
                        y,
                        argb,
                        shadow,
                        text,
                    } => {
                        hud.text(atlas, text, x, y, hud_color(adjust_color(argb)), shadow);
                    }
                    DrawOp::TextStyled {
                        x,
                        y,
                        argb,
                        bg_argb,
                        flags,
                        runs,
                    } => {
                        let mut text = horizon_client::text::Text::empty();
                        let mut plain = String::new();
                        for run in runs {
                            let wire::TextRun {
                                text: run_text,
                                style_flags,
                                rgb,
                                shadow_argb,
                            } = run;
                            plain.push_str(&run_text);
                            let style = horizon_client::text::Style {
                                color: (style_flags & wire::draw::ST_COLOR != 0)
                                    .then_some((rgb as u32) & 0x00FF_FFFF),
                                shadow_color: (style_flags & wire::draw::ST_SHADOW_COLOR != 0)
                                    .then_some(shadow_argb as u32),
                                bold: (style_flags & wire::draw::ST_BOLD != 0).then_some(true),
                                italic: (style_flags & wire::draw::ST_ITALIC != 0).then_some(true),
                                underlined: (style_flags & wire::draw::ST_UNDERLINED != 0)
                                    .then_some(true),
                                strikethrough: (style_flags & wire::draw::ST_STRIKETHROUGH != 0)
                                    .then_some(true),
                                obfuscated: (style_flags & wire::draw::ST_OBFUSCATED != 0)
                                    .then_some(true),
                                ..Default::default()
                            };
                            text.spans.push(horizon_client::text::Span {
                                text: run_text,
                                style,
                            });
                        }
                        // `PreparedTextBuilder.markBackground`: one pixel round the text.
                        if flags & wire::draw::TEXT_BACKGROUND != 0 && bg_argb != 0 {
                            let width = HudBatch::text_width(atlas, &plain);
                            hud.fill(
                                atlas,
                                x - 1.0,
                                y - 1.0,
                                width + 2.0,
                                10.0,
                                hud_color(bg_argb as u32),
                            );
                        }
                        let shadow = flags & wire::draw::TEXT_SHADOW != 0;
                        hud.text_styled(
                            atlas,
                            &text,
                            x,
                            y,
                            hud_color(adjust_color(argb as u32)),
                            shadow,
                        );
                    }
                    DrawOp::Fill {
                        x1,
                        y1,
                        x2,
                        y2,
                        argb,
                    } => {
                        let (x, w) = (x1.min(x2), (x2 - x1).abs());
                        let (y, h) = (y1.min(y2), (y2 - y1).abs());
                        hud.fill(atlas, x, y, w, h, hud_color(argb));
                    }
                    DrawOp::Gradient {
                        x1,
                        y1,
                        x2,
                        y2,
                        top_argb,
                        bottom_argb,
                    } => {
                        let (x, w) = (x1.min(x2), (x2 - x1).abs());
                        let (y, h) = (y1.min(y2), (y2 - y1).abs());
                        // HudBatch::fill_gradient puts `top` at the smaller y: if the pose flipped the
                        // corners, swap the colours with them.
                        let (top, bottom) = if y1 <= y2 {
                            (top_argb, bottom_argb)
                        } else {
                            (bottom_argb, top_argb)
                        };
                        hud.fill_gradient(atlas, (x, y, w, h), hud_color(top), hud_color(bottom));
                    }
                    DrawOp::Sprite {
                        x,
                        y,
                        w,
                        h,
                        argb,
                        sprite,
                    } => {
                        let key = ui::sprite_atlas_keys(sprite)
                            .into_iter()
                            .find(|key| atlas.sprites.contains_key(key.as_str()));
                        if let Some(key) = key {
                            ui::blit_sprite(hud, atlas, &key, x, y, w, h, hud_color(argb));
                        } else if running.logged.insert(format!("sprite {sprite}")) {
                            eprintln!(
                                "[java-host] a mod drew sprite {sprite}, which Horizon's atlas lacks"
                            );
                        }
                    }
                    DrawOp::Texture {
                        x,
                        y,
                        w,
                        h,
                        u,
                        v,
                        src_w,
                        src_h,
                        tex_w,
                        tex_h,
                        argb,
                        texture,
                    } => {
                        let drawn = ui::blit_texture_region(
                            hud,
                            atlas,
                            texture,
                            [x, y, w, h],
                            [u, v, src_w, src_h],
                            [tex_w, tex_h],
                            hud_color(argb),
                        );
                        if !drawn && running.logged.insert(format!("texture {texture}")) {
                            eprintln!(
                                "[java-host] a mod drew texture {texture}, which Horizon's atlas lacks"
                            );
                        }
                    }
                    DrawOp::SpriteRegion {
                        x,
                        y,
                        w,
                        h,
                        u,
                        v,
                        src_w,
                        src_h,
                        tex_w,
                        tex_h,
                        argb,
                        sprite,
                    } => {
                        let key = ui::sprite_atlas_keys(sprite)
                            .into_iter()
                            .find(|key| atlas.sprites.contains_key(key.as_str()));
                        let drawn = key.is_some_and(|key| {
                            ui::blit_sprite_region(
                                hud,
                                atlas,
                                &key,
                                [x, y, w, h],
                                [u, v, src_w, src_h],
                                [tex_w, tex_h],
                                hud_color(argb),
                            )
                        });
                        if !drawn && running.logged.insert(format!("sprite {sprite}")) {
                            eprintln!(
                                "[java-host] a mod drew sprite {sprite}, which Horizon's atlas lacks"
                            );
                        }
                    }
                    DrawOp::Mesh {
                        pipeline,
                        mode,
                        vertices,
                    } => {
                        if !running.pipelines.contains_key(&pipeline) {
                            unknown_pipelines.push(pipeline);
                        }
                        let corner = |v: &wire::Vertex| [v.pos[0], v.pos[1]];
                        match mode {
                            MeshMode::Quads => {
                                for q in vertices.as_chunks::<4>().0 {
                                    let c = [
                                        corner(&q[0]),
                                        corner(&q[1]),
                                        corner(&q[2]),
                                        corner(&q[3]),
                                    ];
                                    hud.fill_quad(atlas, c, hud_color(q[0].argb));
                                }
                            }
                            MeshMode::Triangles => {
                                for t in vertices.as_chunks::<3>().0 {
                                    let c = [
                                        corner(&t[0]),
                                        corner(&t[1]),
                                        corner(&t[2]),
                                        corner(&t[2]),
                                    ];
                                    hud.fill_quad(atlas, c, hud_color(t[0].argb));
                                }
                            }
                            other => {
                                if running.logged.insert(format!("{other:?}")) {
                                    eprintln!(
                                        "[java-host] a mod drew {other:?} on the HUD, not drawn yet"
                                    );
                                }
                            }
                        }
                    }
                    DrawOp::TexturedMesh {
                        mode,
                        uv_space,
                        texture,
                        vertices,
                    } => {
                        let rect = if uv_space == 2 {
                            let key = ui::sprite_atlas_keys(texture)
                                .into_iter()
                                .find(|key| atlas.sprites.contains_key(key.as_str()))
                                .or_else(|| {
                                    ui::texture_atlas_key(texture)
                                        .filter(|key| atlas.sprites.contains_key(key.as_str()))
                                });
                            let found = key.and_then(|key| atlas.sprites.get(&key).copied());
                            if found.is_none()
                                && running.logged.insert(format!("texture {texture}"))
                            {
                                eprintln!(
                                    "[java-host] a mod drew texture {texture}, which Horizon's atlas lacks"
                                );
                            }
                            found
                        } else {
                            None
                        };
                        let white_uv =
                            horizon_client::gfx::lightning::white_uv(&atlas.font.white());
                        let map_uv = |u: f32, v: f32| -> [f32; 2] {
                            match (uv_space, rect) {
                                (0, _) => white_uv,
                                (1, _) => [u, v],
                                (2, Some(r)) => [
                                    r.u0 + (r.u1 - r.u0) * u,
                                    r.v0 + (r.v1 - r.v0) * v,
                                ],
                                _ => white_uv,
                            }
                        };
                        let draw_quad = |hud: &mut HudBatch, q: [&wire::TexturedVertex; 4]| {
                            let mut p = [[0.0f32; 2]; 4];
                            let mut uv = [[0.0f32; 2]; 4];
                            let mut colors = [0u32; 4];
                            for (i, v) in q.iter().enumerate() {
                                p[i] = [v.pos[0], v.pos[1]];
                                uv[i] = map_uv(v.uv[0], v.uv[1]);
                                colors[i] = hud_color(v.argb);
                            }
                            hud.quad_colors(p, uv, colors);
                        };
                        match mode {
                            MeshMode::Quads => {
                                for q in vertices.as_chunks::<4>().0 {
                                    draw_quad(hud, [&q[0], &q[1], &q[2], &q[3]]);
                                }
                            }
                            MeshMode::Triangles => {
                                for t in vertices.as_chunks::<3>().0 {
                                    draw_quad(hud, [&t[0], &t[1], &t[2], &t[2]]);
                                }
                            }
                            other => {
                                if running.logged.insert(format!("textured {other:?}")) {
                                    eprintln!(
                                        "[java-host] a mod drew {other:?} textured on the HUD, not drawn yet"
                                    );
                                }
                            }
                        }
                    }
                    DrawOp::Item { x, y, item, count } => {
                        if let Ok(index) = usize::try_from(item)
                            && count > 0
                            && let Some(id) = running.item_ids.get(index)
                        {
                            game.draw_item_model(
                                hud,
                                &ItemStack {
                                    item: id.clone(),
                                    count: 1,
                                    damage: 0,
                                    extra: None,
                                },
                                x,
                                y,
                            );
                        }
                    }
                }
            }
            for id in unknown_pipelines {
                let name = running.host.pipeline_name(id)?;
                eprintln!("[java-host] pipeline {id} = {name}");
                running.pipelines.insert(id, name);
            }
            game.java_host_outbox(running)
        });
    }

    /// One world frame's Java mod draws (MaLiLib/Litematica world renderers): runs
    /// `Bridge.renderWorld` when the host is running with a level, decodes its world draw list
    /// and appends the meshes to `out` as camera-relative world lines and triangles, depth tested
    /// or through walls by pipeline name. A malformed list stops the host, as with the HUD list.
    pub(super) fn java_host_world_geometry(
        &mut self,
        camera: glam::DVec3,
        view: glam::Mat4,
        out: &mut PrimitiveGeometry,
    ) {
        self.java_host_poll();
        let _ = self.with_java_host(|game, running| {
            game.java_host_world(running)?;
            if running.level.is_none() || game.shows_panorama() {
                return Ok(());
            }
            // The camera rotation and partial tick the frame's view matrix was built from.
            let (yaw, pitch) = game
                .posed_rotation
                .unwrap_or((game.view.y_rot, game.view.x_rot));
            let partial_tick = game.clock.camera_fraction() as f32;
            let fov = game.fov_degrees(partial_tick, camera.to_array());
            let window = game
                .renderer
                .as_ref()
                .map_or([0, 0], |r| [r.config.width as i32, r.config.height as i32]);
            let depth_far = horizon_client::camera::depth_far(
                game.terrain_distance(),
                game.settings.cloud_range,
            );
            let white_uv = horizon_client::gfx::lightning::white_uv(&game.gui.atlas.font.white());
            let inv_view = view.inverse();
            let (op_count, op_capped, vertex_capped) = {
                let buf = running.host.render_world(
                    partial_tick,
                    camera.x,
                    camera.y,
                    camera.z,
                    yaw,
                    pitch,
                    fov,
                    window,
                    depth_far,
                )?;
                let ops = wire::world_draw_ops(buf)?;
                let op_count = ops.len();
                let op_capped = op_count > WORLD_DRAW_MAX_OPS;
                let mut budget = WORLD_DRAW_MAX_VERTICES;
                let mut vertex_capped = false;
                for op in ops.iter().take(WORLD_DRAW_MAX_OPS) {
                    match op {
                        WorldDrawOp::Mesh {
                            pipeline,
                            topology,
                            line_width,
                            uv,
                            vertices,
                        } => {
                            if vertices.len() > budget {
                                vertex_capped = true;
                                break;
                            }
                            budget -= vertices.len();
                            let through = world_pipeline_through_walls(*pipeline);
                            let width = if line_width.is_finite() && *line_width > 0.0 {
                                *line_width
                            } else {
                                1.0
                            };
                            // 0 = white texel, 1 = shared-atlas UVs in the vertex, 2 = sprite-local 0..1 UVs
                            // mapped through the atlas rect of the named texture.
                            let (uv_mode, sprite_rect): (u8, Option<horizon_client::hud::Rect>) = match uv {
                                WorldUv::None => (0, None),
                                WorldUv::Atlas => (1, None),
                                WorldUv::Sprite(texture) => {
                                    let key = ui::texture_atlas_key(texture);
                                    let rect = key
                                        .as_deref()
                                        .and_then(|k| game.gui.atlas.sprites.get(k).copied());
                                    if let Some(r) = rect {
                                        (2, Some(r))
                                    } else {
                                        let label = key.unwrap_or_else(|| (*texture).to_owned());
                                        if running.logged.insert(format!("world texture {label}")) {
                                            eprintln!(
                                                "[java-host] a mod drew world texture {label}, which Horizon's atlas lacks"
                                            );
                                        }
                                        (0, None)
                                    }
                                }
                            };
                            let world_uv = |uv: [f32; 2]| -> [f32; 2] {
                                match (uv_mode, sprite_rect) {
                                    (1, _) => uv,
                                    (2, Some(r)) => [
                                        r.u0 + (r.u1 - r.u0) * uv[0],
                                        r.v0 + (r.v1 - r.v0) * uv[1],
                                    ],
                                    _ => white_uv,
                                }
                            };
                            match topology {
                                WorldTopology::Lines => {
                                    let lines: Vec<Line> = vertices
                                        .chunks_exact(2)
                                        .map(|pair| java_world_line(&pair[0], &pair[1], inv_view, width))
                                        .collect();
                                    out.push_world_lines(through, &lines, view);
                                }
                                WorldTopology::LineStrip => {
                                    let lines: Vec<Line> = vertices
                                        .windows(2)
                                        .map(|pair| java_world_line(&pair[0], &pair[1], inv_view, width))
                                        .collect();
                                    out.push_world_lines(through, &lines, view);
                                }
                                WorldTopology::Triangles => {
                                    for triangle in vertices.chunks_exact(3) {
                                        let corners: [Vertex; 3] = std::array::from_fn(|i| {
                                            let v = &triangle[i];
                                            Vertex {
                                                pos: camera_relative_from_view(inv_view, v.pos),
                                                uv: world_uv(v.uv),
                                                layer: 0,
                                                color: vertex_color(v.argb, 255),
                                                light: 0,
                                                normal: [0; 4],
                                                glint_uv: [0.0, 0.0],
                                            }
                                        });
                                        out.push_world_triangle(through, corners);
                                    }
                                }
                            }
                        }
                        WorldDrawOp::Text {
                            text,
                            pos,
                            unit,
                            argb,
                            flags,
                        } => {
                            if !pos.iter().all(|v| v.is_finite())
                                || !unit.is_finite()
                                || *unit <= 0.0
                            {
                                continue;
                            }
                            let color = *argb & 0xFF_FFFF;
                            let alpha = *argb >> 24;
                            let shadow = *flags & wire::world_draw::TEXT_SHADOW != 0;
                            let background = *flags & wire::world_draw::TEXT_BACKGROUND != 0;
                            let through = *flags & wire::world_draw::TEXT_SEE_THROUGH != 0;
                            let styled = horizon_client::text::Text::colored(*text, color).resolve_legacy();
                            let width_px = game.gui.atlas.font.width_text(&styled);
                            let passes = if shadow { 2 } else { 1 };
                            let glyphs = styled.chars().count();
                            let estimate = (glyphs + 2).saturating_mul(6).saturating_mul(passes);
                            if estimate > budget {
                                vertex_capped = true;
                                break;
                            }
                            budget -= estimate;
                            let through_idx = usize::from(through);
                            let half_width = width_px * 0.5 * *unit;
                            // `name_tag_quads` centres the line horizontally on its anchor and puts
                            // the glyph top at the anchor (lift 0): move the anchor right by half
                            // the line so the glyphs start at the transformed top-left position.
                            let anchor = |dx: f32, dy: f32| -> glam::DVec3 {
                                let pivot = [
                                    pos[0] + half_width + dx * *unit,
                                    pos[1] + dy * *unit,
                                    pos[2],
                                ];
                                glam::DVec3::from_array(
                                    camera_relative_from_view(inv_view, pivot).map(f64::from),
                                )
                            };
                            if shadow {
                                let dark = (*argb & 0xFF00_0000) | ((*argb & 0x00FC_FCFC) >> 2);
                                let shadow_text = horizon_client::text::Text::colored(*text, dark & 0xFF_FFFF)
                                    .resolve_legacy();
                                let line = [(shadow_text, 0.0f64)];
                                let patches = game.name_tag_quads(
                                    anchor(1.0, -1.0),
                                    &line,
                                    alpha,
                                    background,
                                    0,
                                    0,
                                    *unit,
                                    &mut out.quads[through_idx],
                                );
                                game.map_patches.extend(patches);
                            }
                            let line = [(styled, 0.0f64)];
                            let patches = game.name_tag_quads(
                                anchor(0.0, 0.0),
                                &line,
                                alpha,
                                if shadow { false } else { background },
                                0,
                                0,
                                *unit,
                                &mut out.quads[through_idx],
                            );
                            game.map_patches.extend(patches);
                        }
                        WorldDrawOp::TextStyled {
                            pos,
                            unit,
                            argb,
                            bg_argb,
                            flags,
                            runs,
                        } => {
                            if !pos.iter().all(|v| v.is_finite())
                                || !unit.is_finite()
                                || *unit <= 0.0
                            {
                                continue;
                            }
                            let default_rgb = *argb & 0xFF_FFFF;
                            let alpha = *argb >> 24;
                            let shadow = *flags & wire::world_draw::TEXT_SHADOW != 0;
                            let background = if *flags & wire::world_draw::TEXT_BACKGROUND != 0 {
                                Some(*bg_argb)
                            } else {
                                None
                            };
                            let through = *flags & wire::world_draw::TEXT_SEE_THROUGH != 0;
                            // A run's own colour, or the op's default RGB; the shadow pass
                            // shades each run's effective RGB with the old dark formula.
                            let build = |shade: bool| -> horizon_client::text::Text {
                                let mut text = horizon_client::text::Text::empty();
                                for run in runs {
                                    let rgb = run.color.unwrap_or(default_rgb);
                                    let color = if shade {
                                        (rgb & 0x00FC_FCFC) >> 2
                                    } else {
                                        rgb
                                    };
                                    text.spans.push(horizon_client::text::Span {
                                        text: run.text.to_owned(),
                                        style: horizon_client::text::Style {
                                            color: Some(color),
                                            shadow_color: run.shadow_color,
                                            bold: Some(run.bold),
                                            italic: Some(run.italic),
                                            underlined: Some(run.underlined),
                                            strikethrough: Some(run.strikethrough),
                                            obfuscated: Some(run.obfuscated),
                                            ..Default::default()
                                        },
                                    });
                                }
                                text.resolve_legacy()
                            };
                            let styled = build(false);
                            let width_px = game.gui.atlas.font.width_text(&styled);
                            let passes = if shadow { 2 } else { 1 };
                            let glyphs = styled.chars().count();
                            let estimate = (glyphs + 2).saturating_mul(8).saturating_mul(passes);
                            if estimate > budget {
                                vertex_capped = true;
                                break;
                            }
                            budget -= estimate;
                            let through_idx = usize::from(through);
                            let half_width = width_px * 0.5 * *unit;
                            // As with `WorldDrawOp::Text`: `name_tag_quads_bg` centres the line
                            // on its anchor, so move the anchor right by half the line.
                            let anchor = |dx: f32, dy: f32| -> glam::DVec3 {
                                let pivot = [
                                    pos[0] + half_width + dx * *unit,
                                    pos[1] + dy * *unit,
                                    pos[2],
                                ];
                                glam::DVec3::from_array(
                                    camera_relative_from_view(inv_view, pivot).map(f64::from),
                                )
                            };
                            if shadow {
                                let shadow_text = build(true);
                                let line = [(shadow_text, 0.0f64)];
                                let patches = game.name_tag_quads_bg(
                                    anchor(1.0, -1.0),
                                    &line,
                                    alpha,
                                    background,
                                    0,
                                    0,
                                    *unit,
                                    &mut out.quads[through_idx],
                                );
                                game.map_patches.extend(patches);
                            }
                            let line = [(styled, 0.0f64)];
                            let patches = game.name_tag_quads_bg(
                                anchor(0.0, 0.0),
                                &line,
                                alpha,
                                if shadow { None } else { background },
                                0,
                                0,
                                *unit,
                                &mut out.quads[through_idx],
                            );
                            game.map_patches.extend(patches);
                        }
                    }
                }
                (op_count, op_capped, vertex_capped)
            };
            if op_capped && running.logged.insert("world draw op cap".into()) {
                eprintln!(
                    "[java-host] world draw list has {op_count} ops; drawing the first {WORLD_DRAW_MAX_OPS}"
                );
            }
            if vertex_capped && running.logged.insert("world draw vertex cap".into()) {
                eprintln!(
                    "[java-host] world draw list is past {WORLD_DRAW_MAX_VERTICES} vertices; the rest is skipped"
                );
            }
            game.java_host_outbox(running)
        });
    }

    /// Input for the mods while playing or in the inventory. True: a mod consumed it, Horizon skips it.
    pub(super) fn java_host_input(&mut self, event: &WindowEvent) -> bool {
        let mods = super::glfw_modifiers(self.modifiers) as i32;
        let playing = self.screen == Screen::Playing;
        self.with_java_host(|game, running| {
            if running.level.is_none() {
                return Ok(false);
            }
            let open = playing || running.screen != 0;
            let consumed = match event {
                WindowEvent::CursorMoved { position, .. } => {
                    running.host.mouse_move(position.x, position.y)?;
                    false
                }
                _ if !open => false,
                WindowEvent::KeyboardInput {
                    event,
                    is_synthetic: false,
                    ..
                } => {
                    let PhysicalKey::Code(code) = event.physical_key else {
                        return Ok(false);
                    };
                    let action = match (event.state, event.repeat) {
                        (ElementState::Released, _) => 0,
                        (ElementState::Pressed, false) => 1,
                        (ElementState::Pressed, true) => 2,
                    };
                    let consumed = running.host.key(glfw_code(code), 0, action, mods)?;
                    if event.state == ElementState::Pressed
                        && let Some(text) = &event.text
                    {
                        for c in text.chars().filter(|c| !c.is_control()) {
                            running.host.char_typed(c as i32, mods)?;
                        }
                    }
                    consumed
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    let index = match button {
                        MouseButton::Left => 0,
                        MouseButton::Right => 1,
                        MouseButton::Middle => 2,
                        MouseButton::Back => 3,
                        MouseButton::Forward => 4,
                        MouseButton::Other(n) => i32::from(*n),
                    };
                    running.host.mouse_button(
                        index,
                        i32::from(*state == ElementState::Pressed),
                        mods,
                    )?
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let (x, y) = match delta {
                        MouseScrollDelta::LineDelta(x, y) => (f64::from(*x), f64::from(*y)),
                        MouseScrollDelta::PixelDelta(p) => (p.x / 30.0, p.y / 30.0),
                    };
                    running.host.scroll(x, y)?
                }
                _ => false,
            };
            game.java_host_outbox(running)?;
            Ok(consumed)
        })
        .unwrap_or(false)
    }

    /// Captures a server's recipe-book additions for the Java facade's recipe displays
    /// (`Bridge.setRecipes`).
    pub(super) fn java_host_recipe_book_add(&mut self, p: &RecipeBookAdd) {
        let recipes: Vec<JavaRecipe> = p
            .entries
            .iter()
            .filter_map(|e| self.java_host_recipe(e))
            .collect();
        let Some(r) = self.remote.as_mut() else {
            return;
        };
        let mut changed = false;
        if p.replace {
            if !r.java_recipes.is_empty() {
                changed = true;
            }
            r.java_recipes.clear();
        }
        if !recipes.is_empty() {
            let mut by_id: std::collections::BTreeMap<i32, JavaRecipe> =
                std::mem::take(&mut r.java_recipes)
                    .into_iter()
                    .map(|recipe| (recipe.id, recipe))
                    .collect();
            for recipe in recipes {
                if by_id.get(&recipe.id) != Some(&recipe) {
                    by_id.insert(recipe.id, recipe);
                    changed = true;
                }
            }
            r.java_recipes = by_id.into_values().collect();
        }
        if changed {
            r.java_recipes_version = r.java_recipes_version.wrapping_add(1);
        }
    }

    /// Captures a server's recipe-book removals for the Java facade.
    pub(super) fn java_host_recipe_book_remove(&mut self, p: &RecipeBookRemove) {
        if p.ids.is_empty() {
            return;
        }
        let Some(r) = self.remote.as_mut() else {
            return;
        };
        let before = r.java_recipes.len();
        r.java_recipes.retain(|recipe| !p.ids.contains(&recipe.id));
        if r.java_recipes.len() != before {
            r.java_recipes_version = r.java_recipes_version.wrapping_add(1);
        }
    }

    /// One creative stack as the facade's feed item.
    fn java_creative_item(&self, s: &ItemStack) -> JavaCreativeItem {
        let item_max = self
            .items()
            .items
            .get(&s.item)
            .map_or(0, |info| info.max_damage);
        let max_damage = horizon_client::item_render::cit::stack_max_damage(s, item_max);
        JavaCreativeItem {
            item: s.item.to_string(),
            count: s.count.min(i32::MAX as u32) as i32,
            components: item_stack_components_hash(s),
            damage: s.damage.min(i32::MAX as u32) as i32,
            max_damage: if item_max == 0 {
                0
            } else {
                max_damage.min(i32::MAX as u32) as i32
            },
        }
    }

    /// The creative tabs and permissions as the facade's `HorizonCreativeTabs` feed, with a hash
    /// of the tab ids, item counts, first/last item ids and counts, and permissions.
    fn java_host_creative_tabs(&self) -> (Vec<JavaCreativeTab>, bool, u64) {
        let has_permissions =
            self.can_use_game_master_blocks() && self.settings.operator_items_tab;
        let mut tabs: Vec<JavaCreativeTab> =
            Vec::with_capacity(self.creative_screen.tabs.len() + 1);
        let mut has_op = false;
        for tab in &self.creative_screen.tabs {
            let id = if tab.id.contains(':') {
                tab.id.clone()
            } else {
                format!("minecraft:{}", tab.id)
            };
            let kind = if tab.search {
                wire::creative::KIND_SEARCH
            } else if tab.inventory {
                wire::creative::KIND_INVENTORY
            } else if tab.hotbar {
                wire::creative::KIND_HOTBAR
            } else {
                wire::creative::KIND_CATEGORY
            };
            let mut flags = 0u8;
            if id == "minecraft:op_blocks" {
                flags |= wire::creative::FLAG_OPERATOR_GATED;
                has_op = true;
            }
            if tab.search {
                flags |= wire::creative::FLAG_HIDE_TITLE;
            }
            if tab.column >= 5 {
                flags |= wire::creative::FLAG_ALIGNED_RIGHT;
            }
            let title_key = horizon_client::creative::item_group_key(&id).unwrap_or("");
            let title = if title_key.is_empty() && tab.title.is_empty() {
                id.clone()
            } else {
                tab.title.clone()
            };
            let items = tab
                .items
                .iter()
                .filter(|s| s.count > 0 && !s.item.is_empty() && &*s.item != "minecraft:air")
                .map(|s| self.java_creative_item(s))
                .collect();
            tabs.push(JavaCreativeTab {
                id,
                title_key: title_key.to_owned(),
                title,
                icon: tab.icon.clone(),
                row: if tab.top {
                    wire::creative::ROW_TOP
                } else {
                    wire::creative::ROW_BOTTOM
                },
                column: tab.column.min(8) as u8,
                kind,
                flags,
                items,
            });
        }
        // `Creative::rebuild` drops empty category tabs, including the permission-gated
        // op_blocks tab without permissions; the facade's fixed 14 tabs keep their metadata, so
        // send its definition anyway (empty items, operator-gated).
        if !has_op {
            let op = JavaCreativeTab {
                id: "minecraft:op_blocks".into(),
                title_key: "itemGroup.op".into(),
                title: "Operator Utilities".into(),
                icon: "minecraft:command_block".into(),
                row: wire::creative::ROW_BOTTOM,
                column: 5,
                kind: wire::creative::KIND_CATEGORY,
                flags: wire::creative::FLAG_OPERATOR_GATED | wire::creative::FLAG_ALIGNED_RIGHT,
                items: Vec::new(),
            };
            match tabs.iter().position(|t| t.id == "minecraft:inventory") {
                Some(i) => tabs.insert(i, op),
                None => tabs.push(op),
            }
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        has_permissions.hash(&mut h);
        tabs.len().hash(&mut h);
        for tab in &tabs {
            tab.id.hash(&mut h);
            tab.row.hash(&mut h);
            tab.column.hash(&mut h);
            tab.kind.hash(&mut h);
            tab.flags.hash(&mut h);
            tab.items.len().hash(&mut h);
            if let Some(first) = tab.items.first() {
                first.item.hash(&mut h);
                first.count.hash(&mut h);
            }
            if let Some(last) = tab.items.last() {
                last.item.hash(&mut h);
                last.count.hash(&mut h);
            }
        }
        (tabs, has_permissions, h.finish())
    }

    /// One recipe-book entry as the facade's `JavaRecipe`, or None when its display cannot be
    /// resolved to items.
    fn java_host_recipe(
        &self,
        e: &horizon_protocol::packets::recipes::RecipeBookEntry,
    ) -> Option<JavaRecipe> {
        let mut recipe = self.java_host_recipe_v2(
            &e.display,
            e.id,
            java_recipe_category_index(e.category),
            e.group.max(0),
        )?;
        if let Some(sets) = &e.requirements {
            let requirements: Vec<Vec<String>> = sets
                .iter()
                .map(|set| self.java_host_slot_items(&SlotDisplay::Tag(set.clone())))
                .filter(|options| !options.is_empty())
                .take(wire::MAX_RECIPE_SLOTS)
                .collect();
            if !requirements.is_empty() {
                recipe.requirements = requirements;
            }
        }
        Some(recipe)
    }

    /// One recipe display as the facade's `JavaRecipe` with display id `id`, category 3
    /// (crafting_misc) and no group. Used for the server's ghost recipe.
    pub(super) fn java_host_recipe_from_display(
        &self,
        display: &RecipeDisplay,
        id: i32,
    ) -> Option<JavaRecipe> {
        self.java_host_recipe_v2(display, id, 3, 0)
    }

    /// One recipe display as the facade's `JavaRecipe` with display id `id`, category index and
    /// group, or None when its display cannot be resolved to items (or its grid or ingredients
    /// are outside the wire bounds).
    fn java_host_recipe_v2(
        &self,
        display: &RecipeDisplay,
        id: i32,
        category: i32,
        group: i32,
    ) -> Option<JavaRecipe> {
        let result = |d: &SlotDisplay| -> Option<(String, u32)> {
            let (item, count) = self.java_host_slot_item(d)?;
            Some((item, count.max(1)))
        };
        let requirements_for = |cells: &[Vec<String>]| -> Vec<Vec<String>> {
            cells
                .iter()
                .filter(|cell| !cell.is_empty())
                .take(wire::MAX_RECIPE_SLOTS)
                .cloned()
                .collect()
        };
        match display {
            RecipeDisplay::Shaped {
                width,
                height,
                ingredients,
                result: result_display,
                ..
            } => {
                if !(1..=9).contains(width) || !(1..=9).contains(height) {
                    return None;
                }
                let (w, h) = (*width as u8, *height as u8);
                if ingredients.len() != (*width as usize) * (*height as usize) {
                    return None;
                }
                let (result, result_count) = result(result_display)?;
                let cells: Vec<Vec<String>> = ingredients
                    .iter()
                    .map(|d| self.java_host_slot_items(d))
                    .collect();
                let requirements = requirements_for(&cells);
                Some(JavaRecipe {
                    id,
                    kind: 0,
                    width: w,
                    height: h,
                    category,
                    group,
                    cells,
                    result,
                    result_count,
                    requirements,
                })
            }
            RecipeDisplay::Shapeless {
                ingredients,
                result: result_display,
                ..
            } => {
                let cells: Vec<Vec<String>> = ingredients
                    .iter()
                    .map(|d| self.java_host_slot_items(d))
                    .filter(|options| !options.is_empty())
                    .take(wire::MAX_RECIPE_SLOTS)
                    .collect();
                if cells.is_empty() {
                    return None;
                }
                let (result, result_count) = result(result_display)?;
                let requirements = requirements_for(&cells);
                Some(JavaRecipe {
                    id,
                    kind: 1,
                    width: 0,
                    height: 0,
                    category,
                    group,
                    cells,
                    result,
                    result_count,
                    requirements,
                })
            }
            RecipeDisplay::Furnace {
                ingredient,
                result: result_display,
                ..
            } => {
                let options = self.java_host_slot_items(ingredient);
                if options.is_empty() {
                    return None;
                }
                let cells = vec![options];
                let (result, result_count) = result(result_display)?;
                let requirements = requirements_for(&cells);
                Some(JavaRecipe {
                    id,
                    kind: 2,
                    width: 0,
                    height: 0,
                    category,
                    group,
                    cells,
                    result,
                    result_count,
                    requirements,
                })
            }
            RecipeDisplay::Stonecutter {
                input,
                result: result_display,
                ..
            } => {
                let options = self.java_host_slot_items(input);
                if options.is_empty() {
                    return None;
                }
                let cells = vec![options];
                let (result, result_count) = result(result_display)?;
                let requirements = requirements_for(&cells);
                Some(JavaRecipe {
                    id,
                    kind: 1,
                    width: 0,
                    height: 0,
                    category,
                    group,
                    cells,
                    result,
                    result_count,
                    requirements,
                })
            }
            RecipeDisplay::Smithing {
                template,
                base,
                addition,
                result: result_display,
                ..
            } => {
                let cells: Vec<Vec<String>> = [template, base, addition]
                    .into_iter()
                    .map(|d| self.java_host_slot_items(d))
                    .filter(|options| !options.is_empty())
                    .take(wire::MAX_RECIPE_SLOTS)
                    .collect();
                if cells.is_empty() {
                    return None;
                }
                let (result, result_count) = result(result_display)?;
                let requirements = requirements_for(&cells);
                Some(JavaRecipe {
                    id,
                    kind: 1,
                    width: 0,
                    height: 0,
                    category,
                    group,
                    cells,
                    result,
                    result_count,
                    requirements,
                })
            }
        }
    }

    /// The first item (id and count) a slot display resolves to, for recipe results.
    fn java_host_slot_item(&self, d: &SlotDisplay) -> Option<(String, u32)> {
        let count = match d {
            SlotDisplay::ItemStack(stack) => self
                .to_stack(&Some(stack.clone()))
                .map_or(1, |s| s.count.max(1)),
            SlotDisplay::Composite(list) => list
                .iter()
                .find_map(|part| match part {
                    SlotDisplay::ItemStack(stack) => {
                        self.to_stack(&Some(stack.clone())).map(|s| s.count.max(1))
                    }
                    _ => None,
                })
                .unwrap_or(1),
            SlotDisplay::WithRemainder { input, .. } => {
                return self.java_host_slot_item(input);
            }
            SlotDisplay::WithAnyPotion(inner)
            | SlotDisplay::OnlyWithComponent(inner, _) => {
                return self.java_host_slot_item(inner);
            }
            SlotDisplay::Dyed { target, .. } => return self.java_host_slot_item(target),
            SlotDisplay::SmithingTrim { base, .. } => return self.java_host_slot_item(base),
            _ => 1,
        };
        let item = self.java_host_slot_items(d).into_iter().next()?;
        Some((item, count.max(1)))
    }

    /// Every alternative item id a slot display resolves to, in order, deduplicated, skipping
    /// empty/air ids, capped at `wire::MAX_RECIPE_OPTIONS` (256).
    fn java_host_slot_items(&self, d: &SlotDisplay) -> Vec<String> {
        fn stack_item(game: &Game<'_>, id: i32) -> Option<String> {
            let stack = game.to_stack(&Some(horizon_protocol::item::Stack::new(id, 1)))?;
            (stack.count > 0 && !stack.item.is_empty() && &*stack.item != "minecraft:air")
                .then(|| stack.item.to_string())
        }
        fn push_unique(out: &mut Vec<String>, id: String) {
            if !id.is_empty()
                && id != "minecraft:air"
                && !out.contains(&id)
                && out.len() < wire::MAX_RECIPE_OPTIONS
            {
                out.push(id);
            }
        }
        fn collect(game: &Game<'_>, d: &SlotDisplay, out: &mut Vec<String>) {
            if out.len() >= wire::MAX_RECIPE_OPTIONS {
                return;
            }
            match d {
                SlotDisplay::Item(id) => {
                    if let Some(item) = stack_item(game, *id) {
                        push_unique(out, item);
                    }
                }
                SlotDisplay::ItemStack(stack) => {
                    if let Some(s) = game.to_stack(&Some(stack.clone()))
                        && s.count > 0
                        && !s.item.is_empty()
                        && &*s.item != "minecraft:air"
                    {
                        push_unique(out, s.item.to_string());
                    }
                }
                SlotDisplay::Tag(HolderSet::Items(ids)) => {
                    for &id in ids {
                        if out.len() >= wire::MAX_RECIPE_OPTIONS {
                            break;
                        }
                        if let Some(item) = stack_item(game, id) {
                            push_unique(out, item);
                        }
                    }
                }
                SlotDisplay::Tag(HolderSet::Tag(tag)) => {
                    let items = game.items();
                    let key = tag.strip_prefix('#').unwrap_or(tag);
                    if let Some(list) = items.item_tag_order.get(key) {
                        for item in list {
                            if out.len() >= wire::MAX_RECIPE_OPTIONS {
                                break;
                            }
                            push_unique(out, item.clone());
                        }
                    } else if let Some(set) = items.item_tags.get(key) {
                        let mut sorted: Vec<&String> = set.iter().collect();
                        sorted.sort();
                        for item in sorted {
                            if out.len() >= wire::MAX_RECIPE_OPTIONS {
                                break;
                            }
                            push_unique(out, item.clone());
                        }
                    }
                }
                SlotDisplay::Composite(list) => {
                    for part in list {
                        collect(game, part, out);
                        if out.len() >= wire::MAX_RECIPE_OPTIONS {
                            break;
                        }
                    }
                }
                SlotDisplay::WithRemainder { input, .. } => collect(game, input, out),
                SlotDisplay::WithAnyPotion(inner)
                | SlotDisplay::OnlyWithComponent(inner, _) => collect(game, inner, out),
                SlotDisplay::Dyed { target, .. } => collect(game, target, out),
                SlotDisplay::SmithingTrim { base, .. } => collect(game, base, out),
                SlotDisplay::Empty | SlotDisplay::AnyFuel => {}
            }
        }
        let mut out = Vec::new();
        collect(self, d, &mut out);
        out
    }
}

/// Maps a `minecraft:recipe_book_category` registry protocol id (the packet's category) to the
/// wire category index into `RecipeBookCategories.allCategories()` on the Java side. The registry
/// orders `furnace_food` (4) before `furnace_blocks` (5) while `allCategories()` lists blocks at
/// 4 and food at 5; unknown ids fall back to 3 (crafting_misc).
fn java_recipe_category_index(category: i32) -> i32 {
    match category {
        0 => 0,   // crafting_building_blocks
        1 => 1,   // crafting_redstone
        2 => 2,   // crafting_equipment
        3 => 3,   // crafting_misc
        4 => 5,   // furnace_food -> allCategories()[5]
        5 => 4,   // furnace_blocks -> allCategories()[4]
        6 => 6,   // furnace_misc
        7 => 7,   // blast_furnace_blocks
        8 => 8,   // blast_furnace_misc
        9 => 9,   // smoker_food
        10 => 10, // stonecutter
        11 => 11, // smithing
        12 => 12, // campfire
        _ => 3,   // crafting_misc fallback
    }
}

/// Palette index of `state_id`, adding its [`WorldBlock`] on first use. Invalid state ids (past the
/// registry or a mod's unknown state) fall back to `air`.
fn palette_index(
    state_id: u32,
    registry: &BlockRegistry,
    facts: &BlockFacts,
    index_of: &mut HashMap<u32, u16>,
    palette: &mut Vec<WorldBlock>,
    air: u32,
) -> Option<u16> {
    let valid = registry.state(BlockStateId(state_id)).is_some()
        && (state_id as usize) < facts.states.len();
    let state_id = if valid { state_id } else { air };
    if let Some(&index) = index_of.get(&state_id) {
        return Some(index);
    }
    let index = u16::try_from(palette.len()).ok()?;
    palette.push(world_block(state_id, registry, facts)?);
    index_of.insert(state_id, index);
    Some(index)
}

fn world_block(id: u32, registry: &BlockRegistry, facts: &BlockFacts) -> Option<WorldBlock> {
    let state = registry.state(BlockStateId(id))?;
    let sf = facts.states.get(id as usize)?;
    let mut properties: Vec<(String, String)> = state
        .properties
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    properties.sort_by(|a, b| a.0.cmp(&b.0));
    let source = !sf.fluid_falling && sf.fluid_level >= 8;
    let fluid = match sf.fluid {
        Fluid::None => None,
        Fluid::Water => Some(WorldFluid {
            id: "minecraft:water".into(),
            amount: sf.fluid_level.max(1),
            source,
            falling: sf.fluid_falling,
        }),
        Fluid::Lava => Some(WorldFluid {
            id: "minecraft:lava".into(),
            amount: sf.fluid_level.max(1),
            source,
            falling: sf.fluid_falling,
        }),
    };
    let mut flags = 0u8;
    if facts.is_air(BlockStateId(id)) {
        flags |= wire::world::F_AIR;
    }
    if sf.solid_render {
        flags |= wire::world::F_SOLID_RENDER;
    }
    if sf.can_occlude {
        flags |= wire::world::F_CAN_OCCLUDE;
    }
    if sf.full_collision {
        flags |= wire::world::F_FULL_COLLISION;
    }
    if sf.skylight_down {
        flags |= wire::world::F_SKYLIGHT_DOWN;
    }
    if sf.legacy_solid {
        flags |= wire::world::F_LEGACY_SOLID;
    }
    if sf.block_entity {
        flags |= wire::world::F_BLOCK_ENTITY;
    }
    if sf.shape_occlusion {
        flags |= wire::world::F_SHAPE_OCCLUSION;
    }
    let render_shape = match sf.render_shape {
        horizon_client::blocks::RenderShape::Model => 0,
        horizon_client::blocks::RenderShape::Invisible => 1,
        horizon_client::blocks::RenderShape::Animated => 2,
    };
    let outline = sf
        .outline
        .iter()
        .take(255)
        .map(|b| {
            [
                b[0] as f32,
                b[1] as f32,
                b[2] as f32,
                b[3] as f32,
                b[4] as f32,
                b[5] as f32,
            ]
        })
        .collect();
    Some(WorldBlock {
        id: state.name.clone(),
        properties,
        fluid,
        flags,
        light_emission: sf.emission,
        light_block: sf.dampening,
        render_shape,
        outline,
    })
}

fn aabb6(b: horizon_core::geometry::Aabb) -> [f64; 6] {
    let lo = b.min_position();
    let hi = b.max_position();
    [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]
}

fn point_bounds(pos: [f64; 3], width: f32, height: f32) -> [f64; 6] {
    let half = f64::from(width) / 2.0;
    [
        pos[0] - half,
        pos[1],
        pos[2] - half,
        pos[0] + half,
        pos[1] + f64::from(height),
        pos[2] + half,
    ]
}

/// The version 8 wire `variant_id` for a mob's kind and numeric variant: a namespaced registry
/// id for data-driven entity variants, empty for species that use numeric variants.
fn mob_variant_id(kind: &str, variant: u8) -> String {
    match kind {
        "minecraft:cat" => {
            const CAT_VARIANTS: [&str; 11] = [
                "tabby",
                "black",
                "red",
                "siamese",
                "british_shorthair",
                "calico",
                "persian",
                "ragdoll",
                "white",
                "jellie",
                "all_black",
            ];
            format!(
                "minecraft:{}",
                CAT_VARIANTS[usize::from(variant).min(CAT_VARIANTS.len() - 1)]
            )
        }
        "minecraft:wolf" => {
            const WOLF_VARIANTS: [&str; 9] = [
                "pale", "spotted", "snowy", "black", "ashen", "rusty", "woods", "chestnut",
                "striped",
            ];
            format!(
                "minecraft:{}",
                WOLF_VARIANTS[usize::from(variant).min(WOLF_VARIANTS.len() - 1)]
            )
        }
        "minecraft:frog" | "minecraft:pig" | "minecraft:cow" | "minecraft:chicken" => {
            let climate = match variant {
                1 => "warm",
                2 => "cold",
                _ => "temperate",
            };
            format!("minecraft:{climate}")
        }
        _ => String::new(),
    }
}

/// The version 8 `entity_flags` byte: 1 tame, 2 sitting, 4 sheared, 8 saddled, 16 chested,
/// 32 playerCreated, 64 charged, 128 lying (cats lying or relaxing).
fn mob_entity_flags(extra: &horizon_client::mobs::Extra, kind: &str) -> u8 {
    let mut flags = 0u8;
    if extra.tame {
        flags |= 1;
    }
    if extra.sitting {
        flags |= 2;
    }
    if extra.sheared {
        flags |= 4;
    }
    if extra.saddled {
        flags |= 8;
    }
    if extra.chested {
        flags |= 16;
    }
    if extra.player_created {
        flags |= 32;
    }
    if extra.charged {
        flags |= 64;
    }
    if kind == "minecraft:cat" && (extra.flag || extra.relax_one) {
        flags |= 128;
    }
    flags
}

/// The version 8 `(leash_holder, leash_pos)` fields of a mob: a mob or boat holder's network id,
/// the local player's id for `Holder::Player`, and a fence knot's block for `Holder::Knot` or a
/// pending knot.
fn mob_leash(
    leash: Option<horizon_client::mobs::leash::Holder>,
    pending: Option<horizon_client::mobs::leash::Pending>,
    player_id: i32,
) -> (i32, Option<[i32; 3]>) {
    use horizon_client::mobs::leash::{Holder, Pending};
    let mut holder = -1i32;
    let mut pos = None;
    match leash {
        Some(Holder::Player) => holder = player_id,
        Some(Holder::Mob(id)) => holder = i32::try_from(id).unwrap_or(-1),
        Some(Holder::Boat(id)) => holder = i32::try_from(id).unwrap_or(-1),
        Some(Holder::Knot(at)) => pos = Some(at),
        None => {}
    }
    if pos.is_none()
        && let Some(Pending::Knot(at)) = pending
    {
        pos = Some(at);
    }
    (holder, pos)
}

/// Hashes a mob's leash holder and pending leash into the entity resync signature (the leash
/// enums do not derive `Hash`).
fn hash_mob_leash(
    h: &mut impl Hasher,
    leash: Option<horizon_client::mobs::leash::Holder>,
    pending: Option<horizon_client::mobs::leash::Pending>,
) {
    use horizon_client::mobs::leash::{Holder, Pending};
    match leash {
        Some(Holder::Player) => {
            1u8.hash(h);
        }
        Some(Holder::Mob(id)) => {
            2u8.hash(h);
            id.hash(h);
        }
        Some(Holder::Boat(id)) => {
            3u8.hash(h);
            id.hash(h);
        }
        Some(Holder::Knot(at)) => {
            4u8.hash(h);
            at.hash(h);
        }
        None => 0u8.hash(h),
    }
    match pending {
        Some(Pending::Uuid(uuid)) => {
            1u8.hash(h);
            uuid.hash(h);
        }
        Some(Pending::Knot(at)) => {
            2u8.hash(h);
            at.hash(h);
        }
        None => 0u8.hash(h),
    }
}

fn base_entity(
    id: i32,
    kind: &str,
    position: [f64; 3],
    bounds: [f64; 6],
    width: f32,
    height: f32,
    eye_height: f32,
    uuid: Option<u128>,
) -> WorldEntity {
    WorldEntity {
        id,
        kind: kind.to_owned(),
        position,
        bounds,
        width,
        height,
        eye_height,
        yaw: 0.0,
        pitch: 0.0,
        body_yaw: 0.0,
        head_yaw: 0.0,
        health: 20.0,
        max_health: 20.0,
        uuid,
        flags: wire::world::ENT_ALIVE,
        name: String::new(),
        name_json: String::new(),
        velocity: [0.0; 3],
        pose: 0,
        absorption: 0.0,
        vehicle: -1,
        passengers: Vec::new(),
        effects: Vec::new(),
        equipment: Default::default(),
        variant: 0,
        variant2: 0,
        variant3: 0,
        color: 0,
        size: 0,
        variant_id: String::new(),
        owner: None,
        leash_holder: -1,
        leash_pos: None,
        entity_flags: 0,
        villager_xp: 0,
    }
}

/// The entity's display name as component JSON from the player list (empty when none).
fn player_name_json(
    r: Option<&super::remote::Remote>,
    entity_id: i32,
    uuid: Option<u128>,
) -> String {
    r.map_or_else(String::new, |r| r.java_player_name_json(entity_id, uuid))
}

struct EntitySnapshotBuilder<'a> {
    facts: &'a HashMap<String, EntityTypeFact>,
    center: [f64; 3],
    types: Vec<WorldEntityType>,
    type_index: HashMap<String, usize>,
    entities: Vec<WorldEntity>,
    seen: HashSet<i32>,
}

impl<'a> EntitySnapshotBuilder<'a> {
    fn new(facts: &'a HashMap<String, EntityTypeFact>, center: [f64; 3]) -> Self {
        let mut types: Vec<WorldEntityType> = facts
            .iter()
            .map(|(id, f)| WorldEntityType {
                id: id.clone(),
                width: f.width,
                height: f.height,
                eye_height: f.eye_height,
                category: f.category,
                flags: if f.fire_immune {
                    wire::world::TYPE_FIRE_IMMUNE
                } else {
                    0
                },
            })
            .collect();
        types.sort_by(|a, b| a.id.cmp(&b.id));
        let type_index = types
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id.clone(), i))
            .collect();
        Self {
            facts,
            center,
            types,
            type_index,
            entities: Vec::new(),
            seen: HashSet::new(),
        }
    }

    fn fact(&self, kind: &str) -> EntityTypeFact {
        self.facts.get(kind).cloned().unwrap_or(EntityTypeFact {
            width: 0.6,
            height: 1.8,
            eye_height: 1.62,
            category: 7,
            fire_immune: false,
        })
    }

    fn ensure_type(&mut self, kind: &str) {
        if self.type_index.contains_key(kind) {
            return;
        }
        let f = self.fact(kind);
        let index = self.types.len();
        self.types.push(WorldEntityType {
            id: kind.to_owned(),
            width: f.width,
            height: f.height,
            eye_height: f.eye_height,
            category: f.category,
            flags: if f.fire_immune {
                wire::world::TYPE_FIRE_IMMUNE
            } else {
                0
            },
        });
        self.type_index.insert(kind.to_owned(), index);
    }

    fn add(&mut self, mut e: WorldEntity) {
        if e.flags & wire::world::ENT_REMOVED != 0 {
            return;
        }
        let dx = e.position[0] - self.center[0];
        let dy = e.position[1] - self.center[1];
        let dz = e.position[2] - self.center[2];
        if dx * dx + dy * dy + dz * dz > ENTITY_SNAPSHOT_RADIUS * ENTITY_SNAPSHOT_RADIUS {
            return;
        }
        if !self.seen.insert(e.id) {
            return;
        }
        if e.uuid.is_some() {
            e.flags |= wire::world::ENT_HAS_UUID;
        }
        self.ensure_type(&e.kind);
        self.entities.push(e);
    }
}

fn entity_facing_yaw(facing: u8, data_2d: bool) -> f32 {
    if data_2d {
        match facing & 3 {
            0 => 0.0,
            1 => 90.0,
            2 => 180.0,
            _ => -90.0,
        }
    } else {
        match facing {
            2 => 180.0,
            3 => 0.0,
            4 => 90.0,
            5 => -90.0,
            _ => 0.0,
        }
    }
}

/// Builds the entity section around `center`: living entities, players, and the tracked non-living
/// entities within [`ENTITY_SNAPSHOT_RADIUS`], plus the type palette from `entity-types.json`.
fn build_world_entities(
    game: &Game<'_>,
    center: [f64; 3],
    facts: &HashMap<String, EntityTypeFact>,
) -> (Vec<WorldEntityType>, Vec<WorldEntity>) {
    use horizon_client::lan::playerdata::ints_uuid;
    let mut b = EntitySnapshotBuilder::new(facts, center);
    let uuid_for = |id: i32| -> Option<u128> {
        if let Some(r) = game.remote.as_ref()
            && let Some((uuid, _)) = r.level_player(id)
        {
            return Some(uuid);
        }
        game.persist.uuids.get(&(id as u32)).copied().map(ints_uuid)
    };
    let add_player_flags =
        |r: &super::remote::Remote, id: i32, flags: &mut u32, name: &mut String| {
            if let Some((_, Some(profile_name))) = r.level_player(id) {
                *name = profile_name.to_owned();
            }
            if let Some(mode) = r.level_player_game_mode(id) {
                match mode {
                    1 => *flags |= wire::world::ENT_CREATIVE,
                    3 => *flags |= wire::world::ENT_SPECTATOR,
                    _ => {}
                }
            }
        };
    let items = Some(game.items());
    let local_player_id = game.player.as_ref().map_or(-1, |p| p.entity_id);
    let mut rider_hints: Vec<(i32, i32)> = Vec::new();

    if let Some(p) = game.player.as_ref() {
        let id = p.entity_id;
        let pos = p.position;
        let dims = p.dimensions;
        let mut flags = wire::world::ENT_PLAYER
            | wire::world::ENT_LIVING
            | wire::world::ENT_SELF
            | game.record_entity_flags();
        if p.spectator {
            flags |= wire::world::ENT_SPECTATOR;
        }
        if p.ground.on_ground {
            flags |= wire::world::ENT_ON_GROUND;
        }
        if p.pose == horizon_client::pose::Pose::Crouching || p.shift_key_down {
            flags |= wire::world::ENT_CROUCHING;
        }
        if p.sprinting {
            flags |= wire::world::ENT_SPRINTING;
        }
        let health = p.health.health();
        if health <= 0.0 || p.health.dead_or_dying() {
            flags &= !wire::world::ENT_ALIVE;
        } else {
            flags |= wire::world::ENT_ALIVE;
        }
        // `attribute` needs `&mut PlayerMotion`; the snapshot runs with `&self`, so use the
        // vanilla player maximum (a server modifier would only change how many hearts are taken).
        let max_health = 20.0f32;
        let (uuid, name) = game.remote.as_ref().map_or_else(
            || (uuid_for(id), String::new()),
            |r| (Some(r.profile()), r.profile_name.clone()),
        );
        let mut e = base_entity(
            id,
            "minecraft:player",
            [pos.x, pos.y, pos.z],
            aabb6(dims.bounds(pos)),
            dims.width,
            dims.height,
            dims.eye_height,
            uuid,
        );
        e.yaw = game.yaw;
        e.pitch = game.pitch;
        e.body_yaw = p.yaw;
        e.head_yaw = p.head_yaw;
        e.health = health;
        e.max_health = max_health;
        e.flags = flags;
        e.name = name;
        e.name_json = player_name_json(game.remote.as_ref(), id, uuid);
        e.velocity = [p.velocity.x, p.velocity.y, p.velocity.z];
        e.pose = pose_code(p.pose);
        e.absorption = p.health.absorption();
        e.vehicle = game
            .riding
            .and_then(|id| i32::try_from(id).ok())
            .unwrap_or(-1);
        e.effects = game
            .potions
            .effects
            .list
            .iter()
            .take(wire::world::MAX_ENTITY_EFFECTS)
            .map(|fx| WorldEffect {
                id: effect_registry_id(fx.id),
                amplifier: fx.amplifier.clamp(0, 255) as u8,
                duration: fx.duration,
                flags: effect_flags(fx.ambient, fx.visible),
            })
            .collect();
        e.equipment = WorldEquipment {
            mainhand: equipped_stack(
                game.inventory
                    .get(game.selected)
                    .and_then(|slot| slot.as_ref()),
                items,
            ),
            offhand: equipped_stack(game.offhand.as_ref(), items),
            feet: equipped_stack(game.armor[3].as_ref(), items),
            legs: equipped_stack(game.armor[2].as_ref(), items),
            chest: equipped_stack(game.armor[1].as_ref(), items),
            head: equipped_stack(game.armor[0].as_ref(), items),
        };
        b.add(e);
    }

    for m in &game.mobs {
        if m.removed {
            continue;
        }
        let id = m.id as i32;
        let is_player = m.kind.id == "minecraft:player";
        let pos = m.position;
        let bounds = aabb6(m.bounds());
        let mut flags = wire::world::ENT_LIVING;
        if is_player {
            flags |= wire::world::ENT_PLAYER;
        }
        if m.alive() {
            flags |= wire::world::ENT_ALIVE;
        } else {
            flags &= !wire::world::ENT_ALIVE;
        }
        if m.invisible {
            flags |= wire::world::ENT_INVISIBLE;
        }
        if m.glowing {
            flags |= wire::world::ENT_GLOWING;
        }
        if m.on_ground {
            flags |= wire::world::ENT_ON_GROUND;
        }
        if m.extra.crouching {
            flags |= wire::world::ENT_CROUCHING;
        }
        if m.extra.sprinting {
            flags |= wire::world::ENT_SPRINTING;
        }
        if m.extra.age < 0 {
            flags |= wire::world::ENT_BABY;
        }
        let mut name = m.custom_name.clone().unwrap_or_default();
        if is_player && let Some(r) = game.remote.as_ref() {
            add_player_flags(r, id, &mut flags, &mut name);
        }
        let width = (bounds[3] - bounds[0]) as f32;
        let height = (bounds[4] - bounds[1]) as f32;
        let mut e = base_entity(
            id,
            m.kind.id.as_str(),
            [pos.x, pos.y, pos.z],
            bounds,
            width,
            height,
            m.kind.eye_height as f32,
            uuid_for(id),
        );
        e.yaw = m.yaw;
        e.pitch = m.head_pitch;
        e.body_yaw = m.body_yaw;
        e.head_yaw = m.head_yaw;
        e.health = m.health;
        e.max_health = m.attrs.max_health;
        e.flags = flags;
        e.name = name;
        if is_player {
            e.name_json = player_name_json(game.remote.as_ref(), id, e.uuid);
        }
        e.velocity = [m.velocity.x, m.velocity.y, m.velocity.z];
        e.pose = network_pose_code(if is_player {
            m.extra.synced_pose
        } else {
            m.extra.pose
        });
        e.absorption = m.absorption;
        e.vehicle = m
            .extra
            .mount
            .and_then(|id| i32::try_from(id).ok())
            .unwrap_or(-1);
        e.effects = m
            .extra
            .effects
            .iter()
            .take(wire::world::MAX_ENTITY_EFFECTS)
            .map(|&(id, duration, amplifier)| {
                let hidden = m.extra.hidden_effects.contains(&id);
                let ambient = m.extra.effect_ambient || m.extra.ambient_effects.contains(&id);
                WorldEffect {
                    id: effect_registry_id(id),
                    amplifier: amplifier.clamp(0, 255) as u8,
                    duration,
                    flags: (if ambient {
                        wire::world::EFFECT_AMBIENT
                    } else {
                        0
                    }) | if hidden {
                        0
                    } else {
                        wire::world::EFFECT_VISIBLE | wire::world::EFFECT_SHOW_ICON
                    },
                }
            })
            .collect();
        let stacks = m.equipment_stacks();
        e.equipment = WorldEquipment {
            mainhand: equipped_stack(stacks[0].as_ref(), items),
            offhand: equipped_stack(stacks[1].as_ref(), items),
            feet: equipped_stack(stacks[2].as_ref(), items),
            legs: equipped_stack(stacks[3].as_ref(), items),
            chest: equipped_stack(stacks[4].as_ref(), items),
            head: equipped_stack(stacks[5].as_ref(), items),
        };
        e.variant = m.extra.variant;
        e.variant2 = m.extra.variant2;
        e.variant3 = m.extra.variant3;
        e.color = m.extra.color;
        e.size = m
            .extra
            .size
            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
        e.variant_id = mob_variant_id(m.kind.id.as_str(), m.extra.variant);
        e.owner = m.extra.owner.map(ints_uuid);
        let (leash_holder, leash_pos) =
            mob_leash(m.extra.leash, m.extra.leash_pending, local_player_id);
        e.leash_holder = leash_holder;
        e.leash_pos = leash_pos;
        e.entity_flags = mob_entity_flags(&m.extra, m.kind.id.as_str());
        e.villager_xp = horizon_client::mobs::villager::xp(m);
        if let Some(rider) = m.extra.rider {
            rider_hints.push((id, rider as i32));
        }
        b.add(e);
    }

    for item in &game.dropped {
        let id = item.id as i32;
        let pos = item.position;
        let mut e = base_entity(
            id,
            "minecraft:item",
            [pos.x, pos.y, pos.z],
            aabb6(item.bounds()),
            0.25,
            0.25,
            0.2125,
            uuid_for(id),
        );
        e.yaw = item.rotation[0];
        e.pitch = item.rotation[1];
        e.body_yaw = e.yaw;
        e.head_yaw = e.yaw;
        e.health = item.health as f32;
        e.max_health = 5.0;
        if item.on_ground {
            e.flags |= wire::world::ENT_ON_GROUND;
        }
        if item.health <= 0 {
            e.flags &= !wire::world::ENT_ALIVE;
        }
        b.add(e);
    }

    for orb in &game.orbs {
        let id = orb.id as i32;
        let pos = orb.position;
        let mut e = base_entity(
            id,
            "minecraft:experience_orb",
            [pos.x, pos.y, pos.z],
            aabb6(orb.bounds()),
            0.5,
            0.5,
            0.425,
            uuid_for(id),
        );
        e.yaw = orb.rotation[0];
        e.pitch = orb.rotation[1];
        e.body_yaw = e.yaw;
        e.head_yaw = e.yaw;
        e.health = orb.health as f32;
        e.max_health = 5.0;
        if orb.on_ground {
            e.flags |= wire::world::ENT_ON_GROUND;
        }
        if orb.health <= 0 {
            e.flags &= !wire::world::ENT_ALIVE;
        }
        b.add(e);
    }

    for boat in &game.boats {
        let id = boat.id as i32;
        let pos = boat.position;
        let bounds = aabb6(boat.bounds());
        let mut e = base_entity(
            id,
            &boat.entity_type(),
            [pos.x, pos.y, pos.z],
            bounds,
            (bounds[3] - bounds[0]) as f32,
            (bounds[4] - bounds[1]) as f32,
            0.5625,
            uuid_for(id),
        );
        e.yaw = boat.yaw;
        e.pitch = boat.pitch;
        e.body_yaw = e.yaw;
        e.head_yaw = e.yaw;
        if boat.on_ground {
            e.flags |= wire::world::ENT_ON_GROUND;
        }
        b.add(e);
    }

    for cart in &game.carts {
        let id = cart.id as i32;
        let pos = cart.position;
        let mut e = base_entity(
            id,
            cart.kind.id(),
            [pos.x, pos.y, pos.z],
            aabb6(cart.bounds()),
            0.98,
            0.7,
            0.595,
            uuid_for(id),
        );
        e.yaw = cart.yaw;
        e.pitch = cart.pitch;
        e.body_yaw = e.yaw;
        e.head_yaw = e.yaw;
        if cart.on_ground {
            e.flags |= wire::world::ENT_ON_GROUND;
        }
        b.add(e);
    }

    for p in &game.creatures.projectiles {
        let id = p.id as i32;
        let pos = p.position;
        let size = p.kind.size() as f32;
        let mut e = base_entity(
            id,
            p.kind.id(),
            [pos.x, pos.y, pos.z],
            aabb6(p.bounds()),
            size,
            size,
            p.kind.eye_height() as f32,
            uuid_for(id),
        );
        e.yaw = p.yaw;
        e.pitch = p.pitch;
        e.body_yaw = e.yaw;
        e.head_yaw = e.yaw;
        b.add(e);
    }

    for t in &game.tridents {
        let id = t.id as i32;
        let pos = t.position;
        let mut e = base_entity(
            id,
            "minecraft:trident",
            [pos.x, pos.y, pos.z],
            point_bounds([pos.x, pos.y, pos.z], 0.5, 0.5),
            0.5,
            0.5,
            0.13,
            uuid_for(id),
        );
        e.yaw = t.yaw;
        e.pitch = t.pitch;
        e.body_yaw = e.yaw;
        e.head_yaw = e.yaw;
        if t.in_ground {
            e.flags |= wire::world::ENT_ON_GROUND;
        }
        b.add(e);
    }

    for r in &game.rockets {
        let id = r.id as i32;
        let pos = r.position;
        let f = b.fact("minecraft:firework_rocket");
        let mut e = base_entity(
            id,
            "minecraft:firework_rocket",
            [pos.x, pos.y, pos.z],
            point_bounds([pos.x, pos.y, pos.z], f.width, f.height),
            f.width,
            f.height,
            f.eye_height,
            uuid_for(id),
        );
        e.yaw = r.rotation[0];
        e.pitch = r.rotation[1];
        e.body_yaw = e.yaw;
        e.head_yaw = e.yaw;
        b.add(e);
    }

    for t in &game.tnts {
        let id = t.id as i32;
        let pos = t.position;
        let f = b.fact("minecraft:tnt");
        let mut e = base_entity(
            id,
            "minecraft:tnt",
            [pos.x, pos.y, pos.z],
            point_bounds([pos.x, pos.y, pos.z], f.width, f.height),
            f.width,
            f.height,
            f.eye_height,
            uuid_for(id),
        );
        e.yaw = t.rotation[0];
        e.pitch = t.rotation[1];
        e.body_yaw = e.yaw;
        e.head_yaw = e.yaw;
        if t.on_ground {
            e.flags |= wire::world::ENT_ON_GROUND;
        }
        b.add(e);
    }

    for p in &game.paintings {
        let id = p.id as i32;
        let (lo, hi) = p.bounds();
        let bounds = [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]];
        let pos = [f64::from(p.pos[0]) + 0.5, lo[1], f64::from(p.pos[2]) + 0.5];
        let mut e = base_entity(
            id,
            "minecraft:painting",
            pos,
            bounds,
            (hi[0] - lo[0]) as f32,
            (hi[1] - lo[1]) as f32,
            (hi[1] - lo[1]) as f32 * 0.85,
            uuid_for(id),
        );
        e.yaw = entity_facing_yaw(p.facing, true);
        e.body_yaw = e.yaw;
        e.head_yaw = e.yaw;
        let variant = p.variant.as_ref();
        e.variant_id = if variant.is_empty() || variant.contains(':') {
            variant.to_owned()
        } else {
            format!("minecraft:{variant}")
        };
        b.add(e);
    }

    for f in &game.item_frames {
        let id = f.id as i32;
        let (lo, hi) = f.bounds();
        let bounds = [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]];
        let pos = [
            f64::from(f.pos[0]) + 0.5,
            f64::from(f.pos[1]) + 0.5,
            f64::from(f.pos[2]) + 0.5,
        ];
        let mut e = base_entity(
            id,
            f.kind(),
            pos,
            bounds,
            (hi[0] - lo[0]) as f32,
            (hi[1] - lo[1]) as f32,
            0.0,
            uuid_for(id),
        );
        e.yaw = entity_facing_yaw(f.facing, false);
        e.body_yaw = e.yaw;
        e.head_yaw = e.yaw;
        if f.invisible {
            e.flags |= wire::world::ENT_INVISIBLE;
        }
        b.add(e);
    }

    for s in &game.armor_stands {
        let id = s.id as i32;
        let pos = s.position;
        let bounds = aabb6(s.bounds());
        let scale = if s.small { 0.5 } else { 1.0 };
        let mut flags = wire::world::ENT_LIVING;
        if s.health > 0.0 {
            flags |= wire::world::ENT_ALIVE;
        } else {
            flags &= !wire::world::ENT_ALIVE;
        }
        if s.invisible {
            flags |= wire::world::ENT_INVISIBLE;
        }
        let mut e = base_entity(
            id,
            "minecraft:armor_stand",
            [pos.x, pos.y, pos.z],
            bounds,
            (bounds[3] - bounds[0]) as f32,
            (bounds[4] - bounds[1]) as f32,
            1.7775 * scale,
            uuid_for(id),
        );
        e.yaw = s.yaw;
        e.pitch = s.pitch;
        e.body_yaw = s.yaw;
        e.head_yaw = s.yaw;
        e.health = s.health;
        e.max_health = 20.0;
        e.flags = flags;
        b.add(e);
    }

    for c in &game.crystals {
        let id = c.id as i32;
        let pos = c.position;
        let bounds = [
            pos.x - 1.0,
            pos.y,
            pos.z - 1.0,
            pos.x + 1.0,
            pos.y + 2.0,
            pos.z + 1.0,
        ];
        let e = base_entity(
            id,
            "minecraft:end_crystal",
            [pos.x, pos.y, pos.z],
            bounds,
            2.0,
            2.0,
            0.0,
            uuid_for(id),
        );
        b.add(e);
    }

    for (&id, i) in &game.interactions {
        let pos = i.position;
        let e = base_entity(
            id,
            "minecraft:interaction",
            [pos.x, pos.y, pos.z],
            aabb6(i.bounds()),
            i.width,
            i.height,
            0.0,
            uuid_for(id),
        );
        b.add(e);
    }

    if let Some(r) = game.remote.as_ref() {
        r.for_each_tracked(|id, kind, position| {
            if b.seen.contains(&id) {
                return;
            }
            let f = b.fact(kind);
            let mut flags = wire::world::ENT_ALIVE;
            let mut name = String::new();
            let mut uuid = uuid_for(id);
            let is_living = f.category != 7;
            if kind == "minecraft:player" {
                flags |= wire::world::ENT_PLAYER | wire::world::ENT_LIVING;
                if let Some((u, n)) = r.level_player(id) {
                    uuid = Some(u);
                    if let Some(n) = n {
                        name = n.to_owned();
                    }
                }
                if let Some(mode) = r.level_player_game_mode(id) {
                    match mode {
                        1 => flags |= wire::world::ENT_CREATIVE,
                        3 => flags |= wire::world::ENT_SPECTATOR,
                        _ => {}
                    }
                }
            } else if is_living {
                flags |= wire::world::ENT_LIVING;
            }
            let mut e = base_entity(
                id,
                kind,
                position,
                point_bounds(position, f.width, f.height),
                f.width,
                f.height,
                f.eye_height,
                uuid,
            );
            e.flags = flags;
            e.name = name;
            if kind == "minecraft:player" {
                e.name_json = player_name_json(Some(r), id, uuid);
            }
            b.add(e);
        });
    }

    link_entity_vehicles(&mut b.entities, &rider_hints);
    b.entities.sort_by_key(|e| e.id);
    b.types.sort_by(|a, c| a.id.cmp(&c.id));
    (b.types, b.entities)
}

/// Links vehicles and passengers (`vehicle` -> the vehicle's `passengers`, mob `rider` hints ->
/// `vehicle`/`passengers`) among the entities that made it into the snapshot.
fn link_entity_vehicles(entities: &mut [WorldEntity], rider_hints: &[(i32, i32)]) {
    if entities.is_empty() {
        return;
    }
    let index: HashMap<i32, usize> = entities
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id, i))
        .collect();
    let vehicles: Vec<(i32, i32)> = entities
        .iter()
        .filter(|e| e.vehicle >= 0)
        .map(|e| (e.id, e.vehicle))
        .collect();
    for (id, vehicle) in vehicles {
        if id < 0 || id == vehicle {
            continue;
        }
        if let Some(&target) = index.get(&vehicle) {
            let target_entity = &mut entities[target];
            if target_entity.passengers.len() < wire::world::MAX_ENTITY_PASSENGERS
                && !target_entity.passengers.contains(&id)
            {
                target_entity.passengers.push(id);
            }
        }
    }
    for &(mob, rider) in rider_hints {
        if mob < 0 || rider < 0 || mob == rider {
            continue;
        }
        let (Some(&mob_index), Some(&rider_index)) = (index.get(&mob), index.get(&rider)) else {
            continue;
        };
        if entities[rider_index].vehicle >= 0 || entities[mob_index].vehicle == rider {
            continue;
        }
        entities[rider_index].vehicle = mob;
        let mob_entity = &mut entities[mob_index];
        if mob_entity.passengers.len() < wire::world::MAX_ENTITY_PASSENGERS
            && !mob_entity.passengers.contains(&rider)
        {
            mob_entity.passengers.push(rider);
        }
    }
}

/// Wire pose code of a resident `Pose`.
fn pose_code(pose: horizon_client::pose::Pose) -> u8 {
    use horizon_client::pose::Pose;
    match pose {
        Pose::Standing => 0,
        Pose::Crouching => 1,
        Pose::Swimming => 2,
        Pose::FallFlying => 3,
        Pose::Sleeping => 4,
        Pose::SpinAttack => 5,
    }
}

/// Wire pose code of a network `Pose.id` (0..=17); poses the player enum lacks map to standing.
fn network_pose_code(id: u8) -> u8 {
    pose_code(horizon_client::pose::Pose::from_id(i32::from(id)))
}

/// A mob effect or potion effect registry id: effect ids are stored without a namespace
/// (`speed`), unless they are a content mod's (`ns:path`).
fn effect_registry_id(id: &str) -> String {
    if id.contains(':') {
        id.to_owned()
    } else {
        format!("minecraft:{id}")
    }
}

/// `WorldEffect.flags` for a player effect (`hidden` effects are omitted from the list).
fn effect_flags(ambient: bool, visible: bool) -> u8 {
    (if ambient {
        wire::world::EFFECT_AMBIENT
    } else {
        0
    }) | if visible {
        wire::world::EFFECT_VISIBLE | wire::world::EFFECT_SHOW_ICON
    } else {
        0
    }
}

/// A worn or held stack for `WorldEquipment`, or None when the slot is empty.
fn equipped_stack(s: Option<&ItemStack>, items: Option<&Items>) -> Option<WorldItemStack> {
    s.filter(|s| s.count > 0).map(|s| wire_item_stack(s, items))
}

/// Hashes an equipped stack's item id, count and damage into an entity signature.
fn hash_equipment_slot(h: &mut std::collections::hash_map::DefaultHasher, s: Option<&ItemStack>) {
    if let Some(s) = s.filter(|s| s.count > 0) {
        s.item.as_ref().hash(h);
        s.count.hash(h);
        s.damage.hash(h);
    } else {
        0u8.hash(h);
    }
}

/// A stable hash of an item stack's components (0 when the stack has only item and count), so
/// facade stacks that differ only by components never compare equal.
fn item_stack_components_hash(s: &ItemStack) -> i32 {
    if s.extra.is_some() || s.damage != 0 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (s.damage, format!("{:?}", s.extra)).hash(&mut h);
        (h.finish() as i32) | 1
    } else {
        0
    }
}

/// Minecraft network NBT bytes (root tag type byte, no root name) of `tag`, when it encodes and
/// fits `wire::world::MAX_ITEM_NBT` (item NBT and mod block-entity raw NBT).
fn network_nbt_bytes(tag: &horizon_world::nbt::Tag) -> Option<Vec<u8>> {
    let bytes =
        horizon_world::nbt::write_network(tag, horizon_world::nbt::Limits::default()).ok()?;
    (!bytes.is_empty() && bytes.len() <= wire::world::MAX_ITEM_NBT).then_some(bytes)
}

/// The raw network NBT of a non-empty stack whose item is registered in the facade's item list,
/// or None for an empty/unregistered stack or one whose NBT cannot be encoded within
/// `wire::snap::MAX_STACK_NBT`.
fn stack_nbt_for(items: &HashMap<Arc<str>, i32>, s: &Option<ItemStack>) -> Option<Vec<u8>> {
    let s = s.as_ref().filter(|s| s.count > 0)?;
    items.get(&s.item)?;
    let tag = horizon_items::item_nbt::item_to_nbt(s);
    let bytes = network_nbt_bytes(&tag)?;
    (!bytes.is_empty() && bytes.len() <= wire::snap::MAX_STACK_NBT).then_some(bytes)
}

fn wire_item_stack(s: &ItemStack, items: Option<&Items>) -> WorldItemStack {
    let item_max = items
        .and_then(|items| items.items.get(&s.item))
        .map_or(0, |info| info.max_damage);
    let max_damage = horizon_client::item_render::cit::stack_max_damage(s, item_max);
    let tag = horizon_items::item_nbt::item_to_nbt(s);
    WorldItemStack {
        item: s.item.to_string(),
        count: s.count.max(1),
        components: item_stack_components_hash(s),
        damage: s.damage.min(i32::MAX as u32) as i32,
        max_damage: if item_max == 0 {
            0
        } else {
            max_damage.min(i32::MAX as u32) as i32
        },
        nbt: network_nbt_bytes(&tag),
    }
}

fn wire_container(slots: &[Option<ItemStack>], items: Option<&Items>) -> WorldContainer {
    let limit = wire::world::BE_MAX_CONTAINER_SLOTS as usize;
    let size = slots.len().clamp(1, limit) as u16;
    let mut out = Vec::new();
    for (i, stack) in slots.iter().take(size as usize).enumerate() {
        if let Some(stack) = stack.as_ref().filter(|s| s.count > 0) {
            out.push(WorldContainerSlot {
                slot: i as u16,
                stack: wire_item_stack(stack, items),
            });
        }
    }
    WorldContainer { size, items: out }
}

fn wire_sign_side(side: &horizon_client::signs::SignText) -> WorldSignSide {
    WorldSignSide {
        lines: side.lines.clone(),
        color: side.color.min(15),
        glowing: side.glowing,
    }
}

/// Dye colour id of a `DyeColor` name (`red`, `light_blue`, ...), 0 when unknown.
fn dye_id(name: &str) -> u8 {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    DYES.iter()
        .position(|(n, _)| *n == name)
        .unwrap_or(0)
        .min(15) as u8
}

/// A banner's base colour from its block id (`red_banner`, `blue_wall_banner`).
fn banner_base_color(block: &str) -> u8 {
    let block = block.strip_prefix("minecraft:").unwrap_or(block);
    block
        .strip_suffix("_wall_banner")
        .or_else(|| block.strip_suffix("_banner"))
        .map_or(0, dye_id)
}

fn wire_banner(banner: &horizon_client::containers::Banner, block: &str) -> WorldBanner {
    WorldBanner {
        base_color: banner_base_color(block),
        layers: banner
            .layers
            .iter()
            .take(64)
            .map(|layer| WorldBannerLayer {
                pattern: layer.pattern.to_string(),
                color: dye_id(&layer.color),
            })
            .collect(),
        name: banner.name.clone(),
    }
}

/// Compact block entity payload for a live world block entity (`BlockEntity::id()` decides for
/// kinds without a modeled payload, `block_name` decides the palette type id and banner colour).
/// With `raw` (the server's network NBT for this block entity), a modelled payload is wrapped in
/// `RawNbtWithPayload` so the facade can load the full NBT before applying the model payload.
fn wire_block_entity_data(
    entity: &BlockEntity,
    block_name: &str,
    items: Option<&Items>,
    raw: Option<&[u8]>,
) -> WorldBlockEntityData {
    let base = match entity {
        BlockEntity::Sign(sign) => WorldBlockEntityData::Sign(WorldSign {
            waxed: sign.waxed,
            front: wire_sign_side(&sign.front),
            back: wire_sign_side(&sign.back),
        }),
        BlockEntity::Chest(chest) => WorldBlockEntityData::Container(wire_container(chest, items)),
        BlockEntity::Furnace(furnace) => {
            WorldBlockEntityData::Container(wire_container(&furnace.items, items))
        }
        BlockEntity::Brewing(brewing) => {
            WorldBlockEntityData::Container(wire_container(&brewing.items, items))
        }
        BlockEntity::Jukebox(jukebox) => {
            WorldBlockEntityData::Container(wire_container(&jukebox.items, items))
        }
        BlockEntity::Crafter(crafter) => {
            WorldBlockEntityData::Container(wire_container(&crafter.items, items))
        }
        BlockEntity::ChiseledBookshelf(bookshelf) => {
            WorldBlockEntityData::Container(wire_container(&bookshelf.items, items))
        }
        BlockEntity::Shelf(shelf) => {
            WorldBlockEntityData::Container(wire_container(&shelf.items, items))
        }
        BlockEntity::Campfire(campfire) => {
            WorldBlockEntityData::Container(wire_container(&campfire.items, items))
        }
        BlockEntity::Lectern(lectern) => WorldBlockEntityData::Lectern(WorldLectern {
            page: lectern.page,
            book: lectern
                .book
                .as_ref()
                .filter(|s| s.count > 0)
                .map(|s| wire_item_stack(s, items)),
        }),
        BlockEntity::Banner(banner) => {
            WorldBlockEntityData::Banner(wire_banner(banner, block_name))
        }
        BlockEntity::Spawner(spawner) => WorldBlockEntityData::Spawner(WorldSpawner {
            entity: spawner
                .next_data()
                .and_then(|data| data.id())
                .unwrap_or_default(),
        }),
        BlockEntity::CommandBlock(command) => {
            WorldBlockEntityData::CommandBlock(WorldCommandBlock {
                command: command.command.clone(),
                auto: command.auto,
                powered: command.powered,
            })
        }
        BlockEntity::Beehive(hive) => WorldBlockEntityData::Beehive(WorldBeehive {
            occupants: hive.bees.len().min(3) as u8,
        }),
        // A mod's block entity: its saved compound as raw network NBT.
        BlockEntity::Mod(machine) => {
            let tag = horizon_world::nbt::Tag::Compound(machine.nbt.clone());
            network_nbt_bytes(&tag)
                .map(WorldBlockEntityData::RawNbt)
                .unwrap_or(WorldBlockEntityData::Empty)
        }
        _ => WorldBlockEntityData::Empty,
    };
    if matches!(
        base.kind(),
        wire::world::BE_KIND_RAW_NBT | wire::world::BE_KIND_RAW_NBT_WITH_PAYLOAD
    ) {
        return base;
    }
    let Some(raw) = raw.filter(|raw| !raw.is_empty() && raw.len() <= wire::world::MAX_ITEM_NBT)
    else {
        return base;
    };
    // A known block entity type only accepts its expected payload kind as the inner payload.
    if let Some(expected) = wire::expected_payload_kind(block_name)
        && expected != base.kind()
    {
        return base;
    }
    WorldBlockEntityData::RawNbtWithPayload {
        raw: raw.to_vec(),
        inner: Box::new(base),
    }
}

/// Collects the block entities in the world region `[origin_x, origin_x + size_x) ×
/// [origin_z, origin_z + size_z)` whose chunk column is loaded, sorted by position, plus the
/// ordered block entity type palette they reference. Besides the world's modelled block entities,
/// raw server NBT positions whose block state maps to a block entity type (such as a decorated
/// pot, which has no modelled entity) are carried as `RawNbt` entries.
fn collect_world_block_entities(
    world: &World,
    registry: &BlockRegistry,
    items: Option<&Items>,
    block_entity_nbt: Option<&HashMap<[i32; 3], Vec<u8>>>,
    origin_x: i32,
    origin_z: i32,
    size_x: i32,
    size_z: i32,
) -> (Vec<String>, Vec<WorldBlockEntity>) {
    enum Source<'a> {
        Modelled(&'a BlockEntity),
        RawNbt,
    }
    let mut entries: Vec<([i32; 3], &BlockEntity)> = (&world.block_entities)
        .into_iter()
        .filter_map(|(pos, entity)| {
            let pos = *pos;
            (pos.0 >= origin_x
                && pos.0 < origin_x.saturating_add(size_x)
                && pos.2 >= origin_z
                && pos.2 < origin_z.saturating_add(size_z)
                && world.loaded(pos.0, pos.2))
            .then_some(([pos.0, pos.1, pos.2], entity))
        })
        .collect();
    entries.sort_unstable_by_key(|(pos, _)| *pos);
    let modelled: HashSet<[i32; 3]> = entries.iter().map(|(pos, _)| *pos).collect();
    let mut merged: Vec<([i32; 3], Source)> = Vec::with_capacity(entries.len());
    for (pos, entity) in entries {
        merged.push((pos, Source::Modelled(entity)));
    }
    if let Some(nbt) = block_entity_nbt {
        for (&pos, raw) in nbt {
            if raw.is_empty() || raw.len() > wire::world::MAX_ITEM_NBT {
                continue;
            }
            if pos[0] < origin_x
                || pos[0] >= origin_x.saturating_add(size_x)
                || pos[2] < origin_z
                || pos[2] >= origin_z.saturating_add(size_z)
                || !world.loaded(pos[0], pos[2])
                || modelled.contains(&pos)
            {
                continue;
            }
            let block_id = world.block(pos[0], pos[1], pos[2]);
            let Some(state) = registry.state(block_id) else {
                continue;
            };
            if state.name.is_empty() || block_entity_type(state.name.as_str()).is_none() {
                continue;
            }
            merged.push((pos, Source::RawNbt));
        }
    }
    merged.sort_unstable_by_key(|(pos, _)| *pos);
    let mut types: Vec<String> = Vec::new();
    let mut out = Vec::with_capacity(merged.len());
    for (pos, source) in merged {
        let block_id = world.block(pos[0], pos[1], pos[2]);
        let block_name = registry
            .state(block_id)
            .map_or("", |state| state.name.as_str());
        let kind = match source {
            Source::Modelled(entity) => block_entity_type(block_name)
                .unwrap_or_else(|| entity.id())
                .to_owned(),
            Source::RawNbt => match block_entity_type(block_name) {
                Some(kind) => kind.to_owned(),
                None => continue,
            },
        };
        if !types.contains(&kind) {
            types.push(kind.clone());
        }
        let data = match source {
            Source::Modelled(entity) => {
                let raw = block_entity_nbt
                    .and_then(|nbt| nbt.get(&pos))
                    .map(Vec::as_slice);
                wire_block_entity_data(entity, block_name, items, raw)
            }
            Source::RawNbt => {
                let Some(raw) = block_entity_nbt
                    .and_then(|nbt| nbt.get(&pos))
                    .filter(|raw| !raw.is_empty() && raw.len() <= wire::world::MAX_ITEM_NBT)
                else {
                    continue;
                };
                WorldBlockEntityData::RawNbt(raw.clone())
            }
        };
        out.push(WorldBlockEntity { pos, kind, data });
    }
    (types, out)
}

/// A cheap hash of the block entities the region snapshot carries, so container/sign/banner
/// edits (which do not move `world.revision`) and raw block-entity NBT changes trigger the same
/// throttled resync as block changes. `nbt_version` is the remote's raw-NBT version, hashed too
/// so NBT-only entries (decorated pots) always move the signature.
fn world_block_entity_signature(
    world: &World,
    registry: &BlockRegistry,
    items: Option<&Items>,
    block_entity_nbt: Option<&HashMap<[i32; 3], Vec<u8>>>,
    nbt_version: u64,
    origin_x: i32,
    origin_z: i32,
    size_x: i32,
    size_z: i32,
) -> u64 {
    let (types, entities) = collect_world_block_entities(
        world,
        registry,
        items,
        block_entity_nbt,
        origin_x,
        origin_z,
        size_x,
        size_z,
    );
    let mut h = std::collections::hash_map::DefaultHasher::new();
    types.hash(&mut h);
    entities.hash(&mut h);
    nbt_version.hash(&mut h);
    h.finish()
}

/// Builds the local world snapshot around `center_chunk`: a 5×5 chunk region (`WORLD_REGION_CHUNKS`,
/// 80×80 blocks) with every section of the dimension's build range, a shared palette of the block
/// states in it, packed sky/block light and 4×4×4 biome grids per section, the
/// `WORLD_SURFACE`/`MOTION_BLOCKING` heightmaps and the region's block entities. Unloaded chunks are air with zero light, the empty
/// biome placeholder and a clear mask bit.
fn build_world_snapshot(
    world: &World,
    registry: &BlockRegistry,
    facts: &BlockFacts,
    items: Option<&Items>,
    block_entity_nbt: Option<&HashMap<[i32; 3], Vec<u8>>>,
    biomes: &Biomes,
    center_chunk: (i32, i32),
    sequence: u64,
    ambient_light: f32,
    entity_types: Vec<WorldEntityType>,
    entities: Vec<WorldEntity>,
) -> Option<WorldSnapshot> {
    let shape: LevelShape = world.shape;
    if shape.height <= 0
        || shape.height % 16 != 0
        || WORLD_REGION_CHUNKS <= 0
        || WORLD_REGION_CHUNKS
            .checked_mul(WORLD_REGION_CHUNKS)
            .is_none_or(|n| n > 32)
    {
        return None;
    }
    let chunks = WORLD_REGION_CHUNKS as usize;
    let radius = WORLD_REGION_CHUNKS / 2;
    let origin_chunk_x = center_chunk.0 - radius;
    let origin_chunk_z = center_chunk.1 - radius;
    let origin_x = origin_chunk_x.checked_mul(16)?;
    let origin_z = origin_chunk_z.checked_mul(16)?;
    let size = WORLD_REGION_CHUNKS.checked_mul(16)?;
    let sections_y = (shape.height / 16) as usize;
    let air = if registry.state(world.air).is_some() && (world.air.0 as usize) < facts.states.len()
    {
        world.air.0
    } else {
        registry.default_state("minecraft:air").map_or(0, |s| s.0)
    };
    let mut palette = Vec::new();
    let mut index_of = HashMap::new();
    let air_index = palette_index(air, registry, facts, &mut index_of, &mut palette, air)?;
    let mut sections = Vec::with_capacity(chunks * chunks * sections_y);
    let mut light_sections = Vec::with_capacity(chunks * chunks * sections_y);
    let mut biome_sections = Vec::with_capacity(chunks * chunks * sections_y);
    // Wire biome palette index 0 is the empty placeholder (`""`) for unloaded/missing sections.
    let mut biome_palette: Vec<String> = vec![String::new()];
    let mut biome_ids: HashMap<String, u16> = HashMap::new();
    let mut biome_wire: HashMap<u16, u16> = HashMap::new();
    let mut chunk_mask = 0u32;
    for cz in 0..WORLD_REGION_CHUNKS {
        for cx in 0..WORLD_REGION_CHUNKS {
            let key = (origin_chunk_x + cx, origin_chunk_z + cz);
            let chunk: Option<&Chunk> = world.chunks.get(&key).map(|c| c.as_ref());
            if chunk.is_some() {
                let bit = cz as usize * chunks + cx as usize;
                if bit < 32 {
                    chunk_mask |= 1u32 << bit;
                }
            }
            for sy in 0..sections_y {
                let y = shape.min_y + sy as i32 * 16;
                let section = chunk
                    .and_then(|c| c.section_index(y).map(|i| (c, i)))
                    .and_then(|(c, i)| c.sections.get(i));
                let Some(section) = section else {
                    sections.push(WorldSection::Uniform(air_index));
                    light_sections.push(WorldLightSection::Uniform(0));
                    biome_sections.push(WorldBiomeSection::Uniform(0));
                    continue;
                };
                if let Some(id) = section.blocks.uniform() {
                    let pi = palette_index(id, registry, facts, &mut index_of, &mut palette, air)?;
                    sections.push(WorldSection::Uniform(pi));
                } else {
                    let mut values = [0u32; wire::world::SECTION_CELLS];
                    section.blocks.unpack(&mut values);
                    let mut cells = Vec::with_capacity(wire::world::SECTION_CELLS);
                    for id in values {
                        cells.push(palette_index(
                            id,
                            registry,
                            facts,
                            &mut index_of,
                            &mut palette,
                            air,
                        )?);
                    }
                    sections.push(WorldSection::Cells(cells));
                }
                match &section.light {
                    Light::Uniform(v) => light_sections.push(WorldLightSection::Uniform(*v)),
                    light => light_sections
                        .push(WorldLightSection::Cells(light.to_array().as_ref().to_vec())),
                }
                let c = chunk?;
                let mut cells = Vec::with_capacity(wire::world::BIOME_SECTION_CELLS);
                let (base_x, base_z) = (origin_x + cx * 16, origin_z + cz * 16);
                for qy in 0..4 {
                    for qz in 0..4 {
                        for qx in 0..4 {
                            let table_id = c.biome(base_x + qx * 4, y + qy * 4, base_z + qz * 4);
                            let wire_id = if let Some(&i) = biome_wire.get(&table_id) {
                                i
                            } else {
                                let name = biomes.get(table_id).name.clone();
                                let i = if let Some(&i) = biome_ids.get(&name) {
                                    i
                                } else {
                                    if biome_palette.len() >= u16::MAX as usize {
                                        return None;
                                    }
                                    let i = biome_palette.len() as u16;
                                    biome_palette.push(name.clone());
                                    biome_ids.insert(name, i);
                                    i
                                };
                                biome_wire.insert(table_id, i);
                                i
                            };
                            cells.push(wire_id);
                        }
                    }
                }
                if let Some(&first) = cells.first()
                    && cells.iter().all(|&v| v == first)
                {
                    biome_sections.push(WorldBiomeSection::Uniform(first));
                } else {
                    biome_sections.push(WorldBiomeSection::Cells(cells));
                }
            }
        }
    }
    let columns = (size as usize).checked_mul(size as usize)?;
    let mut surface_heights = Vec::with_capacity(columns);
    let mut motion_heights = Vec::with_capacity(columns);
    for z in 0..size {
        for x in 0..size {
            let (wx, wz) = (origin_x + x, origin_z + z);
            if world.loaded(wx, wz) {
                surface_heights.push(
                    world
                        .world_surface(wx, wz, |s| facts.is_air(s))
                        .max(shape.min_y),
                );
                motion_heights.push(
                    world
                        .motion_blocking(wx, wz, |s| {
                            if facts.is_air(s) {
                                return false;
                            }
                            let f = facts.get(s);
                            f.full_collision || f.legacy_solid || f.fluid != Fluid::None
                        })
                        .max(shape.min_y),
                );
            } else {
                surface_heights.push(shape.min_y);
                motion_heights.push(shape.min_y);
            }
        }
    }
    if palette.len() > u16::MAX as usize {
        return None;
    }
    let (block_entity_types, block_entities) = collect_world_block_entities(
        world,
        registry,
        items,
        block_entity_nbt,
        origin_x,
        origin_z,
        size,
        size,
    );
    Some(WorldSnapshot {
        sequence,
        origin_x,
        origin_z,
        size_x: size,
        size_z: size,
        min_y: shape.min_y,
        height: shape.height,
        logical_height: shape.logical_height,
        ambient_light,
        has_skylight: shape.sky_light,
        has_ceiling: shape.has_ceiling,
        chunk_mask,
        palette,
        sections,
        light_sections,
        biome_palette,
        biome_sections,
        surface_heights,
        motion_heights,
        entity_types,
        entities,
        block_entity_types,
        block_entities,
    })
}

/// A hash of the palette's models: each block state's id and properties (the keys the facade's
/// `setBlockModels` map carries).
fn palette_signature(palette: &[WorldBlock]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    palette.len().hash(&mut h);
    for block in palette {
        block.id.hash(&mut h);
        block.properties.hash(&mut h);
    }
    h.finish()
}

/// `Direction.get3DDataValue`: 0 down, 1 up, 2 north, 3 south, 4 west, 5 east.
fn model_direction_ord(direction: horizon_assets::model::Direction) -> i8 {
    use horizon_assets::model::Direction;
    match direction {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}

/// Bakes every modelable block-state model of the registry for `Bridge.setBlockModels`: for each
/// state with a bound model choice, its choice (a variant with weights, or multipart parts) and
/// the quads of every baked model it references (sprite ids, cull/facing direction ordinals, tint,
/// shade, effective ambient occlusion, least block/sky light, `neoforge_data.color`, positions
/// and sprite-local UVs). Each block's default state, when it has properties, also gets a
/// bare-block-id entry with the same choice so state lookups without exact keys still answer. A
/// baked model is sent once and shared by the states that use it.
fn build_block_models(game: &Game<'_>) -> JavaBlockModels {
    let registry = game.pack.assets.registry;
    let catalog = &game.pack.render.model_catalog;
    let layer_names = &game.pack.layer_names;
    let mut feed = JavaBlockModels::default();
    let mut model_index: HashMap<usize, i32> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    for state_index in 0..registry.len() {
        if feed.states.len() >= wire::block_models::MAX_STATES {
            break;
        }
        let state_id = BlockStateId(state_index as u32);
        let Some(state) = registry.state(state_id) else {
            continue;
        };
        if state.name.is_empty() || MODEL_FEED_SKIP_BLOCKS.contains(&state.name.as_str()) {
            continue;
        }
        let mut properties: Vec<(String, String)> = state
            .properties
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        properties.sort_by(|a, b| a.0.cmp(&b.0));
        let key = wire::block_model_key(&state.name, &properties);
        if key.is_empty() || key.len() > u16::MAX as usize || seen.contains(&key) {
            continue;
        }
        let Some(choice) = catalog.choice(state_id) else {
            continue;
        };
        let converted = {
            // Index a baked model in the feed, converting its faces on first use.
            let mut index_of = |model: &BakedModel| -> Option<i32> {
                let ptr = std::ptr::from_ref(model) as usize;
                if let Some(&index) = model_index.get(&ptr) {
                    return Some(index);
                }
                if feed.models.len() >= wire::block_models::MAX_MODELS {
                    return None;
                }
                let mut quads: Vec<JavaModelQuad> = Vec::new();
                for face in &model.faces {
                    if quads.len() >= MAX_MODEL_QUADS {
                        break;
                    }
                    let Some(name) = layer_names.get(&face.layer) else {
                        continue;
                    };
                    if name.is_empty() {
                        continue;
                    }
                    let sprite = if name.contains(':') {
                        name.clone()
                    } else {
                        format!("minecraft:{name}")
                    };
                    if sprite.len() > u16::MAX as usize {
                        continue;
                    }
                    let quad = &face.quad;
                    if !quad.positions.iter().flatten().all(|v| v.is_finite())
                        || !quad.uv.iter().flatten().all(|v| v.is_finite())
                    {
                        continue;
                    }
                    quads.push(JavaModelQuad {
                        sprite,
                        tint_index: i8::try_from(quad.tint_index)
                            .ok()
                            .filter(|t| *t >= 0)
                            .unwrap_or(-1),
                        cull: quad.cull.map(model_direction_ord).unwrap_or(-1),
                        facing: model_direction_ord(quad.facing),
                        shade: quad.shade,
                        ambient_occlusion: quad.ambient_occlusion.unwrap_or(model.ambient_occlusion),
                        block_light: quad.light[0].min(15),
                        sky_light: quad.light[1].min(15),
                        color: quad.color.unwrap_or(0),
                        positions: quad.positions,
                        uv: quad.uv,
                    });
                }
                let index = i32::try_from(feed.models.len()).ok()?;
                feed.models.push(JavaBakedModel {
                    ambient_occlusion: model.ambient_occlusion,
                    quads,
                });
                model_index.insert(ptr, index);
                Some(index)
            };
            // A single deterministic entry (weight 0) is a Single; weighted entries are all
            // positive and sum to their total.
            let mut convert = |entries: Vec<(&BakedModel, i32)>| -> Option<JavaModelChoice> {
                if entries.len() == 1 && entries[0].1 == 0 {
                    return Some(JavaModelChoice::Single {
                        model: index_of(entries[0].0)?,
                    });
                }
                let mut total = 0i32;
                let mut out = Vec::with_capacity(entries.len());
                for (model, weight) in entries {
                    if weight <= 0 {
                        return None;
                    }
                    total = total.checked_add(weight)?;
                    out.push((weight, index_of(model)?));
                }
                if out.is_empty() {
                    return None;
                }
                Some(JavaModelChoice::Weighted {
                    total,
                    entries: out,
                })
            };
            match choice {
                StateChoice::Variant(entries) => {
                    convert(entries).map(JavaModelChoiceGroup::Variant)
                }
                StateChoice::Multipart(parts) => parts
                    .into_iter()
                    .map(&mut convert)
                    .collect::<Option<Vec<_>>>()
                    .map(JavaModelChoiceGroup::Multipart),
            }
        };
        let Some(choice) = converted else {
            continue;
        };
        seen.insert(key.clone());
        feed.states.push(JavaStateModel { key, choice: choice.clone() });
        // A default state with properties also answers bare-block-id lookups (the facade falls
        // back to the key before `[`).
        if !properties.is_empty()
            && registry.default_state(state.name.as_str()) == Some(state_id)
            && feed.states.len() < wire::block_models::MAX_STATES
            && state.name.len() <= u16::MAX as usize
            && seen.insert(state.name.clone())
        {
            feed.states.push(JavaStateModel {
                key: state.name.clone(),
                choice,
            });
        }
    }
    feed
}

/// The facade's `JavaMerchantOffer`s for the open merchant's offers, with a hash of the wire
/// fields (counts clamped so the encoder's bounds always hold and offer indices stay aligned).
fn wire_merchant_offers(
    offers: &[horizon_client::merchant::MerchantOffer],
) -> (Vec<JavaMerchantOffer>, u64) {
    let item_id = |stack: &ItemStack| -> String {
        if stack.item.is_empty() {
            "minecraft:air".to_owned()
        } else {
            stack.item.to_string()
        }
    };
    let count = |n: u32| -> i32 { i32::try_from(n).unwrap_or(i32::MAX).max(1) };
    let mut out = Vec::with_capacity(offers.len());
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for offer in offers {
        let cost_a_item = item_id(&offer.base_cost_a.stack);
        let cost_a_count = count(offer.base_cost_a.stack.count);
        let (cost_b_item, cost_b_count) = match &offer.cost_b {
            Some(cost_b) => (Some(item_id(&cost_b.stack)), count(cost_b.stack.count)),
            None => (None, 0),
        };
        let result_item = item_id(&offer.result);
        let result_count = count(offer.result.count);
        let price_multiplier = if offer.price_multiplier.is_finite() {
            offer.price_multiplier
        } else {
            0.05
        };
        let wire_offer = JavaMerchantOffer {
            cost_a_item,
            cost_a_count,
            cost_b_item,
            cost_b_count,
            result_item,
            result_count,
            uses: offer.uses,
            max_uses: offer.max_uses.max(0),
            reward_exp: offer.reward_exp,
            special_price_diff: offer.special_price_diff,
            demand: offer.demand,
            price_multiplier,
            xp: offer.xp,
        };
        wire_offer.cost_a_item.hash(&mut h);
        wire_offer.cost_a_count.hash(&mut h);
        wire_offer.cost_b_item.hash(&mut h);
        wire_offer.cost_b_count.hash(&mut h);
        wire_offer.result_item.hash(&mut h);
        wire_offer.result_count.hash(&mut h);
        wire_offer.uses.hash(&mut h);
        wire_offer.max_uses.hash(&mut h);
        wire_offer.reward_exp.hash(&mut h);
        wire_offer.special_price_diff.hash(&mut h);
        wire_offer.demand.hash(&mut h);
        wire_offer.price_multiplier.to_bits().hash(&mut h);
        wire_offer.xp.hash(&mut h);
        out.push(wire_offer);
    }
    (out, h.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_client::blocks::{RenderShape, Sounds, StateFacts};
    use std::sync::Arc;

    fn state_facts(name: &str, fluid: Fluid, fluid_level: u8, block_entity: bool) -> StateFacts {
        let cube = vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]];
        let air = name == "minecraft:air";
        StateFacts {
            name: Arc::from(name),
            emission: 0,
            dampening: if air { 0 } else { 15 },
            skylight_down: air,
            shape_occlusion: !air,
            can_occlude: !air,
            solid_render: !air,
            hardness: 1.5,
            requires_tool: false,
            replaceable: air,
            random_ticks: false,
            block_entity,
            render_shape: RenderShape::Model,
            full_collision: !air,
            friction: 0.6,
            explosion_resistance: 6.0,
            item: Arc::from(name),
            sounds: Sounds {
                volume: 1.0,
                pitch: 1.0,
                break_sound: Arc::from(""),
                step: Arc::from(""),
                place: Arc::from(""),
                hit: Arc::from(""),
                fall: Arc::from(""),
            },
            fluid,
            fluid_level,
            fluid_falling: false,
            waterlogged: false,
            random_offset: false,
            outline_offset: false,
            legacy_solid: !air,
            sturdy_full: if air { 0 } else { 63 },
            classes: Arc::from([]),
            outline: if air {
                Arc::from([])
            } else {
                Arc::from(cube.into_boxed_slice())
            },
            outline_edges: Arc::from([]),
            map_color: 0,
        }
    }

    fn test_world() -> (World, BlockRegistry, BlockFacts) {
        let json = br#"{
            "defaults":{"minecraft:air":0,"minecraft:stone":1,"minecraft:water":2,"minecraft:oak_log":3,
                "minecraft:chest":4,"minecraft:oak_sign":5,"minecraft:red_banner":6,"minecraft:spawner":7,
                "minecraft:decorated_pot":8},
            "states":[
                ["minecraft:air",true,false,"","minecraft:air"],
                ["minecraft:stone",false,false,"","minecraft:stone"],
                ["minecraft:water",false,true,"",{"id":"minecraft:water","properties":{"level":"0"}}],
                ["minecraft:oak_log",false,false,"",{"id":"minecraft:oak_log","properties":{"axis":"x"}}],
                ["minecraft:chest",false,false,"","minecraft:chest"],
                ["minecraft:oak_sign",false,false,"","minecraft:oak_sign"],
                ["minecraft:red_banner",false,false,"","minecraft:red_banner"],
                ["minecraft:spawner",false,false,"","minecraft:spawner"],
                ["minecraft:decorated_pot",false,false,"","minecraft:decorated_pot"]
            ]
        }"#;
        let registry = BlockRegistry::from_facts_json(&json[..]).unwrap();
        let facts = BlockFacts {
            states: vec![
                state_facts("minecraft:air", Fluid::None, 0, false),
                state_facts("minecraft:stone", Fluid::None, 0, false),
                state_facts("minecraft:water", Fluid::Water, 8, false),
                state_facts("minecraft:oak_log", Fluid::None, 0, false),
                state_facts("minecraft:chest", Fluid::None, 0, true),
                state_facts("minecraft:oak_sign", Fluid::None, 0, true),
                state_facts("minecraft:red_banner", Fluid::None, 0, true),
                state_facts("minecraft:spawner", Fluid::None, 0, true),
                state_facts("minecraft:decorated_pot", Fluid::None, 0, true),
            ],
            air: BlockStateId(0),
            woods: HashMap::new(),
        };
        let mut world = World::new(BlockStateId(0), 0);
        let mut chunk = Chunk::empty(0, 0);
        // Section 8 (y 64..79): packed light sky<<4|block with known cells, and section 8's
        // biome cell (qx=1, qy=32, qz=1; y=64, x=5, z=5) set to the desert biome id (1).
        let mut light = [0xE0u8; 4096];
        light[(0 << 8) | (5 << 4) | 5] = 0xE4; // (5, 64, 5) sky 14, block 4
        light[(1 << 8) | (5 << 4) | 5] = 0xF0; // (5, 65, 5) sky 15, block 0
        light[(0 << 8) | (6 << 4) | 5] = 0xD3; // (5, 64, 6) sky 13, block 3
        Arc::make_mut(&mut chunk.sections[8]).light = Light::packed(Box::new(light));
        chunk.set_biome_cell(1, 32, 1, 1);
        world.chunks.insert((0, 0), Arc::new(chunk));
        world.set(5, 64, 5, BlockStateId(1)).unwrap();
        world.set(6, 63, 5, BlockStateId(2)).unwrap();
        world.set(5, 64, 6, BlockStateId(3)).unwrap();
        world.set(7, 64, 5, BlockStateId(4)).unwrap();
        world.set(7, 64, 6, BlockStateId(5)).unwrap();
        world.set(7, 65, 5, BlockStateId(6)).unwrap();
        world.set(7, 65, 6, BlockStateId(7)).unwrap();
        (world, registry, facts)
    }

    #[test]
    fn world_snapshot_has_blocks_properties_fluids_heightmaps_and_entities() {
        let (world, registry, facts) = test_world();
        let biomes = Biomes::from_names(["minecraft:plains", "minecraft:desert"]);
        let entity_types = vec![
            WorldEntityType {
                id: "minecraft:player".into(),
                width: 0.6,
                height: 1.8,
                eye_height: 1.62,
                category: 7,
                flags: 0,
            },
            WorldEntityType {
                id: "minecraft:pig".into(),
                width: 0.9,
                height: 0.9,
                eye_height: 0.765,
                category: 1,
                flags: 0,
            },
        ];
        let sword = ItemStack {
            item: Arc::from("minecraft:diamond_sword"),
            count: 1,
            damage: 5,
            extra: None,
        };
        let helmet = ItemStack {
            item: Arc::from("minecraft:diamond_helmet"),
            count: 1,
            damage: 0,
            extra: None,
        };
        let entities = vec![
            WorldEntity {
                id: 1,
                kind: "minecraft:player".into(),
                position: [5.5, 64.0, 5.25],
                bounds: [5.2, 64.0, 4.95, 5.8, 65.8, 5.55],
                width: 0.6,
                height: 1.8,
                eye_height: 1.62,
                yaw: 45.0,
                pitch: 10.0,
                body_yaw: 40.0,
                head_yaw: 45.0,
                health: 20.0,
                max_health: 20.0,
                uuid: Some(0x0000_0000_0000_0000_0000_0000_0000_0001),
                flags: wire::world::ENT_PLAYER
                    | wire::world::ENT_LIVING
                    | wire::world::ENT_SELF
                    | wire::world::ENT_ALIVE
                    | wire::world::ENT_HAS_UUID,
                name: "Tester".into(),
                name_json: String::new(),
                velocity: [0.25, 0.0, -0.5],
                pose: 1,
                absorption: 4.0,
                vehicle: -1,
                passengers: vec![2],
                effects: vec![WorldEffect {
                    id: "minecraft:speed".into(),
                    amplifier: 1,
                    duration: 100,
                    flags: wire::world::EFFECT_AMBIENT
                        | wire::world::EFFECT_VISIBLE
                        | wire::world::EFFECT_SHOW_ICON,
                }],
                equipment: WorldEquipment {
                    mainhand: Some(wire_item_stack(&sword, None)),
                    head: Some(wire_item_stack(&helmet, None)),
                    ..Default::default()
                },
                ..WorldEntity::default()
            },
            WorldEntity {
                id: 2,
                kind: "minecraft:pig".into(),
                position: [6.0, 64.0, 6.0],
                bounds: [5.55, 64.0, 5.55, 6.45, 64.9, 6.45],
                width: 0.9,
                height: 0.9,
                eye_height: 0.765,
                yaw: 90.0,
                pitch: 0.0,
                body_yaw: 90.0,
                head_yaw: 60.0,
                health: 10.0,
                max_health: 10.0,
                uuid: None,
                flags: wire::world::ENT_LIVING
                    | wire::world::ENT_ALIVE
                    | wire::world::ENT_ON_GROUND,
                name: "".into(),
                name_json: String::new(),
                velocity: [0.0; 3],
                pose: 0,
                absorption: 0.0,
                vehicle: 1,
                passengers: Vec::new(),
                effects: Vec::new(),
                equipment: WorldEquipment::default(),
                ..WorldEntity::default()
            },
        ];
        let snap = build_world_snapshot(
            &world,
            &registry,
            &facts,
            None,
            None,
            &biomes,
            (0, 0),
            7,
            0.0,
            entity_types,
            entities,
        )
        .unwrap();
        assert_eq!((snap.sequence, snap.origin_x, snap.origin_z), (7, -32, -32));
        assert_eq!((snap.size_x, snap.size_z), (80, 80));
        assert_eq!((snap.min_y, snap.height), (-64, 384));
        assert_eq!(
            snap.chunk_mask,
            1 << 12,
            "only the centre chunk (cx=2, cz=2) is loaded"
        );
        assert_eq!(snap.sections.len(), 25 * 24);
        assert_eq!(snap.surface_heights.len(), 80 * 80);

        let find = |id: &str, prop: Option<(&str, &str)>| {
            snap.palette
                .iter()
                .position(|b| {
                    b.id == id
                        && prop.is_none_or(|(k, v)| {
                            b.properties.iter().any(|(pk, pv)| pk == k && pv == v)
                        })
                })
                .unwrap_or_else(|| panic!("palette has {id} {prop:?}"))
        };
        let stone = find("minecraft:stone", None);
        let water = find("minecraft:water", Some(("level", "0")));
        let log = find("minecraft:oak_log", Some(("axis", "x")));
        let air = find("minecraft:air", None);
        assert_eq!(snap.palette[stone].flags & wire::world::F_AIR, 0);
        assert_eq!(
            snap.palette[air].flags & wire::world::F_AIR,
            wire::world::F_AIR
        );
        assert_eq!(snap.palette[air].outline.len(), 0);
        assert_eq!(snap.palette[stone].outline.len(), 1);
        let fluid = snap.palette[water].fluid.as_ref().unwrap();
        assert_eq!(
            (fluid.id.as_str(), fluid.amount, fluid.source, fluid.falling),
            ("minecraft:water", 8, true, false)
        );
        assert!(snap.palette[stone].fluid.is_none());

        let section = |x: i32, y: i32, z: i32| -> u16 {
            let cx = ((x - snap.origin_x) >> 4) as usize;
            let cz = ((z - snap.origin_z) >> 4) as usize;
            let sy = ((y - snap.min_y) >> 4) as usize;
            let lx = (x - snap.origin_x) & 15;
            let ly = (y - snap.min_y) & 15;
            let lz = (z - snap.origin_z) & 15;
            match &snap.sections[(cz * 5 + cx) * 24 + sy] {
                WorldSection::Uniform(i) => *i,
                WorldSection::Cells(cells) => cells[((ly << 8) | (lz << 4) | lx) as usize],
            }
        };
        assert_eq!(section(5, 64, 5) as usize, stone);
        assert_eq!(section(6, 63, 5) as usize, water);
        assert_eq!(section(5, 64, 6) as usize, log);
        assert_eq!(section(5, 65, 5) as usize, air);

        let section_index = |x: i32, y: i32, z: i32| -> usize {
            let cx = ((x - snap.origin_x) >> 4) as usize;
            let cz = ((z - snap.origin_z) >> 4) as usize;
            let sy = ((y - snap.min_y) >> 4) as usize;
            (cz * 5 + cx) * 24 + sy
        };
        let light_at = |x: i32, y: i32, z: i32| -> u8 {
            let idx = section_index(x, y, z);
            let lx = ((x - snap.origin_x) & 15) as usize;
            let ly = ((y - snap.min_y) & 15) as usize;
            let lz = ((z - snap.origin_z) & 15) as usize;
            match &snap.light_sections[idx] {
                WorldLightSection::Uniform(v) => *v,
                WorldLightSection::Cells(cells) => cells[(ly << 8) | (lz << 4) | lx],
            }
        };
        assert_eq!(light_at(5, 64, 5), 0xE4);
        assert_eq!(light_at(5, 65, 5), 0xF0);
        assert_eq!(light_at(5, 64, 6), 0xD3);
        assert_eq!(
            light_at(5, 63, 5),
            0xF0,
            "the default uniform sky-lit section above water"
        );
        // The unloaded corner chunk sections are uniform zero light and the empty biome.
        assert_eq!(
            snap.light_sections[section_index(-32, 64, -32)],
            WorldLightSection::Uniform(0)
        );
        assert_eq!(snap.light_sections.len(), snap.sections.len());
        assert_eq!(snap.biome_sections.len(), snap.sections.len());
        assert_eq!(snap.biome_palette[0], "");
        let desert = snap
            .biome_palette
            .iter()
            .position(|id| id == "minecraft:desert")
            .unwrap() as u16;
        let plains = snap
            .biome_palette
            .iter()
            .position(|id| id == "minecraft:plains")
            .unwrap() as u16;
        assert_ne!(desert, 0);
        assert_ne!(plains, 0);
        let biome_at = |x: i32, y: i32, z: i32| -> u16 {
            let idx = section_index(x, y, z);
            let dx = (x - snap.origin_x) & 15;
            let dz = (z - snap.origin_z) & 15;
            let qy = ((y - snap.min_y) & 15) >> 2;
            match &snap.biome_sections[idx] {
                WorldBiomeSection::Uniform(i) => *i,
                WorldBiomeSection::Cells(cells) => {
                    cells[((qy << 4) | ((dz >> 2) << 2) | (dx >> 2)) as usize]
                }
            }
        };
        assert_eq!(biome_at(5, 64, 5), desert);
        assert_eq!(biome_at(5, 65, 5), desert, "same 4×4×4 quart cell");
        assert_eq!(biome_at(0, 64, 0), plains);
        assert_eq!(
            snap.biome_sections[section_index(-32, 64, -32)],
            WorldBiomeSection::Uniform(0),
            "unloaded chunks hold the empty biome placeholder"
        );

        let column =
            |x: i32, z: i32| ((z - snap.origin_z) * snap.size_x + (x - snap.origin_x)) as usize;
        assert_eq!(snap.surface_heights[column(5, 5)], 65);
        assert_eq!(snap.motion_heights[column(5, 5)], 65);
        assert_eq!(snap.surface_heights[column(6, 5)], 64);
        assert_eq!(snap.motion_heights[column(6, 5)], 64);
        assert_eq!(snap.surface_heights[column(0, 0)], -64);
        assert_eq!(snap.entity_types.len(), 2);
        assert_eq!(snap.entities.len(), 2);
        assert_eq!(
            (
                snap.entities[0].kind.as_str(),
                snap.entities[0].name.as_str(),
                snap.entities[0].yaw,
                snap.entities[0].body_yaw,
            ),
            ("minecraft:player", "Tester", 45.0, 40.0)
        );
        assert_eq!(snap.entities[1].kind, "minecraft:pig");
        assert_eq!(
            snap.entities[1].bounds,
            [5.55, 64.0, 5.55, 6.45, 64.9, 6.45]
        );

        let mut buf = vec![0u8; wire::world::BUFFER_LEN];
        assert!(wire::write_world(&mut buf, &snap));
        let decoded = wire::decode_world(&buf).unwrap();
        assert_eq!(decoded, snap);
        let player = decoded.entities.iter().find(|e| e.id == 1).unwrap();
        assert_eq!(player.velocity, [0.25, 0.0, -0.5]);
        assert_eq!(player.pose, 1);
        assert_eq!(player.absorption, 4.0);
        assert_eq!(player.passengers, vec![2]);
        assert_eq!(
            player.effects,
            vec![WorldEffect {
                id: "minecraft:speed".into(),
                amplifier: 1,
                duration: 100,
                flags: wire::world::EFFECT_AMBIENT
                    | wire::world::EFFECT_VISIBLE
                    | wire::world::EFFECT_SHOW_ICON,
            }]
        );
        let mainhand = player.equipment.mainhand.as_ref().unwrap();
        assert_eq!(mainhand.item, "minecraft:diamond_sword");
        assert_eq!(mainhand.count, 1);
        assert_eq!(mainhand.damage, 5);
        assert_eq!(mainhand.max_damage, 0, "no Items table in this test");
        assert!(mainhand.components != 0);
        let nbt = mainhand.nbt.as_deref().expect("sword NBT");
        let (tag, used) =
            horizon_world::nbt::read_network(nbt, horizon_world::nbt::Limits::default()).unwrap();
        assert_eq!(used, nbt.len());
        match tag.get("id") {
            Some(horizon_world::nbt::Tag::String(id)) => {
                assert_eq!(id.to_string_lossy(), "minecraft:diamond_sword")
            }
            other => panic!("unexpected id tag {other:?}"),
        }
        let head = player.equipment.head.as_ref().unwrap();
        assert_eq!(head.item, "minecraft:diamond_helmet");
        assert_eq!(head.damage, 0);
        assert!(player.equipment.offhand.is_none());
        let pig = decoded.entities.iter().find(|e| e.id == 2).unwrap();
        assert_eq!(pig.vehicle, 1);
        assert!(pig.passengers.is_empty());
    }

    #[test]
    fn world_snapshot_carries_block_entities_and_signature_tracks_edits() {
        use horizon_client::banner::BannerLayer;
        use horizon_client::chunk::block_entity::{
            ModBlockEntity, ModBlockEntityFields, Next, SpawnData, Spawner,
        };
        use horizon_client::containers::Banner;
        use horizon_client::signs::{SignData, SignText};
        use horizon_world::nbt::{Compound, Tag};

        let (mut world, registry, facts) = test_world();
        let mut chest_items = vec![None; 27];
        chest_items[0] = Some(ItemStack {
            item: Arc::from("minecraft:cobblestone"),
            count: 12,
            damage: 0,
            extra: None,
        });
        chest_items[18] = Some(ItemStack {
            item: Arc::from("minecraft:diamond_sword"),
            count: 1,
            damage: 7,
            extra: None,
        });
        world
            .block_entities
            .insert((7, 64, 5), BlockEntity::Chest(chest_items));
        world.block_entities.insert(
            (7, 64, 6),
            BlockEntity::Sign(SignData {
                hanging: false,
                waxed: true,
                front: SignText {
                    lines: [
                        "Front 1".into(),
                        "Front 2".into(),
                        String::new(),
                        String::new(),
                    ],
                    color: 14,
                    glowing: true,
                    click: Default::default(),
                    ..Default::default()
                },
                back: SignText {
                    lines: ["Back".into(), String::new(), String::new(), String::new()],
                    color: 1,
                    glowing: false,
                    click: Default::default(),
                    ..Default::default()
                },
            }),
        );
        world.block_entities.insert(
            (7, 65, 5),
            BlockEntity::Banner(Banner {
                layers: vec![BannerLayer::new("minecraft:stripe_top", "white")],
                name: Some("Flag".into()),
                components: Default::default(),
            }),
        );
        world.block_entities.insert(
            (7, 65, 6),
            BlockEntity::Spawner(Box::new(Spawner {
                next: Some(Next::Own(SpawnData {
                    entity: Compound::from([("id".into(), Tag::String("minecraft:zombie".into()))]),
                    ..Default::default()
                })),
                ..Default::default()
            })),
        );
        let mod_nbt = Compound::from([
            ("energy".into(), Tag::Int(42)),
            ("name".into(), Tag::String("machine".into())),
        ]);
        world.block_entities.insert(
            (7, 65, 7),
            BlockEntity::Mod(Box::new(ModBlockEntity::new(ModBlockEntityFields {
                id: "mymod:machine".into(),
                nbt: mod_nbt.clone(),
                items: Vec::new(),
                data: Vec::new(),
            }))),
        );
        let biomes = Biomes::from_names(["minecraft:plains"]);
        let snap = build_world_snapshot(
            &world,
            &registry,
            &facts,
            None,
            None,
            &biomes,
            (0, 0),
            9,
            0.0,
            vec![],
            vec![],
        )
        .unwrap();
        assert_eq!(
            snap.block_entity_types,
            vec![
                "minecraft:chest",
                "minecraft:sign",
                "minecraft:banner",
                "minecraft:mob_spawner",
                "mymod:machine"
            ]
        );
        assert_eq!(snap.block_entities.len(), 5);
        assert_eq!(snap.block_entities[0].pos, [7, 64, 5]);
        assert_eq!(snap.block_entities[0].kind, "minecraft:chest");
        let WorldBlockEntityData::Container(container) = &snap.block_entities[0].data else {
            panic!("chest payload is a container");
        };
        assert_eq!(container.size, 27);
        assert_eq!(container.items.len(), 2);
        assert_eq!(container.items[0].slot, 0);
        assert_eq!(container.items[0].stack.item, "minecraft:cobblestone");
        assert_eq!(container.items[0].stack.count, 12);
        assert_eq!(container.items[0].stack.components, 0);
        assert_eq!(container.items[0].stack.damage, 0);
        assert_eq!(container.items[0].stack.max_damage, 0);
        assert!(container.items[0].stack.nbt.is_some());
        assert_eq!(container.items[1].slot, 18);
        assert_eq!(container.items[1].stack.item, "minecraft:diamond_sword");
        assert_ne!(container.items[1].stack.components, 0);
        assert_eq!(container.items[1].stack.damage, 7);
        assert_eq!(
            container.items[1].stack.max_damage, 0,
            "no Items table in this test"
        );
        let sword_nbt = container.items[1].stack.nbt.as_deref().unwrap();
        let (sword_tag, used) =
            horizon_world::nbt::read_network(sword_nbt, horizon_world::nbt::Limits::default())
                .unwrap();
        assert_eq!(used, sword_nbt.len());
        match sword_tag.get("id") {
            Some(Tag::String(id)) => assert_eq!(id.to_string_lossy(), "minecraft:diamond_sword"),
            other => panic!("unexpected id tag {other:?}"),
        }

        assert_eq!(snap.block_entities[1].pos, [7, 64, 6]);
        let WorldBlockEntityData::Sign(sign) = &snap.block_entities[1].data else {
            panic!("sign payload is a sign");
        };
        assert!(sign.waxed);
        assert_eq!(sign.front.lines, ["Front 1", "Front 2", "", ""]);
        assert_eq!((sign.front.color, sign.front.glowing), (14, true));
        assert_eq!(sign.back.lines, ["Back", "", "", ""]);
        assert_eq!((sign.back.color, sign.back.glowing), (1, false));

        let WorldBlockEntityData::Banner(banner) = &snap.block_entities[2].data else {
            panic!("banner payload is a banner");
        };
        assert_eq!(banner.base_color, 14, "red_banner is dye id 14");
        assert_eq!(banner.layers.len(), 1);
        assert_eq!(banner.layers[0].pattern, "minecraft:stripe_top");
        assert_eq!(banner.layers[0].color, 0, "white is dye id 0");
        assert_eq!(banner.name.as_deref(), Some("Flag"));

        let WorldBlockEntityData::Spawner(spawner) = &snap.block_entities[3].data else {
            panic!("spawner payload is a spawner");
        };
        assert_eq!(spawner.entity, "minecraft:zombie");

        assert_eq!(snap.block_entities[4].pos, [7, 65, 7]);
        assert_eq!(snap.block_entities[4].kind, "mymod:machine");
        let expected_mod_nbt = horizon_world::nbt::write_network(
            &Tag::Compound(mod_nbt.clone()),
            horizon_world::nbt::Limits::default(),
        )
        .unwrap();
        assert_eq!(
            snap.block_entities[4].data,
            WorldBlockEntityData::RawNbt(expected_mod_nbt)
        );
        assert_eq!(
            snap.block_entities[4].data.kind(),
            wire::world::BE_KIND_RAW_NBT
        );

        let bytes = wire::encode_world(&snap).expect("encodes");
        assert_eq!(wire::decode_world(&bytes).unwrap(), snap);
        let mut buf = vec![0u8; wire::world::BUFFER_LEN];
        assert!(wire::write_world(&mut buf, &snap));
        assert_eq!(wire::decode_world(&buf).unwrap(), snap);

        // Container and sign edits (no block change, world.revision unchanged) move the
        // block-entity signature so the sync loop resyncs them.
        let region = (-32, -32, 80, 80);
        let sig = |w: &World| {
            world_block_entity_signature(
                w, &registry, None, None, 0, region.0, region.1, region.2, region.3,
            )
        };
        let before = sig(&world);
        assert_eq!(before, sig(&world));
        if let Some(BlockEntity::Chest(items)) = world.block_entities.get_mut(&(7, 64, 5)) {
            items[1] = Some(ItemStack {
                item: Arc::from("minecraft:dirt"),
                count: 2,
                damage: 0,
                extra: None,
            });
        }
        let after_chest = sig(&world);
        assert_ne!(before, after_chest);
        if let Some(BlockEntity::Sign(sign)) = world.block_entities.get_mut(&(7, 64, 6)) {
            sign.front.lines[0] = "Edited".into();
        }
        let after_sign = sig(&world);
        assert_ne!(after_chest, after_sign);
    }

    #[test]
    fn raw_block_entity_nbt_is_wrapped_with_the_model_payload() {
        use horizon_client::chunk::block_entity::{ModBlockEntity, ModBlockEntityFields};
        use horizon_world::nbt::{Compound, Tag};

        let (mut world, registry, facts) = test_world();
        world
            .block_entities
            .insert((7, 64, 5), BlockEntity::Chest(vec![None; 27]));
        let raw = horizon_world::nbt::write_network(
            &Tag::Compound(Compound::from([("Note".into(), Tag::String("raw".into()))])),
            horizon_world::nbt::Limits::default(),
        )
        .unwrap();
        let raw_map: HashMap<[i32; 3], Vec<u8>> = HashMap::from([([7, 64, 5], raw.clone())]);
        let biomes = Biomes::from_names(["minecraft:plains"]);
        let snap = build_world_snapshot(
            &world,
            &registry,
            &facts,
            None,
            Some(&raw_map),
            &biomes,
            (0, 0),
            3,
            0.0,
            vec![],
            vec![],
        )
        .unwrap();
        assert_eq!(snap.block_entities.len(), 1);
        let WorldBlockEntityData::RawNbtWithPayload { raw: got, inner } =
            &snap.block_entities[0].data
        else {
            panic!("chest payload should wrap its container");
        };
        assert_eq!(got, &raw);
        let WorldBlockEntityData::Container(container) = inner.as_ref() else {
            panic!("inner payload is the chest's container");
        };
        assert_eq!(container.size, 27);
        assert!(container.items.is_empty());
        assert_eq!(
            snap.block_entities[0].data.kind(),
            wire::world::BE_KIND_RAW_NBT_WITH_PAYLOAD
        );
        assert_eq!(
            wire::expected_payload_kind("minecraft:chest"),
            Some(wire::world::BE_KIND_CONTAINER)
        );
        let bytes = wire::encode_world(&snap).expect("wrapped payload encodes");
        assert_eq!(wire::decode_world(&bytes).unwrap(), snap);

        // A known block type whose modelled payload is not its expected kind is not wrapped.
        let incompatible = wire_block_entity_data(
            &BlockEntity::Chest(vec![None; 27]),
            "minecraft:sign",
            None,
            Some(&raw),
        );
        assert!(matches!(incompatible, WorldBlockEntityData::Container(_)));
        // Oversized raw NBT is left off.
        let oversized = vec![0u8; wire::world::MAX_ITEM_NBT + 1];
        let plain = wire_block_entity_data(
            &BlockEntity::Chest(vec![None; 27]),
            "minecraft:chest",
            None,
            Some(&oversized),
        );
        assert!(matches!(plain, WorldBlockEntityData::Container(_)));
        // A mod block entity's raw-NBT payload stays as it is.
        let mod_entity = BlockEntity::Mod(Box::new(ModBlockEntity::new(ModBlockEntityFields {
            id: "mymod:machine".into(),
            nbt: Compound::from([("energy".into(), Tag::Int(1))]),
            items: Vec::new(),
            data: Vec::new(),
        })));
        let mod_data = wire_block_entity_data(&mod_entity, "mymod:machine", None, Some(&raw));
        assert!(matches!(mod_data, WorldBlockEntityData::RawNbt(_)));
        // A wrapper whose inner kind disagrees with the known block type is rejected.
        let mut bad = snap;
        bad.block_entities[0].data = WorldBlockEntityData::RawNbtWithPayload {
            raw,
            inner: Box::new(WorldBlockEntityData::Empty),
        };
        assert!(wire::encode_world(&bad).is_none());
    }

    #[test]
    fn nbt_only_decorated_pot_entries_join_the_block_entities_and_signature() {
        use horizon_world::nbt::{Compound, Tag};
        let (mut world, registry, facts) = test_world();
        world.set(8, 64, 5, BlockStateId(8)).unwrap();
        let raw = horizon_world::nbt::write_network(
            &Tag::Compound(Compound::from([
                ("sherds".into(), Tag::String("back".into())),
                ("item".into(), Tag::String("sword".into())),
            ])),
            horizon_world::nbt::Limits::default(),
        )
        .unwrap();
        let raw_map: HashMap<[i32; 3], Vec<u8>> = HashMap::from([([8, 64, 5], raw.clone())]);
        let biomes = Biomes::from_names(["minecraft:plains"]);
        let snap = build_world_snapshot(
            &world,
            &registry,
            &facts,
            None,
            Some(&raw_map),
            &biomes,
            (0, 0),
            4,
            0.0,
            vec![],
            vec![],
        )
        .unwrap();
        assert_eq!(snap.block_entity_types, vec!["minecraft:decorated_pot"]);
        assert_eq!(snap.block_entities.len(), 1);
        assert_eq!(snap.block_entities[0].pos, [8, 64, 5]);
        assert_eq!(snap.block_entities[0].kind, "minecraft:decorated_pot");
        assert_eq!(
            snap.block_entities[0].data,
            WorldBlockEntityData::RawNbt(raw.clone())
        );
        let bytes = wire::encode_world(&snap).expect("encodes");
        assert_eq!(wire::decode_world(&bytes).unwrap(), snap);

        // The signature sees the NBT-only entry, moves when its bytes change, and hashes the
        // remote's raw-NBT version too.
        let region = (-32, -32, 80, 80);
        let sig = |map: &HashMap<[i32; 3], Vec<u8>>, version: u64| {
            world_block_entity_signature(
                &world, &registry, None, Some(map), version, region.0, region.1, region.2, region.3,
            )
        };
        let before = sig(&raw_map, 0);
        let changed_raw = horizon_world::nbt::write_network(
            &Tag::Compound(Compound::from([(
                "sherds".into(),
                Tag::String("front".into()),
            )])),
            horizon_world::nbt::Limits::default(),
        )
        .unwrap();
        let changed: HashMap<[i32; 3], Vec<u8>> = HashMap::from([([8, 64, 5], changed_raw)]);
        assert_ne!(before, sig(&changed, 0));
        assert_ne!(before, sig(&raw_map, 1));

        // A modelled position is not replaced by a raw-NBT-only entry: its chest payload is wrapped
        // with the raw bytes instead.
        world
            .block_entities
            .insert((7, 64, 5), BlockEntity::Chest(vec![None; 27]));
        let with_chest_raw: HashMap<[i32; 3], Vec<u8>> =
            HashMap::from([([7, 64, 5], raw.clone())]);
        let (types, entities) = collect_world_block_entities(
            &world,
            &registry,
            None,
            Some(&with_chest_raw),
            -32,
            -32,
            80,
            80,
        );
        assert!(types.contains(&"minecraft:chest".to_owned()));
        let chest = entities.iter().find(|e| e.pos == [7, 64, 5]).unwrap();
        assert!(matches!(
            chest.data,
            WorldBlockEntityData::RawNbtWithPayload { .. }
        ));
    }

    #[test]
    fn stack_nbt_tail_entries_follow_registered_non_empty_stacks() {
        use horizon_world::nbt::Tag;
        let items: HashMap<Arc<str>, i32> =
            HashMap::from([(Arc::from("minecraft:diamond_sword"), 3)]);
        let mut sword = ItemStack {
            item: Arc::from("minecraft:diamond_sword"),
            count: 1,
            damage: 0,
            extra: None,
        };
        sword.data_mut().custom_name = Some(Tag::String("Blade".into()));
        let nbt = stack_nbt_for(&items, &Some(sword.clone())).expect("blade has network NBT");
        assert!(nbt.len() <= wire::snap::MAX_STACK_NBT);
        let (tag, used) =
            horizon_world::nbt::read_network(&nbt, horizon_world::nbt::Limits::default()).unwrap();
        assert_eq!(used, nbt.len());
        assert!(matches!(
            tag.get("id"),
            Some(Tag::String(id)) if id.to_string_lossy() == "minecraft:diamond_sword"
        ));
        assert!(
            tag.get("components")
                .and_then(|components| components.get("minecraft:custom_name"))
                .is_some()
        );
        assert!(stack_nbt_for(&items, &None).is_none());
        let zero = ItemStack {
            count: 0,
            ..sword.clone()
        };
        assert!(stack_nbt_for(&items, &Some(zero)).is_none());
        let unregistered = ItemStack {
            item: Arc::from("minecraft:stone"),
            count: 1,
            damage: 0,
            extra: None,
        };
        assert!(stack_nbt_for(&items, &Some(unregistered)).is_none());

        // The sparse entries wire into a snapshot with index 0 carried and index 11 for slot 10.
        let mut snapshot = wire::Snapshot {
            slots: vec![Stack::EMPTY; 41],
            carried: Stack {
                item: 3,
                count: 1,
                ..Stack::EMPTY
            },
            ..Default::default()
        };
        snapshot.slots[10] = Stack {
            item: 3,
            count: 1,
            ..Stack::EMPTY
        };
        snapshot.stack_nbt = vec![(0, nbt.clone()), (11, nbt.clone())];
        let mut buf = vec![0u8; 2 << 20];
        assert!(wire::write_snapshot(&mut buf, &snapshot));
        assert_eq!(
            i32::from_le_bytes(buf[0..4].try_into().unwrap()),
            wire::snap::FORMAT_VERSION
        );
        assert_ne!(
            i32::from_le_bytes(buf[4..8].try_into().unwrap()) & (wire::snap::F_STACK_NBT as i32),
            0
        );
    }

    #[test]
    fn pose_effect_ids_and_passenger_links() {
        use horizon_client::pose::Pose;
        assert_eq!(pose_code(Pose::Standing), 0);
        assert_eq!(pose_code(Pose::Crouching), 1);
        assert_eq!(pose_code(Pose::Swimming), 2);
        assert_eq!(pose_code(Pose::FallFlying), 3);
        assert_eq!(pose_code(Pose::Sleeping), 4);
        assert_eq!(pose_code(Pose::SpinAttack), 5);
        for (id, code) in [
            (0u8, 0u8),
            (1, 3), // fall flying
            (2, 4), // sleeping
            (3, 2), // swimming
            (4, 5), // spin attack
            (5, 1), // crouching
            (6, 0), // long jumping: not in the player pose table
            (17, 0),
        ] {
            assert_eq!(network_pose_code(id), code, "network pose {id}");
        }
        assert_eq!(effect_registry_id("speed"), "minecraft:speed");
        assert_eq!(effect_registry_id("mymod:glow"), "mymod:glow");
        assert_eq!(effect_flags(true, true), 7);
        assert_eq!(effect_flags(false, false), 0);

        let player = base_entity(
            1,
            "minecraft:player",
            [0.0; 3],
            [0.0; 6],
            0.6,
            1.8,
            1.62,
            None,
        );
        let mut pig = base_entity(
            2,
            "minecraft:pig",
            [0.0; 3],
            [0.0; 6],
            0.9,
            0.9,
            0.765,
            None,
        );
        pig.vehicle = 1;
        let mob = base_entity(
            3,
            "minecraft:zombie",
            [0.0; 3],
            [0.0; 6],
            0.6,
            1.95,
            1.74,
            None,
        );
        let mut entities = vec![player, pig, mob];
        link_entity_vehicles(&mut entities, &[(3, 1), (3, 1)]);
        assert_eq!(entities[0].passengers, vec![2]);
        assert_eq!(entities[0].vehicle, 3);
        assert_eq!(entities[1].vehicle, 1);
        assert!(entities[1].passengers.is_empty());
        assert_eq!(entities[2].passengers, vec![1]);
        assert_eq!(entities[2].vehicle, -1);

        // A rider that already has a vehicle keeps it.
        let mut rider = base_entity(
            4,
            "minecraft:pig",
            [0.0; 3],
            [0.0; 6],
            0.9,
            0.9,
            0.765,
            None,
        );
        rider.vehicle = 1;
        let mut entities = vec![
            base_entity(
                1,
                "minecraft:player",
                [0.0; 3],
                [0.0; 6],
                0.6,
                1.8,
                1.62,
                None,
            ),
            rider,
            base_entity(
                3,
                "minecraft:zombie",
                [0.0; 3],
                [0.0; 6],
                0.6,
                1.95,
                1.74,
                None,
            ),
        ];
        link_entity_vehicles(&mut entities, &[(3, 4)]);
        assert_eq!(entities[1].vehicle, 1);
        assert_eq!(entities[0].passengers, vec![4]);
        assert!(entities[2].passengers.is_empty());
    }

    #[test]
    fn merchant_offers_map_to_wire_offers() {
        use horizon_client::merchant::{ItemCost, MerchantOffer};
        let stack = |item: &str, count: u32| ItemStack {
            item: Arc::from(item),
            count,
            damage: 0,
            extra: None,
        };
        let offers = vec![
            MerchantOffer {
                base_cost_a: ItemCost {
                    stack: stack("minecraft:emerald", 3),
                },
                cost_b: Some(ItemCost {
                    stack: stack("minecraft:book", 1),
                }),
                result: stack("minecraft:enchanted_book", 1),
                uses: 2,
                max_uses: 12,
                reward_exp: true,
                special_price_diff: -1,
                demand: 4,
                price_multiplier: 0.05,
                xp: 5,
            },
            MerchantOffer {
                base_cost_a: ItemCost {
                    stack: stack("minecraft:emerald", 1),
                },
                cost_b: None,
                result: stack("minecraft:bread", 6),
                uses: 0,
                max_uses: 16,
                reward_exp: false,
                special_price_diff: 0,
                demand: 0,
                price_multiplier: f32::NAN,
                xp: 1,
            },
        ];
        let (wire_offers, hash) = wire_merchant_offers(&offers);
        assert_eq!(wire_offers.len(), 2);
        assert_eq!(wire_offers[0].cost_a_item, "minecraft:emerald");
        assert_eq!(wire_offers[0].cost_a_count, 3);
        assert_eq!(
            wire_offers[0].cost_b_item.as_deref(),
            Some("minecraft:book")
        );
        assert_eq!(wire_offers[0].cost_b_count, 1);
        assert_eq!(wire_offers[0].result_item, "minecraft:enchanted_book");
        assert_eq!(wire_offers[0].result_count, 1);
        assert_eq!((wire_offers[0].uses, wire_offers[0].max_uses), (2, 12));
        assert!(wire_offers[0].reward_exp);
        assert_eq!(
            (
                wire_offers[0].special_price_diff,
                wire_offers[0].demand,
                wire_offers[0].xp
            ),
            (-1, 4, 5)
        );
        assert_eq!(wire_offers[0].price_multiplier, 0.05);
        assert_eq!(wire_offers[1].cost_b_item, None);
        assert_eq!(wire_offers[1].cost_b_count, 0);
        assert_eq!(wire_offers[1].result_count, 6);
        assert_eq!(
            wire_offers[1].price_multiplier, 0.05,
            "non-finite multiplier falls back"
        );
        let encoded = wire::encode_merchant_offers(&wire_offers);
        assert_eq!(wire::decode_merchant_offers(&encoded).unwrap(), wire_offers);
        let (again, same_hash) = wire_merchant_offers(&offers);
        assert_eq!(again, wire_offers);
        assert_eq!(same_hash, hash);
    }

    #[test]
    fn pending_custom_payloads_drain_in_order_and_are_bounded() {
        let mut pending = PendingPayloads::new();
        assert!(pending.push("servux:main", &[1, 2, 3]));
        assert!(pending.push("carpet:hello", &[]));
        // "servux:main" (11) + 3 data bytes, "carpet:hello" (12) + no data.
        assert_eq!(pending.bytes, 11 + 3 + 12);
        assert_eq!(
            pending.drain(),
            vec![
                ("servux:main".to_owned(), vec![1u8, 2, 3]),
                ("carpet:hello".to_owned(), Vec::new()),
            ]
        );
        assert!(pending.is_empty());
        assert_eq!(pending.bytes, 0);
        assert!(pending.drain().is_empty());

        // The entry cap drops further payloads and leaves the queue untouched.
        for _ in 0..PENDING_PAYLOAD_MAX_ENTRIES {
            assert!(pending.push("c:x", &[]));
        }
        assert!(!pending.push("c:x", &[]));
        assert_eq!(pending.entries.len(), PENDING_PAYLOAD_MAX_ENTRIES);
        pending.clear();
        assert!(pending.is_empty());
        assert_eq!(pending.bytes, 0);

        // The byte cap counts channel and data; a payload that does not fit is dropped whole.
        let full = vec![0u8; PENDING_PAYLOAD_MAX_BYTES - "c:y".len()];
        assert!(pending.push("c:y", &full));
        assert!(!pending.push("c:y", &[]));
        assert_eq!(pending.bytes, PENDING_PAYLOAD_MAX_BYTES);
        assert_eq!(pending.entries.len(), 1);
    }

    #[test]
    fn pending_config_payloads_keep_order_and_are_bounded() {
        clear_config();
        CONFIG.with(|c| {
            let mut c = c.borrow_mut();
            c.active = true;
            assert!(c.pending.push("fabric:start", &[1, 2]));
            assert!(c.pending.push("minecraft:brand", b"vanilla"));
            assert_eq!(
                c.pending.drain(),
                vec![
                    ("fabric:start".to_owned(), vec![1u8, 2]),
                    ("minecraft:brand".to_owned(), b"vanilla".to_vec()),
                ]
            );
            assert!(c.pending.is_empty());
        });
        clear_config();
        CONFIG.with(|c| {
            let mut c = c.borrow_mut();
            assert!(!c.active && !c.started && c.pending.is_empty());
            c.active = true;
            for _ in 0..PENDING_PAYLOAD_MAX_ENTRIES {
                assert!(c.pending.push("c:x", &[]));
            }
            assert!(!c.pending.push("c:x", &[]));
            assert_eq!(c.pending.entries.len(), PENDING_PAYLOAD_MAX_ENTRIES);
            c.clear();
            assert!(!c.active && !c.started && c.pending.is_empty());
            assert_eq!(c.pending.bytes, 0);
        });
    }

    #[test]
    fn java_facade_screen_maps_inventory_merchant_crafting_and_creative() {
        // The creative inventory maps to kind 4 whatever server menu name is cached.
        assert_eq!(java_facade_screen(Screen::Creative, "inventory"), 4);
        assert_eq!(
            java_facade_screen(Screen::Creative, "minecraft:merchant"),
            4,
            "creative takes precedence over the server menu"
        );
        assert_eq!(java_facade_screen(Screen::Creative, "minecraft:chest"), 4);
        assert_eq!(java_facade_screen(Screen::Creative, ""), 4);
        // The survival inventory maps the player's own menu and the merchant/crafting menus.
        assert_eq!(java_facade_screen(Screen::Inventory, "inventory"), 1);
        assert_eq!(java_facade_screen(Screen::Inventory, "minecraft:merchant"), 2);
        assert_eq!(java_facade_screen(Screen::Inventory, "minecraft:crafting"), 3);
        // Other server menus (chest, furnace, generic, unknown) close the facade screen.
        assert_eq!(java_facade_screen(Screen::Inventory, "minecraft:chest"), 0);
        assert_eq!(java_facade_screen(Screen::Inventory, ""), 0);
        assert_eq!(java_facade_screen(Screen::Inventory, "minecraft:anvil"), 0);
        assert_eq!(java_facade_screen(Screen::Inventory, "minecraft:furnace"), 0);
        assert_eq!(java_facade_screen(Screen::Inventory, "minecraft:generic_9x3"), 0);
        // Every non-inventory screen closes the facade screen.
        for screen in [
            Screen::Playing,
            Screen::Paused,
            Screen::Options,
            Screen::Chat,
            Screen::Dead,
            Screen::Win,
        ] {
            assert_eq!(java_facade_screen(screen, "inventory"), 0);
            assert_eq!(java_facade_screen(screen, "minecraft:merchant"), 0);
        }
    }

    #[test]
    fn recipe_category_ids_map_to_all_categories_indices() {
        assert_eq!(super::java_recipe_category_index(0), 0);
        assert_eq!(super::java_recipe_category_index(1), 1);
        assert_eq!(super::java_recipe_category_index(2), 2);
        assert_eq!(super::java_recipe_category_index(3), 3);
        assert_eq!(
            super::java_recipe_category_index(4),
            5,
            "registry furnace_food (4) is allCategories index 5"
        );
        assert_eq!(
            super::java_recipe_category_index(5),
            4,
            "registry furnace_blocks (5) is allCategories index 4"
        );
        assert_eq!(super::java_recipe_category_index(6), 6);
        assert_eq!(super::java_recipe_category_index(7), 7);
        assert_eq!(super::java_recipe_category_index(8), 8);
        assert_eq!(super::java_recipe_category_index(9), 9);
        assert_eq!(super::java_recipe_category_index(10), 10);
        assert_eq!(super::java_recipe_category_index(11), 11);
        assert_eq!(super::java_recipe_category_index(12), 12);
        assert_eq!(super::java_recipe_category_index(-1), 3);
        assert_eq!(super::java_recipe_category_index(13), 3);
    }

    #[test]
    fn mob_variant_ids_leash_and_flags_follow_the_wire_v8_fields() {
        use horizon_client::mobs::Extra;
        use horizon_client::mobs::leash::{Holder, Pending};

        // Cat, wolf and climate variants use namespaced registry keys; other kinds are numeric.
        assert_eq!(mob_variant_id("minecraft:cat", 0), "minecraft:tabby");
        assert_eq!(mob_variant_id("minecraft:cat", 10), "minecraft:all_black");
        assert_eq!(mob_variant_id("minecraft:cat", 200), "minecraft:all_black");
        assert_eq!(mob_variant_id("minecraft:wolf", 3), "minecraft:black");
        assert_eq!(mob_variant_id("minecraft:wolf", 9), "minecraft:striped");
        assert_eq!(mob_variant_id("minecraft:frog", 1), "minecraft:warm");
        assert_eq!(mob_variant_id("minecraft:pig", 2), "minecraft:cold");
        assert_eq!(mob_variant_id("minecraft:cow", 0), "minecraft:temperate");
        assert_eq!(mob_variant_id("minecraft:chicken", 1), "minecraft:warm");
        assert_eq!(mob_variant_id("minecraft:zombie", 2), "");
        assert_eq!(mob_variant_id("mymod:critter", 1), "");
        assert_eq!(mob_variant_id("minecraft:sheep", 3), "");

        // Entity flags: all eight named bits, with lying only for cats.
        let mut extra = Extra::default();
        assert_eq!(mob_entity_flags(&extra, "minecraft:cat"), 0);
        extra.tame = true;
        extra.sitting = true;
        extra.sheared = true;
        extra.saddled = true;
        extra.chested = true;
        extra.player_created = true;
        extra.charged = true;
        extra.flag = true;
        extra.relax_one = true;
        assert_eq!(mob_entity_flags(&extra, "minecraft:cat"), 0xFF);
        assert_eq!(mob_entity_flags(&extra, "minecraft:wolf"), 0x7F);
        extra.flag = false;
        extra.relax_one = false;
        assert_eq!(mob_entity_flags(&extra, "minecraft:cat"), 0x7F);

        // Leash holder resolution: mob/boat ids, local player, knot block and pending knot.
        assert_eq!(mob_leash(None, None, 1), (-1, None));
        assert_eq!(mob_leash(Some(Holder::Player), None, 1), (1, None));
        assert_eq!(mob_leash(Some(Holder::Mob(42)), None, 1), (42, None));
        assert_eq!(mob_leash(Some(Holder::Boat(7)), None, 1), (7, None));
        assert_eq!(
            mob_leash(Some(Holder::Knot([3, 65, 4])), None, 1),
            (-1, Some([3, 65, 4]))
        );
        assert_eq!(
            mob_leash(None, Some(Pending::Knot([5, 66, 6])), 1),
            (-1, Some([5, 66, 6]))
        );
        assert_eq!(
            mob_leash(None, Some(Pending::Uuid([0, 0, 0, 1])), 1),
            (-1, None)
        );
        assert_eq!(
            mob_leash(
                Some(Holder::Player),
                Some(Pending::Knot([5, 66, 6])),
                9
            ),
            (9, Some([5, 66, 6]))
        );
    }
}
