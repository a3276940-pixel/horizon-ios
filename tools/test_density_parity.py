#!/usr/bin/env python3
"""Compare Horizon's f64 1.21.5 density core with the named vanilla JARs."""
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

I32_MIN = -(2**31)
I32_MAX = 2**31 - 1
I64_MIN = -(2**63)
I64_MAX = 2**63 - 1
NAN_WORD = 0x7FF8_0000_0000_0000


def dbl(value):
    return struct.pack(">d", value).hex()


def dbits(word):
    return f"{word & 0xFFFFFFFFFFFFFFFF:016x}"


def flt(value):
    return struct.pack(">f", value).hex()


def fbits(word):
    return f"{word & 0xFFFFFFFF:08x}"


def word_float(word):
    return struct.unpack(">d", (word & 0xFFFFFFFFFFFFFFFF).to_bytes(8, "big"))[0]


def is_nan_word(word):
    word &= 0xFFFFFFFFFFFFFFFF
    return (word & 0x7FF0000000000000) == 0x7FF0000000000000 and (word & 0xFFFFFFFFFFFFF) != 0


def is_finite_word(word):
    return (word & 0x7FF0000000000000) != 0x7FF0000000000000


def fword(value):
    return struct.unpack(">I", struct.pack(">f", value))[0]


def special_double_words():
    return [
        0x0000000000000000, 0x8000000000000000, 0x3FF0000000000000,
        0xBFF0000000000000, 0x3FE0000000000000, 0xBFE0000000000000,
        0x4000000000000000, 0xC000000000000000, 0x0000000000000001,
        0x0010000000000000, 0x7FEFFFFFFFFFFFFF, 0xFFEFFFFFFFFFFFFF,
        0x7FF0000000000000, 0xFFF0000000000000, 0x7FF8000000000000,
        0x7FF0000000000001, 0xFFF8000012345678, 0x3FF0000000000001,
        0xBFF0000000000001, 0x41E0000000000000, 0xC1E0000000000000,
        0x43E0000000000000, 0xC3E0000000000000, 0x7FE0000000000000,
    ]


def special_f32_words():
    return [
        0x00000000, 0x80000000, 0x3F800000, 0xBF800000, 0x3F000000,
        0xBF000000, 0x00000001, 0x007FFFFF, 0x00800000, 0x7F7FFFFF,
        0xFF7FFFFF, 0x7F800000, 0xFF800000, 0x7FC00000, 0x7FA00001,
        0x3F800001, 0xBF800001, 0x4F000000, 0xCF000000,
    ]


def load_named_noises():
    raw = json.loads((lab.RESOURCES / "worldgen/noises.json").read_text(encoding="utf-8"))
    result = {}
    for name in sorted(raw):
        spec = raw[name]
        if isinstance(spec, str):
            spec = json.loads(spec)
        if "firstOctave" in spec or "amplitudes" in spec:
            # Native 1.21.5 NoiseParameters: firstOctave + amplitudes.
            first = int(spec["firstOctave"])
            amplitudes = [float(v) for v in spec["amplitudes"]]
        else:
            # Prepared 26.3 form: base_octave / octave_count / amplitude_modifiers.
            first = int(spec["base_octave"])
            count = int(spec.get("octave_count", 1))
            amplitudes = spec.get("amplitude_modifiers")
            if amplitudes is None:
                amplitudes = [1.0] * count
            amplitudes = [float(v) for v in amplitudes]
        result[name] = (first, amplitudes)
    return result


class Corpus:
    def __init__(self, rng, named_noises):
        self.rng = rng
        self.named = named_noises
        self.lines = []
        self.nodes = 0
        self.splines = 0
        self.noises = 0

    def reset(self, seed, legacy):
        self.lines.append(f"reset {seed} {int(bool(legacy))}")
        self.nodes = 0
        self.splines = 0
        self.noises = 0

    def add_node(self, command):
        index = self.nodes
        self.nodes += 1
        self.lines.append(command)
        return index

    def noise_reg(self, name, first, amplitudes):
        index = self.noises
        self.noises += 1
        values = " ".join(dbl(a) for a in amplitudes)
        line = f"noise_reg {name} {first} {len(amplitudes)}"
        if values:
            line += " " + values
        self.lines.append(line)
        return index

    def spline_const(self, word):
        index = self.splines
        self.splines += 1
        self.lines.append(f"spline_const {fbits(word)}")
        return index

    def spline_multi(self, coordinate, locations, derivatives, values):
        if not locations:
            self.lines.append(f"spline_multi {coordinate} 0")
            return None
        parts = [f"spline_multi {coordinate} {len(locations)}"]
        for location, derivative, value in zip(locations, derivatives, values):
            parts.extend([fbits(location), fbits(derivative), str(value)])
        index = self.splines
        self.splines += 1
        self.lines.append(" ".join(parts))
        return index

    def spline_node(self, spline):
        return self.add_node(f"spline_node {spline}")

    def query(self, node, x, y, z):
        self.lines.append(f"query {node} {x} {y} {z}")

    def info(self, node):
        self.lines.append(f"info {node}")

    def volume(self, node, sizes, minimum, steps, seed):
        self.lines.append(
            f"volume {node} "
            + " ".join(map(str, (*sizes, *minimum, *steps)))
            + f" {seed}"
        )


def random_point(rng, spread=10000):
    return (
        rng.randrange(-spread, spread + 1),
        rng.randrange(-64, 321),
        rng.randrange(-spread, spread + 1),
    )


def edge_point(rng):
    edges = [I32_MIN, I32_MIN + 1, -65536, -64, -1, 0, 1, 64, 65536, I32_MAX - 1, I32_MAX]
    return tuple(rng.choice(edges) if rng.randrange(3) == 0 else rng.randrange(I32_MIN, I32_MAX + 1)
                 for _ in range(3))


def section_constants(c, rng):
    c.reset(0x484F52495A4F4E5F, 0)
    words = special_double_words() + [rng.getrandbits(64) for _ in range(20)]
    points = [
        (0, 0, 0), (1, 2, 3), (-17, 64, 32), (-1, -1, -1),
        (I32_MAX, I32_MIN, -1), (I32_MIN, I32_MAX, 0),
    ]
    for i, word in enumerate(words):
        node = c.add_node(f"const {dbits(word)}")
        c.info(node)
        for point in points if i % 3 == 0 else points[:4]:
            c.query(node, *point)
        if i < 8 or i % 10 == 0:
            c.volume(node, (2, 2, 2), (-3, -4, -5), (1, 2, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))


def section_gradients(c, rng):
    c.reset(0x4752414449454E54, 0)
    edges = [I32_MIN, I32_MIN + 1, -65536, -64, -40, -1, 0, 1, 64, 320, 65536, I32_MAX - 1, I32_MAX]
    value_words = [
        0x0000000000000000, 0x8000000000000000, 0x3FF0000000000000,
        0xBFF0000000000000, 0x3FE0000000000000, 0xBFE0000000000000,
        0x4000000000000000, 0xC000000000000000, 0x0010000000000000,
        0x0000000000000001, 0x7FF0000000000000, 0xFFF0000000000000,
        0x7FF8000000000000, 0x7FEFFFFFFFFFFFFF,
    ]
    scenarios = [
        (-64, 320, 0.0, 1.0), (-40, -64, -1.0, 2.0), (64, -64, 0.5, -0.5),
        (0, 0, 0.0, 1.0), (1, 0, -0.0, 1.0), (0, -1, 0.0, 1.0),
        (-2, -1, 1.0, -1.0), (I32_MIN, I32_MAX, 0.25, -0.25),
        (-64, -64, 1.0, 1.0),
    ]
    for _ in range(72):
        from_y = rng.choice(edges) if rng.randrange(3) == 0 else rng.randrange(-200, 201)
        to_y = rng.choice(edges) if rng.randrange(3) == 0 else rng.randrange(-200, 201)
        if rng.randrange(17) == 0:
            to_y = from_y
        low = rng.choice(value_words) if rng.randrange(2) == 0 else rng.getrandbits(64)
        high = rng.choice(value_words) if rng.randrange(2) == 0 else rng.getrandbits(64)
        scenarios.append((from_y, to_y, dbits(low), dbits(high)))
    indexed = []
    for i, scenario in enumerate(scenarios):
        if len(scenario) == 4 and isinstance(scenario[2], float):
            from_y, to_y, low, high = scenario
            low_bits, high_bits = dbits(struct.unpack(">Q", struct.pack(">d", low))[0]), dbits(
                struct.unpack(">Q", struct.pack(">d", high))[0])
        else:
            from_y, to_y, low_bits, high_bits = scenario
        low_word = int(low_bits, 16)
        high_word = int(high_bits, 16)
        node = c.add_node(f"ygrad {from_y} {to_y} {low_bits} {high_bits}")
        indexed.append((node, from_y, to_y))
        c.info(node)
        ys = list(dict.fromkeys([
            from_y, to_y, from_y - 1 if from_y > I32_MIN else from_y,
            to_y + 1 if to_y < I32_MAX else to_y, 0, -1, 1, 32,
            rng.randrange(I32_MIN, I32_MAX + 1),
        ]))
        for y in ys[:7]:
            c.query(node, rng.randrange(-100, 101), y, rng.randrange(-100, 101))
        if i < 10:
            c.volume(node, (2, 4, 2), (0, -2, 0), (1, 1, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))
        if i == 0:
            # Wrapped block coordinates and non-unit strides in the Z,X,Y volume layout.
            c.volume(node, (2, 3, 2), (I32_MAX - 1, -2, I32_MIN + 1), (2, 5, 3),
                     rng.randrange(I64_MIN, I64_MAX + 1))


