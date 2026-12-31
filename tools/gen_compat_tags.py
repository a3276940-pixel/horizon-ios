#!/usr/bin/env python3
"""Generate crates/horizon-prepare/src/compat_tags.json: the block tags 26.x reads where 1.21.5
hard-codes the same lists in its classes (supports_vegetation, supports_warped_fungus, ...).

Horizon's Rust code was written against 26.3, which turned many of 1.21.5's `instanceof` and
`state.is(Blocks.X)` checks into data-pack tags. horizon-prepare adds these definitions to a
1.21.5 resource folder (only for tags the pinned data pack lacks), so that code keeps working.
Each definition is 26.3's own, with the blocks and tags 1.21.5 doesn't have removed; whether
1.21.5's code checks exactly that list is verified tag by tag (docs/port-1.21.5.md).

  gen_compat_tags.py NEW_BLOCK_TAGS_26_3 RESOURCES_1_21_5
    NEW_BLOCK_TAGS_26_3: a 26.3 resource folder's block-tags.json
    RESOURCES_1_21_5:    the 1.21.5 resource folder (block-tags.json, facts.json)
"""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "crates/horizon-prepare/src/compat_tags.json"

# 26.x tags Horizon no longer adds: the 1.21.5 code they stood for now uses exact
# 1.21.5 logic (FlowingFluid's blocksMotion()/canHoldAnyFluid and LiquidBlock wash-away;
# StemBlock/AttachedStemBlock farmland and CropBlock crop survival).
DROPPED = {
    "minecraft:blocks_fluid_flow",
    "minecraft:washed_away_by_fluids",
    "minecraft:grows_crops",
    "minecraft:supports_crops",
    "minecraft:supports_stem_crops",
    "minecraft:supports_melon_stem",
    "minecraft:supports_melon_stem_fruit",
    "minecraft:supports_pumpkin_stem",
    "minecraft:supports_pumpkin_stem_fruit",
    "minecraft:supports_stem_fruit",
}

# Tags whose 1.21.5 meaning is not 26.3's list: the values 1.21.5's code amounts to, each
# checked against its classes.
OVERRIDES = {
    # LivingEntity.onClimbable: 1.21.5 has no exception for an entity gliding through vines.
    "minecraft:can_glide_through": [],
}


def main():
    new = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    res = Path(sys.argv[2])
    old = json.loads((res / "block-tags.json").read_text(encoding="utf-8"))
    facts = json.loads((res / "facts.json").read_text(encoding="utf-8"))
    blocks = set(facts["defaults"])
    missing = {name: text for name, text in new.items() if name not in old and name not in DROPPED}
    known_tags = set(old) | set(missing)
    out = {}
    for name in sorted(missing):
        doc = json.loads(missing[name])
        values = []
        for v in doc.get("values", []):
            ident = v if isinstance(v, str) else v["id"]
            if ident.startswith("#"):
                if ident[1:] in known_tags:
                    values.append(v)
            elif ident in blocks:
                values.append(v)
        doc["values"] = OVERRIDES.get(name, values)
        out[name] = json.dumps(doc, separators=(",", ":"))
    OUT.write_text(json.dumps(out, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {len(out)} tags to {OUT}")


if __name__ == "__main__":
    main()
