//! Carpet 1.4.169's `/player` command syntax (`carpet.commands.PlayerCommand`) and its
//! `EntityPlayerActionPack` scheduling (`carpet.helpers.EntityPlayerActionPack`), ported as
//! pure state and logic.
//!
//! [`parse`] turns the text after the word `player` into a [`PlayerRequest`]: a player name
//! and one action. [`Action`] and [`ActionPack`] are the server-tick side: the game glue
//! creates or removes fake players, applies the movement flags and executes each
//! [`ActionType`] with vanilla's own handling.
//!
//! Like Carpet's `Action` constructor, an action's first tick is at `interval + offset`
//! (`next = interval + offset`), so `interval(5)` executes on ticks 5, 10, 15 and
//! `interval_with_offset(5, 2)` on ticks 7, 12, 17.

use std::collections::BTreeMap;

/// `EntityPlayerActionPack.ActionType`, in its Java declaration order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionType {
    Use,
    Attack,
    Jump,
    DropItem,
    DropStack,
    SwapHands,
}

impl ActionType {
    pub const ALL: [ActionType; 6] = [
        ActionType::Use,
        ActionType::Attack,
        ActionType::Jump,
        ActionType::DropItem,
        ActionType::DropStack,
        ActionType::SwapHands,
    ];

    /// The `/player` subcommand name (`use`, `attack`, `jump`, `drop`, `dropStack`,
    /// `swapHands`).
    pub fn name(self) -> &'static str {
        match self {
            ActionType::Use => "use",
            ActionType::Attack => "attack",
            ActionType::Jump => "jump",
            ActionType::DropItem => "drop",
            ActionType::DropStack => "dropStack",
            ActionType::SwapHands => "swapHands",
        }
    }

    /// `ActionType.preventSpectator`: Carpet 1.4.169 marks all six actions `true`, so they
    /// never run for a spectator.
    pub fn prevent_spectator(self) -> bool {
        true
    }
}

/// What one [`Action::tick`] did: whether the action executes this tick and whether the
/// action's `inactiveTick` hook runs too (with `interval == 1 && !continuous`, Carpet rests
/// the action before executing it so entities tick between presses).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickStep {
    pub execute: bool,
    pub inactive: bool,
}

/// One `EntityPlayerActionPack.Action`: how often a [`ActionType`] runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    limit: i32,
    interval: u32,
    offset: u32,
    continuous: bool,
    count: u32,
    next: u32,
    pub done: bool,
}

impl Action {
    /// `Action.once()`: run once on the next tick.
    pub fn once() -> Self {
        Self::new(1, 1, 0, false)
    }

    /// `Action.continuous()`: run every tick forever.
    pub fn continuous() -> Self {
        Self::new(-1, 1, 0, true)
    }

    /// `Action.interval(n)`: run every `n` ticks forever (at least 1).
    pub fn interval(n: u32) -> Self {
        Self::new(-1, n.max(1), 0, false)
    }

    /// `Action.interval(n, offset)`: wait `offset` extra ticks before the first run.
    pub fn interval_with_offset(n: u32, offset: u32) -> Self {
        Self::new(-1, n.max(1), offset, false)
    }

    fn new(limit: i32, interval: u32, offset: u32, continuous: bool) -> Self {
        Action {
            limit,
            interval,
            offset,
            continuous,
            count: 0,
            next: interval.saturating_add(offset),
            done: false,
        }
    }

    /// The initial offset in ticks (`Action.offset`).
    pub fn offset(&self) -> u32 {
        self.offset
    }

    /// Whether the action was created by [`Action::continuous`] (runs every tick forever and
    /// never rests between presses). Attack glue uses this to tell Carpet's continuous attack
    /// apart from `once`/`interval`.
    pub fn is_continuous(&self) -> bool {
        self.continuous
    }

    /// The delay in ticks between runs (the `Action.interval` field), at least 1.
    pub fn interval_ticks(&self) -> u32 {
        self.interval
    }

    /// One server tick, port of Java `Action.tick`:
    /// `next -= 1` (saturating); if `next == 0`, run (and mark `inactive` when
    /// `interval == 1 && !continuous`), count it, finish at `limit`, and reload `next` from
    /// `interval`; otherwise the tick is inactive only.
    pub fn tick(&mut self) -> TickStep {
        self.next = self.next.saturating_sub(1);
        if self.next == 0 {
            let inactive = self.interval == 1 && !self.continuous;
            self.count = self.count.saturating_add(1);
            if self.limit >= 0 && self.count == self.limit as u32 {
                self.done = true;
            }
            self.next = self.interval;
            TickStep {
                execute: true,
                inactive,
            }
        } else {
            TickStep {
                execute: false,
                inactive: true,
            }
        }
    }

    /// Java `Action.retry`: run once more without waiting for `next`, counting toward the
    /// limit. A finished action (already `done` or at its limit) is not retried.
    pub fn retry(&mut self) -> bool {
        if self.done || (self.limit >= 0 && self.count >= self.limit as u32) {
            return false;
        }
        self.count = self.count.saturating_add(1);
        if self.limit >= 0 && self.count >= self.limit as u32 {
            self.done = true;
        }
        true
    }
}

/// Vanilla key-style movement input, derived from an [`ActionPack`]'s flags by
/// [`ActionPack::movement_input`] for the game glue that applies vanilla physics.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MovementInput {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub shift: bool,
    pub sprint: bool,
}

/// The scheduling and movement state of Carpet's `EntityPlayerActionPack`.
#[derive(Clone, Debug, Default)]
pub struct ActionPack {
    /// Running actions, ordered by [`ActionType`]'s enum order (`EnumMap`).
    pub actions: BTreeMap<ActionType, Action>,
    pub sneaking: bool,
    pub sprinting: bool,
    pub forward: f32,
    pub strafing: f32,
    pub item_use_cooldown: i32,
    /// Carpet `currentBlock`: the block the Attack action is mining.
    pub current_block: Option<[i32; 3]>,
    /// Carpet `blockHitDelay`: ticks to wait before the Attack action hits a block again.
    pub block_hit_delay: i32,
    /// Carpet `curBlockDamageMP`: progress (0..=1) on `current_block`.
    pub cur_block_damage: f32,
    /// Attack ticks spent on `current_block`: the destroy-progress event's
    /// hit sound fires every fourth tick, as vanilla local mining does.
    pub mining_ticks: u32,
}

impl ActionPack {
    pub fn new() -> Self {
        Self::default()
    }

    /// `ActionPack.start`: replace `kind`'s running action, or remove it with `None`.
    /// The replaced action's stop hook runs as [`ActionPack::replace_action`] does.
    pub fn start(&mut self, kind: ActionType, action: Option<Action>) {
        let _ = self.replace_action(kind, action);
    }

