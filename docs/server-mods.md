# Server mods (built-in, optional)

The dedicated server (`horizon-client --dedicated`) carries the server-side behaviour of the
Fabric mods the 1.21.5 server ran (Carpet 1.4.169, Carpet TIS Addition 1.71.1, Alternate Current
1.9.0, Lithium 0.16.3, WorldEdit 7.3.14, Axiom 5.1.1, Servux 0.6.1, Distant Horizons 3.0.0,
Fastback 0.24.1, ShulkerFix 1.7.4) as **built-in modules switched on by config**. They are not
native mixin bundles: they are compiled into the game, off by default, and with every module off
the server behaves exactly like vanilla 1.21.5.

## Layout

- **`crates/horizon-server-mods`**: the pure logic, no dependency on the game. One module per
  mod piece, each the ChatGPT-written crate that was checked against the real mod's code
  (`horizon-1.21.5-data/chatgpt-answers`, see the VERIFIED notes there), copied in with its
  tests: `carpet` (rule table, `/carpet`, `carpet.conf`, from Carpet's own code; task 11's
  generic rules were dropped), `shulker_fix` (20), `worldedit::{core, patterns, expressions,
  shapes, smooth, line, region_ops, fill}` (01, 08, 09, 21, 23-26), `schematic` (10), `litematica`
  (22), `servux::{protocol, structures, litematics, entity_data}` (13, 14, 29, 30),
  `carpet::{counters, player_actions, loggers}` (15, 27, 28), `tis_lifetime` (16),
  `distant_horizons::{protocol, lod}` (18, 19), `axiom::{handshake, set_buffer}` (31, 32),
  `backups` (03), `rcon`, `query`, `status` (04, 05, 12). Each module keeps its own tests.
  The wire algorithm is the exception: Alternate Current walks the level itself, so it lives in
  `horizon-world` (`level/redstone/alternate_current.rs`), a port of AC 1.9.0's `WireHandler`
  (MIT, credited there).
- **`crates/horizon-client/src/game/server_mods/`**: the glue. `ServerMods` (on `Game`) holds the
  enabled modules and their state; it is built in `dedicated::preflight`/`run_dedicated_inner`
  and reached from the places listed below. Modules call `Game` directly (they are in the same
  crate), not through the generated `Host` trait.
- **Rules into `horizon-world`**: `LevelAccess` gets methods with vanilla defaults
  (`wire_ignores_trapdoors()`, `wire_survives_anywhere()`, `alternate_current()`), implemented by
  `GameLevel` from `ServerMods`. `Sim` reads them at the exact spots the mixins patch.

## Switching modules on

`server.properties` key `horizon-server-mods`, a comma list; empty or missing = vanilla:

```
horizon-server-mods=carpet,carpet-tis,alternate-current,shulkerfix,worldedit,servux,distant-horizons,axiom,fastback
```

Each module then reads the same config file its mod reads, so the user's files carry over:

| Module | Config | Notes |
|---|---|---|
| `carpet` | `<world>/carpet.conf` | rules below; `/carpet` command |
| `carpet-tis` | `<world>/carpet.conf` | TIS rules live in the same file |
| `shulkerfix` | `<world>/carpet.conf` | ShulkerFix is a Carpet extension; its rules too |
| `alternate-current` | `<world>/alternate-current.conf` | `enabled=true`, `update-order=horizontal_first_outward`; `/alternatecurrent` |
| `worldedit` | `config/worldedit/worldedit.properties` | wand item, limits; schematics in `config/worldedit/schematics` |
| `servux` | `config/servux.json` | |
| `distant-horizons` | `config/DistantHorizons.toml` | server data in `Distant_Horizons_server_data/` |
| `axiom` | `config/axiom/` | |
| `fastback` | world-local repo, `/backup` | |

An unknown rule or value in a conf is skipped with a warning in the log, as Carpet does.

The user's `carpet.conf`: `stackableShulkerBoxes 64`, `fastRedstoneDust true`,
`dustTrapdoorReintroduced true`, `optimizedFastEntityMovement true`, `lagFreeSpawning true`,
`optimizedHardHitBoxEntityCollision true`, `commandPlayer 0`, `commandLog 0`,
`opPlayerNoCheat true`, `viewDistance 16`, `simulationDistance 16`.

