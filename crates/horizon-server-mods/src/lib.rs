//! Logic of Horizon's built-in, optional server modules: the server-side behaviour of the
//! Fabric mods a 1.21.5 server ran (Carpet, Carpet TIS Addition, ShulkerFix, WorldEdit,
//! Servux, Distant Horizons, Axiom, Fastback). Every module here is plain logic with no
//! dependency on the game and keeps the tests written from the real mod's code; the game
//! wires them in (`horizon-client/src/game/server_mods`). See `docs/server-mods.md`.

pub mod active;
pub mod alternate_current;
pub mod carpet;
pub mod messenger;
pub mod shulker_fix;