def section_arithmetic(c, rng):
    c.reset(0x41524954484D4554, 0)
    points = [
        (0, 0, 0), (1, 2, 3), (-17, 64, 32), (5, -60, -9),
        (I32_MAX, I32_MIN, -1), (-1, -1, -1),
    ]

    def const(value):
        return c.add_node(f"const {dbl(value)}")

    k_neg2 = const(-2.0)
    k_neg1 = const(-1.0)
    k_negzero = c.add_node(f"const {dbits(0x8000000000000000)}")
    k_poszero = const(0.0)
    k_half = const(0.5)
    k_one = const(1.0)
    k_two = const(2.0)
    k_huge = const(1e100)
    k_inf = const(float("inf"))
    k_ninf = const(float("-inf"))
    k_nan = c.add_node(f"const {dbits(NAN_WORD)}")

    g_pos = c.add_node(f"ygrad -64 64 {dbl(0.25)} {dbl(2.0)}")
    g_pos2 = c.add_node(f"ygrad -64 64 {dbl(0.5)} {dbl(3.0)}")
    g_neg = c.add_node(f"ygrad -64 64 {dbl(-2.0)} {dbl(-0.25)}")
    g_cross = c.add_node(f"ygrad -64 64 {dbl(-1.0)} {dbl(1.0)}")
    g_zero = c.add_node(f"ygrad 0 64 {dbl(0.0)} {dbl(1.0)}")

    # Mapped unary operations, including NaN, infinities and signed zeros.
    mapped_kinds = ["abs", "square", "cube", "half_negative", "quarter_negative", "squeeze"]
    mapped_inputs = [k_neg2, k_neg1, k_negzero, k_poszero, k_half, k_two, k_inf, k_nan,
                     g_pos, g_neg, g_cross, g_zero]
    mapped_nodes = []
    for kind_index, kind in enumerate(mapped_kinds):
        for input_index, input_node in enumerate(mapped_inputs):
            node = c.add_node(f"mapped {kind} {input_node}")
            mapped_nodes.append((kind, input_node, node))
            c.info(node)
            ys = [-64, -1, 0, 1, 32, 64]
            for offset in range(3):
                y = ys[(kind_index + input_index + offset * 2) % len(ys)]
                c.query(node, *random_point(rng))
                c.query(node, 0, y, 0) if offset == 0 else None
            c.volume(node, (2, 3, 2), (1, -2, 3), (1, 2, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1)) if (kind_index * 12 + input_index) % 9 == 0 else None

    # Clamp, including NaN and reversed bounds and signed-zero bounds.
    n_negzero = c.add_node(f"mapped quarter_negative {k_negzero}")
    n_poszero = c.add_node(f"mapped half_negative {k_poszero}")
    squeeze_cross = c.add_node(f"mapped squeeze {g_cross}")
    clamp_specs = [
        (g_cross, -1.0, 1.0), (g_cross, 0.0, 1.0), (g_cross, -0.5, 0.5),
        (g_pos, 0.5, 1.5), (g_pos, 2.0, 1.0), (k_nan, -1.0, 1.0),
        (k_inf, -1.0, 2.0), (k_ninf, -2.0, 1.0), (n_negzero, -1.0, 1.0),
        (squeeze_cross, -0.25, 0.25), (mapped_nodes[5][2], -0.5, 0.5),
        (g_zero, 0.0, 0.5), (k_half, float("-inf"), float("inf")),
        (g_cross, float("nan"), 1.0), (g_cross, -1.0, float("nan")),
        (g_zero, 0.0, -0.0), (g_zero, -0.0, 0.0), (g_zero, -0.0, -0.0),
        (k_poszero, 2.0, -2.0), (g_zero, float("nan"), float("nan")),
    ]
    clamp_nodes = []
    for index, (input_node, low, high) in enumerate(clamp_specs):
        node = c.add_node(f"clamp {input_node} {dbl(low)} {dbl(high)}")
        clamp_nodes.append(node)
        c.info(node)
        for point in points if index % 4 == 0 else points[:3]:
            c.query(node, *point)
        if index < 6 or index in (13, 14, 15, 18):
            c.volume(node, (2, 3, 2), (-1, -2, 3), (1, 1, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))

    # Mapped conservative bounds over inverted and NaN clamp metadata.
    for kind in mapped_kinds:
        for source in [clamp_nodes[4], clamp_nodes[13], clamp_nodes[15], clamp_nodes[18]]:
            node = c.add_node(f"mapped {kind} {source}")
            c.info(node)
            c.query(node, *points[1])
    # Bulk transforms of NaN and infinity values.
    for kind, source in [("squeeze", k_nan), ("abs", k_inf), ("square", k_nan),
                         ("cube", k_ninf), ("half_negative", k_nan),
                         ("quarter_negative", k_inf)]:
        node = c.add_node(f"mapped {kind} {source}")
        c.info(node)
        c.query(node, 0, 0, 0)
        c.query(node, 1, 32, -7)
        c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))

    def binary(kind, left, right):
        node = c.add_node(f"binary {kind} {left} {right}")
        c.info(node)
        return node

    # Scalar/bulk add/mul edge behavior (including zero shortcut and NaN).
    edge_nodes = [g_pos, g_neg, g_cross, g_zero, n_negzero, n_poszero, k_nan]
    for kind in ["add", "mul"]:
        for left in [g_pos, g_neg, g_cross, g_zero, n_negzero, k_nan]:
            for right in [g_pos, g_neg, g_zero, k_nan]:
                node = binary(kind, left, right)
                for y in [-64, -1, 0, 32, 64]:
                    c.query(node, 0, y, 0)
                node_sec = binary(kind, k_nan if kind == "add" else k_negzero, g_pos)
                c.query(node_sec, *points[1])
    # Volume add/mul: nonconstant positive intervals and constant specializations.
    for left, right in [(g_pos, g_pos2), (g_pos, g_neg), (g_cross, g_zero)]:
        for kind in ["add", "mul"]:
            node = binary(kind, left, right)
            c.volume(node, (2, 3, 2), (1, -60, 3), (1, 17, 2),
                     rng.randrange(I64_MIN, I64_MAX + 1))
    for const_node, child in [(k_negzero, g_pos), (k_poszero, g_neg), (k_nan, g_pos),
                               (k_inf, g_pos), (k_half, g_neg)]:
        for kind in ["add", "mul"]:
            node = binary(kind, const_node, child)
            c.query(node, *points[1])
            c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))

    # A zero-computing graph node with vanilla's +/-infinity declared range.
    inf_zero = c.add_node(f"blend_density {k_poszero}")
    c.info(inf_zero)
    c.query(inf_zero, *points[1])
    c.volume(inf_zero, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
             rng.randrange(I64_MIN, I64_MAX + 1))
    # Scalar/bulk min/max shortcuts with a zero-computing infinite-range right operand.
    bm = inf_zero
    for left in [n_negzero, n_poszero, g_zero, g_cross]:
        for kind in ["min", "max"]:
            node = binary(kind, left, bm)
            for y in [-64, -1, 0, 1, 32, 64]:
                c.query(node, 0, y, 0)
            c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))
    for left, right in [(g_pos, g_neg), (g_neg, g_pos), (g_pos, g_pos2),
                        (g_cross, g_pos), (g_neg, g_zero)]:
        for kind in ["min", "max"]:
            node = binary(kind, left, right)
            for y in [-64, -1, 0, 1, 32, 64]:
                c.query(node, 0, y, 0)
            c.volume(node, (2, 3, 2), (1, -60, 3), (1, 19, 2),
                     rng.randrange(I64_MIN, I64_MAX + 1))
    for const_node, child in [(k_half, g_pos), (k_half, g_neg), (k_one, g_cross),
                               (k_neg1, g_cross), (k_two, g_pos)]:
        for kind in ["min", "max"]:
            node = binary(kind, const_node, child)
            for y in [-64, 0, 32, 64]:
                c.query(node, 0, y, 0)
            c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))
    for left, right in [(g_pos, k_half), (g_neg, k_one), (g_cross, k_neg1)]:
        for kind in ["min", "max"]:
            node = binary(kind, left, right)
            for y in [-64, 0, 32, 64]:
                c.query(node, 0, y, 0)
            c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))

    # 1.21.5 Ap2 scalar/bulk edge cases: MUL zero shortcut on nonconstant
    # operands, strict MIN/MAX bound shortcut equality and NaN right operands.
    clamp_nan = c.add_node(f"clamp {k_nan} {dbl(0.0)} {dbl(1.0)}")
    c.info(clamp_nan)
    c.query(clamp_nan, *points[1])
    c.volume(clamp_nan, (2, 2, 2), (0, -3, 2), (1, 5, 1),
             rng.randrange(I64_MIN, I64_MAX + 1))
    ap2_edges = [
        ("mul", g_zero, clamp_nan),
        ("mul", n_negzero, g_pos),
        ("mul", g_zero, g_neg),
        ("min", g_zero, n_negzero),
        ("max", n_negzero, n_poszero),
        ("min", g_zero, clamp_nan),
        ("max", g_zero, clamp_nan),
        ("min", k_negzero, g_zero),
        ("max", k_poszero, n_negzero),
        ("min", g_neg, g_zero),
        ("max", g_pos, n_poszero),
        ("mul", k_negzero, g_pos),
    ]
    for kind, left, right in ap2_edges:
        node = binary(kind, left, right)
        for y in [-64, -1, 0, 1, 32, 64]:
            c.query(node, 0, y, 0)
        c.query(node, *points[3])
        c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))

    # Range choice: inclusive/exclusive bounds, double/NaN bounds and branch kinds.
    choice_specs = [
        (g_cross, -0.5, 0.5, k_one, k_neg1),
        (g_cross, 0.0, 1.0, g_pos, g_neg),
        (g_zero, 0.0, 0.5, k_two, k_neg2),
        (g_zero, 0.5, 0.5, k_one, k_two),
        (g_zero, 0.6, 0.4, k_one, k_two),
        (g_cross, float("nan"), 0.5, k_one, k_two),
        (g_cross, -0.5, float("nan"), k_one, k_two),
        (g_pos, 0.25, 2.0, g_cross, squeeze_cross),
        (g_cross, -0.5, 0.5, k_nan, k_inf),
        (g_zero, 0.0, 0.5, n_negzero, n_poszero),
        (g_zero, -0.0, 0.0, k_one, k_two),
        (clamp_nan, -1.0, 1.0, g_pos, g_neg),
    ]
    choice_nodes = []
    for index, (input_node, low, high, inside, outside) in enumerate(choice_specs):
        node = c.add_node(
            f"choice {input_node} {dbl(low)} {dbl(high)} {inside} {outside}")
        choice_nodes.append(node)
        c.info(node)
        for y in [-64, -32, -1, 0, 1, 32, 64]:
            c.query(node, 0, y, 0)
        if index in (0, 2, 3, 7, 9, 11):
            c.volume(node, (2, 3, 2), (1, -60, 3), (1, 19, 2),
                     rng.randrange(I64_MIN, I64_MAX + 1))


