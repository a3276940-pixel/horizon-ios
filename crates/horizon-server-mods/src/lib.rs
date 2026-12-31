//! Logic of Horizon's built-in, optional server modules: the server-side behaviour of the
//! Fabric mods a 1.21.5 server ran. Built today: Carpet 1.4.169's rule table, `/carpet`,
//! `carpet.conf` (`carpet`) and `/player` action logic (`player_actions`), Carpet TIS
//! Addition 1.71.1's rules (`carpet`, `active`), lifetime tracker (`tis_lifetime`) and its
//! `tiscm:network/v1` protocol (`tiscm`), Alternate Current 1.9.0's config and
//! `/alternatecurrent` (`alternate_current`; the wire algorithm itself lives in
//! `horizon-world`), ShulkerFix 1.7.4 plus Lithium compatibility (`shulker_fix`), Carpet's
//! `Messenger` text model (`messenger`), Carpet's hopper counters (`counters`), Carpet's
//! `/log` loggers (`loggers`), the in-engine RCON and GS4 query protocol listeners for a bare
//! dedicated server (`rcon`, `query`), Servux 0.6.1's plugin channels (`servux`), and
//! Fastback-style in-engine backups (`backups`). WorldEdit and Axiom are excluded, and
//! Distant Horizons is dropped. Every module here is plain logic using only the standard
//! library, with no dependency on the game; the game wires them in
//! (`horizon-client/src/game/server_mods`). See `docs/server-mods.md`.

pub mod active;
pub mod alternate_current;
pub mod backups;
pub mod carpet;
pub mod counters;
pub mod loggers;
pub mod messenger;
pub mod player_actions;
pub mod query;
pub mod rcon;
pub mod servux;
pub mod shulker_fix;
pub mod tis_lifetime;
pub mod tiscm;