    /// `ActionPack.start`: stops the previous action of `kind` (its
    /// `inactiveTick` hook), then stores `action` or removes `kind` with
    /// `None`. Only an action that was running is stopped; replacing Attack
    /// returns the block it was mining so the caller can clear its crack, and
    /// replacing Use resets the item-use cooldown.
    pub fn replace_action(
        &mut self,
        kind: ActionType,
        action: Option<Action>,
    ) -> Option<[i32; 3]> {
        let previous = self.actions.remove(&kind);
        let aborted = if previous.is_some() {
            self.inactive(kind)
        } else {
            None
        };
        if let Some(action) = action {
            self.actions.insert(kind, action);
        }
        aborted
    }

    /// Runs one action type's `inactiveTick` hook while idle: Attack aborts
    /// the block it is mining (returning it for the crack clear), Use resets
    /// the item-use cooldown. Jump's `setJumping(false)` is kept by the
    /// caller's per-tick jump flag.
    pub fn inactive(&mut self, kind: ActionType) -> Option<[i32; 3]> {
        match kind {
            ActionType::Attack => self.abort_attack(),
            ActionType::Use => {
                self.item_use_cooldown = 0;
                None
            }
            _ => None,
        }
    }

    /// `ActionType.ATTACK.inactiveTick` / `Action.stop` for the mining state:
    /// stops mining the current block, returning it so the caller can clear
    /// its crack. Carpet leaves `curBlockDamageMP` as it was.
    pub fn abort_attack(&mut self) -> Option<[i32; 3]> {
        self.current_block.take()
    }

    /// Carpet's new-block setup: remembers `pos`, starts its progress and its
    /// mining tick counter at 0.
    pub fn start_mining(&mut self, pos: [i32; 3]) {
        self.current_block = Some(pos);
        self.cur_block_damage = 0.0;
        self.mining_ticks = 0;
    }

    /// Adds one attack tick's destroy progress to the block being mined and
    /// counts the mining tick; whether the accumulated progress reached a
    /// break (1.0).
    pub fn advance_mining(&mut self, progress: f32) -> bool {
        self.cur_block_damage += progress;
        self.mining_ticks = self.mining_ticks.saturating_add(1);
        self.cur_block_damage >= 1.0
    }

    /// `ActionPack.onUpdate`'s `using.retry()`: retries the Use action when
    /// an Attack succeeded and Use did not. False when no Use action runs.
    pub fn retry(&mut self, kind: ActionType) -> bool {
        self.actions
            .get_mut(&kind)
            .is_some_and(|action| action.retry())
    }

    /// `ActionPack.stopAll`: runs every running action's `stop` hook (Attack
    /// aborts the block it is mining, returning it for the crack clear; Use
    /// resets its item-use cooldown), drops every action and stops moving.
    /// Only actions that are running are stopped, as Carpet iterates the map.
    pub fn stop_all_mining(&mut self) -> Option<[i32; 3]> {
        let mut aborted = None;
        if self.actions.contains_key(&ActionType::Attack) {
            aborted = self.inactive(ActionType::Attack);
        }
        if self.actions.contains_key(&ActionType::Use) {
            self.inactive(ActionType::Use);
        }
        self.actions.clear();
        self.stop_movement();
        aborted
    }

    /// `ActionPack.stopAll`, without the stopped block's crack clear.
    pub fn stop_all(&mut self) {
        let _ = self.stop_all_mining();
    }

    /// Remove the actions that finished (`onUpdate`'s `removeIf(e -> e.done)`),
    /// running a finished Attack's stop (returning its block for the crack
    /// clear) or resetting a finished Use's item-use cooldown if the caller
    /// did not already stop it when it finished. A running Attack's mining
    /// state is left alone.
    pub fn remove_done(&mut self) -> Option<[i32; 3]> {
        let mut aborted = None;
        if self.actions.get(&ActionType::Attack).is_some_and(|a| a.done) {
            aborted = self.abort_attack();
        }
        if self.actions.get(&ActionType::Use).is_some_and(|a| a.done) {
            self.item_use_cooldown = 0;
        }
        self.actions.retain(|_, action| !action.done);
        aborted
    }

    /// Running action types in enum order.
    pub fn active_types(&self) -> Vec<ActionType> {
        self.actions.keys().copied().collect()
    }

    pub fn action_mut(&mut self, kind: ActionType) -> Option<&mut Action> {
        self.actions.get_mut(&kind)
    }

    /// `ActionPack.setSneaking`: sneaking cancels sprinting.
    pub fn set_sneaking(&mut self, on: bool) {
        self.sneaking = on;
        if on && self.sprinting {
            self.sprinting = false;
        }
    }

    /// `ActionPack.setSprinting`: sprinting cancels sneaking.
    pub fn set_sprinting(&mut self, on: bool) {
        self.sprinting = on;
        if on && self.sneaking {
            self.sneaking = false;
        }
    }

    pub fn set_forward(&mut self, v: f32) {
        self.forward = v;
    }

    pub fn set_strafing(&mut self, v: f32) {
        self.strafing = v;
    }

    /// `ActionPack.stopMovement`.
    pub fn stop_movement(&mut self) {
        self.sneaking = false;
        self.sprinting = false;
        self.forward = 0.0;
        self.strafing = 0.0;
    }

    /// `onUpdate`'s final movement: `(forward * vel, strafing * vel)` with `vel = 0.3` while
    /// sneaking and `1.0` otherwise.
    pub fn movement(&self) -> (f32, f32) {
        let vel = if self.sneaking { 0.3 } else { 1.0 };
        (self.forward * vel, self.strafing * vel)
    }

    /// Maps the pack's forward/strafing/sneaking/sprinting flags (and a jump
    /// requested this tick) to the vanilla key-style movement input.
    pub fn movement_input(&self, jumping: bool) -> MovementInput {
        MovementInput {
            forward: self.forward > 0.0,
            backward: self.forward < 0.0,
            left: self.strafing > 0.0,
            right: self.strafing < 0.0,
            jump: jumping,
            shift: self.sneaking,
            sprint: self.sprinting,
        }
    }
}

/// Where `look` points, as Carpet's `PlayerCommand` accepts it.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    North,
    South,
    East,
    West,
    Up,
    Down,
    At([f64; 3]),
    Rot(f32, f32),
}

/// A `move` subcommand's argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Stop,
    Forward,
    Backward,
    Left,
    Right,
}

/// `spawn`'s optional arguments; anything left out uses the caller's defaults.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpawnOptions {
    pub gamemode: Option<String>,
    pub position: Option<[f64; 3]>,
    pub rotation: Option<(f32, f32)>,
    pub dimension: Option<String>,
}

/// A `drop` or `dropStack` slot, mapped to the index `ActionPack.drop` takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropSlot {
    All,
    Mainhand,
    Offhand,
    Slot(u32),
}

impl DropSlot {
    /// The `selectedSlot` parameter of Java `ActionPack.drop`: `all` is `-2` (every slot),
    /// `mainhand` is `-1` (the selected slot), `offhand` is `40`, and `Slot(n)` is `n` in
    /// `0..=40`.
    pub fn java_slot(self) -> i32 {
        match self {
            DropSlot::All => -2,
            DropSlot::Mainhand => -1,
            DropSlot::Offhand => 40,
            DropSlot::Slot(slot) => slot as i32,
        }
    }
}