### Rules that change behaviour

- `stackableShulkerBoxes` (`false`/`true`/`16`/any 2..64): empty shulker boxes stack, with
  ShulkerFix's rules over every place a stack size is read: item entity merge and pickup,
  hopper/minecart transfer, container insertion, comparators, minecart slowdown, the network
  encode/decode. Logic: `shulker_fix`; call sites: `entities.rs` merge, `machines.rs` hoppers,
  `lan_actions.rs` `ItemRules::max_stack`, `commands/items.rs` `stack_max_size`, comparator
  output, `game.rs` pickup.
- `dustTrapdoorReintroduced` (TIS): `RedStoneWireBlock.getConnectingSide` stops treating a
  trapdoor as a block wire can climb onto (`redstone.rs` `wire_connecting_side`, the
  `Class::TrapDoor` clause), and in `updateShape` the wire survives on any block below
  (`redstone_wire_update_shape`, the `Down` arm's `wire_can_survive_on`).
- `fastRedstoneDust` (Carpet, RedstoneWireTurbo by theosib): on the user's server Alternate
  Current is also loaded; AC cancels `updatePowerStrength` and handles `neighborChanged` itself,
  and both mods hook `onPlace`/`affectNeighborsAfterRemoval`. What the pair does together is
  settled on the Fabric oracle server (below), not guessed. Without AC, the rule is the turbo.
- `viewDistance`, `simulationDistance` (not 0): override `server.properties`.
- `commandPlayer`, `commandLog` (`true`/`false`/`ops`/`0`..`4`): who may use `/player`, `/log`.
- `opPlayerNoCheat`: from Carpet's code when `/player` lands.

### Rules accepted with no change

`optimizedFastEntityMovement`, `optimizedHardHitBoxEntityCollision`, `lagFreeSpawning` and
Lithium are speed-ups whose results are meant to match vanilla; Horizon keeps vanilla's code.
They are listed by `/carpet` and saved in `carpet.conf`.

## Hook points the glue uses

- Commands: `/carpet`, `/alternatecurrent`, `/player`, `/log`, `/counter`, `/lifetime` and
  WorldEdit's `//...` go in as server commands with real argument nodes, so vanilla clients
  complete them (`horizon_commands` in `horizon-command/src/vanilla.rs` + `execute_command`, or
  `NativeCommand` usages where those suffice; `//` names need the dispatcher to accept a leading
  `/`).
- Plugin channels: raw `custom_payload` arms next to `horizon:quiet` in
  `lan_actions.rs` `lan_guest_packet` (play) and `lan/conn.rs` (configuration), forwarding
  `(player, channel, bytes)` to `ServerMods`; replies go out raw through `hub.send_to` (no
  `horizon:mod_net` framing, no Horizon-brand gate). `minecraft:register` is answered/recorded.
- Ticks: `tick_server` start/end (counters, loggers, `/player` actions, DH and Servux pushes,
  backups' schedule).
- Blocks: WorldEdit writes through `native_edit_blocks`-style bulk edits plus block entities;
  undo history per player.
- RCON, Query and backups already exist in the `horizon-server` supervisor. For a bare
  `horizon-client --dedicated` the in-engine versions come from the verified crates, started
  only when `enable-rcon`/`enable-query` are set and the supervisor is not running it.

## Order of work

1. Carpet rules + `/carpet` + `carpet.conf`, ShulkerFix (`stackableShulkerBoxes`), TIS
   `dustTrapdoorReintroduced`, view/simulation distance.
2. Alternate Current (`alternate-current.conf`, `/alternatecurrent`), then `fastRedstoneDust`
   as the oracle shows it with AC loaded.
3. WorldEdit: selection/wand, `//set //replace //walls //faces //copy //paste //rotate //flip
   //stack //move //undo //redo`, patterns and masks, shapes, `//smooth`, `//line`, `//curve`,
   region ops, fill tools, `//schem` (Sponge).
4. Servux (structures, entity data/HUD, litematics transfer).
5. Distant Horizons server data.
6. Axiom (handshake, set_buffer).
7. Fastback-style backups.
8. RCON/Query/status where the engine lacks them.
9. Carpet `/player`, `/log` (HUD loggers), hopper counters, TIS lifetime tracker.
10. Litematica transfer.

## Testing

- Unit: each `horizon-server-mods` module keeps the tests that came from the real mod's code.
- Sim tests in `horizon-world/src/level/tests.rs` for the wire rules (trapdoor, AC).
- In game: a copy of the user's world (`horizon-1.21.5-data/run/srv1` copied to a fresh
  folder; never the original or `Desktop/server`), `horizon-client --dedicated`, a vanilla
  1.21.5 client or a Horizon client on virtual desktop 4.
- Fabric oracle: a copy of the user's Fabric server set-up with only its server-side mods
  (`horizon-1.21.5-data/oracle-fabric`, flat test world). The same commands run on it and on
  Horizon; the blocks and replies are compared. This settles mod interplay (Carpet turbo + AC)
  and anything the decompiled code leaves open.

## Status

- 2026-11-13: design written. Nothing integrated yet.
- 2026-11-13: Carpet rules + `/carpet` (replies as Carpet 1.4.169 + TIS 1.71.1 print them,
  checked against the Fabric oracle), `carpet.conf`, `alternate-current.conf` +
  `/alternatecurrent`, `viewDistance`/`simulationDistance`, `dustTrapdoorReintroduced` in
  `horizon-world`. Code: `horizon-server-mods/src/{carpet,alternate_current,messenger}.rs`
  (logic, texts, tests) and `horizon-client/src/game/server_mods/` (state, commands, text).
  `/carpet` and `/alternatecurrent` are in the players' command tree as `command_tree` usages
  (rule and value nodes marked `ask_server`, answered by `server_mods::complete`) and run in
  `perform_native_command` / `perform_native_console_command`, so feedback, capture and the
  operators' `[Name: ...]` broadcast are the game's. Not ported: TIS `SettingsMigration`
  (old rule names in the conf), TIS's rule-disabling notes in `/carpet <rule>` (no rule of the
  four is disabled here), Carpet's other rules, the AC profiler.
