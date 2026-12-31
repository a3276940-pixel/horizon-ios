use crate::support::common::{f64_bits, position};
use horizon_core::{
    geometry::{Aabb, Vec3, VoxelShape},
    position::BlockPos,
};
use horizon_world::{
    block_support::BlockSupportRegistry,
    dynamic_support::DynamicSupportWorld,
    entity_fluid::{EntityFluidState, FluidMembership, FluidPushingWorld, FluidTagId},
    fluid::{FluidKind, FluidState},
    fluid_flow,
    nbt::{self, Limits},
    registry::{BlockRegistry, BlockStateId},
    registry_fluid::{FluidBlockWorld, FluidRegistry, RegistryFluidWorld},
};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::Path,
};
fn number(v: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(v.as_str().unwrap(), 16).unwrap())
}
fn single(v: &Value) -> f32 {
    f32::from_bits(u32::from_str_radix(v.as_str().unwrap(), 16).unwrap())
}
fn vector(v: &Value) -> Vec3 {
    Vec3::new(number(&v[0]), number(&v[1]), number(&v[2]))
}
fn show(v: Vec3) -> String {
    format!(
        "{:016x} {:016x} {:016x}",
        f64_bits(v.x),
        f64_bits(v.y),
        f64_bits(v.z)
    )
}
fn pos(p: BlockPos) -> String {
    format!("{} {} {}", p.x, p.y, p.z)
}
#[derive(Clone, Copy, Default)]
struct Tick {
    touch: bool,
    first: bool,
    fall: f64,
}
struct World<'a, 'r> {
    op: &'a Value,
    out: &'a mut dyn Write,
    calls: i64,
    velocity: Vec3,
    position: Vec3,
    states: [FluidState; 5],
    player: bool,
    tick: Tick,
    pushed: usize,
    suppress_push: bool,
    bbox: Aabb,
    registered: bool,
    fluid_registry: Option<&'a FluidRegistry<'r>>,
    support: Option<&'a BlockSupportRegistry<'r>>,
}
impl World<'_, '_> {
    fn query(&mut self, s: String) -> io::Result<()> {
        writeln!(self.out, "{s}")?;
        let n = self.calls;
        self.calls += 1;
        if n == self.op["fail"].as_i64().unwrap_or(-1) {
            return Err(io::Error::other("injected query failure"));
        }
        if n == self.op["mutate_at"].as_i64().unwrap_or(-1) {
            self.velocity = vector(&self.op["after_velocity"]);
            self.position = Vec3::from_block(position(&self.op["after_block"]));
            if self.op.get("after_touch").is_some() {
                self.tick.touch = self.op["after_touch"].as_bool().unwrap();
                self.tick.first = self.op["after_first"].as_bool().unwrap();
                self.tick.fall = number(&self.op["after_fall"]);
            }
        }
        Ok(())
    }
    fn cell(&self, p: BlockPos) -> &Value {
        self.op["cells"].get(pos(p)).unwrap_or(&self.op["default"])
    }
    fn cell_state(&self, p: BlockPos) -> BlockStateId {
        BlockStateId(self.cell(p)["state"].as_u64().unwrap() as u32)
    }
}
impl FluidMembership for World<'_, '_> {
    fn fluid_in_tag(&self, fluid: FluidKind, tag: FluidTagId) -> bool {
        self.op["tags"][tag.0 as usize].as_u64().unwrap() & (1 << (fluid as u8)) != 0
    }
}
impl FluidPushingWorld for World<'_, '_> {
    type Error = io::Error;
    fn bounding_box(&self) -> Aabb {
        self.bbox
    }
    fn has_chunk(&mut self, x: i32, z: i32) -> io::Result<bool> {
        self.query(format!("chunk {x} {z}"))?;
        Ok(!self.op["missing"]
            .as_array()
            .unwrap()
            .contains(&Value::String(format!("{x} {z}"))))
    }
    fn fluid_state(&mut self, p: BlockPos) -> io::Result<FluidState> {
        self.query(format!("fluid {}", pos(p)))?;
        if self.registered {
            return self
                .fluid_registry
                .expect("registered fluid registry")
                .fluid(self.cell_state(p));
        }
        Ok(self.states[self.cell(p)["kind"].as_u64().unwrap() as usize])
    }
    fn fluid_height(&mut self, state: FluidState, p: BlockPos) -> io::Result<f32> {
        if self.registered {
            let registry = self.fluid_registry.expect("registered fluid registry");
            let support = self.support.expect("registered block support");
            let mut world =
                RegistryFluidWorld::new(registry, support, self).map_err(io::Error::other)?;
            return state
                .height_at(&mut world, [p.x, p.y, p.z])
                .map_err(|e| io::Error::other(e.to_string()));
        }
        self.query(format!("height {}", pos(p)))?;
        Ok(single(&self.cell(p)["height"]))
    }
    fn flow(&mut self, state: FluidState, p: BlockPos) -> io::Result<Vec3> {
        if self.registered {
            let registry = self.fluid_registry.expect("registered fluid registry");
            let support = self.support.expect("registered block support");
            let mut world =
                RegistryFluidWorld::new(registry, support, self).map_err(io::Error::other)?;
            return fluid_flow::flow_at(&mut world, state, p)
                .map_err(|e| io::Error::other(e.to_string()));
        }
        self.query(format!("flow {}", pos(p)))?;
        Ok(vector(&self.cell(p)["flow"]))
    }
    fn is_pushed_by_fluid(&mut self) -> io::Result<bool> {
        if self.suppress_push {
            return Ok(false);
        }
        let has = self
            .op
            .as_object()
            .map_or(false, |object| object.contains_key("pushed"));
        if !has {
            return Ok(true);
        }
        self.query("pushed".into())?;
        let values = self.op["pushed"].as_array().unwrap();
        let index = self.pushed.min(values.len() - 1);
        self.pushed += 1;
        Ok(values[index].as_bool().unwrap())
    }
    fn is_player_class(&self) -> bool {
        self.player
    }
    fn get_delta_movement(&mut self) -> io::Result<Vec3> {
        self.query("velocity".into())?;
        Ok(self.velocity)
    }
    fn set_delta_movement(&mut self, v: Vec3) -> io::Result<()> {
        self.query(format!("set {}", show(v)))?;
        self.velocity = v;
        Ok(())
    }
    fn eye_y(&mut self) -> io::Result<f64> {
        self.query("eye".into())?;
        Ok(number(&self.op["eye"]))
    }
    fn position_x(&self) -> f64 {
        self.position.x
    }
    fn position_z(&self) -> f64 {
        self.position.z
    }
    fn fluid_tags(&self, state: FluidState) -> Vec<FluidTagId> {
        let kind = state.kind() as u8;
        let masks = self.op["tags"].as_array().unwrap();
        masks
            .iter()
            .enumerate()
            .filter(|(_, mask)| mask.as_u64().unwrap() & (1 << kind) != 0)
            .map(|(t, _)| FluidTagId(t as u32))
            .collect()
    }
    fn ultra_warm(&self) -> bool {
        self.op
            .get("fast_lava")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
    fn first_tick(&self) -> bool {
        self.tick.first
    }
    fn was_touching_water(&self) -> bool {
        self.tick.touch
    }
    fn set_was_touching_water(&mut self, value: bool) {
        self.tick.touch = value;
    }
    fn do_water_splash_effect(&mut self) -> io::Result<()> {
        self.query("splash".into())
    }
    fn reset_fall_distance(&mut self) -> io::Result<()> {
        self.query("reset-fall".into())?;
        self.tick.fall = 0.0;
        Ok(())
    }
}
impl FluidBlockWorld for World<'_, '_> {
    fn block_state(&mut self, p: BlockPos) -> io::Result<BlockStateId> {
        self.query(format!("block {}", pos(p)))?;
        Ok(self.cell_state(p))
    }
    fn fluid_block_state(&mut self, p: BlockPos) -> io::Result<BlockStateId> {
        self.query(format!("fluid {}", pos(p)))?;
        Ok(self.cell_state(p))
    }
}
impl DynamicSupportWorld for World<'_, '_> {
    type Error = io::Error;
    fn shulker_is_closed(&mut self, p: [i32; 3]) -> io::Result<Option<bool>> {
        self.query(format!("entity {} {} {}", p[0], p[1], p[2]))?;
        Ok(None)
    }
    fn moving_piston_shape(&mut self, p: [i32; 3]) -> io::Result<Option<VoxelShape>> {
        self.query(format!("entity {} {} {}", p[0], p[1], p[2]))?;
        Ok(None)
    }
}
pub fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arg = crate::args().nth(1).expect("private fixture directory");
    let dir = Path::new(&arg);
    let mut out = io::BufWriter::new(fs::File::create(dir.join("rust.txt"))?);
    let states = FluidKind::ALL
        .map(|k| FluidState::from_json(&format!("{{\"id\":\"{}\"}}", k.name())).unwrap());
    let input = fs::read_to_string(dir.join("inputs.txt"))?;
    let registered_run = input.contains("\"registered\"");
    let block_registry: Option<BlockRegistry> = if registered_run {
        let tag = nbt::read_named(
            &fs::read(dir.join("block-registry.nbt"))?,
            Limits::default(),
        )?
        .0
        .tag;
        Some(BlockRegistry::from_nbt(&tag)?)
    } else {
        None
    };
    let (fluid_registry, support) = if let Some(registry) = block_registry.as_ref() {
        let info: Value = serde_json::from_slice(&fs::read(dir.join("fluid-info.json"))?)?;
        let names = |value: &Value| -> BTreeSet<String> {
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|name| name.as_str().unwrap().to_owned())
                .collect()
        };
        let motion = names(&info["blocks_motion"]);
        let ice = names(&info["ice"]);
        let fluid_registry = FluidRegistry::new(registry, &motion, &ice)?;
        let tag = nbt::read_named(
            &fs::read(dir.join("cached-support.nbt"))?,
            Limits::default(),
        )?
        .0
        .tag;
        let support = BlockSupportRegistry::from_nbt(&tag, registry)?;
        (Some(fluid_registry), Some(support))
    } else {
        (None, None)
    };
    for line in input.lines() {
        let f: Value = serde_json::from_str(line)?;
        let registered = f.get("registered").and_then(Value::as_bool).unwrap_or(false);
        let player = f["player"].as_bool().unwrap();
        let initial = f.get("tick_initial");
        let mut tick = initial.map_or(Tick::default(), |v| Tick {
            touch: v["touch"].as_bool().unwrap(),
            first: v["first"].as_bool().unwrap(),
            fall: number(&v["fall"]),
        });
        let mut state = EntityFluidState::new();
        for op in f["ops"].as_array().unwrap() {
            let base_y = number(&op["base_y"]);
            let base = Aabb::new(
                Vec3::new(0.0, base_y, 0.0),
                Vec3::new(1.0, base_y + 1.0, 1.0),
            );
            let b = &op["bounds"];
            let bbox = if b.is_null() {
                base
            } else {
                Aabb::new(
                    Vec3::new(number(&b[0]), number(&b[1]), number(&b[2])),
                    Vec3::new(number(&b[3]), number(&b[4]), number(&b[5])),
                )
                .inflate(Vec3::new(0.001, 0.001, 0.001))
            };
            let mut w = World {
                op,
                out: &mut out,
                calls: 0,
                velocity: vector(&op["velocity"]),
                position: Vec3::from_block(position(&op["block"])),
                states,
                player,
                tick,
                pushed: 0,
                suppress_push: false,
                bbox,
                registered,
                fluid_registry: fluid_registry.as_ref(),
                support: support.as_ref(),
            };
            let mode = op["mode"].as_str().unwrap();
            if mode == "tick" {
                match state.update_in_water_state_and_do_fluid_pushing(
                    &mut w,
                    FluidTagId(0),
                    FluidTagId(1),
                ) {
                    Ok(result) => match state.update_fluid_on_eyes(&mut w, FluidTagId(0)) {
                        Ok(()) => writeln!(w.out, "result {result}")?,
                        Err(_) => writeln!(w.out, "error")?,
                    },
                    Err(_) => writeln!(w.out, "error")?,
                }
            } else if mode == "update" || mode == "registered" {
                state.clear_fluid_height();
                w.suppress_push = op["ignore"].as_bool().unwrap();
                let mut any = false;
                let mut ok = true;
                for t in 0..4u32 {
                    match state.update_fluid_height_and_do_fluid_pushing(
                        &mut w,
                        FluidTagId(t),
                        0.0,
                    ) {
                        Ok(found) => any |= found,
                        Err(_) => {
                            ok = false;
                            break;
                        }
                    }
                }
                w.suppress_push = false;
                if ok {
                    match state.update_fluid_on_eyes(&mut w, FluidTagId(0)) {
                        Ok(()) => writeln!(w.out, "result {any}")?,
                        Err(_) => writeln!(w.out, "error")?,
                    }
                } else {
                    writeln!(w.out, "error")?;
                }
            } else {
                let tag = FluidTagId(op["tag"].as_u64().unwrap() as u32);
                let speed = number(&op["speed"]);
                match state.update_fluid_height_and_do_fluid_pushing(&mut w, tag, speed) {
                    Ok(_) => writeln!(w.out, "result ok")?,
                    Err(_) => writeln!(w.out, "error")?,
                }
            }
            writeln!(w.out, "trackers 0")?;
            for t in 0..4u32 {
                let tag = FluidTagId(t);
                let height = state.fluid_height(tag);
                writeln!(
                    w.out,
                    "tag {t} {:016x} {} {}",
                    f64_bits(height),
                    height > 0.0,
                    state.is_eye_in_fluid(tag)
                )?;
            }
            writeln!(w.out, "final {}", show(w.velocity))?;
            writeln!(w.out, "queries {}", w.calls)?;
            tick = w.tick;
            if initial.is_some() {
                writeln!(
                    w.out,
                    "tick {} {} {:016x}",
                    tick.touch,
                    tick.first,
                    f64_bits(tick.fall)
                )?;
            }
        }
    }
    Ok(())
}
