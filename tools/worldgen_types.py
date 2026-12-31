#!/usr/bin/env python3
"""Every "type" (and "predicate_type", "processor_type") value used in a worldgen data tree,
by folder and by the key it sits under.

  worldgen_types.py WORLDGEN_DIR > out.txt
"""
import collections
import json
import os
import sys

root = sys.argv[1]
found = collections.defaultdict(collections.Counter)


def walk(v, parent, folder):
    if isinstance(v, dict):
        for k in ("type", "predicate_type", "processor_type", "placement_type"):
            t = v.get(k)
            if isinstance(t, str):
                found[(folder, parent, k)][t] += 1
        for k, x in v.items():
            walk(x, k, folder)
    elif isinstance(v, list):
        for x in v:
            walk(x, parent, folder)


for folder in sorted(os.listdir(root)):
    for r, _, files in os.walk(os.path.join(root, folder)):
        for f in files:
            if f.endswith(".json"):
                with open(os.path.join(r, f), encoding="utf-8") as h:
                    walk(json.load(h), "<root>", folder)

for (folder, parent, k), types in sorted(found.items()):
    print(f"{folder} {parent} {k}: " + " ".join(sorted(t.removeprefix("minecraft:") for t in types)))
