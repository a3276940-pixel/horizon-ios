//! The three buffers Horizon and the Java side share, all little-endian: the per-tick snapshot Horizon
//! writes (`dev.horizon.host.Bridge.SNAPSHOT`), the draw list the mods fill each frame
//! (`dev.horizon.facade.DrawList`) and the outbox of clicks and messages (`dev.horizon.facade.Outbox`).
//! The Java classes document the same layouts; keep both sides in step.

/// Snapshot field offsets (`Bridge.S_*`).
pub mod snap {
    pub const VERSION: usize = 0;
    pub const FLAGS: usize = 4;
    pub const POS: usize = 8;
    pub const OLD: usize = 32;
    pub const ROT: usize = 56;
    pub const VEL: usize = 64;
    pub const TIME: usize = 88;
    pub const MODE: usize = 104;
    pub const SELECTED: usize = 108;
    pub const CONTAINER: usize = 112;
    pub const STATE: usize = 116;
    pub const CARRIED: usize = 120;
    pub const HIT: usize = 136;
    pub const ENTITIES: usize = 156;
    pub const HIT_AT: usize = 160;
    pub const SLOTS: usize = 184;
    /// Bytes per stack: item index, count, own max stack size (0: the item's), components hash.
    pub const STACK: usize = 16;
    pub const F_GROUND: u32 = 1;
    pub const F_CROUCH: u32 = 2;
    pub const F_SPRINT: u32 = 4;
}

/// An item stack as the facade sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stack {
    /// Horizon's item index (the list sent with `set_items`), -1 for an empty slot.
    pub item: i32,
    pub count: i32,
    /// The stack's own max stack size, 0 when it is the item's.
    pub max_stack: i32,
    /// A hash of the stack's components, 0 when it has none: stacks that differ only here never merge.
    pub components: i32,
}
impl Stack {
    pub const EMPTY: Stack = Stack {
        item: -1,
        count: 0,
        max_stack: 0,
        components: 0,
    };
}

/// What the player looks at (`Minecraft.hitResult`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Target {
    /// 0 nothing, 1 a block.
    pub kind: i32,
    pub pos: [i32; 3],
    /// `Direction.get3DDataValue`: 0 down, 1 up, 2 north, 3 south, 4 west, 5 east.
    pub face: i32,
    pub point: [f64; 3],
}

/// The player, world and inventory once per tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub flags: u32,
    pub pos: [f64; 3],
    /// Where the player was at the start of the tick (`xo`, `yo`, `zo`).
    pub old: [f64; 3],
    /// Yaw, pitch.
    pub rot: [f32; 2],
    pub velocity: [f64; 3],
    pub game_time: i64,
    pub day_time: i64,
    /// `GameType.getId`.
    pub game_mode: i32,
    pub selected: i32,
    /// The open menu's id and state id (0 and the inventory's when none is open).
    pub container: i32,
    pub state_id: i32,
    pub carried: Stack,
    pub target: Target,
    pub entities: i32,
    /// `Inventory` slots: 0-8 hotbar, 9-35 main, 36-39 feet, legs, chest, head, 40 off hand.
    pub slots: Vec<Stack>,
}

fn put(buf: &mut [u8], at: usize, bytes: &[u8]) {
    buf[at..at + bytes.len()].copy_from_slice(bytes);
}
fn put_stack(buf: &mut [u8], at: usize, s: Stack) {
    put(buf, at, &s.item.to_le_bytes());
    put(buf, at + 4, &s.count.to_le_bytes());
    put(buf, at + 8, &s.max_stack.to_le_bytes());
    put(buf, at + 12, &s.components.to_le_bytes());
}

/// Bytes `write_snapshot` needs for `slots` stacks.
pub fn snapshot_len(slots: usize) -> usize {
    snap::SLOTS + 4 + slots * snap::STACK
}

