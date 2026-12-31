//! Unit tests for the 1.21.5 double-precision noise port.
//!
//! Golden values marked "1.21.5 oracle" were captured from the reference
//! `VanillaNoiseOracle` running against the named 1.21.5 server JAR.
use super::math::{GRADIENTS, mth_floor, mth_lfloor, power_of_two, wrap};
use super::*;
use crate::random::{LegacyRandom, RandomSource};

#[test]
fn mth_floor_and_lfloor_match_java_cast_wrapping_semantics() {
    // Java `(int)v` truncates, saturates and maps NaN to 0; then
    // `v < i ? i - 1 : i` with wrapping subtraction.
    assert_eq!(mth_floor(-3e9), i32::MAX);
    assert_eq!(mth_floor(f64::NEG_INFINITY), i32::MAX);
    assert_eq!(mth_floor(f64::INFINITY), i32::MAX);
    assert_eq!(mth_floor(f64::NAN), 0);
    assert_eq!(mth_floor(1e100), i32::MAX);
    assert_eq!(mth_floor(-1e100), i32::MAX);
    assert_eq!(mth_floor(0.0), 0);
    assert_eq!(mth_floor(-0.0), 0);
    assert_eq!(mth_floor(1.5), 1);
    assert_eq!(mth_floor(-1.5), -2);
    assert_eq!(mth_floor(-1.0), -1);
    assert_eq!(mth_floor(2_147_483_647.0), i32::MAX);
    assert_eq!(mth_floor(-2_147_483_648.0), i32::MIN);
    assert_eq!(mth_floor(-2_147_483_649.0), i32::MAX);

    assert_eq!(mth_lfloor(-3e9), -3_000_000_000);
    assert_eq!(mth_lfloor(f64::NEG_INFINITY), i64::MAX);
    assert_eq!(mth_lfloor(f64::INFINITY), i64::MAX);
    assert_eq!(mth_lfloor(f64::NAN), 0);
    assert_eq!(mth_lfloor(1e100), i64::MAX);
    assert_eq!(mth_lfloor(-1e100), i64::MAX);
    assert_eq!(mth_lfloor(0.0), 0);
    assert_eq!(mth_lfloor(-0.0), 0);
    assert_eq!(mth_lfloor(1.5), 1);
    assert_eq!(mth_lfloor(-1.5), -2);
    assert_eq!(mth_lfloor(-1.0), -1);
    assert_eq!(mth_lfloor(-9_223_372_036_854_775_808.0), i64::MIN);
    let below_min = f64::from_bits(0xc3e0_0000_0000_0001);
    assert_eq!(mth_lfloor(below_min), i64::MAX);
}

#[test]
fn wrap_reduces_onto_the_period_without_the_263_fast_path() {
    // 1.21.5 oracle: both half-periods map to -2^24 (round-half-up, no fast
    // path), and 2^24 + 0.5 wraps to 0.5.
    assert_eq!(wrap(0.0).to_bits(), 0.0_f64.to_bits());
    assert_eq!(wrap(-0.0).to_bits(), (-0.0_f64).to_bits());
    assert_eq!(wrap(33_554_432.0), 0.0);
    assert_eq!(wrap(-33_554_432.0), 0.0);
    assert_eq!(wrap(16_777_216.0).to_bits(), 13_938_640_846_711_685_120);
    assert_eq!(wrap(-16_777_216.0).to_bits(), 13_938_640_846_711_685_120);
    assert_eq!(wrap(33_554_432.0 + 0.5), 0.5);
    assert!(wrap(f64::NAN).is_nan());
    assert_eq!(wrap(f64::INFINITY), f64::INFINITY);
    assert_eq!(wrap(f64::NEG_INFINITY), f64::NEG_INFINITY);
}

#[test]
fn power_of_two_handles_subnormals_and_overflow() {
    assert_eq!(power_of_two(0), 1.0);
    assert_eq!(power_of_two(-1074), f64::from_bits(1));
    assert_eq!(power_of_two(-1075), 0.0);
    assert_eq!(power_of_two(-1022), f64::MIN_POSITIVE);
    assert_eq!(power_of_two(1023), f64::from_bits(0x7fe0_0000_0000_0000));
    assert_eq!(power_of_two(1024), f64::INFINITY);
    assert_eq!(power_of_two(i32::MIN), 0.0);
    assert_eq!(power_of_two(i32::MAX), f64::INFINITY);
}

