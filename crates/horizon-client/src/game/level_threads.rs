//! Per-dimension level threads: each dimension's simulation runs on its own
//! thread (`docs/server-levels.md`).
//!
//! The server thread keeps the shared state (the clock, weather, game rules,
//! scoreboard, network hub) and the level in place (the first dimension of
//! the tick, usually the Overworld). Each other active dimension's level
//! state ([`Parked`]) is moved to a worker thread's own [`Game`], which runs
//! the level's simulation (`Game::tick_world_pre`) with a simulation replica
//! of the hub (`LanHost::take_worker`) holding that level's guests. When the
//! workers are done, the server thread takes the levels and their guests
//! back, merges what they queued, and runs the serial half of each level's
//! tick (the hub's player tick, tracking and packets, then
//! `Game::tick_world_post`) in dimension order (Overworld, Nether, End).
//!
//! What stays serial, and where:
//! - the server-wide start of the tick (`Game::tick_server_begin`: clock,
//!   weather, functions, autosave) runs once first, on the first dimension;
//! - every active level's player packets are drained before the parallel
//!   phase (`Hub::poll` once, then `drain_packets` per level);
//! - each level's hub pass (`Game::tick_lan`: guest turns, tracking, chunk
//!   sending, travel, sync) and `tick_world_post` run in level order after
//!   the parallel phase;
//! - portal arrivals the workers queued are merged back in level order.
//!
//! The single-level path (`HORIZON_SERIAL_TICK=levels` forces it too) is the
//! old serial tick unchanged.

use super::{Dim, Game, Options, PackResources, chat::WorldClock, levels::Pass};
use horizon_client::{
    Result,
    entity_counter::EntityCounter,
    lan::{Holding, entity::States, hub::WorkerGlobalOutbox},
    save::Level as SavedLevel,
};
use horizon_core::geometry::Vec3;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::AtomicU32,
        mpsc::{Receiver, Sender, channel},
    },
    thread::Scope,
};

/// Workers beyond the server thread's own level: the two other dimensions.
const WORKERS: usize = 2;

/// `HORIZON_SERIAL_TICK=levels` (or `all`/`1`) runs the levels serially, for
/// the serial-against-parallel comparison (`docs/server-next.md` §4.3).
fn serial_levels_forced() -> bool {
    std::env::var_os("HORIZON_SERIAL_TICK")
        .is_some_and(|value| serial_phases(&value.to_string_lossy()))
}

/// Whether a `HORIZON_SERIAL_TICK` value names the parallel levels phase
/// (or everything): a comma-separated list of phase names.
fn serial_phases(value: &str) -> bool {
    value
        .split(',')
        .map(str::trim)
        .any(|part| part == "levels" || part == "all" || part == "1" || part == "*")
}

/// One dimension worker: its job queue and the result of its last tick.
pub(super) struct LevelWorkers {
    workers: Vec<Worker>,
}

struct Worker {
    jobs: Sender<WorkerJob>,
    results: Receiver<WorkerResult>,
}

/// Everything a worker's game needs from the server for one level tick.
struct WorkerShared {
    pack: PackResources,
    options: Options,
    settings: horizon_client::settings::Settings,
    level: SavedLevel,
    rules: horizon_client::gamerules::GameRules,
    difficulty: u8,
    clock: horizon_client::clock::FixedStep,
    ui_clock: WorldClock,
    world_biomes: Option<Arc<horizon_client::biome::Biomes>>,
    world_biomes_base: Option<Arc<horizon_client::biome::Biomes>>,
    world_tables: Option<Arc<super::WorldTables>>,
    world_root: PathBuf,
    world_flat: bool,
    world_debug: bool,
    level_shapes: horizon_client::chunk::LevelShapes,
    health_resources: horizon_client::health::HealthResources,
    damage_tag_generation: u64,
    spawn: Option<Vec3>,
    ticks: u64,
    ticked_entities_through: u32,
    border: horizon_client::worldborder::WorldBorder,
}

struct WorkerJob {
    dim: Dim,
    state: super::levels::Parked,
    shared: WorkerShared,
    hub: Option<super::lan::LanHost>,
    running: bool,
}

