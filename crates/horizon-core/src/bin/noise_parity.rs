//! Parity transport for the 1.21.5 double-precision noise port.
//!
//! One input line produces one output line. All doubles are passed as 16
//! hex-digit IEEE bit patterns; output doubles are unsigned decimal
//! `Double.doubleToLongBits` values (NaNs canonicalized), matching
//! `VanillaNoiseOracle.java`. RNG states are signed decimal `nextLong()`.
use horizon_core::noise::v1215::{
    BlendedNoise, ImprovedNoise, NoiseParameters, NormalNoise, PerlinNoise, PerlinSimplexNoise,
    SimplexNoise, bias_towards_extreme, mth_floor, mth_lfloor, wrap,
};
use horizon_core::random::{LegacyRandom, RandomSource, XoroshiroRandom};
use std::io::{self, BufRead, BufWriter, Write};

enum Sampler {
    Improved(ImprovedNoise),
    Simplex(SimplexNoise),
    Perlin(PerlinNoise),
    Normal(NormalNoise),
    PerlinSimplex(PerlinSimplexNoise),
    Blended(BlendedNoise),
}

fn read<T: std::str::FromStr>(
    args: &mut std::str::SplitWhitespace<'_>,
) -> Result<T, Box<dyn std::error::Error>> {
    args.next()
        .ok_or("missing argument")?
        .parse()
        .map_err(|_| "invalid argument".into())
}

fn read_double(
    args: &mut std::str::SplitWhitespace<'_>,
) -> Result<f64, Box<dyn std::error::Error>> {
    let token = args.next().ok_or("missing double")?;
    Ok(f64::from_bits(u64::from_str_radix(token, 16)?))
}

fn read_doubles(
    args: &mut std::str::SplitWhitespace<'_>,
) -> Result<Vec<f64>, Box<dyn std::error::Error>> {
    let count: usize = read(args)?;
    (0..count).map(|_| read_double(args)).collect()
}

fn read_i32s(
    args: &mut std::str::SplitWhitespace<'_>,
) -> Result<Vec<i32>, Box<dyn std::error::Error>> {
    let count: usize = read(args)?;
    (0..count).map(|_| read(args)).collect()
}

/// `Double.doubleToLongBits` canonicalizes every NaN to 0x7ff8000000000000.
fn bits(value: f64) -> u64 {
    if value.is_nan() {
        0x7ff8_0000_0000_0000
    } else {
        value.to_bits()
    }
}