#[test]
fn gradient_table_helpers_and_bias_match_1_21_5() {
    assert_eq!(GRADIENTS.len(), 16);
    assert_eq!(GRADIENTS[12], GRADIENTS[0]);
    assert_eq!(GRADIENTS[13], GRADIENTS[9]);
    assert_eq!(GRADIENTS[14], GRADIENTS[1]);
    assert_eq!(GRADIENTS[15], GRADIENTS[11]);
    assert_eq!(smoothstep(0.25), 0.103_515_625);
    assert_eq!(smoothstep_derivative(0.5), 1.875);
    assert_eq!(lerp(0.5, 2.0, 4.0), 3.0);
    assert_eq!(clamped_lerp(1.0, 2.0, -1.0), 1.0);
    assert_eq!(clamped_lerp(1.0, 2.0, 2.0), 2.0);
    assert_eq!(clamped_lerp(1.0, 2.0, 0.5), 1.5);
    // 1.21.5 oracle: biasTowardsExtreme(0.25, 1.0).
    assert_eq!(
        bias_towards_extreme(0.25, 1.0).to_bits(),
        4_602_229_883_771_237_136
    );
    assert!(bias_towards_extreme(f64::NAN, 1.0).is_nan());
}

#[test]
fn improved_noise_seed_zero_reference_values() {
    // 1.21.5 oracle: LegacyRandomSource(0).
    let mut random = LegacyRandom::new(0);
    let noise = ImprovedNoise::new(&mut random);
    assert_eq!(random.next_long(), -6_819_959_017_335_327_829);
    assert_eq!(noise.xo.to_bits(), 4_640_787_989_073_939_081);
    assert_eq!(noise.yo.to_bits(), 4_633_863_055_005_396_500);
    assert_eq!(noise.zo.to_bits(), 4_639_945_362_322_812_801);
    // p is a permutation of 0..=255.
    let mut seen = [false; 256];
    for &value in noise.permutation() {
        assert!(!seen[value as usize]);
        seen[value as usize] = true;
    }
    assert!(seen.iter().all(|v| *v));
    assert_eq!(
        noise.noise(0.25, 0.75, -1.125).to_bits(),
        13_819_489_935_381_367_196
    );
    assert_eq!(
        noise
            .noise_with_scale(0.25, 0.75, -1.125, 0.5, 0.25)
            .to_bits(),
        13_819_489_935_381_367_196
    );
    let mut derivative = [0.0; 3];
    assert_eq!(
        noise
            .noise_with_derivative(0.25, 0.75, -1.125, &mut derivative)
            .to_bits(),
        13_819_489_935_381_367_196
    );
    assert_eq!(
        derivative.map(f64::to_bits),
        [
            4_596_392_142_280_592_975,
            4_603_904_697_864_131_536,
            13_828_061_360_301_140_686
        ]
    );
    // Accumulation adds into the caller's existing derivative contents.
    let mut accumulated = [1.0, -2.0, 0.5];
    let first = noise.noise_with_derivative(0.25, 0.75, -1.125, &mut accumulated);
    let mut expected = [1.0, -2.0, 0.5];
    for (slot, add) in expected.iter_mut().zip(derivative) {
        *slot += add;
    }
    assert_eq!(accumulated.map(f64::to_bits), expected.map(f64::to_bits));
    assert_eq!(first.to_bits(), 13_819_489_935_381_367_196);
}

#[test]
fn simplex_noise_seed_zero_reference_values() {
    // 1.21.5 oracle: LegacyRandomSource(0).
    let mut random = LegacyRandom::new(0);
    let noise = SimplexNoise::new(&mut random);
    assert_eq!(random.next_long(), -6_819_959_017_335_327_829);
    assert_eq!(noise.xo.to_bits(), 4_640_787_989_073_939_081);
    assert_eq!(noise.yo.to_bits(), 4_633_863_055_005_396_500);
    assert_eq!(noise.zo.to_bits(), 4_639_945_362_322_812_801);
    assert_eq!(
        noise.get_value_2d(0.25, 0.75).to_bits(),
        13_794_768_457_114_706_002
    );
    assert_eq!(
        noise.get_value_3d(0.25, 0.5, 0.75).to_bits(),
        4_605_388_522_478_445_051
    );
    assert!(noise.get_value_3d(f64::NAN, 0.0, 0.0).is_nan());
    // 1.21.5 oracle: huge coordinates clamp Mth.floor to Integer.MAX_VALUE;
    // the 2D corner cell sum (2^31-1)+(2^31-1) wraps to -2 as a Java int.
    assert_eq!(
        noise.get_value_2d(2147483648.0, 2147483648.0).to_bits(),
        4_517_098_486_456_383_834
    );
    assert_eq!(
        noise.get_value_3d(2147483648.0, 2147483648.0, 2147483648.0),
        0.0
    );
}