/// An action's repetition, after `once` / `continuous` / `interval <ticks>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionSpec {
    Once,
    Continuous,
    Interval(u32),
}

/// One `/player <name> ...` action.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayerAction {
    Stop,
    Action {
        action: ActionType,
        spec: ActionSpec,
    },
    Drop {
        slot: DropSlot,
        drop_stack: bool,
    },
    Hotbar(u32),
    Kill,
    Shadow,
    Mount {
        anything: bool,
    },
    Dismount,
    Sneak(bool),
    Sprint(bool),
    Look(Look),
    Turn {
        yaw: f32,
        pitch: f32,
    },
    Move(Move),
    Spawn(SpawnOptions),
    /// Horizon extension to remove a fake player (Carpet 1.4.169 has no `remove`
    /// subcommand; the phase-2 spec requires one).
    Remove,
}

/// A parsed `/player` command.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerRequest {
    pub name: String,
    pub action: PlayerAction,
}

/// A valid player name for `/player`: 1 to 16 ASCII letters, digits or underscores.
pub fn valid_player_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 16 {
        return false;
    }
    for byte in name.bytes() {
        if !byte.is_ascii_alphanumeric() && byte != b'_' {
            return false;
        }
    }
    true
}

const USAGE: &str = "Usage: /player <name> <spawn|stop|use|attack|jump|drop|dropStack|swapHands|hotbar|kill|shadow|mount|dismount|sneak|unsneak|sprint|unsprint|look|turn|move|remove>";

/// The `/player` usage lines returned with every parse error.
pub fn usage_lines() -> Vec<String> {
    vec![USAGE.to_owned()]
}

/// Parses the text after the word `player` (optional surrounding whitespace): a player name
/// followed by one subcommand. Every error is [`usage_lines`].
pub fn parse(args: &str) -> Result<PlayerRequest, Vec<String>> {
    let tokens: Vec<&str> = args.split_whitespace().collect();
    let Some((name, rest)) = tokens.split_first() else {
        return Err(usage_lines());
    };
    if !valid_player_name(name) || rest.is_empty() {
        return Err(usage_lines());
    }
    match parse_subcommand(rest) {
        Some(action) => Ok(PlayerRequest {
            name: (*name).to_owned(),
            action,
        }),
        None => Err(usage_lines()),
    }
}

fn parse_subcommand(tokens: &[&str]) -> Option<PlayerAction> {
    let (command, rest) = tokens.split_first()?;
    match *command {
        "stop" => no_arguments(rest).then_some(PlayerAction::Stop),
        "use" => action_request(ActionType::Use, rest),
        "attack" => action_request(ActionType::Attack, rest),
        "jump" => action_request(ActionType::Jump, rest),
        "swapHands" => action_request(ActionType::SwapHands, rest),
        "drop" => {
            if rest.is_empty() || is_action_keyword(rest[0]) {
                action_request(ActionType::DropItem, rest)
            } else {
                parse_drop_slot(rest, false)
            }
        }
        "dropStack" => {
            if rest.is_empty() || is_action_keyword(rest[0]) {
                action_request(ActionType::DropStack, rest)
            } else {
                parse_drop_slot(rest, true)
            }
        }
        "hotbar" => parse_hotbar(rest).map(PlayerAction::Hotbar),
        "kill" => no_arguments(rest).then_some(PlayerAction::Kill),
        "shadow" => no_arguments(rest).then_some(PlayerAction::Shadow),
        "dismount" => no_arguments(rest).then_some(PlayerAction::Dismount),
        "mount" => match rest {
            [] => Some(PlayerAction::Mount { anything: false }),
            ["anything"] => Some(PlayerAction::Mount { anything: true }),
            _ => None,
        },
        "sneak" => no_arguments(rest).then_some(PlayerAction::Sneak(true)),
        "unsneak" => no_arguments(rest).then_some(PlayerAction::Sneak(false)),
        "sprint" => no_arguments(rest).then_some(PlayerAction::Sprint(true)),
        "unsprint" => no_arguments(rest).then_some(PlayerAction::Sprint(false)),
        "look" => parse_look(rest),
        "turn" => parse_turn(rest),
        "move" => parse_move(rest),
        "spawn" => parse_spawn(rest),
        "remove" => no_arguments(rest).then_some(PlayerAction::Remove),
        _ => None,
    }
}

fn no_arguments(rest: &[&str]) -> bool {
    rest.is_empty()
}

fn is_action_keyword(token: &str) -> bool {
    matches!(token, "once" | "continuous" | "interval")
}

fn action_request(action: ActionType, rest: &[&str]) -> Option<PlayerAction> {
    let spec = parse_action_spec(rest)?;
    Some(PlayerAction::Action { action, spec })
}

fn parse_action_spec(rest: &[&str]) -> Option<ActionSpec> {
    match rest {
        [] => Some(ActionSpec::Once),
        ["once"] => Some(ActionSpec::Once),
        ["continuous"] => Some(ActionSpec::Continuous),
        ["interval", ticks] => {
            let ticks: u32 = ticks.parse().ok()?;
            (ticks >= 1).then_some(ActionSpec::Interval(ticks))
        }
        _ => None,
    }
}

fn parse_drop_slot(rest: &[&str], drop_stack: bool) -> Option<PlayerAction> {
    let [slot] = rest else {
        return None;
    };
    let slot = match *slot {
        "all" => DropSlot::All,
        "mainhand" => DropSlot::Mainhand,
        "offhand" => DropSlot::Offhand,
        other => {
            let index: u32 = other.parse().ok()?;
            if index > 40 {
                return None;
            }
            DropSlot::Slot(index)
        }
    };
    Some(PlayerAction::Drop { slot, drop_stack })
}

fn parse_hotbar(rest: &[&str]) -> Option<u32> {
    let [slot] = rest else {
        return None;
    };
    let slot: u32 = slot.parse().ok()?;
    (1..=9).contains(&slot).then_some(slot)
}

fn parse_look(rest: &[&str]) -> Option<PlayerAction> {
    let look = match rest {
        ["north"] => Look::North,
        ["south"] => Look::South,
        ["east"] => Look::East,
        ["west"] => Look::West,
        ["up"] => Look::Up,
        ["down"] => Look::Down,
        ["at", x, y, z] => {
            let x: f64 = x.parse().ok()?;
            let y: f64 = y.parse().ok()?;
            let z: f64 = z.parse().ok()?;
            Look::At([x, y, z])
        }
        [yaw, pitch] => {
            let yaw: f32 = yaw.parse().ok()?;
            let pitch: f32 = pitch.parse().ok()?;
            Look::Rot(yaw, pitch)
        }
        _ => return None,
    };
    Some(PlayerAction::Look(look))
}

fn parse_turn(rest: &[&str]) -> Option<PlayerAction> {
    let (yaw, pitch): (f32, f32) = match rest {
        ["left"] => (-90.0, 0.0),
        ["right"] => (90.0, 0.0),
        ["back"] => (180.0, 0.0),
        [yaw, pitch] => (yaw.parse().ok()?, pitch.parse().ok()?),
        _ => return None,
    };
    Some(PlayerAction::Turn { yaw, pitch })
}

