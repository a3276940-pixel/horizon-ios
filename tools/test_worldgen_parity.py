#!/usr/bin/env python3
"""Compare world-generation JSON decoding with the pinned vanilla codecs."""
import argparse
import hashlib
import json
import os
from pathlib import Path
from collections import Counter
import platform
import random
import subprocess
import zipfile

try:
    from . import lab, test_rust_parity as base
except ImportError:
    import lab
    import test_rust_parity as base


def corpus(resources):
    """1.21.5 NoiseParameters codec corpus plus deterministic seeded probes."""
    rng = random.Random(0x484f52495a4f4e4a534f4e)
    seeds = [0, 1, -1, -2**63, 2**63 - 1, 0x123456789abcdef]
    for text in resources.values():
        compact = " ".join(text.splitlines())
        for seed in seeds:
            for legacy, nether in [(0, 0), (1, 0), (0, 1), (1, 1)]:
                yield f"noise {seed} {legacy} {nether} {compact}"
    first_octave_tokens = [
        "-2147483649", "-2147483648", "-33", "-32", "0", "32", "33",
        "2147483647", "2147483648", "4294967295", "4294967296",
        "-4294967297.9", "1.9999999999999999999", "12e1", "123e-1",
        "-123e-3", "123e99", "null", "true", '"-7"', "[]", "{}",
    ]
    for token in first_octave_tokens:
        # Extreme firstOctave values use modern NormalNoise creation only;
        # legacy Nether creation with an overflowing -firstOctave loop is a
        # Java-side 2^31 iteration hang.
        legacy = 0 if token in ("-2147483649", "-2147483648", "2147483647", "2147483648", "4294967296", "-4294967297.9") else 1
        yield f'noise 0 {legacy} 0 {{"firstOctave":{token},"amplitudes":[1.0]}}'
    amplitude_tokens = [
        "[]", "[0]", "[-0]", "[-0.0]", "[1]", "[1000000]", "[1000001]",
        "[-1]", "[null]", "null", "[1,2]", "{}", "[1.9999999999999999999]",
        "[1e999]", "[-1e999]", "[1e-999]", "[-0.0,0.0]", "[0.5,-0.5,1.0]",
        "[true]", '["1"]', "[[1]]",
    ]
    for token in amplitude_tokens:
        yield f'noise 0 0 0 {{"firstOctave":-7,"amplitudes":{token}}}'
    # 1.21.5 has no octave-count or amplitude-modifier bounds; unused 26.3 keys
    # are ignored by RecordCodecBuilder and must not affect decoding.
    for text in [
        '{}', '[]', 'null', '42', 'true',
        '{"firstOctave":-7,"unknown":{}}',
        '{"firstOctave":-7,"amplitudes":[1.0],"base_octave":-3,"octave_count":9,"base_amplitude":2.0,"amplitude_modifiers":[0.5],"normalize":"legacy"}',
        '{"firstOctave":-7,"firstOctave":-8,"amplitudes":[1.0]}',
        '{"firstOctave":-7,"amplitudes":[1.0],"amplitudes":[2.0]}',
        '{"firstOctave":-7,"amplitudes":[1.0,2.0,3.0,4.0,5.0,6.0,7.0,8.0,9.0,10.0,11.0,12.0,13.0,14.0,15.0,16.0,17.0,18.0,19.0,20.0,21.0,22.0,23.0,24.0,25.0,26.0,27.0,28.0,29.0,30.0,31.0,32.0,33.0]}',
        '{"amplitudes":[1.0]}',
        '{"firstOctave":-7}',
        '{"firstOctave":null,"amplitudes":[1.0]}',
        '{"firstOctave":-7,"amplitudes":null}',
    ]:
        yield f"noise 0 0 0 {text}"
    for scenario in range(512):
        count = 1 + scenario % 8
        parameters = {
            "firstOctave": rng.randrange(-16, 1),
            "amplitudes": [
                rng.choice([0.0, 0.5, 1.0, -1.0, rng.uniform(-2.0, 2.0)])
                for _ in range(count)
            ],
        }
        yield (
            f"noise {rng.randrange(-2**63, 2**63)} {(scenario//2)%2} {scenario%2} "
            + json.dumps(parameters, separators=(",", ":"))
        )


def registry_resources(jar, kind):
    prefix = f"data/minecraft/worldgen/{kind}/"
    with zipfile.ZipFile(jar) as archive:
        return {name:archive.read(name).decode("utf-8") for name in sorted(archive.namelist()) if name.startswith(prefix) and name.endswith(".json")}


def tag_resources(jar):
    prefix="data/minecraft/tags/block/"
    with zipfile.ZipFile(jar) as archive:
        return {"minecraft:"+name[len(prefix):-5]:archive.read(name).decode("utf-8") for name in sorted(archive.namelist()) if name.startswith(prefix) and name.endswith(".json")}


def tag_corpus(resources):
    entry_values=['"stone"','"#leaves"','""','"#"','":stone"','"minecraft:"','"Minecraft:stone"','"STONE"','"a:b:c"','"a/b:stone"','"#minecraft:leaves"','"##leaves"','42','true','null','[]','{}','{"id":"stone"}','{"id":"#leaves","required":false}','{"id":"stone","required":null}','{"id":null}','{"required":true}']
    for value in entry_values:yield "tag_entry "+value
    for required in ['true','false','null','0','1','0.5','4294967296','"true"','{}','[]']:
        yield 'tag_entry {"id":"stone","required":'+required+'}'
    for text in resources.values():yield "tag_file "+" ".join(text.splitlines())
    for value in entry_values:yield 'tag_file {"values":['+value+']}'
    for value in ['true','false','null','0','1','"false"','{}']:
        yield 'tag_file {"values":[],"replace":'+value+'}'
    for text in ['{}','[]','null','{"values":null}','{"values":true}','{"values":[],"replace":true,"replace":false}']:
        yield 'tag_file '+text
    def command(files,elements):return "tags "+json.dumps({"files":files,"elements":elements},separators=(",",":"))
    def file(name,values,replace=False):return [name,"fixture",json.dumps({"values":values,"replace":replace},separators=(",",":"))]
    elements={"minecraft:a":"a","minecraft:b":"b","minecraft:c":"c","minecraft:alias":"a"}
    yield command([file("first",["b","a","b","alias"]),file("second",["#first","c","a"])],elements)
    yield command([file("a",["a","b"]),file("a",["c"],True),file("a",["a"]),file("empty",[])],elements)
    yield command([["a","broken","{}"],file("a",["a"]),["a","broken","{\"replace\":true,\"values\":[true]}"],["empty","broken","null"]],elements)
    yield command([file("a",["missing","a"]),file("b",["#a","b"]),file("c",[{"id":"#a","required":False},"c"])],elements)
    for mandatory in [True,False]:
        yield command([file("a",[{"id":"#b","required":mandatory},"a"]),file("b",[{"id":"#a","required":mandatory},"b"])],elements)
    # Required dependencies are processed globally before optional ones.
    yield command([file("a",[{"id":"#b","required":False},"a"]),file("b",["#a","b"])],elements)
    # Canonicalize unordered missing-tag output by full string, not Identifier's
    # path-first comparator; lookup/dependency iteration remains observable.
    yield command([file("z:first",["missing"]),file("a:last",["#z:first"]),file("example:child",[{"id":"#z:first","required":False},"a"])],elements)
    rng=random.Random(0x484f52495a4f4e54414753)
    for scenario in range(192):
        count=1+scenario%48;files=[]
        for i in range(count):
            values=[]
            for j in range(rng.randrange(9)):
                if i and j%3==0:
                    # Later dependency names make arbitrary cycles possible.
                    child=rng.randrange(count) if scenario%4==0 else rng.randrange(i)
                    if child==i:child=(child+1)%count
                    values.append({"id":f"#tag_{child}","required":j%2==0})
                else:values.append({"id":rng.choice(["a","b","c","alias","missing"]),"required":j%3!=0})
            files.append(file(f"tag_{i}",values))
            if i%11==0:files.append(file(f"tag_{i}",["c"],scenario%3==0))
        yield command(files,elements)