struct WorkerResult {
    state: Option<super::levels::Parked>,
    hub: Option<super::lan::LanHost>,
    entities: bool,
    synced: Vec<(i32, i32)>,
    portal_arrivals: Vec<super::nether_portal::Arrival>,
    portals_dirty: bool,
    error: Option<String>,
}

impl LevelWorkers {
    /// Spawn the level worker threads inside `scope`. The worker games are
    /// built lazily on their first job (an unused worker costs no memory and
    /// no startup time). `counter` becomes the shared entity id counter.
    pub(super) fn spawn<'scope, 'env>(
        scope: &'scope Scope<'scope, 'env>,
        res: &'env Arc<super::Resources>,
        pack: PackResources,
        options: Options,
        settings: horizon_client::settings::Settings,
        counter: &mut EntityCounter,
    ) -> Self {
        let shared_ids = Arc::new(AtomicU32::new(counter.get()));
        counter.attach(shared_ids.clone());
        let mut workers = Vec::with_capacity(WORKERS);
        for index in 0..WORKERS {
            let (jobs_tx, jobs_rx) = channel::<WorkerJob>();
            let (results_tx, results_rx) = channel::<WorkerResult>();
            let (pack, options, settings) = (pack.clone(), options.clone(), settings.clone());
            let shared_ids = shared_ids.clone();
            // The thread owns its `Game` for its whole life; `res` outlives
            // the scope. If the OS refuses a thread, that worker is skipped
            // and the levels it would have run stay serial.
            let spawned = std::thread::Builder::new()
                .name(format!("Server level worker {index}"))
                .spawn_scoped(scope, move || {
                    horizon_threads::favour_current();
                    worker_loop(
                        res, pack, options, settings, shared_ids, jobs_rx, results_tx,
                    );
                });
            if spawned.is_ok() {
                workers.push(Worker {
                    jobs: jobs_tx,
                    results: results_rx,
                });
            }
        }
        Self { workers }
    }

    fn capacity(&self) -> usize {
        self.workers.len()
    }
}

/// The worker thread: build its game on the first job, then tick each level
/// it is handed.
fn worker_loop<'a>(
    res: &'a Arc<super::Resources>,
    pack: PackResources,
    options: Options,
    settings: horizon_client::settings::Settings,
    shared_ids: Arc<AtomicU32>,
    jobs: Receiver<WorkerJob>,
    results: Sender<WorkerResult>,
) {
    let mut game: Option<Game<'a>> = None;
    while let Ok(job) = jobs.recv() {
        if game.is_none() {
            match worker_game(res, pack.clone(), options.clone(), settings.clone()) {
                Ok(mut g) => {
                    g.next_entity.attach(shared_ids.clone());
                    game = Some(g);
                }
                Err(e) => {
                    let _ = results.send(WorkerResult {
                        state: Some(job.state),
                        hub: job.hub,
                        entities: false,
                        synced: Vec::new(),
                        portal_arrivals: Vec::new(),
                        portals_dirty: false,
                        error: Some(e.to_string()),
                    });
                    continue;
                }
            }
        }
        let game = game.as_mut().expect("worker game was built");
        let result = run_worker_tick(game, job);
        if results.send(result).is_err() {
            break;
        }
    }
}

fn worker_game<'a>(
    res: &'a Arc<super::Resources>,
    pack: PackResources,
    options: Options,
    settings: horizon_client::settings::Settings,
) -> Result<Game<'a>> {
    let gui = super::UiResources::server(&options.resources)?;
    let audio = horizon_client::audio::Audio::silent(&options.resources);
    Game::new(res, pack, gui, options, settings, audio, None)
}

fn apply_shared(game: &mut Game<'_>, dim: Dim, shared: &WorkerShared, running: bool) {
    game.dim = dim;
    game.pack = shared.pack.clone();
    game.options = shared.options.clone();
    game.settings = shared.settings.clone();
    game.level = shared.level.clone();
    game.ui.rules = shared.rules.clone();
    game.ui.difficulty = shared.difficulty;
    game.ui.clock = shared.ui_clock;
    game.clock = shared.clock.clone();
    game.world_biomes = shared.world_biomes.clone();
    game.world_biomes_base = shared.world_biomes_base.clone();
    game.world_tables = shared.world_tables.clone();
    game.world_root = shared.world_root.clone();
    game.world_flat = shared.world_flat;
    game.world_debug = shared.world_debug;
    game.level_shapes = shared.level_shapes;
    game.health_resources = shared.health_resources.clone();
    game.damage_tag_generation = shared.damage_tag_generation;
    game.spawn = shared.spawn;
    game.ticks = shared.ticks;
    game.ticked_entities_through = shared.ticked_entities_through;
    game.border = shared.border.clone();
    // A worker never loads the saved portal arrivals itself: the server
    // thread's queue is the only one, and the worker's own arrivals list holds
    // only what its entities queued this tick.
    game.prepare_worker_portals(true);
    game.next_entity.sync_from_shared();
    game.level_pass = Pass {
        first: false,
        last: false,
        running: Some(running),
        packets_drained: true,
    };
}