def section_splines(c, rng):
    c.reset(0x53504C494E455F31, 0)
    coord_consts = [
        c.add_node(f"const {dbl(0.0)}"),
        c.add_node(f"const {dbits(0x8000000000000000)}"),
        c.add_node(f"const {dbl(0.5)}"),
        c.add_node(f"const {dbl(1.0)}"),
        c.add_node(f"const {dbl(-1.0)}"),
        c.add_node(f"const {dbl(2.0)}"),
        c.add_node(f"const {dbl(1e100)}"),
        c.add_node(f"const {dbl(1e-50)}"),
    ]
    coord_y = c.add_node(f"ygrad -64 64 {dbl(-1.0)} {dbl(1.0)}")
    squeeze_input = c.add_node(f"ygrad -64 64 {dbl(-2.0)} {dbl(2.0)}")
    coord_sq = c.add_node(f"mapped squeeze {squeeze_input}")
    coord_f64 = c.add_node(f"ygrad -64 64 {dbl(0.1)} {dbl(0.7)}")
    # Raw declared bounds (-5, 5) are wider than the interval range [0.1, 0.7].
    coord_clamp = c.add_node(f"clamp {coord_y} {dbl(-5.0)} {dbl(5.0)}")

    const_words = [
        0x00000000, 0x80000000, 0x3F000000, 0xBF000000, 0x3F800000,
        0xBF800000, 0x3E800000, 0x3FC00000, 0x7F7FFFFF, 0xFF7FFFFF,
        0x7F800000, 0xFF800000, 0x7FC00000, 0x7FA00001,
    ] + [rng.getrandbits(32) for _ in range(8)]
    const_splines = []
    for i, word in enumerate(const_words):
        const_splines.append((word, c.spline_const(word)))
    finite_const_splines = [sid for word, sid in const_splines if (word & 0x7F800000) != 0x7F800000]
    nan_const_spline = next(sid for word, sid in const_splines if (word & 0x7FFFFFFF) > 0x7F800000)

    # Top-level constant nodes, including top-level NaN constants.
    for word, sid in const_splines:
        node = c.spline_node(sid)
        for point in [(0, 0, 0), (1, -1, 2), (-17, 64, 32)]:
            c.query(node, *point)
        c.info(node)
        if word in (0x00000000, 0x80000000, 0x3F800000, 0x7F800000, 0x7FC00000):
            c.volume(node, (2, 3, 2), (-1, 0, 2), (1, 1, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))

    # Build multipoint splines, comparing every declared range.
    spline_info_ok = {}
    for word, sid in const_splines:
        spline_info_ok[sid] = True

    def build_multipoint(coord_idx, locations, derivatives, values, info_ok):
        sid = c.spline_multi(coord_idx, locations, derivatives, values)
        if sid is not None:
            spline_info_ok[sid] = bool(info_ok)
        return sid

    # Ascending finite ranges with extrapolation, nested splines and range metadata.
    locs1 = [fword(0.0), fword(1.0)]
    ders1 = [fword(0.5), fword(-0.25)]
    vals1 = [finite_const_splines[2], finite_const_splines[4]]
    s1 = build_multipoint(coord_y, locs1, ders1, vals1, True)
    locs2 = [fword(-0.75), fword(0.25), fword(1.25)]
    ders2 = [fword(0.0), fword(1.0), fword(0.0)]
    vals2 = [const_splines[3][1], const_splines[4][1], const_splines[2][1]]
    s2 = build_multipoint(coord_consts[2], locs2, ders2, vals2, True)
    s3 = build_multipoint(coord_y, [fword(2.0), fword(3.0),
                                    fword(4.0)],
                          [fword(-1.0), fword(0.0), fword(2.0)],
                          [s1, s2, finite_const_splines[0]], False)
    s4 = build_multipoint(coord_consts[3], [fword(0.25), fword(0.75)],
                          [fword(0.0), fword(0.0)],
                          [finite_const_splines[3], finite_const_splines[7]], True)
    # Single point, zero and nonzero derivative; nested values.
    s5 = build_multipoint(coord_y, [fword(0.5)], [fword(0.0)],
                          [finite_const_splines[4]], True)
    s6 = build_multipoint(coord_y, [fword(0.5)], [fword(2.0)],
                          [s1], False)
    # Nested spline values with zero derivatives use the public builder and real range.
    s7 = build_multipoint(coord_y, [fword(0.0), fword(1.0)],
                          [fword(0.0), fword(0.0)],
                          [s1, s2], True)
    # Coordinates whose computed doubles are not exact f32 values exercise the cast.
    s8 = build_multipoint(coord_f64, [fword(0.2), fword(0.5), fword(0.65)],
                          [fword(0.25), fword(0.0), fword(-0.5)],
                          [finite_const_splines[2], finite_const_splines[3],
                           finite_const_splines[4]], True)
    s9 = build_multipoint(coord_sq, [fword(-0.4), fword(0.4)],
                          [fword(1.0), fword(-1.0)],
                          [finite_const_splines[3], finite_const_splines[4]], True)
    # NaN locations/derivatives, nested NaN constant, edge values.
    nans = [
        ([fword(float("nan")), fword(0.0)], [fword(0.0), fword(1.0)],
         [finite_const_splines[0], finite_const_splines[4]], False),
        ([fword(0.0), fword(float("nan"))], [fword(1.0), fword(0.0)],
         [finite_const_splines[2], finite_const_splines[5]], False),
        ([fword(0.0), fword(1.0)], [fword(float("nan")), fword(0.0)],
         [finite_const_splines[2], finite_const_splines[4]], False),
        ([fword(0.0), fword(1.0)], [fword(0.0), fword(float("inf"))],
         [finite_const_splines[2], finite_const_splines[4]], False),
        ([fword(0.0), fword(1.0)], [fword(0.0), fword(0.0)],
         [nan_const_spline, finite_const_splines[4]], False),
        ([fword(float("inf"))], [fword(0.0)], [finite_const_splines[2]], False),
    ]
    s_nan_list = []
    for locations, derivatives, values, ok in nans:
        sid = build_multipoint(coord_y, locations, derivatives, values, ok)
        if sid is not None:
            s_nan_list.append(sid)
    # Non-ascending/duplicate locations use the public canonical record constructor.
    s_unsorted = build_multipoint(coord_y, [fword(1.0), fword(0.0)],
                                  [fword(0.5), fword(-0.5)],
                                  [finite_const_splines[2], finite_const_splines[4]], False)
    s_dup = build_multipoint(coord_y, [fword(0.5), fword(0.5)],
                             [fword(0.0), fword(1.0)],
                             [finite_const_splines[2], finite_const_splines[4]], False)
    # A coordinate whose computed double is not a tournament of f32 exact values.
    s_cast = build_multipoint(coord_consts[6], [fword(1.0), fword(2.0)],
                              [fword(0.25), fword(-0.25)],
                              [finite_const_splines[2], finite_const_splines[4]], True)
    # Empty multipoint construction error on both sides.
    c.spline_multi(coord_y, [], [], [])
    # Coordinate declared bounds come from the clamp record, not the interval.
    s_clamp_bound = build_multipoint(coord_clamp, [fword(2.0), fword(3.0)],
                                     [fword(0.5), fword(-0.5)],
                                     [finite_const_splines[2], finite_const_splines[4]], True)
    # NaN coordinate metadata is declared-range only (Rust rejects coordinate range errors).
    coord_nan = c.add_node(f"const {dbits(NAN_WORD)}")
    s_nan_coord = build_multipoint(coord_nan, [fword(0.0), fword(1.0)],
                                   [fword(0.0), fword(0.0)],
                                   [finite_const_splines[2], finite_const_splines[4]], True)
    # Inverted coordinate bounds are also declared-range only.
    clamp_weird = c.add_node(f"clamp {coord_y} {dbl(2.0)} {dbl(1.0)}")
    s_inverted_coord = build_multipoint(clamp_weird, [fword(0.0), fword(1.0)],
                                        [fword(0.5), fword(0.0)],
                                        [finite_const_splines[2], finite_const_splines[4]], True)
    for sid in [s_nan_coord, s_inverted_coord]:
        if sid is not None:
            node = c.spline_node(sid)
            c.info(node)

    nodes_to_test = []
    spline_nodes = {}
    for sid in [s1, s2, s3, s4, s5, s6, s7, s8, s9, s_unsorted, s_dup, s_cast,
                s_clamp_bound] + s_nan_list:
        if sid is None:
            continue
        node = c.spline_node(sid)
        spline_nodes[sid] = node
        nodes_to_test.append((sid, node))
        for x, y, z in [(0, -64, 0), (1, -1, 2), (-17, 0, 32), (4, 1, -2),
                        (2, 32, 7), (-3, 64, 11)]:
            c.query(node, x, y, z)
        c.query(node, *edge_point(rng))
        c.info(node)
        if sid in (s1, s3, s4, s5, s7, s8, s_dup, s_clamp_bound):
            c.volume(node, (2, 3, 2), (0, -2, 2), (1, 5, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))
    # Splines as binary operands exercise ADD fillArray versus scalar MUL/MIN/MAX.
    for kind in ["add", "min", "mul", "max"]:
        for left, right in [(spline_nodes[s1], spline_nodes[s2]),
                            (spline_nodes[s2], spline_nodes[s1]),
                            (spline_nodes[s8], spline_nodes[s2])]:
            node = c.add_node(f"binary {kind} {left} {right}")
            c.info(node)
            for point in [(0, -64, 0), (1, -1, 2), (-17, 0, 32), (4, 1, -2)]:
                c.query(node, *point)
            c.volume(node, (2, 3, 2), (0, -2, 2), (1, 5, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))


