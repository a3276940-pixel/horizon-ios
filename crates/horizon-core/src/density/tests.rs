use super::*;
use crate::noise::v1215::PerlinNoise;
use crate::random::LegacyRandom;

fn perlin_noise(seed: i64) -> PerlinNoise {
    PerlinNoise::create(&mut LegacyRandom::new(seed), -4..=0).unwrap()
}

#[test]
fn tail_writes_follow_the_selected_bulk_sampler() {
    let mut context = SamplerContext::default();
    let volume = DensityVolume::new([2, 3, 2], [-3, -4, -5], [1, 2, 1]).unwrap();
    let mut buffer = vec![17.0; volume.size() + 2];
    ConstantSampler(-0.0)
        .sample_volume(&mut context, &mut buffer, volume)
        .unwrap();
    assert!(buffer.iter().all(|v| v.to_bits() == (-0.0_f64).to_bits()));
    GradientSampler::new(Axis::Y, TilingMode::ClampToEdge, -4, 0, -1.0, 1.0)
        .sample_volume(&mut context, &mut buffer, volume)
        .unwrap();
    assert_eq!(&buffer[..3], &[-1.0, 0.0, 1.0]);
    assert_eq!(buffer[volume.size()].to_bits(), (-0.0_f64).to_bits());
    let noise = NoiseSampler {
        noise: Arc::new(perlin_noise(0)),
        xz_scale: 0.1,
        y_scale: 0.2,
    };
    noise
        .sample_volume(&mut context, &mut buffer, volume)
        .unwrap();
    assert!(buffer[volume.size()..].iter().all(|v| v.to_bits() == 0));
}

#[test]
fn invalid_buffer_is_rejected_before_child_evaluation() {
    let volume = DensityVolume::new([1, 2, 1], [0; 3], [1; 3]).unwrap();
    let mut context = SamplerContext::default();
    let mut buffer = [19.0];
    let gradient = GradientSampler::new(Axis::X, TilingMode::Repeat, 0, 0, 1.0, 2.0);
    assert_eq!(
        gradient.sample_volume(&mut context, &mut buffer, volume),
        Err(SampleError::Volume(DensityError::BufferTooShort))
    );
    assert_eq!(buffer, [19.0]);
}

#[test]
fn scratch_returns_to_context_after_nested_sampling_errors() {
    let mut context = SamplerContext::default();
    let error = context.with_buffer(16, |context, _| {
        context.with_buffer(32, |_, _| Err::<(), _>(SampleError::ZeroGradientPeriod))
    });
    assert_eq!(error, Err(SampleError::ZeroGradientPeriod));
    assert_eq!(context.scratch.len(), 2);
    context
        .with_buffer(8, |context, outer| {
            outer.fill(17.0);
            context.with_buffer(8, |_, inner| {
                inner.fill(29.0);
                Ok(())
            })?;
            assert!(outer.iter().all(|v| *v == 17.0));
            Ok(())
        })
        .unwrap();
    assert_eq!(context.scratch.len(), 2);
    context.clear_scratch();
    assert!(context.scratch.is_empty());
}

#[test]
fn scalar_and_bulk_ap2_shortcuts_match_vanilla_1_21() {
    let mut context = SamplerContext::default();
    let volume = DensityVolume::new([1; 3], [0; 3], [1; 3]).unwrap();
    let multiply = BinarySampler {
        left: Arc::new(ConstantSampler(-0.0)),
        right: Arc::new(ConstantSampler(f64::NAN)),
        operation: BinaryOp::Multiply,
    };
    assert_eq!(
        multiply
            .sample_value(&mut context, [0; 3])
            .unwrap()
            .to_bits(),
        0
    );
    let mut buffer = [17.0];
    multiply
        .sample_volume(&mut context, &mut buffer, volume)
        .unwrap();
    // Ap2.fillArray MUL has the same `left == 0.0 ? 0.0 : ...` shortcut.
    assert_eq!(buffer[0].to_bits(), 0);
    let minimum = BinarySampler {
        left: Arc::new(ConstantSampler(0.0)),
        right: Arc::new(ConstantSampler(-0.0)),
        operation: BinaryOp::Minimum {
            right_min: f64::NEG_INFINITY,
        },
    };
    assert_eq!(
        minimum
            .sample_value(&mut context, [0; 3])
            .unwrap()
            .to_bits(),
        (-0.0_f64).to_bits()
    );
    minimum
        .sample_volume(&mut context, &mut buffer, volume)
        .unwrap();
    // Both paths evaluate Math.min(0.0, -0.0) through the Ap2 equality path.
    assert_eq!(buffer[0].to_bits(), (-0.0_f64).to_bits());
}

#[test]
fn bulk_choice_fills_input_first_and_rejects_wrong_buffers() {
    let mut context = SamplerContext::default();
    let volume = DensityVolume::new([1; 3], [0; 3], [1; 3]).unwrap();
    let choice = RangeChoiceSampler {
        input: Arc::new(GradientSampler::new(
            Axis::X,
            TilingMode::Repeat,
            0,
            0,
            0.0,
            1.0,
        )),
        min_inclusive: 0.0,
        max_exclusive: 1.0,
        when_in_range: Arc::new(ConstantSampler(3.0)),
        when_out_of_range: Arc::new(ConstantSampler(7.0)),
    };
    let mut buffer = [19.0];
    assert_eq!(
        choice.sample_volume(&mut context, &mut buffer, volume),
        Err(SampleError::ZeroGradientPeriod)
    );
    // 1.21.5 RangeChoice.fillArray fills the input first, so its failure
    // leaves the output untouched and evaluates no branch.
    assert_eq!(buffer, [19.0]);
    assert_eq!(context.scratch.len(), 0);
    let mut too_long = [19.0; 2];
    assert_eq!(
        choice.sample_volume(&mut context, &mut too_long, volume),
        Err(SampleError::ExactBufferSizeRequired)
    );
    assert_eq!(too_long, [19.0; 2]);
}

#[test]
fn interval_branch_errors_keep_selector_output_and_return_scratch() {
    let mut context = SamplerContext::default();
    let volume = DensityVolume::new([1; 3], [0; 3], [1; 3]).unwrap();
    let selector = IntervalSelectSampler::new(
        Arc::new(ConstantSampler(-3.0)),
        vec![0.0],
        vec![
            Arc::new(ConstantSampler(7.0)),
            Arc::new(GradientSampler::new(
                Axis::X,
                TilingMode::Repeat,
                0,
                0,
                0.0,
                1.0,
            )),
        ],
    )
    .unwrap();
    assert_eq!(selector.sample_value(&mut context, [0; 3]), Ok(7.0));
    let mut buffer = [19.0];
    assert_eq!(
        selector.sample_volume(&mut context, &mut buffer, volume),
        Err(SampleError::ZeroGradientPeriod)
    );
    assert_eq!(buffer, [-3.0]);
    assert_eq!(context.scratch.len(), 1);
    assert_eq!(context.scratch[0].len(), 2);
    assert!(IntervalSelectSampler::new(Arc::new(ConstantSampler(0.0)), vec![], vec![]).is_err());
}