#[test]
fn perlin_modern_creation_dedups_sorts_and_skips_zero_amplitudes() {
    let mut random = LegacyRandom::new(0);
    let noise = PerlinNoise::create(&mut random, [0, -1, 0, -2, -1]).unwrap();
    assert_eq!(noise.first_octave(), -2);
    assert_eq!(noise.amplitudes(), &[1.0, 1.0, 1.0]);
    assert_eq!(noise.noise_levels().len(), 3);
    assert!(noise.noise_levels().iter().all(|level| level.is_some()));
    // An empty octave set is rejected before touching the RNG.
    let mut untouched = LegacyRandom::new(5);
    let expected = untouched.next_long();
    let mut error_rng = LegacyRandom::new(5);
    assert_eq!(
        PerlinNoise::create(&mut error_rng, []).unwrap_err(),
        NoiseError::NeedSomeOctaves
    );
    assert_eq!(error_rng.next_long(), expected);
    let mut invalid_rng = LegacyRandom::new(0);
    assert_eq!(
        PerlinNoise::create(&mut invalid_rng, [i32::MIN, 0]).unwrap_err(),
        NoiseError::TotalOctavesNeedsAtLeastOne
    );
}

#[test]
fn perlin_modern_empty_amplitudes_reference_values() {
    // 1.21.5 oracle: create(random, firstOctave=0, empty amplitudes).
    let mut random = LegacyRandom::new(0);
    let noise = PerlinNoise::create_with_amplitudes(&mut random, 0, vec![]);
    assert_eq!(random.next_long(), 4_437_113_781_045_784_766);
    assert_eq!(noise.amplitudes().len(), 0);
    assert_eq!(noise.get_value(1.0, 2.0, 3.0), 0.0);
    assert_eq!(
        noise.lowest_freq_input_factor().to_bits(),
        4_607_182_418_800_017_408
    );
    assert_eq!(
        noise.lowest_freq_value_factor().to_bits(),
        9_218_868_437_227_405_312
    );
    assert_eq!(noise.max_value().to_bits(), 0);
    assert!(noise.noise_levels().is_empty());
    // Legacy constructor with empty amplitudes succeeds for first octave 0/1
    // and fails for first octave >= 2 after creating the zero octave.
    let mut legacy = LegacyRandom::new(0);
    let ok = PerlinNoise::create_legacy_for_legacy_nether_biome(&mut legacy, 0, &[]).unwrap();
    assert!(ok.amplitudes().is_empty());
    let mut failing = LegacyRandom::new(0);
    assert_eq!(
        PerlinNoise::create_legacy_for_legacy_nether_biome(&mut failing, 2, &[]).unwrap_err(),
        NoiseError::PositiveLegacyOctaves
    );
    // The zero ImprovedNoise (3 doubles + 256 shuffle draws) was still drawn.
    let mut reference = LegacyRandom::new(0);
    let _ = ImprovedNoise::new(&mut reference);
    assert_eq!(failing.next_long(), reference.next_long());
}

