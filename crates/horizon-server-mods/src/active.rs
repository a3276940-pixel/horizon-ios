//! The rule values the running server uses, read from hot paths of the game.
//!
//! Carpet keeps its rules in static fields; this is the same: one set per process, written
//! by the server-mods glue when a conf is loaded or `/carpet` changes a rule, read by the
//! game's item, redstone and spawning code. With nothing written, every value is vanilla's.

use std::sync::RwLock;

use crate::shulker_fix;

/// Alternate Current's `update-order` (AC 1.9.0 `UpdateOrder`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcUpdateOrder {
    HorizontalFirstOutward,
    HorizontalFirstInward,
    VerticalFirstOutward,
    VerticalFirstInward,
}

impl AcUpdateOrder {
    /// The id used in `alternate-current.conf` and `/alternatecurrent`.
    pub fn id(self) -> &'static str {
        match self {
            AcUpdateOrder::HorizontalFirstOutward => "horizontal_first_outward",
            AcUpdateOrder::HorizontalFirstInward => "horizontal_first_inward",
            AcUpdateOrder::VerticalFirstOutward => "vertical_first_outward",
            AcUpdateOrder::VerticalFirstInward => "vertical_first_inward",
        }
    }

    pub fn from_id(id: &str) -> Option<AcUpdateOrder> {
        [
            AcUpdateOrder::HorizontalFirstOutward,
            AcUpdateOrder::HorizontalFirstInward,
            AcUpdateOrder::VerticalFirstOutward,
            AcUpdateOrder::VerticalFirstInward,
        ]
        .into_iter()
        .find(|o| o.id() == id)
    }
}

/// Every rule value the game reads. `Default` is vanilla 1.21.5.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ActiveRules {
    /// Carpet `stackableShulkerBoxes` + ShulkerFix's rules.
    pub shulker: shulker_fix::Settings,
    /// Servux `stackable_shulkers`: empty shulker box stacks use
    /// `servux_stackable_shulkers_count` as their max (the provider toggle does not gate this).
    pub servux_stackable_shulkers: bool,
    /// Servux `stackable_shulkers_count` (valid 1..=99; 0 while Servux is off).
    pub servux_stackable_shulkers_count: i32,
    /// Servux `stackable_shulkers_fix`: hoppers treat shulker box slots as full and do not
    /// merge shulker boxes while `servux_stackable_shulkers` is on.
    pub servux_stackable_shulkers_fix: bool,
    /// TIS `dustTrapdoorReintroduced`: `getConnectingSide` ignores trapdoors.
    pub wire_ignores_trapdoors: bool,
    /// TIS `dustTrapdoorReintroduced`: in `updateShape` wire survives on any block below.
    pub wire_survives_anywhere: bool,
    /// Carpet `fastRedstoneDust`.
    pub fast_redstone_dust: bool,
    /// Alternate Current, when loaded and `enabled=true`.
    pub alternate_current: Option<AcUpdateOrder>,
    /// Carpet `hopperCounters`: hoppers facing wool count/destroy their items.
    pub hopper_counters: bool,
    /// TIS `opPlayerNoCheat`: player-issued /gamemode /give /setblock /summon /tp are denied.
    pub op_player_no_cheat: bool,
    /// TIS `lifeTimeTrackerConsidersMobcap` (the lifetime tracker's strategy rule).
    pub life_time_tracker_considers_mobcap: bool,
}

static ACTIVE: RwLock<Option<ActiveRules>> = RwLock::new(None);

/// The rules in force (vanilla's until [`set`] is called).
pub fn get() -> ActiveRules {
    match ACTIVE.read() {
        Ok(guard) => guard.unwrap_or_default(),
        Err(poisoned) => poisoned.into_inner().unwrap_or_default(),
    }
}

/// Replaces the rules in force.
pub fn set(rules: ActiveRules) {
    match ACTIVE.write() {
        Ok(mut guard) => *guard = Some(rules),
        Err(poisoned) => *poisoned.into_inner() = Some(rules),
    }
}

/// Back to vanilla (a world closed).
pub fn reset() {
    match ACTIVE.write() {
        Ok(mut guard) => *guard = None,
        Err(poisoned) => *poisoned.into_inner() = None,
    }
}