#[test]
fn range_arithmetic_and_zero_equality_match_reference_special_cases() {
    let zero = Interval::exact(0.0).unwrap();
    assert_eq!(zero.multiply_range(Interval::INFINITE), zero);
    assert!(zero.reciprocal().is_nai());
    assert!(
        Interval::exact(f64::INFINITY)
            .unwrap()
            .add_range(Interval::exact(f64::NEG_INFINITY).unwrap())
            .is_nai()
    );
    let cached = Interval::new(-0.0, 1.0).unwrap();
    assert_eq!(cached.min().to_bits(), 0);
    let mixed_zero = Interval::new(-0.0, 0.0).unwrap();
    assert_eq!(mixed_zero, zero);
    assert_ne!(mixed_zero.java_hash_code(), zero.java_hash_code());
    assert_eq!(Interval::NAI, Interval::NAI);
    assert_eq!(
        Interval::encapsulating(&[Interval::NAI, cached]),
        Ok(cached)
    );
    assert_eq!(Interval::encapsulating(&[]), Err(IntervalError::EmptyInput));
}

#[test]
fn monotonic_mapping_skips_nai_and_rejects_nan_after_both_endpoints() {
    let mut calls = Vec::new();
    assert_eq!(
        Interval::NAI.map_monotonic(|v| {
            calls.push(v);
            v
        }),
        Ok(Interval::NAI)
    );
    assert!(calls.is_empty());
    assert_eq!(
        Interval::new(-1.0, 1.0).unwrap().map_monotonic(|v| {
            calls.push(v);
            v.sqrt()
        }),
        Err(IntervalError::NanMappedBound)
    );
    assert_eq!(calls, [-1.0, 1.0]);
    assert_eq!(
        Interval::exact(0.0)
            .unwrap()
            .lerp_values(f64::INFINITY, f64::NEG_INFINITY),
        Interval::exact(f64::INFINITY).unwrap()
    );
}

#[test]
fn shift_b_repeats_each_horizontal_sample_and_preserves_tail() {
    let mut context = SamplerContext::default();
    let volume = DensityVolume::new([2, 3, 4], [-17, -64, 32], [4, 8, 16]).unwrap();
    let source: Arc<dyn NoiseSource> = Arc::new(perlin_noise(0));
    let sampler = compile_shift_noise(source, ShiftNoiseKind::ShiftB);
    let mut buffer = vec![19.0; volume.size() + 2];
    sampler
        .sample_volume(&mut context, &mut buffer, volume)
        .unwrap();
    for column in buffer[..volume.size()].chunks_exact(3) {
        assert!(column.iter().all(|v| v.to_bits() == column[0].to_bits()));
    }
    assert_eq!(&buffer[volume.size()..], &[19.0, 19.0]);
    assert_eq!(context.scratch.len(), 1);
    assert_eq!(context.scratch[0].len(), 8);
    let mut short = [23.0; 2];
    assert_eq!(
        sampler.sample_volume(&mut context, &mut short, volume),
        Err(SampleError::Volume(DensityError::BufferTooShort))
    );
    assert_eq!(short, [23.0; 2]);
}

#[test]
fn legacy_noise_work_bound_rejects_before_random_draws() {
    use crate::noise::v1215::{NoiseError, NoiseParameters, NormalNoise};
    use crate::random::RandomSource;
    let mut random = LegacyRandom::new(0);
    let mut expected = random.clone();
    assert!(matches!(
        NormalNoise::create_legacy_nether_biome(
            &mut random,
            NoiseParameters::new(i32::MIN, vec![1.0])
        ),
        Err(NoiseError::LegacyWorkLimit)
    ));
    assert_eq!(random.next_long(), expected.next_long());
}

#[test]
fn volume_lookup_requires_exact_lattice_and_preserves_java_overflow() {
    let volume = DensityVolume::new([2, 3, 2], [i32::MAX, -64, 32], [4, 1, 4]).unwrap();
    assert_eq!(volume.index_of_block([i32::MIN + 3, -63, 36]), Some(10));
    assert_eq!(volume.index_of_block([i32::MIN, -64, 32]), None);
    let overflow = DensityVolume::new([2, 1, 1], [0; 3], [i32::MAX, 1, 1]).unwrap();
    assert_eq!(overflow.index_of_block([0; 3]), None);
}

#[test]
fn cache_returns_filled_failure_buffer_on_the_next_volume_request() {
    let mut context = SamplerContext::cached();
    let volume = DensityVolume::new([1; 3], [0; 3], [1; 3]).unwrap();
    let input = RangeChoiceSampler {
        input: Arc::new(GradientSampler::new(
            Axis::X,
            TilingMode::Repeat,
            0,
            0,
            0.0,
            1.0,
        )),
        min_inclusive: 0.0,
        max_exclusive: 1.0,
        when_in_range: Arc::new(ConstantSampler(7.0)),
        when_out_of_range: Arc::new(ConstantSampler(9.0)),
    };
    let cached = CachingDensitySampler::new(0, Arc::new(input)).unwrap();
    let mut buffer = [19.0];
    assert_eq!(
        cached.sample_volume(&mut context, &mut buffer, volume),
        Err(SampleError::ZeroGradientPeriod)
    );
    assert_eq!(buffer, [19.0]);
    cached
        .sample_volume(&mut context, &mut buffer, volume)
        .unwrap();
    assert_eq!(buffer, [0.0]);
    assert_eq!(cached.sample_value(&mut context, [0; 3]), Ok(0.0));
    context.clear_caches();
    assert_eq!(
        cached.sample_value(&mut context, [0; 3]),
        Err(SampleError::ZeroGradientPeriod)
    );
    assert!(matches!(
        CachingDensitySampler::new(65536, Arc::new(ConstantSampler(0.0))),
        Err(SampleError::CacheIdOutOfRange)
    ));
}

#[test]
fn slices_delegate_matching_volumes_and_isolate_reduced_child_failures() {
    let mut context = SamplerContext::default();
    let slice = SliceSampler {
        input: Arc::new(ConstantSampler(-0.0)),
        axes: SliceAxes::Xz { x: 7, z: 9 },
    };
    for (sizes, minimum, delegated) in [
        ([1, 2, 1], [7, -64, 9], true),
        ([1, 2, 1], [8, -64, 9], false),
        ([2, 2, 1], [7, -64, 9], false),
        ([1, 2, 2], [7, -64, 9], false),
    ] {
        let volume = DensityVolume::new(sizes, minimum, [4, 8, 16]).unwrap();
        let mut output = vec![19.0; volume.size() + 2];
        slice
            .sample_volume(&mut context, &mut output, volume)
            .unwrap();
        assert!(
            output[..volume.size()]
                .iter()
                .all(|v| v.to_bits() == (-0.0_f64).to_bits())
        );
        let expected_tail = if delegated { -0.0_f64 } else { 19.0 };
        assert!(
            output[volume.size()..]
                .iter()
                .all(|v| v.to_bits() == expected_tail.to_bits())
        );
    }
    let failing = SliceSampler {
        axes: SliceAxes::Y(3),
        input: Arc::new(RangeChoiceSampler {
            input: Arc::new(GradientSampler::new(
                Axis::X,
                TilingMode::Repeat,
                0,
                0,
                0.0,
                1.0,
            )),
            min_inclusive: 0.0,
            max_exclusive: 1.0,
            when_in_range: Arc::new(ConstantSampler(7.0)),
            when_out_of_range: Arc::new(ConstantSampler(9.0)),
        }),
    };
    for y in [2, 3] {
        let volume = DensityVolume::new([1; 3], [0, y, 0], [4, 8, 16]).unwrap();
        let mut output = [19.0];
        assert_eq!(
            failing.sample_volume(&mut context, &mut output, volume),
            Err(SampleError::ZeroGradientPeriod)
        );
        assert_eq!(output, [19.0]);
    }
}