def section_noise_seeded(c, rng):
    named = c.named
    names = sorted(named)
    # Modern reset: all named parameter sets and synthetic parameter lists.
    c.reset(0x4E4F4953455F4D4F, 0)
    noise_ids = {}
    for name in names:
        first, amps = named[name]
        noise_ids[name] = c.noise_reg(name, first, amps)
    synthetic = [
        ("horizon:syn/empty", -1, []),
        ("horizon:syn/zero", 0, [0.0, 0.0, 0.0]),
        ("horizon:syn/first_neg", -3, [1.0, 0.0, 2.0]),
        ("horizon:syn/first_pos", 2, [1.0, 1.0]),
        ("horizon:syn/negzero", -2, [-0.0, 1.0]),
        ("horizon:syn/nan", -3, [float("nan")]),
        ("horizon:syn/nan_mix", -3, [float("nan"), 0.0, 1.0]),
        ("horizon:syn/inf", 0, [float("inf"), float("-inf"), 0.0]),
        ("horizon:syn/wide", -4, [1e200, 0.0, 1e-200, -1.0]),
    ]
    syn_ids = {}
    for name, first, amps in synthetic:
        syn_ids[name] = c.noise_reg(name, first, amps)

    def noise_params_finite(name, first, amps):
        return all(math.isfinite(v) for v in amps)

    def noise_node(noise_id, xz, y, info_ok=True):
        node = c.add_node(f"noise {noise_id} {dbl(xz)} {dbl(y)}")
        return node

    query_points = [
        (0, 0, 0), (-17, 64, 32), (3, -64, -5), (12345, 100, -6789),
        (I32_MAX, I32_MIN, -1),
    ]
    for index, name in enumerate(names):
        first, amps = named[name]
        node = c.add_node(f"noise {noise_ids[name]} {dbl(0.25)} {dbl(0.125)}")
        for point in query_points[:3]:
            c.query(node, *point)
        c.info(node)
        if index % 8 == 0:
            c.volume(node, (2, 3, 2), (-17, -64, 32), (4, 8, 4),
                     rng.randrange(I64_MIN, I64_MAX + 1))
    for name, first, amps in synthetic:
        node = c.add_node(f"noise {syn_ids[name]} {dbl(0.3)} {dbl(0.7)}")
        for point in query_points[:3]:
            c.query(node, *point)
        c.info(node)
        c.volume(node, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))

    # Noise scales, including zeros, infinities and NaNs.
    chosen_name = "minecraft:temperature"
    chosen_id = noise_ids[chosen_name]
    for xz, y in [(0.0, 0.0), (-0.0, -0.0), (1.0, 0.5), (-2.5, 3.25),
                  (float("inf"), 0.5), (0.5, float("inf")), (float("nan"), 0.5),
                  (0.5, float("nan"))]:
        node = c.add_node(f"noise {chosen_id} {dbl(xz)} {dbl(y)}")
        for point in query_points[:4]:
            c.query(node, *point)
        if xz not in (0.0, float("inf"), float("nan")) and y not in (0.0, float("inf"), float("nan")):
            c.volume(node, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))

    # Shift/shift-A/shift-B and shifted-noise nodes (modern positional factory).
    shift_noise_names = [names[i] for i in [0, 1, 2, 3, 10, 30, 40, 55]]
    shift_nodes = []
    for name in shift_noise_names:
        noise_id = noise_ids[name]
        first, amps = named[name]
        info_ok = noise_params_finite(name, first, amps) and any(v != 0.0 for v in amps)
        for command in ["shift", "shifta", "shiftb"]:
            node = c.add_node(f"{command} {noise_id}")
            shift_nodes.append((name, command, node))
            for point in query_points[:4]:
                c.query(node, *point)
            c.info(node)
            if len(shift_nodes) % 3 == 0:
                c.volume(node, (2, 3, 2), (1, -3, 2), (1, 4, 1),
                         rng.randrange(I64_MIN, I64_MAX + 1))
    for syn_name in ["horizon:syn/empty", "horizon:syn/zero", "horizon:syn/nan", "horizon:syn/inf"]:
        noise_id = syn_ids[syn_name]
        for command in ["shift", "shifta", "shiftb"]:
            node = c.add_node(f"{command} {noise_id}")
            c.info(node)
            c.query(node, *query_points[1])
            c.volume(node, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))

    # shiftedNoise2d public construction (shiftY zero, yScale 0.25-style xz scale).
    coord_zero = c.add_node(f"const {dbl(0.0)}")
    shifted_specs = [
        (shift_nodes[0][2], shift_nodes[4][2], 0.25, shift_noise_names[2]),
        (shift_nodes[1][2], shift_nodes[2][2], 0.125, shift_noise_names[3]),
        (coord_zero, coord_zero, 0.5, shift_noise_names[0]),
    ]
    for shift_x, shift_z, xz, noise_name in shifted_specs:
        noise_id = noise_ids[noise_name]
        node = c.add_node(f"shifted {shift_x} {shift_z} {dbl(xz)} {noise_id}")
        for point in query_points:
            c.query(node, *point)
        c.info(node)
        c.volume(node, (2, 3, 2), (-17, -64, 32), (4, 8, 4),
                 rng.randrange(I64_MIN, I64_MAX + 1))

    # Markers and blend_density wrapping noise still wire their noise holders.
    for marker in ["cache_once", "cache_2d", "flat_cache", "cache_all_in_cell"]:
        node = c.add_node(f"{marker} {noise_ids[chosen_name]}")
        for point in query_points[:3]:
            c.query(node, *point)
        c.query(node, *query_points[0])
        c.info(node)
        c.volume(node, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))
    bd_node = c.add_node(f"blend_density {noise_ids[chosen_name]}")
    for point in query_points[:3]:
        c.query(bd_node, *point)
    c.info(bd_node)
    c.volume(bd_node, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
             rng.randrange(I64_MIN, I64_MAX + 1))
    # Interpolated root with a noise child (axes 7, wired through NoiseChunk).
    interp_noise_child = c.add_node(
        f"noise {noise_ids[chosen_name]} {dbl(0.05)} {dbl(0.07)}")
    interp_noise = c.add_node(f"interpolated {interp_noise_child} 4 8")
    for point in [(0, 0, 0), (1, 2, 3), (-1, -2, -3), (3, 7, 3), (-17, 64, 32)]:
        c.query(interp_noise, *point)
    c.volume(interp_noise, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
             rng.randrange(I64_MIN, I64_MAX + 1))

    # Direct NormalNoise constructions from explicit streams/seeds/parameters.
    direct_params = [
        named["minecraft:temperature"], named["minecraft:continentalness"],
        named["minecraft:surface"], (-3, [1.0, 0.0, 2.0]),
        (-1, []), (0, [0.0, 0.0]), (-2, [-0.0, 1.0]),
        (-3, [float("nan")]), (0, [float("inf"), float("-inf"), 0.0]),
        (5, [1.0, -1.0]),
    ]
    direct_seeds = [I64_MIN, -1, 0, 1, 42, 0x123456789ABCDEF, I64_MAX]
    for index, (first, amps) in enumerate(direct_params):
        for stream_index, stream in enumerate(["legacy", "xoroshiro"]):
            seed = direct_seeds[(index + stream_index) % len(direct_seeds)]
            xz = 0.25 if index % 3 else -1.5
            y = 0.125 if index % 2 else 2.25
            node = c.add_node(
                f"noise_direct {stream} {seed} {first} {len(amps)} "
                + (" ".join(dbl(a) for a in amps) + " " if amps else "")
                + f"{dbl(xz)} {dbl(y)}"
            )
            for point in query_points[:3]:
                c.query(node, *point)
            c.info(node)
            if index < 4:
                c.volume(node, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
                         rng.randrange(I64_MIN, I64_MAX + 1))

    # Seeded BlendedNoise via RandomState's terrain-derived random stream.
    blended_params = [
        ("overworld", 0.25, 0.125, 80.0, 160.0, 8.0),
        ("nether", 0.25, 0.375, 80.0, 60.0, 8.0),
        ("end", 0.25, 0.25, 80.0, 160.0, 4.0),
        ("small", 0.001, 0.001, 0.001, 0.001, 1.0),
        ("large", 1000.0, 1000.0, 1000.0, 1000.0, 8.0),
        ("mixed", 0.5, 1000.0, 0.001, 1000.0, 1.0),
        ("zero", 0.0, 0.0, 1.0, 1.0, 1.0),
        ("negzero", -0.0, 0.0, 1.0, 1.0, 1.0),
        ("nan", float("nan"), 0.5, 80.0, 160.0, 8.0),
        ("inf", float("inf"), 1.0, -2.0, 3.0, 4.0),
        ("neg", -1.0, -2.0, -3.0, -4.0, 2.0),
    ]
    blended_points = [(0, 0, 0), (-17, 64, 32), (3, -64, -5),
                      (1875000, -64, 1875000), (I32_MAX, 0, I32_MIN), (I32_MIN, 0, I32_MAX)]
    for index, (label, xz, y, xzf, yf, smear) in enumerate(blended_params):
        node = c.add_node(
            f"blended {dbl(xz)} {dbl(y)} {dbl(xzf)} {dbl(yf)} {dbl(smear)}")
        for point in blended_points[:4] if index > 2 else blended_points:
            c.query(node, *point)
        c.info(node)
        if index < 4:
            c.volume(node, (2, 2, 2), (-17, -64, 32), (4, 8, 4),
                     rng.randrange(I64_MIN, I64_MAX + 1))
    for index, (label, xz, y, xzf, yf, smear) in enumerate(blended_params[:5]):
        node = c.add_node(
            f"blended_unseeded {dbl(xz)} {dbl(y)} {dbl(xzf)} {dbl(yf)} {dbl(smear)}")
        for point in blended_points[:5]:
            c.query(node, *point)
        c.info(node)
        if index < 2:
            c.volume(node, (2, 2, 2), (-17, -64, 32), (4, 8, 4),
                     rng.randrange(I64_MIN, I64_MAX + 1))

    # Legacy seeded reset: legacy Nether noise substitution, SHIFT special and blended.
    for reset_seed in [0x123456789ABCDEF, I64_MAX]:
        c.reset(reset_seed, 1)
        legacy_names = [
            "minecraft:temperature", "minecraft:vegetation", "minecraft:offset",
            "minecraft:continentalness", "minecraft:cave_cheese", "minecraft:ridge",
        ]
        legacy_ids = {}
        for name in legacy_names:
            first, amps = named[name]
            legacy_ids[name] = c.noise_reg(name, first, amps)
        legacy_syn = c.noise_reg("horizon:legacy/syn", -3, [1.0, 2.0, 0.0])
        special_names = {"minecraft:temperature", "minecraft:vegetation", "minecraft:offset"}
        for index, name in enumerate(legacy_names):
            first, amps = named[name]
            node = c.add_node(f"noise {legacy_ids[name]} {dbl(0.25)} {dbl(0.125)}")
            for point in query_points[:3]:
                c.query(node, *point)
            c.info(node)
            shift_node = c.add_node(f"shift {legacy_ids[name]}")
            for point in query_points[:2]:
                c.query(shift_node, *point)
            c.info(shift_node)
            if name == "minecraft:offset":
                for command in ["shifta", "shiftb"]:
                    extra = c.add_node(f"{command} {legacy_ids[name]}")
                    for point in query_points[:3]:
                        c.query(extra, *point)
                    c.info(extra)
            if index < 2:
                c.volume(node, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
                         rng.randrange(I64_MIN, I64_MAX + 1))
        node = c.add_node(f"noise {legacy_syn} {dbl(0.4)} {dbl(0.6)}")
        for point in query_points[:3]:
            c.query(node, *point)
        c.info(node)
        node = c.add_node(
            f"blended {dbl(0.25)} {dbl(0.125)} {dbl(80.0)} {dbl(160.0)} {dbl(8.0)}")
        for point in blended_points[:4]:
            c.query(node, *point)
        c.info(node)
        c.volume(node, (2, 2, 2), (-17, -64, 32), (4, 8, 4),
                 rng.randrange(I64_MIN, I64_MAX + 1))

    # Additional extreme world seeds for modern and legacy noise hashes.
    for seed, legacy in [(I64_MIN, 0), (I64_MAX, 0), (0, 0), (-1, 0),
                         (I64_MIN, 1), (-1, 1)]:
        c.reset(seed, legacy)
        nid = c.noise_reg("minecraft:continentalness", *named["minecraft:continentalness"])
        node = c.add_node(f"noise {nid} {dbl(0.25)} {dbl(0.125)}")
        for point in query_points[:2]:
            c.query(node, *point)
        shift = c.add_node(f"shifta {nid}")
        c.query(shift, *query_points[1])