/// Writes `s` into the snapshot buffer. False (nothing written) when it does not fit.
pub fn write_snapshot(buf: &mut [u8], s: &Snapshot) -> bool {
    if buf.len() < snapshot_len(s.slots.len()) {
        return false;
    }
    use snap::*;
    put(buf, VERSION, &1i32.to_le_bytes());
    put(buf, FLAGS, &s.flags.to_le_bytes());
    for i in 0..3 {
        put(buf, POS + i * 8, &s.pos[i].to_le_bytes());
        put(buf, OLD + i * 8, &s.old[i].to_le_bytes());
        put(buf, VEL + i * 8, &s.velocity[i].to_le_bytes());
        put(buf, HIT + 4 + i * 4, &s.target.pos[i].to_le_bytes());
        put(buf, HIT_AT + i * 8, &s.target.point[i].to_le_bytes());
    }
    put(buf, ROT, &s.rot[0].to_le_bytes());
    put(buf, ROT + 4, &s.rot[1].to_le_bytes());
    put(buf, TIME, &s.game_time.to_le_bytes());
    put(buf, TIME + 8, &s.day_time.to_le_bytes());
    put(buf, MODE, &s.game_mode.to_le_bytes());
    put(buf, SELECTED, &s.selected.to_le_bytes());
    put(buf, CONTAINER, &s.container.to_le_bytes());
    put(buf, STATE, &s.state_id.to_le_bytes());
    put_stack(buf, CARRIED, s.carried);
    put(buf, HIT, &s.target.kind.to_le_bytes());
    put(buf, HIT + 16, &s.target.face.to_le_bytes());
    put(buf, ENTITIES, &s.entities.to_le_bytes());
    put(buf, SLOTS, &(s.slots.len() as i32).to_le_bytes());
    for (i, st) in s.slots.iter().enumerate() {
        put_stack(buf, SLOTS + 4 + i * STACK, *st);
    }
    true
}

/// How a mesh's vertices make shapes (`DrawList` modes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshMode {
    Quads,
    Triangles,
    TriangleStrip,
    TriangleFan,
    Lines,
    DebugLines,
    DebugLineStrip,
}
impl MeshMode {
    fn from_wire(b: u8) -> Option<Self> {
        Some(match b {
            0 => Self::Quads,
            1 => Self::Triangles,
            2 => Self::TriangleStrip,
            3 => Self::TriangleFan,
            4 => Self::Lines,
            5 => Self::DebugLines,
            6 => Self::DebugLineStrip,
            _ => return None,
        })
    }
}

/// One vertex of a recorded mesh, the mod's model-view and shader colour applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub argb: u32,
}

/// One thing the mods drew, in GUI coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawOp<'a> {
    /// `GuiGraphics.drawString`: legacy `§` codes are formatting.
    Text {
        x: f32,
        y: f32,
        argb: u32,
        shadow: bool,
        text: &'a str,
    },
    Fill {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        argb: u32,
    },
    Mesh {
        pipeline: i32,
        mode: MeshMode,
        vertices: Vec<Vertex>,
    },
    Item {
        x: f32,
        y: f32,
        item: i32,
        count: i32,
    },
}

/// A little-endian reader that never panics: every read is checked.
struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn i16(&mut self) -> Option<i16> {
        Some(i16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn str(&mut self, n: usize) -> Option<&'a str> {
        std::str::from_utf8(self.take(n)?).ok()
    }
}

/// The ops of a draw list buffer (its 4-byte header included). Stops at the first op it cannot read.
pub fn draw_ops(buf: &[u8]) -> Result<Vec<DrawOp<'_>>, String> {
    let used = used(buf);
    let mut r = Reader {
        b: &buf[..used],
        at: 4,
    };
    let mut ops = Vec::new();
    while r.at < used {
        let start = r.at;
        let op = (|| {
            Some(match r.u8()? {
                1 => {
                    let (x, y, argb) = (r.f32()?, r.f32()?, r.i32()? as u32);
                    let shadow = r.u8()? != 0;
                    let n = r.i16()?.max(0) as usize;
                    DrawOp::Text {
                        x,
                        y,
                        argb,
                        shadow,
                        text: r.str(n)?,
                    }
                }
                2 => DrawOp::Fill {
                    x1: r.f32()?,
                    y1: r.f32()?,
                    x2: r.f32()?,
                    y2: r.f32()?,
                    argb: r.i32()? as u32,
                },
                3 => {
                    let pipeline = r.i32()?;
                    let mode = MeshMode::from_wire(r.u8()?)?;
                    let n = r.i32()?.max(0) as usize;
                    let mut vertices = Vec::with_capacity(n.min(65536));
                    for _ in 0..n {
                        vertices.push(Vertex {
                            pos: [r.f32()?, r.f32()?, r.f32()?],
                            argb: r.i32()? as u32,
                        });
                    }
                    DrawOp::Mesh {
                        pipeline,
                        mode,
                        vertices,
                    }
                }
                4 => DrawOp::Item {
                    x: r.f32()?,
                    y: r.f32()?,
                    item: r.i32()?,
                    count: r.i32()?,
                },
                _ => return None,
            })
        })();
        match op {
            Some(op) => ops.push(op),
            None => return Err(format!("draw list: bad op at byte {start}")),
        }
    }
    Ok(ops)
}