#[test]
fn slices_preserve_reduced_volume_steps_in_cached_children() {
    let input = Arc::new(
        CachingDensitySampler::new(
            0,
            Arc::new(DistanceToPointSampler {
                point: [0; 3],
                metric: DistanceMetric::Manhattan,
            }),
        )
        .unwrap(),
    );
    let mut context = SamplerContext::cached();
    let slice = SliceSampler {
        input: input.clone(),
        axes: SliceAxes::X(7),
    };
    let volume = DensityVolume::new([3, 2, 2], [-17, -64, 32], [4, 8, 16]).unwrap();
    let mut output = vec![0.0; volume.size()];
    slice
        .sample_volume(&mut context, &mut output, volume)
        .unwrap();
    for z in 0..2 {
        for x in 0..3 {
            assert_eq!(
                &output[(x + z * 3) * 2..(x + z * 3) * 2 + 2],
                &[103.0 + z as f64 * 16.0, 95.0 + z as f64 * 16.0]
            );
        }
    }
    // The following matching request must hit the cached reduced descriptor.
    // A short logical output is still rejected before touching that child.
    let reduced = DensityVolume::new([1, 2, 2], [7, -64, 32], [4, 8, 16]).unwrap();
    let mut reduced_output = [0.0; 4];
    input
        .sample_volume(&mut context, &mut reduced_output, reduced)
        .unwrap();
    assert_eq!(reduced_output, [103.0, 95.0, 119.0, 111.0]);
    let mut short = [19.0];
    assert_eq!(
        slice.sample_volume(&mut context, &mut short, volume),
        Err(SampleError::Volume(DensityError::BufferTooShort))
    );
    assert_eq!(short, [19.0]);
}

#[test]
fn grid_interpolation_uses_double_lerp3_for_bulk_and_scalar_samples() {
    let input = Arc::new(GradientSampler::new(
        Axis::Y,
        TilingMode::ClampToEdge,
        0,
        10,
        0.0,
        1.0,
    ));
    let sampler = InterpolatedSampler::new(input, 4, 10).unwrap();
    let mut context = SamplerContext::default();
    let volume = DensityVolume::new([1, 10, 1], [0; 3], [1; 3]).unwrap();
    let mut output = [19.0; 11];
    sampler
        .sample_volume(&mut context, &mut output, volume)
        .unwrap();
    // 1.21.5 Mth.lerp3((double)inCellY / cellHeight, ...) at y = 7.
    assert_eq!(output[7].to_bits(), 0x3fe6_6666_6666_6666);
    assert_eq!(
        sampler
            .sample_value(&mut context, [0, 7, 0])
            .unwrap()
            .to_bits(),
        0x3fe6_6666_6666_6666
    );
    assert_eq!(output[10], 19.0);
    let strided = DensityVolume::new([1, 5, 1], [0; 3], [1, 2, 1]).unwrap();
    let mut selected = [0.0; 5];
    sampler
        .sample_volume(&mut context, &mut selected, strided)
        .unwrap();
    for (i, value) in selected.iter().enumerate() {
        assert_eq!(value.to_bits(), output[i * 2].to_bits());
    }
}

#[test]
fn grid_interpolation_uses_child_bulk_corners_and_preserves_aligned_delegation() {
    #[derive(Debug, Default)]
    struct Traced {
        volumes: std::sync::Mutex<Vec<DensityVolume>>,
        points: std::sync::Mutex<Vec<[i32; 3]>>,
    }
    impl DensitySampler for Traced {
        fn sample_value(
            &self,
            _: &mut SamplerContext,
            position: [i32; 3],
        ) -> Result<f64, SampleError> {
            self.points.lock().unwrap().push(position);
            Ok(-0.0)
        }
        fn sample_volume(
            &self,
            _: &mut SamplerContext,
            buffer: &mut [f64],
            volume: DensityVolume,
        ) -> Result<(), SampleError> {
            self.volumes.lock().unwrap().push(volume);
            buffer.fill(-0.0);
            Ok(())
        }
    }
    let traced = Arc::new(Traced::default());
    let sampler = InterpolatedSampler::new(traced.clone(), 4, 8).unwrap();
    let mut context = SamplerContext::default();
    assert_eq!(
        sampler
            .sample_value(&mut context, [-4, -8, 4])
            .unwrap()
            .to_bits(),
        (-0.0_f64).to_bits()
    );
    sampler.sample_value(&mut context, [-1, -1, -1]).unwrap();
    assert_eq!(*traced.points.lock().unwrap(), [[-4, -8, 4]]);
    assert_eq!(
        *traced.volumes.lock().unwrap(),
        [DensityVolume::new([2; 3], [-4, -8, -4], [4, 8, 4]).unwrap()]
    );
    let volume = DensityVolume::new([2, 1, 2], [-4, -8, 4], [4, 1, 4]).unwrap();
    let mut output = [19.0; 6];
    sampler
        .sample_volume(&mut context, &mut output, volume)
        .unwrap();
    assert!(output.iter().all(|v| v.to_bits() == (-0.0_f64).to_bits()));
    assert_eq!(traced.volumes.lock().unwrap()[1], volume);
    let distant = DensityVolume::new([16, 49, 16], [-8192, -64, -8192], [1024, 8, 1024]).unwrap();
    let mut output = vec![19.; distant.size()];
    sampler
        .sample_volume(&mut SamplerContext::sparse(), &mut output, distant)
        .unwrap();
    assert_eq!(
        traced.volumes.lock().unwrap()[2],
        distant,
        "far samples must not expand to a block-resolution bounding box"
    );
    let unaligned = DensityVolume::new([2; 3], [-5, -9, -7], [1024, 8, 1024]).unwrap();
    let mut output = [19.; 8];
    sampler
        .sample_volume(&mut SamplerContext::sparse(), &mut output, unaligned)
        .unwrap();
    assert!(output.iter().all(|&v| v == 0.));
    assert!(
        traced.volumes.lock().unwrap()[3..]
            .iter()
            .all(|v| v.size() == 8),
        "unaligned far points use bounded corner queries"
    );
    assert!(InterpolatedSampler::new(traced.clone(), 0, 8).is_err());
    assert!(InterpolatedSampler::new(traced, 4, -1).is_err());
}

