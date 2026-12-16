//! MiniHUD 0.35.2 chunk overlays, part B: the **slime chunks** overlay (`OverlayRendererSlimeChunks`, `MiscUtils.canSlimeSpawnInChunk`).
//! Reproduce the Java exactly, quirks included (every quirk is written down below and checked by the tests). No rendering: the
//! functions return boxes or vertex lists. (`59a` has the shared wall geometry, region file and random tick overlays.)
//!
//! Source: MiniHUD 0.35.2 for Minecraft 1.21.5, `fi.dy.masa.minihud.renderer.OverlayRendererSlimeChunks`, `util.MiscUtils`, MaLiLib
//! `Color4f` and `RenderUtils.drawBoxAll*`. Every table in the tests was produced by running those classes.
//!
//! # Conventions
//! * `f64` doubles are Java `double`, `f32` is Java `float`; Java `(float) d` is `d as f32`; `(int) d` is `d as i32` for values in
//!   range (truncation towards zero); `Math.floor(d)` then `(int)` is `d.floor() as i32`; `>>` on ints is arithmetic.
//! * `Vec3 = [x, y, z]` doubles. `Pos = (x, y, z)` ints (a `BlockPos`).
//! * `Aabb` is `net.minecraft.world.phys.AABB` (min/max doubles, no normalisation here: all boxes below are built already ordered).
//! * `Color` is MaLiLib `Color4f` (r, g, b, a floats 0..1). `Color::from_argb(v)` is `Color4f.fromColor(int)`:
//!   `r = ((v & 0xFF0000) >>> 16) / 255.0f`, `g = ((v & 0xFF00) >>> 8) / 255.0f`, `b = (v & 0xFF) / 255.0f`,
//!   `a = ((v & 0xFF000000) >>> 24) / 255.0f` (the 255.0f division in f32). `Color::from_rgb_alpha(v, a)` is
//!   `Color4f.fromColor(int, float)`: same r, g, b and the given alpha. `int_value()` is `Color4f.intValue`:
//!   `((int)(a*255.0f) << 24) | ((int)(r*255.0f) << 16) | ((int)(g*255.0f) << 8) | (int)(b*255.0f)` (f32 maths, truncating casts).
//!   The Java constructor turns `-0.0` components into `0.0` and clamps to 0..1 (not needed for the values used here).
//! * A `Vertex` is what `buffer.addVertex(x, y, z).setColor(r, g, b, a)` records: three floats and four colour floats.
//!
//!
//! # Default colour (`Configs.Colors`, ARGB hex)
//! slime chunks `#3020F020` (the functions below take the colour as a parameter).
//! # malilib box primitives used by the slime overlay
//! `box_all_sides_quads(min, max, color)` = `drawBoxAllSidesBatchedQuads`: 24 vertices, the concatenation of
//! * horizontal sides, 16 vertices, written as `n` = min and `x` = max for (X, Y, Z): `nnn, nnx, nxx, nxn,  xnx, xnn, xxn, xxx,
//!   xnn, nnn, nxn, xxn,  nnx, xnx, xxx, nxx`;
//! * top, 4 vertices: `nxx, xxx, xxn, nxn`;
//! * bottom, 4 vertices: `xnx, nnx, nnn, xnn`.
//! `box_all_edges_lines(min, max, color)` = `drawBoxAllEdgesBatchedLines`: 24 vertices (12 lines, pairs):
//! `nnn-nnx, nnx-nxx, nxx-nxn, nxn-nnn, xnx-xnn, xnn-xxn, xxn-xxx, xxx-xnx, xnn-nnn, nxn-xxn, nnx-xnx, xxx-nxx`.
//! All vertices carry the colour's r, g, b, a unchanged.
//!
//! # Slime chunks overlay (`OverlayRendererSlimeChunks`)
//! [`can_slime_spawn_in_chunk`] (`MiscUtils`): `slime_seed = 987234911i64`;
//! `rng_seed = world_seed + (cx*cx*4987142) + (cx*5947611) + ((cz*cz) as i64 * 4392871) + (cz*389711) ^ slime_seed`, evaluated
//! left to right with Java types: `cx*cx*4987142`, `cx*5947611`, `cz*389711` and `cz*cz` are **i32 products that wrap** (then sign-extended to
//! i64 for the additions), `(cz*cz)*4392871L` is an i64 multiplication of the wrapped i32 square, the additions wrap in i64, and the
//! final `^ slime_seed` applies to the whole sum. Then `java.util.Random` seeded with `rng_seed` (`state = (seed ^ 0x5DEECE66D) & (2^48-1)`)
//! and `nextInt(10) == 0`: `next(31)`: `state = (state * 0x5DEECE66D + 0xB) & (2^48-1)`, result `(state >> 17) as i32`; for bound 10 (not a power of
//! two) `bits = next(31); val = bits % 10; while bits - val + 9 < 0 (i32 overflow check) { bits = next(31); val = bits % 10 }` (use wrapping i32 arithmetic).
//! `can_slime_spawn_at(x, z, seed) = can_slime_spawn_in_chunk(x >> 4, z >> 4, seed)`.
//!
//! [`SlimeOverlay`] holds the renderer state. `new()`: `needs_update_flag = true`, `overlay_top_y = 0.0`, `was_seed_known = false`, `seed = -1`,
//! `top_y = 40.0`, empty `slime_chunks`, `has_data_flag = false`, `last_update_pos = (0, 0, 0)`. `reset()`: clears `slime_chunks`, `was_seed_known = false`,
//! `seed = -1`, `top_y = 40.0`, `has_data_flag = false`, `last_update_pos = (0,0,0)` (not `overlay_top_y`, not the update flag).
//! * `calculate_chunks(entity, world_min_y, hud_seed, radius_cfg, render_distance)` (`calculateChunks`): `hud_seed = (known, value)` is
//!   `HudDataManager.isWorldSeedKnown(world)` and `.getWorldSeed(world)` (the value is returned even when not known: it is the stored value).
//!   `center_x = floor(entity.x) as i32 >> 4`, `center_z` likewise; `self.top_y = self.overlay_top_y`; `was_seed_known = known`; `seed = value`;
//!   `has_data_flag = false`; if known: `r = clamp(radius_cfg, -1, 40)`, `r == -1` means `render_distance`; `min_y = world_min_y.unwrap_or(-64)`;
//!   `top = floor(self.top_y) as i32`; for `x_off in -r..=r` (outer), `z_off in -r..=r` (inner): `cx = center_x + x_off`, `cz = center_z + z_off`; if
//!   `can_slime_spawn_in_chunk(cx, cz, seed)`: box = `AABB.encapsulatingFullBlocks(BlockPos(cx<<4, min_y, cz<<4), BlockPos((cx<<4)+15, top, (cz<<4)+15))`, i.e.
//!   `Aabb(cx*16, min(min_y, top), cz*16, cx*16+16, max(min_y, top)+1, cz*16+16)` (the helper orders the two corners per axis, so a `top` below `min_y` swaps the two heights); push it **only if the list does not already contain an equal box**; count it either way;
//!   after the loops `has_data_flag = count > 0`. **The list is never cleared by `calculate_chunks`** (only by `reset`): boxes of earlier positions
//!   or heights stay. `has_data()` = `has_data_flag && !slime_chunks.is_empty()`.
//! * `needs_update(entity, hud_seed)`: `needs_update_flag` -> true; else if `self.top_y != self.overlay_top_y || self.was_seed_known != known ||
//!   self.seed != value` -> true; else `|lx - ex| > 16 || |lz - ez| > 16` with `ex = floor(entity.x)`, `ez = floor(entity.z)` and `(lx, lz)` = `last_update_pos`.
//! * `on_enabled(top_to_player, camera_y, ..)`: `SLIME_CHUNK_TOP_TO_PLAYER` true: if there is a camera entity `overlay_top_y = camera.y` (else unchanged);
//!   false: `overlay_top_y = 40.0`; then `needs_update_flag = true`.
//! * [`slime_quads`]/[`slime_lines`] (the render loops): for each box (in list order) `x1 = (float)(min_x - cam.x)`, `y1`, `z1`, `x2 = (float)(max_x - cam.x)`, ...
//!   quads: `box_all_sides_quads` with the overlay colour; lines: `box_all_edges_lines` with `Color::from_rgb_alpha(color.int_value(), 1.0)`.
//! Config: `slimeChunkOverlayRadius` default `-1` (range -1..40), `slimeChunkTopToPlayer` default true.
//!