/// What a mod asked Horizon to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutboxOp {
    /// A `ServerboundContainerClickPacket` the facade predicted: Horizon predicts it again on its own
    /// menu and sends it with the real state id and hashed stacks.
    ContainerClick {
        container: i32,
        state_id: i32,
        slot: i16,
        button: i8,
        /// `ClickType.ordinal()`: PICKUP, QUICK_MOVE, SWAP, CLONE, THROW, QUICK_CRAFT, PICKUP_ALL.
        click_type: u8,
    },
    /// 0: the action bar (`Gui.setOverlayMessage`), 1: a chat line.
    Message { kind: u8, text: String },
    /// A packet class Horizon cannot send yet.
    Unsupported(String),
}

/// The header's used byte count, clamped to the buffer.
pub fn used(buf: &[u8]) -> usize {
    let n = buf
        .get(..4)
        .map_or(0, |h| i32::from_le_bytes([h[0], h[1], h[2], h[3]]));
    (n.max(4) as usize).min(buf.len())
}

/// The ops of an outbox buffer (its 4-byte header included).
pub fn outbox_ops(buf: &[u8]) -> Result<Vec<OutboxOp>, String> {
    let used = used(buf);
    let mut r = Reader {
        b: &buf[..used],
        at: 4,
    };
    let mut ops = Vec::new();
    while r.at < used {
        let start = r.at;
        let op = (|| {
            Some(match r.u8()? {
                1 => OutboxOp::ContainerClick {
                    container: r.i32()?,
                    state_id: r.i32()?,
                    slot: r.i16()?,
                    button: r.u8()? as i8,
                    click_type: r.u8()?,
                },
                2 => {
                    let kind = r.u8()?;
                    let n = r.i16()?.max(0) as usize;
                    OutboxOp::Message {
                        kind,
                        text: r.str(n)?.to_owned(),
                    }
                }
                3 => {
                    let n = r.i16()?.max(0) as usize;
                    OutboxOp::Unsupported(r.str(n)?.to_owned())
                }
                _ => return None,
            })
        })();
        match op {
            Some(op) => ops.push(op),
            None => return Err(format!("outbox: bad op at byte {start}")),
        }
    }
    Ok(ops)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a buffer the way the Java side does: a header with the used length, then the ops.
    fn java_buffer(ops: &[u8]) -> Vec<u8> {
        let mut b = ((ops.len() + 4) as i32).to_le_bytes().to_vec();
        b.extend_from_slice(ops);
        b.resize(b.len() + 32, 0xEE); // stale bytes past `used` are never read
        b
    }

    #[test]
    fn draw_list_as_java_writes_it() {
        let mut ops = Vec::new();
        // DrawList.mesh(..., QUADS, 4) + 4 vertices: MiniHUD's line background
        ops.push(3);
        ops.extend(7i32.to_le_bytes());
        ops.push(0);
        ops.extend(4i32.to_le_bytes());
        for (x, y) in [(1.0f32, 1.0f32), (1.0, 10.0), (40.0, 10.0), (40.0, 1.0)] {
            ops.extend(x.to_le_bytes());
            ops.extend(y.to_le_bytes());
            ops.extend(0f32.to_le_bytes());
            ops.extend(0xA050_5050u32.to_le_bytes());
        }
        // DrawList.text("§cx", 2, 2, 0xFFE0E0E0, false)
        ops.push(1);
        ops.extend(2f32.to_le_bytes());
        ops.extend(2f32.to_le_bytes());
        ops.extend(0xFFE0_E0E0u32.to_le_bytes());
        ops.push(0);
        let text = "§cx".as_bytes();
        ops.extend((text.len() as i16).to_le_bytes());
        ops.extend(text);
        let buf = java_buffer(&ops);
        let got = draw_ops(&buf).unwrap();
        assert_eq!(got.len(), 2);
        match &got[0] {
            DrawOp::Mesh {
                pipeline,
                mode,
                vertices,
            } => {
                assert_eq!((*pipeline, *mode, vertices.len()), (7, MeshMode::Quads, 4));
                assert_eq!(vertices[2].pos, [40.0, 10.0, 0.0]);
                assert_eq!(vertices[3].argb, 0xA050_5050);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            got[1],
            DrawOp::Text {
                x: 2.0,
                y: 2.0,
                argb: 0xFFE0_E0E0,
                shadow: false,
                text: "§cx"
            }
        );
    }

    #[test]
    fn truncated_draw_list_is_an_error_not_a_panic() {
        let mut ops = vec![3];
        ops.extend(0i32.to_le_bytes());
        ops.push(0);
        ops.extend(1000i32.to_le_bytes()); // claims 1000 vertices, has none
        assert!(draw_ops(&java_buffer(&ops)).is_err());
        assert!(draw_ops(&java_buffer(&[9])).is_err());
        // a header claiming more than the buffer holds is clamped
        let mut buf = 1_000_000i32.to_le_bytes().to_vec();
        buf.push(4);
        assert!(draw_ops(&buf).is_err());
    }

    #[test]
    fn outbox_as_java_writes_it() {
        let mut ops = vec![1];
        ops.extend(0i32.to_le_bytes());
        ops.extend(17i32.to_le_bytes());
        ops.extend(9i16.to_le_bytes());
        ops.push(1);
        ops.push(1);
        ops.extend([2, 0]);
        ops.extend(2i16.to_le_bytes());
        ops.extend(b"hi");
        ops.push(3);
        ops.extend(3i16.to_le_bytes());
        ops.extend(b"Pkt");
        assert_eq!(
            outbox_ops(&java_buffer(&ops)).unwrap(),
            vec![
                OutboxOp::ContainerClick {
                    container: 0,
                    state_id: 17,
                    slot: 9,
                    button: 1,
                    click_type: 1
                },
                OutboxOp::Message {
                    kind: 0,
                    text: "hi".into()
                },
                OutboxOp::Unsupported("Pkt".into())
            ]
        );
        // an empty outbox: just the header
        assert!(outbox_ops(&java_buffer(&[])).unwrap().is_empty());
    }

    #[test]
    fn snapshot_fields_land_where_bridge_reads_them() {
        let s = Snapshot {
            flags: snap::F_GROUND | snap::F_SPRINT,
            pos: [100.5, 64.0, -200.25],
            old: [100.0, 64.0, -200.0],
            rot: [45.0, 10.0],
            game_time: 123_456,
            day_time: 6000,
            game_mode: 1,
            selected: 3,
            state_id: 17,
            carried: Stack {
                item: 2,
                count: 5,
                max_stack: 0,
                components: 0,
            },
            target: Target {
                kind: 1,
                pos: [1, 2, 3],
                face: 5,
                point: [1.5, 2.5, 3.5],
            },
            slots: vec![Stack::EMPTY; 41],
            ..Default::default()
        };
        let mut buf = vec![0u8; 4096];
        assert!(write_snapshot(&mut buf, &s));
        let f64_at = |o: usize| f64::from_le_bytes(buf[o..o + 8].try_into().unwrap());
        let i32_at = |o: usize| i32::from_le_bytes(buf[o..o + 4].try_into().unwrap());
        assert_eq!(f64_at(snap::POS + 16), -200.25);
        assert_eq!(f64_at(snap::OLD), 100.0);
        assert_eq!(
            i64::from_le_bytes(buf[snap::TIME..snap::TIME + 8].try_into().unwrap()),
            123_456
        );
        assert_eq!(i32_at(snap::STATE), 17);
        assert_eq!(i32_at(snap::CARRIED + 4), 5);
        assert_eq!(
            (
                i32_at(snap::HIT),
                i32_at(snap::HIT + 12),
                i32_at(snap::HIT + 16)
            ),
            (1, 3, 5)
        );
        assert_eq!(i32_at(snap::SLOTS), 41);
        assert_eq!(i32_at(snap::SLOTS + 4 + 40 * snap::STACK), -1);
        assert_eq!(snapshot_len(41), 844);
        assert!(!write_snapshot(&mut [0u8; 100], &s));
    }
}