#[test]
fn perlin_modern_and_legacy_reference_values() {
    // 1.21.5 oracle: LegacyRandomSource(0) with octaves 0..=-4.
    let mut random = LegacyRandom::new(0);
    let noise = PerlinNoise::create(&mut random, [0, -1, -2, -3, -4]).unwrap();
    assert_eq!(noise.first_octave(), -4);
    assert_eq!(random.next_long(), 4_437_113_781_045_784_766);
    assert_eq!(noise.max_value().to_bits(), 4_611_686_018_427_387_904);
    assert_eq!(
        noise.get_value(0.25, 0.75, -1.125).to_bits(),
        4_595_340_110_524_304_590
    );
    assert_eq!(
        noise
            .get_value_scaled(1.5, 2.5, 3.5, 0.5, 0.25, true)
            .to_bits(),
        4_595_676_911_202_831_124
    );
    assert_eq!(
        noise.max_broken_value(0.5).to_bits(),
        4_612_811_918_334_230_528
    );
    let octave0 = noise.get_octave_noise(0).unwrap();
    assert_eq!(
        octave0.noise(0.25, 0.75, -1.125).to_bits(),
        4_593_476_041_680_365_811
    );

    // 1.21.5 oracle: legacy Nether constructor(-3, [1, 0, -1, 2]).
    let mut legacy_random = LegacyRandom::new(0);
    let legacy = PerlinNoise::create_legacy_for_legacy_nether_biome(
        &mut legacy_random,
        -3,
        &[1.0, 0.0, -1.0, 2.0],
    )
    .unwrap();
    assert_eq!(legacy_random.next_long(), -1_887_448_297_265_014_273);
    assert_eq!(legacy.first_octave(), -3);
    assert_eq!(legacy.amplitudes(), &[1.0, 0.0, -1.0, 2.0]);
    assert!(legacy.noise_levels()[1].is_none());
    assert!(legacy.noise_levels()[3].is_some());
    assert_eq!(
        legacy.lowest_freq_input_factor().to_bits(),
        4_593_671_619_917_905_920
    );
    assert_eq!(
        legacy.lowest_freq_value_factor().to_bits(),
        4_602_979_059_147_804_945
    );
    assert_eq!(legacy.max_value().to_bits(), 4_607_482_658_775_175_441);
}

#[test]
fn normal_noise_reference_values_and_zero_spans() {
    // 1.21.5 oracle: modern NormalNoise.create(LegacyRandom(0), (-3, [1, 0.5, 0])).
    let mut random = LegacyRandom::new(0);
    let normal = NormalNoise::create(&mut random, NoiseParameters::new(-3, vec![1.0, 0.5, 0.0]));
    assert_eq!(random.next_long(), -6_688_467_811_848_818_630);
    assert_eq!(normal.value_factor().to_bits(), 4_607_682_818_758_614_129);
    assert_eq!(normal.max_value().to_bits(), 4_614_330_989_637_113_431);
    assert_eq!(
        normal.first().max_value().to_bits(),
        4_609_112_532_926_033_334
    );
    assert_eq!(
        normal.second().max_value().to_bits(),
        4_609_112_532_926_033_334
    );
    assert_eq!(
        normal.get_value(0.25, 0.75, -1.125).to_bits(),
        4_598_218_832_697_500_813
    );
    // 1.21.5 oracle: legacy Nether creation of the same parameters.
    let mut legacy_random = LegacyRandom::new(0);
    let legacy = NormalNoise::create_legacy_nether_biome(
        &mut legacy_random,
        NoiseParameters::new(-3, vec![1.0, 0.5, 0.0]),
    )
    .unwrap();
    assert_eq!(legacy_random.next_long(), 4_966_550_093_728_345_520);
    assert_eq!(
        legacy.get_value(0.25, 0.75, -1.125).to_bits(),
        13_824_944_608_014_897_543
    );
    // All-zero and empty amplitude lists both have the wrapped span 1.
    let mut random = LegacyRandom::new(0);
    let all_zero = NormalNoise::create(&mut random, NoiseParameters::new(-3, vec![0.0, -0.0]));
    assert_eq!(random.next_long(), -6_688_467_811_848_818_630);
    assert_eq!(all_zero.value_factor().to_bits(), 4_607_682_818_758_614_129);
    assert_eq!(all_zero.max_value().to_bits(), 0);
    assert_eq!(all_zero.get_value(1.0, 2.0, 3.0), 0.0);
    let empty = NormalNoise::create(&mut random, NoiseParameters::new(0, vec![]));
    assert_eq!(empty.value_factor().to_bits(), 4_607_682_818_758_614_129);
    // A NaN amplitude is nonzero, spans index 0 and propagates NaN.
    let mut random = LegacyRandom::new(0);
    let nan_amp = NormalNoise::create_legacy_nether_biome(
        &mut random,
        NoiseParameters::new(-3, vec![f64::NAN]),
    )
    .unwrap();
    assert_eq!(nan_amp.value_factor().to_bits(), 4_605_681_218_924_227_242);
    assert!(nan_amp.max_value().is_nan());
    assert!(nan_amp.get_value(0.25, 0.75, -1.125).is_nan());
}

