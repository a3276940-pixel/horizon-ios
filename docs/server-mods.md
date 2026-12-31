# Server mods (built-in, optional)

The dedicated server (`horizon-client --dedicated`) carries the server-side behaviour of the
Fabric mods the 1.21.5 server ran, as **built-in modules switched on by config**. What is built
as of 2026-12-26:

- Carpet 1.4.169's supported rules (including `hopperCounters`, `allowSpawningOfflinePlayers`,
  `allowListingFakePlayers` with real tab-list hiding, `defaultLoggers` and `fastRedstoneDust`)
  and `/carpet`, with `carpet.conf`;
- Carpet TIS Addition 1.71.1's supported rules (`dustTrapdoorReintroduced`, `opPlayerNoCheat`,
  `commandLifeTime`, `lifeTimeTrackerConsidersMobcap` with its mobcap exclusion/removal
  semantics, `HUDLoggerUpdateInterval`, `tiscmNetworkProtocol`, `syncServerMsptMetricsData`,
  `commandSpeedTest`, `speedTestCommandMaxTestSize`), its `SettingsMigration` old-name
  mapping, the disabled-rule note infrastructure in rule menus, the `tiscm:network/v1` TISCM
  protocol (handshake, MSPT sample sync and `/speedtest`), and F3+ALT chart data requiring a
  TIS client;
- ShulkerFix 1.7.4's seven rules;
- Alternate Current 1.9.0 (`alternate-current.conf`, `/alternatecurrent`);
- Servux 0.6.1's server-side subset: six channels (`servux:structures`, `servux:hud_metadata`,
  `servux:entity_data`, `servux:tweaks`, `servux:litematics`, `servux:debug_service`),
  `/servux` commands (`status`, `reload`, `save`, `list`, `info`, `set`, `search`, `sendmeta`),
  the recipe-manager reply (all 12 vanilla 1.21.5 `CustomRecipe.Serializer` special types,
  `crafting_transmute`, and stonecutting/smithing station recipes in global registration-key
  order; `show_notification` emitted only when false; the loader also parses
  `armordye`/`mapcloning`/`tippedarrow` specials), litematic paste with layer filtering,
  sub-region placement, full block-state transforms and vanilla_nbt/sponge conversion, and
  `Litematic-Transmit*` file-transfer tasks, entity/tweaks paste, block-entity creation when
  no block entity exists on paste, exact fractional litematic entity positions, periodic
  tweak sync, the debug service with its own `debug_data.permission_level`, split status
  fallback and vanilla `minecraft:debug/*` relay (structures, raids, game events, neighbor
  updates, paths), and `config/servux.json` parsed and written in full (including
  `servux_main`, `debug_data` and the phase-4 keys); HUD metadata announces `version` 1 for
  MiniHUD 0.35.2, and the tweaks metadata `name` is `"tweaks_data"` with Servux 0.6.3/LTS
  shulker-stacking behaviour layered on the 0.6.1 base;
- Fastback-style in-engine backups (`fastback.conf`, `/backup`), with live `/backup restore`
  (staging/validation, `pre-restore` safety snapshot, live-world swap, in-process world
  reload with fresh clock/tickets/caches, shared backup lock with `horizon-server` and
  rename-then-copy fallback);
- Carpet's `/player` (staged block mining with per-tick destroy-progress events, entity
  attacks, full guest-context `use` with off-hand/entity/item use and persistent using pose,
  suffocation and motion events/sounds, shadow, mount/dismount, spawn in another dimension,
  full death-pipeline `kill`, `remove`, `MotionWorld` movement, `allowListingFakePlayers`
  hiding), `/log` (HUD loggers including live packet counters and compact Carpet/MiniHUD
  mobcaps, and the five chat loggers with event hooks including `LlamaSpit` trajectories and
  end-crystal/dragon explosion impacts), `/counter` and hopper counters, and `/lifetime` (TIS
  lifetime tracker with applied filters, mobcap semantics and broad spawn/removal hooks);
- Carpet's `fastRedstoneDust` redstone-wire turbo, with its interplay with Alternate Current.