#[test]
fn surface_search_fixes_upper_bound_y_and_visits_descending_cell_boundaries() {
    #[derive(Debug, Default)]
    struct DensityTrace(std::sync::Mutex<Vec<[i32; 3]>>);
    impl DensitySampler for DensityTrace {
        fn sample_value(
            &self,
            _: &mut SamplerContext,
            position: [i32; 3],
        ) -> Result<f64, SampleError> {
            self.0.lock().unwrap().push(position);
            Ok(match position[1] {
                12 => f64::NAN,
                8 => -0.0,
                _ => 1.0,
            })
        }
    }
    let density = Arc::new(DensityTrace::default());
    let upper = Arc::new(GradientSampler::new(
        Axis::Y,
        TilingMode::ClampToEdge,
        0,
        10,
        14.0,
        54.0,
    ));
    let sampler = compile_surface_search(density.clone(), upper, -64, 4).unwrap();
    assert_eq!(
        sampler.sample_value(&mut SamplerContext::default(), [7, 1000, -9]),
        Ok(4.0)
    );
    assert_eq!(
        *density.0.lock().unwrap(),
        [[7, 12, -9], [7, 8, -9], [7, 4, -9]]
    );
    density.0.lock().unwrap().clear();
    let shortcut =
        FindTopSurfaceSampler::new(density.clone(), Arc::new(ConstantSampler(-63.0)), -64, 8)
            .unwrap();
    assert_eq!(
        shortcut.sample_value(&mut SamplerContext::default(), [0; 3]),
        Ok(-64.0)
    );
    assert!(density.0.lock().unwrap().is_empty());
    let below_lower =
        FindTopSurfaceSampler::new(density.clone(), Arc::new(ConstantSampler(-65.0)), -64, 1)
            .unwrap();
    assert_eq!(
        below_lower.sample_value(&mut SamplerContext::default(), [0; 3]),
        Ok(-64.0)
    );
    assert!(density.0.lock().unwrap().is_empty());
}

#[test]
fn surface_bulk_preserves_upper_bound_writes_and_sliced_error_isolation() {
    #[derive(Debug)]
    struct FailSecondColumn;
    impl DensitySampler for FailSecondColumn {
        fn sample_value(
            &self,
            _: &mut SamplerContext,
            position: [i32; 3],
        ) -> Result<f64, SampleError> {
            if position[0] == 1 {
                Err(SampleError::ZeroGradientPeriod)
            } else {
                Ok(if position[1] <= 4 { 1.0 } else { 0.0 })
            }
        }
    }
    let raw = Arc::new(
        FindTopSurfaceSampler::new(
            Arc::new(FailSecondColumn),
            Arc::new(ConstantSampler(14.0)),
            -64,
            4,
        )
        .unwrap(),
    );
    let mut context = SamplerContext::default();
    let volume = DensityVolume::new([2, 1, 1], [0; 3], [1; 3]).unwrap();
    let mut output = [19.0; 3];
    assert_eq!(
        raw.sample_volume(&mut context, &mut output, volume),
        Err(SampleError::ZeroGradientPeriod)
    );
    assert_eq!(output, [4.0, 14.0, 14.0]);
    let volume = DensityVolume::new([2, 2, 1], [0; 3], [1; 3]).unwrap();
    let mut output = [19.0; 5];
    assert_eq!(
        raw.sample_volume(&mut context, &mut output, volume),
        Err(SampleError::SurfaceRequiresSingleLayer)
    );
    assert_eq!(output, [19.0; 5]);
    let sliced = SliceSampler {
        input: raw,
        axes: SliceAxes::Y(0),
    };
    assert_eq!(
        sliced.sample_volume(&mut context, &mut output, volume),
        Err(SampleError::ZeroGradientPeriod)
    );
    assert_eq!(output, [19.0; 5]);
    assert!(!context.scratch.is_empty());
}

#[test]
fn spline_coordinate_cache_retries_nan_scalars_but_reuses_nan_volumes() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    #[derive(Debug)]
    struct Counted {
        value: f64,
        scalar: AtomicUsize,
        bulk: AtomicUsize,
    }
    impl DensitySampler for Counted {
        fn sample_value(&self, _: &mut SamplerContext, _: [i32; 3]) -> Result<f64, SampleError> {
            self.scalar.fetch_add(1, Ordering::Relaxed);
            Ok(self.value)
        }
        fn sample_volume(
            &self,
            _: &mut SamplerContext,
            output: &mut [f64],
            _: DensityVolume,
        ) -> Result<(), SampleError> {
            self.bulk.fetch_add(1, Ordering::Relaxed);
            output.fill(self.value);
            Ok(())
        }
    }
    let inner = CubicSpline::multipoint(
        1,
        vec![SplinePoint {
            location: 0.0,
            derivative: -0.0,
            value: CubicSpline::Constant(7.0),
        }],
    )
    .unwrap();
    let root = CubicSpline::multipoint(
        1,
        vec![
            SplinePoint {
                location: -1.0,
                derivative: 0.0,
                value: inner.clone(),
            },
            SplinePoint {
                location: 1.0,
                derivative: 0.0,
                value: inner,
            },
        ],
    )
    .unwrap();
    for (value, scalar_calls) in [(0.0, 1), (f64::NAN, 2)] {
        let input = Arc::new(Counted {
            value,
            scalar: AtomicUsize::new(0),
            bulk: AtomicUsize::new(0),
        });
        let sampler =
            SplineSampler::new(&root, &[Arc::new(ConstantSampler(99.0)), input.clone()]).unwrap();
        assert_eq!(sampler.coordinate_count(), 1);
        let mut context = SamplerContext::default();
        assert_eq!(sampler.sample_value(&mut context, [0; 3]), Ok(7.0));
        assert_eq!(input.scalar.load(Ordering::Relaxed), scalar_calls);
        let volume = DensityVolume::new([2, 3, 2], [0; 3], [1; 3]).unwrap();
        let mut output = [19.0; 12];
        sampler
            .sample_volume(&mut context, &mut output, volume)
            .unwrap();
        assert_eq!(output, [7.0; 12]);
        assert_eq!(input.bulk.load(Ordering::Relaxed), 1);
        assert_eq!(input.scalar.load(Ordering::Relaxed), scalar_calls);
    }
    assert!(matches!(
        SplineSampler::new(&root, &[]),
        Err(SplineError::MissingCoordinate)
    ));
    assert!(matches!(
        CubicSpline::multipoint(0, vec![]),
        Err(SplineError::EmptyPoints)
    ));
}

#[test]
fn spline_lazy_branch_failure_preserves_completed_output_and_returns_scratch() {
    let fail = CubicSpline::multipoint(
        1,
        vec![SplinePoint {
            location: 0.0,
            derivative: 0.0,
            value: CubicSpline::Constant(11.0),
        }],
    )
    .unwrap();
    let root = CubicSpline::multipoint(
        0,
        vec![
            SplinePoint {
                location: -1.0,
                derivative: 0.0,
                value: CubicSpline::Constant(7.0),
            },
            SplinePoint {
                location: 1.0,
                derivative: 0.0,
                value: fail,
            },
        ],
    )
    .unwrap();
    let inputs: Vec<Arc<dyn DensitySampler>> = vec![
        Arc::new(GradientSampler::new(
            Axis::X,
            TilingMode::ClampToEdge,
            0,
            1,
            -2.0,
            0.0,
        )),
        Arc::new(GradientSampler::new(
            Axis::X,
            TilingMode::Repeat,
            0,
            0,
            0.0,
            1.0,
        )),
    ];
    let sampler = SplineSampler::new(&root, &inputs).unwrap();
    let mut context = SamplerContext::default();
    let volume = DensityVolume::new([2, 1, 1], [0; 3], [1; 3]).unwrap();
    let mut output = [19.0; 2];
    assert_eq!(
        sampler.sample_volume(&mut context, &mut output, volume),
        Err(SampleError::ZeroGradientPeriod)
    );
    assert_eq!(output, [7.0, 19.0]);
    assert_eq!(context.scratch.len(), 2);
    assert_eq!(sampler.sample_value(&mut context, [0; 3]), Ok(7.0));
}