fn parse_move(rest: &[&str]) -> Option<PlayerAction> {
    let movement = match rest {
        [] => Move::Stop,
        ["forward"] => Move::Forward,
        ["backward"] => Move::Backward,
        ["left"] => Move::Left,
        ["right"] => Move::Right,
        _ => return None,
    };
    Some(PlayerAction::Move(movement))
}

fn parse_spawn(rest: &[&str]) -> Option<PlayerAction> {
    let mut options = SpawnOptions::default();
    let mut index = 0;
    while index < rest.len() {
        match rest[index] {
            "in" => {
                let word = *rest.get(index + 1)?;
                if is_gamemode(word) {
                    options.gamemode = Some(word.to_owned());
                } else {
                    options.dimension = Some(word.to_owned());
                }
                index += 2;
            }
            "at" => {
                let x = *rest.get(index + 1)?;
                let y = *rest.get(index + 2)?;
                let z = *rest.get(index + 3)?;
                let x: f64 = x.parse().ok()?;
                let y: f64 = y.parse().ok()?;
                let z: f64 = z.parse().ok()?;
                options.position = Some([x, y, z]);
                index += 4;
            }
            "facing" => {
                let yaw = *rest.get(index + 1)?;
                let pitch = *rest.get(index + 2)?;
                let yaw: f32 = yaw.parse().ok()?;
                let pitch: f32 = pitch.parse().ok()?;
                options.rotation = Some((yaw, pitch));
                index += 3;
            }
            _ => return None,
        }
    }
    Some(PlayerAction::Spawn(options))
}

