use super::*;

/// Interpolation over a coarse density grid, mirroring 1.21.5
/// `NoiseChunk.NoiseInterpolator`: cell corners are sampled in bulk, and each
/// block is `Mth.lerp3(inCellX / cellWidth, inCellY / cellHeight,
/// inCellZ / cellWidth, v000..v111)` in double precision.
#[derive(Clone, Debug)]
pub struct InterpolatedSampler {
    input: Arc<dyn DensitySampler>,
    cell_size: [i32; 3],
}
impl InterpolatedSampler {
    pub fn new(
        input: Arc<dyn DensitySampler>,
        cell_size_xz: i32,
        cell_size_y: i32,
    ) -> Result<Self, SampleError> {
        if cell_size_xz <= 0 || cell_size_y <= 0 {
            return Err(DensityError::NonpositiveSteps.into());
        }
        let cell_size = [cell_size_xz, cell_size_y, cell_size_xz];
        Ok(Self { input, cell_size })
    }

    fn sample_block_volume(
        &self,
        context: &mut SamplerContext,
        output: &mut [f64],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        let minimum = volume.minimum();
        let maximum = volume.maximum();
        let first: [i32; 3] = std::array::from_fn(|i| minimum[i].div_euclid(self.cell_size[i]));
        let counts: [i32; 3] = std::array::from_fn(|i| {
            maximum[i]
                .div_euclid(self.cell_size[i])
                .wrapping_sub(first[i])
                .wrapping_add(1)
        });
        let sizes = std::array::from_fn(|i| {
            counts[i].wrapping_add(i32::from(maximum[i].rem_euclid(self.cell_size[i]) != 0))
        });
        let coarse = DensityVolume::new(
            sizes,
            std::array::from_fn(|i| first[i].wrapping_mul(self.cell_size[i])),
            self.cell_size,
        )?;
        context.with_buffer(coarse.size(), |context, samples| {
            self.input.sample_volume(context, samples, coarse)?;
            let [size_x, size_y, size_z] = coarse.sizes();
            let [count_x, count_y, count_z] = counts.map(|count| count.max(0) as usize);
            // Corner samples beyond the coarse grid clamp to its last layer.
            let next = |index: usize, size: usize| (index + 1).min(size - 1);
            for z in 0..count_z {
                let zs = [z, next(z, size_z)];
                for x in 0..count_x {
                    let xs = [x, next(x, size_x)];
                    // Corner bit 0 selects X, bit 1 Y, bit 2 Z.
                    let columns: [usize; 4] =
                        std::array::from_fn(|i| (xs[i & 1] + zs[i >> 1] * size_x) * size_y);
                    for y in 0..count_y {
                        let ys = [y, next(y, size_y)];
                        let corners = std::array::from_fn(|corner| {
                            samples[columns[(corner & 1) | ((corner >> 1) & 2)]
                                + ys[(corner >> 1) & 1]]
                        });
                        self.fill_cell(output, volume, coarse, [x, y, z], corners)?;
                    }
                }
            }
            Ok(())
        })
    }