#[test]
fn reset_retains_scratch_but_discards_graph_caches_and_world_bindings() {
    let binding = Arc::new(ConstantSampler(17.0));
    let lifetime = Arc::downgrade(&binding);
    let mut context = SamplerContext::cached()
        .with_world_fields(WorldFields::default().with_field(WorldField::Beardifier, binding));
    let cached = CachingDensitySampler::new(
        0,
        Arc::new(ContextBoundSampler::new(WorldField::Beardifier)),
    )
    .unwrap();
    let volume = DensityVolume::new([2; 3], [0; 3], [1; 3]).unwrap();
    let mut output = [0.0; 8];
    cached
        .sample_volume(&mut context, &mut output, volume)
        .unwrap();
    assert_eq!(output, [17.0; 8]);
    assert_eq!(cached.sample_value(&mut context, [9; 3]), Ok(17.0));
    context
        .with_buffer(128, |_, buffer| {
            buffer.fill(99.0);
            Ok(())
        })
        .unwrap();
    let allocation = context.scratch[0].as_ptr();
    let capacity = context.scratch[0].capacity();
    context.reset();
    assert!(lifetime.upgrade().is_none());
    assert!(context.caches.as_ref().unwrap().is_empty());
    assert_eq!(context.scratch[0].as_ptr(), allocation);
    assert_eq!(context.scratch[0].capacity(), capacity);
    // Same coordinates and cache ID must resolve the new context's fallback.
    assert_eq!(cached.sample_value(&mut context, [9; 3]), Ok(0.0));
    cached
        .sample_volume(&mut context, &mut output, volume)
        .unwrap();
    assert_eq!(output, [0.0; 8]);
    // A different graph may reuse IDs without inheriting scalar/volume results.
    context.reset();
    let replacement = CachingDensitySampler::new(0, Arc::new(ConstantSampler(3.0))).unwrap();
    assert_eq!(replacement.sample_value(&mut context, [9; 3]), Ok(3.0));
    replacement
        .sample_volume(&mut context, &mut output, volume)
        .unwrap();
    assert_eq!(output, [3.0; 8]);
}

#[test]
fn reset_after_sampling_error_drops_blender_and_preserves_uncached_mode() {
    let blender = Arc::new(EmptyBlender);
    let lifetime = Arc::downgrade(&blender);
    let mut context =
        SamplerContext::default().with_world_fields(WorldFields::default().with_blender(blender));
    let result: Result<(), SampleError> = context.with_buffer(64, |_, buffer| {
        buffer.fill(42.0);
        Err(SampleError::RecursiveCache)
    });
    assert_eq!(result, Err(SampleError::RecursiveCache));
    let allocation = context.scratch[0].as_ptr();
    context.reset();
    assert!(lifetime.upgrade().is_none());
    assert!(context.caches.is_none());
    context
        .with_buffer(32, |_, buffer| {
            assert_eq!(buffer.as_ptr(), allocation);
            Ok(())
        })
        .unwrap();
}

#[test]
fn unary_bulk_keeps_child_failure_writes_and_full_buffer_tail() {
    #[derive(Debug)]
    struct PartialInput;
    impl DensitySampler for PartialInput {
        fn sample_value(&self, _: &mut SamplerContext, _: [i32; 3]) -> Result<f64, SampleError> {
            Err(SampleError::ZeroGradientPeriod)
        }
        fn sample_volume(
            &self,
            _: &mut SamplerContext,
            buffer: &mut [f64],
            _: DensityVolume,
        ) -> Result<(), SampleError> {
            buffer[0] = -3.0;
            Err(SampleError::ZeroGradientPeriod)
        }
    }
    let volume = DensityVolume::new([1; 3], [0; 3], [1; 3]).unwrap();
    let mut context = SamplerContext::default();
    let mut buffer = [17.0; 3];
    let sampler = UnarySampler {
        input: Arc::new(PartialInput),
        operation: UnaryOp::Square,
    };
    assert_eq!(
        sampler.sample_volume(&mut context, &mut buffer, volume),
        Err(SampleError::ZeroGradientPeriod)
    );
    assert_eq!(buffer, [-3.0, 17.0, 17.0]);
    let sampler = UnarySampler {
        input: Arc::new(ConstantSampler(-3.0)),
        operation: UnaryOp::Square,
    };
    sampler
        .sample_volume(&mut context, &mut buffer, volume)
        .unwrap();
    assert_eq!(buffer, [9.0; 3]);
}

#[test]
fn binary_bulk_preserves_child_failure_order_and_output() {
    #[derive(Debug)]
    struct Input {
        name: &'static str,
        value: f64,
        fail: bool,
        calls: Arc<std::sync::Mutex<Vec<&'static str>>>,
    }
    impl DensitySampler for Input {
        fn sample_value(&self, _: &mut SamplerContext, _: [i32; 3]) -> Result<f64, SampleError> {
            unreachable!("bulk-only fixture")
        }
        fn sample_volume(
            &self,
            _: &mut SamplerContext,
            buffer: &mut [f64],
            _: DensityVolume,
        ) -> Result<(), SampleError> {
            self.calls.lock().unwrap().push(self.name);
            buffer.fill(self.value);
            if self.fail {
                Err(SampleError::ZeroGradientPeriod)
            } else {
                Ok(())
            }
        }
    }
    let volume = DensityVolume::new([1; 3], [0; 3], [1; 3]).unwrap();
    for left_fails in [true, false] {
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sampler = BinarySampler {
            left: Arc::new(Input {
                name: "left",
                value: 3.0,
                fail: left_fails,
                calls: calls.clone(),
            }),
            right: Arc::new(Input {
                name: "right",
                value: 7.0,
                fail: true,
                calls: calls.clone(),
            }),
            // 1.21.5 Ap2 ADD fills argument2 in bulk, so both failures are
            // observed in fillArray order with the left values retained.
            operation: BinaryOp::Add,
        };
        let mut context = SamplerContext::default();
        let mut wrong_size = [17.0; 2];
        assert!(
            sampler
                .sample_volume(&mut context, &mut wrong_size, volume)
                .is_err()
        );
        assert_eq!(wrong_size, [17.0; 2]);
        assert!(calls.lock().unwrap().is_empty());
        let mut output = [17.0];
        assert_eq!(
            sampler.sample_volume(&mut context, &mut output, volume),
            Err(SampleError::ZeroGradientPeriod)
        );
        assert_eq!(output, [3.0]);
        assert_eq!(
            *calls.lock().unwrap(),
            if left_fails {
                vec!["left"]
            } else {
                vec!["left", "right"]
            }
        );
    }
}