They are not native mixin bundles: they are compiled into the game, off by default, and with
every module off the server behaves exactly like vanilla 1.21.5. Excluded: WorldEdit and Axiom
(the user's call), and Distant Horizons (dropped). `schematic` and `litematica` are not separate
crates; the litematic wire logic and parser live under `servux` (`litematics`, `litematic`,
`paste`, `transmit`).

## Layout

- **`crates/horizon-server-mods`**: the pure logic, no dependency on the game, std only. One
  module per piece, each ported from the mod's code and kept with its tests: `carpet` (rule
  table, `/carpet`, `carpet.conf`, `active_rules`), `shulker_fix` (ShulkerFix rules and
  settings), `alternate_current` (config, `/alternatecurrent`), `messenger` (message parts),
  `active` (`ActiveRules`, the rule values the game reads, including Servux's
  `servux_stackable_shulkers`/`_count`/`_fix` fields), `counters` (hopper counters and
  `/counter`), `loggers` (`/log` loggers, HUD lines), `player_actions` (`/player` syntax and
  `ActionPack` scheduling, including mining state), `backups` (Fastback `fastback.conf`,
  snapshot names, selection, pruning, schedule, `/backup` parsing), `tis_lifetime`
  (`/lifetime` tracker core), `tiscm` (the `tiscm:network/v1` packet ids, payload codec,
  handshake, speed-test payload/ping/session helpers, MSPT-sample NBT and per-player
  supported-packet sets), `servux` (`protocol`,
  `nbt`, `structures`, `entity_data`, `litematics`, `debug`, `litematic`, `paste`, `convert`
  for `vanilla_nbt`/Sponge schematics, and `transmit` Litematic file-transfer tasks), and
  `rcon` and `query` (the in-engine
  RCON and GS4 query protocols). The wire algorithms are the exception:
  Alternate Current walks the level itself (`horizon-world/src/level/redstone/alternate_current.rs`,
  a port of AC 1.9.0's `WireHandler`, MIT, credited there), and Carpet's `fastRedstoneDust`
  wire turbo lives in `horizon-world/src/level/redstone/wire_turbo.rs` (a port of Carpet
  1.4.169's `RedstoneWireTurbo`, MIT, credited there).
- **`crates/horizon-client/src/game/server_mods/`**: the glue. `mod.rs` holds the process-global
  `static STATE: Mutex<Option<State>>`, `Enabled` (the six modules), `PROPERTY =
  "horizon-server-mods"`, `parse_modules`, `build`/`start`/`stop`/`distances`/`tick` and
  `publish` (which writes the rules, including Servux's stackable-shulker settings, to
  `horizon_server_mods::active::set` and the enabled Servux channels to
  `lan::plugin_channels::set_server_channels`); `commands.rs` serves the
  commands' entries in the command tree, completions and dispatch; `text.rs` turns a
  `messenger::Message` into the game's `Text`; `network.rs` runs the in-engine RCON and GS4
  query listeners for a bare dedicated server; `backups.rs` holds the restore staging,
  `pre-restore` safety snapshot, `RestoreRequest`, `apply_restore` and the restore-pending
  automatic-snapshot guard; `counters.rs`,
  `loggers.rs` (packet counters, chat logger events and pathfinding particles), `lifetime.rs`
  (filters, mobcap semantics and hooks), `player.rs` (shadow, mount, spawn in another
  dimension, staged mining with destroy-progress events, attacks, guest-context `use` and
  using-pose release, kill, remove, `MotionWorld` movement, suffocation and
  motion-event forwarding, and `allowListingFakePlayers` sync), `servux.rs` (`/servux`, config
  parsing/saving, recipe manager including station recipes, direct and file-transfer paste,
  format conversion, layer/sub-region placement, block-entity creation, debug service and
  vanilla `minecraft:debug/*` relay, and periodic tweak sync) and `tiscm.rs` (TISCM channel
  handshake, supported-packet sets, `/speedtest` sessions, measured MSPT samples and the
  server-loop timing recorders) are the game-side state and hooks for their modules. There is
  no `ServerMods` struct
  on `Game`: `Game` only has `mod server_mods;` and the `LevelAccess` methods reading `active`.
- **`crates/horizon-client/src/lan/`**: besides `plugin_channels.rs` (process-global server and
  per-player plugin-channel registries, Fabric's `c:version` / `c:register` codecs and
  vanilla's `minecraft:register` / `unregister` payloads; it lives in the client library and
  depends only on `horizon-protocol`), `mod.rs` holds the `packets` logger's process-wide
  counters (`count_packet_in`, `count_packet_out`, `take_packet_counts`,
  `reset_packet_counts`; `PACKETS_OUT` lists the counted send paths), the pathfinding event
  queue (`push_pathfinding_event` gated by `set_pathfinding_hook`, capped at 256, drained by
  `take_pathfinding_events`), and the per-dimension vanilla `minecraft:debug/*` relay queue
  (`push_debug_relay_event` gated by an atomic `set_debug_relay_active`, capped at 4,096
  per dimension, drained by `take_debug_relay_events`); `conn.rs` counts C2S play packets in
  `PlayConn::packet` and
  counts S2C sends in `PlayerSender`, play/config keep-alives, `Verdict::Kick` bodies and
  direct login/configuration disconnects, and its `frame_body` bypasses compression for TISCM
  speed-test payloads; `hub.rs` has `set_listed` (sends only
  `UPDATE_LISTED`), `remove` (drops the guest at once and queues a full `HostEvent::Left`) and
  play-state custom-payload/channel routing; `guest.rs` carries `Guest.listed`.
- **Game hooks and data**: `crates/horizon-client/src/crafting.rs` parses 1.21.5's
  `CustomRecipe.Serializer` specials into `Special::ArmorDye`/`MapCloning`/`TippedArrow`
  (loaded and listed by Servux; crafting matches/assemble stay unimplemented) and keeps
  `Recipes::meta` categories for recipe-manager encoding and parses shaped
  `show_notification`. Phase-4 hooks include `game/commands/items.rs` (`/item modify set_count`
  effective max), `shulker_stack.rs` (Servux empty-shulker max, full-slot and merge checks),
  `game/allays.rs` (allay gathering gate), `game/raids.rs`, `game/sculk.rs` and `game.rs`
  (`LevelAccess::observe_neighbor_changed`) (debug relay sources), `mobs/nav.rs` (debug path
  source), `game/dragon.rs::explosion_hits_special` (end-crystal and dragon explosion
  logging), `game/lan_actions.rs` (NBT-query override, guest `use` sounds/boarding),
  `game/dedicated.rs` (restore-reload state reset and server-loop timing) and `lan/mod.rs`
  (debug relay queue). Phase-5 hooks add `mobs/path.rs` (`PathDebug`/`PathNode`
  open/closed/target sets and real A* node fields). Phase-3 hooks live in
  `game/persist.rs`, `game/commands/world_cmds.rs`, `game/lan.rs`, `game/trident.rs`,
  `game/creatures.rs`, `game/dragon.rs`, `game/explosion.rs`, `game/frames.rs`,
  `game/nether_portal.rs`, `game/commands.rs`, `game/vehicle_teleport.rs`,
  `game/lightning.rs`, `game/foxes.rs`, `game/allays.rs`, `game/pandas.rs`, `game/piglins.rs`,
  `game/sulfur_cubes.rs`, `game/mob_looting.rs`, `game/raids.rs`, `game/end.rs`,
  `game/natural_spawning.rs`, `game/dedicated.rs`, `game/server_mods/*.rs`,
  `lan/{conn,mod,hub,plugin_channels}.rs` and `game/lan_actions.rs`.
- **`crates/horizon-server/src/{engine,api,supervisor,backup}.rs`**: the shared
  `<server>/.horizon/backup.lock` between the supervisor's periodic/API backups and the game's
  live restore (`engine.rs` passes `HORIZON_SERVER_ROOT`), the supervisor's `Stopping
  server`/`Done` phase transitions through the log pump (`supervisor.rs`), and the
  rename-then-copy+remove fallback with rollback in `backup.rs` (`restore`,
  `restore_dimension`; `add_dir` skips nested `backups` directories and `*.zip.part`).
- **Rules into `horizon-world`**: `LevelAccess` gets methods with vanilla defaults
  (`wire_ignores_trapdoors()`, `wire_survives_anywhere()`, `alternate_current()`,
  `fast_redstone_dust()`), implemented in `game.rs` from `horizon_server_mods::active::get()`.
  `Sim` reads them at the exact spots the mixins patch; `Ticks` carries `wire_turbo` state.

The modules the earlier design listed that are still not in the tree: `worldedit::*`,
`axiom::*`, `distant_horizons::*` and `status`. `schematic`/`litematica` are not separate
crates; litematic transfer is part of `servux`.

## Switching modules on

`server.properties` key `horizon-server-mods`, a comma list; empty or missing = vanilla:

```
horizon-server-mods=carpet,carpet-tis,alternate-current,shulkerfix,servux,fastback
```

A bare `horizon-client --dedicated` reads it straight from `server.properties`. Under
`horizon-server`, set it under `[properties]` in `server.toml`
(`horizon-server-mods =
"carpet,carpet-tis,shulkerfix,alternate-current,servux,fastback"`): `server.toml` passes any
`server.properties` key through, `import` puts non-default keys under `[properties]`, and
`write_properties` keeps keys it does not set.

`carpet`, `carpet-tis`, `shulkerfix`, `alternate-current`, `servux` and `fastback` are the
modules; all six are available (`Enabled` has no `PLANNED` list left). Any other name (including
the excluded `worldedit` and `axiom`, and the dropped `distant-horizons`) logs
`Unknown server mod '<name>' in horizon-server-mods; ignored`.

Each module reads the same config file its mod reads, so the user's files carry over:

| Module | Config | Notes |
|---|---|---|
| `carpet` | `<world>/carpet.conf` | rules below; `/carpet`, `/player`, `/log`, `/counter` |
| `carpet-tis` | `<world>/carpet.conf` | TIS rules live in the same file; `/lifetime`, `/speedtest`, TISCM protocol; TIS `SettingsMigration` old-name mapping applies when this module is on |
| `shulkerfix` | `<world>/carpet.conf` | ShulkerFix is a Carpet extension; its rules too |
| `alternate-current` | `<world>/alternate-current.conf` | `enabled=true`, `update-order=horizontal_first_outward`; `/alternatecurrent` |
| `servux` | `config/servux.json` | relative to the server's working directory; all five providers on by default in a missing config (`debug_data` off) |
| `fastback` | `<world>/fastback.conf` | `enabled=true`, `interval=6h`, `keep=12`; snapshots in `<world>/backups/` |

An unknown rule or value in a conf is skipped with a warning in the log, as Carpet does. Rules
of a module that is off are unknown rules, as with that mod not installed. TIS
`SettingsMigration` maps old names in `carpet.conf` when `carpet-tis` is on (the typo
`natualSpawningUse13Heightmap` is renamed to `naturalSpawningUse13Heightmap`; the renamed rule
is still not one of the rules implemented here, so the conf warns as for any unknown rule).
Rule menus support TIS's disabled-rule notes (`DisabledNote`); no implemented rule is currently
disabled.

The user's `carpet.conf`: `stackableShulkerBoxes 64`, `fastRedstoneDust true`,
`dustTrapdoorReintroduced true`, `optimizedFastEntityMovement true`, `lagFreeSpawning true`,
`optimizedHardHitBoxEntityCollision true`, `commandPlayer 0`, `commandLog 0`,
`opPlayerNoCheat true`, `viewDistance 16`, `simulationDistance 16`.

### Rules that change behaviour

- `stackableShulkerBoxes` (`false`/`true`/`16`/any 2..64): empty shulker boxes stack, with
  ShulkerFix's rules over every place a stack size is read: item entity merge and pickup,
  hopper/minecart transfer, container insertion, comparators, minecart slowdown, the network
  encode/decode (`clientShulkerSync`, below). Logic:
  `shulker_fix`; call sites: `shulker_stack.rs` over `entities.rs` merge, `machines.rs` hoppers,
  `lan_actions.rs` `ItemRules::max_stack`, `commands/items.rs` `stack_max_size`, comparator
  output, `game.rs` pickup. ShulkerFix's companion rules (`hopperShulkerStacking`,
  `legacyShulkerItemMerging`, `hopperCollectSingleShulkers`, `minecartCollectSingleShulkers`,
  `overstackedMinecartSlowdown`, `overstackedShulkerSignalStrength`) are registered and carried
  in `ActiveRules.shulker`.
- `clientShulkerSync` (ShulkerFix): with `stackableShulkerBoxes` on, an empty shulker box stack
  over the item's limit of 1 crosses the network with `minecraft:max_stack_size` set to the
  rule's size and ShulkerFix's fake marker in `minecraft:custom_data`
  (`shulker_stack.rs::encode_client_shulker_sync`, called at the end of
  `lan/guest.rs::network_stack`), so a vanilla client displays and splits the stack; a peer
  with the rule on strips the fake max stack size and marker and clamps the count again
  (`shulker_stack.rs::decode_client_shulker_sync`, called from `item_sync::from_network`).
  With the rule off nothing changes.
- `dustTrapdoorReintroduced` (TIS): `RedStoneWireBlock.getConnectingSide` stops treating a
  trapdoor as a block wire can climb onto (`redstone.rs` `wire_connecting_side`, the
  `Class::TrapDoor` clause), and in `updateShape` the wire survives on any block below
  (`redstone_wire_update_shape`, the `Down` arm's `wire_can_survive_on`).
- `fastRedstoneDust` (Carpet, RedstoneWireTurbo by theosib): ported in
  `horizon-world/src/level/redstone/wire_turbo.rs`. A breadth-first walk over the connected
  wires recomputes power from the wire that received an update, radiating outwards in layers;
  non-wire neighbours get their updates directly from the walk. As in Carpet 1.4.169's
  `RedstoneWireBlock_fastMixin`, the `source` position passed to `updateSurroundingRedstone`
  is always `None` (the original class's `source` bookkeeping is omitted), and the in-progress
  walk (node arena/cache and queues) lives in `Ticks.wire_turbo`, so re-entrant updates during
  the walk are folded into the walk in progress. In `redstone.rs::wire_update_power` the turbo
  runs first (`if fast_redstone_dust`), ahead of Alternate Current's early return and the
  experimental/default evaluators. Alternate Current's `onWireUpdated` early return is kept,
  and AC's placement/removal hooks run before the turbo. Carpet warns that locational vanilla
  contraptions are not guaranteed with this rule; the Fabric oracle showed the same final
  powers with and without it on the user's world.
- `hopperCounters` (Carpet): a hopper whose output points into a wool block drains and counts
  the items it would eject into the wool's dye colour channel and destroys them (Carpet's
  counters are global and shared, 16 channels); enables `/counter` and the `counter` HUD
  logger.
- `opPlayerNoCheat` (TIS): guest-sourced commands are rejected for the affected commands:
  `/gamemode`, `/give`, `/tp`, `/teleport`, `/setblock`, `/summon`.
- `commandPlayer`, `commandLog`, `commandLifeTime` (`true`/`false`/`ops`/`0`..`4`): these now
  gate their commands' command-tree entries, completions and execution. `ops` is permission
  level 2 and a digit is that level; the defaults are `commandPlayer ops`, `commandLog true`,
  `commandLifeTime true`. The user's conf sets `commandPlayer 0` and `commandLog 0`, so
  everyone may use them there.
- `allowSpawningOfflinePlayers` (Carpet, default `true`): for `/player <name> spawn`, a name
  not found in the user cache is spawned as the offline profile of that name when this is
  true; when false it fails with Carpet's "doesn't exist and cannot spawn in online mode"
  message.
- `allowListingFakePlayers` (Carpet, default `false`): when false, fake players are hidden
  from the tab list: a fake is spawned with `Guest.listed = false`, and the fake-player
  module syncs each placed fake's listed state to the rule every tick through
  `hub.set_listed` (`UPDATE_LISTED`). Hidden fakes stay in the world, in entity tracking
  and in commands, and `/list` still lists them (the hub's list reply covers all placed
  guests); `player_info` carries each guest's `listed` flag.
- `defaultLoggers` (Carpet, default `none`): comma-separated `name` or `name option` entries
  that subscribe a player on their first connection to the world; unknown loggers and invalid
  options are ignored.
- `HUDLoggerUpdateInterval` (TIS, default `20`, values below 1 clamped to 1): number of game
  ticks between HUD logger updates; updates are sent in the Tab list footer.
- `lifeTimeTrackerConsidersMobcap` (TIS, default `true`): whether the lifetime tracker
  applies TIS's mob-cap rules. While true, mobs that do not count towards the mob cap
  (persistent or `cannot_despawn`) are not tracked, and the mob-cap removal reasons
  (`Persistent`, `PickupBlock`, `VehicleMounting`) are recorded (the tracked entry stays
  until its final removal, which is not recorded again). While false, those entities are
  tracked, those three removal reasons are ignored (keeping the entry), and the
  mobcap-only spawn reasons `PlaceBlock` and `VehicleDismounting` are not tracked.
- `tiscmNetworkProtocol` (TIS, default `false`, category `TISCM_protocol`): enables the
  `tiscm:network/v1` TISCM handshake and packet handling (see below).
- `syncServerMsptMetricsData` (TIS, default `false`, category `TISCM_protocol`): sends
  `mspt_metrics_sample` payloads (`tick_server_method`, `scheduled_tasks`, `idle`,
  `full_tick`) each unpaused server tick to TISCM clients that advertised support (see
  below).
- `commandSpeedTest` (TIS, String, default `"false"`, options `true`/`false`/`ops`/`0`..`4`,
  categories `TIS`/`command`/`TISCM_protocol`, with TIS's extra hint pointing at
  `speedTestCommandMaxTestSize`): gates `/speedtest`. `ops` is permission level 2 and a
  digit is that level; `true` allows everyone.
- `speedTestCommandMaxTestSize` (TIS, Int, default `10`, options `10`/`100`/`1024`/`10240`,
  categories `TIS`/`command`): maximum test size in MiB; any positive number is accepted
  (non-positive/non-numeric fail with TIS's `Must be a positive number`), and an
  absent/invalid value falls back to 10.
- `stackableShulkerBoxes` and the Servux tweaks `stackable_shulkers` rule are separate:
  Servux's `stackable_shulkers` raises empty shulker box stacks to its configured count
  (1..99) even without Carpet/ShulkerFix (larger limit wins when both apply), and
  `stackable_shulkers_fix` (default true) treats any non-empty shulker slot as full for
  hopper/container checks and blocks hopper merges with a shulker box (see Servux below).
- `viewDistance`, `simulationDistance`: the validator accepts 0..=32 (`view distance has to be
  between 0 and 32`; `You must choose a value from 0 (use server settings) to 32`). A rule of 2
  or more overrides `server.properties`; 0, 1 or unset falls back to `server.properties`
  (`State::distances`), so 0 means "use server settings" as Carpet's text says.

### Rules accepted with no change

`optimizedFastEntityMovement`, `optimizedHardHitBoxEntityCollision`, `lagFreeSpawning` and
Lithium are speed-ups whose results are meant to match vanilla; Horizon keeps vanilla's code.
They are listed by `/carpet` and saved in `carpet.conf`.

### Carpet TIS Addition TISCM protocol

- **Rules**: `syncServerMsptMetricsData` and `tiscmNetworkProtocol` are Boolean rules, default
  `false`, category `TISCM_protocol` (shown as `TISCM Network Protocol` in menus), with TIS's
  `en_us` names and descriptions. `commandSpeedTest` and `speedTestCommandMaxTestSize` are
  TIS/command rules (`commandSpeedTest` also category `TISCM_protocol`, default `"false"`,
  options `true`/`false`/`ops`/`0`..`4`, with the extra hint about the max-test-size rule;
  `speedTestCommandMaxTestSize` default `10`, options `10`/`100`/`1024`/`10240`, accepting any
  positive number). Setting a TISCM boolean rule other than
  `tiscmNetworkProtocol` to `true` while `tiscmNetworkProtocol` is `false` prints TIS's gray
  italic warning to the source: `[Warning] TISCM network protocol is not enabled. You need to
  set rule tiscmNetworkProtocol to true to make rule <rule> work`.
- **Channel `tiscm:network/v1`**: each payload is a `String` packet id (VarInt UTF-8 byte
  length and bytes) followed by a Minecraft network-NBT compound: root type `0x0A` with no
  root name (`0x0A 00` is an empty compound); the reader also accepts the pre-1.20.2
  old-style empty named root (`0x0A 00 00 ...`), as TIS's `NetworkUtils.readNbt` does. No
  `minecraft:register` is needed: `lan` routes the channel to `game/server_mods/tiscm.rs`
  while `tiscmNetworkProtocol` is on.
- **Packet ids**: C2S `hi`, `supported_s2c_packets`, `speed_test_upload_payload`,
  `speed_test_ping`; S2C `hello`, `supported_c2s_packets`, `mspt_metrics_sample`,
  `speed_test_download_payload`, `speed_test_upload_request`, `speed_test_ping`,
  `speed_test_abort`.
- **Handshake**: with `tiscmNetworkProtocol` on, C2S `hi` is answered with `hello`
  `{platform_name: "Carpet TIS Addition", platform_version: "1.71.1"}` and then
  `supported_c2s_packets` `{supported_c2s_packets: {length: 4, "0": "hi", ...}}` (TIS's nested
  compound string list, not an NBT list), and logs
  `Player <name> connected with TISCM protocol support (<platform_name> @ <platform_version>)`
  at INFO. C2S `supported_s2c_packets` parses the client's list and stores the known S2C ids
  per player UUID until logout (unknown ids ignored, malformed list stores an empty set, a
  non-compound root is rejected); the player's entry is removed on logout and all entries are
  cleared on world stop/start. Unknown packet ids are ignored.
- **`/speedtest`** (gate `commandSpeedTest`): `help`, `download [size]`,
  `upload [size]`, `ping [count] [interval]` and `abort`. `help` is answered before the
  player-source check and `abort` is handled before the `tiscmNetworkProtocol` check; the
  other subcommands are player-only, check `tiscmNetworkProtocol` (TIS's protocol-disabled
  text otherwise), and require the client to have advertised support for the required S2C
  ids; default size is `min(10, max)` and requested sizes must be positive and
  at most `speedTestCommandMaxTestSize`, `count` defaults to 3, `interval` defaults to 1
  (0..=10) and an ongoing session refuses a new test. Speed-test payloads are
  `{buf: ByteArray}` of 16,324 bytes (a 16,384-byte wire budget including the packet,
  channel and NBT headers, so 1 MiB = 64 packets); upload starts with
  `speed_test_upload_request {size_mb: Int}`; pings/pongs are
  `{type, magic, timestamp}`; abort is an empty compound `{0A 00}`. Download starts with a
  burst of 3 payloads then paces, sends a ping every 16th payload and waits for the final
  pong; upload counts C2S payload packets as 16,384 bytes each; ping rounds wait
  `max(0, interval - cost)` and report the average when done. Progress/start/done texts use
  TIS's messages (a 40-character progress bar). Aborting an upload sends the abort packet;
  download and ping abort send no packet. Sessions are cleared on stop and on player leave.
  Server-sent speed-test download payloads are framed uncompressed (`lan/conn.rs`
  `is_tiscm_speed_test_payload` + `horizon_protocol::frame::uncompressed_contents`, matching
  TIS Addition's `SpeedTestCompressionSkipper`; detection requires the play
  `CUSTOM_PAYLOAD` id, the `tiscm:network/v1` channel, the download/upload payload id and at
  least 16,184 body bytes); upload payloads from the client are still compressed per the
  client's threshold (the TIS client mixin is client-side).
- **MSPT samples**: with `syncServerMsptMetricsData` on, each unpaused server tick sends to
  every placed guest whose stored supported set contains `mspt_metrics_sample` four payloads
  of `mspt_metrics_sample` in wire order `tick_server_method`, `scheduled_tasks`, `idle`
  and `full_tick`, each `{version: Int 2, millisecond: Long, nanosecond: Long, type:
  String}` (`millisecond` is `nanosecond / 1_000_000`). On the dedicated server loop
  `tick_server_method` is the wall time around the `tick_server` call (excluding the prelude
  and wait), `scheduled_tasks` is the post-tick housekeeping time from the end of that call
  until the wait starts, `idle` is the wall time of `wait_for_next_server_tick` (including
  its chunk pump), and `full_tick` is the whole loop period including the wait; all are
  recorded after the tick and sent on the following tick (one tick behind). Paths without
  those recordings (the first tick, tests, other callers of the glue; the integrated server
  thread does not start server mods) use the clock's `FixedStep::average_nanos()` for
  `tick_server_method` and `full_tick`, `0` for `idle`, and `max(full - method - idle, 0)`
  for `scheduled_tasks` (the same decomposition as the local debug chart). As upstream, send
  gating checks only `syncServerMsptMetricsData`; a client's cached supported set stays until
  logout even if `tiscmNetworkProtocol` is turned off later. The TIS client mod is not loaded
  in the Java host, so the F3+ALT chart still requires a TIS client. MiniHUD 0.35.2 has no TIS
  MSPT integration (TPS/MSPT/mobcaps reach it through the Carpet tab-list footer).

## Carpet commands

All of these are in the players' command tree as `command_tree` usages (`game/native_server.rs`
`command_usages`/`mark_suggestions`); rule and value nodes are marked `ask_server` and answered
by `server_mods::complete` in the suggestions packet (`game/lan_actions.rs`). They run in
`perform_native_command` / `perform_native_console_command` (`commands::handles`, `run_guest`,
`run_console`), so feedback, capture and the operators' `[Name: ...]` broadcast are the game's.

- `/carpet` and `/alternatecurrent`: rule pages, `list`, `setDefault`, `removeDefault`, rule
  set and their completions; AC on/off/status and `updateOrder`; both write their confs on
  change (`alternate-current.conf` saved when modified; `carpet.conf` rewritten sorted for
  `setDefault`/`removeDefault`). `carpetCommandPermissionLevel` and `locked` gate `/carpet`.
- `/player` (gate `commandPlayer`, rule on unless `false`): `parse` accepts `<name>` followed
  by `spawn [in <gamemode>] [in <dimension>] [at x y z] [facing yaw pitch]`, `stop`,
  `use|attack|jump|drop|dropStack|swapHands [once|continuous|interval <ticks>]`,
  `drop|dropStack <all|mainhand|offhand|0..40>`, `hotbar <1..9>`, `kill`, `shadow`,
  `mount [anything]`, `dismount`, `sneak`, `unsneak`, `sprint`, `unsprint`,
  `look <north|south|east|west|up|down|at x y z|yaw pitch>`,
  `turn <left|right|back|yaw pitch>`, `move [forward|backward|left|right]`, and `remove`
  (`remove` is a Horizon extension; Carpet 1.4.169 has no such subcommand). Fake players
  are ordinary `Guest`s with connection ids from `0x8000_0000`, a `PlayerSender` whose
  channel is drained every tick, an entity id from `next_entity`, and an entry in
  `hub.guests` placed with `hub.place_new_player`; they start with permission 0, health 20,
  food 20, view distance 10 and `listed = allowListingFakePlayers`. Action packs follow
  Carpet's `EntityPlayerActionPack`: first tick at `interval + offset` (so `interval 5`
  runs on ticks 5, 10, 15), `once` runs once, done actions are dropped (a finished action
  is not retried by the attack-success `use` retry; `ActionPack::retry` refuses done/
  at-limit actions), all six actions skip spectators, and an item `use` that consumes the
  stack sets a 3-tick cooldown. `use`
  checks the cooldown and an item already in use, then runs in the guest's context through
  `as_guest`: entity raycast (within reach) followed by block raycast (4.5 blocks) and item
  use, main hand then off-hand, staging `GuestUse::Entity`/`OnBlock`/`Item` with `forced_hit`,
  `guest_use_sounds`/`guest_boarded`, resetting the last-action tick, and consuming or
  updating the held stack through the guest's inventory. A persistent using pose lives in
  `GuestPlay.using`, is ticked by `tick_guests` and reported through the guest's living
  flags; release hooks on inactive/done/retry/stop/replace/kill/remove mirror vanilla's
  `RELEASE_USE_ITEM`. `native_use_as_player` remains for the native machine-mod path. `attack` raycasts blocks and entity boxes
  (reach 5 in creative, 4.5 otherwise) and hits the nearest entity closer than the block
  through `guest_attack` when the action is not `continuous` — continuous attacks hit entity
  targets too, a deliberate phase-3/4 departure from Carpet 1.4.169's `if (!action.isContinuous)`
  skip — else mines the targeted block in stages: block action restriction and air check
  abort, creative breaks instantly with `block_hit_delay` 5, a new block aborts the old crack
  and starts (block attack/hit sound and particles via level event 4 plus the attack hit
  sound on start, and an instant-break when `destroy_progress` is already 1.0), the same block
  accumulates `ActionPack::cur_block_damage` with the game's tool/harvest/water/airborne
  formula (`Game::destroy_progress`), breaks through `break_block` on reaching 1.0 with
  `block_hit_delay` 5, and sends destroy-progress level events every mining tick (2020 hit
  sound/particles every 4th tick, 2019 otherwise; the `ActionPack` carries the `mining_ticks`
  counter) with crack stages/staged timing and the clear (255) excluding the guest's entity
  id unchanged; swings are
  broadcast, the last-action tick is reset, `block_hit_delay` counts down, inactive ticks
  abort mining and clear the crack, and done/stopped actions clean up. Attack is skipped when
  `use` succeeded in the same tick, and a successful attack retries a failed `use` in that
  tick; both reset the guest's attack ticks. `jump` requests the
  jump key; `drop`/`dropStack` take one item or the stack from the slot; `hotbar` sends
  `SetHeldSlot`; `sneak`/`sprint` are mutually exclusive flags; `look`/`turn` set
  yaw/pitch (and head yaw); `move` sets forward/strafing; `stop` clears the action pack and
  movement flags (the player stays). `spawn` resolves `overworld`, `the_nether` and
  `the_end` (optional `minecraft:` prefix, plus `nether`/`end` shorthands), refuses invalid
  or existing names and banned profiles, spawns offline profiles when
  `allowSpawningOfflinePlayers` is true, enters the target dimension, and takes its
  position from `at`, else the caller's position, else the game or world spawn (fallback
  `[0.5, 80, 0.5]`); rotation and gamemode default to the caller's (creative 1 with no
  caller), and spectators or a flying caller spawn flying. `shadow` replaces a real
  player's connection with a fresh fake connection of the same profile (same entity id,
  position, rotation and inventory), moving its action pack, play state, pose, mob
  bindings, combat state, queued commands, `level_teleports` and `teleport_notes`, retargeting
  `server_trips`, quiet command batches, stabbed spear history and active/parked
  `last_hurt_by_player`/`love_cause`, clearing guest replay/changes prediction state, and
  kicking the old connection with `multiplayer.disconnect.duplicate_login`; command feedback
  is routed to the guest's current connection; it refuses fake players and the single-player
  owner. `mount` boards the nearest vehicle inside a 3x1x3 inflated
  player box: boats, carts and equines (`AbstractHorse`) by default, or with `anything` every
  other non-player level entity (live mobs, items, projectiles, cushions, ...); equines board
  through `interact_mount` with the guest's held item, others through `start_riding`;
  `dismount` calls `stop_riding`. `kill` enters the guest's dimension and runs the full
  guest death pipeline as `death.attack.genericKill` (`minecraft:generic_kill`); a
  cancelled death leaves the guest alive, otherwise a fake player is removed with reason
  `"Killed"`. `remove` removes a fake player, dropping its action pack, sender, name and
  hub guest with reason `"Removed"` (a full `HostEvent::Left`). Fake players move with
  `MotionWorld::controlled_simulation_tick` from the action pack's key flags, followed by
  `server_hazards_tick(in_wall)` — `in_wall` computed from the post-motion position and
  dimensions (`LivingEntity.isInWall`, not while sleeping) — and `fake_player_after_tick`
  (grouped by dimension); riding and spectator fakes skip `MotionWorld` but still tick their
  vehicles. Real and fake guest turns both forward `MotionWorld` events through the shared
  `forward_guest_motion_events` (sounds played locally unshared and broadcast to nearby
  players excluding the actor; particles/entity events to nearby clients): Health/DamageBroadcast,
  HurtSound, Emission walking step sounds, Chime, Swim, Splash, SplashParticle, SplashEvent,
  BubbleColumnParticle, Fall particles/sounds/broadcast, Snowflake, Drown, HoneySlide,
  Bounce, CauldronExtinguish and InsideWitherRose. Non-ops
  cannot control other real players (`cantManipulate`); only fake players can be moved,
  killed or removed (`cantReMove`); ops may drive real players where Carpet allows.
  `allowListingFakePlayers` is applied on spawn and re-synced each tick through
  `hub.set_listed`.
- `/log` (gate `commandLog`, rule on unless `false`): Carpet's nine built-in loggers in
  registration order: HUD loggers `tps`, `packets`, `counter` (default `white`, options are
  the 16 dye colours), `mobcaps` (default `dynamic`, options `dynamic`/`overworld`/`nether`/
  `end`), and chat loggers `tnt`, `projectiles`, `fallingBlocks`, `pathfinding`, `explosions`
  (`brief`/`full`; `pathfinding` suggests `2`/`5`/`10` and defaults to `20`; `tnt` and
  `explosions` are strict). `/log` lists loggers for a player (console gets "For players
  only"), toggles, subscribes with an option and optional target player, clears one logger
  or all (`clear [player]`), with completions from the tree. Subscriptions survive
  disconnect. On a player's first connection in the world, `defaultLoggers` subscribes
  them. HUD loggers are sent in the Tab list footer (empty header) every
  `HUDLoggerUpdateInterval` ticks; unsubscribing from a HUD logger or clearing all sends an
  empty header/footer (`clear_hud`). `tps` uses the game clock's average MSPT and tick rate
  (0 when frozen) and prints `TPS: x.x MSPT: y.y` (coloured) matching MiniHUD's regex;
  `counter` prints the brief counter lines (game time); `mobcaps` uses
  `levels.spawn_counts_for(dim)` and prints Carpet/MiniHUD's compact comma-separated
  `count/cap` list of eight values in category order (Monster, Creature, Ambient, Axolotls,
  Underground Water Creature, Water Creature, Water Ambient, Misc) with caps
  `capacity * spawnable / 289` clamped at 0 (Misc capacity/cap 0), no dimension prefix,
  names or spaces, matching MiniHUD's `PATTERN_CARPET_MOBCAPS` on the whole line (e.g.
  `3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0`); the earlier human-readable format is removed.
  `packets` reads the process-wide C2S/S2C packet counters (every C2S play packet counted in
  `PlayConn::packet`; S2C counts `PlayerSender::send`, `send_many` and `disconnect`, play
  keep-alives from `PlayConn::tick`, `Verdict::Kick` disconnect bodies built in `conn.rs`
  such as rate-limit/resource-pack rejections, configuration keep-alives in `wait_alive`, and
  login/configuration `Disconnect` packets sent directly), resetting them when the HUD takes
  them and at world init/stop; counts are taken only when a placed guest is subscribed to
  `packets`.
  The five chat loggers emit lines from their hooks and are flushed as `SystemChat` each
  server tick to online placed subscribers (pending lines are capped at 1,024 and stay
  queued while `game.lan` is absent; Horizon guards, Carpet 1.4.169 is unbounded):
  - `tnt` snapshots each primed TNT's first-tick position and motion and logs it on
    explosion (`brief`/`full`, numbered per game tick);
  - `projectiles` logs one point per tick (capped at 2,048, with at most 4,096 live
    trajectory entries; a new key past the cap drops one existing entry) for every projectile
    kind including `LlamaSpit` (a phase-4 extension; Carpet 1.4.169 does not mix LlamaSpit,
    and finish hooks cover its removal paths) — arrows/spectral arrows, tridents (player-thrown tridents are
    ticked and finished separately in `game/trident.rs` on block hit/embed, entity hit,
    pickup or despawn; drowned/mob tridents use `ProjectileKind::Trident`), snowballs, eggs,
    pearls, potions, experience bottles and other thrown items, small/large fireballs, wither
    skulls, wind charges, breeze wind charges and shulker bullets — plus dragon fireballs
    separately (`game/dragon.rs`); a trajectory ends on hit, pickup, despawn, portal, kill or
    chunk unload and logs on hit, pickup or removal;
  - `fallingBlocks` logs the same trajectory for falling blocks on landing, drop or
    removal (not on error);
  - `pathfinding` drains `createPath` events from `mobs/nav.rs` while the hook is active,
    filters them per viewer by the option's minimum milliseconds and the 1000-square-block
    distance check, and sends dust particles along the path (yellow/orange/red by duration)
    plus a happy (success) or angry villager marker at the target; pending events are
    capped at 64 and the LAN pathfinding queue at 256;
  - `explosions` records players (with their push) and every entity the blast pushes when
    the push is applied, before squeezed/removed entities vanish: destroyed items,
    experience orbs, boats and carts are logged with the blast push vector, and armor
    stands, item frames/glow item frames (centre), paintings (centre) and cushions are logged
    with a zero push vector when the blast breaks them; end crystals destroyed by the blast
    are logged with the blast push computed for them before removal, and the dragon's parts
    (`minecraft:ender_dragon`) with their computed blast push vectors before the parts are
    hurt, plus the whole-dragon push with its computed blast push vector when applied.
    Identical impacts in `(entity, pos, push)` are grouped in first-seen order and full output adds
    ` (count)` after the entity name. The blast is logged after entities are hurt and before
    blocks are removed, numbered per game tick; `affects_blocks` comes from whether the blast
    produced block targets.
- `/counter` (enabled when `hopperCounters` is true): `""` shows all channels with items,
  `reset` clears all; `<color> [realtime]` shows one channel (full item list, real-time rate
  when asked), `<color> reset` clears it. Sixteen dye colour names; counters start on the first
  item after creation/reset; clickable `[X]` reset buttons; counters are per process and reset
  when a world opens or closes.
- `/lifetime` (TIS, gate `commandLifeTime`, rule on unless `false`): `help`,
  `tracking [start|stop|restart|realtime]`, `filter [global|<entity_type>] [set <selectors>|
  clear]` (up to 16 selector strings), and `<entity_type> [lifetime|spawning|removal]
  [realtime]`. Tracking starts/stops/restarts and data is cleared on a new session; tracking
  records natural spawn-stage increments per dimension and entity spawns and removals from
  the hooked paths classified with TIS's spawn/removal reasons (natural spawning, spawners,
  breeding, `/summon`, dispensed spawns, conversions, portals, item/orb spawning and
  pickups, despawns, ...). Lifetime is the spawn-stage delta between spawn and removal (not
  wall ticks); reports show spawn/removal counts, rates per hour, percentages,
  minimum/maximum/average lifetime, and per-reason breakdowns using TIS's `en_us` texts.
  Filters are parsed as Minecraft entity selectors (`@e`/`@a`/`@p`/`@r`/`@s`, options
  `type`, `name`, `distance`, `x`/`y`/`z`/`dx`/`dy`/`dz`; `limit` is validated as a positive
  `i32` (0, negative, non-integer, overflow and empty values fail) and `sort` must be
  exactly `nearest`/`furthest`/`random`/`arbitrary`; valid values are accepted but ignored
  for per-entity matching, as TIS's `EntityFilter` wraps the vanilla predicate; unsupported
  options `tag`/`nbt`/`scores`/`gamemode`/`team`/`level`/`predicate`/`advancements`/rotations
  and unknown syntax fail the command). Positional options are
  anchored at the dimension and position of the player who set the filter (a console set
  has no source, so its positional options match nothing); the global filter and every
  matching per-type filter must have at least one matching selector, and filters are
  applied at spawn time (a filtered spawn is neither recorded nor tracked). The
  `lifeTimeTrackerConsidersMobcap` rules apply at spawn and removal (see above).
  `tracking start`/`restart` clears the glue's tracked map. Hooked paths now include:
  mob pickups (fox, dolphin, allay, panda, piglin and sulfur cube; generic mob looting
  equipment pickup in `game/mob_looting.rs`; raid leader banner in `game/raids.rs`), all
  recorded as `MobPickup(<mob type id>)`;
  lightning-burnt items and `/damage` item destruction as `Other`; End gateway item travel
  (`TransDimension` on send and a fresh portal descent on arrival; a same-level gateway
  recreates the id, ending and restarting the span, and TIS itself has no event for
  same-level teleport); riders of root vehicles (`teleport_vehicle_across` records
  `TransDimension` removals/spawns for the full vehicle tree; nether-portal
  `remove_mob_riders` records `TransDimension` removals for riders, with arrivals recorded
  once through the fresh portal queue; `restore_saved_vehicle` records `PlayerLogin` spawns
  for the full restored `RootVehicle` tree; `remove_vehicle_tree_reason` records
  `PlayerLogout` removals for the full tree on logout with no duplicate root hook);
  `/summon lightning_bolt` (`SpawnReason::Command` with type `minecraft:lightning_bolt` and
  position, removal when the bolt expires as `Other`; natural and channelled lightning bolts
  are not tracked); saved ender-pearl logout (`lan.rs` `take_ender_pearls` records
  `PlayerLogout` removal and finishes the projectile trajectory); and chunk load/unload
  (`entity_chunks` unload records `Other` for every removed entity because TIS has no
  chunk-unload reason; fresh-marker chunk loads are tracked through `should_record_fresh_load`
  while ordinary disk loads record no spawn because TIS has no chunk-load reason;
  `on_fresh_entities_loaded` covers cushions, end eyes and the dragon too; tracked ids live in
  memory only, so reloaded entities start untracked; world close stops tracking and forgets
  live entries). Mob names
  are resolved by `on_spawned_mob` from `custom_name` then `custom_name_text.plain` when no
  name is passed, and fresh loads, natural spawning, vehicle restore and teleport pass names;
  non-mob `on_spawn` carries no name. Some player item-pickup reasons are still recorded as
  `Other` (a TIS-parity limitation).

## Servux

Servux 0.6.1's server side is a subset of the mod: six plugin channels, the Fabric and
vanilla channel registration paths, the metadata and packet codecs, the splitter, the
`/servux` commands, paste handling and the providers below. Tweaks stacking/fix fields and
some helpers follow Servux 0.6.3/LTS behaviour layered on the 0.6.1 base (literal 0.6.1
lacks them).

- **Channels and versions**: `servux:structures` (protocol version 2),
  `servux:hud_metadata` (provider version 2; its metadata NBT announces `version` 1 for
  MiniHUD 0.35.2, as `HUD_VERSION=1` while upstream Servux 0.6.1's `PHud.PROTOCOL_VERSION`
  is 2), `servux:entity_data`, `servux:tweaks` (metadata `name` is
  `"tweaks_data"`, id `servux:tweaks`), `servux:litematics` and
  `servux:debug_service` (version 1 each). Wire payloads are a
  VarInt packet type followed by the body; multi-byte integers are big-endian and NBT is
  Minecraft network NBT (root type byte, no root name; an empty compound is `0A 00`,
  missing NBT is `00`). The pure crate owns `protocol` (codecs, channel lists, splitter),
  `nbt` (writer), `structures`, `entity_data`, `litematics`, `debug` (the debug-service
  codec and vanilla `minecraft:debug/*` encoders), `litematic` (`.litematic` parser and
  placement planner with layer ranges, sub-regions and block-state transforms), `paste` (C2S
  paste upload parsing), `convert` (`vanilla_nbt` structure / Sponge v2/v3 schematic
  conversion) and `transmit` (Litematic file-transfer tasks and per-player sessions); the
  `servux:hud_metadata` packet ids and NBT builders, recipe manager encoding, paste
  application, debug status compound and `/servux` are in the glue
  (`game/server_mods/servux.rs`).
- **Registration**: in configuration, `lan/conn.rs` accepts Fabric's `c:version` and
  `c:register` (phase `play`), and vanilla's `minecraft:register` / `minecraft:unregister`
  NUL-separated channel lists (decoded by `servux::protocol::decode_channels`). When the server
  has channels enabled it sends `c:version` (payload version array `[1]`) and `c:register`
  (version 1, phase `play`, its enabled channels) to every client. In play, `lan/hub.rs`
  handles `minecraft:register` / `minecraft:unregister` and notifies Servux through
  `servux_channels_changed`; custom payloads on the six channels are routed to
  `servux_packet`. Channels are stored per player UUID in `lan/plugin_channels.rs` and cleared
  when a player leaves or the world stops. A client with no registered channels is left
  silent; a provider is set up when its channel appears in the client's list, and only if its
  toggle is on and its permission level allows the guest's permission level (each provider's
  own `permission_level`; the debug provider uses `debug_data.permission_level`, default 2).
  `/servux reload` and `/servux set` re-publish the enabled channel list and refresh the
  command tree.
- **Splitter**: S2C replies larger than one custom payload (1 MiB max reassembled) are split
  into payloads of at most 1,048,571 bytes of the reply buffer, each prefixed with the response
  packet type, the first also carrying the VarInt total length; `PacketSplitter`'s reassembly
  is mirrored in `SplitterSession`. The litematics paste upload uses a C2S splitter session
  capped at 128 MiB, and `servux:entity_data`/`servux:tweaks` uploads use the same capped
  splitter; for entity/tweaks uploads a one-packet type 12 payload is also handled.
- **Config** (`config/servux.json` in the server's working directory): missing or invalid files
  fall back to the defaults (all five always-on providers on, `debug_data` off, `servux_main`
  at its defaults). In a valid file, the `DataProviderToggles` object decides which providers
  are on: a provider absent from it is off, and `debug_data` follows its toggle. Per-provider
  keys:
  structures `permission_level` (0), `structures_blacklist_enabled` (false),
  `structures_whitelist_enabled` (false), `structures_blacklist`
  (`["minecraft:buried_treasure"]`), `structures_whitelist` (`[]`), `update_interval` (40
  ticks), `timeout` (600 seconds); HUD `permission_level` (0), `update_interval` (40),
  `share_weather_status` (false), `weather_permission_level` (0), `share_seed` (false),
  `seed_permission_level` (2), `loggers_enabled` (false), `loggers_enable_list` (`["tps",
  "mob_caps"]`), `logger_permission_level` (0); entity data `permission_level` (0),
  `nbt_allow_player_inventory` (true), `nbt_allow_player_ender_items` (true),
  `player_inventory_permission_level` (2), `player_ender_items_permission_level` (2),
  `nbt_query_override` (false), `nbt_query_permission_level` (2), `fix_allay_gathering`
  (true); tweaks `permission_level` (0), `stackable_shulkers` (false),
  `stackable_shulkers_count` (64, valid range 1..99), `stackable_shulkers_fix` (true),
  `update_interval` (120, ticks between periodic tweak syncs); litematics `permission_level`
  (0), `permission_level_paste` (0), `fix_rail_rotations` (true), `fix_stairs_mirror` (true),
  `fix_chest_mirror` (true); `debug_data` `permission_level` (2, integer 0..=4);
  `servux_main` `permission_level` (0), `permission_level_admin` (3),
  `permission_level_easy_place` (0), `easy_place_validator_enabled` (true),
  `default_language` (`"en_us"`), `debug_log` (false).
  The config writer writes the full JSON, including `DataProviderToggles.servux_main = true`
  and `debug_data.permission_level`; `/servux set` and tweaks paste mark the config modified,
  and a modified config is saved when the world stops (and by `/servux save`).
- **Permissions** are checked against the guest's operator permission level: each provider's
  `permission_level` (entity player inventory/ender items each with their own
  `permission_level`, litematic paste with `permission_level_paste`, debug with
  `debug_data.permission_level`), `servux_main`'s `permission_level_admin` for `status` and
  `sendmeta`, and level 4 for the config subcommands.
- **`/servux` commands**: `status` (or empty) prints the Servux version, each provider's
  enabled/disabled state, `servux_main: enabled`, the enabled channels and the config path
  (marked `(modified)` when unsaved); `sendmeta` re-sends join metadata to every placed guest
  with a non-empty channel list; `list [provider]`, `info <setting>`, `set <setting> [value]`,
  `reload`, `save` and `search <query>` require level 4. Settings are addressed as
  `<provider>:<name>` (or a unique name) over 41 settings across the seven provider names
  (`structure_bounding_boxes`, `hud_data`, `entity_data`, `tweaks_data`, `litematic_data`,
  `debug_data`, `servux_main`); `set` with no value resets the setting to its default,
  invalid values fail with `Invalid value: ...`, and unknown/ambiguous settings fail. `reload`
  re-reads the file and `set` updates the config, both re-publishing channels and command
  completions; `search` matches whitespace tokens case-insensitively over provider, name and
  description.
- **Structures**: on register (channel packet or channel registration), metadata type 1 is
  sent (`name = "structure_bounding_boxes"`, `id = "servux:structures"`, `version = 2`,
  `servux = "servux-fabric-1.21.5-0.6.1"`, `timeout = 600`), then structure bounding boxes
  within view distance + 2 chunks as splitter payloads (type 2) of `{Structures: List}` with
  `id`, `ChunkX`, `ChunkZ`, `references = 0`, `ExpandBox` and `Children`/`BB` pieces. The
  entries come from chunk structure references/starts (or the generator's starts for saved
  chunks), filtered by whitelist/blacklist rules. A per-`update_interval` rescan sends new
  chunks and re-sends entries older than `timeout`; type 3/4 register/unregister requests and
  type 11 spawn-metadata requests are handled. On dimension change the sent map is cleared.
- **HUD metadata**: metadata type 1 (`name = "hud_data"`, `id = "servux:hud_metadata"`,
  `version = 1`, `servux`, spawn position, `spawnChunkRadius`; optional `worldSeed` when
  `share_seed` and permission allow; optional `Loggers` `{tps, mob_caps}` with lowercase keys
  when `loggers_enabled`). `version` is sent as 1 because MiniHUD 0.35.2 expects 1, while
  Servux 0.6.1's `PHud.PROTOCOL_VERSION` is 2; packet type ids are unchanged. Spawn metadata
  type 3 (also version 1) on change or on request (type 4, and via structures type 11);
  weather type 5 when `share_weather_status` changes and `weather_permission_level` allows;
  data logger type 7 for requested `tps`/`mob_caps` (type 8 request, every 15 ticks,
  permission checked; request keys are matched case-insensitively, so `TPS`/`MOB_CAPS` work,
  and only loggers in `loggers_enable_list` are selected; `mob_caps` only for the level in
  place when spawn counts are known, with fixed vanilla category caps (`cap_count`/`cap_data`
  `{current, cap}` compounds; caps 70/10/15/5/5/5/20/-1)). MiniHUD
  0.35.2 has no HUD data-logger type 7/8 handling and no TIS MSPT integration (a client
  limitation; it parses the Carpet Tab-list footer TPS/MSPT/mobcaps lines instead; newer
  MiniHUD LTS and other clients support type 7/8); TISCM is independent of MiniHUD and
  TIS-only. Recipe-manager requests (type 6, HUD permission
  and registration required; the trailing client NBT is ignored) reply with
  `{RecipeManager: List}` through the splitter (type 11, no transaction id), with all recipe
  entries across crafting, cooking, custom and station recipes sorted globally by
  `registration_key` (file path then namespace). Entries are `{id_reg: "minecraft:recipe",
  id_value, recipe}` with result templates `{id, count, components?}` (a `recipe_template`
  helper carries count/components): shaped (`type = "minecraft:crafting_shaped"`, optional
  `category`/`group`, `pattern`, `key`, `result`, and `show_notification: Byte(0)` only when
  false — omitted when true), shapeless (`type = "minecraft:crafting_shapeless"`, optional
  `category`/`group`, `ingredients`, `result`), cooking (`type`, `ingredient`, `result`,
  `experience`, `cookingtime`, optional `group`/`category`), custom recipes (JSON converted
  to NBT) and station recipes: `minecraft:stonecutting` (optional `group`, `ingredient`,
  result template) and `minecraft:smithing_transform` (optional non-empty `template` and
  `addition`, `base`, result template) / `minecraft:smithing_trim` (`template`, `base`,
  `addition`, `pattern` id), with no `category`/`show_notification` for stations; the
  crafting loader parses `show_notification`. Special recipes (`Recipe::Special`) are encoded like
  vanilla 1.21.5's DFU `Recipe.CODEC`: the twelve `CustomRecipe.Serializer` specials
  (`minecraft:crafting_special_armordye`, `minecraft:crafting_special_bookcloning`,
  `minecraft:crafting_special_mapcloning`, `minecraft:crafting_special_mapextending`,
  `minecraft:crafting_special_firework_rocket`, `minecraft:crafting_special_firework_star`,
  `minecraft:crafting_special_firework_star_fade`, `minecraft:crafting_special_tippedarrow`,
  `minecraft:crafting_special_bannerduplicate`, `minecraft:crafting_special_shielddecoration`,
  `minecraft:crafting_special_repairitem`, and `minecraft:crafting_decorated_pot`) carry
  their serializer `type` and a `category` (`"building"`/`"redstone"`/`"equipment"`/`"misc"`,
  default `"misc"` when `Recipes::meta` has none), with no ingredients/result/pattern/group;
  `crafting_transmute` carries optional `group`, `category`, `input`, `material` and
  `result {id, count, components?}` (the 26.x `material_count`/`add_material_count_to_result`
  fields are omitted). The 26.x `crafting_dye` and `crafting_imbue` variants emit those type
  names and category so those datapacks round-trip. The loader now also parses
  `crafting_special_armordye`, `crafting_special_mapcloning` and
  `crafting_special_tippedarrow` into `Special::ArmorDye`/`MapCloning`/`TippedArrow` (loaded
  and listed; their crafting matches/assemble stay unimplemented, i.e. false). Omitted:
  entries with an itemless result (e.g. a transmute keeping the input item) are skipped, and
  the earlier stonecutting/smithing/shaped `show_notification` omissions are closed.
- **Entity data and tweaks**: metadata and metadata request (types 1/2) send the metadata
  compound; block-entity request (3) replies with the block entity's NBT as type 5 (tweaks
  strips `id`, `x`, `y`, `z` from the compound); entity request (4) replies with entity NBT as
  type 6, including players (player NBT gets `id = minecraft:player`, drops `SelectedItem`,
  and empties `Inventory`/`EnderItems` when disabled or below the configured permission) and
  other entities (with `id` restored from saved data when missing). Tweaks metadata includes
  `stackingShulkers`/`stackingShulkersMax` when `stackable_shulkers` is on (metadata `name` is
  `"tweaks_data"`).
  - **NBT query override** (`entity_data.nbt_query_override`, gated on the `entity_data`
    provider toggle): wired in `game/lan_actions.rs` tag-query handling. Vanilla requires
    permission level 2; with the override on and the guest's permission at least
    `nbt_query_permission_level`, queries run at level 0, otherwise level 4 (Servux's
    numeric-permission approximation). With the override off vanilla's check applies.
  - **Allay gathering fix** (`entity_data.fix_allay_gathering`, default true, gated on the
    `entity_data` toggle): `game/allays.rs` uses the helper to bypass `mob_griefing` for the
    allay gathering pickup gate when the fix is on; only that pickup gate is covered (not a
    full MixinMobEntity item-damage mixin).
  - **Tweaks shulker stacking**: `stackable_shulkers`/`stackable_shulkers_fix` have server
    behaviour layered on the 0.6.1 base (matching Servux 0.6.3/LTS; literal 0.6.1 lacks these
    fields): `ActiveRules`/`shulker_stack.rs` raise an empty shulker box's max stack to the
    configured count even without Carpet/ShulkerFix, and with `stackable_shulkers_fix` active
    hopper/container full checks treat occupied shulkers as full and hopper merges with a
    shulker are blocked (fix off allows vanilla merging at the overridden max);
    `/item modify set_count` clamps to the effective max. Client uploads
  (types 12/13, up to 128 MiB through the splitter; a single-packet type 12 is handled too)
  reset the splitter and run the paste handlers (the type 12/13 network paths are unchanged):
  - **Entity paste** (`servux:entity_data`): enter the requesting guest's dimension, parse
    the upload (`VarInt` transaction plus one exact network-NBT compound, then
    `parse_entity_paste`): a nested `NBT`/`nbt`/`Entity`/`entity` compound is the target
    NBT, else the outer compound minus the routing keys; `BlockPos`/`blockPos` selects a
    block entity, `EntityId`/`entityId` an entity (with optional `pos`), floating-point
    `pos`/`Pos` an entity and integer `pos`/`Pos` a block entity, and a bare nested compound
    an entity. Entity targets match a non-player/non-guest entity by `UUID` in the nested or
    outer NBT first (through the saved UUID map), then `EntityId`, then nearest within
    `d2 <= 1.0` of `pos`; the NBT is applied through `apply_entity_nbt`. Block-entity paste
    fills `x`/`y`/`z`, takes the existing block entity's `id` when absent, and when no block
    entity exists yet at the position creates the block's default block entity
    (`new_block_entity`, filling a missing `id`), decodes an explicit different `id` with
    `decode_block_entity_at`, inserts it into `world.block_entities`, drops a newly created
    block entity again if its NBT fails to load, and marks the chunk modified; when a block
    entity already exists it keeps the `/setblock` loader path (`load_block_entity_nbt`).
    Applied pastes and failures are logged; the previous dimension is restored.
  - **Tweaks paste** (`servux:tweaks`): `stackableShulkers`/`stackingShulkers`/
    `stackable_shulkers`, `stackableShulkersMax`/`stackingShulkersMax`/
    `stackable_shulkers_count` and `stackableShulkersFix`/`stackingShulkersFix`/
    `stackable_shulkers_fix` update the tweaks config (`false` is applied too, the count is
    clamped to 1..99), unknown fields are logged as a warning, the config is marked modified
    and the new tweaks metadata is immediately sent to tweaks subscribers whose permission
    allows it; a paste with no known fields logs and leaves the config alone.
- **Periodic tweak sync**: when `tweaks_data` is on and a client is registered, the tweaks
  metadata is re-sent to each permitted tweaks subscriber every `update_interval` ticks
  (default 120, `/servux` setting range 40..1200, clamped to at least 1). This periodic sync
  is a documented Horizon extension; upstream resends only on dirty changes.
- **Litematics**: metadata type 1; block-entity (3→5) and entity (4→6) requests; bulk entity
  request type 7 carries a chunk position and NBT (`Task = BulkEntityRequest`, optional
  `minY`/`maxY`, default -64/319), and replies with `{Task: "BulkEntityReply", chunkX,
  chunkZ, TileEntities: List, Entities: List}` (entities with chunk-relative `Pos` and
  `entityId`, players excluded) through the splitter as type 11 payloads with transaction -1.
  - **Litematic paste and file transfer**: uploads (type 12 direct and type 13 splitter,
    splitter capped at 128 MiB, paste permission checked on each data chunk) dispatch on the
    `Task` string in the upload compound: absent/`LitematicaPaste` (case-insensitive) uses
    the paste parser; `Litematic-TransmitStart`, `Litematic-TransmitData`,
    `Litematic-TransmitEnd` and `Litematic-TransmitCancel` use the file-transfer sessions
    (`servux/transmit.rs`). Direct litematic pastes and finished file-transfer pastes
    require the guest to be in creative mode (`guest_paste_allowed`; a non-creative guest is
    refused with a log warning). `Litematic-TransmitStart` reads `SliceKey` (a required
    integer, -1 invalid), `FileName` (default `"default_file"`), `FileType` (default
    `"litematic"`, one of litematic/schematic/sponge/vanilla_nbt/JSON, case-insensitive) and
    an optional `PlacementData` compound; each player has at most one active session, a
    duplicate `SliceKey` (also across players) is ignored, and a new key replaces the
    player's session. `Litematic-TransmitData` reads `SliceKey`, `Slice` and `Size`
    (non-negative) and a non-empty `Data` byte array; slices are stored by slice index
    (arrival order independent), each truncated to `Size`. `Litematic-TransmitEnd` takes
    positive `TotalSize`/`TotalSlices`, concatenates slices `0..total_slices` (or the slices
    that arrived in index order when incomplete), truncates to `TotalSize` and removes the
    session; `Litematic-TransmitCancel` drops a matching session without error. Finished
    bytes are decoded by file type: `litematic` takes gzip-decompressed bytes when they start
    with `1f 8b` (raw otherwise) parsed as standard named NBT and fed to the litematic
    parser; `vanilla_nbt` structure NBT and `sponge` v2/v3 NBT are converted to a litematic
    placement (`servux/convert.rs`); `schematic` and `JSON` log an unsupported-format warning
    without attempting an NBT parse. `PlacementData` is a
    `SchematicPlacement` (`Origin`, `Name`, integer `Mirror` ordinal 0..2, integer
    `Rotation` ordinal 0..3 or names, replace fields, `PasteLayerBehavior`,
    `RenderLayerRange` and `SubRegions`) whose placement fields apply to the paste.
    The paste request accepts `Schematic`, `Schematics` (plural, what Servux 0.6.1 sends) or
    a direct root with `Regions`; placement fields come from the outer compound before an
    optional `Placement` compound: `Origin`/`Position`/`Pos`/`BlockPos`, `Rotation` (names
    `NONE`/`CLOCKWISE_90`/`CLOCKWISE_180`/`CLOCKWISE_270`/`COUNTERCLOCKWISE_90` or integers
    0/1/2/3 or 90/180/270), `Mirror` (`NONE`/`LEFT_RIGHT`/`X`/`FRONT_BACK`/`Z` or integer
    ordinals 0..2, or `MirrorX`/`MirrorZ` flags where both set is an error), placement filters
    `PasteLayerBehavior` (`ALL` or `RENDERED_ONLY`, default ALL) and `RenderLayerRange`
    (a compound: modes `all`/`single_layer`/`layer_range`/`all_below`/`all_above`, axis
    `x`/`y`/`z` defaulting to y, bounds -30,000,000..=30,000,000 inclusive; only applied
    with `RENDERED_ONLY`; blocks filtered at their final world position and entities
    floored), `SubRegions`, and replace fields. Replace semantics distinguish `NONE` (only
    place into air, skip existing non-air), `WITH_NON_AIR` (default: skip schematic air and
    overwrite existing) and `ALL` (place air too), with precedence
    `ReplaceAir`/`ReplaceAirBlocks` > `ReplaceBehavior` > `ReplaceMode`: `ReplaceAir`
    boolean; `ReplaceBehavior` `REPLACE_ALL`/`ALL` is ALL, `NONE`/`KEEP_EXISTING` is NONE,
    `WITH_NON_AIR` is WITH_NON_AIR; `ReplaceMode` `all` is ALL, `none` is NONE,
    `with_non_air` is WITH_NON_AIR. The litematic parser reads `Metadata` and `Regions`
    (`Position`/`Size` with signed sizes normalized, a required `BlockStatePalette`, optional
    `BlockStates` long array—missing/empty uses palette index 0—accepting Litematica's
    classic and compact bit packings, `TileEntities` in v2 direct form with local `x`/`y`/`z`
    or v1 `TileNBT` wrapper with `pos`+`nbt`, `Entities` with `EntityData` wrapper or direct
    `Pos`, `PendingBlockTicks`/`PendingFluidTicks` parsed but not applied), applies
    `SubRegions` (`Pos` relative to the schematic origin, `Rotation`, `Mirror`, `Name`,
    `Enabled` default true, `IgnoreEntities` default false; disabled sub-regions are skipped
    and `IgnoreEntities` skips their block entities and entities) in the placement
    transform/state order (including the mirror axis swap at 90/270), skips
    `minecraft:structure_void` as well as schematic air unless air is replaced, and applies
    mirror then clockwise rotation around the schematic origin then the origin offset.
    Block-state transforms cover directional `north`/`east`/`south`/`west` key permutation
    (walls, fences, panes, vines, redstone wire, multiface and similar), `up`/`down`
    unchanged, `axis`/`rotation`, both crafter/jigsaw orientation direction tokens, sign
    `rotation` (fixed LeftRight formula), doors (hinge toggles on mirror), stairs shape mirror
    fix (vanilla fallback when `fix_stairs_mirror` is off), chest/trapped-chest `type` toggle
    and adjacent-half block-entity swap for plain chests on placement mirror when
    `fix_chest_mirror` is on, rail rotations/mirror tables with Carpet/Servux's CW180
    powered/detector/activator bug emulated when `fix_rail_rotations` is off, and anvils
    ignore mirror; axis swaps happen only at CW90/270. The three `litematic_data` config
    flags default true. Tile-entity/entity positions are relative to their region,
    tile-entity block positions are floored while entities keep their exact transformed
    `f64` position (no floor/+0.5), with the entry's nested `nbt` preferred over the whole
    entry. The origin defaults to the requesting guest's floor position (or `[0, 64, 0]`);
    the paste enters the guest's dimension, places blocks with `native_set_block`
    (`UPDATE_ALL`), counts already-matching states as placed and unknown/unsettable states as
    skipped, applies block entities only when their block was actually placed/eligible
    (creating a missing default block entity even when the block state already matched), and
    spawns entities (UUID removed, `IgnoreEntities` respected) with `place_summoned` at their
    exact transformed positions; it logs the placed/skipped counts and restores the previous
    dimension.
- **Debug service** (`servux:debug_service`, protocol version 1): packet types are metadata
  (1), request (2), confirm (3), service register (4), service unregister (5), NBT response
  start (10, no transaction id) and split raw chunks (11); metadata is
  `{name: "debug_data", id: "servux:debug_service", version: 1, servux}`. With the
  `debug_data` toggle on and `debug_data.permission_level` met, setup sends metadata; a
  request re-sends it, a confirm stores its raw NBT and subscribes the guest UUID like
  Servux's `confirmMetadata`, a register stores the raw NBT and the
  `services`/`Services` list and subscribes the guest (metadata is re-sent if the player was
  not registered yet), and an unregister drops the guest, its services, raw NBT and
  channel-sent mark. Every 20 server ticks subscribed permitted guests receive the
  best-effort split status compound (`id`, `servux`, `version` 1, `tps`, `mspt`, `gameTime`,
  `tick`, placed `players`, `dimension`, `raining`, `thundering`, `tickRate`,
  `millisPerTick`, `frozen`, `sprinting`, `stepping`, `dayTime`, `spawnX`, `spawnY`,
  `spawnZ`, `spawnChunkRadius`, `services`, `dimensionPlayers`, `clearWeatherTime`,
  `rainWeatherTime`, `thunderWeatherTime`, `loadedChunks`, and optional `seed` when HUD seed
  sharing and permission allow) split as type 11 chunks with the total length first (the
  split status fallback, sent alongside the vanilla debug relay below).
  - **Vanilla debug relay**: when `debug_data` is on and at least one subscriber is
    registered, an atomic relay gate turns on and the game queues encoded vanilla
    `minecraft:debug/*` payloads in the per-dimension queue (`lan/mod.rs`, cap 4,096 events
    per dimension, oldest dropped) drained to each registered, placed, permitted subscriber
    in the same dimension (no `minecraft:register` is needed for debug channels):
    `minecraft:debug/structures` (unfiltered raw structure starts: main bounding box plus
    pieces, `isStart` index 0, throttled every 20 ticks per subscriber and deduplicated by
    dimension/id/start chunk), `minecraft:debug/raids` (raid centers every raid tick; an empty
    list clears clients), `minecraft:debug/game_event` (every non-remote `post_game_event`; a
    slight extension over upstream's only-heard events), `minecraft:debug/neighbors_update`
    (`game.rs` `LevelAccess::observe_neighbor_changed`: VarLong game time + BlockPos) and
    `minecraft:debug/path` (the entity's active path each tick from `tick_own_navigation`,
    sent only for live, not done paths; each node carries its real A* `walked_distance`,
    `cost_malus`, `closed` and `f`; while the debug relay is active the pathfinder captures
    the search's open set, closed set and requested target positions into the path
    (`PathDebug`) and the relay sends those; paths computed while no subscriber was active
    keep the synthetic single target node, empty open set and single-node closed-set
    fallback; `PathType` 26 is still clamped to 25). Pure encoders also exist in
    `servux/debug.rs` for `game_event_listeners`,
    `poi_added`/`poi_removed`/`poi_ticket_count`, `village_sections`, `worldgen_attempt` and
    `game_test_add_marker`/`game_test_clear`, but they are not wired. Game-test
    markers/clear are vanilla broadcast packets rather than debug-service-gated relays and
    are not sent here; POI, brain/goal, bee/breeze/hive, `redstone_update_order` and
    `worldgen_attempt` relays remain gaps. `debug_data` is off by default.

## Fastback-style backups

For a bare `horizon-client --dedicated`, Fastback-style snapshots live in the world folder:

- **Snapshots**: `<world>/backups/<UTC-stamp>[-label].zip`, stamps `YYYY-MM-DD_HH-MM-SS` in
  UTC; manual snapshots have no label, automatic ones label `auto` (collision suffixes `-2`,
  `-3`, ...). The archive zips the world folder except `session.lock`, `backups/` and
  `*.zip.part`, refuses symbolic links, writes a `.part` file, calls `sync_all`, then renames
  it to the final name (a failed write removes the `.part`).
- **Config**: `<world>/fastback.conf` (`key=value` or `key value` lines, `#` comments):
  `enabled=true`, `interval=6h` (`30s`, `30m`, `6h`, `1d`, bare seconds; `0`/`off`/`never`
  turns periodic snapshots off), `keep=12` automatic snapshots kept (0 prunes every automatic
  snapshot; manual snapshots are never pruned). Bad values keep the default with a warning;
  unknown keys warn. A disabled config turns the module off at load.
- **Schedule**: the periodic run happens in `server_mods::tick` on elapsed game ticks; a
  snapshot saves the world first, pauses autosave (`save-off` through the server lists) while a
  worker thread zips, and restores autosave when the worker finishes. Automatic snapshots are
  pruned to `keep` after a successful run. A periodic snapshot is not started while a restore
  is pending (`auto_snapshot_due`; the worker start also guards restore-pending) because a
  restore command can run in the same tick's command prelude. When `HORIZON_SUPERVISOR` is set, periodic
  snapshots are turned off at load (the supervisor's `[backups]` schedule owns them and the
  game logs that `/backup` still works; the supervisor's schedule and API restore are
  unchanged in format, and its periodic backups skip while the shared backup lock is held
  during a live-restore reload window and are retried after it); manual commands remain
  available, including the in-game live restore in the running child process.
- **`/backup` commands** (usages level 2 except restore/delete/prune at level 4):
  `help` (`?`), `list`, `info` (`init`), `local [label]` (`create`, `now`, `full`),
  `restore <snapshot>`, `delete <snapshot>` (`remove`), `prune`. `create` saves the world,
  zips synchronously, prunes and replies with the new id, and refuses while the worker is
  busy or a restore is pending; `list` prints finished snapshot ids newest first; `info` shows
  the config and last snapshot; restore/delete accept an exact id, unique prefix or label
  (newest with that label), and completions list snapshot ids. `restore <snapshot>` is a live
  restore: it refuses while a backup is running, a restore is already pending, or the shared
  backup lock cannot be acquired (`A backup is already running; try again in a moment`),
  acquires the lock before staging/saving and holds it through stop, swap and reload until
  the new world is ready (`restore_reload_ready`), releasing it on every failure path. It
  selects the snapshot, extracts it into `<world>/backups/restores/<id>/` and validates the
  staged entries at command time before the world is saved, the safety snapshot is taken or
  the server stops (`level.dat` required, safe relative paths, symlinks and unsupported
  entries rejected; an existing extraction folder is replaced), then saves the world, takes
  a manual `pre-restore` safety snapshot (reply `Restoring '<id>' (safety snapshot
  '<safety>'); the world will reload`), stores a `RestoreRequest` and sets the dedicated
  server's stop flag. After the server stops and closes the world, `game/dedicated.rs`
  flushes the save and releases the old world's storage, and `apply_restore` swaps the files:
  re-checks the staging folder and entries, moves the live world's non-preserved top-level
  entries into a unique `<world>/backups/replaced-<UTC-stamp>[-2...]` using `move_path`
  (rename first, then recursive copy+remove rejecting symlinks), copies the staged entries
  into the world (symlinks and unsupported entries rejected, an existing destination fails),
  rolls back by removing copied entries and moving the entries back on any failure (rollback
  collects its errors, keeps the `replaced-*` directory when entries could not be put back
  and reports the details in the error), and removes the staging folder on success (a cleanup
  failure is logged as a warning). Preserved entries (never moved or replaced): `backups`,
  `session.lock`, `fastback.conf`, `carpet.conf`, `alternate-current.conf`, `config`. The
  world then reloads in the same process: before reload, `game/dedicated.rs`
  `reset_state_for_restore_reload` returns the loop state to a fresh start (default clock at
  rate 20, unfrozen unless `HORIZON_STILL`, no sprint/step, empty TPS/MSPT history;
  autosave countdown recomputed; game ticks and texture ticks reset to 0; chunk tickets,
  random-tick section state, pending level events, mod chunk tickets, mod container viewers
  and the level pass cleared). This is state, not configuration: the `server.properties`
  snapshot loaded at process start persists across the reload, so edits to it require a
  process restart. Players are disconnected by the stop and must reconnect. `delete` removes
  one archive; `prune` deletes automatic snapshots beyond `keep`.
- **Lifecycle and shared lock**: `<server_dir>/.horizon/backup.lock` is shared by a running
  game's live restore and the supervisor's periodic/API backups; `horizon-server`'s engine
  passes `HORIZON_SERVER_ROOT` to the game (`crates/horizon-server/src/engine.rs`). A bare
  dedicated server without the supervisor takes no lock. The supervisor's `Shared::back_up`
  acquires the same lock atomically (`crates/horizon-server/src/api.rs`), failing with
  `the game is restoring a backup: try again in a moment`, removes it RAII-style when done,
  and always sends `save-on` if `save-off` succeeded even when `save-all flush` or the zip
  fails. Its periodic schedule (`supervisor.rs`) checks the phase and skips without advancing
  `last` while the lock file exists and on lock-conflict races, so the snapshot is retried
  after a reload. Stale locks are removed at supervisor startup and before each spawn, and by
  a non-supervisor game's first start. The supervisor's log pump drives the phase:
  `Stopping server` moves `Running` to `Stopping` (emits `phase`); `Done (` moves `Starting`
  or `Stopping` to `Running` (`management::started` only from `Starting`; a live restore
  reload's existing Stopping/Done lines are handled and `SETUP.started` is reset so the Done
  duration is plausible). Supervisor `restore`/`restore_dimension` use the same
  rename-then-copy+remove `move_tree` fallback with rollback and scratch cleanup, and
  supervisor zip `add_dir` skips nested `backups` directories and `*.zip.part` in addition to
  `session.lock`. The worker is awaited on shutdown (up to 30 s on its channel receive, then
  joined with no timeout kill); a second backup start while one runs fails with
  "a backup is already running". The live swap relies on atomic same-filesystem renames where
  possible and copies the staged files.

## Hook points the glue uses

- **Commands**: `/carpet`, `/alternatecurrent`, `/backup`, `/counter`, `/log`, `/lifetime`,
  `/player`, `/servux` and `/speedtest` are in the players' command tree as `command_tree`
  usages (`game/native_server.rs` `command_usages`/`mark_suggestions`), their server-answered
  nodes marked `ask_server` and completed by `server_mods::complete` in the suggestions
  packet (`game/lan_actions.rs`), and run in `perform_native_command` /
  `perform_native_console_command` (`handles`, `run_guest`, `run_console`). WorldEdit's
  `//...` commands are not present. Gates: `carpetCommandPermissionLevel`/`locked` for
  `/carpet`; `commandPlayer`, `commandLog`, `commandLifeTime` and `commandSpeedTest` for
  their commands; `hopperCounters` for `/counter`; `/servux status` and `sendmeta` at
  `servux_main.permission_level_admin`, its config subcommands at level 4, and the debug
  service at `debug_data.permission_level`. `/speedtest` is player-only and also requires
  `tiscmNetworkProtocol` and the client's advertised speed-test S2C ids.
- **Rules**: `mod.rs` `publish` calls `horizon_server_mods::active::set` and
  `lan::plugin_channels::set_server_channels`; the game reads `active::get()` from the
  `LevelAccess` methods in `game.rs` (`alternate_current`, `wire_ignores_trapdoors`,
  `wire_survives_anywhere`, `fast_redstone_dust`), from `shulker_stack.rs` / `shulker_fix`
  (including the Servux `servux_stackable_shulkers`/`_count`/`_fix` fields for empty-shulker
  max, full-slot checks and merge blocking), `redstone.rs`, the item code
  (`game/commands/items.rs` `stack_max_size` and `/item modify set_count` effective max),
  the command gate (`game/commands.rs` `execute_command` for
  `opPlayerNoCheat`, and `commandSpeedTest` for `/speedtest`),
  `game/lan_actions.rs` NBT-query handling (`entity_data.nbt_query_override`/
  `nbt_query_permission_level`), `game/allays.rs` (`entity_data.fix_allay_gathering`
  bypassing `mob_griefing` for the gathering pickup gate) and the hopper path
  (`game/machines.rs` `hopper_eject` for `hopperCounters`). `game/server_mods/tiscm.rs` checks `tiscmNetworkProtocol` for the
  TISCM handshake and `/speedtest` and `syncServerMsptMetricsData` for the per-tick samples. `start` publishes
  the rules and calls `counters::init`, `loggers::init`, `lifetime::init`, `player::init`
  and `tiscm::init`; `stop` saves `alternate-current.conf`, shuts down the Fastback worker,
  saves a modified `servux.json`, clears Servux state, calls `counters::stop`,
  `loggers::stop`, `lifetime::stop`, `player::stop`, `tiscm::stop`, `active::reset()` and
  clears the server channels.
- **Lifecycle**: `game/dedicated.rs` calls `server_mods::start`
  (`props.raw.get(PROPERTY)`, world folder, view/simulation distances) after world setup in
  `run_dedicated_inner`, `server_mods::distances` for the level, `server_mods::stop` and
  `stop_network` in `run_dedicated` before checking for a live restore,
  `server_mods::start_network(&props)` after the world-ready lifecycle event, and
  `poll_in_engine_network` in the tick prelude. `run_dedicated` clears a stale restore lock on
  the first process start (`DEDICATED_STARTED`), takes the `RestoreRequest` after the world
  stops, calls `reset_state_for_restore_reload`, releases the lock on errors/exit, and
  `restore_reload_ready` releases it in
  `run_dedicated_inner` once the reloaded world is ready (before its `Done` line). The
  dedicated loop records wall times around `tick_server` (`tick_server_method`), the post-tick
  housekeeping (`scheduled_tasks`), `wait_for_next_server_tick` (`idle`) and the loop period
  (`full_tick`) for TISCM through `tiscm::record_tick_server_method`/`record_scheduled_tasks`/
  `record_idle`/`record_full_tick`.
- **Tick**: `game.rs::tick_server_shared` calls `server_mods::tick`, which ticks Fastback's
  schedule (`auto_snapshot_due` skips while a restore is pending), the loggers
  (`flush_chat`, `flush_pathfinding` every tick and the HUD loggers on
  their interval), the `/player` action packs and fake-player movement, and TISCM's per-tick
  `mspt_metrics_sample` sends and `/speedtest` sessions. `game/lan.rs` calls `servux_tick` each LAN/server tick,
  `servux_player_joined` and `loggers_player_connected` on join, and `servux_player_left`,
  `loggers_player_disconnected`, `tiscm_player_left` and
  `plugin_channels::clear_client_channels` on leave. `servux_tick` drains the dimension's
  debug relay queue and sends it to debug subscribers, and runs the 20-tick structures scan;
  the debug sources are `game/raids.rs` (raid centers), `game/sculk.rs` (game events),
  `game.rs`/`GameLevel` (`observe_neighbor_changed` neighbor updates), `mobs/nav.rs`
  (`tick_own_navigation` active paths), `lan/mod.rs` queue and `servux/debug.rs` encoders.
  TISCM `/speedtest` sessions are cleared on world stop and on player leave.
- **Plugin channels**: `lan/conn.rs` handles the configuration handshake (`c:version`,
  `c:register`, `minecraft:register` / `unregister`) and sends the server's `c:version` /
  `c:register` when it has channels; in play, `lan/hub.rs` and `game/lan_actions.rs` handle
  register/unregister and custom payloads, forwarding Servux channels to
  `servux_channels_changed`/`servux_packet` and `tiscm:network/v1` to `tiscm_packet`
  (no `minecraft:register` needed), and `game/lan.rs` is the join/leave side.
  `/servux reload`/`set` and tweaks paste changes re-publish the enabled channel list.
- **Hoppers and counters**: `game/machines.rs`'s hopper ejection path calls
  `server_mods::counters_add_items` for a wool output block when `hopperCounters` is on,
  with `server_mods::counters_now_millis` as the wall clock; `counters.rs` resets on world
  init/stop.
- **Packet counters**: `lan/conn.rs` `PlayConn::packet` calls `count_packet_in` for every
  C2S play packet; `PlayerSender::send`, `send_many` and `disconnect` call
  `count_packet_out` per recipient; play keep-alives in `PlayConn::tick`, `Verdict::Kick`
  disconnect bodies built in `conn.rs` (rate-limit/resource-pack rejection), configuration
  keep-alives in `wait_alive`, and login/configuration `Disconnect` packets sent directly are
  counted too; `lan/mod.rs` holds the process-wide counters (`take_packet_counts`,
  `reset_packet_counts`) and its `PACKETS_OUT` comment lists the counted send paths; `loggers.rs`
  reads and resets them on the HUD tick when a placed guest is subscribed to `packets`.
- **Chat logger hooks**: `game/tnt.rs` calls `tnt_primed` and `tnt_exploded`;
  `game/explosion.rs` calls `explosion_impact` (players with their push; pushed and destroyed
  entity handles with the push applied before squeezing; end crystals and dragon parts/body
  via `game/dragon.rs::explosion_hits_special`, with computed blast push vectors, crystals
  before removal, parts before hurt and the whole-dragon push when applied) and
  `explosion_done` after entities
  are hurt and before blocks are removed; `game/frames.rs` logs broken item frames/glow item
  frames at their centres with zero push, and `game/explosion.rs` logs armor stands, paintings
  and cushions likewise; projectile ticks/finishes come from `game/creatures.rs` (arrows,
  thrown items, fireballs, wither skulls, wind charges, shulker bullets, `LlamaSpit`, ...),
  `game/trident.rs` (player-thrown tridents on block hit/embed, entity hit, pickup or
  despawn) and `game/dragon.rs` (dragon fireballs); falling blocks call `falling_tick`/
  `falling_finish`; `mobs/nav.rs::create_path_to` pushes a pathfinding event through
  `lan::push_pathfinding_event` (gated by `set_pathfinding_hook`, capped at 256), drained by
  `loggers.rs::flush_pathfinding` and sent as particles through
  `lan_particles::single_particle_packet`; `mobs/nav.rs` (with `mobs/path.rs`
  `PathDebug`/`PathNode` A* fields and open/closed/target sets) also pushes
  `minecraft:debug/path` relay payloads from `tick_own_navigation`.
- **Lifetime**: `game/server_mods/lifetime.rs` holds the filters, tracked map and mobcap
  semantics. Spawns are recorded from natural spawning (`game/natural_spawning.rs`),
  spawners (`game/spawner.rs`), breeding (`game/creatures.rs::breed`,
  `game/villagers.rs::villager_birth`), `/summon` (NBT summons mark the fresh compound in
  `game/commands/data.rs::summon_with_nbt`; `/summon lightning_bolt` in `game/commands.rs`
  records `SpawnReason::Command` with type `minecraft:lightning_bolt` and its position),
  dispensers (`game/dispenser.rs`), conversions (`game/creatures.rs::convert_to`,
  `game/dispenser.rs::convert_mob`, `game/zombie_villagers.rs`, `game/lightning.rs` with
  `MobConversion`), portal travellers and vehicles (`game/nether_portal.rs` marks arrivals
  with `mark_portal_spawn`, removes old entities with `TransDimension`, and
  `remove_mob_riders` records removals for riders; `game/vehicle_teleport.rs` records the
  full vehicle tree's `TransDimension` removals/spawns; arrivals are recorded once through
  the fresh portal queue), End gateways (`game/end.rs` records `TransDimension` on send and
  the fresh descent on arrival; a same-level gateway recreates the id and ends/restarts the
  span), item/orb spawning and removal (`game.rs`), item pickups (`game.rs`), and the fresh
  entity queue: `game/persist.rs::spawn_loaded_entities` consumes the spawn-reason marker
  and calls `on_fresh_entities_loaded` for every newly loaded entity above the previous id
  (now including cushions, end eyes and the dragon; ordinary disk loads record no spawn,
  `should_record_fresh_load` distinguishes fresh-marker loads from disk loads).
  Pickups also come from `game/villagers.rs::villager_pickups` and the mob pickups (fox,
  dolphin, allay, panda, piglin, sulfur cube; generic looting equipment in
  `game/mob_looting.rs`; raid leader banner in `game/raids.rs`), all
  `MobPickup(<mob type id>)`; lightning-burnt
  items (`game/lightning.rs`) and `/damage` item destruction
  (`game/commands/world_cmds.rs`) record `Other`; the hopper/machine paths (`Hopper`), item
  merging and age timeout, and mob death/despawn tick paths (`Death`, `Despawn*`, `Other`,
  ...); lightning bolt expiry records `Other` (only command-spawned bolts are tracked);
  `restore_saved_vehicle` records `PlayerLogin` spawns and `remove_vehicle_tree_reason`
  records `PlayerLogout` removals for the full `RootVehicle` tree; the saved ender-pearl
  logout path in `lan.rs` (`take_ender_pearls`) records `PlayerLogout` removal and finishes
  the projectile trajectory; chunk unload records `Other` for every removed entity
  (`entity_chunks`), fresh-marker chunk loads record spawns, ordinary disk chunk loads record
  no spawn, tracked ids stay in memory only, and world close stops tracking and forgets
  them; `on_spawned_mob` resolves mob names (`custom_name` then `custom_name_text.plain`)
  and fresh loads/natural spawning/vehicle restore/teleport pass names. `game/levels.rs`
  `spawn_counts_for` also feeds the `mobcaps` HUD logger.
- **Player actions**: `game/lan_actions.rs` routes guest attack/kill/death/boarding and
  post-tick hooks, runs guest-context `use` (`GuestUse::Entity`/`OnBlock`/`Item` with
  `forced_hit`, `guest_use_sounds`/`guest_boarded`, guest inventory consumption), detects
  fake guests (`server_mods::player::is_fake`) in
  `guest_server_tick` so a fake skips its own travel while its vehicle still ticks, and
  forwards `MotionWorld` events for real and fake guest turns through
  `forward_guest_motion_events` (called from `leave_guest`); `player::tick` drives action
  packs (staged mining with per-tick destroy-progress events, `use`/`attack` attempt ordering
  and retries), `MotionWorld` movement,
  the post-motion `in_wall` check calling `server_hazards_tick(in_wall)`,
  `fake_player_after_tick` and `hub.set_listed`; the persistent using pose lives in
  `GuestPlay.using` (ticked by `tick_guests`, reported through living flags) and is released
  on inactive/done/retry/stop/replace/kill/remove; `game/lan.rs` owns the play-state maps
  `shadow` moves, and `shadow` also remaps `commands`, `level_teleports`, `teleport_notes`,
  `server_trips`, quiet command batches, stabbed spear history and active/parked
  `last_hurt_by_player`/`love_cause`, clears guest replay/changes prediction state and
  command feedback to the current connection; `lan/guest.rs` carries `Guest.listed` and
  `lan/hub.rs` adds `set_listed`/`remove`.
- **Backups live restore**: `/backup restore` in `game/server_mods/backups.rs` acquires the
  shared backup lock before staging/saving, extracts and validates the snapshot, saves the
  world, takes the `pre-restore` snapshot, stores a `RestoreRequest` and sets
  `lists.stop = true`. `game/dedicated.rs::run_dedicated` loops after
  `run_dedicated_inner` returns: after `server_mods::stop`/`stop_network` it logs the
  restore, aborts terrain generation, flushes the save, releases `session_lock`, clears
  levels/entities/trips/teleports, resets the loop state with `reset_state_for_restore_reload`
  (clock, autosave countdown, tick counters, chunk tickets, random-tick sections, level
  events, mod chunk tickets, mod container viewers, level pass) and calls `backups::apply_restore`
  (move live entries to `replaced-<stamp>` with rename-then-copy fallback, copy staged
  entries, roll back on error with collected errors and preserved `replaced-*`, remove
  staging), then loops to reload the world in the same process; `SETUP` is cloned for the
  reload and `restore_reload_ready` releases the lock once the new world is ready; the
  console stdin reader is one process-wide thread (`CONSOLE_TX` / `CONSOLE_STARTED`) routing
  lines to the current world's receiver.
- **TISCM protocol**: `game/server_mods/tiscm.rs` handles `tiscm:network/v1` payloads while
  `tiscmNetworkProtocol` is on (handshake `hello`/`supported_c2s_packets`, `/speedtest`
  download/upload/ping/abort sessions, per-player
  supported-S2C sets in `horizon_server_mods::tiscm::TiscmClients`), and `tiscm::tick`
  ticks speed-test sessions and
  sends the four `mspt_metrics_sample` payloads (`tick_server_method`, `scheduled_tasks`,
  `idle`, `full_tick`) each unpaused server tick while `syncServerMsptMetricsData` is on
  (using the timings recorded by the dedicated loop, one tick behind); outbound framing in
  `lan/conn.rs` keeps TISCM speed-test payloads uncompressed
  (`is_tiscm_speed_test_payload` + `horizon_protocol::frame::uncompressed_contents`);
  `game/server_mods/mod.rs` initialises, ticks and stops it, and `game/lan.rs` clears a
  player's set and speed-test session on leave.
- **Wire turbo**: `horizon-world/src/level/redstone.rs` `wire_update_power` calls
  `update_surrounding_redstone` from `wire_turbo.rs` before Alternate Current's early return.
- **RCON and query**: `game/server_mods/network.rs` serves the RCON and GS4 query protocols in
  the game itself for a bare `horizon-client --dedicated`, from `server.properties`'
  `enable-rcon` / `enable-query` keys (request/reply channels polled on the server thread),
  with the same protocol and vanilla warning texts as the supervisor. When `horizon-server`
  launches the game it sets `HORIZON_SUPERVISOR=1` and `HORIZON_SERVER_ROOT=<server folder>`
  (`crates/horizon-server/src/engine.rs`), so the game's listeners stay off, the supervisor
  keeps serving both itself (`crates/horizon-server/src/{rcon,query}.rs`, started in
  `supervisor.rs`), Fastback's periodic schedule is off, and the shared backup lock resolves
  under the server folder.

## Remaining gaps

- **Servux**: the debug service's vanilla `minecraft:debug/*` relay still does not cover
  POI, brain/goal, bee/breeze/hive, `worldgen_attempt` or `redstone_update_order` (encoders
  for `game_event_listeners`, POI, `village_sections`, `worldgen_attempt` and game-test
  markers exist but are not wired; game-test markers/clear and `redstone_update_order` are
  active vanilla broadcasts, not debug-service gated). `minecraft:debug/game_event` relays
  every non-remote event (a slight extension over upstream's only-heard events); the
  `minecraft:debug/path` relay now carries real node A* fields and (for paths found while
  the relay was active) real open/closed/target sets; paths found earlier or while no
  subscriber was active keep the synthetic fallback; the split status fallback
  remains along with the relay, and `debug_data` is off by default. HUD `mob_caps` is sent
  only for the level in place when spawn counts are known; MiniHUD 0.35.2 has no HUD
  data-logger type 7/8 handling and no TIS MSPT integration (TPS/MSPT/mobcaps reach it via
  the Carpet tab-list footer; newer MiniHUD LTS supports type 7/8). `schematic` and `JSON`
  file transfers are unsupported (logged, no NBT attempt); direct and file-transfer pastes
  require the guest to be creative; `Litematic-Transmit*` allows one session per player and
  ignores a duplicate `SliceKey`. The periodic tweaks sync is a Horizon extension vs
  upstream's dirty-only resend; the `stackable_shulker`/fix fields match Servux 0.6.3/LTS
  behaviour layered on the 0.6.1 base (literal 0.6.1 lacks them). `nbt_query_override` uses
  Servux's numeric-permission approximation; `fix_allay_gathering` covers only the allay
  gathering pickup gate, not a full item-damage mixin. Entity/tweaks paste follows the
  documented schema because Servux 0.6.1's Java handlers comment paste out.
- **Carpet `/player`**: a continuous `attack` hits entity targets, a deliberate deviation
  from Carpet 1.4.169's `!action.isContinuous` skip; `/player spawn in <dimension>` is in
  the command tree alongside the gamemode/position forms (the dimension node is marked
  `ask_server`). Entity and block use/attack raycasts both use the block reach (4.5 survival,
  5.0 creative) rather than the guest's entity-interaction-range attribute; `/player drop`
  accepts slots 36..=39 in the parser but drops nothing for them, and `/player turn` wraps
  yaw modulo 360 (a negative sum can remain negative). Spawn dimension resolution covers only
  `overworld`, `the_nether` and `the_end` (plus `nether`/`end` shorthands).
- **Lifetime tracker**: only the hooked paths are recorded; some player item-pickup reasons
  are always `Other`, natural/channelled lightning bolts are not tracked (only
  `/summon lightning_bolt`), ordinary disk chunk loads record no spawn (only fresh-marker
  loads via `should_record_fresh_load`), chunk unload records `Other` (TIS has no
  chunk-unload reason), and tracked ids live in memory only so reloaded entities start
  untracked. Selector `limit`/`sort` are validated then ignored for per-entity matching like
  TIS's `EntityFilter`; closing the world stops tracking and forgets live tracked entries.
- **Loggers**: `packets` counts only packets on the listed paths (`PlayConn::packet`,
  `PlayerSender`, play/config keep-alives, `Verdict::Kick` bodies and direct
  login/configuration disconnects), so packets built outside them are not counted; Horizon
  caps pending chat lines (1,024), pathfinding events (64 in the logger, 256 in the LAN
  queue), trajectory points (2,048) and live trajectory entries (4,096) where Carpet 1.4.169
  is unbounded. `projectiles` includes `LlamaSpit` (a phase-4 extension over Carpet
  1.4.169); `explosions` now covers end crystals and dragon parts/body plus whole-dragon
  push.
- **Backups**: live restore disconnects players and reloads the world in the same process
  with `reset_state_for_restore_reload` (fresh clock/tick counters/caches; players reconnect);
  the `server.properties` snapshot loaded at process start persists across the reload, so
  edits require a process restart. The swap uses same-filesystem renames where possible and
  copies staged files, with copy fallback for moves; the worker shutdown waits up to 30 s on
  its channel receive then joins with no timeout kill; `delete`/`prune` only remove snapshot
  files; under `HORIZON_SUPERVISOR` the game's Fastback periodic schedule stays off (the
  supervisor owns periodic backups in its own format and API restore is unchanged) and
  supervisor periodic backups skip the live-restore reload window and retry after it.
- **Carpet**: only the rules listed here are implemented; other Carpet rules and Scarpet are
  absent. WorldEdit, Axiom and Distant Horizons are excluded (and `status` is not in the tree).
- **TISCM**: the TIS client mod is not loaded in the Java host, so the F3+ALT MSPT chart
  still requires a TIS client; the server sends measured `tick_server_method`,
  `scheduled_tasks`, `idle` and `full_tick` samples on the dedicated loop (one tick behind)
  and falls back elsewhere to the clock's average for `tick_server_method`/`full_tick`, `0`
  for `idle` and `max(full - method - idle, 0)` for `scheduled_tasks`; server-side speed-test
  download payloads skip compression (upload-side skip still depends on the TIS client).

## Testing

Test counts in the tree as of 2026-12-26 (unit and integration tests kept with the mods'
code):

- `crates/horizon-server-mods`: 406 tests in the tree: 385 library tests plus 21 in
  `tests/shulker_fix.rs`. The 385 library tests: `backups` 33, `loggers` 30,
  `tis_lifetime` 53, `player_actions` 59, `servux` 128 (`convert` 3, `debug` 19,
  `entity_data` 13, `litematic` 28, `litematics` 10, `nbt` 11, `paste` 10, `protocol` 18,
  `structures` 10, `transmit` 6), `tiscm` 21, `carpet` 19, `counters` 18, `query` 12,
  `rcon` 6, `alternate_current` 4 and `messenger` 2. None ignored. The phase-4 run before
  the phase-5 additions passed 404 (383 library + 21); the phase-5 minimal run (2026-12-26
  18:45-18:46 EET = 19:45-19:46 MSK) and the phase-5 full run (2026-12-27 01:25-01:26 EET =
  02:25-02:26 MSK; 2026-12-26 23:25-23:26 UTC) both passed 406 (385 library + 21
  `tests/shulker_fix.rs`), 0 failed, 0 ignored (phase 5 adds 2 `player_actions` tests; the
  other phase-5 test changes edited existing tests).
- Game glue: `horizon-client` `game/server_mods` has 89 tests in the tree (`backups.rs` 21,
  `commands.rs` 4, `counters.rs` 3, `lifetime.rs` 10, `loggers.rs` 13, `mod.rs` 3,
  `player.rs` 9, `servux.rs` 21, `text.rs` 1, `tiscm.rs` 4; `network.rs` 0), 0 ignored.
  The phase-5 full run (2026-12-27; see Status) compiled and ran this target:
  `game::server_mods::` 89 passed, 0 failed, 0 ignored (1153 filtered out). The same run's
  other `horizon-client` filters all had 0 failed: `game::lan_actions::` 14 passed,
  `game::commands::items::tests::` 8, `game::levels::tests::` 3, `game::machines::` 20
  passed + 1 ignored, `game::explosion::tests::` 12, `game::dragon::tests::` 37 passed + 1
  ignored, `game::creatures::` 16 passed + 2 ignored, `game::dedicated::` 12 passed + 1
  ignored, `game::persist::` 14 passed + 1 ignored, `game::raids::tests::` 1,
  `game::sculk::tests::` 4, `game::lan::` 8 passed + 5 ignored. (The phase-4 attempt had
  stopped on a concurrent `game/java_host.rs` edit, fixed since; the earlier phase-3 run
  had 69 then-current tests.)
- `horizon-client-lib`: the phase-4 filtered runs passed 267 with 1 failed and 2 ignored
  in `lan::` (the single failure, `lan::tests::pathfinding_event_queue_is_capped_and_gated`,
  was a wrong phase-4 test assertion fixed in phase 5), `crafting::tests` 20 passed + 1
  ignored (`crafting::tests::cook_cost`), `stations::tests::` 9, `shulker_stack::tests::`
  6, `item_sync::tests::` 14 passed + 2 ignored, `mobs::nav::` 6, `entities::merge_tests`
  8. Phase 5 adds one `lan::conn` test, two `mobs::nav` tests (`mobs::nav::` 8 total) and
  three `mobs::path` tests (11 total); `horizon-protocol` `frame::tests` has 6 (one new)
  and passed 6/6 in the phase-5 minimal and full runs. `lan/plugin_channels.rs` has 5 tests;
  `lan/hub.rs` and its submodules have 29 tests (`lan::hub::tests` filter runs 25 passed
  with 1 pre-existing ignored `lan::hub::tests::requeue_cost`; `hub.rs` itself has 19
  tests). The phase-5 full run (2026-12-27; see Status) passed: `lan::` 269 passed, 0
  failed, 2 ignored (1837 filtered; confirms the fixed assertion and new `lan::conn` test),
  `crafting::tests` 20 passed + 1 ignored, `stations::tests::` 9, `shulker_stack::tests::`
  6, `item_sync::tests::` 14 passed + 2 ignored, `mobs::nav::` 8, `mobs::path::` 11,
  `mobs::villager_brain::` 4 passed + 5 ignored, `mobs::turtle::` 7, `entities::merge_tests`
  8.
- `horizon-server`: 162 tests passed on Linux in the phase-4 run (`api.rs` 13, `backup.rs`
  6, `supervisor.rs` 9, `engine.rs` 15, etc.; the Windows-only
  `service::windows_task_installs_without_elevation` is `cfg(windows)` + ignored and is
  not counted on Linux); the phase-5 full run re-confirmed 162 passed, 0 failed, 0 ignored
  (10.03 s test time). This includes the 3 `reference::*` snapshot tests; regenerate
  `docs/api/server-reference.md` only with `HORIZON_WRITE_DOCS=1 cargo test -p
  horizon-server reference` (never set on normal verification runs).
- `horizon-world`: `level::tests::` 104 tests, which include the 5 new
  `wire_turbo_tests.rs` tests (and the existing Alternate Current, dust/trapdoor and related
  level tests). Neither phase 4 nor phase 5 edited `horizon-world`, so these 104 were not
  re-run; they were verified in phase 1 (the earlier 2026-12-25 verification entry).
- This archived tree has no Fabric oracle or mod jars. The in-game checks on a copy of the
  user's world and the Fabric oracle comparisons in the status log below are historical (from
  the earlier phase) and cannot be rerun here.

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
- 2026-12-24 (corrective): an audit of the tree found that the layout once listed modules that
  are not in the tree and were never integrated (WorldEdit, schematic, litematica, Servux,
  Distant Horizons, Axiom, backups, Carpet counters/player actions/loggers, TIS lifetime,
  status). The layout above now lists what exists; the dated entries stay as history. Also
  corrected: `fastRedstoneDust` and `clientShulkerSync` are accepted and saved but have no
  effect yet, and `viewDistance`/`simulationDistance` override `server.properties` only when
  the rule is 2 or more.
- 2026-12-24: added `horizon-server-mods::{rcon,query}` (the in-engine RCON and GS4 query
  protocols, std only, no dependencies; ports of the supervisor's tested protocol code; 6 rcon
  + 12 query tests added) and the in-engine listener glue for a bare
  `horizon-client --dedicated` (`game/server_mods/network.rs`, started and polled from
  `game/dedicated.rs`). `horizon-server` sets `HORIZON_SUPERVISOR=1` when it launches the game
  (`crates/horizon-server/src/engine.rs`), so the supervisor keeps serving RCON and query itself
  (`rcon.rs`, `query.rs`, started in `supervisor.rs`). ShulkerFix `clientShulkerSync` was wired
  into the item network path (`shulker_stack.rs`, `lan/guest.rs`, `item_sync.rs`), so an empty
  shulker box stack over the limit of 1 crosses the network with the rule's max stack size and
  ShulkerFix's fake marker, and a peer with the rule on strips them and clamps the count again.
  Docs (`docs/server-mods.md`, `docs/server.md`) corrected to match.
- 2026-12-24 (verification): `cargo test -p horizon-server-mods --lib --tests`: 55 passed
  (34 lib incl. 6 rcon + 12 query, 21 integration). `cargo check --profile fast -p
  horizon-client` and `-p horizon-server`: passed. `horizon-server` tests: `engine::tests::`
  14 passed (incl. the `HORIZON_SUPERVISOR` test), `config::tests::` 11 passed (incl. the
  template render test). `horizon-client --lib game::server_mods::`: 6 passed.
  `horizon-client-lib --lib`: `shulker_stack::` 4 passed, `item_sync::` 14 passed / 2
  ignored (both pre-existing). rustfmt clean on the new modules; the pre-existing test
  formatting drift in `horizon-server/src/{engine,config}.rs` was left untouched.
- 2026-12-25: implemented the remaining server modules and glue. New pure modules:
  `counters`, `loggers`, `player_actions`, `backups`, `tis_lifetime`, `servux`
  (`protocol`, `nbt`, `structures`, `entity_data`, `litematics`); `carpet` gained the new
  Carpet/TIS rules (`hopperCounters`, `allowSpawningOfflinePlayers`,
  `allowListingFakePlayers`, `defaultLoggers`, `commandLifeTime`,
  `lifeTimeTrackerConsidersMobcap`, `HUDLoggerUpdateInterval`), TIS `SettingsMigration` and
  disabled-rule notes; `horizon-world` gained `redstone/wire_turbo.rs` (`fastRedstoneDust`),
  called from `wire_update_power` before Alternate Current and experimental. Game glue:
  `game/server_mods/{backups,counters,loggers,lifetime,player,servux}.rs`, commands
  (`/player`, `/log`, `/counter`, `/lifetime`, `/backup`, plus the existing `/carpet` and
  `/alternatecurrent`), tick and join/leave hooks, hopper counter hook, `opPlayerNoCheat`
  command gate, lifetime spawn/removal hooks and `lan/plugin_channels.rs` with the Fabric
  `c:version`/`c:register` handshake and vanilla register/unregister lists. `fastback`'s
  periodic schedule is off under `HORIZON_SUPERVISOR`. Docs (`docs/server-mods.md`,
  `docs/server.md`) updated.
- 2026-12-25 (verification):
  - `cargo test -p horizon-server-mods --lib --tests`: 278 passed (257 library +
    21 `tests/shulker_fix.rs`).
  - `cargo test --profile fast -p horizon-world --lib level::tests::`: 104 passed
    (including the 5 `wire_turbo_tests.rs` tests).
  - `cargo check --profile fast -p horizon-client -p horizon-server`: passed (exit 0, no
    errors; the only warnings are pre-existing ones in `mobs/tame.rs`,
    `game/remote_mob_data.rs`, `game.rs` plus the 5 manifest `[lints]` warnings).
  - `cargo test --profile fast -p horizon-client --lib game::server_mods::`: 36 passed,
    0 failed.
  - `cargo test --profile fast -p horizon-client-lib --lib lan::plugin_channels::tests`:
    5 passed, 0 failed.
  - Rustfmt applied to the new modules; pre-existing formatting drift in untouched
    existing files left alone.
- 2026-12-25 (phase 2): completed the remaining server-mods behaviour and glue. Pure
  additions: `horizon-server-mods/src/servux/{debug,litematic,paste}.rs` (debug-service
  codec, `.litematic` parser and placement planner, paste-upload parsing); the Servux
  surface grew to six channels and full config (including `servux_main`); `backups` gained
  the live-restore validation and `pre-restore` constants. Game glue updated in
  `game/server_mods/{backups,commands,loggers,lifetime,player,servux}.rs` and
  `game/dedicated.rs` (live-restore loop, cloned `SETUP`, single console reader),
  `game/persist.rs` (fresh-entity spawn-reason markers), `game/lan.rs` /
  `game/lan_actions.rs` (channel routing, fake-player ticks, joins/leaves),
  `game/lan_particles.rs`, `lan/{mod,conn,guest,hub}.rs` (packet counters, pathfinding
  queue, `Guest.listed`, `set_listed`/`remove`) and the game hook call sites for spawns,
  removals, conversions, portals, pickups, TNT, projectiles, falling blocks, explosions
  and pathfinding. Docs (`docs/server-mods.md`) updated.
  - Verification (all fast-profile cargo runs used
    `CARGO_TARGET_DIR=/home/carl/horizon-1.21.5-data/target`,
    `RUST_MIN_STACK=268435456`, `CARGO_INCREMENTAL=0`, one builder at a time; battery
    32-43% (heavy runs >=20%), disk 2 GB free throughout (>=1.2 GB guard)):
    - `cargo test -p horizon-server-mods --lib --tests --no-fail-fast`: 332 passed,
      0 failed (311 library tests + 21 in `tests/shulker_fix.rs`; default dev profile as
      in phase 1).
    - `cargo check --profile fast -p horizon-client -p horizon-server`: exit 0. Only
      pre-existing warnings: the 5 manifest `[lints]` warnings (`horizon-server-mods`,
      `horizon-bench`, `horizon-prepare`, `amethyst-shell`, `horizon-theme`) and 3 code
      warnings (`crates/horizon-client/src/mobs/tame.rs:588` dead_code
      `valid_player_target`, `crates/horizon-client/src/game.rs:3549` private_interfaces
      `CameraType`, `crates/horizon-client/src/game/remote_mob_data.rs:19` dead_code
      `apply`); no new server-mods warnings (the temporary `servux.rs` `get_setting`
      dead_code warning was fixed with `#[cfg(test)]`).
    - `cargo test --profile fast -p horizon-client --lib game::server_mods::`: 55 passed,
      0 failed, 0 ignored (`backups` 13, `commands` 3, `counters` 3, `lifetime` 8,
      `loggers` 7, root `game::server_mods::tests` 2, `player` 8, `servux` 10,
      `text` 1; phase 1 had 36: loggers +4, backups +5, lifetime +3, servux +6, player
      +1 net, the rest unchanged).
    - `cargo test --profile fast -p horizon-client-lib --lib lan::plugin_channels::tests`:
      5 passed, 0 failed.
    - `cargo test --profile fast -p horizon-client-lib --lib lan::hub::tests`: 25 passed,
      0 failed, 1 ignored (`lan::hub::tests::requeue_cost`, pre-existing ignored test).
    - `horizon-world` `level::tests::` 104 was not re-run in phase 2 (phase 2 did not
      edit `horizon-world`); it was verified in phase 1 (earlier 2026-12-25 entry).
- 2026-12-25 (phase 3): completed the phase-3 server-mods behaviour. Servux phase 3:
  `Recipe::Special` encodes all 12 vanilla 1.21.5 `CustomRecipe.Serializer` specials and
  `crafting_transmute` in the recipe manager (loader parses `crafting_special_armordye`,
  `crafting_special_mapcloning` and `crafting_special_tippedarrow` into
  `Special::ArmorDye`/`MapCloning`/`TippedArrow`); HUD metadata announces `version` 1 for
  MiniHUD 0.35.2 with lowercase `Loggers` keys and case-insensitive type-8 request keys;
  `Litematic-TransmitStart`/`Data`/`End`/`Cancel` file-transfer sessions (`transmit.rs`)
  reassemble slices, gzip-decompress/parse standard named NBT and run placement; paste
  accepts `Schematics`/`ReplaceMode`/numeric mirror and rotation aliases with the creative
  gate; litematic entities keep exact transformed `f64` positions; block-entity paste
  creates a missing default block entity; entity paste matches UUID before id/pos; tweaks
  paste logs unknown fields and applies `false`; the debug service uses
  `debug_data.permission_level`, metadata name `debug_data`, stores raw NBT/services and
  sends the enriched status compound. `/player` gained staged Carpet mining with
  `blockHitDelay`/crack stages/instamine/inactive abort, the use/attack attempt ordering and
  retry, `in_wall` suffocation, shared motion-event/sound forwarding for real and fake guest
  turns, self-shadow state/command-feedback remapping, and continuous attacks hitting entity
  targets (a deliberate deviation from Carpet 1.4.169). Lifetime tracker gained fox/dolphin/
  allay/panda/piglin/sulfur-cube/looting/raid-banner pickups, riders and full `RootVehicle`
  trees, `/summon lightning_bolt`, chunk-unload `Other` removals, the `/damage` item hook,
  mob-name resolution, `limit`/`sort` validation and tracked-map clearing on
  start/restart. Loggers gained compact MiniHUD `mobcaps`, every projectile kind except
  `LlamaSpit` plus tridents and dragon fireballs, explosion logging of destroyed
  items/orbs/boats/carts and broken decoration entities with duplicate grouping, packet
  counter coverage for keep-alives/kick bodies/direct login/configuration disconnects, and
  cap tests. Backups share `<server>/.horizon/backup.lock` via `HORIZON_SERVER_ROOT` between
  the game and supervisor, with supervisor `Stopping server`/`Done` phase handling across a
  live reload, periodic backup skip/retry, the `save-on` fix, rename-then-copy+remove
  fallback with rollback error reporting, nested `backups`/`*.zip.part` skips, manual create
  busy guard and stale-lock cleanup. Carpet TIS Addition gained `tiscmNetworkProtocol` and
  `syncServerMsptMetricsData`, the `tiscm:network/v1` handshake and per-tick MSPT sample
  sync, and the TISCM protocol warning. Docs (`docs/server-mods.md`, regenerated
  `docs/api/server-reference.md`) updated.
  - Verification (all fast-profile cargo runs used
    `CARGO_TARGET_DIR=/home/carl/horizon-1.21.5-data/target`,
    `RUST_MIN_STACK=268435456`, `CARGO_INCREMENTAL=0`, one builder at a time, serialized
    with `/tmp/opencode/cargo-build.lock`; battery 40-61% (heavy runs >=20%), disk 1.3-1.8
    GB free throughout (>=1.2 GB guard)):
    - `cargo test --profile fast -p horizon-server-mods --lib --tests --no-fail-fast`:
      363 passed, 0 failed, 0 ignored (342 library tests + 21 in `tests/shulker_fix.rs`).
    - `cargo check --profile fast -p horizon-client -p horizon-server`: exit 0 after an
      external concurrent Trader edit settled; no new phase-3/server-mods warnings.
      Remaining warnings: pre-existing 5 manifest `[lints]` warnings
      (`horizon-server-mods`, `horizon-bench`, `horizon-prepare`, `amethyst-shell`,
      `horizon-theme`) and 3 pre-existing code warnings (`mobs/tame.rs:588`
      `valid_player_target`, `game.rs:3549` `CameraType`,
      `game/remote_mob_data.rs:19` `apply`), plus 3 unrelated unreachable-pattern warnings
      in `crates/horizon-client-render/src/options_ui.rs` from concurrent other-architect
      edits (not phase 3).
    - `cargo test --profile fast -p horizon-client --lib --no-fail-fast
      game::server_mods::`: 69 passed, 0 failed, 0 ignored (1141 filtered).
    - `cargo test --profile fast -p horizon-server --no-fail-fast`: 162 passed, 0 failed,
      0 ignored (Linux; includes reference snapshot tests; `docs/api/server-reference.md`
      regenerated).
    - `cargo test --profile fast -p horizon-client-lib --lib crafting::tests
      --no-fail-fast`: 19 passed, 0 failed, 1 ignored (`crafting::tests::cook_cost`).
    - `cargo test --profile fast -p horizon-client-lib --lib lan::plugin_channels::tests`:
      5 passed.
    - `cargo test --profile fast -p horizon-client-lib --lib lan::hub::tests`: 25 passed,
      0 failed, 1 ignored (`lan::hub::tests::requeue_cost`).
    - `horizon-world` `level::tests::` 104 was not re-run in phase 3 (phase 3 did not edit
      `horizon-world`); it was verified in phase 1 (earlier 2026-12-25 entry).
- 2026-12-25 (phase 4): completed the phase-4 server-mods behaviour. Servux: the recipe
  manager encodes station recipes (`minecraft:stonecutting`, `minecraft:smithing_transform`,
  `minecraft:smithing_trim`), emits shaped `show_notification: Byte(0)` only when false,
  sorts all recipe entries globally by `registration_key` and the crafting loader parses
  `show_notification`; entity_data gains `nbt_query_override`/`nbt_query_permission_level`
  (wired into `game/lan_actions.rs` tag-query handling) and `fix_allay_gathering` (allay
  gathering pickup gate in `game/allays.rs`); tweaks_data gains `stackable_shulkers_fix`
  with server-side empty-shulker stacking and hopper/container blocking in `ActiveRules`/
  `shulker_stack.rs`/`/item modify set_count`, count range 1..99, `update_interval` setting
  range 40..1200, metadata name `"tweaks_data"`, 41 settings; litematic paste parses
  `PasteLayerBehavior`/`RenderLayerRange`/`SubRegions`, replace semantics
  NONE/WITH_NON_AIR/ALL, parser fixes (signed sizes, `structure_void`, tile/entity wrappers,
  pending ticks), full block-state transforms with `fix_rail_rotations` (default true),
  `fix_stairs_mirror` (default true) and `fix_chest_mirror` (default true); non-litematic
  transfers convert `vanilla_nbt`/Sponge v2/v3 through `servux/convert.rs` and warn on
  `schematic`/`JSON`; the debug service adds `MetadataConfirm` subscription, split status
  fallback and vanilla `minecraft:debug/*` relay (`structures`, `raids`, `game_event`,
  `neighbors_update`, `path`) with a 4,096 per-dimension queue, plus unwired pure encoders;
  MiniHUD 0.35.2 notes (no type 7/8, no TIS MSPT; version 1 HUD metadata) preserved.
  `/player` fake `use` runs in guest context via `as_guest` (entity/block raycast, item use,
  main then off-hand, `GuestUse` + `forced_hit`, guest inventory, persistent `GuestPlay.using`
  pose and release hooks), mining sends destroy-progress 2020/2019 events every tick with an
  `ActionPack::mining_ticks` counter, shadow retargets `server_trips`, quiet command batches,
  stabbed spear history and `last_hurt_by_player`/`love_cause` and clears guest prediction
  state; the continuous-attack deviation, `remove_done`/retry edge and spawn-in-dimension
  tree note remain. Lifetime records fresh-marker chunk loads via `should_record_fresh_load`,
  leaves ordinary disk loads untracked, and hooks the saved ender-pearl logout path in
  `lan.rs::take_ender_pearls` (`PlayerLogout` + trajectory finish); player item-pickup
  `Other` stays a TIS-parity limitation. Loggers: `projectiles` includes `LlamaSpit`;
  `explosions` logs end crystals destroyed by blasts plus dragon parts/body
  (`minecraft:ender_dragon`) and whole-dragon push vectors before removal/hurt. Backups:
  live restore cleanup calls `Game::reset_state_for_restore_reload` (fresh clock/autosave/
  tick counters/tickets/random-tick sections/level events/mod chunk tickets/container viewers/
  level pass; `server.properties` snapshot persists across reload), automatic snapshots skip
  while restore is pending (`auto_snapshot_due`, worker start guard). TISCM: new
  `commandSpeedTest`/`speedTestCommandMaxTestSize` rules and `/speedtest` (download/upload/
  ping/abort with TISCM wire payloads and session handling), measured `tick_server_method`/
  `full_tick` MSPT samples on the dedicated loop (one tick behind; clock-average fallback
  elsewhere); speed-test packets are no longer ignored and the old speed-test-ignored
  wording is removed. Docs (`docs/server-mods.md`) updated.
  - Verification (2026-12-25/26): `cargo test --profile fast -p horizon-server-mods --lib
    --tests --no-fail-fast`: 404 passed, 0 failed, 0 ignored (383 library + 21
    `tests/shulker_fix.rs`). `cargo check --profile fast -p horizon-client -p
    horizon-server`: exit 0 (56.6 s) once the concurrent `game/java_host.rs` edit settled;
    only the 5 pre-existing manifest `[lints]` warnings and 3 pre-existing code warnings
    (`mobs/tame.rs` `valid_player_target`, `game.rs` `camera_rotation_joml`/`CameraType`,
    `game/remote_mob_data.rs` `apply`), no server-mods code warnings. `cargo test --profile
    fast -p horizon-server --no-fail-fast`: 162 passed, 0 failed, 0 ignored. `horizon-client-lib`
    filtered runs: `lan::` 267 passed / 1 failed / 2 ignored (the failure
    `lan::tests::pathfinding_event_queue_is_capped_and_gated` was a wrong assertion in a
    new phase-4 test, fixed in phase 5), `crafting::tests` 20 passed + 1 ignored,
    `stations::tests::` 9 passed, `shulker_stack::tests::` 6 passed, `item_sync::tests::`
    14 passed + 2 ignored, `mobs::nav::` 6 passed, `entities::merge_tests` 8 passed. The
    `horizon-client` `game::*` filtered runs did not compile during phase 4 because of the
    concurrent `game/java_host.rs` `JavaRecipe` edit (fixed by its owner afterwards); they
    remain pending.
- 2026-12-26 (phase 5): closed the remaining light-audit server-mods gaps and prepared the
  final verification. Carpet `/player`: `Action::retry` refuses finished actions and the
  attack-success Use retry gates on `ActionPack::retry`, closing the `remove_done`/retry
  edge, with new `player_actions` tests. Servux debug path: `PathNode` carries the A*
  `walked_distance`/`cost_malus`/`closed`/`f`; `PathDebug` captures the open/closed sets and
  target positions while the relay is active and the relay sends them (synthetic fallback
  otherwise); `Path::same_as` compares only x/y/z/kind, and `PathNode::same_node` keeps the
  mob brains' door-cooldown and same-path checks position/kind-only (the derived `PartialEq`
  now includes the A* fields); the `servux.rs` module doc was corrected. TISCM:
  `scheduled_tasks` and `idle` are measured on the dedicated loop and sent with
  `tick_server_method`/`full_tick` (`MsptTimings::samples` returns four entries, with the
  chart decomposition as fallback); server-sent speed-test download payloads bypass compression
  (`frame::uncompressed_contents` + `lan/conn.rs` prefix/size detection). Fixed
  the phase-4 `lan::tests::pathfinding_event_queue_is_capped_and_gated` assertion. Backups:
  manual create clears `last_snapshot` when pruning removes it (`remember_created_snapshot`).
  Docs (`docs/server-mods.md`) updated, including newly documented `/player` reach, drop
  slot and turn limits.
  - Verification (phase 5, 2026-12-26 18:45-18:46 EET = 19:45-19:46 MSK; the preserved
    summary timestamps use the machine's MSK +03:00 clock): the bounded driver
    `.local/phase5-final-verify.sh` (also `/tmp/opencode/phase5-final-verify.sh`)
    `minimal` ran once and PASSED: `RUN_DIR=/tmp/opencode/phase5-final/20261226-194525-178328`,
    `AGGREGATE_RC=0`, battery 90% Charging, disk_free_kb 37564304 -> 37558996.
    - `check` (`cargo check --profile fast -p horizon-client -p horizon-server`): OK, rc 0,
      42 s; only the 5 pre-existing manifest `[lints]` warnings and 3 pre-existing code
      warnings (`mobs/tame.rs` `valid_player_target`, `game.rs`
      `camera_rotation_joml`/`CameraType`, `game/remote_mob_data.rs` `apply`), no
      server-mods code warnings, no errors.
    - `protocol-frame` (`cargo test --profile fast -p horizon-protocol --lib --no-fail-fast
      frame::tests`): OK, 6 passed, 0 failed, 0 ignored (216 filtered out).
    - `server-mods` (`cargo test --profile fast -p horizon-server-mods --lib --tests
      --no-fail-fast`): OK, 385 library + 21 `tests/shulker_fix.rs` = 406 passed, 0 failed,
      0 ignored.
    The `full` run was then attempted with `STEP_TIMEOUT_TEST=300 MAX_TOTAL_SECONDS=1800`
    but DID NOT START: after minimal, the battery dropped from 90% to 89% and then 25%
    (still `Charging`) while the waiter waited for >= 90%; the full script never launched,
    no RUN_DIR was created and no step ran (recorded as not started / gate-closed, not as a
    pass or failure). The battery waiter was stopped; the last battery reading before the
    stop was 20% Charging. The 2026-12-26 reboot cleared `/tmp` (including the original
    `RUN_DIR` logs); the exact summary is preserved in
    `.local/phase5-minimal-verify-result.md`, and the `/tmp/opencode` copies of the
    verification script and handoff were re-synced afterwards. (The later shared-queue
    `full` run passed; see below.)
    Phase 5 adds 2 `horizon-server-mods` tests, 2 `game/server_mods` tests, 1 `horizon-protocol`
    `frame` test, 2 `mobs::nav` tests, 3 `mobs::path` tests and 1 `lan::conn` test; static
    totals remain `horizon-server-mods` 406 (385 + 21), `game/server_mods` 89,
    `horizon-protocol` frame 6, `mobs::nav` 8, `mobs::path` 11, `lan/conn.rs` 14. Formatted
    the phase-5-added hunks (pre-existing drift remains in untouched lines of `mobs/path.rs`,
    `mobs/turtle.rs`, `player_actions.rs`). The phase-5 edits are compile-checked in
    non-test cfg (`check` above) and verified by the phase-5 minimal and full runs. The
    optional-last `full` run later passed in the shared heavy queue (job `servermods-full`,
    attempt 2; manifest `.local/phase5-full-verify-manifest.md`; see below). Persistent handoff notes are in
    `.local/phase5-HANDOFF.md` (also `/tmp/opencode/phase5-HANDOFF.md`). A read-only static
    audit of the phase-5 edits found the node-equality regression fixed above and otherwise
    found no likely compile issues in the edited code or the bounded script. A 2026-12-27
    read-only tester review found no high-severity issues and confirmed the static counts
    above; it noted these coverage gaps: the `/player` attack-success `Use` retry gate glue
    (`game/server_mods/player.rs`) has no direct test (only pure `ActionPack::retry` is
    tested), `Finder::find`'s `PathDebug` capture/relay wiring is untested (nav tests use a
    hand-built `PathDebug`; the synthetic fallback is tested), the dedicated-loop recording
    in `game/dedicated.rs` is untested (the record/timings helpers are tested),
    `lan/conn.rs` tests speed-test payload classification rather than `frame_body` wire
    bytes, `remember_created_snapshot` tests the helper rather than the `/backup create`
    call site, and the brain `same_node` call sites are grep-verified only.

    Full run (shared heavy queue job `servermods-full`): attempt 1 (2026-12-26
    23:06:07-23:08:47 UTC; script RUN_DIR `/tmp/opencode/phase5-final/20261227-020607-515766`)
    passed 17 of 27 steps (0 failed) then was guard-paused with `AGGREGATE_RC=90` when the
    battery fell below 90% (`clientlib-crafting` skipped reason `BATTERY cap=86% <90`, the
    remaining 9 `STOP_ON_FAIL_OR_GUARD`); the queue waited for the gate and retried.
    Attempt 2 (2026-12-27 01:25:28-01:26:52 EET = 02:25:28-02:26:52 MSK = 2026-12-26
    23:25:28-23:26:52 UTC) PASSED: `RUN_DIR=/tmp/opencode/phase5-final/20261227-022528-565930`
    (durable copy `.local/phase5-final-runs/20261227-022528-565930/`, summary sha256
    `943cebf3f2f3961ddabeb272b0968c91d6911f9ef4b3c3595bbe3c390d664865`, queue evidence
    in its `queue-evidence/`), `AGGREGATE_RC=0`, `SUMMARY mode=full pass=27 fail=0
    interrupted=0 skipped=0 overall_rc=0`, battery 90% -> 89% Charging, disk_free_kb
    33476000 -> 33473700, 84 s (`server` 70 s incl. compile, 10.03 s test; `check` cached,
    0.44 s cargo finish). All 27 steps status=OK rc=0, 0 failed: `check` clean (only the
    known 5 manifest + 3 code warnings; no errors); `protocol-frame` 6/0/0; `server-mods`
    406 (385+21); `game::server_mods::` 89, `game::lan_actions::` 14,
    `game::commands::items::tests::` 8, `game::levels::tests::` 3, `game::machines::` 20
    (+1 ignored), `game::explosion::tests::` 12, `game::dragon::tests::` 37 (+1 ignored),
    `game::creatures::` 16 (+2 ignored), `game::dedicated::` 12 (+1 ignored),
    `game::persist::` 14 (+1 ignored), `game::raids::tests::` 1, `game::sculk::tests::` 4,
    `game::lan::` 8 (+5 ignored); `lan::` 269 (+2 ignored), `crafting::tests` 20 (+1
    ignored), `stations::tests::` 9, `shulker_stack::tests::` 6, `item_sync::tests::` 14
    (+2 ignored), `mobs::nav::` 8, `mobs::path::` 11, `mobs::villager_brain::` 4 (+5
    ignored), `mobs::turtle::` 7, `entities::merge_tests` 8; `horizon-server` 162. No
    `error`/`failures:` lines in any step log. Durable record:
    `.local/phase5-full-verify-result.md`; queue `results.tsv`: `servermods-full
    attempt=1 rc=90`, `attempt=2 rc=0 dur=84s`.
