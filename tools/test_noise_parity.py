#!/usr/bin/env python3
"""Compare Horizon's 1.21.5 double-precision noise port with the vanilla JARs."""
import argparse
from collections import Counter
import json
import math
import os
from pathlib import Path
import platform
import random
import struct
import subprocess

try:
    from . import lab, test_rust_parity
except ImportError:
    import lab
    import test_rust_parity


def number(value):
    return struct.pack(">d", value).hex()


def numbers(values):
    return " ".join(map(number, values))


def raw_bits(word):
    return struct.pack(">Q", word & 0xffffffffffffffff).hex()


def i32(value):
    value &= 0xffffffff
    return value - 0x100000000 if value >= 0x80000000 else value


I32_MIN = -(2**31)
I32_MAX = 2**31 - 1
I64_MIN = -(2**63)
I64_MAX = 2**63 - 1


def special_doubles():
    half = math.nextafter(2**24, 0)
    return [
        0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 1e-7, -1e-7,
        float.fromhex("0x0.0000000000001p-1022"), 1e-200, -1e-200,
        2**24, -(2**24), half, -half, math.nextafter(half, 0),
        math.nextafter(-half, -math.inf), 2**25, -(2**25),
        2147483647.0, -2147483648.0, 1e100, -1e100,
        float("inf"), float("-inf"), float("nan"),
        3e9, -3e9, 2**31, -(2**31), 2**63, -(2**63),
        3.3554432e7, -3.3554432e7,
        math.nextafter(3.3554432e7, 0.0),
        math.nextafter(-3.3554432e7, -math.inf),
        1e-300, -1e-300, 1.5, -1.5,
    ]


def perlin_oct_status(octaves):
    ordered = sorted(set(octaves))
    if not ordered:
        return False, None
    neg_first = i32(-ordered[0])
    total = i32(neg_first + ordered[-1] + 1)
    if total < 1:
        return False, None
    return True, total


def legacy_perlin_status(first_octave, amplitudes):
    """Predicts whether 1.21.5's legacy Perlin constructor succeeds.

    Only used to assign sampler ids; the oracle remains the source of truth.
    Inputs whose Java loop would be astronomical (our port's work bound) are
    never emitted to the corpus.
    """
    count = len(amplitudes)
    zero_index = i32(-first_octave)
    if i32(zero_index - 1) >= 4096:
        return False
    created = 0
    if 0 <= zero_index < count and amplitudes[zero_index] != 0.0:
        created += 1
    for index in range(zero_index - 1, -1, -1):
        if index < count and amplitudes[index] != 0.0:
            created += 1
    nonzero = sum(1 for value in amplitudes if value != 0.0)
    if created != nonzero:
        return False
    if zero_index < count - 1:
        return False
    return True


def legacy_blended_status(octaves):
    """Predicts PerlinNoise.createLegacyForBlendedNoise(first) success."""
    ordered = sorted(set(octaves))
    if not ordered:
        return False
    neg_first = i32(-ordered[0])
    total = i32(neg_first + ordered[-1] + 1)
    if total < 1:
        return False
    amplitudes = [0.0] * total
    for value in ordered:
        amplitudes[i32(value + neg_first)] = 1.0
    first_octave = i32(-neg_first)
    return legacy_perlin_status(first_octave, amplitudes)


def perlinsimplex_status(octaves):
    ordered = sorted(set(octaves))
    if not ordered:
        return False
    neg_first = i32(-ordered[0])
    total = i32(neg_first + ordered[-1] + 1)
    return total >= 1


def blended_grid(origin, sizes, step):
    points = []
    for z in range(sizes[2]):
        for y in range(sizes[1]):
            for x in range(sizes[0]):
                points.append((origin[0] + x * step[0],
                               origin[1] + y * step[1],
                               origin[2] + z * step[2]))
    return points