    fn fill_cell(
        &self,
        output: &mut [f64],
        volume: DensityVolume,
        coarse: DensityVolume,
        cell: [usize; 3],
        corners: [f64; 8],
    ) -> Result<(), SampleError> {
        let offset: [i32; 3] = std::array::from_fn(|i| {
            coarse.minimum()[i]
                .wrapping_add((cell[i] as i32).wrapping_mul(self.cell_size[i]))
                .wrapping_sub(volume.minimum()[i])
        });
        let start = offset.map(|offset| offset.wrapping_neg().max(0));
        let end: [i32; 3] = std::array::from_fn(|i| {
            self.cell_size[i]
                .min((volume.sizes()[i] as i32).wrapping_sub(offset[i]))
                .wrapping_sub(1)
        });
        if end[1] < start[1] {
            return Ok(());
        }
        let output_len = output.len();
        for z in start[2]..=end[2] {
            let alpha_z = f64::from(z) / f64::from(self.cell_size[2]);
            for x in start[0]..=end[0] {
                let alpha_x = f64::from(x) / f64::from(self.cell_size[0]);
                for y in start[1]..=end[1] {
                    let alpha_y = f64::from(y) / f64::from(self.cell_size[1]);
                    let value = crate::noise::v1215::lerp3(
                        alpha_x, alpha_y, alpha_z, corners[0], corners[1], corners[2],
                        corners[3], corners[4], corners[5], corners[6], corners[7],
                    );
                    let index = volume.index([
                        offset[0].wrapping_add(x) as usize,
                        offset[1].wrapping_add(y) as usize,
                        offset[2].wrapping_add(z) as usize,
                    ]);
                    let index = index
                        .filter(|index| index.checked_add(1).is_some_and(|end| end <= output_len))
                        .ok_or(DensityError::VolumeTooLarge)?;
                    output[index] = value;
                }
            }
        }
        Ok(())
    }
}
impl DensitySampler for InterpolatedSampler {
    fn sample_value(
        &self,
        context: &mut SamplerContext,
        position: [i32; 3],
    ) -> Result<f64, SampleError> {
        let remainder: [i32; 3] =
            std::array::from_fn(|i| position[i].rem_euclid(self.cell_size[i]));
        if remainder == [0; 3] {
            return self.input.sample_value(context, position);
        }
        let volume = DensityVolume::new(
            [2; 3],
            std::array::from_fn(|i| position[i].wrapping_sub(remainder[i])),
            self.cell_size,
        )?;
        context.with_buffer(8, |context, corners| {
            self.input.sample_volume(context, corners, volume)?;
            let alpha: [f64; 3] = std::array::from_fn(|i| {
                f64::from(remainder[i]) / f64::from(self.cell_size[i])
            });
            // DensityVolume stores Z, X, Y (Y innermost): index = y + 2*x + 4*z.
            // Reorder into Mth.lerp3's (v000, v100, v010, v110, v001, v101,
            // v011, v111) argument order (X bit 0, Y bit 1, Z bit 2).
            Ok(crate::noise::v1215::lerp3(
                alpha[0], alpha[1], alpha[2], corners[0], corners[2], corners[1], corners[3],
                corners[4], corners[6], corners[5], corners[7],
            ))
        })
    }
    fn sample_volume(
        &self,
        context: &mut SamplerContext,
        output: &mut [f64],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        check_buffer(output, volume)?;
        if context.sparse {
            if (0..3).all(|i| {
                volume.steps()[i] % self.cell_size[i] == 0
                    && volume.minimum()[i].rem_euclid(self.cell_size[i]) == 0
            }) {
                return self.input.sample_volume(context, output, volume);
            }
            return visit(volume, |index, position| {
                output[index] = self.sample_value(context, position)?;
                Ok(())
            });
        }
        if (0..3).all(|i| {
            (volume.steps()[i] == self.cell_size[i] || volume.sizes()[i] == 1)
                && volume.minimum()[i].rem_euclid(self.cell_size[i]) == 0
        }) {
            return self.input.sample_volume(context, output, volume);
        }
        if volume.steps() == [1; 3] {
            return self.sample_block_volume(context, output, volume);
        }
        // The reference evaluates the complete block-resolution bounding volume
        // before selecting strided samples, including trailing unsampled blocks.
        let dense = DensityVolume::new(
            std::array::from_fn(|i| (volume.sizes()[i] as i32).wrapping_mul(volume.steps()[i])),
            volume.minimum(),
            [1; 3],
        )?;
        context.with_buffer(dense.size(), |context, samples| {
            self.sample_block_volume(context, samples, dense)?;
            let [sx, sy, sz] = volume.sizes();
            for z in 0..sz {
                for x in 0..sx {
                    for y in 0..sy {
                        let source = dense.index(std::array::from_fn(|i| {
                            [x, y, z][i] * volume.steps()[i] as usize
                        }));
                        output[(x + z * sx) * sy + y] = samples[source.unwrap()];
                    }
                }
            }
            Ok(())
        })
    }
}