def noise_resources(jar):
    return registry_resources(jar,"noise")


def climate_corpus():
    rng = random.Random(0x484f52495a4f4e434c494d)
    edges = [0,0x80000000,1,0x80000001,0x007fffff,0x00800000,
             0x3f800000,0xbf800000,0x38d1b717,0xb8d1b717,
             0x58612e12,0xd8612e12,0x7f7fffff,0xff7fffff,
             0x7f800000,0xff800000,0x7f800001,0xff800001,0x7fc00000,0xffc00000]
    longs = [0,1,-1,-2**63,2**63-1,-10000,10000,16777217,-16777217]
    for scenario in range(len(edges)+4096):
        values = [edges[(scenario+i)%len(edges)] for i in range(6)] if scenario < len(edges) else [rng.getrandbits(32) for _ in range(6)]
        value = longs[scenario%len(longs)] if scenario < len(edges) else rng.randrange(-2**63,2**63)
        yield "quantize "+" ".join(f"{value:08x}" for value in values)+f" {value}"


def climate_codec_corpus():
    values = ["-2.0000002","-2","-0.0001","-0","0","0.0001","1","2","2.0000001","2.0000001192092895507812500000000001","2.0000002","1e100","null","true",'"1"',"[]","[0]","[0,0,0]","[-2,2]","[1,-1]","[-0,0]","[0,-0]",'{"min":-2,"max":2}','{"min":0}', '{"min":0,"max":0,"ignored":1}']
    for value in values:
        yield "climate_parameter "+value
    fields = ["temperature","humidity","continentalness","erosion","depth","weirdness","offset"]
    for field in fields:
        for value in values:
            yield "climate_point {"+",".join('"'+name+'":'+(value if field == name else "0") for name in fields)+"}"
        yield "climate_point {"+",".join('"'+name+'":0' for name in fields if field != name)+"}"
    yield 'climate_point {"temperature":0,"humidity":0,"continentalness":0,"erosion":0,"depth":0,"weirdness":0,"offset":0,"offset":1}'


def synthetic_noises():
    return {
        "horizon:syn_a": json.dumps({"firstOctave": -3, "amplitudes": [1.0, 0.5, 0.0]}, separators=(",", ":")),
        "horizon:syn_b": json.dumps({"firstOctave": -7, "amplitudes": [1.0, 1.0]}, separators=(",", ":")),
    }


def synthetic_densities():
    """Native 1.21.5 density types not all present in the 35 vanilla resources."""
    def dump(value):
        return json.dumps(value, separators=(",", ":"))

    noise = {"type": "noise", "noise": "horizon:syn_a", "xz_scale": 0.5, "y_scale": 0.25}
    noise2 = {"type": "noise", "noise": "horizon:syn_b", "xz_scale": 0.25, "y_scale": 0.0}
    entries = {
        "horizon:synthetic/constant_number": "2.5",
        "horizon:synthetic/constant_negzero": "-0.0",
        "horizon:synthetic/constant_argument": dump({"type": "constant", "argument": 1.25}),
        "horizon:synthetic/constant_low": dump({"type": "constant", "argument": -1000000}),
        "horizon:synthetic/abs": dump({"type": "abs", "argument": noise}),
        "horizon:synthetic/square": dump({"type": "square", "argument": noise2}),
        "horizon:synthetic/cube": dump({"type": "cube", "argument": noise}),
        "horizon:synthetic/half_negative": dump({"type": "half_negative", "argument": noise2}),
        "horizon:synthetic/quarter_negative": dump({"type": "quarter_negative", "argument": noise}),
        "horizon:synthetic/squeeze": dump({"type": "squeeze", "argument": noise2}),
        "horizon:synthetic/add": dump({"type": "add", "argument1": 0.37, "argument2": noise}),
        "horizon:synthetic/mul": dump({"type": "mul", "argument1": noise2, "argument2": -0.025}),
        "horizon:synthetic/min": dump({"type": "min", "argument1": noise, "argument2": noise2}),
        "horizon:synthetic/max": dump({"type": "max", "argument1": {"type": "abs", "argument": noise}, "argument2": 0.25}),
        "horizon:synthetic/clamp": dump({"type": "clamp", "input": noise, "min": -0.75, "max": 0.75}),
        "horizon:synthetic/clamp_constant": dump({"type": "clamp", "input": 2.0, "min": -1.0, "max": 1.0}),
        "horizon:synthetic/y_gradient": dump({"type": "y_clamped_gradient", "from_y": -64, "to_y": 320, "from_value": 1.5, "to_value": -1.5}),
        "horizon:synthetic/y_gradient_equal": dump({"type": "y_clamped_gradient", "from_y": 0, "to_y": 0, "from_value": -1.0, "to_value": 1.0}),
        "horizon:synthetic/choice": dump({"type": "range_choice", "input": noise, "min_inclusive": -0.3, "max_exclusive": 0.4, "when_in_range": {"type": "constant", "argument": 64.0}, "when_out_of_range": noise2}),
        "horizon:synthetic/noise": dump(noise),
        "horizon:synthetic/noise_y_only": dump({"type": "noise", "noise": "minecraft:erosion", "xz_scale": 0.0, "y_scale": 1.0}),
        "horizon:synthetic/noise_constant": dump({"type": "noise", "noise": "minecraft:erosion", "xz_scale": 0.0, "y_scale": 0.0}),
        "horizon:synthetic/shift": dump({"type": "shift", "argument": "minecraft:offset"}),
        "horizon:synthetic/shift_a": dump({"type": "shift_a", "argument": "minecraft:offset"}),
        "horizon:synthetic/shift_b": dump({"type": "shift_b", "argument": "horizon:syn_b"}),
        "horizon:synthetic/shifted_noise": dump({"type": "shifted_noise", "shift_x": "minecraft:shift_x", "shift_y": 0.0, "shift_z": "minecraft:shift_z", "xz_scale": 0.25, "y_scale": 0.0, "noise": "minecraft:continentalness"}),
        "horizon:synthetic/shifted_noise_constant": dump({"type": "shifted_noise", "shift_x": 0.0, "shift_y": 0.0, "shift_z": 0.0, "xz_scale": 0.0, "y_scale": 0.0, "noise": "horizon:syn_b"}),
        "horizon:synthetic/weird_type_1": dump({"type": "weird_scaled_sampler", "input": {"type": "noise", "noise": "minecraft:spaghetti_3d_rarity", "xz_scale": 2.0, "y_scale": 1.0}, "noise": "minecraft:spaghetti_3d_1", "rarity_value_mapper": "type_1"}),
        "horizon:synthetic/weird_type_2": dump({"type": "weird_scaled_sampler", "input": {"type": "noise", "noise": "minecraft:spaghetti_2d_modulator", "xz_scale": 2.0, "y_scale": 1.0}, "noise": "minecraft:spaghetti_2d", "rarity_value_mapper": "type_2"}),
        "horizon:synthetic/weird_constant_input": dump({"type": "weird_scaled_sampler", "input": 0.4, "noise": "minecraft:spaghetti_2d", "rarity_value_mapper": "type_2"}),
        "horizon:synthetic/end_islands": dump({"type": "end_islands"}),
        "horizon:synthetic/old_blended_noise": dump({"type": "old_blended_noise", "xz_scale": 0.5, "y_scale": 1.0, "xz_factor": 2.0, "y_factor": 3.0, "smear_scale_multiplier": 4.0}),
        "horizon:synthetic/blend_alpha": dump({"type": "blend_alpha"}),
        "horizon:synthetic/blend_offset": dump({"type": "blend_offset"}),
        "horizon:synthetic/beardifier": dump({"type": "beardifier"}),
        "horizon:synthetic/blend_density": dump({"type": "blend_density", "argument": {"type": "add", "argument1": 0.5, "argument2": noise2}}),
        "horizon:synthetic/interpolated": dump({"type": "interpolated", "argument": noise}),
        "horizon:synthetic/flat_cache": dump({"type": "flat_cache", "argument": noise}),
        "horizon:synthetic/cache_2d": dump({"type": "cache_2d", "argument": noise}),
        "horizon:synthetic/cache_once": dump({"type": "cache_once", "argument": noise}),
        "horizon:synthetic/cache_all_in_cell": dump({"type": "cache_all_in_cell", "argument": noise}),
        "horizon:synthetic/markers_nested": dump({"type": "add", "argument1": {"type": "cache_once", "argument": noise}, "argument2": {"type": "flat_cache", "argument": {"type": "cache_2d", "argument": noise}}}),
        "horizon:synthetic/markers_duplicate": dump({"type": "add", "argument1": {"type": "cache_once", "argument": noise}, "argument2": {"type": "cache_once", "argument": noise}}),
        "horizon:synthetic/spline_constant": dump({"type": "spline", "spline": 0.75}),
        "horizon:synthetic/spline_nested": dump({"type": "spline", "spline": {"coordinate": noise, "points": [{"location": -0.5, "derivative": 0.0, "value": 0.25}, {"location": 0.5, "derivative": 0.0, "value": {"coordinate": noise2, "points": [{"location": -1.0, "derivative": 0.0, "value": 1.0}, {"location": 1.0, "derivative": 0.0, "value": 2.0}]}}]}}),
    }
    return entries