#![allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::doc_lazy_continuation
)]

pub type Pos = (i32, i32, i32);
pub type Vec3 = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min_x: f64,
    pub min_y: f64,
    pub min_z: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub max_z: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub fn from_argb(v: i32) -> Color {
        let v = v as u32;
        Color {
            r: ((v >> 16) & 0xff) as f32 / 255.0,
            g: ((v >> 8) & 0xff) as f32 / 255.0,
            b: (v & 0xff) as f32 / 255.0,
            a: ((v >> 24) & 0xff) as f32 / 255.0,
        }
    }
    pub fn from_rgb_alpha(v: i32, a: f32) -> Color {
        let mut color = Self::from_argb(v);
        color.a = a;
        color
    }
    pub fn int_value(&self) -> i32 {
        let a = (self.a * 255.0) as i32;
        let r = (self.r * 255.0) as i32;
        let g = (self.g * 255.0) as i32;
        let b = (self.b * 255.0) as i32;
        (a << 24) | (r << 16) | (g << 8) | b
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub fn box_all_sides_quads(min: [f32; 3], max: [f32; 3], color: Color) -> Vec<Vertex> {
    let [nx, ny, nz] = min;
    let [xx, yy, zz] = max;
    let vertex = |p: [f32; 3]| Vertex {
        x: p[0],
        y: p[1],
        z: p[2],
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a,
    };
    let nnn = [nx, ny, nz];
    let nnx = [nx, ny, zz];
    let nxx = [nx, yy, zz];
    let nxn = [nx, yy, nz];
    let xnx = [xx, ny, zz];
    let xnn = [xx, ny, nz];
    let xxn = [xx, yy, nz];
    let xxx = [xx, yy, zz];
    [
        nnn, nnx, nxx, nxn, xnx, xnn, xxn, xxx, xnn, nnn, nxn, xxn, nnx, xnx, xxx, nxx, nxx, xxx,
        xxn, nxn, xnx, nnx, nnn, xnn,
    ]
    .into_iter()
    .map(vertex)
    .collect()
}

pub fn box_all_edges_lines(min: [f32; 3], max: [f32; 3], color: Color) -> Vec<Vertex> {
    let [nx, ny, nz] = min;
    let [xx, yy, zz] = max;
    let vertex = |p: [f32; 3]| Vertex {
        x: p[0],
        y: p[1],
        z: p[2],
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a,
    };
    let nnn = [nx, ny, nz];
    let nnx = [nx, ny, zz];
    let nxx = [nx, yy, zz];
    let nxn = [nx, yy, nz];
    let xnx = [xx, ny, zz];
    let xnn = [xx, ny, nz];
    let xxn = [xx, yy, nz];
    let xxx = [xx, yy, zz];
    [
        nnn, nnx, nnx, nxx, nxx, nxn, nxn, nnn, xnx, xnn, xnn, xxn, xxn, xxx, xxx, xnx, xnn, nnn,
        nxn, xxn, nnx, xnx, xxx, nxx,
    ]
    .into_iter()
    .map(vertex)
    .collect()
}

pub fn can_slime_spawn_in_chunk(chunk_x: i32, chunk_z: i32, world_seed: i64) -> bool {
    const SLIME_SEED: i64 = 987_234_911;
    let cx_square = chunk_x.wrapping_mul(chunk_x);
    let cz_square = chunk_z.wrapping_mul(chunk_z);
    let rng_seed = world_seed
        .wrapping_add(cx_square.wrapping_mul(4_987_142) as i64)
        .wrapping_add(chunk_x.wrapping_mul(5_947_611) as i64)
        .wrapping_add((cz_square as i64).wrapping_mul(4_392_871))
        .wrapping_add(chunk_z.wrapping_mul(389_711) as i64)
        ^ SLIME_SEED;
    let mut state = ((rng_seed as u64) ^ 0x5deece66d) & ((1u64 << 48) - 1);
    let next31 = |state: &mut u64| -> i32 {
        *state = state.wrapping_mul(0x5deece66d).wrapping_add(0xb) & ((1u64 << 48) - 1);
        (*state >> 17) as i32
    };
    let mut bits = next31(&mut state);
    let mut value = bits % 10;
    while bits.wrapping_sub(value).wrapping_add(9) < 0 {
        bits = next31(&mut state);
        value = bits % 10;
    }
    value == 0
}

pub fn can_slime_spawn_at(x: i32, z: i32, world_seed: i64) -> bool {
    can_slime_spawn_in_chunk(x >> 4, z >> 4, world_seed)
}

pub struct SlimeOverlay {
    pub needs_update_flag: bool,
    pub overlay_top_y: f64,
    pub was_seed_known: bool,
    pub seed: i64,
    pub top_y: f64,
    pub slime_chunks: Vec<Aabb>,
    pub has_data_flag: bool,
    pub last_update_pos: Pos,
}

impl Default for SlimeOverlay {
    fn default() -> Self {
        Self::new()
    }
}
impl SlimeOverlay {
    pub fn new() -> SlimeOverlay {
        SlimeOverlay {
            needs_update_flag: true,
            overlay_top_y: 0.0,
            was_seed_known: false,
            seed: -1,
            top_y: 40.0,
            slime_chunks: Vec::new(),
            has_data_flag: false,
            last_update_pos: (0, 0, 0),
        }
    }
    pub fn reset(&mut self) {
        self.slime_chunks.clear();
        self.was_seed_known = false;
        self.seed = -1;
        self.top_y = 40.0;
        self.has_data_flag = false;
        self.last_update_pos = (0, 0, 0);
    }
    /// `hud_seed` = (`isWorldSeedKnown`, `getWorldSeed`).
    pub fn calculate_chunks(
        &mut self,
        entity: Vec3,
        world_min_y: Option<i32>,
        hud_seed: (bool, i64),
        radius_cfg: i32,
        render_distance: i32,
    ) {
        let center_x = (entity[0].floor() as i32) >> 4;
        let center_z = (entity[2].floor() as i32) >> 4;
        self.top_y = self.overlay_top_y;
        self.was_seed_known = hud_seed.0;
        self.seed = hud_seed.1;
        self.has_data_flag = false;
        let mut count = 0usize;
        if hud_seed.0 {
            let radius = match radius_cfg.clamp(-1, 40) {
                -1 => render_distance,
                r => r,
            };
            let min_y = world_min_y.unwrap_or(-64);
            let top = self.top_y.floor() as i32;
            for x_off in -radius..=radius {
                for z_off in -radius..=radius {
                    let cx = center_x.wrapping_add(x_off);
                    let cz = center_z.wrapping_add(z_off);
                    if can_slime_spawn_in_chunk(cx, cz, hud_seed.1) {
                        let bx = cx.wrapping_shl(4) as f64;
                        let bz = cz.wrapping_shl(4) as f64;
                        let lo_y = min_y.min(top) as f64;
                        let hi_y = min_y.max(top) as f64 + 1.0;
                        let bbox = Aabb {
                            min_x: bx,
                            min_y: lo_y,
                            min_z: bz,
                            max_x: bx + 16.0,
                            max_y: hi_y,
                            max_z: bz + 16.0,
                        };
                        if !self.slime_chunks.contains(&bbox) {
                            self.slime_chunks.push(bbox);
                        }
                        count += 1;
                    }
                }
            }
        }
        self.has_data_flag = count > 0;
    }
    pub fn has_data(&self) -> bool {
        self.has_data_flag && !self.slime_chunks.is_empty()
    }
    pub fn needs_update(&self, entity: Vec3, hud_seed: (bool, i64)) -> bool {
        if self.needs_update_flag {
            return true;
        }
        if self.top_y != self.overlay_top_y
            || self.was_seed_known != hud_seed.0
            || self.seed != hud_seed.1
        {
            return true;
        }
        let ex = entity[0].floor() as i32;
        let ez = entity[2].floor() as i32;
        let dx = self.last_update_pos.0.wrapping_sub(ex).wrapping_abs();
        let dz = self.last_update_pos.2.wrapping_sub(ez).wrapping_abs();
        dx > 16 || dz > 16
    }
    pub fn on_enabled(&mut self, top_to_player: bool, camera_y: Option<f64>) {
        if top_to_player {
            if let Some(y) = camera_y {
                self.overlay_top_y = y;
            }
        } else {
            self.overlay_top_y = 40.0;
        }
        self.needs_update_flag = true;
    }
}

pub fn slime_quads(boxes: &[Aabb], cam: Vec3, color: Color) -> Vec<Vertex> {
    let mut vertices = Vec::with_capacity(boxes.len() * 24);
    for b in boxes {
        let min = [
            (b.min_x - cam[0]) as f32,
            (b.min_y - cam[1]) as f32,
            (b.min_z - cam[2]) as f32,
        ];
        let max = [
            (b.max_x - cam[0]) as f32,
            (b.max_y - cam[1]) as f32,
            (b.max_z - cam[2]) as f32,
        ];
        vertices.extend(box_all_sides_quads(min, max, color));
    }
    vertices
}

pub fn slime_lines(boxes: &[Aabb], cam: Vec3, color: Color) -> Vec<Vertex> {
    let line_color = Color::from_rgb_alpha(color.int_value(), 1.0);
    let mut vertices = Vec::with_capacity(boxes.len() * 24);
    for b in boxes {
        let min = [
            (b.min_x - cam[0]) as f32,
            (b.min_y - cam[1]) as f32,
            (b.min_z - cam[2]) as f32,
        ];
        let max = [
            (b.max_x - cam[0]) as f32,
            (b.max_y - cam[1]) as f32,
            (b.max_z - cam[2]) as f32,
        ];
        vertices.extend(box_all_edges_lines(min, max, line_color));
    }
    vertices
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- recorded from MiniHUD 0.35.2 (oracle-mods/src/Oracle59.java: the real RenderUtils / MiscUtils / overlay classes on vanilla 1.21.5 with a fake client) ----
    // Text formats used below:
    //  * a double or float is printed in its shortest decimal form without exponent and without a trailing ".0" (`1` for 1.0, `-0` for negative zero);
    //  * a box is `min_x,min_y,min_z,max_x,max_y,max_z`, a list of boxes is joined with ` ; `;
    //  * a vertex list summary is `n=<count> h=<FNV-1a 64 over the 4 little-endian bytes of the bit pattern of x,y,z,r,g,b,a of each vertex, 16 hex digits>`,
    //    and for 4 or fewer vertices it is followed by ` [x,y,z,r,g,b,a]` per vertex.

    /// (name, ARGB hex of `Color4f.intValue`, colour floats)
    const COLORS: &[(&str, &str, Color)] = &[
        (
            "region",
            "#30FF8019",
            Color {
                r: 1.0,
                g: 0.5019608,
                b: 0.09803922,
                a: 0.1882353,
            },
        ),
        (
            "slime",
            "#3020F020",
            Color {
                r: 0.1254902,
                g: 0.9411765,
                b: 0.1254902,
                a: 0.1882353,
            },
        ),
        (
            "spawn_player_entity",
            "#302050D0",
            Color {
                r: 0.1254902,
                g: 0.3137255,
                b: 0.8156863,
                a: 0.1882353,
            },
        ),
        (
            "spawn_player_redstone",
            "#30F8D641",
            Color {
                r: 0.972549,
                g: 0.8392157,
                b: 0.25490198,
                a: 0.1882353,
            },
        ),
        (
            "spawn_player_lazy",
            "#30D030D0",
            Color {
                r: 0.8156863,
                g: 0.1882353,
                b: 0.8156863,
                a: 0.1882353,
            },
        ),
        (
            "spawn_player_outer",
            "#306900D2",
            Color {
                r: 0.4117647,
                g: 0.0,
                b: 0.8235294,
                a: 0.1882353,
            },
        ),
        (
            "spawn_real_entity",
            "#3030FF20",
            Color {
                r: 0.1882353,
                g: 1.0,
                b: 0.1254902,
                a: 0.1882353,
            },
        ),
        (
            "spawn_real_redstone",
            "#30F8D641",
            Color {
                r: 0.972549,
                g: 0.8392157,
                b: 0.25490198,
                a: 0.1882353,
            },
        ),
        (
            "spawn_real_lazy",
            "#30FF3020",
            Color {
                r: 1.0,
                g: 0.1882353,
                b: 0.1254902,
                a: 0.1882353,
            },
        ),
        (
            "spawn_real_outer",
            "#309D581A",
            Color {
                r: 0.6156863,
                g: 0.34509805,
                b: 0.101960786,
                a: 0.1882353,
            },
        ),
        (
            "random_fixed",
            "#30F9F225",
            Color {
                r: 0.9764706,
                g: 0.9490196,
                b: 0.14509805,
                a: 0.1882353,
            },
        ),
        (
            "random_player",
            "#3030FE73",
            Color {
                r: 0.1882353,
                g: 0.99607843,
                b: 0.4509804,
                a: 0.1882353,
            },
        ),
        (
            "columns",
            "#A0FF00FF",
            Color {
                r: 1.0,
                g: 0.0,
                b: 1.0,
                a: 0.627451,
            },
        ),
        (
            "block_grid",
            "#80FFFFFF",
            Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.5019608,
            },
        ),
    ];

    /// (ARGB int, colour)
    const ARGB: &[(i32, Color)] = &[
        (
            822050841i32,
            Color {
                r: 1.0,
                g: 0.5019608,
                b: 0.09803922,
                a: 0.1882353,
            },
        ),
        (
            -1i32,
            Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        ),
        (
            0i32,
            Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            },
        ),
        (
            -2146426832i32,
            Color {
                r: 0.0627451,
                g: 0.1254902,
                b: 0.1882353,
                a: 0.5019608,
            },
        ),
        (
            2139128194i32,
            Color {
                r: 0.5019608,
                g: 0.5058824,
                b: 0.50980395,
                a: 0.49803922,
            },
        ),
        (
            16909060i32,
            Color {
                r: 0.007843138,
                g: 0.011764706,
                b: 0.015686275,
                a: 0.003921569,
            },
        ),
        (
            -1593900801i32,
            Color {
                r: 1.0,
                g: 0.0,
                b: 1.0,
                a: 0.627451,
            },
        ),
    ];

    /// (ARGB int, `Color4f.fromColor(v).intValue`, `Color4f.fromColor(intValue, 1.0f)`)
    const INT_VALUE: &[(i32, i32, Color)] = &[
        (
            298377864i32,
            298377864i32,
            Color {
                r: 0.78431374,
                g: 0.8862745,
                b: 0.53333336,
                a: 1.0,
            },
        ),
        (
            -1927440549i32,
            -1927440549i32,
            Color {
                r: 0.11372549,
                g: 0.5921569,
                b: 0.35686275,
                a: 1.0,
            },
        ),
        (
            -1991426250i32,
            -1991426250i32,
            Color {
                r: 0.3019608,
                g: 0.24705882,
                b: 0.21176471,
                a: 1.0,
            },
        ),
        (
            1615913547i32,
            1615913547i32,
            Color {
                r: 0.3137255,
                g: 0.8862745,
                b: 0.29411766,
                a: 1.0,
            },
        ),
        (
            517650573i32,
            517650573i32,
            Color {
                r: 0.85490197,
                g: 0.72156864,
                b: 0.5529412,
                a: 1.0,
            },
        ),
        (
            -603955596i32,
            -603955596i32,
            Color {
                r: 0.0,
                g: 0.36862746,
                b: 0.45490196,
                a: 1.0,
            },
        ),
        (
            -88108136i32,
            -88108136i32,
            Color {
                r: 0.7490196,
                g: 0.5764706,
                b: 0.59607846,
                a: 1.0,
            },
        ),
        (
            49427045i32,
            49427045i32,
            Color {
                r: 0.9490196,
                g: 0.19607843,
                b: 0.39607844,
                a: 1.0,
            },
        ),
    ];

    /// (world seed, first chunk x, first chunk z, width, height, bits) - bits are `1`/`0` for `can_slime_spawn_in_chunk`, rows by z then x; or `count=N` of spawn chunks in the area
    const SLIME_SEED: &[(i64, i32, i32, i32, i32, &str)] = &[
        (
            0i64,
            -6,
            -6,
            16,
            16,
            "0000000000000001000000000000010000000000000001000000000110010000000000000000001000000000000010000000100000000000000000000000010000000000101000000000000000000000000000001000000001000000000000000000010000000000000000000000000100100000010000000000000000000000",
        ),
        (
            1i64,
            -6,
            -6,
            16,
            16,
            "0000000000000100000000000000000000010000000010000001000000010000000000000000000000000000100100000001000000000000001000000000000000001000000100001000001000000000000010000100000100000000000100000010100100100100000000100001000000000000000000000000100000000001",
        ),
        (
            -1i64,
            -6,
            -6,
            16,
            16,
            "0100000000100000001011010100000000000000000000000010001010001000000000000010000010010000000000010100000000010000000000000000000000000001000000000000010000000000000000000000000000000000001000000000000000000000000000000000001000000000000000000000001010000100",
        ),
        (
            12345i64,
            -6,
            -6,
            16,
            16,
            "0000001000100000000000000010000000001000000000100000000000110000000000100000100000000000000000000010000001000011000010000010000001000100000000000000000000000000000010000000000000000000010000010000000000000000000100100000100000000000000000000000001000000000",
        ),
        (
            987234911i64,
            -6,
            -6,
            16,
            16,
            "0010010010100010001000000000000000000000000001000000000000000001010000010000000000000000000010000010001000000000000000000000000001000000100001000000100000000000010001000001010000000000001000000000000100000000000000010000000000000000000001000100000000000000",
        ),
        (
            9223372036854775807i64,
            -6,
            -6,
            16,
            16,
            "0100000000100000001011010100000000000000000000000010001010001000000000000010000010010000000000010100000000010000000000000000000000000001000000000000010000000000000000000000000000000000001000000000000000000000000000000000001000000000000000000000001010000100",
        ),
        (
            -9223372036854775808i64,
            -6,
            -6,
            16,
            16,
            "0000000000000001000000000000010000000000000001000000000110010000000000000000001000000000000010000000100000000000000000000000010000000000101000000000000000000000000000001000000001000000000000000000010000000000000000000000000100100000010000000000000000000000",
        ),
        (
            -8830433982847389567i64,
            -6,
            -6,
            16,
            16,
            "0011010000000000000000000000000001000010100000000000000000000000000100000000000100000000100000000000000000000000000000100100000100000000010000100000000000110000000000000100000000000000000000100100000000000000000000001000000100000100000000010011000000001000",
        ),
        (
            4000000000i64,
            -6,
            -6,
            16,
            16,
            "0000000000000000000000000000000011010000000110100000000010000000100000101000000000000000011000000000000000000000000010000000100000000000000000000000000000011000000000000000000000000000000010110000000000100000000000000000000000000110000000000000000000010000",
        ),
        (0i64, 0, 0, 1, 1, "0"),
        (123456789i64, 0, 0, 1, 1, "0"),
        (-42i64, 0, 0, 1, 1, "0"),
        (0i64, 46341, 7, 1, 1, "0"),
        (123456789i64, 46341, 7, 1, 1, "1"),
        (-42i64, 46341, 7, 1, 1, "0"),
        (0i64, -46341, 7, 1, 1, "0"),
        (123456789i64, -46341, 7, 1, 1, "0"),
        (-42i64, -46341, 7, 1, 1, "0"),
        (0i64, 100000, 100000, 1, 1, "0"),
        (123456789i64, 100000, 100000, 1, 1, "0"),
        (-42i64, 100000, 100000, 1, 1, "1"),
        (0i64, -1875000, 1875000, 1, 1, "1"),
        (123456789i64, -1875000, 1875000, 1, 1, "0"),
        (-42i64, -1875000, 1875000, 1, 1, "0"),
        (0i64, 1875000, -1875000, 1, 1, "0"),
        (123456789i64, 1875000, -1875000, 1, 1, "0"),
        (-42i64, 1875000, -1875000, 1, 1, "0"),
        (0i64, 2147483, 5, 1, 1, "0"),
        (123456789i64, 2147483, 5, 1, 1, "0"),
        (-42i64, 2147483, 5, 1, 1, "0"),
        (0i64, 5, 2147483, 1, 1, "1"),
        (123456789i64, 5, 2147483, 1, 1, "0"),
        (-42i64, 5, 2147483, 1, 1, "0"),
        (0i64, -2147483, -2147483, 1, 1, "1"),
        (123456789i64, -2147483, -2147483, 1, 1, "0"),
        (-42i64, -2147483, -2147483, 1, 1, "0"),
        (2024i64, -100, -100, 200, 200, "count=4055"),
    ];

    const SLIME_AT: &[(i32, i32, i64, bool)] = &[
        (0, 0, 12345i64, false),
        (15, 15, 12345i64, false),
        (16, 0, 12345i64, false),
        (-1, -1, 12345i64, false),
        (-16, -17, 12345i64, false),
        (255, -256, 12345i64, false),
        (1000, 1000, 12345i64, false),
    ];

    /// (entity x, y, z, world min y, hud seed (known, stored value), radius config, render distance, overlay top y, summary) on a freshly reset overlay.
    /// Summary: `n=.. hasData=<has_data_flag> known=.. seed=.. topY=<top_y> | ` then the boxes (n <= 6) or `first <box> last <box> h=<FNV-1a 64 over the bytes of the boxes text joined with " ; ">`.
    const SLIME_CALC: &[(f64, f64, f64, Option<i32>, (bool, i64), i32, i32, f64, &str)] = &[
        (
            10.5,
            64.0,
            -20.5,
            Some(-64),
            (true, 12345i64),
            2,
            8,
            40.0,
            "n=2 hasData=true known=true seed=12345 topY=40 | -32,-64,-64,-16,41,-48 ; 0,-64,-32,16,41,-16",
        ),
        (
            0.0,
            64.0,
            0.0,
            Some(-64),
            (true, 12345i64),
            3,
            8,
            40.0,
            "n=4 hasData=true known=true seed=12345 topY=40 | -32,-64,16,-16,41,32 ; -16,-64,32,0,41,48 ; 0,-64,-32,16,41,-16 ; 48,-64,0,64,41,16",
        ),
        (
            -17.5,
            64.0,
            33.2,
            Some(0),
            (true, 987i64),
            4,
            8,
            63.9,
            "n=8 hasData=true known=true seed=987 topY=63.9 | first -96,0,48,-80,64,64 last 16,0,64,32,64,80 h=9dc10141e906f2b7",
        ),
        (
            -17.5,
            64.0,
            33.2,
            Some(0),
            (true, 987i64),
            -1,
            3,
            63.9,
            "n=5 hasData=true known=true seed=987 topY=63.9 | -48,0,48,-32,64,64 ; -32,0,16,-16,64,32 ; 0,0,80,16,64,96 ; 16,0,48,32,64,64 ; 16,0,64,32,64,80",
        ),
        (
            100.0,
            64.0,
            100.0,
            None,
            (true, 555i64),
            2,
            8,
            -70.5,
            "n=3 hasData=true known=true seed=555 topY=-70.5 | 80,-71,80,96,-63,96 ; 80,-71,128,96,-63,144 ; 96,-71,96,112,-63,112",
        ),
        (
            100.0,
            64.0,
            100.0,
            Some(-64),
            (true, 555i64),
            0,
            8,
            100.5,
            "n=1 hasData=true known=true seed=555 topY=100.5 | 96,-64,96,112,101,112",
        ),
        (
            100.0,
            64.0,
            100.0,
            Some(-64),
            (true, 555i64),
            99,
            2,
            100.5,
            "n=624 hasData=true known=true seed=555 topY=100.5 | first -544,-64,-544,-528,101,-528 last 736,-64,256,752,101,272 h=3218c096297051c2",
        ),
        (
            100.0,
            64.0,
            100.0,
            Some(-64),
            (true, 555i64),
            -5,
            2,
            100.5,
            "n=3 hasData=true known=true seed=555 topY=100.5 | 80,-64,80,96,101,96 ; 80,-64,128,96,101,144 ; 96,-64,96,112,101,112",
        ),
        (
            -3000.7,
            64.0,
            4000.1,
            Some(-64),
            (true, -777i64),
            5,
            8,
            319.99,
            "n=13 hasData=true known=true seed=-777 topY=319.99 | first -3088,-64,3984,-3072,320,4000 last -2928,-64,3936,-2912,320,3952 h=7e52996d27f83dda",
        ),
        (
            0.0,
            64.0,
            0.0,
            Some(-64),
            (false, 0i64),
            2,
            8,
            40.0,
            "n=0 hasData=false known=false seed=0 topY=40 | ",
        ),
        (
            0.0,
            64.0,
            0.0,
            Some(-64),
            (false, 4242i64),
            2,
            8,
            40.0,
            "n=0 hasData=false known=false seed=4242 topY=40 | ",
        ),
        (
            0.0,
            64.0,
            0.0,
            Some(0),
            (true, 0i64),
            2,
            8,
            40.0,
            "n=2 hasData=true known=true seed=0 topY=40 | -32,0,0,-16,41,16 ; 32,0,32,48,41,48",
        ),
    ];

    /// sequences of `calculate_chunks` on ONE overlay without reset: (entity x, z, world min y, hud seed, radius, render distance, overlay top y, summary)
    /// Summary: `n=.. hasData()=<has_data()> known=.. seed=.. topY=.. h=<FNV hash of the whole boxes text>`.
    const SLIME_SEQ: &[&[(f64, f64, Option<i32>, (bool, i64), i32, i32, f64, &str)]] = &[
        &[
            (
                0.5,
                0.5,
                Some(-64),
                (true, 777i64),
                2,
                8,
                40.0,
                "n=1 hasData()=true known=true seed=777 topY=40 h=f7b4c9500cfd022b",
            ),
            (
                0.5,
                0.5,
                Some(-64),
                (true, 777i64),
                2,
                8,
                40.0,
                "n=1 hasData()=true known=true seed=777 topY=40 h=f7b4c9500cfd022b",
            ),
            (
                0.5,
                0.5,
                Some(-64),
                (true, 777i64),
                2,
                8,
                80.25,
                "n=2 hasData()=true known=true seed=777 topY=80.25 h=3cc74d6c5fd83b4c",
            ),
            (
                64.5,
                0.5,
                Some(-64),
                (true, 777i64),
                2,
                8,
                80.25,
                "n=6 hasData()=true known=true seed=777 topY=80.25 h=df4ed36ebfa23032",
            ),
            (
                64.5,
                0.5,
                Some(-64),
                (false, 99i64),
                2,
                8,
                80.25,
                "n=6 hasData()=false known=false seed=99 topY=80.25 h=df4ed36ebfa23032",
            ),
            (
                64.5,
                0.5,
                Some(-64),
                (true, 778i64),
                2,
                8,
                80.25,
                "n=9 hasData()=true known=true seed=778 topY=80.25 h=456785121e81c83e",
            ),
        ],
        &[
            (
                300.5,
                -90.5,
                Some(0),
                (true, 31337i64),
                3,
                8,
                63.0,
                "n=2 hasData()=true known=true seed=31337 topY=63 h=25263b7db1e8c054",
            ),
            (
                310.5,
                -90.5,
                Some(0),
                (true, 31337i64),
                3,
                8,
                63.0,
                "n=2 hasData()=true known=true seed=31337 topY=63 h=25263b7db1e8c054",
            ),
            (
                310.5,
                -90.5,
                Some(0),
                (true, 31337i64),
                3,
                8,
                64.5,
                "n=3 hasData()=true known=true seed=31337 topY=64.5 h=c94dd453bda83c2c",
            ),
            (
                -5.0,
                -5.0,
                Some(0),
                (true, 31337i64),
                -1,
                4,
                64.5,
                "n=12 hasData()=true known=true seed=31337 topY=64.5 h=5d6d6bb43be2398a",
            ),
        ],
    ];

    /// (needs update flag, top_y field, overlay_top_y, was_seed_known, seed field, hud seed value (known), entity x, entity z, last update pos, result)
    const SLIME_UPDATE: &[(bool, f64, f64, bool, i64, i64, f64, f64, Pos, bool)] = &[
        (
            true,
            40.0,
            40.0,
            true,
            12345i64,
            12345i64,
            0.0,
            0.0,
            (0, 0, 0),
            true,
        ),
        (
            false,
            40.0,
            40.0,
            true,
            12345i64,
            12345i64,
            0.0,
            0.0,
            (0, 0, 0),
            false,
        ),
        (
            false,
            40.0,
            41.0,
            true,
            12345i64,
            12345i64,
            0.0,
            0.0,
            (0, 0, 0),
            true,
        ),
        (
            false,
            40.0,
            40.0,
            false,
            12345i64,
            12345i64,
            0.0,
            0.0,
            (0, 0, 0),
            true,
        ),
        (
            false,
            40.0,
            40.0,
            true,
            999i64,
            12345i64,
            0.0,
            0.0,
            (0, 0, 0),
            true,
        ),
        (
            false,
            40.0,
            40.0,
            true,
            12345i64,
            12345i64,
            16.0,
            0.0,
            (0, 0, 0),
            false,
        ),
        (
            false,
            40.0,
            40.0,
            true,
            12345i64,
            12345i64,
            17.0,
            0.0,
            (0, 0, 0),
            true,
        ),
        (
            false,
            40.0,
            40.0,
            true,
            12345i64,
            12345i64,
            0.0,
            -16.9,
            (0, 0, 0),
            true,
        ),
        (
            false,
            40.0,
            40.0,
            true,
            12345i64,
            12345i64,
            0.0,
            -17.0,
            (0, 0, 0),
            true,
        ),
        (
            false,
            40.0,
            40.0,
            true,
            12345i64,
            12345i64,
            -0.5,
            0.0,
            (0, 0, 0),
            false,
        ),
        (
            false,
            40.0,
            40.0,
            true,
            12345i64,
            12345i64,
            -1.5,
            0.0,
            (-17, 0, 0),
            false,
        ),
    ];

    /// (top to player config, camera entity y, overlay_top_y after `on_enabled` when it started at 1234.5)
    const SLIME_ENABLE: &[(bool, Option<f64>, f64)] = &[
        (true, None, 1234.5),
        (true, Some(71.25), 71.25),
        (true, Some(-3.5), -3.5),
        (false, None, 40.0),
        (false, Some(71.25), 40.0),
        (false, Some(-3.5), 40.0),
    ];

    /// (boxes, camera, quads summary, lines summary); colour `#3020F020`
    const SLIME_DRAW: &[(&str, [f64; 3], &str, &str)] = &[
        (
            "0,-64,0,16,41,16 ; -32,-64,48,-16,41,64 ; 160,-64,-80,176,70.5,-64",
            [0.0, 0.0, 0.0],
            "n=72 h=f3d1b516e501d475",
            "n=72 h=7730bb925b6b2665",
        ),
        (
            "0,-64,0,16,41,16 ; -32,-64,48,-16,41,64 ; 160,-64,-80,176,70.5,-64",
            [10.5, 64.25, -20.5],
            "n=72 h=15cb425184553285",
            "n=72 h=4bc9fa9b4502202d",
        ),
    ];

    fn f(x: f64) -> String {
        if x == 0.0 && x.is_sign_negative() {
            "-0".to_string()
        } else {
            format!("{}", x)
        }
    }

    fn f32s(x: f32) -> String {
        if x == 0.0 && x.is_sign_negative() {
            "-0".to_string()
        } else {
            format!("{}", x)
        }
    }

    fn box_text(b: &Aabb) -> String {
        format!(
            "{},{},{},{},{},{}",
            f(b.min_x),
            f(b.min_y),
            f(b.min_z),
            f(b.max_x),
            f(b.max_y),
            f(b.max_z)
        )
    }

    fn boxes_text(l: &[Aabb]) -> String {
        l.iter().map(box_text).collect::<Vec<_>>().join(" ; ")
    }

    fn parse_box(s: &str) -> Aabb {
        let v: Vec<f64> = s.split(',').map(|x| x.parse().unwrap()).collect();
        Aabb {
            min_x: v[0],
            min_y: v[1],
            min_z: v[2],
            max_x: v[3],
            max_y: v[4],
            max_z: v[5],
        }
    }

    fn parse_boxes(s: &str) -> Vec<Aabb> {
        s.split(" ; ").map(parse_box).collect()
    }

    fn fnv_bytes(h: u64, bytes: &[u8]) -> u64 {
        let mut h = h;
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h
    }

    const FNV_START: u64 = 0xcbf29ce484222325;

    fn vsum(v: &[Vertex]) -> String {
        let mut h = FNV_START;
        for t in v {
            for x in [t.x, t.y, t.z, t.r, t.g, t.b, t.a] {
                h = fnv_bytes(h, &x.to_bits().to_le_bytes());
            }
        }
        let mut s = format!("n={} h={:016x}", v.len(), h);
        if v.len() <= 4 {
            for t in v {
                s.push_str(&format!(
                    " [{},{},{},{},{},{},{}]",
                    f32s(t.x),
                    f32s(t.y),
                    f32s(t.z),
                    f32s(t.r),
                    f32s(t.g),
                    f32s(t.b),
                    f32s(t.a)
                ));
            }
        }
        s
    }

    fn hex_argb(s: &str) -> i32 {
        u32::from_str_radix(&s[1..], 16).unwrap() as i32
    }

    fn big_summary(l: &[Aabb]) -> String {
        if l.len() <= 6 {
            boxes_text(l)
        } else {
            format!(
                "first {} last {} h={:016x}",
                box_text(&l[0]),
                box_text(&l[l.len() - 1]),
                fnv_bytes(FNV_START, boxes_text(l).as_bytes())
            )
        }
    }

    #[test]
    fn colors() {
        for &(name, hex, c) in COLORS {
            let got = Color::from_argb(hex_argb(hex));
            assert_eq!(got, c, "{name}");
            assert_eq!(
                format!("#{:08X}", got.int_value() as u32),
                hex,
                "{name} int value"
            );
        }
        for &(v, c) in ARGB {
            assert_eq!(Color::from_argb(v), c, "{v}");
        }
        for &(v, iv, c) in INT_VALUE {
            assert_eq!(Color::from_argb(v).int_value(), iv, "{v}");
            assert_eq!(Color::from_rgb_alpha(iv, 1.0), c, "{v}");
        }
    }

    #[test]
    fn slime_seed_formula() {
        for &(seed, x0, z0, w, h, exp) in SLIME_SEED {
            if let Some(n) = exp.strip_prefix("count=") {
                let mut count = 0;
                for cz in z0..z0 + h {
                    for cx in x0..x0 + w {
                        if can_slime_spawn_in_chunk(cx, cz, seed) {
                            count += 1;
                        }
                    }
                }
                assert_eq!(count.to_string(), n, "seed {seed}");
            } else {
                let mut bits = String::new();
                for cz in z0..z0 + h {
                    for cx in x0..x0 + w {
                        bits.push(if can_slime_spawn_in_chunk(cx, cz, seed) {
                            '1'
                        } else {
                            '0'
                        });
                    }
                }
                assert_eq!(bits, exp, "seed {seed} area {x0},{z0} {w}x{h}");
            }
        }
        for &(x, z, seed, exp) in SLIME_AT {
            assert_eq!(can_slime_spawn_at(x, z, seed), exp, "at {x},{z}");
        }
    }

    #[test]
    fn slime_overlay_calculate() {
        for (i, &(x, y, z, min_y, seed, radius, rd, top, exp)) in SLIME_CALC.iter().enumerate() {
            let mut o = SlimeOverlay::new();
            o.reset();
            o.overlay_top_y = top;
            o.calculate_chunks([x, y, z], min_y, seed, radius, rd);
            let got = format!(
                "n={} hasData={} known={} seed={} topY={} | {}",
                o.slime_chunks.len(),
                o.has_data_flag,
                o.was_seed_known,
                o.seed,
                f(o.top_y),
                big_summary(&o.slime_chunks)
            );
            assert_eq!(got, exp, "case {i}");
        }
        for (s, seq) in SLIME_SEQ.iter().enumerate() {
            let mut o = SlimeOverlay::new();
            o.reset();
            for (i, &(x, z, min_y, seed, radius, rd, top, exp)) in seq.iter().enumerate() {
                o.overlay_top_y = top;
                o.calculate_chunks([x, 64.0, z], min_y, seed, radius, rd);
                let got = format!(
                    "n={} hasData()={} known={} seed={} topY={} h={:016x}",
                    o.slime_chunks.len(),
                    o.has_data(),
                    o.was_seed_known,
                    o.seed,
                    f(o.top_y),
                    fnv_bytes(FNV_START, boxes_text(&o.slime_chunks).as_bytes())
                );
                assert_eq!(got, exp, "sequence {s} step {i}");
            }
        }
    }

    #[test]
    fn slime_overlay_state() {
        for (i, &(flag, top_y, overlay_top, known, seed, hud, ex, ez, last, exp)) in
            SLIME_UPDATE.iter().enumerate()
        {
            let mut o = SlimeOverlay::new();
            o.needs_update_flag = flag;
            o.top_y = top_y;
            o.overlay_top_y = overlay_top;
            o.was_seed_known = known;
            o.seed = seed;
            o.last_update_pos = last;
            assert_eq!(
                o.needs_update([ex, 64.0, ez], (true, hud)),
                exp,
                "update case {i}"
            );
        }
        for &(tp, cam, exp) in SLIME_ENABLE {
            let mut o = SlimeOverlay::new();
            o.needs_update_flag = false;
            o.overlay_top_y = 1234.5;
            o.on_enabled(tp, cam);
            assert_eq!(f(o.overlay_top_y), f(exp), "enable {tp} {cam:?}");
            assert!(o.needs_update_flag);
        }
        let color = Color::from_argb(0x3020F020);
        for &(bx, cam, quads, lines) in SLIME_DRAW {
            let b = parse_boxes(bx);
            assert_eq!(vsum(&slime_quads(&b, cam, color)), quads);
            assert_eq!(vsum(&slime_lines(&b, cam, color)), lines);
        }
    }
}
