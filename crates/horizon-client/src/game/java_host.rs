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
//! - after every hook, the outbox: clicks a mod made (ItemScroller) are predicted again by Horizon's own menu
//!   engine and sent with the real state id (`remote_menu_slot_clicks`), messages go to the action bar.
//!
//! An error from the host (a JNI failure; the mods' own exceptions are caught on the Java side) stops it for
//! the rest of the session and the game goes on without it.
use super::{Game, Screen};
use horizon_client::hud::{HudBatch, rgba};
use horizon_client::items::ItemStack;
use horizon_client::menu::Input;
use horizon_java_host::wire::{self, DrawOp, MeshMode, OutboxOp, Snapshot, Stack, Target};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};
use horizon_client_input::events::Event as WindowEvent;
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

thread_local! {
    static HOST: RefCell<State> = const { RefCell::new(State::Unchecked) };
}

struct Running {
    host: horizon_java_host::Host,
    /// Horizon's item ids to the facade's item indices (`Bridge.setItems`).
    items: HashMap<Arc<str>, i32>,
    /// The same registry order, for item draw operations coming back from the facade.
    item_ids: Vec<Arc<str>>,
    /// The dimension the facade's level is in, while in a world.
    level: Option<String>,
    /// The facade screen open: 1 = the player's inventory.
    screen: i32,
    pipelines: HashMap<i32, String>,
    /// What was logged once (unsupported packets, ops Horizon does not draw yet).
    logged: HashSet<String>,
    stats_at: Instant,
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
                State::Off
            }
        };
        HOST.with(|h| *h.borrow_mut() = back);
        r.ok()
    }

    /// Starts the host on the first call if the game folder opted in, and attaches it once it has booted.
    fn java_host_poll(&mut self) {
        let attach = HOST.with(|h| {
            let mut h = h.borrow_mut();
            match &mut *h {
                State::Unchecked => {
                    let dir = std::env::current_dir().unwrap_or_default();
                    *h = match horizon_java_host::discover(&dir) {
                        None => State::Off,
                        Some(Err(e)) => {
                            eprintln!("[java-host] not started: {e}");
                            State::Off
                        }
                        Some(Ok(cfg)) => {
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
            })
        })();
        HOST.with(|h| {
            *h.borrow_mut() = match attached {
                Ok(r) => State::Running(Box::new(r)),
                Err(e) => {
                    eprintln!("[java-host] could not attach: {e}");
                    State::Off
                }
            }
        });
    }

    fn java_stack(&self, running: &Running, s: &Option<ItemStack>) -> Stack {
        let Some(s) = s.as_ref().filter(|s| s.count > 0) else {
            return Stack::EMPTY;
        };
        let Some(&item) = running.items.get(&s.item) else {
            return Stack::EMPTY;
        };
        let components = if s.extra.is_some() || s.damage != 0 {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (s.damage, format!("{:?}", s.extra)).hash(&mut h);
            (h.finish() as i32) | 1
        } else {
            0
        };
        Stack {
            item,
            count: s.count as i32,
            max_stack: s.max_stack_size(self.items()) as i32,
            components,
        }
    }

    /// The facade's world follows Horizon's: joined, changed dimension, left.
    fn java_host_world(&mut self, running: &mut Running) -> Result<(), String> {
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
            }
            (Some((dim, _)), Some(was)) if dim != was => {
                running.host.set_level(&dim)?;
                running.level = Some(dim);
            }
            (None, Some(_)) => {
                running.host.disconnect()?;
                running.level = None;
                running.screen = 0;
            }
            _ => {}
        }
        // The facade screen follows Horizon's: the player's inventory, or none.
        let want = i32::from(
            running.level.is_some()
                && self.screen == Screen::Inventory
                && self.remote_menu().1 == "inventory",
        );
        if want != running.screen {
            if want == 1 {
                let (x, y) = self.cursor;
                running.host.mouse_move(f64::from(x), f64::from(y))?;
                running.host.open_screen(1)?;
            } else {
                running.host.close_screen()?;
            }
            running.screen = want;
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
        s.slots = (0..36)
            .map(|i| self.java_stack(running, self.inventory.get(i).unwrap_or(&None)))
            .chain((0..4).map(|i| self.java_stack(running, &self.armor[3 - i])))
            .chain(std::iter::once(self.java_stack(running, &self.offhand)))
            .collect();
        s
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
                OutboxOp::Message { text, .. } => eprintln!("[java-host] {text}"),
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
                                for q in vertices.chunks_exact(4) {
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
                                for t in vertices.chunks_exact(3) {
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
                    DrawOp::Item { x, y, item, count } => {
                        if let (Ok(index), Ok(count)) =
                            (usize::try_from(item), u32::try_from(count))
                            && count > 0
                            && let Some(id) = running.item_ids.get(index)
                        {
                            game.draw_item(
                                hud,
                                &ItemStack {
                                    item: id.clone(),
                                    count,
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

    /// Input for the mods while playing or in the inventory. True: a mod consumed it, Horizon skips it.
    pub(super) fn java_host_input(&mut self, event: &WindowEvent) -> bool {
        let mods = super::glfw_modifiers(self.modifiers) as i32;
        let playing = self.screen == Screen::Playing;
        self.with_java_host(|game, running| {
            if running.level.is_none() {
                return Ok(false);
            }
            let open = playing || running.screen == 1;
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
}