def density_fixture():
    def dump(value):
        return json.dumps(value, separators=(",", ":"))
    return {
        "noises": {
            "minecraft:a": dump({"firstOctave": -3, "amplitudes": [1.0, 0.5, 0.0]}),
            "minecraft:b": dump({"firstOctave": -7, "amplitudes": [1.0, 1.0]}),
            "minecraft:c": dump({"firstOctave": 0, "amplitudes": [0.25, 0.0, 1.5]}),
        },
        "densities": {
            "minecraft:ref": dump({"type": "cache_once", "argument": {"type": "constant", "argument": 1.25}}),
            "minecraft:ref2": dump({"type": "shifted_noise", "shift_x": "minecraft:ref", "shift_y": 0.0, "shift_z": "minecraft:ref", "xz_scale": 0.25, "y_scale": 0.0, "noise": "minecraft:b"}),
        },
    }


def density_codec_corpus():
    """Native 1.21.5 DensityFunctions.DIRECT_CODEC boundary/malformed cases."""
    def d(value):
        return json.dumps(value, separators=(",", ":"))

    def obj(**fields):
        return d(fields)

    cases = [
        "[]", "null", "true", "false", '"minecraft:ref"', '"minecraft:missing"',
        '"123"', "{}", '{"type":null}', '{"type":true}', '{"type":1}',
        '{"type":[]}', '{"type":{}}', '{"type":"minecraft:missing"}',
        '{"type":"minecraft:missing","argument":1}',
        '{"unknown":1}',
        "-1000000", "-1000000.0000001", "-1000001", "-0", "-0.0", "0", "1",
        "1.5", "1000000", "1000000.0000001", "1000001", "1e999", "-1e999",
        "null", "true", '"1"', "[]", "{}",
        '{"type":"constant","argument":-1000000}',
        '{"type":"constant","argument":1000000}',
        '{"type":"constant","argument":-0.0}',
        '{"type":"constant","argument":1.0000000596046447753906250000000001}',
        '{"type":"constant","argument":-1000000.0000001}',
        '{"type":"constant","argument":1000000.0000001}',
        '{"type":"constant","argument":null}',
        '{"type":"constant","argument":true}',
        '{"type":"constant","argument":"1"}',
        '{"type":"constant","argument":[]}',
        '{"type":"constant"}',
        '{"type":"constant","argument":1,"argument":2}',
        '{"type":"constant","argument":1,"unknown":{}}',
    ]
    # Mapped unary functions.
    for kind in ["abs", "square", "cube", "half_negative", "quarter_negative", "squeeze"]:
        cases.extend([
            obj(type="minecraft:" + kind, argument=1.0),
            obj(type="minecraft:" + kind, argument="minecraft:ref"),
            obj(type="minecraft:" + kind, argument={"type": "noise", "noise": "minecraft:a", "xz_scale": 1.0, "y_scale": 1.0}),
            d({"type": "minecraft:" + kind}),
            d({"type": "minecraft:" + kind, "argument": None}),
            d({"type": "minecraft:" + kind, "argument": True}),
            d({"type": "minecraft:" + kind, "argument": []}),
            d({"type": "minecraft:" + kind, "argument": "minecraft:missing"}),
            d({"type": "minecraft:" + kind, "argument": 1.0, "unknown": 2}),
        ])
    # Two-argument functions.
    for kind in ["add", "mul", "min", "max"]:
        cases.extend([
            obj(type="minecraft:" + kind, argument1=1.0, argument2=2.0),
            obj(type="minecraft:" + kind, argument1="minecraft:ref", argument2="minecraft:ref2"),
            d({"type": "minecraft:" + kind, "argument1": 1.0}),
            d({"type": "minecraft:" + kind, "argument2": 1.0}),
            d({"type": "minecraft:" + kind, "argument1": 1.0, "argument2": None}),
            d({"type": "minecraft:" + kind, "argument1": 1.0, "argument2": True}),
            d({"type": "minecraft:" + kind, "argument1": "minecraft:missing", "argument2": 1.0}),
            d({"type": "minecraft:" + kind, "argument1": 1.0, "argument2": 1000001}),
        ])
    # clamp uses DIRECT_CODEC for input (string references rejected).
    cases.extend([
        obj(type="minecraft:clamp", input=0.0, min=-1.0, max=1.0),
        obj(type="minecraft:clamp", input={"type": "constant", "argument": 2.0}, min=-1.0, max=1.0),
        obj(type="minecraft:clamp", input={"type": "abs", "argument": "minecraft:ref"}, min=-1.0, max=1.0),
        obj(type="minecraft:clamp", input="minecraft:ref", min=-1.0, max=1.0),
        obj(type="minecraft:clamp", input=0.0, min=1.0, max=-1.0),
        d({"type": "minecraft:clamp", "input": 0.0, "min": 1.0}),
        d({"type": "minecraft:clamp", "min": -1.0, "max": 1.0}),
        d({"type": "minecraft:clamp", "input": 0.0, "min": None, "max": 1.0}),
        d({"type": "minecraft:clamp", "input": 0.0, "min": -1000001, "max": 1.0}),
        d({"type": "minecraft:clamp", "input": 0.0, "min": -1.0, "max": 1000001}),
        d({"type": "minecraft:clamp", "input": True, "min": -1.0, "max": 1.0}),
    ])
    # range_choice uses HOLDER_HELPER for all three density fields.
    cases.extend([
        obj(type="minecraft:range_choice", input=0.0, min_inclusive=-1.0, max_exclusive=1.0, when_in_range=1.0, when_out_of_range=2.0),
        obj(type="minecraft:range_choice", input="minecraft:ref", min_inclusive=-1.0, max_exclusive=1.0, when_in_range="minecraft:ref2", when_out_of_range=2.0),
        d({"type": "minecraft:range_choice", "input": 0.0, "min_inclusive": -1.0, "max_exclusive": 1.0, "when_in_range": 1.0}),
        d({"type": "minecraft:range_choice", "input": 0.0, "min_inclusive": -1.0, "max_exclusive": 1.0, "when_in_range": 1.0, "when_out_of_range": None}),
        d({"type": "minecraft:range_choice", "input": 0.0, "min_inclusive": None, "max_exclusive": 1.0, "when_in_range": 1.0, "when_out_of_range": 2.0}),
        d({"type": "minecraft:range_choice", "input": 0.0, "min_inclusive": -1000001, "max_exclusive": 1.0, "when_in_range": 1.0, "when_out_of_range": 2.0}),
        d({"type": "minecraft:range_choice", "input": 0.0, "min_inclusive": -1.0, "max_exclusive": 1000001, "when_in_range": 1.0, "when_out_of_range": 2.0}),
    ])
    # noise and shifted_noise.
    cases.extend([
        obj(type="minecraft:noise", noise="minecraft:a", xz_scale=1.0, y_scale=1.0),
        obj(type="minecraft:noise", noise="minecraft:a", xz_scale=0.0, y_scale=0.25),
        d({"type": "minecraft:noise", "noise": {"firstOctave": -3, "amplitudes": [1.0, 0.5]}, "xz_scale": 1.0, "y_scale": 1.0}),
        d({"type": "minecraft:noise", "noise": {"firstOctave": -3}, "xz_scale": 1.0, "y_scale": 1.0}),
        d({"type": "minecraft:noise", "noise": "minecraft:missing", "xz_scale": 1.0, "y_scale": 1.0}),
        d({"type": "minecraft:noise", "noise": 1, "xz_scale": 1.0, "y_scale": 1.0}),
        d({"type": "minecraft:noise", "noise": None, "xz_scale": 1.0, "y_scale": 1.0}),
        d({"type": "minecraft:noise", "noise": "minecraft:a", "xz_scale": "1", "y_scale": 1.0}),
        d({"type": "minecraft:noise", "noise": "minecraft:a", "xz_scale": 1.0}),
        d({"type": "minecraft:noise", "noise": "minecraft:a", "y_scale": 1.0}),
        obj(type="minecraft:shifted_noise", shift_x="minecraft:ref", shift_y=0.0, shift_z="minecraft:ref2", xz_scale=0.25, y_scale=0.0, noise="minecraft:b"),
        obj(type="minecraft:shifted_noise", shift_x=0.0, shift_y={"type": "constant", "argument": 1.0}, shift_z=0.0, xz_scale=0.0, y_scale=1.0, noise="minecraft:a"),
        d({"type": "minecraft:shifted_noise", "shift_x": 0.0, "shift_y": 0.0, "shift_z": 0.0, "xz_scale": 0.0, "y_scale": 0.0}),
        d({"type": "minecraft:shifted_noise", "shift_x": 0.0, "shift_y": 0.0, "shift_z": 0.0, "xz_scale": 0.0, "y_scale": 0.0, "noise": "minecraft:missing"}),
        d({"type": "minecraft:shifted_noise", "shift_x": None, "shift_y": 0.0, "shift_z": 0.0, "xz_scale": 0.0, "y_scale": 0.0, "noise": "minecraft:a"}),
        d({"type": "minecraft:shifted_noise", "shift_x": 0.0, "shift_y": "minecraft:missing", "shift_z": 0.0, "xz_scale": 0.0, "y_scale": 0.0, "noise": "minecraft:a"}),
    ])
    # Shift noise holders accept strings or inline NoiseParameters.
    for kind in ["shift", "shift_a", "shift_b"]:
        cases.extend([
            obj(type="minecraft:" + kind, argument="minecraft:a"),
            d({"type": "minecraft:" + kind, "argument": {"firstOctave": -3, "amplitudes": [1.0]}}),
            d({"type": "minecraft:" + kind}),
            d({"type": "minecraft:" + kind, "argument": None}),
            d({"type": "minecraft:" + kind, "argument": 1}),
            d({"type": "minecraft:" + kind, "argument": "minecraft:missing"}),
            d({"type": "minecraft:" + kind, "argument": {"firstOctave": -3}}),
        ])
    # weird_scaled_sampler.
    cases.extend([
        obj(type="minecraft:weird_scaled_sampler", input="minecraft:ref", noise="minecraft:a", rarity_value_mapper="type_1"),
        obj(type="minecraft:weird_scaled_sampler", input=0.25, noise="minecraft:b", rarity_value_mapper="type_2"),
        d({"type": "minecraft:weird_scaled_sampler", "input": 0.25, "noise": {"firstOctave": -3, "amplitudes": [1.0]}, "rarity_value_mapper": "type_1"}),
        d({"type": "minecraft:weird_scaled_sampler", "input": 0.25, "noise": "minecraft:a", "rarity_value_mapper": "type_3"}),
        d({"type": "minecraft:weird_scaled_sampler", "input": 0.25, "noise": "minecraft:a", "rarity_value_mapper": "TYPE1"}),
        d({"type": "minecraft:weird_scaled_sampler", "input": 0.25, "noise": "minecraft:a", "rarity_value_mapper": 1}),
        d({"type": "minecraft:weird_scaled_sampler", "input": 0.25, "noise": "minecraft:a", "rarity_value_mapper": None}),
        d({"type": "minecraft:weird_scaled_sampler", "input": 0.25, "noise": "minecraft:a"}),
        d({"type": "minecraft:weird_scaled_sampler", "input": None, "noise": "minecraft:a", "rarity_value_mapper": "type_1"}),
        d({"type": "minecraft:weird_scaled_sampler", "input": 0.25, "noise": "minecraft:missing", "rarity_value_mapper": "type_1"}),
    ])
    # old_blended_noise ranges (scales 0.001..1000, smear 1..8).
    for scale in ["0.001", "0.000999999999", "1", "1000", "1000.0000001", "1e999", "null", "true", '"1"']:
        cases.append(
            '{"type":"minecraft:old_blended_noise","xz_scale":' + scale
            + ',"y_scale":1.0,"xz_factor":1.0,"y_factor":1.0,"smear_scale_multiplier":2.0}'
        )
    for smear in ["1", "0.999999999", "8", "8.000000001", "1e999", "null", "true", '"-1"']:
        cases.append(
            '{"type":"minecraft:old_blended_noise","xz_scale":1.0,"y_scale":1.0,'
            '"xz_factor":1.0,"y_factor":1.0,"smear_scale_multiplier":' + smear + "}"
        )
    cases.extend([
        d({"type": "minecraft:old_blended_noise", "xz_scale": 1.0, "y_scale": 1.0, "xz_factor": 1.0, "y_factor": 1.0}),
        d({"type": "minecraft:old_blended_noise", "xz_scale": 1.0, "y_scale": 1.0, "xz_factor": 1.0, "y_factor": 1.0, "smear_scale_multiplier": 2.0, "unknown": 5}),
    ])
    # y_clamped_gradient integer bounds and values.
    for token in ["-4065", "-4064", "4062", "4063", "null", "true", '"0"', "4294967296", "-4294967296", "16.9", "1e2", "1e999", "12e1", "123e-1"]:
        cases.append(
            '{"type":"minecraft:y_clamped_gradient","from_y":' + token
            + ',"to_y":10,"from_value":1.5,"to_value":-1.5}'
        )
        cases.append(
            '{"type":"minecraft:y_clamped_gradient","from_y":0,"to_y":' + token
            + ',"from_value":1.5,"to_value":-1.5}'
        )
    cases.extend([
        obj(type="minecraft:y_clamped_gradient", from_y=-4064, to_y=4062, from_value=1.5, to_value=-1.5),
        obj(type="minecraft:y_clamped_gradient", from_y=0, to_y=0, from_value=-1.0, to_value=1.0),
        d({"type": "minecraft:y_clamped_gradient", "from_y": 0, "to_y": 10, "from_value": None, "to_value": 1.0}),
        d({"type": "minecraft:y_clamped_gradient", "from_y": 0, "to_y": 10, "from_value": 1000001, "to_value": 1.0}),
        d({"type": "minecraft:y_clamped_gradient", "from_y": 0, "to_y": 10, "from_value": 1.0, "to_value": -1000001}),
    ])
    # spline nested/constant/empty/field validation.
    cases.extend([
        '{"type":"minecraft:spline","spline":0.5}',
        '{"type":"minecraft:spline","spline":1e999}',
        '{"type":"minecraft:spline","spline":-0.0}',
        obj(type="minecraft:spline", spline={"coordinate": "minecraft:ref", "points": [{"location": 0.0, "derivative": 0.0, "value": 0.5}]}),
        obj(type="minecraft:spline", spline={"coordinate": 0.0, "points": [{"location": 1.0, "derivative": 0.5, "value": 0.5}, {"location": 0.0, "derivative": -0.5, "value": {"coordinate": "minecraft:ref2", "points": [{"location": 0.5, "derivative": 0.0, "value": 1.0}]}}]}),
        d({"type": "minecraft:spline", "spline": {"coordinate": 0.0, "points": []}}),
        d({"type": "minecraft:spline", "spline": {"coordinate": 0.0}}),
        d({"type": "minecraft:spline", "spline": {"points": [{"location": 0.0, "derivative": 0.0, "value": 0.5}]}}),
        d({"type": "minecraft:spline", "spline": {"coordinate": 0.0, "points": [{"location": 0.0, "derivative": 0.0}]}}),
        d({"type": "minecraft:spline", "spline": {"coordinate": 0.0, "points": [{"location": 0.0, "value": 0.5}]}}),
        d({"type": "minecraft:spline", "spline": {"coordinate": 0.0, "points": [{"derivative": 0.0, "value": 0.5}]}}),
        d({"type": "minecraft:spline", "spline": {"coordinate": "minecraft:missing", "points": [{"location": 0.0, "derivative": 0.0, "value": 0.5}]}}),
        d({"type": "minecraft:spline", "spline": [{"coordinate": 0.0, "points": []}]}),
        d({"type": "minecraft:spline"}),
    ])
    # Marker types and stream/constant markers.
    for kind in ["interpolated", "flat_cache", "cache_2d", "cache_once", "cache_all_in_cell"]:
        cases.extend([
            obj(type="minecraft:" + kind, argument=1.0),
            obj(type="minecraft:" + kind, argument="minecraft:ref"),
            obj(type="minecraft:" + kind, argument={"type": "constant", "argument": 1.25}),
            d({"type": "minecraft:" + kind}),
            d({"type": "minecraft:" + kind, "argument": None}),
            d({"type": "minecraft:" + kind, "argument": True}),
            d({"type": "minecraft:" + kind, "argument": []}),
            d({"type": "minecraft:" + kind, "argument": "minecraft:missing"}),
            d({"type": "minecraft:" + kind, "argument": 1.0, "unknown": 2}),
        ])
    for kind in ["end_islands", "blend_alpha", "blend_offset", "beardifier"]:
        cases.extend([
            obj(type="minecraft:" + kind),
            obj(type="minecraft:" + kind, unknown=1),
            d({"type": "minecraft:" + kind, "argument": 1.0}),
        ])
    cases.extend([
        obj(type="minecraft:blend_density", argument=1.0),
        obj(type="minecraft:blend_density", argument="minecraft:ref"),
        d({"type": "minecraft:blend_density"}),
        d({"type": "minecraft:blend_density", "argument": None}),
        d({"type": "minecraft:blend_density", "argument": True}),
        d({"type": "minecraft:blend_density", "argument": "minecraft:missing"}),
        '{"type":"minecraft:end_islands","type":"minecraft:blend_alpha"}',
        '{"type":"minecraft:add","type":"minecraft:mul","argument1":1.0,"argument2":2.0}',
    ])
    return cases