#[test]
fn range_choice_bulk_evaluates_selected_branches_with_scalar_compute() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    #[derive(Debug)]
    struct Counted {
        value: f64,
        scalar: AtomicUsize,
        bulk: AtomicUsize,
    }
    impl DensitySampler for Counted {
        fn sample_value(&self, _: &mut SamplerContext, _: [i32; 3]) -> Result<f64, SampleError> {
            self.scalar.fetch_add(1, Ordering::Relaxed);
            Ok(self.value)
        }
        fn sample_volume(
            &self,
            _: &mut SamplerContext,
            buffer: &mut [f64],
            volume: DensityVolume,
        ) -> Result<(), SampleError> {
            self.bulk.fetch_add(1, Ordering::Relaxed);
            buffer[..volume.size()].fill(self.value);
            Ok(())
        }
    }
    let inside = Arc::new(Counted {
        value: 3.0,
        scalar: AtomicUsize::new(0),
        bulk: AtomicUsize::new(0),
    });
    let outside = Arc::new(Counted {
        value: 7.0,
        scalar: AtomicUsize::new(0),
        bulk: AtomicUsize::new(0),
    });
    let choice = RangeChoiceSampler {
        input: Arc::new(ConstantSampler(0.5)),
        min_inclusive: 0.0,
        max_exclusive: 1.0,
        when_in_range: inside.clone(),
        when_out_of_range: outside.clone(),
    };
    let volume = DensityVolume::new([2, 3, 2], [-1, -2, 3], [1, 2, 1]).unwrap();
    let mut output = vec![19.0; volume.size()];
    choice
        .sample_volume(&mut SamplerContext::default(), &mut output, volume)
        .unwrap();
    assert!(output.iter().all(|&value| value == 3.0));
    assert_eq!(inside.scalar.load(Ordering::Relaxed), volume.size());
    assert_eq!(inside.bulk.load(Ordering::Relaxed), 0);
    assert_eq!(outside.scalar.load(Ordering::Relaxed), 0);
    assert_eq!(outside.bulk.load(Ordering::Relaxed), 0);
}

#[test]
fn binary_bulk_multiply_computes_right_per_index_with_zero_shortcut() {
    #[derive(Debug)]
    struct BulkLeft {
        calls: Arc<std::sync::Mutex<Vec<i32>>>,
    }
    impl DensitySampler for BulkLeft {
        fn sample_value(&self, _: &mut SamplerContext, _: [i32; 3]) -> Result<f64, SampleError> {
            unreachable!("bulk-only fixture")
        }
        fn sample_volume(
            &self,
            _: &mut SamplerContext,
            buffer: &mut [f64],
            volume: DensityVolume,
        ) -> Result<(), SampleError> {
            visit(volume, |index, [x, _, _]| {
                self.calls.lock().unwrap().push(x);
                // First cell has a zero left operand; later cells do not.
                buffer[index] = if index == 0 { -0.0 } else { index as f64 + 2.0 };
                Ok(())
            })
        }
    }
    #[derive(Debug)]
    struct ScalarRight {
        calls: Arc<std::sync::Mutex<Vec<(i32, i32)>>>,
    }
    impl DensitySampler for ScalarRight {
        fn sample_value(
            &self,
            _: &mut SamplerContext,
            [x, y, _]: [i32; 3],
        ) -> Result<f64, SampleError> {
            self.calls.lock().unwrap().push((x, y));
            if y == 2 {
                Err(SampleError::ZeroGradientPeriod)
            } else {
                Ok(f64::NAN)
            }
        }
        fn sample_volume(
            &self,
            _: &mut SamplerContext,
            _: &mut [f64],
            _: DensityVolume,
        ) -> Result<(), SampleError> {
            unreachable!("Ap2 MUL computes argument2 per index")
        }
    }
    let left_calls = Arc::new(std::sync::Mutex::new(Vec::new()));
    let right_calls = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sampler = BinarySampler {
        left: Arc::new(BulkLeft {
            calls: left_calls.clone(),
        }),
        right: Arc::new(ScalarRight {
            calls: right_calls.clone(),
        }),
        operation: BinaryOp::Multiply,
    };
    let volume = DensityVolume::new([1, 3, 1], [0, 0, 0], [1; 3]).unwrap();
    let mut output = [19.0; 3];
    assert_eq!(
        sampler.sample_volume(&mut SamplerContext::default(), &mut output, volume),
        Err(SampleError::ZeroGradientPeriod)
    );
    // The zero shortcut skips right.compute for index 0 and writes +0.0;
    // index 1 evaluates right (NaN), index 2 fails before assignment.
    assert_eq!(output[0].to_bits(), 0);
    assert!(output[1].is_nan());
    assert_eq!(output[2], 4.0);
    assert_eq!(*left_calls.lock().unwrap(), vec![0, 0, 0]);
    assert_eq!(*right_calls.lock().unwrap(), vec![(0, 1), (0, 2)]);
}
/// A y-fixed slice's plane, kept by `SamplerContext::with_planes`, gives the
/// values fresh sampling gives at other heights and vertical steps, and is
/// sampled once for one x/z lattice.
#[test]
fn kept_planes_match_fresh_slices_across_vertical_lattices() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    #[derive(Debug)]
    struct Counted(NoiseSampler, AtomicUsize);
    impl DensitySampler for Counted {
        fn sample_value(&self, c: &mut SamplerContext, p: [i32; 3]) -> Result<f64, SampleError> {
            self.0.sample_value(c, p)
        }
        fn sample_volume(
            &self,
            c: &mut SamplerContext,
            out: &mut [f64],
            v: DensityVolume,
        ) -> Result<(), SampleError> {
            self.1.fetch_add(1, Ordering::Relaxed);
            self.0.sample_volume(c, out, v)
        }
    }
    let input = Arc::new(Counted(
        NoiseSampler {
            noise: Arc::new(perlin_noise(5)),
            xz_scale: 0.3,
            y_scale: 0.7,
        },
        AtomicUsize::new(0),
    ));
    let slice = slice::SliceSampler {
        input: input.clone(),
        axes: slice::SliceAxes::Y(0),
    };
    let lattices = [
        DensityVolume::new([5, 9, 4], [-8, -64, 12], [4, 64, 4]).unwrap(),
        DensityVolume::new([5, 17, 4], [-8, 0, 12], [4, 8, 4]).unwrap(),
    ];
    let mut kept = SamplerContext::sparse().with_planes();
    for (i, volume) in lattices.into_iter().enumerate() {
        let mut fresh = vec![0.0; volume.size()];
        slice
            .sample_volume(&mut SamplerContext::sparse(), &mut fresh, volume)
            .unwrap();
        let mut reused = vec![1.0; volume.size()];
        slice.sample_volume(&mut kept, &mut reused, volume).unwrap();
        assert_eq!(fresh, reused, "lattice {i}");
    }
    // Two fresh evaluations and one kept plane.
    assert_eq!(input.1.load(Ordering::Relaxed), 3);
}