#[test]
fn perlinsimplex_reference_values_and_lower_path() {
    // 1.21.5 oracle: (LegacyRandom(0), [0, -1, -2, -3, -4]).
    let mut random = LegacyRandom::new(0);
    let noise = PerlinSimplexNoise::new(&mut random, [0, -1, -2, -3, -4]).unwrap();
    assert_eq!(random.next_long(), 281_130_375_825_185_257);
    assert_eq!(
        noise.highest_freq_input_factor().to_bits(),
        4_607_182_418_800_017_408
    );
    assert_eq!(
        noise.highest_freq_value_factor().to_bits(),
        4_584_809_698_070_499_460
    );
    assert_eq!(noise.noise_levels().len(), 5);
    assert!(noise.noise_levels().iter().all(|level| level.is_some()));
    assert_eq!(
        noise.get_value(0.25, 0.75, true).to_bits(),
        4_599_405_356_991_986_531
    );
    // 1.21.5 oracle: positive max octave [0, 1] exercises the WorldgenRandom
    // lower path and does not disturb the parent's nextLong.
    let mut random = LegacyRandom::new(0);
    let positive = PerlinSimplexNoise::new(&mut random, [0, 1]).unwrap();
    assert_eq!(random.next_long(), -6_819_959_017_335_327_829);
    assert_eq!(
        positive.highest_freq_input_factor().to_bits(),
        4_611_686_018_427_387_904
    );
    assert_eq!(
        positive.highest_freq_value_factor().to_bits(),
        4_599_676_419_421_066_581
    );
    assert_eq!(
        positive.get_value(0.25, 0.75, true).to_bits(),
        4_601_186_009_591_620_757
    );
    // Empty set rejects before any RNG draw.
    let mut random = LegacyRandom::new(0);
    assert_eq!(
        PerlinSimplexNoise::new(&mut random, []).unwrap_err(),
        NoiseError::NeedSomeOctaves
    );
    assert_eq!(random.next_long(), -4_962_768_465_676_381_896);
}

#[test]
fn blended_noise_reference_values() {
    // 1.21.5 oracle: createUnseeded(0.25, 0.125, 80, 160, 8).
    let blended = BlendedNoise::create_unseeded(0.25, 0.125, 80.0, 160.0, 8.0);
    assert_eq!(blended.min_limit_noise().amplitudes().len(), 16);
    assert_eq!(blended.max_limit_noise().amplitudes().len(), 16);
    assert_eq!(blended.main_noise().amplitudes().len(), 8);
    assert_eq!(blended.min_limit_noise().first_octave(), -15);
    assert_eq!(blended.main_noise().first_octave(), -7);
    assert_eq!(blended.xz_multiplier(), 684.412 * 0.25);
    assert_eq!(blended.y_multiplier(), 684.412 * 0.125);
    assert_eq!(blended.max_value().to_bits(), 4_635_861_306_042_740_639);
    assert_eq!(blended.min_value().to_bits(), 13_859_233_342_897_516_447);
    assert_eq!(
        blended.compute(0, 0, 0).to_bits(),
        4_587_775_474_264_009_546
    );
    assert_eq!(
        blended.compute(1, 2, 3).to_bits(),
        4_584_909_552_877_644_729
    );
    assert_eq!(
        blended.compute(-17, 64, 32).to_bits(),
        13_817_963_942_694_035_502
    );
    // 1.21.5 oracle: new BlendedNoise(LegacyRandom(0), same scales).
    let mut random = LegacyRandom::new(0);
    let seeded = BlendedNoise::new(&mut random, 0.25, 0.125, 80.0, 160.0, 8.0);
    assert_eq!(random.next_long(), 5_333_348_773_809_641_467);
    assert_eq!(seeded.compute(0, 0, 0).to_bits(), 4_599_324_009_710_703_762);
    let cloned = seeded.with_new_random(&mut LegacyRandom::new(0));
    assert_eq!(cloned.compute(0, 0, 0).to_bits(), 4_599_324_009_710_703_762);
    assert_eq!(cloned.xz_scale(), 0.25);
    assert_eq!(cloned.smear_scale_multiplier(), 8.0);
}

#[test]
fn probe_seed_one_noise_value() {
    use crate::random::{LegacyRandom, WorldgenRandom};
    let mut random = WorldgenRandom::new(LegacyRandom::new(1));
    let normal = NormalNoise::create(&mut random, NoiseParameters::new(0, vec![1.0]));
    let d = f64::from(0.1f32);
    let v = normal.get_value(d, d, d);
    println!("probe f32scale d={d} v={v} bits={} idx={}", v.to_bits(), ((1.0+v)/2.0f64).clamp(0.0,0.9999)*3.0);
    let v2 = normal.get_value(0.1, 0.1, 0.1);
    println!("probe exact v2={v2}");
}