fn perm_hash_bytes(p: &[u8; 256]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &value in p {
        hash ^= u64::from(value);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

fn perm_hash_ints(p: &[i32]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &value in p {
        hash ^= (value as u32 & 0xff) as u64;
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

fn write_perlin(
    out: &mut impl Write,
    id: usize,
    method: &str,
    noise: &PerlinNoise,
    next_long: i64,
) -> io::Result<()> {
    write!(
        out,
        "perlin {} {} {} {}",
        id,
        method,
        noise.first_octave(),
        noise.amplitudes().len()
    )?;
    for &amplitude in noise.amplitudes() {
        write!(out, " {}", bits(amplitude))?;
    }
    write!(
        out,
        " {} {} {} {}",
        bits(noise.lowest_freq_input_factor()),
        bits(noise.lowest_freq_value_factor()),
        bits(noise.max_value()),
        next_long
    )?;
    for level in noise.noise_levels() {
        if let Some(level) = level {
            write!(
                out,
                " 1 {} {} {} {}",
                bits(level.xo),
                bits(level.yo),
                bits(level.zo),
                perm_hash_bytes(level.permutation())
            )?;
        } else {
            write!(out, " 0")?;
        }
    }
    writeln!(out)
}

fn write_simplex_levels(out: &mut impl Write, levels: &[Option<SimplexNoise>]) -> io::Result<()> {
    for level in levels {
        if let Some(level) = level {
            write!(
                out,
                " 1 {} {} {} {}",
                bits(level.xo),
                bits(level.yo),
                bits(level.zo),
                perm_hash_ints(level.permutation())
            )?;
        } else {
            write!(out, " 0")?;
        }
    }
    Ok(())
}

fn write_blended(
    out: &mut impl Write,
    id: usize,
    mode: &str,
    noise: &BlendedNoise,
    next_long: Option<i64>,
) -> io::Result<()> {
    write!(
        out,
        "blended {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
        id,
        mode,
        bits(noise.xz_scale()),
        bits(noise.y_scale()),
        bits(noise.xz_factor()),
        bits(noise.y_factor()),
        bits(noise.smear_scale_multiplier()),
        bits(noise.xz_multiplier()),
        bits(noise.y_multiplier()),
        bits(noise.max_value()),
        bits(noise.min_value()),
        bits(noise.min_limit_noise().max_value()),
        bits(noise.max_limit_noise().max_value()),
        bits(noise.main_noise().max_value()),
        noise.min_limit_noise().first_octave(),
        noise.max_limit_noise().first_octave(),
        noise.main_noise().first_octave(),
    )?;
    match next_long {
        Some(value) => writeln!(out, " {value}"),
        None => writeln!(out, " none"),
    }
}

macro_rules! with_stream {
    ($stream:expr, $seed:expr, $rng:ident, $body:expr) => {
        match $stream {
            "legacy" => {
                let mut $rng = LegacyRandom::new($seed);
                $body
            }
            "xoroshiro" => {
                let mut $rng = XoroshiroRandom::new($seed);
                $body
            }
            _ => Err::<(), Box<dyn std::error::Error>>("unknown stream".into()),
        }
    };
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let stdin = io::stdin();
    let mut out = BufWriter::new(io::stdout().lock());
    let mut samplers: Vec<Sampler> = Vec::new();
    for line in stdin.lock().lines() {
        let line = line?;
        let mut args = line.split_whitespace();
        match args.next().ok_or("missing operation")? {
            "wrap" => {
                let value = read_double(&mut args)?;
                writeln!(out, "wrap {}", bits(wrap(value)))?;
            }
            "floor" => {
                let value = read_double(&mut args)?;
                writeln!(out, "floor {} {}", mth_floor(value), mth_lfloor(value))?;
            }
            "bias" => {
                let value = read_double(&mut args)?;
                let factor = read_double(&mut args)?;
                writeln!(out, "bias {}", bits(bias_towards_extreme(value, factor)))?;
            }
            "improved" => {
                let stream = args.next().ok_or("missing stream")?.to_owned();
                let seed: i64 = read(&mut args)?;
                with_stream!(stream.as_str(), seed, rng, {
                    let noise = ImprovedNoise::new(&mut rng);
                    let next = rng.next_long();
                    let id = samplers.len();
                    writeln!(
                        out,
                        "improved {} {} {} {} {} {}",
                        id,
                        bits(noise.xo),
                        bits(noise.yo),
                        bits(noise.zo),
                        perm_hash_bytes(noise.permutation()),
                        next
                    )?;
                    samplers.push(Sampler::Improved(noise));
                    Ok(())
                })?;
            }
            "improved_query" => {
                let id: usize = read(&mut args)?;
                let x = read_double(&mut args)?;
                let y = read_double(&mut args)?;
                let z = read_double(&mut args)?;
                let y_scale = read_double(&mut args)?;
                let y_freq = read_double(&mut args)?;
                let mut derivative = [
                    read_double(&mut args)?,
                    read_double(&mut args)?,
                    read_double(&mut args)?,
                ];
                let Sampler::Improved(noise) = &samplers[id] else {
                    return Err("expected improved sampler".into());
                };
                let plain = noise.noise(x, y, z);
                let scaled = noise.noise_with_scale(x, y, z, y_scale, y_freq);
                let with_derivative = noise.noise_with_derivative(x, y, z, &mut derivative);
                writeln!(
                    out,
                    "improved_query {} {} {} {} {} {} {}",
                    id,
                    bits(plain),
                    bits(scaled),
                    bits(with_derivative),
                    bits(derivative[0]),
                    bits(derivative[1]),
                    bits(derivative[2])
                )?;
            }
            "simplex" => {
                let stream = args.next().ok_or("missing stream")?.to_owned();
                let seed: i64 = read(&mut args)?;
                with_stream!(stream.as_str(), seed, rng, {
                    let noise = SimplexNoise::new(&mut rng);
                    let next = rng.next_long();
                    let id = samplers.len();
                    writeln!(
                        out,
                        "simplex {} {} {} {} {} {}",
                        id,
                        bits(noise.xo),
                        bits(noise.yo),
                        bits(noise.zo),
                        perm_hash_ints(noise.permutation()),
                        next
                    )?;
                    samplers.push(Sampler::Simplex(noise));
                    Ok(())
                })?;
            }
            "simplex_query" => {
                let id: usize = read(&mut args)?;
                let x = read_double(&mut args)?;
                let y = read_double(&mut args)?;
                let z = read_double(&mut args)?;
                let Sampler::Simplex(noise) = &samplers[id] else {
                    return Err("expected simplex sampler".into());
                };
                writeln!(
                    out,
                    "simplex_query {} {} {}",
                    id,
                    bits(noise.get_value_2d(x, z)),
                    bits(noise.get_value_3d(x, y, z))
                )?;
            }
            "perlin_oct" => {
                let stream = args.next().ok_or("missing stream")?.to_owned();
                let seed: i64 = read(&mut args)?;
                let octaves = read_i32s(&mut args)?;
                with_stream!(stream.as_str(), seed, rng, {
                    match PerlinNoise::create(&mut rng, octaves.iter().copied()) {
                        Ok(noise) => {
                            let next = rng.next_long();
                            let id = samplers.len();
                            write_perlin(&mut out, id, "modern", &noise, next)?;
                            samplers.push(Sampler::Perlin(noise));
                        }
                        Err(_) => {
                            writeln!(out, "perlin error {}", rng.next_long())?;
                        }
                    }
                    Ok(())
                })?;
            }
            "perlin_amps" => {
                let stream = args.next().ok_or("missing stream")?.to_owned();
                let seed: i64 = read(&mut args)?;
                let first_octave: i32 = read(&mut args)?;
                let amplitudes = read_doubles(&mut args)?;
                with_stream!(stream.as_str(), seed, rng, {
                    let noise = PerlinNoise::create_with_amplitudes(
                        &mut rng,
                        first_octave,
                        amplitudes.clone(),
                    );
                    let next = rng.next_long();
                    let id = samplers.len();
                    write_perlin(&mut out, id, "modern", &noise, next)?;
                    samplers.push(Sampler::Perlin(noise));
                    Ok(())
                })?;
            }
            "perlin_legacy_blended" => {
                let stream = args.next().ok_or("missing stream")?.to_owned();
                let seed: i64 = read(&mut args)?;
                let octaves = read_i32s(&mut args)?;
                with_stream!(stream.as_str(), seed, rng, {
                    match PerlinNoise::create_legacy_for_blended_noise(
                        &mut rng,
                        octaves.iter().copied(),
                    ) {
                        Ok(noise) => {
                            let next = rng.next_long();
                            let id = samplers.len();
                            write_perlin(&mut out, id, "legacy_blended", &noise, next)?;
                            samplers.push(Sampler::Perlin(noise));
                        }
                        Err(_) => {
                            writeln!(out, "perlin error {}", rng.next_long())?;
                        }
                    }
                    Ok(())
                })?;
            }
            "perlin_legacy_nether" => {
                let stream = args.next().ok_or("missing stream")?.to_owned();
                let seed: i64 = read(&mut args)?;
                let first_octave: i32 = read(&mut args)?;
                let amplitudes = read_doubles(&mut args)?;
                with_stream!(stream.as_str(), seed, rng, {
                    match PerlinNoise::create_legacy_for_legacy_nether_biome(
                        &mut rng,
                        first_octave,
                        &amplitudes,
                    ) {
                        Ok(noise) => {
                            let next = rng.next_long();
                            let id = samplers.len();
                            write_perlin(&mut out, id, "legacy_nether", &noise, next)?;
                            samplers.push(Sampler::Perlin(noise));
                        }
                        Err(_) => {
                            writeln!(out, "perlin error {}", rng.next_long())?;
                        }
                    }
                    Ok(())
                })?;
            }
            "perlin_get" => {
                let id: usize = read(&mut args)?;
                let x = read_double(&mut args)?;
                let y = read_double(&mut args)?;
                let z = read_double(&mut args)?;
                let Sampler::Perlin(noise) = &samplers[id] else {
                    return Err("expected perlin sampler".into());
                };
                writeln!(out, "perlin_get {} {}", id, bits(noise.get_value(x, y, z)))?;
            }
            "perlin_scaled" => {
                let id: usize = read(&mut args)?;
                let x = read_double(&mut args)?;
                let y = read_double(&mut args)?;
                let z = read_double(&mut args)?;
                let y_scale = read_double(&mut args)?;
                let y_freq = read_double(&mut args)?;
                let fix_y: i32 = read(&mut args)?;
                let Sampler::Perlin(noise) = &samplers[id] else {
                    return Err("expected perlin sampler".into());
                };
                writeln!(
                    out,
                    "perlin_scaled {} {}",
                    id,
                    bits(noise.get_value_scaled(x, y, z, y_scale, y_freq, fix_y != 0))
                )?;
            }
            "perlin_broken" => {
                let id: usize = read(&mut args)?;
                let d = read_double(&mut args)?;
                let Sampler::Perlin(noise) = &samplers[id] else {
                    return Err("expected perlin sampler".into());
                };
                writeln!(
                    out,
                    "perlin_broken {} {}",
                    id,
                    bits(noise.max_broken_value(d))
                )?;
            }
            "perlin_octave" => {
                let id: usize = read(&mut args)?;
                let index: i32 = read(&mut args)?;
                let x = read_double(&mut args)?;
                let y = read_double(&mut args)?;
                let z = read_double(&mut args)?;
                let y_scale = read_double(&mut args)?;
                let y_freq = read_double(&mut args)?;
                let Sampler::Perlin(noise) = &samplers[id] else {
                    return Err("expected perlin sampler".into());
                };
                match noise.get_octave_noise(index) {
                    None => writeln!(out, "perlin_octave {} null", id)?,
                    Some(level) => writeln!(
                        out,
                        "perlin_octave {} present {} {} {} {} {} {}",
                        id,
                        bits(level.xo),
                        bits(level.yo),
                        bits(level.zo),
                        perm_hash_bytes(level.permutation()),
                        bits(level.noise(x, y, z)),
                        bits(level.noise_with_scale(x, y, z, y_scale, y_freq))
                    )?,
                }
            }
            "normal_create" => {
                let stream = args.next().ok_or("missing stream")?.to_owned();
                let seed: i64 = read(&mut args)?;
                let legacy: i32 = read(&mut args)?;
                let first_octave: i32 = read(&mut args)?;
                let amplitudes = read_doubles(&mut args)?;
                with_stream!(stream.as_str(), seed, rng, {
                    let parameters = NoiseParameters::new(first_octave, amplitudes);
                    let result: Result<NormalNoise, _> = if legacy != 0 {
                        NormalNoise::create_legacy_nether_biome(&mut rng, parameters)
                    } else {
                        Ok(NormalNoise::create(&mut rng, parameters))
                    };
                    match result {
                        Ok(noise) => {
                            let next = rng.next_long();
                            let id = samplers.len();
                            writeln!(
                                out,
                                "normal {} {} {} {} {} {}",
                                id,
                                bits(noise.value_factor()),
                                bits(noise.max_value()),
                                bits(noise.first().max_value()),
                                bits(noise.second().max_value()),
                                next
                            )?;
                            samplers.push(Sampler::Normal(noise));
                        }
                        Err(_) => {
                            writeln!(out, "normal error {}", rng.next_long())?;
                        }
                    }
                    Ok(())
                })?;
            }
            "normal_get" => {
                let id: usize = read(&mut args)?;
                let x = read_double(&mut args)?;
                let y = read_double(&mut args)?;
                let z = read_double(&mut args)?;
                let Sampler::Normal(noise) = &samplers[id] else {
                    return Err("expected normal sampler".into());
                };
                writeln!(out, "normal_get {} {}", id, bits(noise.get_value(x, y, z)))?;
            }
            "perlinsimplex" => {
                let stream = args.next().ok_or("missing stream")?.to_owned();
                let seed: i64 = read(&mut args)?;
                let octaves = read_i32s(&mut args)?;
                with_stream!(stream.as_str(), seed, rng, {
                    match PerlinSimplexNoise::new(&mut rng, octaves.iter().copied()) {
                        Ok(noise) => {
                            let next = rng.next_long();
                            let id = samplers.len();
                            write!(
                                out,
                                "perlinsimplex {} {} {} {}",
                                id,
                                bits(noise.highest_freq_input_factor()),
                                bits(noise.highest_freq_value_factor()),
                                next
                            )?;
                            write_simplex_levels(&mut out, noise.noise_levels())?;
                            writeln!(out)?;
                            samplers.push(Sampler::PerlinSimplex(noise));
                        }
                        Err(_) => {
                            writeln!(out, "perlinsimplex error {}", rng.next_long())?;
                        }
                    }
                    Ok(())
                })?;
            }
            "perlinsimplex_get" => {
                let id: usize = read(&mut args)?;
                let x = read_double(&mut args)?;
                let z = read_double(&mut args)?;
                let use_offset: i32 = read(&mut args)?;
                let Sampler::PerlinSimplex(noise) = &samplers[id] else {
                    return Err("expected perlin simplex sampler".into());
                };
                writeln!(
                    out,
                    "perlinsimplex_get {} {}",
                    id,
                    bits(noise.get_value(x, z, use_offset != 0))
                )?;
            }
            "blended_unseeded" => {
                let xz_scale = read_double(&mut args)?;
                let y_scale = read_double(&mut args)?;
                let xz_factor = read_double(&mut args)?;
                let y_factor = read_double(&mut args)?;
                let smear = read_double(&mut args)?;
                let noise =
                    BlendedNoise::create_unseeded(xz_scale, y_scale, xz_factor, y_factor, smear);
                let id = samplers.len();
                write_blended(&mut out, id, "unseeded", &noise, None)?;
                samplers.push(Sampler::Blended(noise));
            }
            "blended_seeded" => {
                let stream = args.next().ok_or("missing stream")?.to_owned();
                let seed: i64 = read(&mut args)?;
                let xz_scale = read_double(&mut args)?;
                let y_scale = read_double(&mut args)?;
                let xz_factor = read_double(&mut args)?;
                let y_factor = read_double(&mut args)?;
                let smear = read_double(&mut args)?;
                with_stream!(stream.as_str(), seed, rng, {
                    let noise =
                        BlendedNoise::new(&mut rng, xz_scale, y_scale, xz_factor, y_factor, smear);
                    let next = rng.next_long();
                    let id = samplers.len();
                    write_blended(&mut out, id, "seeded", &noise, Some(next))?;
                    samplers.push(Sampler::Blended(noise));
                    Ok(())
                })?;
            }
            "blended_clone" => {
                let source: usize = read(&mut args)?;
                let stream = args.next().ok_or("missing stream")?.to_owned();
                let seed: i64 = read(&mut args)?;
                let Sampler::Blended(original) = &samplers[source] else {
                    return Err("expected blended sampler".into());
                };
                let (xz_scale, y_scale, xz_factor, y_factor, smear) = (
                    original.xz_scale(),
                    original.y_scale(),
                    original.xz_factor(),
                    original.y_factor(),
                    original.smear_scale_multiplier(),
                );
                with_stream!(stream.as_str(), seed, rng, {
                    let noise =
                        BlendedNoise::new(&mut rng, xz_scale, y_scale, xz_factor, y_factor, smear);
                    let next = rng.next_long();
                    let id = samplers.len();
                    write_blended(&mut out, id, "clone", &noise, Some(next))?;
                    samplers.push(Sampler::Blended(noise));
                    Ok(())
                })?;
            }
            "blended_compute" => {
                let id: usize = read(&mut args)?;
                let count: usize = read(&mut args)?;
                let Sampler::Blended(noise) = &samplers[id] else {
                    return Err("expected blended sampler".into());
                };
                write!(out, "blended_compute {}", id)?;
                for _ in 0..count {
                    let x: i32 = read(&mut args)?;
                    let y: i32 = read(&mut args)?;
                    let z: i32 = read(&mut args)?;
                    write!(out, " {}", bits(noise.compute(x, y, z)))?;
                }
                writeln!(out)?;
            }
            _ => return Err("unknown operation".into()),
        }
        if args.next().is_some() {
            return Err("extra argument".into());
        }
    }
    out.flush()?;
    Ok(())
}
