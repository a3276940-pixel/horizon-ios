#!/usr/bin/env python3
"""Structural differences between 1.21.5's and 26.3's worldgen JSON files of the same name.

  worldgen_diff.py A_WORLDGEN B_WORLDGEN [FOLDER...]

Walks both trees together and counts, per folder and the nearest enclosing "type" value,
keys only in 1.21.5 (-), keys only in 26.3 (+) and values whose JSON kind differs (~).
"""
import collections
import json
import os
import sys

A, B = sys.argv[1], sys.argv[2]
only = set(sys.argv[3:])
counts = collections.Counter()
examples = {}


def kind(v):
    return type(v).__name__


def walk(a, b, path, ctx, folder, name):
    if isinstance(a, dict) and isinstance(b, dict):
        c = a.get("type", ctx) if isinstance(a.get("type"), str) else ctx
        for k in a:
            if k not in b:
                key = (folder, c, "-" + k)
                counts[key] += 1
                examples.setdefault(key, (name, path, json.dumps(a[k])[:160], None))
        for k in b:
            if k not in a:
                key = (folder, c, "+" + k)
                counts[key] += 1
                examples.setdefault(key, (name, path, None, json.dumps(b[k])[:160]))
        for k in a:
            if k in b:
                walk(a[k], b[k], path + "/" + k, c, folder, name)
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            key = (folder, ctx, "len@" + path.split("/")[-1])
            counts[key] += 1
            examples.setdefault(key, (name, path, str(len(a)), str(len(b))))
        for i, (x, y) in enumerate(zip(a, b)):
            walk(x, y, path + "/[]", ctx, folder, name)
    elif kind(a) != kind(b) and not (isinstance(a, (int, float)) and isinstance(b, (int, float))):
        key = (folder, ctx, "~" + path.split("/")[-1] + f":{kind(a)}->{kind(b)}")
        counts[key] += 1
        examples.setdefault(key, (name, path, json.dumps(a)[:160], json.dumps(b)[:160]))


for folder in sorted(os.listdir(A)):
    if only and folder not in only:
        continue
    fa = os.path.join(A, folder)
    fb = os.path.join(B, folder)
    if not os.path.isdir(fb):
        continue
    for root, _, files in os.walk(fa):
        for f in files:
            pa = os.path.join(root, f)
            rel = os.path.relpath(pa, fa)
            pb = os.path.join(fb, rel)
            if not os.path.exists(pb):
                continue
            with open(pa, encoding="utf-8") as h:
                a = json.load(h)
            with open(pb, encoding="utf-8") as h:
                b = json.load(h)
            walk(a, b, "", None, folder, rel)

for key, n in sorted(counts.items(), key=lambda kv: (kv[0][0], str(kv[0][1]), kv[0][2])):
    name, path, ea, eb = examples[key]
    print(f"{key[0]:16} {str(key[1]):42} {key[2]:40} x{n}  e.g. {name}{path}")
    if ea is not None:
        print(f"{'':20}1.21.5: {ea}")
    if eb is not None:
        print(f"{'':20}26.3:   {eb}")