def section_world_and_beard(c, rng):
    c.reset(0x4245415244494552, 0)
    bm = c.add_node("beard_marker")
    for point in [(0, 0, 0), (1, 2, 3), (-17, 64, 32), (I32_MAX, I32_MIN, -1)]:
        c.query(bm, *point)
    c.volume(bm, (2, 3, 2), (-1, 0, 2), (1, 1, 1),
             rng.randrange(I64_MIN, I64_MAX + 1))
    c.info(bm)
    for command in ["blend_alpha", "blend_offset"]:
        node = c.add_node(command)
        for point in [(0, 0, 0), (1, 2, 3), (-17, 64, 32), (I32_MAX, I32_MIN, -1)]:
            c.query(node, *point)
        c.volume(node, (2, 3, 2), (-1, 0, 2), (1, 1, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))
        c.info(node)
    child = c.add_node(f"ygrad -64 64 {dbl(0.25)} {dbl(2.0)}")
    bd = c.add_node(f"blend_density {child}")
    for point in [(0, 0, 0), (1, 2, 3), (-17, 64, 32)]:
        c.query(bd, *point)
    c.volume(bd, (2, 3, 2), (-1, 0, 2), (1, 1, 1),
             rng.randrange(I64_MIN, I64_MAX + 1))
    c.info(bd)
    c.lines.append("blender_empty 1")
    c.query(bd, 1, 2, 3)
    c.volume(bd, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
             rng.randrange(I64_MIN, I64_MAX + 1))
    c.info(bd)
    c.lines.append("blender_empty 0")
    c.query(bd, 1, 2, 3)
    c.info(bd)

    # Structured Beardifier fixtures: all adjustments, pieces and junctions.
    adjustments = 5
    for scenario in range(24):
        piece_count = rng.randrange(0, 4)
        parts = [f"beardifier {piece_count}"]
        piece_centers = []
        for _ in range(piece_count):
            min_x = rng.randrange(-32, 25)
            min_y = rng.randrange(-32, 25)
            min_z = rng.randrange(-32, 25)
            max_x = min_x + rng.randrange(0, 12)
            max_y = min_y + rng.randrange(0, 12)
            max_z = min_z + rng.randrange(0, 12)
            adjustment = (scenario + len(piece_centers)) % adjustments
            ground_delta = rng.randrange(-12, 13)
            parts.extend(map(str, (min_x, min_y, min_z, max_x, max_y, max_z,
                                   adjustment, ground_delta)))
            piece_centers.append(((min_x + max_x) // 2, (min_y + max_y) // 2,
                                  (min_z + max_z) // 2))
        junction_count = rng.randrange(0, 3)
        parts.append(str(junction_count))
        junction_centers = []
        for _ in range(junction_count):
            sx = rng.randrange(-32, 33)
            sy = rng.randrange(-32, 33)
            sz = rng.randrange(-32, 33)
            parts.extend(map(str, (sx, sy, sz)))
            junction_centers.append((sx, sy, sz))
        node = c.add_node(" ".join(parts))
        centers = piece_centers + junction_centers
        if not centers:
            centers = [(0, 0, 0)]
        queries = []
        for offset in range(min(5, len(centers) * 2)):
            center = centers[offset % len(centers)]
            queries.append((
                center[0] + rng.randrange(-14, 15),
                center[1] + rng.randrange(-14, 15),
                center[2] + rng.randrange(-14, 15),
            ))
        queries.append((0, 0, 0))
        if scenario % 3 == 0:
            queries.append((I32_MIN, I32_MAX, I32_MIN))
            queries.append((I32_MAX, I32_MIN, I32_MAX))
        for point in queries[:9]:
            c.query(node, *point)
        if scenario % 2 == 0:
            c.volume(node, (2, 2, 2), (queries[0][0], queries[0][1], queries[0][2]),
                     (4, 4, 4), rng.randrange(I64_MIN, I64_MAX + 1))
        c.info(node)


def section_cache_and_interp(c, rng):
    c.reset(0x43414348455F4931, 0)
    # Register noises before the first node freezes Java's noise registry.
    noise_id = c.noise_reg("horizon:interp/noise", -3, [1.0, 1.0, 0.0])
    noise_node = c.add_node(f"noise {noise_id} {dbl(0.1)} {dbl(0.2)}")
    g_pos = c.add_node(f"ygrad -64 64 {dbl(0.25)} {dbl(2.0)}")
    g_cross = c.add_node(f"ygrad -64 64 {dbl(-1.0)} {dbl(1.0)}")
    sq = c.add_node(f"mapped squeeze {g_cross}")
    add = c.add_node(f"binary add {g_pos} {sq}")
    children = [g_pos, g_cross, sq, add]
    for marker in ["cache_once", "cache_2d", "flat_cache", "cache_all_in_cell"]:
        for child_index, child in enumerate(children):
            node = c.add_node(f"{marker} {child}")
            for point in [(0, 0, 0), (1, 2, 3), (-17, 64, 32), (1, 2, 3), (0, 0, 0)]:
                c.query(node, *point)
            c.volume(node, (2, 3, 2), (1, -2, 3), (1, 5, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))
            c.info(node)
    nested = c.add_node(f"cache_once {c.add_node(f'flat_cache {g_cross}')}")
    c.query(nested, 1, 2, 3)
    c.query(nested, 1, 2, 3)
    c.volume(nested, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
             rng.randrange(I64_MIN, I64_MAX + 1))
    c.info(nested)

    # Interpolated roots evaluated through real 1.21.5 NoiseChunk/NoiseInterpolator.
    g_y = c.add_node(f"ygrad -64 64 {dbl(-1.0)} {dbl(2.0)}")
    mapped_y = c.add_node(f"mapped squeeze {g_y}")
    const_child = c.add_node(f"const {dbl(0.375)}")
    interpolated_specs = [
        (g_y, 4, 8), (mapped_y, 4, 8), (noise_node, 4, 8),
        (g_y, 8, 4), (g_y, 4, 4), (g_y, 8, 8), (g_y, 12, 12),
        (const_child, 4, 8), (noise_node, 8, 4),
    ]
    interp_queries = [
        (0, 0, 0), (1, 2, 3), (-1, -2, -3), (3, 7, 3), (-4, -8, -4),
        (17, 65, 33), (-17, -63, 32), (-100, -60, 250), (100, -1, -200),
        (2, 0, 1), (-3, 5, 2),
    ]
    for index, (child, xz, y) in enumerate(interpolated_specs):
        node = c.add_node(f"interpolated {child} {xz} {y}")
        for point in interp_queries:
            c.query(node, *point)
        for extra in range(4):
            c.query(node, rng.randrange(-200, 201), rng.randrange(-64, 321),
                    rng.randrange(-200, 201))
        # Exact cell-aligned, block-resolution and strided volumes.
        c.volume(node, (2, 2, 2), (0, 0, 0), (xz, y, xz),
                 rng.randrange(I64_MIN, I64_MAX + 1))
        c.volume(node, (2, 3, 2), (-17, -60, 32), (1, 1, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))
        if index < 4:
            c.volume(node, (2, 2, 2), (3, -5, 7), (2, 3, 4),
                     rng.randrange(I64_MIN, I64_MAX + 1))
        c.info(node)


def section_weird_scaled(c, rng):
    named = c.named
    c.reset(0x57454952445F5343, 0)
    noise_specs = [
        ("minecraft:temperature", *named["minecraft:temperature"]),
        ("minecraft:continentalness", *named["minecraft:continentalness"]),
        ("minecraft:cave_cheese", *named["minecraft:cave_cheese"]),
        ("horizon:weird/zero", 0, [0.0]),
        ("horizon:weird/nan", -2, [float("nan")]),
        ("horizon:weird/inf", 0, [float("inf"), float("-inf"), 0.0]),
        ("horizon:weird/mix", -2, [1.0, 0.0, -0.5]),
    ]
    ids = {}
    for name, first, amps in noise_specs:
        ids[name] = c.noise_reg(name, first, amps)
    threshold_words = [
        dbl(-2.0), dbl(-0.75), dbl(-0.7500000000000001),
        dbl(-0.7499999999999999), dbl(-0.5000000000000001), dbl(-0.5),
        dbl(-0.49999999999999994), dbl(-0.0), dbl(0.0),
        dbl(0.49999999999999994), dbl(0.5), dbl(0.5000000000000001),
        dbl(0.75), dbl(0.7500000000000001), dbl(0.7499999999999999),
        dbl(1.0), dbl(float("nan")), dbl(float("inf")),
        dbl(float("-inf")), dbits(0x0000000000000001), dbits(0xBFF0000000000001),
    ]
    inputs = [c.add_node(f"const {word}") for word in threshold_words]
    grad = c.add_node(f"ygrad -64 64 {dbl(-1.0)} {dbl(1.0)}")
    inputs.append(grad)
    weird_queries = [
        (0, 0, 0), (-17, 64, 32), (3, -64, -5),
        (I32_MAX, I32_MIN, -1), (12345, 100, -6789),
    ]
    # Every registered/synthetic noise and both rarity mappers, same input.
    zero_input = inputs[8]  # +0.0 falls into the 1.5/1.0 bucket
    for noise_name in ids:
        for mapper in ["type_1", "type_2"]:
            node = c.add_node(
                f"weird_scaled_sampler {zero_input} {ids[noise_name]} {mapper}")
            c.info(node)
            for point in weird_queries[:4]:
                c.query(node, *point)
            if noise_name in ("minecraft:temperature", "horizon:weird/nan") and mapper == "type_1":
                c.volume(node, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
                         rng.randrange(I64_MIN, I64_MAX + 1))
    # Mapper quantization inputs around every threshold, NaN, infinities and the gradient.
    for mapper in ["type_1", "type_2"]:
        temp = ids["minecraft:temperature"]
        for index, input_node in enumerate(inputs):
            node = c.add_node(f"weird_scaled_sampler {input_node} {temp} {mapper}")
            c.info(node)
            c.query(node, *weird_queries[0])
            c.query(node, *weird_queries[1])
            c.volume(node, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))
    # Parent declared-range propagation through wired weird-scaled nodes.
    k_zero = c.add_node(f"const {dbl(0.0)}")
    k_negzero = c.add_node(f"const {dbits(0x8000000000000000)}")
    parent_children = []
    for mapper in ["type_1", "type_2"]:
        node = c.add_node(f"weird_scaled_sampler {k_zero} {temp} {mapper}")
        c.info(node)
        parent_children.append(node)
    for child in parent_children:
        for kind, left, right in [
            ("min", k_zero, child), ("max", k_negzero, child),
            ("mul", k_negzero, child), ("add", k_zero, child),
        ]:
            node = c.add_node(f"binary {kind} {left} {right}")
            c.info(node)
            c.query(node, *weird_queries[1])
    # Legacy reset: substituted temperature/vegetation/offset bounds and values.
    for seed in [0x123456789ABCDEF, I64_MAX]:
        c.reset(seed, 1)
        legacy_ids = {}
        for name in ["minecraft:temperature", "minecraft:vegetation",
                     "minecraft:offset", "minecraft:cave_cheese"]:
            first, amps = named[name]
            legacy_ids[name] = c.noise_reg(name, first, amps)
        inp = c.add_node(f"const {dbl(0.0)}")
        for name, noise_id in legacy_ids.items():
            for mapper in ["type_1", "type_2"]:
                node = c.add_node(f"weird_scaled_sampler {inp} {noise_id} {mapper}")
                c.info(node)
                for point in weird_queries[:3]:
                    c.query(node, *point)
                if mapper == "type_1":
                    c.volume(node, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
                             rng.randrange(I64_MIN, I64_MAX + 1))


def section_shifted_full(c, rng):
    named = c.named
    c.reset(0x5348494654454433, 0)
    noise_ids = {}
    for name, first, amps in [
        ("minecraft:temperature", *named["minecraft:temperature"]),
        ("minecraft:continentalness", *named["minecraft:continentalness"]),
        ("minecraft:cave_cheese", *named["minecraft:cave_cheese"]),
        ("horizon:shifted/zero", 0, [0.0]),
        ("horizon:shifted/nan", -2, [float("nan")]),
        ("horizon:shifted/inf", 0, [float("inf"), float("-inf"), 0.0]),
        ("horizon:shifted/empty", -1, []),
    ]:
        noise_ids[name] = c.noise_reg(name, first, amps)
    k_zero = c.add_node(f"const {dbl(0.0)}")
    k_negzero = c.add_node(f"const {dbits(0x8000000000000000)}")
    k_half = c.add_node(f"const {dbl(0.5)}")
    g_shift = c.add_node(f"ygrad -64 64 {dbl(-1.0)} {dbl(1.0)}")
    g_shift2 = c.add_node(f"ygrad -64 64 {dbl(0.25)} {dbl(2.0)}")
    squeezed = c.add_node(f"mapped squeeze {g_shift}")
    noise_shift = c.add_node(f"noise {noise_ids['minecraft:temperature']} {dbl(0.125)} {dbl(0.25)}")
    shifted_queries = [
        (0, 0, 0), (1, 2, 3), (-17, 64, 32), (3, -64, -5),
        (0, -64, 0), (I32_MIN, I32_MAX, 0), (I32_MAX, I32_MIN, -1),
    ]
    specs = [
        (k_zero, g_shift, k_negzero, 0.25, 0.125, "minecraft:temperature", True),
        (g_shift, k_zero, k_zero, 0.5, 0.5, "minecraft:continentalness", True),
        (k_zero, k_zero, k_zero, 0.25, 0.25, "minecraft:cave_cheese", True),
        (k_zero, k_zero, k_zero, -0.25, -0.25, "minecraft:temperature", False),
        (k_negzero, k_negzero, k_negzero, 0.0, 0.0, "minecraft:temperature", True),
        (squeezed, noise_shift, g_shift2, 0.125, 0.375, "minecraft:temperature", True),
        (k_zero, k_zero, k_zero, 0.0, 0.25, "minecraft:cave_cheese", True),
        (g_shift2, squeezed, k_zero, 0.5, -0.5, "minecraft:continentalness", False),
        (k_half, g_shift, k_negzero, float("inf"), float("nan"), "minecraft:temperature", False),
        (k_zero, g_shift, noise_shift, 0.25, 0.125, "minecraft:continentalness", True),
        (k_zero, k_zero, g_shift, 0.25, 0.0, "minecraft:temperature", True),
        (k_zero, g_shift, k_zero, 0.25, 0.125, "horizon:shifted/nan", True),
        (k_zero, k_zero, k_zero, 0.25, 0.125, "horizon:shifted/inf", True),
        (k_zero, k_zero, k_zero, 0.25, 0.125, "horizon:shifted/zero", True),
        (k_zero, k_zero, k_zero, 0.25, 0.125, "horizon:shifted/empty", True),
    ]
    for index, (sx, sy, sz, xz, y, noise_name, do_volume) in enumerate(specs):
        node = c.add_node(
            f"shifted3 {sx} {sy} {sz} {dbl(xz)} {dbl(y)} {noise_ids[noise_name]}")
        c.info(node)
        for point in shifted_queries:
            c.query(node, *point)
        if do_volume:
            c.volume(node, (2, 2, 2), (-1, -2, 3), (1, 2, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))
    # Wired declared metadata propagation through min/max and markers.
    for sx, sy, sz, xz, y, noise_name in [
        (k_zero, g_shift, k_negzero, 0.25, 0.125, "minecraft:temperature"),
        (k_zero, k_zero, k_zero, 0.25, 0.125, "horizon:shifted/nan"),
    ]:
        shifted = c.add_node(
            f"shifted3 {sx} {sy} {sz} {dbl(xz)} {dbl(y)} {noise_ids[noise_name]}")
        for kind, other in [("min", k_zero), ("max", k_zero), ("mul", k_negzero)]:
            node = c.add_node(f"binary {kind} {shifted} {other}")
            c.info(node)
        marker = c.add_node(f"cache_once {shifted}")
        c.info(marker)
    # Legacy reset with substituted noises inside ShiftedNoise.
    for seed in [0x123456789ABCDEF, -1]:
        c.reset(seed, 1)
        legacy_ids = {}
        for name in ["minecraft:temperature", "minecraft:vegetation",
                     "minecraft:offset", "minecraft:cave_cheese"]:
            first, amps = named[name]
            legacy_ids[name] = c.noise_reg(name, first, amps)
        z = c.add_node(f"const {dbl(0.0)}")
        g = c.add_node(f"ygrad -64 64 {dbl(-1.0)} {dbl(1.0)}")
        for name, noise_id in legacy_ids.items():
            node = c.add_node(f"shifted3 {z} {g} {z} {dbl(0.25)} {dbl(0.125)} {noise_id}")
            c.info(node)
            for point in shifted_queries[:5]:
                c.query(node, *point)
            c.volume(node, (2, 2, 2), (-1, -2, 3), (1, 2, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))


def section_end_islands(c, rng):
    end_queries = [
        (0, 0, 0), (8, 64, -8), (-8, 0, 8), (12345, -64, 6789),
        (I32_MAX, I32_MIN, I32_MIN), (I32_MIN, 64, I32_MAX),
        (1024, 0, -1024), (-2049, 0, 3071), (999999, 0, -999999),
        (30_000_000, 0, -30_000_000),
    ]
    for index, (seed, legacy) in enumerate([
        (0, 0), (12345, 0), (-1, 0), (I64_MIN, 0), (I64_MAX, 1),
        (I64_MAX, 0), (I64_MIN, 1),
    ]):
        c.reset(seed, legacy)
        node = c.add_node("end_islands")
        c.info(node)
        for point in end_queries if index < 3 else end_queries[:6]:
            c.query(node, *point)
        volumes = [
            ((2, 3, 2), (0, -64, 0), (4, 8, 4)),
            ((1, 3, 1), (1024, -64, -1024), (1, 1, 1)),
            ((2, 2, 2), (I32_MAX - 4, 0, I32_MIN + 3), (8, 1, 8)),
        ]
        for sizes, minimum, steps in volumes if index < 2 else volumes[:1]:
            c.volume(node, sizes, minimum, steps,
                     rng.randrange(I64_MIN, I64_MAX + 1))
        if index == 0:
            k_zero = c.add_node(f"const {dbl(0.0)}")
            k_negzero = c.add_node(f"const {dbits(0x8000000000000000)}")
            for kind, other in [("min", k_zero), ("max", k_negzero),
                                ("mul", k_negzero), ("add", k_zero)]:
                parent = c.add_node(f"binary {kind} {node} {other}")
                c.info(parent)
                c.query(parent, 8, 64, -8)
            marker = c.add_node(f"cache_once {node}")
            c.info(marker)
            c.volume(marker, (2, 2, 2), (0, 0, 0), (4, 8, 4),
                     rng.randrange(I64_MIN, I64_MAX + 1))


def section_metadata_edges(c, rng):
    named = c.named
    c.reset(0x4D45544144415441, 0)
    noise_ids = {}
    for name, first, amps in [
        ("minecraft:temperature", *named["minecraft:temperature"]),
        ("minecraft:offset", *named["minecraft:offset"]),
        ("horizon:meta/zero", 0, [0.0]),
        ("horizon:meta/nan", -2, [float("nan")]),
        ("horizon:meta/inf", 0, [float("inf"), float("-inf"), 0.0]),
        ("horizon:meta/empty", -1, []),
    ]:
        noise_ids[name] = c.noise_reg(name, first, amps)

    def const_word(word):
        node = c.add_node(f"const {word}")
        c.info(node)
        return node

    k_negzero = const_word(dbits(0x8000000000000000))
    k_zero = const_word(dbl(0.0))
    k_neg1 = const_word(dbl(-1.0))
    k_one = const_word(dbl(1.0))
    k_half = const_word(dbl(0.5))
    k_two = const_word(dbl(2.0))
    k_three = const_word(dbl(3.0))
    k_nan = const_word(dbits(NAN_WORD))
    k_inf = const_word(dbl(float("inf")))
    k_ninf = const_word(dbl(float("-inf")))
    k_tiny = const_word(dbits(0x0000000000000001))
    k_ntiny = const_word(dbits(0x8000000000000001))

    g_pos = c.add_node(f"ygrad -64 64 {dbl(0.25)} {dbl(2.0)}")
    g_neg = c.add_node(f"ygrad -64 64 {dbl(-2.0)} {dbl(-0.25)}")
    g_cross = c.add_node(f"ygrad -64 64 {dbl(-1.0)} {dbl(1.0)}")
    g_zero = c.add_node(f"ygrad 0 64 {dbl(0.0)} {dbl(1.0)}")
    g_signed = c.add_node(f"ygrad -64 64 {dbits(0x8000000000000000)} {dbl(0.0)}")
    g_nan = c.add_node(f"ygrad -64 64 {dbits(NAN_WORD)} {dbl(1.0)}")
    for node in [g_pos, g_neg, g_cross, g_zero, g_signed, g_nan]:
        c.info(node)

    clamps = []
    for input_node, low, high in [
        (g_zero, -5.0, 5.0), (g_zero, 2.0, 1.0),
        (g_zero, float("nan"), 1.0), (g_zero, 1.0, float("nan")),
        (g_zero, -0.0, 0.0), (g_zero, 0.0, -0.0),
        (k_nan, -1.0, 1.0), (g_cross, -0.0, 0.0),
    ]:
        node = c.add_node(f"clamp {input_node} {dbl(low)} {dbl(high)}")
        clamps.append(node)
        c.info(node)
        c.query(node, 0, 0, 0)
        c.query(node, 1, 32, -7)
        c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))
    clamp_nan = clamps[6]
    mapped_kinds = ["abs", "square", "cube", "half_negative", "quarter_negative", "squeeze"]
    mapped = []
    for kind in mapped_kinds:
        for source in [clamps[1], clamps[2], clamps[4], clamps[5], g_signed, g_nan]:
            node = c.add_node(f"mapped {kind} {source}")
            mapped.append(node)
            c.info(node)
            c.query(node, *random_point(rng))
            if source in (clamps[1], clamps[2]):
                c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                         rng.randrange(I64_MIN, I64_MAX + 1))

    # Pure metadata matrix: constants, gradients, clamps, mapped, markers and infinities.
    pure_ops = [k_negzero, k_zero, k_one, k_nan, k_inf, k_ninf, k_tiny,
                g_pos, g_neg, g_cross, g_nan, g_signed,
                clamps[0], clamps[1], clamps[2], clamps[5], clamps[6],
                mapped[0], mapped[2], mapped[4]]
    marker = c.add_node("beard_marker")
    c.info(marker)
    alpha = c.add_node("blend_alpha")
    offset = c.add_node("blend_offset")
    bd_zero = c.add_node(f"blend_density {k_zero}")
    for node in [alpha, offset, bd_zero]:
        c.info(node)
    absorbed = c.add_node(f"mapped squeeze {bd_zero}")
    c.info(absorbed)
    cache_clamp = c.add_node(f"cache_once {clamps[2]}")
    c.info(cache_clamp)
    pure_ops.extend([marker, alpha, offset, bd_zero, absorbed, cache_clamp])
    for kind in ["add", "mul", "min", "max"]:
        for left, right in zip(pure_ops, pure_ops[1:] + pure_ops[:1]):
            node = c.add_node(f"binary {kind} {left} {right}")
            c.info(node)
    # Selected pure scalar/volume checks around signed zeros and NaNs.
    for kind, left, right in [
        ("mul", k_negzero, g_cross), ("mul", k_negzero, g_pos),
        ("add", k_negzero, g_cross), ("add", k_nan, g_cross),
        ("min", k_zero, k_negzero), ("max", k_negzero, k_zero),
        ("mul", k_inf, k_zero), ("min", k_inf, k_nan),
        ("max", k_nan, g_nan),
        ("min", k_zero, clamp_nan),
        ("max", k_zero, clamp_nan),
        ("mul", k_zero, clamp_nan),
        ("mul", k_negzero, clamp_nan),
        ("min", k_zero, clamps[1]),
        ("max", k_zero, clamps[1]),
        ("mul", k_negzero, k_zero),
        ("mul", k_zero, k_nan),
    ]:
        node = c.add_node(f"binary {kind} {left} {right}")
        c.info(node)
        for point in [(0, 0, 0), (0, -64, 0), (0, 1, 0), (0, 64, 0)]:
            c.query(node, *point)
        c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))
    # BlendDensity passes input values (including NaN/inf) through unchanged
    # while declaring the infinite range.
    for source in [k_nan, k_inf, k_ninf, clamp_nan]:
        node = c.add_node(f"blend_density {source}")
        c.info(node)
        c.query(node, 0, 0, 0)
        c.query(node, 1, 32, -7)
        c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))

    # Wired metadata: roots containing noise/shift/blended/weird/end use RandomState mapAll.
    wired_nodes = []
    for name, noise_id in noise_ids.items():
        node = c.add_node(f"noise {noise_id} {dbl(0.25)} {dbl(0.125)}")
        wired_nodes.append(node)
        c.info(node)
        c.query(node, 0, 0, 0)
    shift_offset = c.add_node(f"shift {noise_ids['minecraft:offset']}")
    shifta_t = c.add_node(f"shifta {noise_ids['minecraft:temperature']}")
    shiftb_t = c.add_node(f"shiftb {noise_ids['minecraft:temperature']}")
    weird_t = c.add_node(
        f"weird_scaled_sampler {k_zero} {noise_ids['minecraft:temperature']} type_1")
    end = c.add_node("end_islands")
    for node in [shift_offset, shifta_t, shiftb_t, weird_t, end]:
        wired_nodes.append(node)
        c.info(node)
        c.query(node, 0, -64, 0)
    # MulOrAdd raw-vs-mapped: constant -0.0 with a pure gradient (raw) versus wired noise (mapped).
    raw_mul = c.add_node(f"binary mul {k_negzero} {g_cross}")
    raw_add = c.add_node(f"binary add {k_negzero} {g_cross}")
    for node in [raw_mul, raw_add]:
        c.info(node)
        c.query(node, 0, 0, 0)
        c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))
    nested_mul = c.add_node(f"binary mul {k_negzero} {g_cross}")
    wired_binary_edges = [
        ("mul", k_negzero, wired_nodes[0]),
        ("add", k_negzero, wired_nodes[0]),
        ("mul", k_zero, wired_nodes[0]),
        ("mul", k_nan, wired_nodes[1]),
        ("mul", k_negzero, weird_t),
        ("min", k_zero, wired_nodes[0]),
        ("max", k_negzero, wired_nodes[0]),
        ("min", weird_t, k_zero),
        ("max", weird_t, k_negzero),
        ("min", wired_nodes[0], nested_mul),
        ("max", wired_nodes[0], nested_mul),
    ]
    for kind, left, right in wired_binary_edges:
        node = c.add_node(f"binary {kind} {left} {right}")
        c.info(node)
        c.query(node, 0, 0, 0)
        c.query(node, 1, 32, -7)
        if kind in ("mul", "min"):
            c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))
    # A pure MulOrAdd nested under a wired root is mapped by RandomState.mapAll.
    nested_inner = c.add_node(f"binary mul {k_negzero} {g_cross}")
    for outer_kind in ["add", "min"]:
        outer = c.add_node(f"binary {outer_kind} {wired_nodes[0]} {nested_inner}")
        c.info(outer)
        c.query(outer, 0, 0, 0)
        c.volume(outer, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))
    # Both-constant MulOrAdd nested under a wired root uses argument bounds.
    both_constants = c.add_node(f"binary mul {k_negzero} {k_zero}")
    c.info(both_constants)
    nested_constants = c.add_node(f"binary add {wired_nodes[0]} {both_constants}")
    c.info(nested_constants)
    c.query(nested_constants, 0, 0, 0)
    c.volume(nested_constants, (2, 2, 2), (0, -3, 2), (1, 5, 1),
             rng.randrange(I64_MIN, I64_MAX + 1))
    # Marker/choice/clamp/blend metadata wrapping wired and weird children.
    for marker_cmd in ["cache_once", "cache_2d", "flat_cache", "cache_all_in_cell"]:
        for child in [wired_nodes[0], clamps[2], bd_zero]:
            node = c.add_node(f"{marker_cmd} {child}")
            c.info(node)
    for inside, outside in [(wired_nodes[0], k_zero), (clamps[2], clamps[1]),
                            (bd_zero, k_nan), (k_inf, k_ninf)]:
        node = c.add_node(f"choice {g_cross} {dbl(-0.5)} {dbl(0.5)} {inside} {outside}")
        c.info(node)
        c.query(node, 0, 0, 0)
        c.volume(node, (2, 2, 2), (0, -3, 2), (1, 5, 1),
                 rng.randrange(I64_MIN, I64_MAX + 1))
    # Legacy metadata: special noise substitutions in wired binary and weird nodes.
    c.reset(0x4D4554414C454731, 1)
    legacy_ids = {}
    for name in ["minecraft:temperature", "minecraft:vegetation",
                 "minecraft:offset", "minecraft:cave_cheese"]:
        first, amps = named[name]
        legacy_ids[name] = c.noise_reg(name, first, amps)
    lz = c.add_node(f"const {dbl(0.0)}")
    lnz = c.add_node(f"const {dbits(0x8000000000000000)}")
    for name, noise_id in legacy_ids.items():
        noise_node = c.add_node(f"noise {noise_id} {dbl(0.25)} {dbl(0.125)}")
        weird_node = c.add_node(f"weird_scaled_sampler {lz} {noise_id} type_2")
        shift_node = c.add_node(f"shift {noise_id}")
        for node in [noise_node, weird_node, shift_node]:
            c.info(node)
        for kind, left, right in [
            ("mul", lnz, noise_node), ("add", lnz, noise_node),
            ("min", lz, noise_node), ("mul", lnz, weird_node),
        ]:
            node = c.add_node(f"binary {kind} {left} {right}")
            c.info(node)
            c.query(node, 0, 0, 0)
    # Legacy substitution is keyed by the noise id even with custom parameters.
    c.reset(0x4D4554414C454732, 1)
    custom_ids = {}
    for name, first, amps in [
        ("minecraft:temperature", -1, [2.0, 3.0]),
        ("minecraft:vegetation", 0, [0.5]),
        ("minecraft:offset", -2, [1.0, 1.0]),
    ]:
        custom_ids[name] = c.noise_reg(name, first, amps)
    cz = c.add_node(f"const {dbl(0.0)}")
    cnz = c.add_node(f"const {dbits(0x8000000000000000)}")
    cg = c.add_node(f"ygrad -64 64 {dbl(-1.0)} {dbl(1.0)}")
    for name, noise_id in custom_ids.items():
        noise_node = c.add_node(f"noise {noise_id} {dbl(0.25)} {dbl(0.125)}")
        shift_node = c.add_node(f"shift {noise_id}")
        weird_node = c.add_node(f"weird_scaled_sampler {cz} {noise_id} type_1")
        mapped_node = c.add_node(f"mapped squeeze {noise_node}")
        for node in [noise_node, shift_node, weird_node, mapped_node]:
            c.info(node)
            for point in [(0, 0, 0), (-17, 64, 32), (3, -64, -5)]:
                c.query(node, *point)
            c.volume(node, (2, 2, 2), (-1, 0, 2), (1, 1, 1),
                     rng.randrange(I64_MIN, I64_MAX + 1))
        node = c.add_node(f"binary mul {cnz} {noise_node}")
        c.info(node)
        c.query(node, 0, 0, 0)