def settings_corpus(resources):
    for text in resources.values():
        yield "noise_settings " + json.dumps(json.loads(text)["noise"], separators=(",", ":"))
    minima = [-2**31, -2033, -2032, -2031, -65, -64, -16, -1, 0, 1, 16, 2031, 2032, 2**31 - 1]
    heights = [-2**31, -16, -1, 0, 1, 15, 16, 128, 384, 4063, 4064, 4065, 2**31 - 1]
    for minimum in minima:
        for height in heights:
            yield f'noise_settings {{"min_y":{minimum},"height":{height},"size_horizontal":1,"size_vertical":2}}'
            yield f"settings_create {minimum} {height}"
    fields = ["min_y", "height", "size_horizontal", "size_vertical"]
    tokens = [
        "null", "true", '"16"', "4294967296", "4294967312",
        "-4294967312.999999999999", "15.9999999999999999999",
        "16.9999999999999999999", "16e0", "16e-1", "16e99",
        "1.9999999999999999999", "4294967297", "0", "1", "4", "5",
    ]
    for field in fields:
        for value in tokens:
            fixed = {"min_y": "0", "height": "16", "size_horizontal": "1", "size_vertical": "2"}
            fixed[field] = value
            yield "noise_settings {" + ",".join(f'"{k}":{v}' for k, v in fixed.items()) + "}"
    for text in [
        '{}', '[]', 'null', '{"min_y":0}',
        '{"height":0,"size_horizontal":1,"size_vertical":2}',
        '{"min_y":0,"height":16}',
        '{"min_y":0,"height":16,"size_horizontal":1}',
        '{"min_y":0,"height":16,"size_vertical":2}',
        '{"min_y":0,"height":16,"size_horizontal":1,"size_vertical":2}',
        '{"min_y":0,"height":16,"size_horizontal":1,"size_vertical":2,"ignored":0}',
        '{"min_y":0,"height":16,"height":32,"size_horizontal":1,"size_vertical":2}',
        '{"min_y":0,"height":16,"size_horizontal":1,"size_vertical":2,"size_horizontal":3}',
        '{"min_y":0,"height":16,"size_horizontal":null,"size_vertical":2}',
        '{"min_y":0,"height":16,"size_horizontal":1,"size_vertical":null}',
    ]:
        yield "noise_settings " + text