- 2026-11-13: ShulkerFix + `stackableShulkerBoxes` in the item code (`horizon-client/src/
  shulker_stack.rs` over `shulker_fix`: max stack, entity merge, hoppers and hopper minecarts,
  comparators, minecart slowdown, `/give`); `clientShulkerSync` not wired. Alternate Current
  1.9.0 (`horizon-world/src/level/redstone/alternate_current.rs`, all four update orders;
  final powers equal vanilla's on random circuits, piston-race update order matches the Fabric
  oracle). In the dedicated server on a copy of the user's world (modules
  `carpet,carpet-tis,shulkerfix,alternate-current`): `/carpet`, rule pages and
  `/alternatecurrent` print what the Fabric server prints, dust lines power and unpower,
  shulker items merge (3 + 5 = 8) and dust over a block turned into a closed trapdoor pops,
  all as on the Fabric oracle; the confs are left untouched. Known difference: Carpet's
  `fastRedstoneDust` (RedstoneWireTurbo) is not ported; on the user's server it also runs in
  `onPlace`/removal next to AC (the Fabric oracle shows the same final powers with and without
  it; ChatGPT task 38 holds its exact update order).
- 2026-11-14: WorldEdit dropped from the plan (user's call); its verified ChatGPT crates
  (01, 08-10, 21, 23-26, 35a) stay in horizon-1.21.5-data but are not integrated.
- 2026-11-14: the user needs Servux and Fastback; Axiom and Distant Horizons are dropped
  (their ChatGPT crates 18, 19, 31-34, 37 stay in horizon-1.21.5-data, not integrated).
  Remaining mods after the server core: Servux (13, 14, 29, 30), Fastback-style backups (03),
  Carpet `/player` and `/log` (27, 28), hopper counters (15), TIS lifetime (16), the Carpet
  wire turbo (38).