fn run_worker_tick(game: &mut Game<'_>, mut job: WorkerJob) -> WorkerResult {
    apply_shared(game, job.dim, &job.shared, job.running);
    game.swap_level(&mut job.state);
    game.lan = job.hub.take();
    let holding = Holding::start();
    let dim = job.dim;
    let outcome = horizon_client::block_contact::in_level(Some(dim.id()), || {
        game.tick_world_pre(job.running)
    });
    drop(holding);
    // The worker's spans stay on its thread: take them so they don't grow.
    let _ = horizon_client::spans::take();
    let _ = horizon_client::spans::take_notes();
    let hub = game.lan.take();
    let synced = hub
        .as_ref()
        .map(|h| h.hub.synced.clone())
        .unwrap_or_default();
    game.swap_level(&mut job.state);
    let portal_arrivals = game.take_portal_arrivals();
    let portals_dirty = game.worker_portals_dirty();
    let (entities, error) = match outcome {
        Ok(entities) => (entities, None),
        Err(e) => (false, Some(e.to_string())),
    };
    WorkerResult {
        state: Some(job.state),
        hub,
        entities,
        synced,
        portal_arrivals,
        portals_dirty,
        error,
    }
}

/// What the serial hub pass needs from a level that was simulated already.
struct MergedLevel {
    entities: bool,
    synced: Vec<(i32, i32)>,
}