/// Short buffers are rejected before sampling starts, leaving the caller's
/// slice untouched for representative leaf and composite samplers.
#[test]
fn short_buffers_reject_representative_samplers_without_writes() {
    fn check<S: DensitySampler + ?Sized>(
        name: &str,
        sampler: &S,
        context: &mut SamplerContext,
        volume: DensityVolume,
    ) {
        let mut buffer = [19.0; 1];
        assert_eq!(
            sampler.sample_volume(context, &mut buffer, volume),
            Err(SampleError::Volume(DensityError::BufferTooShort)),
            "{name}"
        );
        assert_eq!(buffer, [19.0], "{name} wrote a short buffer");
    }
    let volume = DensityVolume::new([1, 2, 1], [0; 3], [1; 3]).unwrap();
    let shared: Arc<dyn DensitySampler> = Arc::new(ConstantSampler(1.0));
    let noise = NoiseSampler {
        noise: Arc::new(perlin_noise(0)),
        xz_scale: 0.1,
        y_scale: 0.2,
    };
    let blended = BlendedNoise {
        xz_scale: 0.25,
        y_scale: 0.125,
        xz_factor: 80.0,
        y_factor: 160.0,
        smear_scale_multiplier: 8.0,
    }
    .compile(&mut LegacyRandom::new(0))
    .unwrap();
    let shift_a = compile_shift_noise(Arc::new(perlin_noise(0)), ShiftNoiseKind::ShiftA);
    let spline = CubicSpline::multipoint(
        0,
        vec![SplinePoint {
            location: 0.0,
            derivative: 0.0,
            value: CubicSpline::Constant(3.0),
        }],
    )
    .unwrap();
    let spline_sampler = SplineSampler::new(&spline, &[shared.clone()]).unwrap();
    let constant_spline = SplineSampler::new(&CubicSpline::Constant(3.0), &[]).unwrap();
    let surface = FindTopSurfaceSampler::new(
        shared.clone(),
        Arc::new(ConstantSampler(4.0)),
        0,
        4,
    )
    .unwrap();
    let mut context = SamplerContext::default();
    check("constant", &ConstantSampler(3.0), &mut context, volume);
    check("gradient", &GradientSampler::new(Axis::X, TilingMode::Repeat, 0, 0, 0.0, 1.0), &mut context, volume);
    check("noise", &noise, &mut context, volume);
    check("blended", &*blended, &mut context, volume);
    check("end_islands", &EndIslandSampler::new(0, EndIslandMode::Full), &mut context, volume);
    check("shift_a", &*shift_a, &mut context, volume);
    check("distance", &DistanceToPointSampler { point: [0; 3], metric: DistanceMetric::Manhattan }, &mut context, volume);
    check(
        "interpolated",
        &InterpolatedSampler::new(shared.clone(), 4, 8).unwrap(),
        &mut context,
        volume,
    );
    check(
        "power",
        &PowerSampler { base: shared.clone(), exponent: shared.clone() },
        &mut context,
        volume,
    );
    check(
        "round",
        &RoundSampler { mode: RoundMode::Floor, input: shared.clone(), multiple: Some(shared.clone()) },
        &mut context,
        volume,
    );
    check(
        "lerp",
        &LerpSampler {
            alpha: shared.clone(),
            first: DensityValue::Constant(0.0),
            second: DensityValue::Sampler(shared.clone()),
        },
        &mut context,
        volume,
    );
    check(
        "interval_select",
        &IntervalSelectSampler::new(shared.clone(), vec![0.0], vec![shared.clone(), shared.clone()])
            .unwrap(),
        &mut context,
        volume,
    );
    check(
        "unary",
        &UnarySampler { input: shared.clone(), operation: UnaryOp::Square },
        &mut context,
        volume,
    );
    check(
        "binary",
        &BinarySampler { left: shared.clone(), right: shared.clone(), operation: BinaryOp::Add },
        &mut context,
        volume,
    );
    check(
        "slice",
        &SliceSampler { input: shared.clone(), axes: SliceAxes::Y(0) },
        &mut context,
        volume,
    );
    check("spline", &spline_sampler, &mut context, volume);
    check("constant_spline", &constant_spline, &mut context, volume);
    check("surface", &surface, &mut context, volume);
    check(
        "beardifier",
        &Beardifier::new(
            vec![RigidPiece {
                bounds: StructureBounds::new([0; 3], [1; 3]).unwrap(),
                adjustment: TerrainAdjustment::Bury,
                ground_level_delta: 0,
            }],
            Vec::new(),
            None,
        ),
        &mut context,
        volume,
    );
    check(
        "blend_density",
        &BlendDensitySampler { input: shared.clone() },
        &mut context,
        volume,
    );
    check("context_bound", &ContextBoundSampler::new(WorldField::Beardifier), &mut context, volume);
    let cached = CachingDensitySampler::new(0, shared.clone()).unwrap();
    check("cache_uncached", &cached, &mut context, volume);
    let mut cached_context = SamplerContext::cached();
    check("cache_cached", &cached, &mut cached_context, volume);
}