def corpus():
    rng = random.Random(0x484f52495a4f4e4e4f495345)
    specials = special_doubles()
    seeds = [I64_MIN, -1, 0, 1, 42, 1234567890123, I64_MAX,
             *[rng.randrange(I64_MIN, I64_MAX + 1) for _ in range(9)]]
    streams = ["legacy", "xoroshiro"]

    # Mth.floor/lfloor and PerlinNoise.wrap.
    for value in specials:
        yield "wrap " + number(value)
    for multiple in [-17, -3, -2, -1, 0, 1, 2, 3, 17, 1000]:
        base = multiple * 2**25
        for delta in [-1.0, -0.5, -1e-7, 0.0, 1e-7, 0.5, 1.0]:
            yield "wrap " + number(base + delta)
    for _ in range(800):
        yield "wrap " + raw_bits(rng.getrandbits(64))
    for _ in range(800):
        yield "wrap " + number(rng.uniform(-1e10, 1e10))
    for _ in range(300):
        yield "wrap " + number(rng.uniform(-1e25, 1e25))

    floor_values = specials + [
        -2147483649.0, -2147483648.5, -2147483648.0, 2147483647.5,
        2147483648.0, 2147483649.0, -9223372036854775809.0,
        -9223372036854777856.0, float(-(2**63)), float(2**63),
        math.nextafter(float(-(2**63)), -math.inf),
        math.nextafter(float(-(2**63)), 0.0), math.nextafter(2.0**63, 0.0),
        2.0**63,
    ]
    for value in floor_values:
        yield "floor " + number(value)
    for _ in range(400):
        yield "floor " + raw_bits(rng.getrandbits(64))

    # NoiseUtils.biasTowardsExtreme.
    bias_values = specials + [0.25, -0.25, 0.75, -0.75, 3.0, -3.0, 10.0,
                              -10.0, 0.123456789, 1e-7, -1e-7, 5000.0,
                              -5000.0, float("nan"), float("inf"),
                              float("-inf")]
    bias_factors = [0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 1e-7, 1e100,
                    -1e100, float("inf"), float("-inf"), float("nan")]
    for index, value in enumerate(bias_values):
        yield f"bias {number(value)} {number(bias_factors[index % len(bias_factors)])}"
    for value in bias_values:
        for factor in bias_factors[:4]:
            yield f"bias {number(value)} {number(factor)}"
    for _ in range(120):
        value = rng.uniform(-5000.0, 5000.0)
        factor = rng.choice([0.0, 0.5, -1.0, 2.0, 1e-5, 1e5])
        yield f"bias {number(value)} {number(factor)}"

    # ImprovedNoise: RNG/offsets/permutation, noise, scaled noise, derivatives.
    next_id = 0
    improved_scale_pairs = [
        (0.0, 0.0), (-0.0, 0.0), (0.0, -0.0), (1.0, 0.0), (0.0, 1.0),
        (-0.0, 1.0), (1e-7, -1e-7), (-2.0, 0.5), (0.5, -1.0),
        (float("inf"), 0.0), (float("inf"), float("inf")),
        (float("nan"), 0.5), (1e100, 1e100), (1e-200, 1e-200),
        (1.0, 1.0), (-0.0, float("nan")),
    ]
    derivative_starts = [
        (0.0, 0.0, 0.0), (-0.0, 1.0, -1.0), (1e100, -1e100, 1e-200),
        (float("inf"), float("nan"), -2.5), (3.5, -7.25, 0.125),
    ]
    for index in range(16):
        stream = streams[index % 2]
        seed = seeds[index % len(seeds)]
        yield f"improved {stream} {seed}"
        sampler_id = next_id
        next_id += 1
        points = [
            (0.0, 0.0, 0.0), (0.25, 0.75, -1.125), (-1.5, 2.5, 3.5),
            (1e-7, 1e-7, 1e-7), (0.5, 0.5, 0.5),
            (-0.0, -0.0, -0.0), (1e100, -1e100, 2**31),
            (float("inf"), 0.0, 0.0), (float("nan"), 0.5, 0.5),
            (-30000000.0, 64.0, 30000000.0),
        ]
        for step in range(22):
            if step < len(points):
                x, y, z = points[step]
            elif step % 3 == 0:
                x = rng.choice(specials)
                y = rng.choice(specials)
                z = rng.choice(specials)
            else:
                magnitude = rng.choice([1.0, 16.0, 10000.0, 3e7, 2**31])
                x = rng.uniform(-magnitude, magnitude)
                y = rng.uniform(-magnitude, magnitude)
                z = rng.uniform(-magnitude, magnitude)
            y_scale, y_freq = improved_scale_pairs[step % len(improved_scale_pairs)]
            if step % 4 == 0:
                y_scale, y_freq = rng.choice(improved_scale_pairs)
            der = derivative_starts[step % len(derivative_starts)]
            if step % 5 == 0:
                der = tuple(rng.uniform(-10, 10) for _ in range(3))
            yield (f"improved_query {sampler_id} "
                   + numbers([x, y, z, y_scale, y_freq, *der]))

    # SimplexNoise: 2D/3D values, offsets, permutations, huge coordinates.
    for index in range(16):
        stream = streams[index % 2]
        seed = seeds[(index + 3) % len(seeds)]
        yield f"simplex {stream} {seed}"
        sampler_id = next_id
        next_id += 1
        tie_points = [(0.25, 0.25, 0.25), (-0.5, -0.5, -0.5),
                      (1.0, -1.0, 1.0), (2.0, 2.0, -2.0)]
        huge_points = [
            # 2D int sums overflow/wrap like Java before widening: 2^30 + F2
            # skew pushes both floors near 1.86e9 (sum > 2^31), and 2^31 clamps
            # both floors to Integer.MAX_VALUE (wrapping sum to -2).
            (1073741824.0, 0.0, 1073741824.0),
            (2147483648.0, 0.0, 2147483648.0),
            (2147483647.0, 0.0, 2147483647.0),
            (-2147483648.0, 0.0, -2147483648.0),
            (-1e100, 0.0, -1e100),
            (2147483648.0, 2147483648.0, 2147483648.0),
            (-2147483648.0, -2147483648.0, -2147483648.0),
            (1500000000.0, 1500000000.0, 1500000000.0),
            (float("inf"), 0.0, float("inf")),
            (float("-inf"), 0.0, float("-inf")),
            (float("nan"), 0.0, 0.0),
            (30000000.0, -30000000.0, 30000000.0),
        ]
        explicit_points = tie_points + huge_points
        for step in range(34):
            if step < len(explicit_points):
                x, y, z = explicit_points[step]
            elif step < len(explicit_points) + len(specials[:8]):
                value = specials[step - len(explicit_points)]
                axis = step % 4
                x = value if axis in (0, 3) else 0.0
                y = value if axis in (1, 3) else 0.0
                z = value if axis in (2, 3) else 0.0
            elif step % 4 == 0:
                x = rng.choice(specials)
                y = rng.choice(specials)
                z = rng.choice(specials)
            else:
                magnitude = rng.choice([1.0, 16.0, 10000.0, 3e7, 2**31])
                x = rng.uniform(-magnitude, magnitude)
                y = rng.uniform(-magnitude, magnitude)
                z = rng.uniform(-magnitude, magnitude)
            yield f"simplex_query {sampler_id} " + numbers([x, y, z])

    # PerlinNoise.create(random, list of octaves), including validation errors.
    octave_sets = [
        [], [0], [-1], [1], [5], [-15], [0, -1, -2, -3, -4],
        list(range(-15, 1)), list(range(-7, 1)), [0, 1], [0, 1, 2],
        [1, 2], [2, 3], [-1, 0, 1], [0, 2], [-3, 0, 2], [-5, -3, -1],
        [0, -1, 0, -1, 2, -1], [3, 3, 3], list(range(-31, 1)),
        list(range(-16, 16)), [-16, 0, 16], [I32_MIN],
        [I32_MIN, 0], [0, I32_MAX], [-1, I32_MAX], [I32_MIN, -1],
        [I32_MIN, I32_MAX],
    ]
    perlin_points = [
        (0.25, 0.75, -1.125), (0.0, 0.0, 0.0), (1.5, -2.5, 3.5),
        (3e7, -64.0, -3e7), (-0.0, 0.5, -0.5),
        (2147483648.0, -2147483648.0, 1e100),
        (-1e100, 1e100, -1e100),
        (float("inf"), 0.0, 0.0), (float("nan"), 0.25, 0.75),
    ]
    perlin_scaled_cases = [
        (0.25, 0.75, -1.125, 0.5, 0.25, 0),
        (0.25, 0.75, -1.125, 0.5, 0.25, 1),
        (1.5, -2.5, 3.5, 1.0, 1.0, 1),
        (2.5, 1.5, -0.5, -0.0, -0.0, 0),
        (0.5, 0.5, 0.5, float("nan"), 0.5, 0),
        (0.5, 0.5, 0.5, float("inf"), float("-inf"), 1),
        (0.5, 0.5, 0.5, 1e-7, -1e-7, 1),
        (1e100, -1e100, 1e-100, 1.0, 2.0, 0),
    ]
    for index, octaves in enumerate(octave_sets):
        stream = streams[index % 2]
        seed = seeds[(index + 5) % len(seeds)]
        yield f"perlin_oct {stream} {seed} {len(octaves)} " + " ".join(map(str, octaves))
        ok, amp_count = perlin_oct_status(octaves)
        if not ok:
            continue
        sampler_id = next_id
        next_id += 1
        for point in perlin_points:
            yield f"perlin_get {sampler_id} " + numbers(point)
        for case in perlin_scaled_cases:
            yield f"perlin_scaled {sampler_id} " + numbers(case[:5]) + f" {case[5]}"
        for d in [0.0, -2.0, 1.0, 1e100, float("nan")]:
            yield f"perlin_broken {sampler_id} {number(d)}"
        if amp_count > 0:
            indices = sorted({0, (amp_count - 1) // 2, amp_count - 1})
            for octave_index in indices:
                yield (f"perlin_octave {sampler_id} {octave_index} "
                       + numbers([0.25, 0.75, -1.125, 0.5, 0.25]))

    # PerlinNoise.create(random, firstOctave, amplitudes) explicit amplitudes.
    amplitude_cases = [
        (0, []), (-5, []), (5, []), (I32_MIN, []), (I32_MAX, []),
        (0, [1.0]), (-1, [1.0]), (-5, [1.0]), (5, [1.0]),
        (I32_MIN, [1.0]), (I32_MAX, [1.0, 1.0]), (-1074, [1.0]),
        (-1075, [1.0]), (-1022, [1.0]), (1023, [1.0]), (1024, [1.0]),
        (0, [0.0]), (0, [-0.0]), (0, [0.0, 0.0, 0.0]),
        (-2, [1.0, 0.5]), (-2, [0.5, 0.0, 2.0]),
        (-2, [-1.0, 2.5, -0.5]), (-3, [float("nan")]),
        (-3, [float("nan"), 1.0, 0.0]),
        (-3, [1.0, 0.0, float("nan"), 0.0]),
        (0, [float("inf"), float("-inf"), 0.0]),
        (1, [1e-200, 1e200, -0.0, 1.0]),
        (0, [1.0, 0.0, 0.0, 0.0, 0.0]),
        (0, [1e308, 1e308]), (2, [1.0, -0.0, float("nan"), 1e-7]),
    ]
    for index, (first_octave, amplitudes) in enumerate(amplitude_cases):
        stream = streams[index % 2]
        seed = seeds[(index + 7) % len(seeds)]
        yield (f"perlin_amps {stream} {seed} {first_octave} {len(amplitudes)} "
               + numbers(amplitudes))
        sampler_id = next_id
        next_id += 1
        for point in perlin_points[:5]:
            yield f"perlin_get {sampler_id} " + numbers(point)
        for case in perlin_scaled_cases[:4]:
            yield f"perlin_scaled {sampler_id} " + numbers(case[:5]) + f" {case[5]}"
        for d in [0.0, 2.0, float("nan")]:
            yield f"perlin_broken {sampler_id} {number(d)}"
        if amplitudes:
            for octave_index in sorted({0, len(amplitudes) - 1}):
                yield (f"perlin_octave {sampler_id} {octave_index} "
                       + numbers([0.25, 0.75, -1.125, 0.5, 0.25]))

    # PerlinNoise.createLegacyForBlendedNoise: construction draws and errors.
    legacy_blended_sets = [
        list(range(-15, 1)), list(range(-7, 1)), list(range(-3, 1)),
        [0], [-1], [-2, -1, 0], [0, -1, -2, 0, -1], [], [0, 1], [-1, 1],
        [-5, -3, -1], [1, 2], [0, I32_MAX], [-1, I32_MAX], [I32_MAX],
    ]
    for index, octaves in enumerate(legacy_blended_sets):
        stream = streams[index % 2]
        seed = seeds[(index + 9) % len(seeds)]
        yield (f"perlin_legacy_blended {stream} {seed} {len(octaves)} "
               + " ".join(map(str, octaves)))
        if not legacy_blended_status(octaves):
            continue
        sampler_id = next_id
        next_id += 1
        yield f"perlin_get {sampler_id} " + numbers([0.25, 0.75, -1.125])
        yield f"perlin_scaled {sampler_id} " + numbers([1.5, 2.5, 3.5, 0.5, 0.25]) + " 1"
        yield f"perlin_broken {sampler_id} {number(0.5)}"
        yield (f"perlin_octave {sampler_id} 0 "
               + numbers([0.25, 0.75, -1.125, 0.5, 0.25]))

    # PerlinNoise.createLegacyForLegacyNetherBiome: success and failure draws.
    legacy_nether_cases = [
        (-7, [1.0, 1.0]), (-8, [1.0, 1.0, 1.0]),
        (-3, [1.0, 0.0, 0.0, 0.9]), (-6, [1.0, 1.0, 0.0, 1.0]),
        (-8, [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.013333333333333334]),
        (-3, [0.0, 0.0, 0.0]), (-1, [1.0]), (-1, [0.0, 0.0]),
        (-2, [1.0, 1.0, 1.0]), (0, []), (1, []), (-2, [1.0, 0.0, 2.0]),
        (-16, [1.0] * 16), (-1, [float("nan")]), (-1, [0.0]),
        (-1, [0.0, 1.0]), (-2, [0.0, 1.0, 0.0]),
        (-2, [1.0, 0.0, 0.0]), (-2, [1.0, 1.0, 0.0]),
        (-2, [1.0, 0.0, 1.0]), (-4, [1.0, 1.0]),
        (-4, [0.0, 0.0]),
        # Failures after draws (zero noise and/or skipOctave and/or level).
        (-2, []), (2, []), (1, [1.0]), (2, [0.0]), (5, [1.0]),
        (-2, [1.0, 0.0, 0.0, 1.0]), (-2, [1.0, 1.0, 1.0, 1.0]),
        (I32_MAX, [1.0]), (I32_MAX, []),
    ]
    for index, (first_octave, amplitudes) in enumerate(legacy_nether_cases):
        stream = streams[index % 2]
        seed = seeds[(index + 11) % len(seeds)]
        yield (f"perlin_legacy_nether {stream} {seed} {first_octave} "
               f"{len(amplitudes)} " + numbers(amplitudes))
        if not legacy_perlin_status(first_octave, amplitudes):
            continue
        sampler_id = next_id
        next_id += 1
        yield f"perlin_get {sampler_id} " + numbers([0.25, 0.75, -1.125])
        yield f"perlin_scaled {sampler_id} " + numbers([1.5, 2.5, 3.5, 0.5, 0.25]) + " 0"
        yield f"perlin_broken {sampler_id} {number(-0.5)}"
        if amplitudes:
            yield (f"perlin_octave {sampler_id} 0 "
                   + numbers([0.25, 0.75, -1.125, 0.5, 0.25]))

    # NormalNoise: all named parameters from noises.json plus synthetic lists.
    noises_path = lab.RESOURCES / "worldgen/noises.json"
    raw_noises = json.loads(noises_path.read_text(encoding="utf-8"))
    named_noises = []
    for name in sorted(raw_noises):
        spec = raw_noises[name]
        if isinstance(spec, str):
            spec = json.loads(spec)
        if "firstOctave" in spec or "amplitudes" in spec:
            # Native 1.21.5 NoiseParameters form.
            first_octave = int(spec["firstOctave"])
            amplitudes = [float(value) for value in spec["amplitudes"]]
        else:
            # Prepared 26.3 form.
            first_octave = int(spec["base_octave"])
            count = int(spec.get("octave_count", 1))
            amplitudes = spec.get("amplitude_modifiers")
            if amplitudes is None:
                amplitudes = [1.0] * count
            amplitudes = [float(value) for value in amplitudes]
        named_noises.append((name, first_octave, amplitudes))

    normal_points = [
        (0.0, 0.0, 0.0), (-17.25, 64.125, 32.5), (0.25, 0.0, 0.75),
        (1.5, -2.5, 3.5), (-0.0, -0.0, -0.0), (1e100, 0.0, -1e100),
        (float("inf"), 0.0, 0.0), (float("nan"), 0.25, 0.75),
    ]

    def emit_normal(stream, seed, legacy, first_octave, amplitudes, query_count):
        nonlocal next_id
        yield (f"normal_create {stream} {seed} {1 if legacy else 0} "
               f"{first_octave} {len(amplitudes)} " + numbers(amplitudes))
        if legacy:
            if first_octave == I32_MIN:
                return
            if not legacy_perlin_status(first_octave, amplitudes):
                return
        sampler_id = next_id
        next_id += 1
        for point in normal_points[:query_count]:
            yield f"normal_get {sampler_id} " + numbers(point)

    for index, (_, first_octave, amplitudes) in enumerate(named_noises):
        seed = seeds[index % len(seeds)]
        stream = streams[index % 2]
        yield from emit_normal(stream, seed, False, first_octave, amplitudes, 4)
        yield from emit_normal(stream, seed ^ 0x5555555555555555, True,
                               first_octave, amplitudes, 3)

    synthetic_normal = [
        (-3, []), (0, []), (1, []), (2, []), (-1, []), (5, []),
        (I32_MIN, []), (I32_MAX, []),
        (-3, [0.0]), (-3, [-0.0]), (0, [0.0, 0.0, 0.0]), (-5, [0.0, 0.0]),
        (-3, [1.0]), (-3, [0.0, 1.0, 0.0, 1.0]), (-3, [1.0, 0.0, 2.0]),
        (-3, [float("nan")]), (-3, [float("nan"), 0.0, 1.0]),
        (0, [float("inf"), float("-inf"), 0.0]),
        (1, [1.0, 1.0]), (2, [1.0, 1.0]), (-1, [1.0, 1.0]),
        (-2, [1.0, 1.0, 1.0]), (I32_MIN, [1.0]), (I32_MAX, [1.0]),
        (I32_MAX, [1.0, 1.0]), (-4, [1e200, 1e-200, -1.0]),
        (0, [-1.0, -2.0, 0.5]),
    ]
    for index, (first_octave, amplitudes) in enumerate(synthetic_normal):
        seed = seeds[(index + 17) % len(seeds)]
        stream = streams[index % 2]
        yield from emit_normal(stream, seed, False, first_octave, amplitudes, 3)
        if first_octave != I32_MIN:
            yield from emit_normal(stream, seed ^ 0x3333333333333333, True,
                                   first_octave, amplitudes, 3)

    # PerlinSimplexNoise: octave selection, WorldgenRandom lower path, errors.
    perlinsimplex_sets = [
        [0], [-1], [-4, -3, -2, -1], [0, -1, -2, -3, -4],
        list(range(-15, 1)), [0, 1], [0, 1, 2], [2, 3], [1, 2], [1], [3],
        [-1, 1], [-5, -7], [-1, 0, 1], [0, -1, 0, -2, 1, -1], [0, 2],
        [-3, -1], [-2, 0], [2, 3, 5], list(range(-31, 1)),
        list(range(-3, 4)), [0, 4], [5, 6], [0, 1024],
        [], [I32_MIN, 0], [0, I32_MAX], [I32_MIN, -1],
    ]
    perlinsimplex_points = [
        (0.25, 0.75), (0.0, 0.0), (1.5, -2.25), (-0.0, -0.0),
        (3e7, -3e7), (2**31, -(2**31)), (1e100, -1e100),
        (float("inf"), 0.0), (float("nan"), 0.5),
    ]
    for index, octaves in enumerate(perlinsimplex_sets):
        stream = streams[index % 2]
        seed = seeds[(index + 13) % len(seeds)]
        yield (f"perlinsimplex {stream} {seed} {len(octaves)} "
               + " ".join(map(str, octaves)))
        if not perlinsimplex_status(octaves):
            continue
        sampler_id = next_id
        next_id += 1
        point_count = 3 if octaves == [0, 1024] else len(perlinsimplex_points)
        for step, (x, z) in enumerate(perlinsimplex_points[:point_count]):
            use_offset = 1 if (step + index) % 2 else 0
            yield f"perlinsimplex_get {sampler_id} {numbers([x, z])} {use_offset}"
            yield f"perlinsimplex_get {sampler_id} {numbers([x, z])} {1 - use_offset}"

    # BlendedNoise: parameters, creation modes, special coordinates and grids.
    blended_known = [
        (0.25, 0.125, 80.0, 160.0, 8.0),
        (0.25, 0.375, 80.0, 60.0, 8.0),
        (0.25, 0.25, 80.0, 160.0, 4.0),
        (0.001, 0.001, 0.001, 0.001, 1.0),
        (1000.0, 1000.0, 1000.0, 1000.0, 8.0),
        (0.5, 1000.0, 0.001, 1000.0, 1.0),
        (1000.0, 0.001, 1000.0, 0.001, 8.0),
        (-0.0, 0.0, 1.0, 1.0, 1.0),
        (0.0, -0.0, -1.0, 2.0, -1.0),
        (float("nan"), 0.5, 80.0, 160.0, 8.0),
        (float("inf"), 1.0, -2.0, 3.0, 4.0),
    ]
    blended_special_coords = [
        (0, 0, 0), (1, 2, 3), (-17, 64, 32), (-64, -64, -64),
        (30000000, 128, -30000000), (-30000000, -64, 30000000),
        (I32_MAX, 0, I32_MIN), (I32_MIN, 0, I32_MAX),
        (1875000, -64, 1875000), (-1, -1, -1), (0, -64, 0), (0, 320, 0),
    ]
    blended_ids = []

    def emit_blended_computes(sampler_id):
        yield (f"blended_compute {sampler_id} {len(blended_special_coords)} "
               + " ".join(f"{x} {y} {z}" for x, y, z in blended_special_coords))
        grid1 = blended_grid((-17, -64, 32), (2, 5, 2), (4, 8, 4))
        yield (f"blended_compute {sampler_id} {len(grid1)} "
               + " ".join(f"{x} {y} {z}" for x, y, z in grid1))
        grid2 = blended_grid((-100, 0, 250), (2, 3, 2), (-7, 37, 13))
        yield (f"blended_compute {sampler_id} {len(grid2)} "
               + " ".join(f"{x} {y} {z}" for x, y, z in grid2))
        random_points = [
            (rng.randrange(-10000, 10001), rng.randrange(-64, 321),
             rng.randrange(-10000, 10001))
            for _ in range(8)
        ]
        yield (f"blended_compute {sampler_id} {len(random_points)} "
               + " ".join(f"{x} {y} {z}" for x, y, z in random_points))

    for params in blended_known[:6]:
        yield "blended_unseeded " + numbers(params)
        sampler_id = next_id
        next_id += 1
        blended_ids.append(sampler_id)
        yield from emit_blended_computes(sampler_id)

    seeded_params = blended_known + [
        blended_known[0], blended_known[1], blended_known[2],
    ]
    for index, params in enumerate(seeded_params):
        stream = streams[index % 2]
        seed = seeds[(index + 19) % len(seeds)]
        yield f"blended_seeded {stream} {seed} " + numbers(params)
        sampler_id = next_id
        next_id += 1
        blended_ids.append(sampler_id)
        yield from emit_blended_computes(sampler_id)

    for index in range(4):
        source = blended_ids[index]
        stream = streams[index % 2]
        seed = seeds[(index + 23) % len(seeds)]
        yield f"blended_clone {source} {stream} {seed}"
        sampler_id = next_id
        next_id += 1
        blended_ids.append(sampler_id)
        yield from emit_blended_computes(sampler_id)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prepare", action="store_true")
    args = parser.parse_args()
    build = lab.LOCAL / "rust-noise-parity"
    build.mkdir(parents=True, exist_ok=True)
    report_path = build / "report.json"
    report_path.unlink(missing_ok=True)
    if args.prepare:
        lab.prepare()
    lock, jars, libraries = test_rust_parity.verify_artifacts()
    commands = list(corpus())
    inputs = build / "inputs.txt"
    inputs.write_text("\n".join(commands) + "\n", encoding="utf-8")
    source = lab.ROOT / "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaNoiseOracle.java"
    fixture = lab.RESOURCES / "worldgen/noises.json"
    sources = [source, Path(__file__), lab.ROOT / "tools/test_rust_parity.py",
               lab.ROOT / "tools/lab.py", fixture,
               *sorted((lab.ROOT / "crates/horizon-core").rglob("*.rs")),
               lab.ROOT / "crates/horizon-core/Cargo.toml",
               lab.ROOT / "Cargo.toml", lab.ROOT / "Cargo.lock"]
    tested_sources = test_rust_parity.source_hashes(sources)
    classes = build / "classes"
    classes.mkdir(exist_ok=True)
    dependency_path = os.pathsep.join(map(str, libraries))
    run = test_rust_parity.run
    run(["javac", "--release", str(lock["minecraft"]["java_major"]), "-proc:none",
         "-cp", os.pathsep.join([str(jars["server"]), dependency_path]),
         "-d", str(classes), str(source)])
    # The fast profile is optimized without thin LTO; never --release.
    run(["cargo", "build", "--profile", "fast", "--bin", "horizon-noise-parity"])
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        cwd=lab.ROOT, text=True))
    binary = (Path(metadata["target_directory"]) / "fast"
              / ("horizon-noise-parity.exe" if os.name == "nt"
                 else "horizon-noise-parity"))
    candidate = build / "rust.txt"
    with inputs.open("rb") as stdin, candidate.open("wb") as stdout:
        run([str(binary)], stdin=stdin, stdout=stdout)
    references = []
    for side, jar in jars.items():
        reference = build / f"vanilla-{side}.txt"
        run(["java", "-Xmx512M", "-cp",
             os.pathsep.join([str(classes), str(jar), dependency_path]),
             "dev.horizonlab.parity.VanillaNoiseOracle", str(inputs), str(reference)])
        matched = test_rust_parity.compare(reference, candidate)
        references.append({"side": side, "jar_sha256": lab.digest(jar, "sha256"),
                           "output_sha256": lab.digest(reference, "sha256"),
                           "matched_output_lines": matched})
        print(f"{side}: {matched:,} noise output lines match Rust", flush=True)
    test_rust_parity.ensure_sources_unchanged(sources, tested_sources)
    report = {
        "schema": 1,
        "minecraft": lock["minecraft"]["version"],
        "platform": platform.platform(),
        "java": subprocess.check_output(["java", "--version"], text=True).splitlines()[0],
        "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "manifest_sha1": lock["minecraft"]["manifest_sha1"],
        "commands": dict(Counter(line.split()[0] for line in commands)),
        "inputs_sha256": lab.digest(inputs, "sha256"),
        "rust_output_sha256": lab.digest(candidate, "sha256"),
        "sources_sha256": tested_sources,
        "references": references,
        "scope": (
            "Minecraft 1.21.5 double-precision noise classes: Mth.floor/lfloor "
            "Java cast wrapping semantics; PerlinNoise.wrap over Far Lands "
            "specials and random bits; NoiseUtils.biasTowardsExtreme; "
            "ImprovedNoise offsets, permutation shuffle, 2D/3D samples, "
            "yScale/yFreq fudge and noiseWithDerivative accumulation; SimplexNoise "
            "2D/3D with wrapping integer sums and huge/special coordinates; "
            "PerlinNoise modern sorted octave sets, explicit amplitude lists "
            "(zeros, negatives, NaN, infinities, extreme octaves), legacy blended "
            "and legacy Nether biome constructors including failure RNG draws, "
            "getValue/getValueScaled/fixY/maxBrokenValue/getOctaveNoise; "
            "NormalNoise modern and legacy creation for all named noises.json parameter "
            "sets (60 in the current native bundle; loader also accepts the prepared 26.3 "
            "shape) plus synthetic zero/empty/NaN/extreme lists, value "
            "and maxValue factors; PerlinSimplexNoise octave selection, "
            "WorldgenRandom lower-path seeding, missing octaves and useOffset; "
            "BlendedNoise createUnseeded/seeded/withNewRandom configuration, "
            "min/max values and compute over special block coordinates and 3D "
            "grid volumes. Double outputs compared as canonical doubleToLongBits "
            "bits; signed zeros distinct. No terrain generation, density graph, "
            "serialization, rendering or performance claim."
        ),
    }
    lab.write_json(report_path, report)
    print(f"Scoped 1.21.5 noise parity passed: {report_path}")


if __name__ == "__main__":
    main()