def corpus():
    rng = random.Random(0x484F52495A4F4E5F44454E5349545931)
    named = load_named_noises()
    c = Corpus(rng, named)
    section_constants(c, rng)
    section_gradients(c, rng)
    section_arithmetic(c, rng)
    section_splines(c, rng)
    section_noise_seeded(c, rng)
    section_world_and_beard(c, rng)
    section_cache_and_interp(c, rng)
    section_weird_scaled(c, rng)
    section_shifted_full(c, rng)
    section_end_islands(c, rng)
    section_metadata_edges(c, rng)
    return c.lines


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prepare", action="store_true")
    args = parser.parse_args()
    build = lab.LOCAL / "rust-density-parity"
    build.mkdir(parents=True, exist_ok=True)
    report_path = build / "report.json"
    report_path.unlink(missing_ok=True)
    if args.prepare:
        lab.prepare()
    lock, jars, libraries = test_rust_parity.verify_artifacts()
    commands = list(corpus())
    inputs = build / "inputs.txt"
    inputs.write_text("\n".join(commands) + "\n", encoding="utf-8")
    source = lab.ROOT / "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaDensityOracle.java"
    fixture = lab.RESOURCES / "worldgen/noises.json"
    sources = [source, Path(__file__), lab.ROOT / "tools/test_rust_parity.py", lab.ROOT / "tools/lab.py",
               fixture,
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
    run(["cargo", "build", "--profile", "fast", "--bin", "horizon-density-parity"])
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        cwd=lab.ROOT, text=True))
    binary = (Path(metadata["target_directory"]) / "fast"
              / ("horizon-density-parity.exe" if os.name == "nt"
                 else "horizon-density-parity"))
    candidate = build / "rust.txt"
    with inputs.open("rb") as stdin, candidate.open("wb") as stdout:
        run([str(binary)], stdin=stdin, stdout=stdout)
    references = []
    for side, jar in jars.items():
        reference = build / f"vanilla-{side}.txt"
        run(["java", "-Xmx512M", "-cp",
             os.pathsep.join([str(classes), str(jar), dependency_path]),
             "dev.horizonlab.parity.VanillaDensityOracle", str(inputs), str(reference)])
        matched = test_rust_parity.compare(reference, candidate)
        references.append({"side": side, "jar_sha256": lab.digest(jar, "sha256"),
                           "output_sha256": lab.digest(reference, "sha256"),
                           "matched_output_lines": matched})
        print(f"{side}: {matched:,} density output lines match Rust", flush=True)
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
            "Minecraft 1.21.5 density differential transport over Horizon's f64/v1215 core: "
            "f64 constants including NaNs, infinities and signed zeros; double "
            "YClampedGradient/Mth.clampedMap over edge/zero-width ranges, signed zeros, "
            "special values and NaN declared bounds; mapped abs/square/cube/half_negative/"
            "quarter_negative/squeeze with conservative declared bounds; clamp with reversed/"
            "NaN/signed-zero bounds, Mth.clamp semantics and raw declared bounds; add/mul/min/"
            "max including MulOrAdd constant specialization, Ap2 scalar and fillArray "
            "per-element MUL zero shortcut and strict MIN/MAX bound short-circuit with Java "
            "Math.min/max signed-zero/NaN semantics, raw versus RandomState-mapAll declared "
            "ranges including nested pure MulOrAdd under wired roots; range_choice with "
            "double/NaN/reversed bounds, branch min/max metadata and input-first per-index "
            "scalar branch fillArray; cubic splines with f32 locations/derivatives, "
            "f64-to-f32 coordinate casts including raw clamp declared bounds, nested values, "
            "extrapolation, NaN/edge/invalid-order data, vanilla Multipoint.create min/max "
            "including NaN constants and top-level NaN constant splines, and empty-multipoint "
            "errors; NormalNoise parameter sets from all named 1.21.5 noises in the "
            "prepared bundle (60 in the current native bundle; loader also accepts the "
            "prepared 26.3 shape) plus synthetic empty/zero/negative-zero/NaN/infinite/wide "
            "lists; RandomState-based "
            "modern/legacy positional hash seeding, legacy Nether temperature/vegetation and "
            "SHIFT substitution for noise/shift/shifted/weird/binary, noise scales, shift/"
            "shift-A/shift-B metadata and values, public shiftedNoise2d and full reflected "
            "ShiftedNoise with arbitrary X/Y/Z shifts and xz/y scales (zero, negative, "
            "infinite, NaN, all-literal-zero and negative-zero shifts), weird_scaled_sampler "
            "type_1/type_2 threshold-neighbor quantization, scalar/bulk evaluation, all "
            "named/synthetic noise metadata and legacy substitutions; direct "
            "EndIslandDensityFunction (Full 1.21.5 main+outer composition) seeded values at "
            "truncation and wrapped world boundaries, scalar/bulk volumes and range metadata; "
            "old_blended_noise seeded and createUnseeded paths with all parameter metadata; "
            "blend_alpha/blend_offset/BeardifierMarker declared ranges, default/empty "
            "blend_density +/-inf metadata with value pass-through; real 1.21.5 Beardifier "
            "pieces/junctions constructed without an affected box across all "
            "TerrainAdjustment modes including extreme wrapping "
            "coordinates; cacheOnce/cache2d/flatCache/cacheAllInCell Marker pass-through and "
            "declared range delegation; interpolated roots driven by real 1.21.5 NoiseChunk/"
            "NoiseInterpolator over standard and non-divisor cell sizes, scalar interpolation "
            "and aligned/block/strided volumes; scalar compute and strided fillArray volume "
            "layout Z,X,Y (Y innermost) with exact-sized buffers and LegacyRandom sentinel "
            "fills; declared minValue/maxValue metadata for every 1.21.5 node through "
            "compiler.declared_range (raw constructor bounds when no wiring, RandomState "
            "NoiseWiringHelper mapAll bounds when Noise/OffsetNoise/BlendedNoise/EndIslands/"
            "WeirdScaledSampler are present) including signed zeros, NaNs, infinities, "
            "inverted bounds and legacy noise substitutions. Excluded and documented: "
            "26.3-only nodes (round/floor/ceil/truncate, pow, generic gradient axis/tiling "
            "beyond y_clamped_gradient, slice, interval_select, distance_to_point, "
            "find_top_surface, sub/div/negate helpers, standalone lerp node vs 1.21.5 "
            "expansion, end_outer_islands/OuterOnly end islands); generic cache vs "
            "NoiseChunk's five marker lifetimes and 26.3 compiler cache counts/domainAxes; "
            "raw `interpolated` Marker nodes are pass-through in both runtimes (explicit "
            "`GraphNode::Interpolated` nodes compared as roots only); absent/empty Blender "
            "and default WorldFields values/ranges are compared while nonempty old-world "
            "Blender/WorldFields provider values are outside density parity "
            "(`horizon-core/tests/density_world_fields.rs` covers bindings/context "
            "overrides/order/tails/errors and `tools/test_blending_parity.py` covers "
            "old-world blending); short/tail buffers and error-side writes are bounded Rust "
            "contracts pinned by `horizon-core` unit tests (differential runs use "
            "exact-sized buffers); `Beardifier::new(..., None)` now matches 1.21.5's "
            "no-affected-box constructor (`Some` is an internal chunk-generator envelope "
            "covered by unit tests); spline unsorted/duplicate/NaN points are compared "
            "while NaN/inverted coordinate-range splines remain metadata-only due Rust "
            "`Interval`. Outputs are canonical doubleToLongBits decimal "
            "unsigned integers; signed zeros distinct."
        ),
    }
    lab.write_json(report_path, report)
    print(f"Scoped 1.21.5 density parity passed: {report_path}")


if __name__ == "__main__":
    main()