def aquifer_corpus():
    rng = random.Random(0x484f52495a4f4e464c554944)
    bits = [0,0x8000000000000000,1,0x8000000000000001,0x3ff0000000000000,0xbff0000000000000,0x7fefffffffffffff,0xffefffffffffffff,0x7ff0000000000000,0xfff0000000000000,0x7ff0000000000001,0xfff8000000000000]
    for sea in [-2**31,-64,-54,0,63,2**31-1]:
        for fluid in range(5):
            for y in [-2**31,-4065,-4064,-65,-64,-55,-54,-53,-1,0,62,63,64,2**31-1]:
                for value in bits:
                    yield f"aquifer {sea} {fluid} 0 {y} 0 {value:016x}"
    for _ in range(4096):
        sea,x,y,z = [rng.randrange(-2**31,2**31) for _ in range(4)]
        yield f"aquifer {sea} {rng.randrange(5)} {x} {y} {z} {rng.getrandbits(64):016x}"


def noise_aquifer_corpus(bundle, resources):
    """Stateful original transport, with vanilla samplers and fault injection."""
    rng = random.Random(0x484f52495a4f4e41515549)
    density_bits = ["0000000000000000","8000000000000000","bff0000000000000","bfb999999999999a","0000000000000001","8000000000000001","7ff0000000000000","fff0000000000000","7ff0000000000001","fff8000000000000"]
    def emit(seed, legacy, setting, fixture):
        return f"noise_aquifer {seed} {legacy} {bundle} {setting} "+json.dumps(fixture,separators=(",",":"))
    def fixture(minimum, sizes=(16,128,16), steps=(1,1,1), count=128):
        queries=[]
        for i in range(count):
            # Exercise strided volume extents, not just density lattice samples.
            p=[minimum[a]+rng.randrange(sizes[a]*steps[a]) for a in range(3)]
            queries.append([*p,density_bits[i%len(density_bits)]])
        queries += queries[:16] + list(reversed(queries[:16]))
        return {"sizes":sizes,"minimum":minimum,"steps":steps,"sea":63,"fluid":0,"queries":queries}
    for setting in sorted(resources):
        for seed in [0,1,-1,-2**63,2**63-1,0x123456789abcdef]:
            for legacy in [0,1]:
                f=fixture([-16,-64,32])
                yield emit(seed,legacy,setting,f)
    def gradient(axis, low, high, start, end):
        return {"type":"gradient","axis":axis,"from_coordinate":low,"to_coordinate":high,"from_value":start,"to_value":end}
    base={"barrier":0,"fluid_level_floodedness":gradient("x",-96,96,-1,1),"fluid_level_spread":gradient("y",-4,4,-1,1),"lava":gradient("z",-4,4,-1,1),"exclusion":0,"surface_level":96}
    # 1.21.5's Aquifer builds a chunk-scoped grid and packs locations into
