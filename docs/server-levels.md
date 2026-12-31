# A server's levels: one per dimension

Vanilla's `MinecraftServer` holds a `ServerLevel` per dimension, and each player is in one of them.
Horizon's server does the same. That covers the dedicated server and single player's server thread
(`Game::serving`, the default since #1114). So a LAN world's host and each guest can be in different
dimensions at the same time.

## Contents

- [How the single-level `Game` maps onto vanilla's levels](#how-the-single-level-game-maps-onto-vanillas-levels)
- [One code path for both](#one-code-path-for-both)
- [Cost of an extra level](#cost-of-an-extra-level)
- [Saving](#saving)
- [What's checked](#whats-checked)
- [Not done yet](#not-done-yet)

## How the single-level `Game` maps onto vanilla's levels

The game's tick code reads one level: the one held in `Game`'s own fields (the world, its streaming
and save, block ticks, entities, block entities and their per-level queues). `game/levels.rs` keeps
the other dimensions' levels as `Parked` values and swaps one into place (`enter_level`). The swap is
`mem::swap` of each per-level field, so the tick code runs unchanged, one level at a time.

| Vanilla | Horizon |
| --- | --- |
| `MinecraftServer.levels` | the level in place plus `Levels::parked` |
| `MinecraftServer.tickChildren`, every level | `tick_server`: each level with a player in it, in Overworld, Nether, End order. The first pass reads the network and runs the shared parts (clock, weather, functions, autosave). |
| `ServerLevel.players` | `Hub::here`: the guests whose `dimension` is the level in place |
| `ServerPlayer.teleport` into another level | `server_travel.rs`: a Respawn packet, then the teleport once the destination has loaded (portals and `execute in … tp`). An End gateway teleports within the End. |
| `PlayerList.respawn` | `guest_respawn`: into the respawn point's level, the Overworld unless the player has an anchor or a `spawnpoint` elsewhere (`Guest::respawn_elsewhere`), resolved through its block once that level has loaded |
| `ServerLevel.noPlayersEmptyTime`, chunk unloading | `close_idle_levels`: a level other than the Overworld with nobody in it for 300 ticks is saved and closed |
| `CommandSourceStack.getLevel` | `with_source` puts the source's level in place for a command (`execute in`, `execute at` a player in another level) |
| the levels' shared `LevelData` | not swapped: game time, day time, weather, game rules, scoreboard, maps, entity ids (`next_entity`, unique across levels) |

The packets of a guest are read in its own level's pass (`Hub::tick_level`), so its actions and
commands run with its level in place.

## Each dimension's own thread

When a server tick runs more than one level (a player or a forced chunk keeps
the Nether or the End active), each active dimension's simulation runs on its
own thread instead of the server thread swapping every level in and ticking
them one at a time:

- The server thread keeps the shared state (clock, weather, game rules,
  scoreboard, maps, the network hub, `Game::levels`) and the first active
  level in place, usually the Overworld.
- Two worker threads (`game/level_threads.rs`, named `Server level worker 0`
  and `1`) are started with the server's tick loop, inside the shared
  resources' scope. Each builds its own server `Game` lazily on its first job
  (a single-level world, command harness or serial run pays neither memory
  nor startup time for them).
- A server tick with two or three active levels runs in phases:
  1. The server-wide start (`Game::tick_server_begin`: clock, weather,
     functions, autosave, mods' tick hook), once, with the first level in
     place.
  2. Each active level's guest packets are drained in dimension order
     (`tick_lan_packets`: `Hub::poll` once, then each level's inbox with that
     level in place), before any level simulates.
  3. The first level's `tick_world_pre` runs on the server thread; each other
     level's `Parked` state is moved to a worker, which swaps it into its own
     `Game` and runs `tick_world_pre` on its thread. Each level's guest state
     (its `Guest`s, `GuestPlay`s and mob bindings) moves into a simulation
     replica of the hub for that level (`LanHost::take_worker`,
     `Hub::worker_replica`); guest packets still go out through the moved
     guests' own senders, and server-wide broadcasts are queued
     (`Hub::worker_global`) and sent when the workers are back.
  4. The server thread waits for the workers, merges their hub replicas,
     guest order, mob bindings, queued hub events and portal arrivals back,
     restores the level states, and syncs the shared entity id counter.
  5. In dimension order (Overworld, Nether, End), each level is put back in
     place and its serial half runs: `tick_lan` (guest turns, guest
     interactions, tracking, chunk sending, travel, sync, `end_tick` on the
     last level) and `tick_world_post` (block entities, sculk, visuals, game
     tests, boss bars). Cross-level work (`execute in`, teleports, joins and
     leaves, saves) stays on the server thread.

State that is per level in vanilla but used to sit shared in `Game` moved into
`Parked` so a worker can own it: the whole `OrderedTicks`, `Creatures`,
`Fight`, `EndState`, the random sequences, the per-level hurt/kill/love/death
maps, the spawn-count debug line, and the portal movement caches (positions
before a move, carried vehicle motion/position, carrying vehicles, palette
masks). The sculk watched-block table is copied to the worker's world; the
entity id counter is one shared atomic (`entity_counter::EntityCounter`) so
ids stay unique and dense across the levels.

`HORIZON_SERIAL_TICK=levels` (or `all`/`1`/`*`; a comma-separated phase list
as in [server-next.md](server-next.md) §4.3) forces the old serial tick;
native mods and `/pregen` also stay serial (the mods' hooks use the server
state; pregen pumps the in-place level).

What stays serial and its limits:

- The per-level order packets → simulation → hub pass → post is preserved,
  and a single active level is exactly the old serial path. A guest action or
  command run in the serial hub pass (a gamerule, `/setworldspawn`, a
  teleport) takes effect for another dimension's simulation on the next tick,
  where vanilla's level order could see it in the same tick; entities and
  portal arrivals created by a worker are merged back in level order.
- While a level simulates on a worker, the server thread's own level sees
  only its own guests in the real hub; cross-dimension guest lookups from a
  worker (for example, a projectile whose owner changed dimension mid-flight)
  do not see a guest moved to another level's replica for that phase.
- A worker's game reads the shared server data as a snapshot for the tick
  (rules, `Level` metadata, clock, border, health resources, pack tables) and
  its changes to shared server state (the scoreboard's entity-removal pass,
  maps, the world border's own tick, custom spawn counts, worker spans) do
  not flow back; player and guest stats, advancements and score records live
  in the moved guest state and do. Far-terrain updates (`hub.far`) from a
  worker's block changes are not forwarded either.
- Entity ids stay unique and dense (the shared atomic counter), and ids
  allocated inside one level are in that level's spawn order; which dimension
  wins a tie when two levels spawn in the same tick is up to the OS. The
  same holds for `JoinSeq` numbers across levels.
- Worker spans stay on the worker threads (drained each tick), so `HORIZON_SPIKES`
  and a dedicated report's thread CPU time cover the server thread only; the
  tick's wall time covers both.
- Guest ticks, network I/O and saving remain on the server thread.
- Native mods and `/pregen` keep the serial path; the hub replicas are not
  built for them.

`lan_e2e.py --check levels --check portals` run with the parallel path (two
and three active dimensions, guests in the Nether and the End) and the
single-level checks take the unchanged serial path.

## One code path for both

The dedicated server and the server thread are the same code. Each `Game` has an explicit
`ExecutionRole`: `Client`, `IntegratedServer` or `DedicatedServer`, selected before construction in
`Options.execution_role`. Startup, world loading and opening other dimensions use that role. Only
clients mesh chunks and show loading progress; a client never runs a simulation of its own.
Connecting or disconnecting changes `remote`, independently of the execution role.

The server thread has a hub without a host player. The window joins it through memory as one
more player. It still sets `options.dedicated` for gameplay checks outside the role migration's
startup/world-loading scope. Everything above serves both servers, and `server_dimension_players`
(vanilla clients on Horizon's dedicated server) and `lan_e2e` (Horizon clients on the
server thread) check it from the two sides.

## Cost of an extra level

Measured on the Mac mini (M4 Pro) at render distance 12, on 2026-10-22. The host and a guest each
played a fresh world on the server thread. RSS is the host's whole process, window included. Tick time
is `/tick query`'s average over 100 ticks.

| Where the players are | Average tick | P95 | Host RSS |
| --- | --- | --- | --- |
| both in the Overworld | 1.0 ms | 1.3 ms | 1194 MB |
| guest in the Nether (two levels tick) | 2.2 ms | 2.9 ms | 1238 MB |
| guest in the End (the Nether still parked) | 0.9 ms | 1.1 ms | 1324 MB |
| both back, the Nether and End closed after 300 idle ticks | 0.8 ms | 0.9 ms | 1335 MB |

- A level costs only while a player is in it: its chunks around that player, their entities, and the
  tick. With nobody outside the Overworld, `tick_server` runs one pass, as before.
- A closed level's memory goes back to the allocator, not always to the system.
- Entering a level the first time opens its region files and streaming (`open_level`). That cost
  comes once, before the player's chunks load.

## Saving

`save_game` saves the level in place, then every parked level (`save_parked_levels`). Each level has
its own region folder, as in vanilla (`DIM-1`, `DIM1`). A level closed for being idle is saved first.
Each player's saved data holds its dimension (`Dimension`). A guest who leaves in
the Nether, or whose host saves and quits, joins again in the Nether where it was.

## What's checked

`python3 tools/lan_e2e.py --check portals --check levels`:

- `portals`: the guest goes to the Nether through a portal while the host stays. The host then goes
  to the End while the guest is in the Nether, so three levels run at once, and both come back.
- `levels`, with the host and the guest each in a level of its own:
  - `execute in the_nether run tp` moves the guest alone. From the Nether, `execute in overworld` and
    `execute at` the host change and test blocks in the host's level.
  - Mobs and armour stands fall in two levels at once, and every entity id is unique across the
    levels.
  - The guest leaves in the Nether and joins again there.
  - The guest dies in the Nether and respawns in the Overworld. With a `spawnpoint` and then a
    respawn anchor set in the Nether, it respawns there, and the anchor loses a charge.
  - The host takes a Nether portal alone.
  - The guest takes an End portal, an End gateway and then the exit portal alone.
  - The host saves, quits and opens the world again with the guest in the Nether, and the guest
    joins again there.

## Not done yet

- **End credits for server players.** The first exit from the End should show a player the credits
  (`EndPortalBlock.entityInside`, `seenCredits`). The client's WinScreen is #338.
- **Entities through portals between levels.** Mobs, items and minecarts that enter a portal on a
  server, and portal tickets (`TeleportTransition.PLACE_PORTAL_TICKET`), are not handled.
- **Unlimited selectors.** `@e` without a distance or volume reads only the source's level. Vanilla's
  reads every level.