impl Game<'_> {
    /// Whether this tick's active levels can run on their dimension worker
    /// threads: more than one level, workers started, no native mods, no
    /// pregen, not paused/held, and not forced serial.
    pub(super) fn parallel_levels_allowed(&self, dims: &[Dim], paused: bool) -> bool {
        if paused || dims.len() <= 1 || self.agent.hold_server || self.remote.is_some() {
            return false;
        }
        if self.options.execution_role.is_client() || serial_levels_forced() {
            return false;
        }
        let Some(workers) = &self.level_workers else {
            return false;
        };
        if workers.capacity() + 1 < dims.len() {
            return false;
        }
        // Native mods dispatch through the server's game state; their hooks
        // stay on the server thread, so a modded server ticks levels serially.
        if !horizon_client::mod_api::mods().is_empty() {
            return false;
        }
        if self.pregen_level().is_some() {
            return false;
        }
        true
    }

    /// The parallel path of `tick_server`: every active level's simulation
    /// runs on its thread (the first dimension on the server thread), then
    /// each level's hub pass and post-tick run in dimension order.
    pub(super) fn tick_server_parallel(&mut self, dims: &[Dim], running: bool) -> Result<()> {
        let order = dims.to_vec();
        let first = dims[0];
        let observe_level = self.serving.is_some() || self.options.dedicated.is_some();
        // Open every level this tick runs, then bring the first in place.
        for &dim in dims {
            if dim != self.dim && !self.levels.parked.contains_key(&dim) {
                self.enter_level(None, dim)?;
            }
        }
        self.enter_level(None, first)?;

        // The server-wide start of the tick, once, with the first level in
        // place (as `tick` does in the serial loop).
        self.level_pass = Pass {
            first: true,
            last: false,
            running: Some(running),
            packets_drained: false,
        };
        if observe_level {
            self.native_level_tick_pre(first.id());
        }
        self.update_dedicated_streaming();
        self.update_world();
        if self.tick_server_begin()?.is_none() {
            return Ok(());
        }

        // Drain every active level's player packets before the simulation:
        // `Hub::poll` once on the first pass, then each level's inbox with
        // that level in place (#4510). Nested commands/joins may swap levels
        // and are restored by `tick_lan_packets`.
        for (k, &dim) in dims.iter().enumerate() {
            if k > 0 {
                self.enter_level(None, dim)?;
            }
            self.level_pass = Pass {
                first: k == 0,
                last: false,
                running: Some(running),
                packets_drained: false,
            };
            if observe_level && k > 0 {
                self.native_level_tick_pre(dim.id());
            }
            if k > 0 {
                self.update_dedicated_streaming();
                self.update_world();
            }
            self.tick_lan_packets();
        }
        self.enter_level(None, first)?;

        let mut workers = self
            .level_workers
            .take()
            .expect("parallel_levels_allowed checked the workers");
        let outcome = self.tick_server_parallel_inner(&mut workers, &order, running, observe_level);
        self.level_workers = Some(workers);
        outcome
    }

    fn tick_server_parallel_inner(
        &mut self,
        workers: &mut LevelWorkers,
        order: &[Dim],
        running: bool,
        observe_level: bool,
    ) -> Result<()> {
        let n = order.len();
        let first = order[0];
        let mut order_guests = Vec::new();
        let mut outboxes = Vec::with_capacity(n - 1);
        let mut jobs = Vec::with_capacity(n - 1);
        if let Some(mut host) = self.lan.take() {
            order_guests = host.hub.guests.iter().map(|g| g.conn).collect();
            for &dim in order.iter().skip(1) {
                let outbox: WorkerGlobalOutbox = Arc::new(Mutex::new(Vec::new()));
                outboxes.push(outbox.clone());
                let mut state = self
                    .levels
                    .parked
                    .remove(&dim)
                    .ok_or("a worker level was not parked")?;
                let mob_ids = state.mob_ids();
                let mut states = States::default();
                state.swap_lan_states(&mut states);
                let hub = host.take_worker(dim, states, &mob_ids, outbox);
                let shared = self.worker_shared();
                jobs.push((dim, state, shared, Some(hub)));
            }
            self.lan = Some(host);
        } else {
            for &dim in order.iter().skip(1) {
                let outbox: WorkerGlobalOutbox = Arc::new(Mutex::new(Vec::new()));
                outboxes.push(outbox);
                let state = self
                    .levels
                    .parked
                    .remove(&dim)
                    .ok_or("a worker level was not parked")?;
                let shared = self.worker_shared();
                jobs.push((dim, state, shared, None));
            }
        }

        // Hand each worker its job.
        let mut dispatched = Vec::with_capacity(jobs.len());
        for (slot, (dim, mut state, shared, hub)) in jobs.into_iter().enumerate() {
            self.prepare_worker_state(&mut state);
            let job = WorkerJob {
                dim,
                state,
                shared,
                hub,
                running,
            };
            if workers.workers[slot].jobs.send(job).is_err() {
                return Err("a level worker stopped before its tick".into());
            }
            dispatched.push((slot, dim));
        }

        // The first level's simulation runs here, on the server thread, with
        // the real hub (its own guests are still in it).
        self.level_pass = Pass {
            first: true,
            last: false,
            running: Some(running),
            packets_drained: true,
        };
        let first_outcome = horizon_client::block_contact::in_level(Some(first.id()), || {
            self.tick_world_pre(running)
        });

        // Wait for the workers in dimension order.
        let mut results = Vec::with_capacity(dispatched.len());
        for (slot, dim) in dispatched {
            match workers.workers[slot].results.recv() {
                Ok(result) => results.push((dim, result)),
                Err(_) => return Err("a level worker stopped during its tick".into()),
            }
        }

        // Take the levels and guests back and merge what the workers queued.
        let mut merged: HashMap<Dim, MergedLevel> = HashMap::new();
        let mut worker_error: Option<String> = None;
        if let Some(mut host) = self.lan.take() {
            for (dim, result) in results {
                let mut state = result
                    .state
                    .ok_or("a level worker did not return its level")?;
                if let Some(hub) = result.hub {
                    let states = host.merge_worker(hub);
                    let mut states = states;
                    state.swap_lan_states(&mut states);
                }
                if worker_error.is_none()
                    && let Some(error) = result.error
                {
                    worker_error = Some(error);
                }
                self.push_portal_arrivals(result.portal_arrivals);
                if result.portals_dirty {
                    self.merge_worker_portals(true);
                }
                self.levels.parked.insert(dim, state);
                merged.insert(
                    dim,
                    MergedLevel {
                        entities: result.entities,
                        synced: result.synced,
                    },
                );
            }
            host.restore_guest_order(&order_guests);
            for outbox in &outboxes {
                let mut items = outbox.lock().unwrap();
                host.hub.flush_worker_globals(&mut items);
            }
            self.lan = Some(host);
        } else {
            for (dim, mut result) in results {
                let Some(state) = result.state.take() else {
                    return Err("a level worker did not return its level".into());
                };
                if worker_error.is_none()
                    && let Some(error) = result.error
                {
                    worker_error = Some(error);
                }
                self.push_portal_arrivals(result.portal_arrivals);
                if result.portals_dirty {
                    self.merge_worker_portals(true);
                }
                self.levels.parked.insert(dim, state);
                merged.insert(
                    dim,
                    MergedLevel {
                        entities: result.entities,
                        synced: result.synced,
                    },
                );
            }
        }
        let first_entities = first_outcome?;
        merged.insert(
            first,
            MergedLevel {
                entities: first_entities,
                synced: Vec::new(),
            },
        );
        self.next_entity.sync_from_shared();
        if let Some(error) = worker_error {
            return Err(error.into());
        }

        // Serial half of every level's tick, in dimension order: the hub's
        // pass (guest turns, tracking, chunks, travel, sync) and the post
        // half (block entities, visuals, game tests, boss bars).
        for (k, &dim) in order.iter().enumerate() {
            self.enter_level(None, dim)?;
            self.level_pass = Pass {
                first: k == 0,
                last: k + 1 == n,
                running: Some(running),
                packets_drained: true,
            };
            if k > 0
                && let Some(m) = merged.get(&dim)
                && let Some(host) = self.lan.as_mut()
            {
                host.hub.synced = m.synced.clone();
            }
            let entities = merged.get(&dim).is_some_and(|m| m.entities);
            let phase =
                horizon_client::block_contact::in_level(Some(dim.id()), || -> Result<()> {
                    self.tick_lan(false);
                    self.tick_world_post(running, entities)
                });
            phase?;
            if observe_level {
                self.native_level_tick_post(dim.id());
            }
            self.publish_server_debug(dim);
            if running {
                let mut moved = false;
                for &earlier in &order[..k] {
                    if !self.arrival_chunks(earlier).is_empty()
                        && self.enter_level(None, earlier).is_ok()
                    {
                        self.land_portal_arrivals();
                        moved = true;
                    }
                }
                if moved {
                    self.enter_level(None, dim)?;
                }
            }
        }
        self.level_pass = Pass::default();
        Ok(())
    }

    fn worker_shared(&self) -> WorkerShared {
        WorkerShared {
            pack: self.pack.clone(),
            options: self.options.clone(),
            settings: self.settings.clone(),
            level: self.level.clone(),
            rules: self.ui.rules.clone(),
            difficulty: self.ui.difficulty,
            clock: self.clock.clone(),
            ui_clock: self.ui.clock,
            world_biomes: self.world_biomes.clone(),
            world_biomes_base: self.world_biomes_base.clone(),
            world_tables: self.world_tables.clone(),
            world_root: self.world_root.clone(),
            world_flat: self.world_flat,
            world_debug: self.world_debug,
            level_shapes: self.level_shapes,
            health_resources: self.health_resources.clone(),
            damage_tag_generation: self.damage_tag_generation,
            spawn: self.spawn,
            ticks: self.ticks,
            ticked_entities_through: self.ticked_entities_through,
            border: self.border.clone(),
        }
    }

    fn prepare_worker_state(&self, state: &mut super::levels::Parked) {
        state.apply_shared_world(
            self.world.game_time,
            self.world.day_time,
            self.world.weather,
            self.world.health_rules,
            &self.world.watched,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_tick_switch_names_the_phase() {
        assert!(serial_phases("levels"));
        assert!(serial_phases("entities,levels"));
        assert!(serial_phases(" all "));
        assert!(serial_phases("1"));
        assert!(!serial_phases("entities,hub"));
        assert!(!serial_phases(""));
    }

    #[test]
    fn worker_messages_are_send() {
        fn send<T: Send>() {}
        send::<WorkerJob>();
        send::<WorkerResult>();
    }
}