# BlockPos's signed 26-bit coordinates; use chunk-aligned world-border
# extremes here (the old 26.3 fixture used 33554416/2147483600, outside
# 1.21.5's valid BlockPos coordinate range and world border).
    origins=[[0,-64,0],[-16,-80,32],[30000000,-64,-30000000],[-30000000,-64,30000000]]
    float_bits=["00000000","80000000","00000001","80000001","3f800000","bf800000","3f19999a","3f4ccccd","7f800000","ff800000","7fc00000","7f800001","7f7fffff","ff7fffff"]
    for scenario in range(160):
        f=fixture(origins[scenario%len(origins)],count=192)
        config=dict(base)
        if scenario%5==0: config["fluid_level_floodedness"]=[-1,0,.4,.6,.8,1][scenario%6]
        if scenario%7==0: config["surface_level"]=[-96,-64,-20,0,64,96,256][scenario%7]
        if scenario%9==0: config["exclusion"]=1
        f["config"]=json.dumps(config,separators=(",",":"))
        f["sea"]=[-2**31,-64,-54,-10,0,63,2**31-1][scenario%7]
        f["fluid"]=scenario%8
        if scenario%3==0:
            f["overrides"]=[None]*6
            f["overrides"][(scenario//3)%6]=float_bits[(scenario//3)%len(float_bits)]
        if scenario%11==0:
            f["steps"]=[4,2,4]; f["sizes"]=[4,64,4]
        if scenario%13==0:
            # Preserve the scheduling flag after a failed array access.
            f["queries"] += [[f["minimum"][0]+512,0,f["minimum"][2],"bff0000000000000"]]
        yield emit(rng.randrange(-2**63,2**63),scenario%2,"minecraft:overworld",f)
    for field in range(6):
        for value in float_bits:
            f=fixture([0,-54,0],sizes=(16,64,16),count=128)
            config=dict(base);config["fluid_level_floodedness"]=.6
            config["fluid_level_spread"]=gradient("x",-4,4,-1,1)
            f["config"]=json.dumps(config,separators=(",",":"))
            f["overrides"]=[None]*6;f["overrides"][field]=value
            yield emit(0,field%2,"minecraft:overworld",f)
    # Fail once at each binding's first/second evaluation, then retry the same
    # ordered queries. This also exercises constructor surface-volume failure.
    for field in range(6):
        for occurrence in [1,2,8]:
            f=fixture([0,-54,0],sizes=(16,64,16),count=0)
            config=dict(base);config["fluid_level_floodedness"]=.6
            config["fluid_level_spread"]=gradient("x",-4,4,-1,1)
            f["config"]=json.dumps(config,separators=(",",":"));f["fail"]=[field,occurrence]
            f["queries"]=[[x,y,z,"bfb999999999999a"] for x in range(16) for y in [-40,-30,-20,-10,0] for z in [0,7,15]]
            if field==0:
                # 1.21.5 Aquifer grids are one 16x16 chunk column; keep the
                # taller 96-block volume and cover its full chunk footprint.
                f["sizes"]=[16,96,16]
                f["queries"]=[[x,y,z,"bfb999999999999a"] for x in range(16) for y in range(-40,41,2) for z in range(0,16,2)]
            f["queries"] += f["queries"][:64]
            yield emit(0,field%2,"minecraft:overworld",f)
    # Required-field codecs and malformed roots are validated before binding.
    configs=["null","[]","{}"]
    for field in base:
        for value in [None,True,{},"minecraft:missing"]:
            config=dict(base);config[field]=value;configs.append(json.dumps(config,separators=(",",":")))
        config=dict(base);del config[field];configs.append(json.dumps(config,separators=(",",":")))
    for config in configs:
        f=fixture([0,-64,0],count=0);f["config"]=config
        yield emit(0,0,"minecraft:overworld",f)


def index_corpus():
    rng = random.Random(0x484f52495a4f4e54524545)
    def command(branching, entries, targets):
        return f"index {branching} "+json.dumps({"entries":entries,"targets":targets},separators=(",",":"))
    def entry(coordinates, offset=0):
        return {"coordinates":coordinates,"offset":offset}
    # 1.21.5 Climate.ParameterList builds a fixed six-child RTree; the command
    # keeps a branching slot (always 6) for transport compatibility with the
    # bounded Rust API while testing only native 1.21.5 tree construction.
    branching = 6
    # Warm ties deliberately differ from a fresh index and brute list order.
    ties = [entry([[x,x]]+[[0,0]]*5) for x in [-10,10]]
    yield command(branching,ties,[[x]+[0]*5 for x in [10,0,-10,0,10,0]])
    yield command(branching,[entry([[0,0]]*6) for _ in range(40)],[[0]*6,[1]*6,[0]*6])
    yield command(branching,[],[[0]*6])
    for scale in range(2,33):
        counts = sorted({1,scale-1,scale,scale+1,scale**2-1,scale**2,scale**2+1})
        for count in counts:
            entries = []
            for i in range(count):
                coordinates = []
                for _ in range(6):
                    low = rng.randrange(-20000,20001)
                    coordinates.append([low,low+rng.randrange(0,4001)])
                if i and i%7 == 0:
                    entries.append(dict(entries[i-1]))
                else:
                    entries.append(entry(coordinates,rng.randrange(0,10001)))
            targets = [[rng.randrange(-30000,30001) for _ in range(6)] for _ in range(32)]
            targets += targets[:8]
            yield command(branching,entries,targets)
    for count in [5,6,7,35,36,37,215,216,217,1295,1296,1297,7775,7776,7777,46655,46656,46657]:
        entries = [entry([[i%17-8,i%17-8]]*6,i%3) for i in range(count)]
        yield command(branching,entries,[[x]*6 for x in [-10,0,10,0]])
    for count in [6858,6859,6860,65536]:
        entries = [entry([[0,0]]*6) if count == 65536 else entry([[i%17-8,i%17-8]]*6,i%3) for i in range(count)]
        yield command(branching,entries,[[x]*6 for x in [-10,0,10,0]])
    extremes = [-2**63,-2**63+1,-2**31,-1,0,1,2**31-1,2**63-2,2**63-1]
    for count in [1,2,6,7,362]:
        entries = [entry([[rng.choice(extremes),rng.choice(extremes)] for _ in range(6)],rng.choice(extremes)) for _ in range(count)]
        yield command(branching,entries,[[rng.choice(extremes) for _ in range(6)] for _ in range(128)])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prepare",action="store_true")
    args = parser.parse_args()
    build = lab.LOCAL/"rust-worldgen-parity"
    build.mkdir(parents=True,exist_ok=True)
    report_path = build/"report.json"
    report_path.unlink(missing_ok=True)
    if args.prepare: lab.prepare()
    lock,jars,libraries = base.verify_artifacts()
    resources = noise_resources(jars["server"])
    if not resources: raise ValueError("pinned noise registry is empty")
    if resources != noise_resources(jars["client"]): raise ValueError("client/server noise registry resources differ")
    densities = registry_resources(jars["server"],"density_function")
    if not densities or densities != registry_resources(jars["client"],"density_function"):
        raise ValueError("client/server density registry resources differ or are empty")
    settings = registry_resources(jars["server"],"noise_settings")
    if not settings or settings != registry_resources(jars["client"],"noise_settings"):
        raise ValueError("client/server noise settings resources differ or are empty")
    tags = tag_resources(jars["server"])
    if not tags or tags != tag_resources(jars["client"]):
        raise ValueError("client/server block tag resources differ or are empty")
    def named(resources, kind):
        prefix = f"data/minecraft/worldgen/{kind}/"
        return {"minecraft:"+name[len(prefix):-5]:text for name,text in resources.items()}
    bundle = build/"registries.json"
    named_settings = named(settings,"noise_settings")
    synthetic_noise_entries = synthetic_noises()
    synthetic_density_entries = synthetic_densities()
    bundle_noises = dict(named(resources,"noise"))
    bundle_noises.update(synthetic_noise_entries)
    bundle_densities = dict(named(densities,"density_function"))
    bundle_densities.update(synthetic_density_entries)
    density_fixture_path = build/"density-fixture.json"
    density_fixture_path.write_text(json.dumps(density_fixture(),separators=(",",":")),encoding="utf-8")
    source = lab.ROOT/"mods/horizon/src/test/java/dev/horizonlab/parity/VanillaWorldgenOracle.java"
    exporter = source.with_name("VanillaBiomeExport.java")
    tag_exporter = source.with_name("VanillaTagExport.java")
    sources = [source,exporter,tag_exporter,Path(__file__),lab.ROOT/"tools/test_rust_parity.py",lab.ROOT/"tools/lab.py",
               *sorted((lab.ROOT/"crates/horizon-core").rglob("*.rs")),*sorted((lab.ROOT/"crates/horizon-world").rglob("*.rs")),
               lab.ROOT/"crates/horizon-core/Cargo.toml",lab.ROOT/"crates/horizon-world/Cargo.toml",lab.ROOT/"Cargo.toml",lab.ROOT/"Cargo.lock"]
    tested_sources = base.source_hashes(sources)
    classes = build/"classes"
    classes.mkdir(exist_ok=True)
    dependency_path = os.pathsep.join(map(str,libraries))
    base.run(["javac","--release",str(lock["minecraft"]["java_major"]),"-proc:none","-cp",os.pathsep.join([str(jars["server"]),dependency_path]),"-d",str(classes),str(source),str(exporter),str(tag_exporter)])
    preset_files = {}
    preset_tables = None
    for side,jar in jars.items():
        exported = build/f"biome-presets-{side}.json"
        base.run(["java","-Xmx512M","-cp",os.pathsep.join([str(classes),str(jar),dependency_path]),"dev.horizonlab.parity.VanillaBiomeExport",str(exported)])
        tables = json.loads(exported.read_text(encoding="utf-8"))
        if not tables: raise ValueError("built-in biome parameter tables are empty")
        if preset_tables is not None and tables != preset_tables: raise ValueError("client/server built-in biome parameter tables differ")
        preset_tables = tables
        preset_files[side] = exported
    block_elements = None
    tag_export_files = {}
    for side,jar in jars.items():
        exported = build/f"blocks-{side}.json"
        base.run(["java","-Xmx512M","-cp",os.pathsep.join([str(classes),str(jar),dependency_path]),"dev.horizonlab.parity.VanillaTagExport",str(exported)])
        elements = json.loads(exported.read_text(encoding="utf-8"))
        if not elements: raise ValueError("block identifiers are empty")
        if block_elements is not None and elements != block_elements: raise ValueError("client/server block identifiers differ")
        block_elements = elements
        tag_export_files[side] = exported
    bundle.write_text(json.dumps({"tags":tags,"block_elements":block_elements,"noises":bundle_noises,"densities":bundle_densities,"settings":named_settings,"presets":preset_tables},separators=(",",":")),encoding="utf-8")
    commands = list(corpus(resources))
    commands.extend(f"density_function {density_fixture_path} {text}" for text in density_codec_corpus())
    commands.extend(climate_corpus())
    commands.extend(index_corpus())
    commands.extend(climate_codec_corpus())
    commands.extend(settings_corpus(settings))
    commands.extend(tag_corpus(tags))
    commands.append(f"tag_registry {bundle}")
    commands.extend(aquifer_corpus())
    commands.extend(noise_aquifer_corpus(bundle,named_settings))
    for seed in [0,1,-1,-2**63,2**63-1,0x123456789abcdef]:
        for legacy in [0,1]:
            for optimized in [0,1]:
                commands.append(f"registry {seed} {legacy} {optimized} {bundle}")
                for name in named_settings:
                    commands.append(f"router {seed} {legacy} {optimized} {bundle} {name}")
    inputs = build/"inputs.txt"
    inputs.write_text("\n".join(commands)+"\n",encoding="utf-8")
    fixture_paths = [bundle,inputs,density_fixture_path,*preset_files.values(),*tag_export_files.values()]
    tested_fixtures = base.source_hashes(fixture_paths)
    # The fast profile is optimized without thin LTO; never --release.
    base.run(["cargo","build","--profile","fast","--bin","horizon-worldgen-parity"])
    metadata = json.loads(subprocess.check_output(["cargo","metadata","--no-deps","--format-version","1"],cwd=lab.ROOT,text=True))
    binary = Path(metadata["target_directory"])/"fast"/("horizon-worldgen-parity.exe" if os.name == "nt" else "horizon-worldgen-parity")
    candidate = build/"rust.txt"
    with inputs.open("rb") as stdin,candidate.open("wb") as stdout: base.run([str(binary)],stdin=stdin,stdout=stdout)
    injected_failures = Counter()
    aquifer_outcomes = Counter()
    with candidate.open(encoding="utf-8") as stream:
        for line in stream:
            if line.startswith("sample failure "): injected_failures[line.strip().split()[-1]] += 1
            elif line.startswith("aquifer result "): aquifer_outcomes[line.strip()[len("aquifer result "):]] += 1
    if dict(injected_failures) != {str(field):3 for field in range(6)}:
        raise ValueError(f"Aquifer failure corpus did not hit every injected failure: {injected_failures}")
    references = []
    for side,jar in jars.items():
        reference = build/f"vanilla-{side}.txt"
        base.run(["java","-Xmx512M","-cp",os.pathsep.join([str(classes),str(jar),dependency_path]),"dev.horizonlab.parity.VanillaWorldgenOracle",str(inputs),str(reference)])
        matched = base.compare(reference,candidate)
        references.append({"side":side,"jar_sha256":lab.digest(jar,"sha256"),"output_sha256":lab.digest(reference,"sha256"),"matched_output_lines":matched,"biome_export_sha256":lab.digest(preset_files[side],"sha256"),"block_export_sha256":lab.digest(tag_export_files[side],"sha256")})
        print(f"{side}: {matched:,} world-generation codec output lines match Rust",flush=True)
    base.ensure_sources_unchanged(sources,tested_sources)
    base.ensure_sources_unchanged(fixture_paths,tested_fixtures)
    report = {"schema":1,"minecraft":lock["minecraft"]["version"],"platform":platform.platform(),
              "java":subprocess.check_output(["java","--version"],text=True).splitlines()[0],"rustc":subprocess.check_output(["rustc","--version"],text=True).strip(),
              "manifest_sha1":lock["minecraft"]["manifest_sha1"],"commands":len(commands),"command_counts":dict(Counter(line.split()[0] for line in commands)),"noise_aquifer_injected_failures":dict(injected_failures),"noise_aquifer_outcomes":dict(aquifer_outcomes),"block_tag_entries":len(tags),"block_identifier_entries":len(block_elements),"block_tag_resources_sha256":{name:hashlib.sha256(text.encode("utf-8")).hexdigest() for name,text in tags.items()},"noise_registry_entries":len(resources),"synthetic_noise_entries":len(synthetic_noise_entries),"density_registry_entries":len(densities),"synthetic_density_entries":len(synthetic_density_entries),"noise_settings_entries":len(settings),"biome_parameter_entries":{name:len(json.loads(text)) for name,text in preset_tables.items()},
              "biome_tables_sha256":{name:hashlib.sha256(text.encode("utf-8")).hexdigest() for name,text in preset_tables.items()},"fixtures_sha256":tested_fixtures,
              "noise_resources_sha256":{name:hashlib.sha256(text.encode("utf-8")).hexdigest() for name,text in resources.items()},
              "density_resources_sha256":{name:hashlib.sha256(text.encode("utf-8")).hexdigest() for name,text in densities.items()},
              "synthetic_density_resources_sha256":{name:hashlib.sha256(text.encode("utf-8")).hexdigest() for name,text in synthetic_density_entries.items()},
              "noise_settings_resources_sha256":{name:hashlib.sha256(text.encode("utf-8")).hexdigest() for name,text in settings.items()},
              "inputs_sha256":lab.digest(inputs,"sha256"),"rust_output_sha256":lab.digest(candidate,"sha256"),"sources_sha256":tested_sources,"references":references,
              "scope":"Minecraft 1.21.5 world-generation JSON codec parity against the pinned named vanilla JARs. Noise: native `NoiseParameters.DIRECT_CODEC` (`firstOctave` int conversion/truncation/wrapping, required `amplitudes` list, zero/negative/finite-boundary/overflow-to-infinity values, no length or finiteness bound, null/malformed types, duplicate and ignored keys, unused legacy 26.3 keys ignored), NormalNoise definition valueFactor/range metadata and nonzero octave metadata with f64 bit output, modern/legacy and Nether construction, scalar samples and parent RNG state. Density codecs: native 1.21.5 `DensityFunctions.DIRECT_CODEC` boundary/malformed cases against a deterministic fixture registry covering every registered 1.21.5 type and field codec (including constant range, DIRECT_CODEC-only clamp input, HOLDER_HELPER references, inline NoiseParameters holders, shifted_noise, weird_scaled_sampler type_1/type_2, old_blended_noise scale bounds, y_clamped_gradient int bounds, splines, markers, unit markers, enum and malformed/duplicate keys). The fixture is decoded by both sides; inline noise holders parse but are not wired/evaluated because 1.21.5 RandomState rejects keyless holders. Registry/router: all 35 bundled density functions plus deterministic synthetic entries covering every native 1.21.5 density type absent from the resources; named forward references; declared f64 min/max matching DensityFunction.minValue/maxValue including legacy Nether/SHIFT noise substitution, clamp bounds, BlendDensity infinities, WorldField markers and full 1.21.5 EndIslands; semantic X/Y/Z axes; per-root distinct Marker compile counts (optimized cumulative counts and raw pass-through evaluation); full f64 scalar values and repeated strided volumes including single-layer surface volumes; the 15-field native noise_router selecting the same eight fields as the oracle (initial_density_without_jaggedness relabeled chunk_surface_level), RandomState-style wiring and climate sampler binding; biome identities at scalar and prepared bulk quart positions. Settings: four-field 1.21.5 NoiseSettings.CODEC bounds/alignment, create helper, LevelHeightAccessor clamping and malformed types. Climate parameter/index codecs, quantization, biome presets, TagEntry/TagFile/TagLoader, DisabledAquifer and noise-based Aquifer fixtures are compared with all double density/noise events in canonical unsigned f64 bits; the climate index corpus uses the fixed six-child 1.21.5 RTree, and the noise-aquifer fixtures use 1.21.5 chunk-scoped 16x16 grids, chunk-aligned world-border extremes, the oracle constructor surface-volume/cache/skip adapter and per-field injected-failure call counters (the old 32x32 multi-chunk grid, >world-border 26-bit BlockPos coordinates and shared failure counter were 26.3-only test transport). Dual-shape acceptance: Rust also accepts prepared 26.3 noise/density/settings forms (`base_octave`/`amplitude_modifiers`, `input`/`left`/`right`/`from_coordinate`, legacy cache/interpolated/end_outer_islands/gradient, eight-field chunk_surface_level routers) so existing game bundles keep loading; those legacy aliases are intentionally broader than the strict 1.21.5 codec and are not expected to be rejected by the Rust parser. Not covered: Gson permissive non-JSON syntax; inline noise holders reaching RandomState/seeded compilation; complete NoiseGeneratorSettings/surface-rule codecs, material rules, terrain/aquifer equivalence beyond the existing fixtures, biome property codecs, chunk generation, gameplay and rendering. Source and private fixture mutations during validation invalidate the report."}
    lab.write_json(report_path,report)
    print(f"Scoped world-generation codec parity passed: {report_path}")


if __name__ == "__main__":
    main()