/// Oversized buffers: exact-size samplers reject them before children run;
/// non-exact samplers write the logical cells and either fill or preserve the
/// tail as documented by each sampler family.
#[test]
fn oversized_tail_and_exact_buffer_contracts_follow_sampler_families() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    #[derive(Debug)]
    struct Counted(AtomicUsize);
    impl DensitySampler for Counted {
        fn sample_value(&self, _: &mut SamplerContext, _: [i32; 3]) -> Result<f64, SampleError> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(2.0)
        }
        fn sample_volume(
            &self,
            _: &mut SamplerContext,
            buffer: &mut [f64],
            volume: DensityVolume,
        ) -> Result<(), SampleError> {
            self.0.fetch_add(1, Ordering::Relaxed);
            check_buffer(buffer, volume)?;
            buffer[..volume.size()].fill(2.0);
            Ok(())
        }
    }
    #[derive(Debug)]
    struct AddBlender;
    impl DensityBlender for AddBlender {
        fn is_empty(&self) -> bool {
            false
        }
        fn blend_density(&self, _: [i32; 3], input: f64) -> f64 {
            input + 1.0
        }
    }
    let volume = DensityVolume::new([2, 2, 1], [0; 3], [1; 3]).unwrap();
    let size = volume.size();
    // Leave tail sentinels untouched by the input.
    let gradient: Arc<dyn DensitySampler> = Arc::new(GradientSampler::new(
        Axis::X,
        TilingMode::ClampToEdge,
        0,
        1,
        0.0,
        1.0,
    ));
    let mut context = SamplerContext::default();
    let mut output = vec![19.5; size + 3];

    // Blended noise and ShiftA only visit logical cells.
    let blended = BlendedNoise {
        xz_scale: 0.25,
        y_scale: 0.125,
        xz_factor: 80.0,
        y_factor: 160.0,
        smear_scale_multiplier: 8.0,
    }
    .compile(&mut LegacyRandom::new(0))
    .unwrap();
    blended.sample_volume(&mut context, &mut output, volume).unwrap();
    assert_eq!(output[size..], [19.5; 3]);
    for (index, point) in [
        [0, 0, 0],
        [0, 1, 0],
        [1, 0, 0],
        [1, 1, 0],
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            output[index].to_bits(),
            blended.sample_value(&mut context, point).unwrap().to_bits()
        );
    }
    let shift_a = compile_shift_noise(Arc::new(perlin_noise(0)), ShiftNoiseKind::ShiftA);
    output.fill(19.5);
    shift_a.sample_volume(&mut context, &mut output, volume).unwrap();
    assert_eq!(output[size..], [19.5; 3]);

    // Unary and non-multiple Round apply to the whole slice, including the tail.
    let unary = UnarySampler {
        input: gradient.clone(),
        operation: UnaryOp::Square,
    };
    output.fill(19.5);
    unary.sample_volume(&mut context, &mut output, volume).unwrap();
    assert_eq!(output[size..], [19.5_f64 * 19.5; 3]);
    let round = RoundSampler {
        mode: RoundMode::Floor,
        input: gradient.clone(),
        multiple: None,
    };
    output.fill(19.5);
    round.sample_volume(&mut context, &mut output, volume).unwrap();
    assert_eq!(output[size..], [19.0; 3]);

    // BlendDensity leaves the input's tail while transforming logical cells.
    let blender_context = SamplerContext::default().with_world_fields(
        WorldFields::default().with_blender(Arc::new(AddBlender)),
    );
    let blend = BlendDensitySampler {
        input: Arc::new(ConstantSampler(2.0)),
    };
    let mut blend_context = blender_context;
    let mut blended_output = vec![19.5; size + 3];
    blend
        .sample_volume(&mut blend_context, &mut blended_output, volume)
        .unwrap();
    assert_eq!(&blended_output[..size], &[3.0; 4]);
    assert_eq!(blended_output[size..], [2.0; 3]);

    // WeirdScaledSampler transforms logical cells and preserves the child tail.
    let weird = WeirdScaledSampler::new(
        gradient.clone(),
        Arc::new(perlin_noise(0)),
        SpaghettiRarity::Type1,
    );
    output.fill(19.5);
    weird.sample_volume(&mut context, &mut output, volume).unwrap();
    assert_eq!(output[size..], [19.5; 3]);

    // Spline constants fill the tail; non-constant splines require exact size.
    let constant_spline = SplineSampler::new(&CubicSpline::Constant(3.0), &[]).unwrap();
    output.fill(19.5);
    constant_spline
        .sample_volume(&mut context, &mut output, volume)
        .unwrap();
    assert_eq!(output, vec![3.0; size + 3]);

    // Exact-buffer wrappers reject an oversized slice before evaluating children.
    let counted = Arc::new(Counted(AtomicUsize::new(0)));
    let exact: [(&str, Arc<dyn DensitySampler>); 6] = [
        (
            "power",
            Arc::new(PowerSampler {
                base: counted.clone(),
                exponent: counted.clone(),
            }),
        ),
        (
            "round_multiple",
            Arc::new(RoundSampler {
                mode: RoundMode::Floor,
                input: counted.clone(),
                multiple: Some(counted.clone()),
            }),
        ),
        (
            "lerp",
            Arc::new(LerpSampler {
                alpha: counted.clone(),
                first: DensityValue::Sampler(counted.clone()),
                second: DensityValue::Sampler(counted.clone()),
            }),
        ),
        (
            "interval_select",
            Arc::new(
                IntervalSelectSampler::new(
                    counted.clone(),
                    vec![0.0],
                    vec![counted.clone(), counted.clone()],
                )
                .unwrap(),
            ),
        ),
        (
            "binary",
            Arc::new(BinarySampler {
                left: counted.clone(),
                right: counted.clone(),
                operation: BinaryOp::Add,
            }),
        ),
        (
            "cache_cached",
            Arc::new(CachingDensitySampler::new(0, counted.clone()).unwrap()),
        ),
    ];
    for (name, sampler) in exact {
        counted.0.store(0, Ordering::Relaxed);
        let mut oversized = vec![23.0; size + 1];
        let mut cached_context = SamplerContext::cached();
        assert_eq!(
            sampler.sample_volume(&mut cached_context, &mut oversized, volume),
            Err(SampleError::ExactBufferSizeRequired),
            "{name}"
        );
        assert_eq!(oversized, vec![23.0; size + 1], "{name}");
        assert_eq!(counted.0.load(Ordering::Relaxed), 0, "{name} evaluated a child");
    }
    // Caching without a caching context delegates to the child (Constant fills
    // its whole slice, tail included).
    let uncached = CachingDensitySampler::new(0, Arc::new(ConstantSampler(2.0))).unwrap();
    output.fill(19.5);
    uncached.sample_volume(&mut context, &mut output, volume).unwrap();
    assert_eq!(output, vec![2.0; size + 3]);

    // Range-choice branch failure retains filled input values at the failing
    // and later indices, after writing the successful prefix.
    #[derive(Debug)]
    struct FailSecond;
    impl DensitySampler for FailSecond {
        fn sample_value(
            &self,
            _: &mut SamplerContext,
            [x, _, _]: [i32; 3],
        ) -> Result<f64, SampleError> {
            if x == 1 {
                Err(SampleError::ZeroGradientPeriod)
            } else {
                Ok(70.0)
            }
        }
    }
    let choice = RangeChoiceSampler {
        input: Arc::new(GradientSampler::new(
            Axis::X,
            TilingMode::Repeat,
            0,
            2,
            0.0,
            1.0,
        )),
        min_inclusive: 0.0,
        max_exclusive: 1.0,
        when_in_range: Arc::new(FailSecond),
        when_out_of_range: Arc::new(ConstantSampler(9.0)),
    };
    let line = DensityVolume::new([2, 1, 1], [0; 3], [1; 3]).unwrap();
    let mut output = [19.0; 2];
    assert_eq!(
        choice.sample_volume(&mut context, &mut output, line),
        Err(SampleError::ZeroGradientPeriod)
    );
    assert_eq!(output, [70.0, 0.5]);
}

/// Raw 1.21.5 JSON `interpolated` markers decode to the pass-through
/// `MarkerKind::Interpolated`; explicit `GraphNode::Interpolated` nodes
/// perform block interpolation. Raw scalar evaluation matches vanilla's
/// `DensityFunction.compute` pass-through for root and non-root markers.
#[test]
fn raw_interpolated_marker_passes_through_while_explicit_node_interpolates() {
    use super::graph::{
        DensityCompiler, DensityGraph, GraphBinary, GraphNode, GraphUnary, MarkerKind,
    };
    let mut graph = DensityGraph::new();
    let gradient = graph
        .insert(GraphNode::Gradient {
            axis: Axis::X,
            tiling: TilingMode::ClampToEdge,
            from: 0,
            to: 4,
            low: 0.0,
            high: 4.0,
        })
        .unwrap();
    let square = graph
        .insert(GraphNode::Unary {
            kind: GraphUnary::Square,
            input: gradient,
        })
        .unwrap();
    let marker = graph
        .insert(GraphNode::Marker {
            kind: MarkerKind::Interpolated,
            input: square,
        })
        .unwrap();
    let ten = graph.insert(GraphNode::Constant(10.0)).unwrap();
    let nested_marker = graph
        .insert(GraphNode::Binary {
            kind: GraphBinary::Add,
            left: marker,
            right: ten,
        })
        .unwrap();
    let explicit = graph
        .insert(GraphNode::Interpolated {
            input: square,
            xz: 2,
            y: 2,
        })
        .unwrap();
    let nested_explicit = graph
        .insert(GraphNode::Binary {
            kind: GraphBinary::Add,
            left: explicit,
            right: ten,
        })
        .unwrap();
    let mut compiler = DensityCompiler::new(graph);
    let mut context = SamplerContext::default();
    // At x=1 the child is 1 and the explicit interpolation is 2; at x=3 the
    // child is 9 and the explicit interpolation is 10.
    for (root, at_one) in [
        (marker, 1.0_f64),
        (nested_marker, 11.0_f64),
        (explicit, 2.0_f64),
        (nested_explicit, 12.0_f64),
    ] {
        let raw = compiler.compile_raw(root).unwrap();
        let prepared = compiler.get_sampler(root).unwrap();
        for sampler in [&*raw, &*prepared] {
            for (position, expected) in [([1, 0, 0], at_one), ([3, 0, 0], at_one + 8.0_f64)] {
                assert_eq!(
                    sampler
                        .sample_value(&mut context, position)
                        .unwrap()
                        .to_bits(),
                    expected.to_bits(),
                    "root {root:?} at {position:?}"
                );
            }
        }
    }
}
