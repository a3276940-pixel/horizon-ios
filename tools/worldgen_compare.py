#!/usr/bin/env python3
"""Compare Horizon's generated chunks with a vanilla 1.21.5 world, block by block.

  worldgen_compare.py REGION_DIR DUMP [DUMP_REVERSED] CX0 CZ0 CX1 CZ1

DUMP is `chunkgen_bench --dump-blocks` output (decorated chunks); DUMP_REVERSED the same run with
HORIZON_REVERSE_PHASES=1. Vanilla decorates chunks in load order and features overlap chunk
borders, so blocks where Horizon's two orders disagree can differ in vanilla too; with both dumps
the report also lists the differences that do not depend on the order ("stable").

The vanilla chunks must be decorated but never ticked (fluids flow, grass spreads): a fresh
world with `/tick freeze`, then `/forceload add` far from spawn, then `save-all flush`
(docs/port-1.21.5-worldgen.md, "Comparing with vanilla").
"""
import collections
import gzip
import io
import os
import struct
import sys
import zlib


def read_tag(f, t):
    if t == 1: return struct.unpack('>b', f.read(1))[0]
    if t == 2: return struct.unpack('>h', f.read(2))[0]
    if t == 3: return struct.unpack('>i', f.read(4))[0]
    if t == 4: return struct.unpack('>q', f.read(8))[0]
    if t == 5: return struct.unpack('>f', f.read(4))[0]
    if t == 6: return struct.unpack('>d', f.read(8))[0]
    if t == 7:
        n = struct.unpack('>i', f.read(4))[0]
        return f.read(n)
    if t == 8:
        n = struct.unpack('>H', f.read(2))[0]
        return f.read(n).decode('utf-8', 'replace')
    if t == 9:
        et = f.read(1)[0]
        n = struct.unpack('>i', f.read(4))[0]
        return [read_tag(f, et) for _ in range(n)]
    if t == 10:
        d = {}
        while True:
            et = f.read(1)[0]
            if et == 0: return d
            n = struct.unpack('>H', f.read(2))[0]
            key = f.read(n).decode('utf-8', 'replace')
            d[key] = read_tag(f, et)
    if t == 11:
        n = struct.unpack('>i', f.read(4))[0]
        return list(struct.unpack(f'>{n}i', f.read(4 * n)))
    if t == 12:
        n = struct.unpack('>i', f.read(4))[0]
        return list(struct.unpack(f'>{n}q', f.read(8 * n)))
    raise ValueError(t)


def region_chunk(region_dir, cx, cz):
    path = os.path.join(region_dir, f"r.{cx >> 5}.{cz >> 5}.mca")
    if not os.path.exists(path): return None
    with open(path, 'rb') as h: data = h.read()
    i = ((cx & 31) + (cz & 31) * 32) * 4
    offset = int.from_bytes(data[i:i + 3], 'big')
    if offset == 0: return None
    start = offset * 4096
    n = int.from_bytes(data[start:start + 4], 'big')
    kind = data[start + 4]
    raw = data[start + 5:start + 4 + n]
    raw = zlib.decompress(raw) if kind == 2 else gzip.decompress(raw) if kind == 1 else raw
    f = io.BytesIO(raw)
    t = f.read(1)[0]
    f.read(struct.unpack('>H', f.read(2))[0])
    return read_tag(f, t)


def region_blocks(c):
    """{(y, z, x) local in the chunk: block name}."""
    out = {}
    for s in c.get('sections', []):
        bs = s.get('block_states')
        if not bs: continue
        base = s['Y'] * 16
        pal = [p.get('Name') for p in bs['palette']]
        if len(pal) == 1:
            for i in range(4096): out[(base + i // 256, i // 16 % 16, i % 16)] = pal[0]
            continue
        bits = max(4, (len(pal) - 1).bit_length())
        per, mask, data = 64 // bits, (1 << bits) - 1, bs['data']
        for i in range(4096):
            word = data[i // per] & 0xFFFFFFFFFFFFFFFF
            out[(base + i // 256, i // 16 % 16, i % 16)] = pal[(word >> ((i % per) * bits)) & mask]
    return out


def read_dump(path):
    chunks = {}
    with open(path, encoding='utf-8') as f:
        while True:
            head = f.readline()
            if not head: break
            _, cx, cz, min_y, _height = head.split()
            pal = f.readline().split(' ', 1)[1].rstrip('\n').split('|')
            min_y, out = int(min_y), {}
            for i, v in enumerate(f.readline().split()):
                out[(min_y + i // 256, i // 16 % 16, i % 16)] = pal[int(v)]
            chunks[(int(cx), int(cz))] = out
    return chunks


def main():
    args = sys.argv[1:]
    region, dump = args[0], read_dump(args[1])
    reversed_dump = read_dump(args[2]) if len(args) == 7 else None
    cx0, cz0, cx1, cz1 = map(int, args[-4:])
    pairs, stable, examples = collections.Counter(), collections.Counter(), {}
    same = total = chunks = 0
    for cx in range(cx0, cx1 + 1):
        for cz in range(cz0, cz1 + 1):
            c = region_chunk(region, cx, cz)
            if c is None or (cx, cz) not in dump: continue
            chunks += 1
            vanilla, ours = region_blocks(c), dump[(cx, cz)]
            other = reversed_dump.get((cx, cz)) if reversed_dump else None
            for k, v in vanilla.items():
                h = ours.get(k)
                total += 1
                if h == v:
                    same += 1
                    continue
                pairs[(v, h)] += 1
                if other is not None and other.get(k) == h:
                    stable[(v, h)] += 1
                    examples.setdefault((v, h), (cx * 16 + k[2], k[0], cz * 16 + k[1]))
    print(f'{chunks} chunks, {same}/{total} blocks equal ({100.0 * same / max(total, 1):.4f}%)')
    for (v, h), n in pairs.most_common(15):
        print(f'{n:9} {v} -> {h}')
    if reversed_dump:
        print(f'{sum(stable.values())} differences in both decoration orders:')
        for (v, h), n in stable.most_common(25):
            print(f'{n:9} {v} -> {h}   at {examples[(v, h)]}')


if __name__ == '__main__':
    main()