fn is_gamemode(word: &str) -> bool {
    matches!(word, "survival" | "creative" | "adventure" | "spectator")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(name: &str, action: PlayerAction) -> PlayerRequest {
        PlayerRequest {
            name: name.to_owned(),
            action,
        }
    }

    fn ok(args: &str) -> PlayerRequest {
        parse(args).expect("command should parse")
    }

    macro_rules! check {
        ($args:expr, $action:expr) => {
            assert_eq!(ok($args), req("Alex", $action), "parsing {}", $args);
        };
    }

    fn err(args: &str) {
        assert_eq!(
            parse(args),
            Err(usage_lines()),
            "expected error for {args:?}"
        );
    }

    fn action(action: ActionType, spec: ActionSpec) -> PlayerAction {
        PlayerAction::Action { action, spec }
    }

    fn drop_slot(slot: DropSlot, drop_stack: bool) -> PlayerAction {
        PlayerAction::Drop { slot, drop_stack }
    }

    fn turn(yaw: f32, pitch: f32) -> PlayerAction {
        PlayerAction::Turn { yaw, pitch }
    }

    fn mount(anything: bool) -> PlayerAction {
        PlayerAction::Mount { anything }
    }

    fn spawn_options(
        gamemode: Option<&str>,
        position: Option<[f64; 3]>,
        rotation: Option<(f32, f32)>,
        dimension: Option<&str>,
    ) -> PlayerAction {
        PlayerAction::Spawn(SpawnOptions {
            gamemode: gamemode.map(str::to_owned),
            position,
            rotation,
            dimension: dimension.map(str::to_owned),
        })
    }

    #[test]
    fn player_names_are_carpet_words() {
        assert!(valid_player_name("Alex"));
        assert!(valid_player_name("Steve_42"));
        assert!(valid_player_name("a"));
        assert!(valid_player_name("abcdefghijklmnop"));
        assert!(!valid_player_name(""));
        assert!(!valid_player_name("abcdefghijklmnopq"));
        assert!(!valid_player_name("Alex-1"));
        assert!(!valid_player_name("Alex.1"));
        assert!(!valid_player_name("Alex 1"));
        assert!(!valid_player_name("Alex!"));
        assert!(!valid_player_name("é"));
    }

    #[test]
    fn usage_lines_name_every_subcommand() {
        assert_eq!(
            USAGE,
            "Usage: /player <name> <spawn|stop|use|attack|jump|drop|dropStack|swapHands|hotbar|kill|shadow|mount|dismount|sneak|unsneak|sprint|unsprint|look|turn|move|remove>"
        );
        assert_eq!(usage_lines(), vec![USAGE.to_owned()]);
    }

    #[test]
    fn parse_rejects_missing_names_and_subcommands() {
        assert_eq!(parse(""), Err(usage_lines()));
        assert_eq!(parse("   "), Err(usage_lines()));
        assert_eq!(parse("Alex"), Err(usage_lines()));
        assert_eq!(parse("Alex-1 stop"), Err(usage_lines()));
        assert_eq!(parse("0123456789abcdef0 stop"), Err(usage_lines()));
    }

    #[test]
    fn parse_rejects_unknown_and_miscased_subcommands() {
        err("Alex fly");
        err("Alex STOP");
        err("Alex Use");
        err("Alex DROP");
    }

    #[test]
    fn parse_keeps_the_player_name_and_ignores_extra_spaces() {
        assert_eq!(ok("  Bob_2   stop  "), req("Bob_2", PlayerAction::Stop));
    }

    #[test]
    fn stop_takes_no_arguments() {
        check!("Alex stop", PlayerAction::Stop);
        err("Alex stop now");
    }

    #[test]
    fn use_parses_every_action_spec() {
        check!("Alex use", action(ActionType::Use, ActionSpec::Once));
        check!("Alex use once", action(ActionType::Use, ActionSpec::Once));
        check!(
            "Alex use continuous",
            action(ActionType::Use, ActionSpec::Continuous)
        );
        check!(
            "Alex use interval 7",
            action(ActionType::Use, ActionSpec::Interval(7))
        );
        err("Alex use interval");
        err("Alex use interval 0");
        err("Alex use interval -1");
        err("Alex use interval soon");
        err("Alex use interval 7 extra");
        err("Alex use sometimes");
    }

    #[test]
    fn attack_jump_and_swap_hands_take_action_specs() {
        for (word, kind) in [
            ("attack", ActionType::Attack),
            ("jump", ActionType::Jump),
            ("swapHands", ActionType::SwapHands),
        ] {
            let plain = format!("Alex {word}");
            check!(&plain, action(kind, ActionSpec::Once));
            let continuous = format!("Alex {word} continuous");
            check!(&continuous, action(kind, ActionSpec::Continuous));
            let interval = format!("Alex {word} interval 4");
            check!(&interval, action(kind, ActionSpec::Interval(4)));
            let bad = format!("Alex {word} twice");
            err(&bad);
        }
    }

    #[test]
    fn drop_defaults_to_a_single_item_action() {
        check!("Alex drop", action(ActionType::DropItem, ActionSpec::Once));
        check!(
            "Alex drop once",
            action(ActionType::DropItem, ActionSpec::Once)
        );
        check!(
            "Alex drop continuous",
            action(ActionType::DropItem, ActionSpec::Continuous)
        );
        check!(
            "Alex drop interval 3",
            action(ActionType::DropItem, ActionSpec::Interval(3))
        );
        err("Alex drop sometimes");
        err("Alex drop interval");
        err("Alex drop interval 0");
    }

    #[test]
    fn drop_parses_inventory_slots() {
        check!("Alex drop all", drop_slot(DropSlot::All, false));
        check!("Alex drop mainhand", drop_slot(DropSlot::Mainhand, false));
        check!("Alex drop offhand", drop_slot(DropSlot::Offhand, false));
        check!("Alex drop 0", drop_slot(DropSlot::Slot(0), false));
        check!("Alex drop 40", drop_slot(DropSlot::Slot(40), false));
        err("Alex drop 41");
        err("Alex drop -1");
        err("Alex drop 1.5");
        err("Alex drop here");
        err("Alex drop all now");
        err("Alex drop 0 extra");
    }

    #[test]
    fn drop_stack_parses_both_action_and_slot_forms() {
        check!(
            "Alex dropStack",
            action(ActionType::DropStack, ActionSpec::Once)
        );
        check!(
            "Alex dropStack once",
            action(ActionType::DropStack, ActionSpec::Once)
        );
        check!(
            "Alex dropStack continuous",
            action(ActionType::DropStack, ActionSpec::Continuous)
        );
        check!(
            "Alex dropStack interval 4",
            action(ActionType::DropStack, ActionSpec::Interval(4))
        );
        check!("Alex dropStack all", drop_slot(DropSlot::All, true));
        check!(
            "Alex dropStack mainhand",
            drop_slot(DropSlot::Mainhand, true)
        );
        check!("Alex dropStack offhand", drop_slot(DropSlot::Offhand, true));
        check!("Alex dropStack 0", drop_slot(DropSlot::Slot(0), true));
        check!("Alex dropStack 40", drop_slot(DropSlot::Slot(40), true));
        err("Alex dropStack 41");
        err("Alex dropStack none");
        err("Alex dropStack interval");
    }

    #[test]
    fn drop_slots_map_to_carpet_inventory_slots() {
        assert_eq!(DropSlot::All.java_slot(), -2);
        assert_eq!(DropSlot::Mainhand.java_slot(), -1);
        assert_eq!(DropSlot::Offhand.java_slot(), 40);
        assert_eq!(DropSlot::Slot(7).java_slot(), 7);
    }

    #[test]
    fn hotbar_takes_slots_one_to_nine() {
        for slot in 1..=9u32 {
            let args = format!("Alex hotbar {slot}");
            check!(&args, PlayerAction::Hotbar(slot));
        }
        err("Alex hotbar");
        err("Alex hotbar 0");
        err("Alex hotbar 10");
        err("Alex hotbar -1");
        err("Alex hotbar one");
        err("Alex hotbar 1 2");
    }

    #[test]
    fn remove_parses_with_no_arguments() {
        check!("Alex remove", PlayerAction::Remove);
        err("Alex remove now");
        err("Alex remove Alex");
        err("Alex remove extra args");
    }

    #[test]
    fn kill_shadow_and_dismount_take_no_arguments() {
        check!("Alex kill", PlayerAction::Kill);
        check!("Alex shadow", PlayerAction::Shadow);
        check!("Alex dismount", PlayerAction::Dismount);
        err("Alex kill now");
        err("Alex shadow me");
        err("Alex dismount horse");
    }

    #[test]
    fn mount_accepts_only_anything() {
        check!("Alex mount", mount(false));
        check!("Alex mount anything", mount(true));
        err("Alex mount horse");
        err("Alex mount anything else");
    }

    #[test]
    fn sneak_and_sprint_flags_are_separate_commands() {
        check!("Alex sneak", PlayerAction::Sneak(true));
        check!("Alex unsneak", PlayerAction::Sneak(false));
        check!("Alex sprint", PlayerAction::Sprint(true));
        check!("Alex unsprint", PlayerAction::Sprint(false));
        err("Alex sneak now");
        err("Alex unsneak later");
        err("Alex sprint fast");
        err("Alex unsprint now");
    }

    #[test]
    fn look_parses_directions() {
        check!("Alex look north", PlayerAction::Look(Look::North));
        check!("Alex look south", PlayerAction::Look(Look::South));
        check!("Alex look east", PlayerAction::Look(Look::East));
        check!("Alex look west", PlayerAction::Look(Look::West));
        check!("Alex look up", PlayerAction::Look(Look::Up));
        check!("Alex look down", PlayerAction::Look(Look::Down));
    }

    #[test]
    fn look_parses_points_and_rotations() {
        check!(
            "Alex look at 1 2.5 -3",
            PlayerAction::Look(Look::At([1.0, 2.5, -3.0]))
        );
        check!(
            "Alex look 90 -45",
            PlayerAction::Look(Look::Rot(90.0, -45.0))
        );
        err("Alex look");
        err("Alex look at");
        err("Alex look at 1 2");
        err("Alex look at 1 2 x");
        err("Alex look 90");
        err("Alex look 90 north");
        err("Alex look somewhere");
    }

    #[test]
    fn turn_parses_relative_rotations() {
        check!("Alex turn left", turn(-90.0, 0.0));
        check!("Alex turn right", turn(90.0, 0.0));
        check!("Alex turn back", turn(180.0, 0.0));
        check!("Alex turn -30 15", turn(-30.0, 15.0));
        err("Alex turn");
        err("Alex turn left 5");
        err("Alex turn 30");
        err("Alex turn over");
    }

    #[test]
    fn move_parses_directions() {
        check!("Alex move", PlayerAction::Move(Move::Stop));
        check!("Alex move forward", PlayerAction::Move(Move::Forward));
        check!("Alex move backward", PlayerAction::Move(Move::Backward));
        check!("Alex move left", PlayerAction::Move(Move::Left));
        check!("Alex move right", PlayerAction::Move(Move::Right));
        err("Alex move up");
        err("Alex move forward now");
    }

    #[test]
    fn spawn_without_options_uses_defaults() {
        check!("Alex spawn", spawn_options(None, None, None, None));
    }

    #[test]
    fn spawn_parses_gamemode_only() {
        for mode in ["survival", "creative", "adventure", "spectator"] {
            let args = format!("Alex spawn in {mode}");
            check!(&args, spawn_options(Some(mode), None, None, None));
        }
        check!(
            "Alex spawn in creative",
            spawn_options(Some("creative"), None, None, None)
        );
    }

    #[test]
    fn spawn_parses_position_and_facing() {
        check!(
            "Alex spawn at 1 64 -20.5 facing 90 -30",
            spawn_options(None, Some([1.0, 64.0, -20.5]), Some((90.0, -30.0)), None)
        );
    }

    #[test]
    fn spawn_parses_dimension() {
        check!(
            "Alex spawn in minecraft:the_nether",
            spawn_options(None, None, None, Some("minecraft:the_nether"))
        );
        check!(
            "Alex spawn in the_end",
            spawn_options(None, None, None, Some("the_end"))
        );
    }

    #[test]
    fn spawn_combines_gamemode_position_facing_and_dimension() {
        check!(
            "Alex spawn in survival in minecraft:overworld at 1 2 3 facing 45 0",
            spawn_options(
                Some("survival"),
                Some([1.0, 2.0, 3.0]),
                Some((45.0, 0.0)),
                Some("minecraft:overworld"),
            )
        );
        check!(
            "Alex spawn at 1 2 3 facing 45 0 in creative",
            spawn_options(
                Some("creative"),
                Some([1.0, 2.0, 3.0]),
                Some((45.0, 0.0)),
                None,
            )
        );
        check!(
            "Alex spawn facing 45 0 at 1 2 3 in minecraft:overworld",
            spawn_options(
                None,
                Some([1.0, 2.0, 3.0]),
                Some((45.0, 0.0)),
                Some("minecraft:overworld"),
            )
        );
    }

    #[test]
    fn spawn_rejects_missing_and_unknown_arguments() {
        err("Alex spawn in");
        err("Alex spawn at");
        err("Alex spawn at 1 2");
        err("Alex spawn at 1 two 3");
        err("Alex spawn at 1 2 3 4");
        err("Alex spawn facing");
        err("Alex spawn facing 90");
        err("Alex spawn facing 90 x");
        err("Alex spawn in creative extra");
        err("Alex spawn here");
        err("Alex spawn at 1 2 3 x");
    }

    #[test]
    fn action_types_iterate_in_carpet_order() {
        assert_eq!(
            ActionType::ALL,
            [
                ActionType::Use,
                ActionType::Attack,
                ActionType::Jump,
                ActionType::DropItem,
                ActionType::DropStack,
                ActionType::SwapHands,
            ]
        );
        assert_eq!(
            ActionType::ALL.map(ActionType::name),
            ["use", "attack", "jump", "drop", "dropStack", "swapHands",]
        );
        for kind in ActionType::ALL {
            assert!(kind.prevent_spectator());
        }
        assert!(ActionType::Use < ActionType::Attack);
        assert!(ActionType::DropItem < ActionType::DropStack);
    }

    #[test]
    fn constructors_set_carpet_parameters() {
        let once = Action::once();
        assert_eq!(once.limit, 1);
        assert_eq!(once.interval, 1);
        assert_eq!(once.offset(), 0);
        assert!(!once.continuous);
        assert_eq!(once.count, 0);
        assert_eq!(once.next, 1);
        assert!(!once.done);

        let continuous = Action::continuous();
        assert_eq!(continuous.limit, -1);
        assert_eq!(continuous.interval, 1);
        assert_eq!(continuous.offset(), 0);
        assert!(continuous.continuous);
        assert_eq!(continuous.next, 1);

        let interval = Action::interval(5);
        assert_eq!(interval.limit, -1);
        assert_eq!(interval.interval, 5);
        assert_eq!(interval.offset(), 0);
        assert!(!interval.continuous);
        assert_eq!(interval.next, 5);

        let offset = Action::interval_with_offset(5, 2);
        assert_eq!(offset.interval, 5);
        assert_eq!(offset.offset(), 2);
        assert_eq!(offset.next, 7);
    }

    #[test]
    fn action_exposes_continuity_and_interval() {
        assert!(Action::continuous().is_continuous());
        assert!(!Action::once().is_continuous());
        assert!(!Action::interval(5).is_continuous());
        assert!(!Action::interval_with_offset(5, 2).is_continuous());

        assert_eq!(Action::once().interval_ticks(), 1);
        assert_eq!(Action::continuous().interval_ticks(), 1);
        assert_eq!(Action::interval(5).interval_ticks(), 5);
        assert_eq!(Action::interval(0).interval_ticks(), 1);
        assert_eq!(Action::interval_with_offset(7, 3).interval_ticks(), 7);
    }

    #[test]
    fn once_executes_on_the_first_tick_then_finishes() {
        let mut action = Action::once();
        let step = action.tick();
        assert!(step.execute);
        assert!(step.inactive);
        assert_eq!(action.count, 1);
        assert!(action.done);
    }

    #[test]
    fn continuous_executes_every_tick_without_rest() {
        let mut action = Action::continuous();
        for _ in 0..10 {
            let step = action.tick();
            assert!(step.execute);
            assert!(!step.inactive);
        }
        assert!(!action.done);
    }

    #[test]
    fn interval_executes_every_n_ticks() {
        let mut action = Action::interval(5);
        let mut executed = Vec::new();
        for tick in 1..=16 {
            let step = action.tick();
            if step.execute {
                assert!(!step.inactive);
                executed.push(tick);
            } else {
                assert!(step.inactive);
            }
        }
        assert_eq!(executed, vec![5, 10, 15]);
        assert!(!action.done);
    }

    #[test]
    fn interval_with_offset_delays_the_first_execution() {
        let mut action = Action::interval_with_offset(5, 2);
        let mut executed = Vec::new();
        for tick in 1..=12 {
            let step = action.tick();
            if step.execute {
                executed.push(tick);
            }
        }
        assert_eq!(executed, vec![7, 12]);
        assert!(!action.done);
    }

    #[test]
    fn interval_one_rests_before_each_execution() {
        let mut action = Action::interval(1);
        for _ in 0..4 {
            let step = action.tick();
            assert!(step.execute);
            assert!(step.inactive);
        }
        assert!(!action.done);
    }

    #[test]
    fn interval_zero_is_treated_as_one() {
        let mut action = Action::interval(0);
        let step = action.tick();
        assert!(step.execute);
        assert!(step.inactive);
        assert_eq!(action.interval, 1);
        assert!(!action.done);
    }

    #[test]
    fn retry_counts_toward_the_limit() {
        let mut once = Action::once();
        assert!(once.retry());
        assert_eq!(once.count, 1);
        assert!(once.done);
        assert!(!once.retry());
        assert_eq!(once.count, 1);

        let mut continuous = Action::continuous();
        assert!(continuous.retry());
        assert_eq!(continuous.count, 1);
        assert!(!continuous.done);

        let mut limited = Action {
            limit: 2,
            interval: 2,
            offset: 0,
            continuous: false,
            count: 0,
            next: 2,
            done: false,
        };
        assert!(limited.retry());
        assert_eq!(limited.count, 1);
        assert!(!limited.done);
        assert!(limited.retry());
        assert_eq!(limited.count, 2);
        assert!(limited.done);
        assert!(!limited.retry());
        assert_eq!(limited.count, 2);
    }

    #[test]
    fn retry_does_not_run_a_done_action_before_remove_done() {
        let mut pack = ActionPack::new();
        pack.start(ActionType::Use, Some(Action::once()));
        let step = pack.action_mut(ActionType::Use).unwrap().tick();
        assert!(step.execute);
        assert!(pack.actions.get(&ActionType::Use).is_some_and(|a| a.done));
        assert!(!pack.retry(ActionType::Use));
        let action = pack.actions.get(&ActionType::Use).unwrap();
        assert_eq!(action.count, 1);
        assert!(action.done);
        let _ = pack.remove_done();
        assert!(!pack.actions.contains_key(&ActionType::Use));
    }

    #[test]
    fn retry_stops_at_a_finite_limit() {
        let mut action = Action {
            limit: 2,
            interval: 2,
            offset: 0,
            continuous: false,
            count: 0,
            next: 2,
            done: false,
        };
        assert!(action.retry());
        assert_eq!(action.count, 1);
        assert!(!action.done);
        assert!(action.retry());
        assert!(action.done);
        assert_eq!(action.count, 2);
        assert!(!action.retry());
        assert_eq!(action.count, 2);
    }

    #[test]
    fn action_pack_starts_with_no_state() {
        let pack = ActionPack::new();
        assert!(pack.actions.is_empty());
        assert!(!pack.sneaking);
        assert!(!pack.sprinting);
        assert_eq!(pack.forward, 0.0);
        assert_eq!(pack.strafing, 0.0);
        assert_eq!(pack.item_use_cooldown, 0);
        assert_eq!(pack.current_block, None);
        assert_eq!(pack.block_hit_delay, 0);
        assert_eq!(pack.cur_block_damage, 0.0);
        assert_eq!(pack.mining_ticks, 0);
    }

    #[test]
    fn attack_inactive_aborts_the_block_being_mined() {
        let mut pack = ActionPack::new();
        assert_eq!(pack.inactive(ActionType::Attack), None);
        pack.start_mining([4, 64, -2]);
        pack.cur_block_damage = 0.6;
        assert_eq!(pack.inactive(ActionType::Attack), Some([4, 64, -2]));
        assert_eq!(pack.current_block, None);
        // Carpet's inactiveTick leaves curBlockDamageMP as it was.
        assert!((pack.cur_block_damage - 0.6).abs() < 1e-6);
    }

    #[test]
    fn attack_mining_accumulates_progress_until_the_block_breaks() {
        let mut pack = ActionPack::new();
        pack.start_mining([1, 2, 3]);
        assert!(!pack.advance_mining(0.4));
        assert_eq!(pack.current_block, Some([1, 2, 3]));
        assert!((pack.cur_block_damage - 0.4).abs() < 1e-6);
        assert!(pack.advance_mining(0.6));
        assert!(pack.cur_block_damage >= 1.0);
        // Switching blocks starts their progress over.
        pack.start_mining([7, 8, 9]);
        assert_eq!(pack.current_block, Some([7, 8, 9]));
        assert_eq!(pack.cur_block_damage, 0.0);
        assert_eq!(pack.mining_ticks, 0);
    }

    #[test]
    fn mining_ticks_count_each_attack_and_hit_every_fourth() {
        let mut pack = ActionPack::new();
        pack.start_mining([1, 2, 3]);
        assert_eq!(pack.mining_ticks, 0);
        let mut hits = Vec::new();
        for tick in 1..=8 {
            assert!(!pack.advance_mining(0.1));
            assert_eq!(pack.mining_ticks, tick);
            if pack.mining_ticks % 4 == 0 {
                hits.push(pack.mining_ticks);
            }
        }
        // Vanilla local mining sends 2019 on other ticks and 2020 every fourth.
        assert_eq!(hits, vec![4, 8]);
        // A new block starts the cadence over.
        pack.start_mining([4, 5, 6]);
        assert_eq!(pack.mining_ticks, 0);
        assert!(!pack.advance_mining(0.1));
        assert_eq!(pack.mining_ticks, 1);
    }

    #[test]
    fn use_inactive_resets_the_item_use_cooldown() {
        let mut pack = ActionPack::new();
        pack.item_use_cooldown = 3;
        assert_eq!(pack.inactive(ActionType::Use), None);
        assert_eq!(pack.item_use_cooldown, 0);
    }

    #[test]
    fn replacing_an_attack_aborts_its_block_and_replacing_use_resets_cooldown() {
        let mut pack = ActionPack::new();
        pack.start(ActionType::Attack, Some(Action::continuous()));
        pack.start_mining([10, 20, 30]);
        pack.cur_block_damage = 0.5;
        assert_eq!(
            pack.replace_action(ActionType::Attack, Some(Action::once())),
            Some([10, 20, 30])
        );
        assert_eq!(pack.current_block, None);
        assert!((pack.cur_block_damage - 0.5).abs() < 1e-6);
        assert!(
            !pack
                .actions
                .get(&ActionType::Attack)
                .is_some_and(Action::is_continuous)
        );

        pack.start(ActionType::Use, Some(Action::continuous()));
        pack.item_use_cooldown = 3;
        assert_eq!(
            pack.replace_action(ActionType::Use, Some(Action::interval(4))),
            None
        );
        assert_eq!(pack.item_use_cooldown, 0);
    }

    #[test]
    fn remove_done_aborts_a_finished_attack_and_resets_a_finished_use() {
        let mut pack = ActionPack::new();
        pack.start(ActionType::Attack, Some(Action::once()));
        pack.start(ActionType::Use, Some(Action::once()));
        pack.start_mining([2, 3, 4]);
        pack.cur_block_damage = 0.25;
        pack.item_use_cooldown = 3;
        for kind in [ActionType::Attack, ActionType::Use] {
            assert!(pack.action_mut(kind).unwrap().tick().execute);
        }
        assert_eq!(pack.remove_done(), Some([2, 3, 4]));
        assert_eq!(pack.current_block, None);
        // Carpet's stop leaves curBlockDamageMP as it was.
        assert!((pack.cur_block_damage - 0.25).abs() < 1e-6);
        assert_eq!(pack.item_use_cooldown, 0);
        assert!(pack.actions.is_empty());
    }

    #[test]
    fn starting_an_action_without_a_previous_one_does_not_stop_anything() {
        let mut pack = ActionPack::new();
        pack.cur_block_damage = 0.5;
        pack.item_use_cooldown = 3;
        // No Attack or Use action was running: replacing does not abort/clear.
        assert_eq!(
            pack.replace_action(ActionType::Attack, Some(Action::once())),
            None
        );
        assert_eq!(
            pack.replace_action(ActionType::Use, Some(Action::once())),
            None
        );
        assert!((pack.cur_block_damage - 0.5).abs() < 1e-6);
        assert_eq!(pack.item_use_cooldown, 3);
    }

    #[test]
    fn retry_re_executes_the_running_action_once_more() {
        let mut pack = ActionPack::new();
        assert!(!pack.retry(ActionType::Use));
        pack.start(ActionType::Use, Some(Action::interval(5)));
        assert!(pack.retry(ActionType::Use));
        assert_eq!(pack.action_mut(ActionType::Use).unwrap().count, 1);
        assert!(!pack.action_mut(ActionType::Use).unwrap().done);
        // A limited action finishes on retry just as on a normal run.
        pack.start(ActionType::Use, Some(Action::once()));
        assert!(pack.retry(ActionType::Use));
        assert!(pack.action_mut(ActionType::Use).unwrap().done);
    }

    #[test]
    fn stop_all_and_remove_done_abort_attack_mining_state() {
        let mut pack = ActionPack::new();
        pack.start(ActionType::Attack, Some(Action::continuous()));
        pack.start_mining([0, 64, 0]);
        pack.cur_block_damage = 0.9;
        pack.item_use_cooldown = 2;
        assert_eq!(pack.stop_all_mining(), Some([0, 64, 0]));
        assert_eq!(pack.current_block, None);
        assert!((pack.cur_block_damage - 0.9).abs() < 1e-6);
        // Carpet's stopAll only stops actions that are running, so without a
        // Use action the cooldown stays.
        assert_eq!(pack.item_use_cooldown, 2);

        pack.start(ActionType::Use, Some(Action::continuous()));
        pack.item_use_cooldown = 2;
        assert_eq!(pack.stop_all_mining(), None);
        assert_eq!(pack.item_use_cooldown, 0);

        // remove_done leaves a running Attack's mining state alone.
        pack.start(ActionType::Attack, Some(Action::continuous()));
        pack.start_mining([0, 64, 0]);
        assert_eq!(pack.remove_done(), None);
        assert_eq!(pack.current_block, Some([0, 64, 0]));
    }

    #[test]
    fn start_replaces_a_running_action() {
        let mut pack = ActionPack::new();
        pack.start(ActionType::Use, Some(Action::once()));
        pack.start(ActionType::Use, Some(Action::continuous()));
        assert_eq!(pack.actions.len(), 1);
        let action = pack.action_mut(ActionType::Use).unwrap();
        assert!(action.tick().execute);
        assert!(!action.done);
    }

    #[test]
    fn start_with_none_stops_an_action() {
        let mut pack = ActionPack::new();
        pack.start(ActionType::Use, Some(Action::once()));
        pack.start(ActionType::Attack, Some(Action::once()));
        pack.start(ActionType::Use, None);
        assert_eq!(pack.active_types(), vec![ActionType::Attack]);
    }

    #[test]
    fn stop_all_clears_actions_and_movement() {
        let mut pack = ActionPack::new();
        pack.start(ActionType::Jump, Some(Action::continuous()));
        pack.set_sprinting(true);
        pack.set_sneaking(true);
        pack.set_forward(1.0);
        pack.set_strafing(-1.0);
        pack.stop_all();
        assert!(pack.actions.is_empty());
        assert!(!pack.sneaking);
        assert!(!pack.sprinting);
        assert_eq!(pack.forward, 0.0);
        assert_eq!(pack.strafing, 0.0);
        assert_eq!(pack.movement(), (0.0, 0.0));
    }

    #[test]
    fn remove_done_prunes_finished_actions_only() {
        let mut pack = ActionPack::new();
        pack.start(ActionType::Use, Some(Action::once()));
        pack.start(ActionType::Attack, Some(Action::continuous()));
        pack.start(ActionType::Jump, Some(Action::once()));
        for kind in [ActionType::Use, ActionType::Attack, ActionType::Jump] {
            pack.action_mut(kind).unwrap().tick();
        }
        let _ = pack.remove_done();
        assert_eq!(pack.active_types(), vec![ActionType::Attack]);
    }

    #[test]
    fn active_types_follow_enum_order() {
        let mut pack = ActionPack::new();
        pack.start(ActionType::SwapHands, Some(Action::once()));
        pack.start(ActionType::Use, Some(Action::once()));
        pack.start(ActionType::DropStack, Some(Action::once()));
        pack.start(ActionType::Attack, Some(Action::once()));
        assert_eq!(
            pack.active_types(),
            vec![
                ActionType::Use,
                ActionType::Attack,
                ActionType::DropStack,
                ActionType::SwapHands,
            ]
        );
    }

    #[test]
    fn action_mut_reaches_the_stored_action() {
        let mut pack = ActionPack::new();
        assert!(pack.action_mut(ActionType::Use).is_none());
        pack.start(ActionType::Use, Some(Action::once()));
        let action = pack.action_mut(ActionType::Use).unwrap();
        assert!(action.tick().execute);
        assert!(action.done);
        let _ = pack.remove_done();
        assert!(pack.active_types().is_empty());
    }

    #[test]
    fn sneaking_and_sprinting_are_mutually_exclusive() {
        let mut pack = ActionPack::new();
        pack.set_sprinting(true);
        assert!(pack.sprinting);
        pack.set_sneaking(true);
        assert!(pack.sneaking);
        assert!(!pack.sprinting);

        let mut pack = ActionPack::new();
        pack.set_sneaking(true);
        assert!(pack.sneaking);
        pack.set_sprinting(true);
        assert!(pack.sprinting);
        assert!(!pack.sneaking);
    }

    #[test]
    fn clearing_one_movement_flag_keeps_the_other() {
        let mut pack = ActionPack::new();
        pack.set_sprinting(true);
        pack.set_sneaking(false);
        assert!(pack.sprinting);
        assert!(!pack.sneaking);

        let mut pack = ActionPack::new();
        pack.set_sneaking(true);
        pack.set_sprinting(false);
        assert!(pack.sneaking);
        assert!(!pack.sprinting);
    }

    #[test]
    fn movement_input_maps_directions_and_flags() {
        let mut pack = ActionPack::new();
        assert_eq!(pack.movement_input(false), MovementInput::default());
        assert_eq!(
            pack.movement_input(true),
            MovementInput {
                jump: true,
                ..MovementInput::default()
            }
        );

        pack.set_forward(1.0);
        assert_eq!(
            pack.movement_input(false),
            MovementInput {
                forward: true,
                ..MovementInput::default()
            }
        );

        pack.set_forward(-1.0);
        assert_eq!(
            pack.movement_input(false),
            MovementInput {
                backward: true,
                ..MovementInput::default()
            }
        );

        // Arbitrary non-unit floats only matter by sign.
        pack.set_forward(0.25);
        assert!(pack.movement_input(false).forward);
        assert!(!pack.movement_input(false).backward);
        pack.set_forward(0.0);
        assert!(!pack.movement_input(false).forward);
        assert!(!pack.movement_input(false).backward);

        pack.set_strafing(1.0);
        assert_eq!(
            pack.movement_input(false),
            MovementInput {
                left: true,
                ..MovementInput::default()
            }
        );

        pack.set_strafing(-2.5);
        assert_eq!(
            pack.movement_input(false),
            MovementInput {
                right: true,
                ..MovementInput::default()
            }
        );

        pack.set_strafing(0.0);
        assert!(!pack.movement_input(false).left);
        assert!(!pack.movement_input(false).right);

        pack.set_sneaking(true);
        let sneaking = pack.movement_input(true);
        assert!(sneaking.shift);
        assert!(sneaking.jump);
        assert!(!sneaking.sprint);

        pack.set_sprinting(true);
        let sprinting = pack.movement_input(false);
        assert!(sprinting.sprint);
        assert!(!sprinting.shift);
    }

    #[test]
    fn movement_is_scaled_while_sneaking() {
        let mut pack = ActionPack::new();
        pack.set_forward(1.0);
        pack.set_strafing(-1.0);
        assert_eq!(pack.movement(), (1.0, -1.0));
        pack.set_sneaking(true);
        assert_eq!(pack.movement(), (0.3, -0.3));
        pack.set_forward(2.0);
        pack.set_strafing(-2.0);
        assert_eq!(pack.movement(), (0.6, -0.6));
        pack.stop_movement();
        assert!(!pack.sneaking);
        assert!(!pack.sprinting);
        assert_eq!(pack.movement(), (0.0, 0.0));
    }
}
