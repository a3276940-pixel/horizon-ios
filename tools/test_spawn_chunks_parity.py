#!/usr/bin/env python3
"""Spawn chunks (the `START` ticket) and the empty-level gate of a dedicated server nobody is on, against vanilla's.

A vanilla 1.21.5 dedicated server and Horizon's each open a copy of one flat world vanilla made (world spawn 0 -60 0).
With no player online, a column of tests is set in each chunk 0..5 east of the spawn chunk:
- a sand block at y -50 over air (a scheduled block tick makes it fall: does the block tick run, and does the
  falling block entity tick and land: entity ticking),
- a cactus on sand with `randomTickSpeed` 3000 (a random tick grows it: does the chunk random tick),
- `execute if loaded`.
Phase 1 runs after the level was empty for more than 300 ticks (`ServerLevel.emptyTime`: its entities stop, its
scheduled and random ticks go on). Phase 2 runs after a chunk far away is force-loaded, which keeps the level's entities
running. `spawnChunkRadius` 2 (the default) must give entity ticking at 0..1, block ticking at 0..2 and loaded at
0..3; `/gamerule spawnChunkRadius 4` is then checked the same. Both servers must answer the same.
"""
import os
import re
import subprocess
import sys

try:
    from . import lab, test_rust_parity as base
    from .test_dedicated_server_parity import Server, wait_ticks
    from .test_locator_bar_parity import generate_world, server_dir
except ImportError:
    import lab
    import test_rust_parity as base
    from test_dedicated_server_parity import Server, wait_ticks
    from test_locator_bar_parity import generate_world, server_dir

NAME = 'spawn-chunks-parity'
FAR = 20  # the far forced chunk, east
DISTANCES = range(0, 7)


def answer(server, command, n):
    start = len(server.lines)
    server.console(command)
    server.console(f'say done {n}')
    server.wait_for(rf'\[Server\] done {n}$', timeout=120)
    replies = [l.split(']: ', 1)[-1] for l in server.lines[start:] if 'done ' not in l]
    return ' / '.join(r for r in replies if r) or '(no reply)'


def passed(reply):
    return 'passed' in reply


def row(server, tag, d, shift, counter):
    """One column's results: loaded, block still sand (no block tick), landed (entity ticked), cactus unchanged."""
    sx, sz = d * 16 + 3 + shift, 3
    cx, cz = d * 16 + 12 + shift, 12
    out = {}
    queries = {
        'loaded': f'execute if loaded {sx} -60 {sz}',
        'sand_stays': f'execute if block {sx} -50 {sz} minecraft:sand',
        'landed': f'execute if block {sx} -60 {sz} minecraft:sand',
        'cactus_age0': f'execute if block {cx} -59 {cz} minecraft:cactus[age=0]',
    }
    for key, command in queries.items():
        counter[0] += 1
        out[key] = passed(answer(server, command, f'{tag}{d}{key}{counter[0]}'))
    return out


def phase(server, tag, shift, counter):
    for d in DISTANCES:
        sx, sz = d * 16 + 3 + shift, 3
        cx, cz = d * 16 + 12 + shift, 12
        for command in (f'setblock {sx} -60 {sz} minecraft:air',
                        f'setblock {sx} -50 {sz} minecraft:sand',
                        f'setblock {cx} -60 {cz} minecraft:sand',
                        f'setblock {cx} -59 {cz} minecraft:cactus[age=0]'):
            counter[0] += 1
            answer(server, command, f'{tag}set{counter[0]}')
    wait_ticks(server, 80)
    return {d: row(server, tag, d, shift, counter) for d in DISTANCES}


def run_side(label, command, build, world):
    directory = build / label
    server_dir(directory, world)
    server = Server(command, directory, label)
    counter = [0]
    try:
        server.wait_for(r'Done \(')
        server.console('gamerule randomTickSpeed 3000')
        server.console('gamerule doMobSpawning false')
        # Let the level stay empty past 300 ticks (`emptyTime`).
        wait_ticks(server, 400)
        results = {'idle': phase(server, 'a', 0, counter)}
        answer(server, f'forceload add {FAR * 16 + 8} 8', 'force')
        wait_ticks(server, 60)
        results['forced-elsewhere'] = phase(server, 'b', 1, counter)
        answer(server, 'forceload remove all', 'unforce')
        answer(server, 'gamerule spawnChunkRadius 4', 'rule')
        wait_ticks(server, 400)
        results['radius4-idle'] = phase(server, 'c', 2, counter)
        # Random ticks right after the ticket changes are sporadic in vanilla itself (two runs, two different
        # columns grew): not compared.
        for r in results['radius4-idle'].values():
            r.pop('cactus_age0')
        return results
    finally:
        server.stop()


def render(results):
    lines = []
    for name, rows in results.items():
        lines.append(f'{name}:')
        for d, r in rows.items():
            lines.append(f'  chunk +{d}: ' + ' '.join(f'{k}={int(v)}' for k, v in r.items()))
    return '\n'.join(lines)


def main():
    _, jars, libraries = base.verify_artifacts()
    build = lab.LOCAL / NAME
    build.mkdir(parents=True, exist_ok=True)
    dependencies = os.pathsep.join(map(str, [jars['server'], *libraries]))
    binary = os.environ.get('HORIZON_BIN')
    if not binary:
        subprocess.run(['cargo', 'build', '--release', '-p', 'horizon-client', '--bin', 'horizon-client'],
                       cwd=lab.ROOT, check=True, capture_output=True)
        binary = lab.cargo_target() / 'release' / ('horizon-client.exe' if os.name == 'nt' else 'horizon-client')
    vanilla_server = ['java', '-Xmx2g', '-Duser.timezone=UTC', '-cp', dependencies, 'net.minecraft.server.Main', 'nogui']
    horizon_server = [binary, '--resources', lab.RESOURCES, '--dedicated', '--nogui']
    world = generate_world(vanilla_server, build)
    vanilla = run_side('vanilla', vanilla_server, build, world)
    horizon = run_side('horizon', horizon_server, build, world)
    print('vanilla:\n' + render(vanilla))
    if vanilla != horizon:
        raise AssertionError('spawn chunks differ:\nhorizon:\n' + render(horizon))
    print('spawn chunks, the empty-level gate and a forced chunk elsewhere answer as vanilla')


if __name__ == '__main__':
    try:
        main()
    except AssertionError as error:
        sys.exit(f'{NAME}: {error}')
