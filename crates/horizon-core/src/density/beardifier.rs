//! Structure terrain adaptation from ordered rigid pieces and jigsaw junctions.
//! Discovery/filtering of live structure starts is a separate world subsystem.
use super::{DensitySampler, SampleError, SamplerContext, check_buffer, visit};
use crate::noise::DensityVolume;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StructureBounds {
    minimum: [i32; 3],
    maximum: [i32; 3],
}
impl StructureBounds {
    /// Already normalized inclusive bounds. Invalid inputs are rejected rather
    /// than invoking vanilla's development-mode logging/repair path.
    pub fn new(minimum: [i32; 3], maximum: [i32; 3]) -> Option<Self> {
        (0..3)
            .all(|axis| minimum[axis] <= maximum[axis])
            .then_some(Self { minimum, maximum })
    }
    pub fn minimum(self) -> [i32; 3] {
        self.minimum
    }
    pub fn maximum(self) -> [i32; 3] {
        self.maximum
    }
    pub fn contains(self, position: [i32; 3]) -> bool {
        (0..3).all(|i| position[i] >= self.minimum[i] && position[i] <= self.maximum[i])
    }
    fn intersects(self, minimum: [i32; 3], maximum: [i32; 3]) -> bool {
        (0..3).all(|i| self.maximum[i] >= minimum[i] && self.minimum[i] <= maximum[i])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainAdjustment {
    None,
    Bury,
    BeardThin,
    BeardBox,
    Encapsulate,
}
#[derive(Clone, Copy, Debug)]
pub struct RigidPiece {
    pub bounds: StructureBounds,
    pub adjustment: TerrainAdjustment,
    pub ground_level_delta: i32,
}
#[derive(Clone, Copy, Debug)]
pub struct JigsawJunction {
    pub source_x: i32,
    pub source_ground_y: i32,
    pub source_z: i32,
}

/// A structure library's terrain kernel: YUNG's API's and MoogsStructureLib's
/// enhanced terrain adaptation (EnhancedTerrainAdaptation.computeDensityFactor).
/// Like vanilla's beard, but with its own size and falloff, and an action
/// above the piece's floor and one below it: bury adds terrain, carve takes
/// it away.
#[derive(Debug)]
pub struct TerrainKernel {
    size: i32,
    /// Density sign above the floor and below it: 1 buries, -1 carves, 0 none.
    top: i32,
    bottom: i32,
    weights: Vec<f32>,
}
impl TerrainKernel {
    /// A kernel `size` blocks across whose weights fall off as
    /// e^(-d²/`distance`). Size 0 is the libraries' NONE: no density.
    pub fn new(size: i32, distance: i32, top: i32, bottom: i32) -> Self {
        let size = size.max(0);
        let radius = size / 2;
        let mut weights = vec![0.; (size as usize).pow(3)];
        for x in 0..size {
            for y in 0..size {
                for z in 0..size {
                    let (kx, ky, kz) = (
                        f64::from(x - radius),
                        f64::from(y - radius) + 0.5,
                        f64::from(z - radius),
                    );
                    let squared = kx * kx + ky * ky + kz * kz;
                    weights[((z * size + x) * size + y) as usize] =
                        crate::jmath::pow(std::f64::consts::E, -squared / f64::from(distance))
                            as f32;
                }
            }
        }
        Self {
            size,
            top,
            bottom,
            weights,
        }
    }
    pub fn radius(&self) -> i32 {
        self.size / 2
    }
    /// The libraries' NONE: no kernel at all.
    pub fn is_none(&self) -> bool {
        self.size == 0
    }
    /// The density at (`dx`, `dy`, `dz`) from the nearest point of a piece
    /// (or a junction), `floor` blocks above the piece's floor.
    fn factor(&self, dx: i32, dy: i32, dz: i32, floor: i32) -> f64 {
        let radius = self.radius();
        let k = [dx, dy, dz].map(|v| v.wrapping_add(radius));
        if k.iter().any(|v| !(0..self.size).contains(v)) {
            return 0.;
        }
        let weight = self.weights[((k[2] * self.size + k[0]) * self.size + k[1]) as usize];
        let floor = f64::from(floor) + 0.5;
        let squared = f64::from(dx) * f64::from(dx) + floor * floor + f64::from(dz) * f64::from(dz);
        // Mth.invSqrt(double): 1 / sqrt, not vanilla beard's fast estimate.
        let multiplier = (floor * (1. / (squared / 2.).sqrt()) / 2.).abs();
        let sign = if floor > 0. { self.top } else { self.bottom };
        multiplier * f64::from(weight) * f64::from(sign)
    }
}
/// A rigid piece's box under a terrain kernel (already moved, padded or cut
/// to a band as the piece's adaptation says).
#[derive(Clone, Debug)]
pub struct KernelPiece {
    pub bounds: StructureBounds,
    pub kernel: Arc<TerrainKernel>,
}
/// A jigsaw junction under a terrain kernel; `source` holds the ground
/// height with the adaptation's offset.
#[derive(Clone, Debug)]
pub struct KernelJunction {
    pub source: [i32; 3],
    pub kernel: Arc<TerrainKernel>,
}

#[derive(Clone, Debug, Default)]
pub struct Beardifier {
    pieces: Vec<RigidPiece>,
    junctions: Vec<JigsawJunction>,
    kernel_pieces: Vec<KernelPiece>,
    kernel_junctions: Vec<KernelJunction>,
    affected: Option<StructureBounds>,
}
impl Beardifier {
    /// Matches the 1.21.5 runtime constructor, which has no affected-bounds
    /// field and evaluates every supplied piece and junction. `None` is
    /// therefore unbounded. `Some(bounds)` is an optional optimization
    /// envelope used by chunk terrain generation: the caller must ensure the
    /// box covers every position where a piece, junction or kernel can
    /// contribute; scalar samples outside it return zero and bulk sampling
    /// clips to it.
    pub fn new(
        pieces: Vec<RigidPiece>,
        junctions: Vec<JigsawJunction>,
        affected: Option<StructureBounds>,
    ) -> Self {
        Self {
            pieces,
            junctions,
            affected,
            ..Self::default()
        }
    }
    /// Adds terrain kernels' pieces and junctions, summed after vanilla's
    /// density in double precision as the libraries' Beardifier mixins do.
    /// When `affected` is `Some`, its bounds must cover them as well; with
    /// `None` every kernel is evaluated everywhere.
    pub fn with_kernels(
        mut self,
        pieces: Vec<KernelPiece>,
        junctions: Vec<KernelJunction>,
    ) -> Self {
        self.kernel_pieces = pieces;
        self.kernel_junctions = junctions;
        self
    }
    fn sample_unchecked(&self, [x, y, z]: [i32; 3]) -> f64 {
        let mut value = 0.0;
        // The kernel is a process-wide constant; resolving it once keeps the
        // per-piece and per-junction beard evaluations off the OnceLock.
        let kernel = kernel();
        for piece in &self.pieces {
            let low = piece.bounds.minimum;
            let high = piece.bounds.maximum;
            let dx = 0.max(low[0].wrapping_sub(x).max(x.wrapping_sub(high[0])));
            let dz = 0.max(low[2].wrapping_sub(z).max(z.wrapping_sub(high[2])));
            let ground = low[1].wrapping_add(piece.ground_level_delta);
            let dy = y.wrapping_sub(ground);
            let distance_y = match piece.adjustment {
                TerrainAdjustment::None => 0,
                TerrainAdjustment::Bury | TerrainAdjustment::BeardThin => dy,
                TerrainAdjustment::BeardBox => {
                    0.max(ground.wrapping_sub(y).max(y.wrapping_sub(high[1])))
                }
                TerrainAdjustment::Encapsulate => {
                    0.max(low[1].wrapping_sub(y).max(y.wrapping_sub(high[1])))
                }
            };
            value += match piece.adjustment {
                TerrainAdjustment::None => 0.0,
                TerrainAdjustment::Bury => {
                    bury(f64::from(dx), f64::from(distance_y) / 2.0, f64::from(dz))
                }
                TerrainAdjustment::BeardThin | TerrainAdjustment::BeardBox => {
                    beard(kernel, dx, distance_y, dz, dy) * 0.8
                }
                TerrainAdjustment::Encapsulate => bury(
                    f64::from(dx) / 2.0,
                    f64::from(distance_y) / 2.0,
                    f64::from(dz) / 2.0,
                ) * 0.8,
            };
        }
        for junction in &self.junctions {
            let dx = x.wrapping_sub(junction.source_x);
            let dy = y.wrapping_sub(junction.source_ground_y);
            let dz = z.wrapping_sub(junction.source_z);
            value += beard(kernel, dx, dy, dz, dy) * 0.4;
        }
        if self.kernel_pieces.is_empty() && self.kernel_junctions.is_empty() {
            return value;
        }
        let mut density = value;
        for piece in &self.kernel_pieces {
            let (low, high) = (piece.bounds.minimum, piece.bounds.maximum);
            let d: [i32; 3] = std::array::from_fn(|i| {
                0.max(
                    low[i]
                        .wrapping_sub([x, y, z][i])
                        .max([x, y, z][i].wrapping_sub(high[i])),
                )
            });
            density += piece
                .kernel
                .factor(d[0], d[1], d[2], y.wrapping_sub(low[1]))
                * 0.8;
        }
        for junction in &self.kernel_junctions {
            let d: [i32; 3] =
                std::array::from_fn(|i| [x, y, z][i].wrapping_sub(junction.source[i]));
            density += junction.kernel.factor(d[0], d[1], d[2], d[1]) * 0.4;
        }
        density
    }
}
impl DensitySampler for Beardifier {
    fn sample_value(&self, _: &mut SamplerContext, position: [i32; 3]) -> Result<f64, SampleError> {
        Ok(match self.affected {
            Some(bounds) if !bounds.contains(position) => 0.0,
            _ => self.sample_unchecked(position),
        })
    }
    fn sample_volume(
        &self,
        _: &mut SamplerContext,
        buffer: &mut [f64],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        check_buffer(buffer, volume)?;
        buffer.fill(0.0);
        let Some(bounds) = self.affected else {
            visit(volume, |index, point| {
                buffer[index] = self.sample_unchecked(point);
                Ok(())
            })?;
            return Ok(());
        };
        let minimum = volume.minimum();
        if !bounds.intersects(minimum, volume.maximum()) {
            return Ok(());
        }
        let steps = volume.steps();
        let sizes = volume.sizes();
        // Deliberately floor, not ceil: the first bulk lattice sample can lie
        // below the affected bounds and is evaluated without the scalar guard.
        let low: [i32; 3] = std::array::from_fn(|i| {
            bounds.minimum[i]
                .wrapping_sub(minimum[i])
                .max(0)
                .div_euclid(steps[i])
        });
        let high: [i32; 3] = std::array::from_fn(|i| {
            ((sizes[i] - 1) as i32).min(
                bounds.maximum[i]
                    .wrapping_sub(minimum[i])
                    .div_euclid(steps[i]),
            )
        });
        for z in low[2]..=high[2] {
            for x in low[0]..=high[0] {
                for y in low[1]..=high[1] {
                    let index = volume
                        .index([x as usize, y as usize, z as usize])
                        .expect("bounded structure density indices");
                    let local = [x, y, z];
                    let point = std::array::from_fn(|i| {
                        minimum[i].wrapping_add(local[i].wrapping_mul(steps[i]))
                    });
                    buffer[index] = self.sample_unchecked(point);
                }
            }
        }
        Ok(())
    }
}
fn bury(x: f64, y: f64, z: f64) -> f64 {
    // 1.21.5 Beardifier.getBuryContribution:
    // Mth.clampedMap(Mth.length(x, y, z), 0.0, 6.0, 1.0, 0.0).
    let squared = (x * x + y * y) + z * z;
    let length = squared.sqrt();
    crate::noise::v1215::clamped_lerp(1.0, 0.0, length / 6.0)
}
fn beard(kernel: &[f32; 13824], x: i32, y: i32, z: i32, ground_delta: i32) -> f64 {
    let indices = [x, y, z].map(|v| v.wrapping_add(12));
    if indices.iter().any(|v| !(0..24).contains(v)) {
        return 0.0;
    }
    let vertical = f64::from(ground_delta) + 0.5;
    let squared = (f64::from(x) * f64::from(x) + vertical * vertical)
        + f64::from(z) * f64::from(z);
    let factor = (-vertical * fast_inverse_sqrt(squared / 2.0)) / 2.0;
    factor * f64::from(kernel[((indices[2] * 24 + indices[0]) * 24 + indices[1]) as usize])
}
fn fast_inverse_sqrt(value: f64) -> f64 {
    let half = 0.5 * value;
    let bits = 6_910_469_410_427_058_090i64.wrapping_sub((value.to_bits() as i64) >> 1);
    let estimate = f64::from_bits(bits as u64);
    estimate * (1.5 - half * estimate * estimate)
}
fn kernel() -> &'static [f32; 13824] {
    static KERNEL: OnceLock<[f32; 13824]> = OnceLock::new();
    KERNEL.get_or_init(|| {
        std::array::from_fn(|i| {
            let z = (i / 576) as f64 - 12.;
            let x = ((i / 24) % 24) as f64 - 12.;
            let y = (i % 24) as f64 - 12. + 0.5;
            let squared = (x * x + y * y) + z * z;
            crate::jmath::pow(std::f64::consts::E, -squared / 16.) as f32
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(beardifier: &Beardifier, position: [i32; 3]) -> f64 {
        beardifier
            .sample_value(&mut SamplerContext::default(), position)
            .unwrap()
    }

    /// YUNG's carved top (kernel 24, distance 24, carve above, nothing
    /// below) around a 5-block cube, values worked out from
    /// EnhancedTerrainAdaptation.computeDensityFactor.
    #[test]
    fn kernel_pieces_carve_above_the_floor_only() {
        let kernel = Arc::new(TerrainKernel::new(24, 24, -1, 0));
        let bounds = StructureBounds::new([0; 3], [4; 3]).unwrap();
        let affected = StructureBounds::new([-20; 3], [20; 3]);
        let b = Beardifier::new(Vec::new(), Vec::new(), affected)
            .with_kernels(vec![KernelPiece { bounds, kernel }], Vec::new());
        // Inside, on the floor: |0.5 / sqrt(0.125) / 2| * e^(-0.25/24) * -0.8.
        assert!((sample(&b, [2, 0, 2]) + 0.559_823_4).abs() < 1e-6);
        // Three blocks east: |0.5 / sqrt(4.625) / 2| * e^(-9.25/24) * -0.8.
        assert!((sample(&b, [7, 0, 2]) + 0.063_254_3).abs() < 1e-6);
        // Below the floor the bottom action (none) applies; past the radius
        // nothing does.
        assert_eq!(sample(&b, [2, -3, 2]), 0.);
        assert_eq!(sample(&b, [17, 2, 2]), 0.);
    }

    #[test]
    fn kernel_junctions_bury_at_four_tenths() {
        let kernel = Arc::new(TerrainKernel::new(24, 24, 1, 1));
        let b = Beardifier::new(
            Vec::new(),
            Vec::new(),
            StructureBounds::new([-20; 3], [80; 3]),
        )
        .with_kernels(
            Vec::new(),
            vec![KernelJunction {
                source: [0, 64, 0],
                kernel,
            }],
        );
        assert!((sample(&b, [0, 64, 0]) - 0.279_911_7).abs() < 1e-6);
        assert!(sample(&b, [0, 60, 0]) > 0.);
        assert!(TerrainKernel::new(0, 0, 1, 1).is_none());
    }

    /// `Beardifier.BEARD_KERNEL`: the table vanilla's static initialiser fills
    /// from `computeBeardContribution(xi - 12, yi - 12, zi - 12)`, stored at
    /// `zi * 24 * 24 + xi * 24 + yi` — `e^(-(dx² + (dy + 0.5)² + dz²) / 16)` as
    /// a `float`. 13824 values can't be read, so the ones below are pinned as
    /// the bits they have in vanilla (that initialiser's formula run under
    /// javac/java 21 and printed with `Float.floatToIntBits`), and `TABLE`
    /// hashes every entry so a change to the exponent, the offset or the index
    /// order fails here instead of in a world.
    #[test]
    fn the_beard_kernel_table_is_vanillas() {
        let k = kernel();
        // (index, float bits): the corner, the three axes' first steps, the
        // centre (dy 0.5), an off-axis point and the far corner.
        for (index, bits) in [
            (0usize, 747_230_124u32),
            (1, 763_905_896),
            (25, 781_152_350),
            (300, 956_222_450),
            (3067, 966_315_629),
            (7212, 1_065_093_109),
            (13_823, 781_758_625),
        ] {
            assert_eq!(
                k[index].to_bits(),
                bits,
                "kernel[{index}] is {} not {}",
                k[index],
                f32::from_bits(bits)
            );
        }
        // The centre entry is the largest: every step away falls off.
        assert_eq!(
            (0..k.len()).max_by(|a, b| k[*a].total_cmp(&k[*b])),
            Some(7212)
        );
        let mut hash = 1_125_899_906_842_597u64;
        for value in k.iter() {
            hash = hash
                .wrapping_mul(31)
                .wrapping_add(u64::from(value.to_bits()));
        }
        assert_eq!(hash, 0xb44d_13f8_c3d9_8c65);
    }

    /// 1.21.5 `Beardifier` has no affected box: `None` evaluates pieces and
    /// junctions everywhere, while `Some` remains an optional envelope for the
    /// chunk generator's inflated structure bounds.
    #[test]
    fn none_affected_is_unbounded_and_some_remains_an_envelope() {
        let pieces = vec![
            RigidPiece {
                bounds: StructureBounds::new([0, 0, 0], [7, 8, 9]).unwrap(),
                adjustment: TerrainAdjustment::Bury,
                ground_level_delta: 0,
            },
            RigidPiece {
                bounds: StructureBounds::new([40, 20, 40], [44, 24, 44]).unwrap(),
                adjustment: TerrainAdjustment::BeardThin,
                ground_level_delta: 0,
            },
        ];
        let junctions = vec![JigsawJunction {
            source_x: -20,
            source_ground_y: 10,
            source_z: 5,
        }];
        let unbounded = Beardifier::new(pieces.clone(), junctions.clone(), None);
        // Bury on the piece floor: clampedMap(0, 0, 6, 1, 0) == 1.
        assert_eq!(sample(&unbounded, [3, 0, 3]).to_bits(), 1.0_f64.to_bits());
        assert!(sample(&unbounded, [42, 20, 42]) != 0.0);
        let junction = sample(&unbounded, [-20, 10, 5]);
        assert!(junction.is_finite() && junction != 0.0);
        assert_eq!(sample(&unbounded, [1000, 1000, 1000]), 0.0);
        assert_eq!(sample(&unbounded, [30, 0, 3]), 0.0);
        let empty = Beardifier::new(Vec::new(), Vec::new(), None);
        assert_eq!(sample(&empty, [0; 3]), 0.0);

        // An envelope that covers every kernel reach matches the unbounded sampler.
        let envelope = StructureBounds::new([-32, -32, -32], [70, 70, 70]).unwrap();
        let bounded = Beardifier::new(pieces, junctions, Some(envelope));
        for position in [
            [-32, -32, -32],
            [0, 0, 0],
            [3, 0, 3],
            [42, 20, 42],
            [-20, 10, 5],
            [70, 70, 70],
        ] {
            assert_eq!(
                sample(&bounded, position).to_bits(),
                sample(&unbounded, position).to_bits(),
                "{position:?}"
            );
        }
        // A tight envelope clips scalar and bulk evaluation outside it.
        let tight_bounds = StructureBounds::new([0, 0, 0], [1, 1, 1]).unwrap();
        let piece = RigidPiece {
            bounds: tight_bounds,
            adjustment: TerrainAdjustment::Bury,
            ground_level_delta: 0,
        };
        let tight = Beardifier::new(vec![piece], Vec::new(), Some(tight_bounds));
        let volume = DensityVolume::new([2, 1, 1], [0; 3], [3, 1, 1]).unwrap();
        let mut buffer = [9.0; 2];
        tight
            .sample_volume(&mut SamplerContext::default(), &mut buffer, volume)
            .unwrap();
        assert_eq!(buffer[0].to_bits(), sample(&tight, [0, 0, 0]).to_bits());
        assert_eq!(buffer[1], 0.0);
        let unbounded = Beardifier::new(vec![piece], Vec::new(), None);
        assert_eq!(sample(&tight, [3, 0, 0]), 0.0);
        assert_ne!(sample(&unbounded, [3, 0, 0]), 0.0);
    }

    #[test]
    fn none_affected_bulk_volume_matches_scalar_including_extremes() {
        let kernel = Arc::new(TerrainKernel::new(24, 24, -1, 0));
        let beardifier = Beardifier::new(
            vec![
                RigidPiece {
                    bounds: StructureBounds::new([0, 0, 0], [7, 8, 9]).unwrap(),
                    adjustment: TerrainAdjustment::Bury,
                    ground_level_delta: 3,
                },
                RigidPiece {
                    bounds: StructureBounds::new([-10, -5, -10], [-5, 0, -5]).unwrap(),
                    adjustment: TerrainAdjustment::BeardThin,
                    ground_level_delta: -7,
                },
                RigidPiece {
                    bounds: StructureBounds::new(
                        [i32::MAX - 4, 64, 19],
                        [i32::MAX, 68, 24],
                    )
                    .unwrap(),
                    adjustment: TerrainAdjustment::BeardBox,
                    ground_level_delta: 11,
                },
                RigidPiece {
                    bounds: StructureBounds::new([-30, -20, -30], [-25, -15, -25]).unwrap(),
                    adjustment: TerrainAdjustment::Encapsulate,
                    ground_level_delta: 0,
                },
                RigidPiece {
                    bounds: StructureBounds::new([100, 0, 100], [102, 2, 102]).unwrap(),
                    adjustment: TerrainAdjustment::None,
                    ground_level_delta: 5,
                },
            ],
            vec![
                JigsawJunction {
                    source_x: -20,
                    source_ground_y: -12,
                    source_z: -20,
                },
                JigsawJunction {
                    source_x: i32::MAX - 2,
                    source_ground_y: 65,
                    source_z: 21,
                },
            ],
            None,
        )
        .with_kernels(
            vec![KernelPiece {
                bounds: StructureBounds::new([2, 2, 2], [6, 6, 6]).unwrap(),
                kernel: kernel.clone(),
            }],
            vec![KernelJunction {
                source: [0, 64, 0],
                kernel,
            }],
        );
        let volumes = [
            DensityVolume::new([8, 7, 8], [-16, -12, -16], [5, 4, 5]).unwrap(),
            DensityVolume::new([3, 2, 3], [i32::MAX - 3, 63, 19], [2, 4, 3]).unwrap(),
        ];
        for volume in volumes {
            let [sx, sy, sz] = volume.sizes();
            let mut buffer = vec![77.5; volume.size() + 3];
            beardifier
                .sample_volume(&mut SamplerContext::default(), &mut buffer, volume)
                .unwrap();
            assert!(buffer[volume.size()..].iter().all(|v| v.to_bits() == 0));
            for z in 0..sz {
                let bz = volume.block(crate::geometry::Axis::Z, z).unwrap();
                for x in 0..sx {
                    let bx = volume.block(crate::geometry::Axis::X, x).unwrap();
                    for y in 0..sy {
                        let by = volume.block(crate::geometry::Axis::Y, y).unwrap();
                        let index = (x + z * sx) * sy + y;
                        assert_eq!(
                            buffer[index].to_bits(),
                            sample(&beardifier, [bx, by, bz]).to_bits(),
                            "volume {volume:?} at {:?}",
                            [bx, by, bz]
                        );
                    }
                }
            }
            let mut short = [88.5; 1];
            assert_eq!(
                beardifier.sample_volume(&mut SamplerContext::default(), &mut short, volume),
                Err(SampleError::Volume(crate::noise::DensityError::BufferTooShort))
            );
            assert_eq!(short, [88.5]);
        }
    }
}
