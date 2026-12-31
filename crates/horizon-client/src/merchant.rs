//! Villager trading: the data-driven `trade_set` / `villager_trade` registries,
//! offer generation (`AbstractVillager.addOffersFromTradeSet` with each
//! set's `RandomSequence`), `MerchantOffer` pricing, demand and stock, and the
//! `VillagerData` level thresholds. The villager entity itself is not part of
//! this module; anything that can trade calls [`Merchant`].
use crate::{
    enchant::Enchantments,
    items::{ItemStack, Items},
};
use horizon_core::random::{RandomSource, XoroshiroRandom, mix_stafford13, seed_from_hash};
use horizon_world::loot::PackOverlay;
use serde_json::Value;
use std::{collections::HashMap, path::Path, sync::Arc};

/// `VillagerData.NEXT_LEVEL_XP_THRESHOLDS`.
pub const LEVEL_XP: [i32; 5] = [0, 10, 70, 150, 250];
pub fn can_level_up(level: i32) -> bool {
    (1..5).contains(&level)
}
pub fn min_xp(level: i32) -> i32 {
    if can_level_up(level) {
        LEVEL_XP[level as usize - 1]
    } else {
        0
    }
}
pub fn max_xp(level: i32) -> i32 {
    if can_level_up(level) {
        LEVEL_XP[level as usize]
    } else {
        0
    }
}
/// The professions with trades, as in `VillagerProfession`.
pub const PROFESSIONS: &[&str] = &[
    "armorer",
    "butcher",
    "cartographer",
    "cleric",
    "farmer",
    "fisherman",
    "fletcher",
    "leatherworker",
    "librarian",
    "mason",
    "shepherd",
    "toolsmith",
    "weaponsmith",
];

/// A villager's or wandering trader's trading state (`AbstractVillager.offers`
/// and `Villager.villagerXp`); `None` on the mob until its offers are first asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trader {
    pub xp: i32,
    pub offers: Vec<MerchantOffer>,
    /// `lastRestockGameTime`, `numberOfRestocksToday` and
    /// `lastRestockCheckDayTime` (the level's full day time, not its day count).
    pub last_restock: i64,
    pub restocks_today: i32,
    pub check_day: i64,
    /// The offers are not made yet (vanilla's `offers` is null): they are
    /// generated when first asked for, keeping the experience.
    pub unset: bool,
    /// `Villager.updateMerchantTimer`: ticks left before a trade-earned
    /// level-up happens in `customServerAiStep` (0: none pending).
    pub update_merchant_timer: i32,
    /// `Villager.increaseProfessionLevelOnUpdate`: the timer's level-up adds
    /// the next level's offers.
    pub increase_profession_level_on_update: bool,
}
impl Trader {
    fn update_demand(&mut self) {
        for o in &mut self.offers {
            o.update_demand();
        }
    }
    /// `Villager.shouldRestock`'s new-day test, before `lastRestockCheckDayTime`
    /// is stamped. Both times are the level's full day times.
    pub fn restock_is_new_day(&self, game_time: i64, day_time: i64) -> bool {
        game_time > self.last_restock + 12000
            || (self.check_day > 0
                && day_time.div_euclid(24000) > self.check_day.div_euclid(24000))
    }
    /// `Villager.allowedToRestock`.
    pub fn allowed_to_restock(&self, game_time: i64) -> bool {
        self.restocks_today == 0 || self.restocks_today < 2 && game_time > self.last_restock + 2400
    }
    /// Whether `shouldRestock` asks for the offers (`getOffers`, rolling a
    /// not-yet-made list): catch-up demand on a new day, or `needsToRestock`
    /// when restocking is allowed. When neither holds it returns without
    /// asking, so a never-traded villager's offers stay unrolled.
    pub fn restock_rolls_offers(&self, game_time: i64, day_time: i64) -> bool {
        self.restock_is_new_day(game_time, day_time) || self.allowed_to_restock(game_time)
    }
    /// `Villager.shouldRestock`.
    pub fn should_restock(&mut self, game_time: i64, day_time: i64) -> bool {
        let new_day = self.restock_is_new_day(game_time, day_time);
        self.check_day = day_time;
        if new_day {
            self.last_restock = game_time;
            // resetNumberOfRestocks / catchUpDemand.
            let missed = 2 - self.restocks_today;
            if missed > 0 {
                for o in &mut self.offers {
                    o.uses = 0;
                }
            }
            for _ in 0..missed {
                self.update_demand();
            }
            self.restocks_today = 0;
        }
        self.allowed_to_restock(game_time) && self.offers.iter().any(|o| o.uses > 0)
    }
    /// `Villager.restock`.
    pub fn restock(&mut self, game_time: i64) {
        self.update_demand();
        for o in &mut self.offers {
            o.uses = 0;
        }
        self.last_restock = game_time;
        self.restocks_today += 1;
    }
}

/// `Villager.updateSpecialPrices`: the reputation and Hero of the Village
/// discounts of a player, from scratch.
pub fn update_special_prices(offers: &mut [MerchantOffer], reputation: i32, hero: Option<i32>) {
    // 0.3F + 0.0625F * amplifier, widened from float.
    let hero_modifier = hero.map_or(0.0, |a| f64::from(0.3f32 + 0.0625f32 * a as f32));
    for offer in offers {
        offer.special_price_diff = 0;
        if reputation != 0 {
            offer.special_price_diff -= (reputation as f32 * offer.price_multiplier).floor() as i32;
        }
        if hero_modifier > 0.0 {
            let reduction =
                (hero_modifier * f64::from(offer.base_cost_a.stack.count)).floor() as i32;
            offer.special_price_diff -= reduction.max(1);
        }
    }
}
/// An `ItemCost`: item and count (component predicates are not used by the
/// 26.3 trade data except for one exact match, kept as the stack's data).
#[derive(Clone, Debug, PartialEq)]
pub struct ItemCost {
    pub stack: ItemStack,
}
impl ItemCost {
    pub fn test(&self, s: &ItemStack) -> bool {
        s.item == self.stack.item && (self.stack.extra.is_none() || s.data() == self.stack.data())
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct MerchantOffer {
    pub base_cost_a: ItemCost,
    pub cost_b: Option<ItemCost>,
    pub result: ItemStack,
    pub uses: i32,
    pub max_uses: i32,
    pub reward_exp: bool,
    pub special_price_diff: i32,
    pub demand: i32,
    pub price_multiplier: f32,
    pub xp: i32,
}
impl MerchantOffer {
    fn max_stack(items: &Items, s: &ItemStack) -> u32 {
        items.get(&s.item).map_or(64, |i| i.max_stack)
    }
    /// `getModifiedCostCount` for cost A.
    pub fn cost_a_count(&self, items: &Items) -> u32 {
        let base = self.base_cost_a.stack.count as i32;
        // Mth.floor(basePrice * demand * priceMultiplier): an int product, then the float.
        let demand_diff =
            ((base.wrapping_mul(self.demand) as f32 * self.price_multiplier).floor() as i32).max(0);
        (base + demand_diff + self.special_price_diff)
            .clamp(1, Self::max_stack(items, &self.base_cost_a.stack) as i32) as u32
    }
    pub fn cost_a(&self, items: &Items) -> ItemStack {
        ItemStack {
            count: self.cost_a_count(items),
            ..self.base_cost_a.stack.clone()
        }
    }
    pub fn cost_b(&self) -> Option<ItemStack> {
        self.cost_b.as_ref().map(|c| c.stack.clone())
    }
    pub fn out_of_stock(&self) -> bool {
        self.uses >= self.max_uses
    }
    /// `MerchantOffer.updateDemand` (on restock).
    pub fn update_demand(&mut self) {
        self.demand = self.demand + self.uses - (self.max_uses - self.uses);
    }
    /// `satisfiedBy(buyA, buyB)`.
    pub fn satisfied_by(
        &self,
        items: &Items,
        a: Option<&ItemStack>,
        b: Option<&ItemStack>,
    ) -> bool {
        let Some(a) = a else { return false };
        if !self.base_cost_a.test(a) || a.count < self.cost_a_count(items) {
            return false;
        }
        match (&self.cost_b, b) {
            (None, b) => b.is_none(),
            (Some(c), Some(b)) => c.test(b) && b.count >= c.stack.count,
            (Some(_), None) => false,
        }
    }
    /// `MerchantOffer.take`: consume the payment; false when not satisfied.
    pub fn take(
        &self,
        items: &Items,
        a: &mut Option<ItemStack>,
        b: &mut Option<ItemStack>,
    ) -> bool {
        if !self.satisfied_by(items, a.as_ref(), b.as_ref()) {
            return false;
        }
        let n = self.cost_a_count(items);
        if let Some(s) = a.as_mut() {
            s.count -= n;
            if s.count == 0 {
                *a = None;
            }
        }
        if let (Some(c), Some(s)) = (&self.cost_b, b.as_mut()) {
            s.count -= c.stack.count;
            if s.count == 0 {
                *b = None;
            }
        }
        true
    }
}
/// `MerchantOffers.getRecipeFor`: a hint past the first offer names the only
/// offer that may match; otherwise the first offer that fits.
pub fn recipe_for(
    offers: &[MerchantOffer],
    items: &Items,
    a: Option<&ItemStack>,
    b: Option<&ItemStack>,
    hint: Option<usize>,
) -> Option<usize> {
    if let Some(h) = hint
        && h > 0
        && h < offers.len()
    {
        return offers[h].satisfied_by(items, a, b).then_some(h);
    }
    offers.iter().position(|o| o.satisfied_by(items, a, b))
}
/// `MerchantContainer.updateSellItem`: (active offer, result).
pub fn sell_item(
    offers: &[MerchantOffer],
    items: &Items,
    a: Option<&ItemStack>,
    b: Option<&ItemStack>,
    hint: Option<usize>,
) -> (Option<usize>, Option<ItemStack>) {
    let (a, b) = if a.is_none() { (b, None) } else { (a, b) };
    if a.is_none() {
        return (None, None);
    }
    let mut found = recipe_for(offers, items, a, b, hint);
    let mut active = found;
    if found.is_none_or(|i| offers[i].out_of_stock()) {
        active = found;
        found = recipe_for(offers, items, b, a, hint);
    }
    match found {
        Some(i) if !offers[i].out_of_stock() => (Some(i), Some(offers[i].result.clone())),
        _ => (active, None),
    }
}

/// `RandomSequence(worldSeed ^ salt, id)` with the default salt 0.
pub fn sequence_random(world_seed: i64, id: &str) -> XoroshiroRandom {
    const SILVER: u64 = 0x6a09_e667_f3bc_c909;
    const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;
    let lo = world_seed as u64 ^ SILVER;
    let hi = lo.wrapping_add(GOLDEN);
    let key = seed_from_hash(id);
    XoroshiroRandom::from_state(mix_stafford13(lo ^ key[0]), mix_stafford13(hi ^ key[1]))
}

/// What a trade screen's session changes besides the menu, for the caller.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// An experience orb of this value at the merchant (`rewardTradeXp`).
    Orb(i32),
    /// The villager reached this level (regeneration for 200 ticks).
    LevelUp(i32),
    /// `notifyTradeUpdated`: the merchant says yes (a result) or no, at
    /// this pitch.
    TradeUpdated(bool, f32),
    /// `MerchantMenu.playTradeSound` (a shift-clicked trade).
    TradeSound,
    /// A trade of this offer was made (`notifyTrade`), with the offer as
    /// it was right after that trade's use (before a level-up's prices).
    Traded(usize, Box<MerchantOffer>),
}
/// What the world lends a trading session for offers made while it is open.
pub struct TradeEnv<'a> {
    pub trades: &'a Trades,
    pub enchantments: &'a Enchantments,
    pub maps: Option<&'a dyn MapMaker>,
}
/// The merchant side of an open trading screen: `AbstractVillager` /
/// `Villager` / `WanderingTrader` as `MerchantMenu` sees it (offers,
/// experience, level-ups, special prices for the trading player) and the
/// `MerchantContainer` state (selection hint, active offer, future xp).
#[derive(Clone, Debug)]
pub struct Session {
    pub offers: Vec<MerchantOffer>,
    pub xp: i32,
    pub level: i32,
    /// A villager (progress bar, restocks, level-ups), not a wandering trader.
    pub villager: bool,
    /// `minecraft:` ids of the profession and villager type.
    pub profession: String,
    pub variant: String,
    /// The merchant's own random (`rewardTradeXp`).
    pub random: horizon_core::random::LegacyRandom,
    pub origin: [f64; 3],
    /// The trading player's reputation and Hero of the Village amplifier.
    pub reputation: i32,
    pub hero: Option<i32>,
    /// Trade set sequences the session may draw from (the next levels'), lent
    /// by the world's `RandomSequences` and given back when it closes.
    pub sequences: std::collections::BTreeMap<String, XoroshiroRandom>,
    pub selection_hint: usize,
    pub active: Option<usize>,
    pub future_xp: i32,
    /// `Mob.ambientSoundTime`.
    pub ambient_sound_time: i32,
    /// `Villager.lastTradedPlayer` is set: the TRADE reputation event is due.
    pub last_traded: bool,
    /// `Villager.updateMerchantTimer`: ticks left before the pending level-up.
    pub update_merchant_timer: i32,
    /// `Villager.increaseProfessionLevelOnUpdate`.
    pub increase_profession_level_on_update: bool,
    pub events: Vec<Event>,
}
impl Session {
    pub fn new(offers: Vec<MerchantOffer>, villager: bool) -> Self {
        Self {
            offers,
            xp: 0,
            level: 1,
            villager,
            profession: String::new(),
            variant: "minecraft:plains".into(),
            random: horizon_core::random::LegacyRandom::new(0),
            origin: [0.0; 3],
            reputation: 0,
            hero: None,
            sequences: Default::default(),
            selection_hint: 0,
            active: None,
            future_xp: 0,
            ambient_sound_time: 0,
            last_traded: false,
            update_merchant_timer: 0,
            increase_profession_level_on_update: false,
            events: Vec::new(),
        }
    }
    /// `Merchant.showProgressBar` / `canRestock`.
    pub fn show_progress(&self) -> bool {
        self.villager
    }
    /// The trade sets whose sequences a villager of `profession` at `level`
    /// may draw while trading: those of the levels above it.
    pub fn sequences_needed(trades: &Trades, profession: &str, level: i32) -> Vec<String> {
        (level + 1..=5)
            .filter_map(|l| trades.sequence(&Trades::set_for(profession, l)))
            .collect()
    }
    /// `Villager.updateSpecialPrices` for the trading player.
    pub fn update_special_prices(&mut self) {
        if self.villager {
            update_special_prices(&mut self.offers, self.reputation, self.hero);
        }
    }
    /// `AbstractVillager.notifyTrade`: the offer's use, then `rewardTradeXp`.
    /// A level-up is deferred to the villager's `customServerAiStep` timer
    /// (40 ticks), so no prices are recomputed here; always false.
    pub fn notify_trade(
        &mut self,
        index: usize,
        _env: Option<&TradeEnv<'_>>,
        _items: &Items,
    ) -> bool {
        let Some(offer) = self.offers.get_mut(index) else {
            return false;
        };
        offer.uses += 1;
        let offer = offer.clone();
        self.ambient_sound_time = -80;
        self.events
            .push(Event::Traded(index, Box::new(offer.clone())));
        if self.villager {
            let mut pop = 3 + self.random.next_int_bound(4).unwrap_or(0);
            self.xp += offer.xp;
            self.last_traded = true;
            if can_level_up(self.level) && self.xp >= max_xp(self.level) {
                self.update_merchant_timer = 40;
                self.increase_profession_level_on_update = true;
                pop += 5;
            }
            if offer.reward_exp {
                self.events.push(Event::Orb(pop));
            }
        } else if offer.reward_exp {
            let pop = 3 + self.random.next_int_bound(4).unwrap_or(0);
            self.events.push(Event::Orb(pop));
        }
        false
    }
    /// `AbstractVillager.notifyTradeUpdated`.
    pub fn notify_trade_updated(&mut self, has_result: bool) {
        if self.ambient_sound_time > -80 + 20 {
            self.ambient_sound_time = -80;
            let pitch = self.voice_pitch();
            self.events.push(Event::TradeUpdated(has_result, pitch));
        }
    }
    /// `LivingEntity.getVoicePitch` of an adult merchant.
    pub fn voice_pitch(&mut self) -> f32 {
        (self.random.next_float() - self.random.next_float()) * 0.2 + 1.0
    }
}

/// The trade registries.
pub struct Trades {
    pub trades: HashMap<String, Value>,
    /// villager_trade tags, ordered.
    pub tags: HashMap<String, Vec<String>>,
    pub sets: HashMap<String, Value>,
    /// potion tags, ordered (`set_random_potion` options).
    pub potion_tags: HashMap<String, Vec<String>>,
}
/// The `.json` files under `dir` as `minecraft:<path>` ids, through `json_folder` (from the
/// prepared data file when there is one); a file that doesn't parse is left out.
fn walk(dir: &Path, out: &mut HashMap<String, Value>) {
    let Ok(folder) = horizon_world::json_folder::read(dir) else {
        return;
    };
    for file in &folder.files {
        if let Ok(value) = serde_json::from_slice(file.bytes().unwrap_or_default()) {
            out.insert(format!("minecraft:{}", file.name), value);
        }
    }
}
impl Trades {
    /// Load from a resource root; `overlay` (the world's data packs'
    /// content files) merges over it, the way a pack stack layers
    /// (`SimpleJsonResourceReloadListener`, `TagLoader`).
    pub fn load(root: &Path, overlay: &horizon_world::loot::PackOverlay) -> Self {
        let data = root.join("data/minecraft");
        let (mut trades, mut raw_tags, mut sets) = (HashMap::new(), HashMap::new(), HashMap::new());
        walk(&data.join("villager_trade"), &mut trades);
        walk(&data.join("tags/villager_trade"), &mut raw_tags);
        walk(&data.join("trade_set"), &mut sets);
        let mut raw_potions = HashMap::new();
        walk(&data.join("tags/potion"), &mut raw_potions);
        // The packs' trade files: a trade or set's top pack file replaces
        // the game's own (`SimpleJsonResourceReloadListener` sees one
        // resource per id), a tag's entries join in pack order with a
        // `replace` file dropping the lower sources' (`TagLoader.load`).
        for (id, files) in overlay.kind("villager_trade") {
            if let Ok(v) = serde_json::from_slice(PackOverlay::top(files)) {
                trades.insert(id.to_owned(), v);
            }
        }
        for (id, files) in overlay.kind("trade_set") {
            if let Ok(v) = serde_json::from_slice(PackOverlay::top(files)) {
                sets.insert(id.to_owned(), v);
            }
        }
        let values = |v: Value| -> Vec<String> {
            v["values"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e.as_str().map(str::to_owned))
                .collect()
        };
        let mut raw_potions: HashMap<String, Vec<String>> = raw_potions
            .into_iter()
            .map(|(k, v)| (k, values(v)))
            .collect();
        let mut raw: HashMap<String, Vec<String>> = raw_tags
            .into_iter()
            .map(|(k, v)| {
                (
                    k,
                    v["values"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|e| e.as_str().map(str::to_owned))
                        .collect(),
                )
            })
            .collect();
        for (registry, raw) in [("villager_trade", &mut raw), ("potion", &mut raw_potions)] {
            for (id, files) in overlay.tag_kind(registry) {
                let slot = raw.entry(id).or_default();
                for bytes in files {
                    let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
                        continue;
                    };
                    if v["replace"].as_bool() == Some(true) {
                        slot.clear();
                    }
                    if let Some(vs) = v["values"].as_array() {
                        slot.extend(vs.iter().filter_map(|e| e.as_str().map(str::to_owned)));
                    }
                }
            }
        }
        fn expand(
            name: &str,
            raw: &HashMap<String, Vec<String>>,
            out: &mut Vec<String>,
            depth: u32,
        ) {
            for v in raw.get(name).into_iter().flatten() {
                match v.strip_prefix('#') {
                    Some(t) if depth < 16 => expand(t, raw, out, depth + 1),
                    Some(_) => {}
                    None if !out.contains(v) => out.push(v.clone()),
                    None => {}
                }
            }
        }
        let expand_all = |raw: &HashMap<String, Vec<String>>| {
            raw.keys()
                .map(|k| {
                    let mut v = Vec::new();
                    expand(k, raw, &mut v, 0);
                    (k.clone(), v)
                })
                .collect()
        };
        Self {
            trades,
            tags: expand_all(&raw),
            sets,
            potion_tags: expand_all(&raw_potions),
        }
    }
    /// The random sequence of a trade set (`TradeSet.randomSequence`).
    pub fn sequence(&self, set_id: &str) -> Option<String> {
        self.sets
            .get(set_id)?
            .get("random_sequence")?
            .as_str()
            .map(str::to_owned)
    }
    /// Every trade set's random sequence, sorted.
    pub fn sequences(&self) -> Vec<String> {
        let mut v: Vec<String> = self.sets.keys().filter_map(|k| self.sequence(k)).collect();
        v.sort();
        v
    }
    /// `VillagerProfession.getTrades(level)`.
    pub fn set_for(profession: &str, level: i32) -> String {
        format!(
            "minecraft:{}/level_{level}",
            profession.trim_start_matches("minecraft:")
        )
    }
    fn trade_list(&self, spec: &Value) -> Vec<String> {
        match spec {
            Value::String(s) => match s.strip_prefix('#') {
                Some(tag) => self.tags.get(tag).cloned().unwrap_or_default(),
                None => vec![s.clone()],
            },
            Value::Array(a) => a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            _ => vec![],
        }
    }
    /// `AbstractVillager.addOffersFromTradeSet`.
    pub fn offers_from_set<R: RandomSource>(
        &self,
        ctx: &TradeContext<'_>,
        set_id: &str,
        random: &mut R,
    ) -> Vec<MerchantOffer> {
        let Some(set) = self.sets.get(set_id) else {
            return vec![];
        };
        let mut potential = self.trade_list(&set["trades"]);
        let amount = int_provider(&set["amount"], random);
        let duplicates = set["allow_duplicates"].as_bool().unwrap_or(false);
        let mut out = Vec::new();
        while (out.len() as i32) < amount && !potential.is_empty() {
            let roll = random.next_int_bound(potential.len() as i32).unwrap_or(0) as usize;
            let id = if duplicates {
                potential[roll].clone()
            } else {
                potential.remove(roll)
            };
            match self
                .trades
                .get(&id)
                .and_then(|t| self.offer_from(ctx, t, random))
            {
                Some(o) => out.push(o),
                None if duplicates => {
                    potential.remove(roll);
                }
                None => {}
            }
        }
        out
    }
}
/// What a villager trade's loot context provides.
pub struct TradeContext<'a> {
    pub items: &'a Items,
    pub enchantments: &'a Enchantments,
    /// Villager type (`minecraft:plains`, ...), for `merchant_predicate`.
    pub variant: &'a str,
    /// The merchant's position (the loot context's origin).
    pub origin: [f64; 3],
    /// Finds structures for exploration maps; None finds nothing.
    pub maps: Option<&'a dyn MapMaker>,
}
/// `ExplorationMapFunction`: `ServerLevel.findNearestMapStructure` and the
/// map it makes, for the world the merchant is in.
pub trait MapMaker {
    /// The map for the nearest structure in `destination` (a structure tag)
    /// within `radius` chunks of `origin`, or the stack unchanged when none is
    /// found.
    fn exploration_map(
        &self,
        stack: ItemStack,
        map: &ExplorationMap,
        origin: [f64; 3],
    ) -> ItemStack;
}
/// An `exploration_map` function's settings.
pub use horizon_world::loot::ExplorationMap;
fn int_provider<R: RandomSource>(v: &Value, random: &mut R) -> i32 {
    match v {
        Value::Number(n) => n.as_i64().unwrap_or(0) as i32,
        Value::Object(o) => match o.get("type").and_then(Value::as_str).unwrap_or("") {
            "minecraft:uniform" => {
                let (min, max) = (
                    o["min"].as_i64().unwrap_or(0) as i32,
                    o["max"].as_i64().unwrap_or(0) as i32,
                );
                if min >= max {
                    min
                } else {
                    min + random.next_int_bound(max - min + 1).unwrap_or(0)
                }
            }
            "minecraft:constant" => o["value"].as_i64().unwrap_or(0) as i32,
            // Sum: inputs in order, summed in a long and clamped.
            "minecraft:add" => {
                let mut total = 0i64;
                for input in o["inputs"].as_array().into_iter().flatten() {
                    total += i64::from(int_provider(input, random));
                }
                total.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
            }
            "minecraft:binomial" => {
                let n = int_provider(&o["n"], random);
                let p = float_provider(&o["p"], random);
                (0..n).filter(|_| random.next_float() < p).count() as i32
            }
            _ => o.get("value").and_then(Value::as_i64).unwrap_or(0) as i32,
        },
        _ => 0,
    }
}
fn float_provider<R: RandomSource>(v: &Value, random: &mut R) -> f32 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0) as f32,
        Value::Object(o) => match o.get("type").and_then(Value::as_str).unwrap_or("") {
            "minecraft:uniform" => {
                let min = float_provider(&o["min"], random);
                let max = float_provider(&o["max"], random);
                // Mth.randomBetween
                random.next_float() * (max - min) + min
            }
            _ => o.get("value").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        },
        _ => 0.0,
    }
}
/// `MobEffect.isInstantaneous`.
fn instantaneous(effect: &str) -> bool {
    matches!(
        effect,
        "minecraft:saturation" | "minecraft:instant_health" | "minecraft:instant_damage"
    )
}
fn cost(items: &Items, v: &Value, additional: i32) -> ItemCost {
    let id = v["id"].as_str().unwrap_or("minecraft:air");
    let max = items.get(id).map_or(64, |i| i.max_stack) as i32;
    let count = (v["count"].as_i64().unwrap_or(1) as i32 + additional).clamp(0, max);
    let mut stack = ItemStack::new(id, count as u32);
    if let Some(potion) = v["components"]["minecraft:potion_contents"]["potion"].as_str() {
        stack = stack.with_potion(potion);
    }
    ItemCost { stack }
}
fn variant_ok(pred: &Value, variant: &str) -> bool {
    match &pred["predicate"]["minecraft:predicates"]["minecraft:villager/variant"] {
        Value::String(s) => s == variant,
        Value::Array(a) => a.iter().any(|x| x.as_str() == Some(variant)),
        _ => true,
    }
}
impl Trades {
    /// `VillagerTrade.getOffer`.
    pub fn offer_from<R: RandomSource>(
        &self,
        ctx: &TradeContext<'_>,
        t: &Value,
        random: &mut R,
    ) -> Option<MerchantOffer> {
        if let Some(p) = t.get("merchant_predicate")
            && !variant_ok(p, ctx.variant)
        {
            return None;
        }
        let gives = &t["gives"];
        let mut result = ItemStack::new(
            gives["id"].as_str()?,
            gives["count"].as_u64().unwrap_or(1) as u32,
        );
        let mut additional = 0;
        let modifiers: Vec<&Value> = match &t["given_item_modifier"] {
            Value::Array(a) => a.iter().collect(),
            v @ Value::Object(_) => vec![v],
            _ => vec![],
        };
        for m in modifiers {
            let (stack, extra) = self.apply_modifier(ctx, m, result, random)?;
            result = stack;
            additional += extra;
        }
        if let Some(Value::String(tag)) = t.get("double_trade_price_enchantments")
            && result
                .stored_enchantments()
                .iter()
                .any(|(e, _)| ctx.enchantments.in_tag(tag, e))
        {
            additional *= 2;
        }
        let a = cost(ctx.items, &t["wants"], additional);
        if a.stack.count < 1 {
            return None;
        }
        let b = t.get("additional_wants").map(|w| cost(ctx.items, w, 0));
        if b.as_ref().is_some_and(|b| b.stack.count < 1) {
            return None;
        }
        let max_uses = match t.get("max_uses") {
            Some(v) => int_provider(v, random),
            None => 4,
        };
        let xp = match t.get("xp") {
            Some(v) => int_provider(v, random),
            None => 1,
        };
        let discount = match t.get("reputation_discount") {
            Some(v) => float_provider(v, random),
            None => 0.0,
        };
        Some(MerchantOffer {
            base_cost_a: a,
            cost_b: b,
            result,
            uses: 0,
            max_uses: max_uses.max(1),
            reward_exp: true,
            special_price_diff: 0,
            demand: 0,
            price_multiplier: discount.max(0.0),
            xp: xp.max(0),
        })
    }
    /// The loot functions trades use; None discards the offer.
    fn apply_modifier<R: RandomSource>(
        &self,
        ctx: &TradeContext<'_>,
        m: &Value,
        stack: ItemStack,
        random: &mut R,
    ) -> Option<(ItemStack, i32)> {
        let e = ctx.enchantments;
        let pool = |options: &Value| -> Vec<Arc<str>> {
            match options {
                Value::String(s) if s.starts_with('#') => e.tag(s).to_vec(),
                Value::String(s) => vec![Arc::from(s.as_str())],
                Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(Arc::from)).collect(),
                _ => e.list.iter().map(|x| x.id.clone()).collect(),
            }
        };
        match m["type"].as_str().or(m["function"].as_str()).unwrap_or("") {
            "minecraft:enchant_with_levels" => {
                let levels = int_provider(&m["levels"], random);
                // EnchantmentHelper.enchantItem on the loot context's random.
                let chosen = e.select(ctx.items, random, &stack.item, levels, &pool(&m["options"]));
                let mut out = if &*stack.item == "minecraft:book" {
                    ItemStack::new("minecraft:enchanted_book", stack.count)
                } else {
                    stack
                };
                for (id, l) in chosen {
                    out.enchant(&id, l);
                }
                let extra = if m["include_additional_cost_component"]
                    .as_bool()
                    .unwrap_or(false)
                    && levels > 0
                {
                    levels
                } else {
                    0
                };
                Some((out, extra))
            }
            "minecraft:enchant_randomly" => {
                let book = &*stack.item == "minecraft:book";
                let only_compatible = m["only_compatible"].as_bool().unwrap_or(true);
                let options: Vec<Arc<str>> = pool(&m["options"])
                    .into_iter()
                    .filter(|id| {
                        book || !only_compatible || e.can_enchant(ctx.items, id, &stack.item)
                    })
                    .collect();
                if options.is_empty() {
                    return Some((stack, 0));
                }
                let id = options[random.next_int_bound(options.len() as i32).unwrap_or(0) as usize]
                    .clone();
                let max = e.get(&id).map_or(1, |d| d.max_level) as i32;
                let level = if max <= 1 {
                    1
                } else {
                    1 + random.next_int_bound(max).unwrap_or(0)
                };
                let mut out = if book {
                    ItemStack::new("minecraft:enchanted_book", 1)
                } else {
                    stack
                };
                out.enchant(&id, level as u32);
                let extra = if m["include_additional_cost_component"]
                    .as_bool()
                    .unwrap_or(false)
                {
                    2 + random.next_int_bound(5 + level * 10).unwrap_or(0) + 3 * level
                } else {
                    0
                };
                Some((out, extra))
            }
            "minecraft:filtered" => {
                let filter = &m["item_filter"];
                let item_ok = filter["items"].as_str().is_none_or(|i| i == &*stack.item);
                let needs = |key: &str, have: bool| filter["predicates"].get(key).is_none() || have;
                let data = stack.data();
                let ok = item_ok
                    && needs("minecraft:enchantments", !stack.enchantments().is_empty())
                    && needs(
                        "minecraft:stored_enchantments",
                        !stack.stored_enchantments().is_empty(),
                    )
                    && needs(
                        "minecraft:dyed_color",
                        data.is_some_and(|d| d.dyed_color.is_some()),
                    )
                    && needs("minecraft:map_id", data.is_some_and(|d| d.map_id.is_some()));
                if ok {
                    Some((stack, 0))
                } else if m["on_fail"]["type"] == "minecraft:discard" {
                    None
                } else {
                    Some((stack, 0))
                }
            }
            "minecraft:set_potion" => Some((
                stack.with_potion(m["id"].as_str().unwrap_or("minecraft:water")),
                0,
            )),
            "minecraft:discard" => None,
            "minecraft:set_random_dyes" => {
                let rolls = int_provider(&m["number_of_dyes"], random);
                if rolls <= 0 {
                    return Some((stack, 0));
                }
                let dyes: Vec<usize> = (0..rolls)
                    .map(|_| random.next_int_bound(16).unwrap_or(0) as usize)
                    .collect();
                // DyedItemColor.applyDyes: one item, the colours mixed in.
                let current = stack.data().and_then(|d| d.dyed_color);
                let mut out = ItemStack { count: 1, ..stack };
                out.data_mut().dyed_color = Some(crate::crafting::apply_dyes(current, &dyes));
                Some((out, 0))
            }
            "minecraft:set_random_potion" => {
                let options: Vec<String> = match &m["options"] {
                    Value::String(s) => match s.strip_prefix('#') {
                        Some(tag) => self.potion_tags.get(tag).cloned().unwrap_or_default(),
                        None => vec![s.clone()],
                    },
                    Value::Array(a) => a
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect(),
                    _ => vec![],
                };
                if options.is_empty() {
                    return Some((stack, 0));
                }
                let pick = random.next_int_bound(options.len() as i32).unwrap_or(0) as usize;
                Some((stack.with_potion(&options[pick]), 0))
            }
            "minecraft:set_stew_effect" => {
                let effects = m["effects"].as_array().cloned().unwrap_or_default();
                if &*stack.item != "minecraft:suspicious_stew" || effects.is_empty() {
                    return Some((stack, 0));
                }
                let entry =
                    &effects[random.next_int_bound(effects.len() as i32).unwrap_or(0) as usize];
                let effect = entry["type"].as_str().unwrap_or("").to_owned();
                let mut duration = int_provider(&entry["duration"], random);
                if !instantaneous(&effect) {
                    duration *= 20;
                }
                let mut out = stack;
                let d = out.data_mut();
                // SuspiciousStewEffects.withEffectAdded
                d.stew_effects.push((Arc::from(effect.as_str()), duration));
                Some((out, 0))
            }
            "minecraft:exploration_map" => {
                let Some(maps) = ctx.maps else {
                    return Some((stack, 0));
                };
                let map = ExplorationMap::from_json(m);
                Some((maps.exploration_map(stack, &map, ctx.origin), 0))
            }
            _ => Some((stack, 0)),
        }
    }
}

/// 1.21.5's `VillagerTrades` (`TRADES` and `WANDERING_TRADER_TRADES`, the
/// trade-rebalance experiment's `EXPERIMENTAL_TRADES` aside): that version keeps
/// them in code, not in the `villager_trade` / `trade_set` registries of 26.x.
/// `merchant_1215.json` is what `VanillaTradesDump` reads from the listings'
/// fields; the listing classes' `getOffer` are [`Trades::listing_offer`].
fn legacy_table() -> &'static Value {
    static TABLE: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("merchant_1215.json"))
            .expect("merchant_1215.json is valid")
    })
}
impl Trades {
    /// No `trade_set` registry: the data is 1.21.5's, whose trades are in code.
    pub fn is_legacy(&self) -> bool {
        self.sets.is_empty()
    }
    /// `Villager.updateTrades`: two offers drawn from the listings of the
    /// villager's current level, with the villager's own random.
    pub fn legacy_level_offers<R: RandomSource>(
        &self,
        ctx: &TradeContext<'_>,
        profession: &str,
        level: i32,
        random: &mut R,
    ) -> Vec<MerchantOffer> {
        let profession = profession.trim_start_matches("minecraft:");
        let Some(listings) =
            legacy_table()["professions"][profession][level.to_string()].as_array()
        else {
            return Vec::new();
        };
        self.add_offers_from_listings(ctx, listings, 2, random)
    }
    /// `WanderingTrader.updateTrades`.
    pub fn legacy_wandering_offers<R: RandomSource>(
        &self,
        ctx: &TradeContext<'_>,
        random: &mut R,
    ) -> Vec<MerchantOffer> {
        let mut out = Vec::new();
        for pair in legacy_table()["wandering"].as_array().into_iter().flatten() {
            let count = pair["count"].as_i64().unwrap_or(0) as i32;
            if let Some(listings) = pair["listings"].as_array() {
                out.extend(self.add_offers_from_listings(ctx, listings, count, random));
            }
        }
        out
    }
    /// `AbstractVillager.addOffersFromItemListings`.
    fn add_offers_from_listings<R: RandomSource>(
        &self,
        ctx: &TradeContext<'_>,
        listings: &[Value],
        count: i32,
        random: &mut R,
    ) -> Vec<MerchantOffer> {
        let mut remaining: Vec<&Value> = listings.iter().collect();
        let mut out = Vec::new();
        while (out.len() as i32) < count && !remaining.is_empty() {
            let roll = random.next_int_bound(remaining.len() as i32).unwrap_or(0) as usize;
            let listing = remaining.remove(roll);
            if let Some(offer) = self.listing_offer(ctx, listing, random) {
                out.push(offer);
            }
        }
        out
    }
    /// The `ItemListing.getOffer` of one listing class.
    fn listing_offer<R: RandomSource>(
        &self,
        ctx: &TradeContext<'_>,
        l: &Value,
        random: &mut R,
    ) -> Option<MerchantOffer> {
        let int = |key: &str| l[key].as_i64().unwrap_or(0) as i32;
        let stack = |v: &Value| {
            let mut s = ItemStack::new(
                v["item"].as_str().unwrap_or("minecraft:air"),
                v["count"].as_u64().unwrap_or(1) as u32,
            );
            if let Some(potion) = v["potion"].as_str() {
                s = s.with_potion(potion);
            }
            s
        };
        let offer = |a: ItemStack,
                     b: Option<ItemStack>,
                     result: ItemStack,
                     max_uses: i32,
                     xp: i32,
                     multiplier: f32| MerchantOffer {
            base_cost_a: ItemCost { stack: a },
            cost_b: b.map(|stack| ItemCost { stack }),
            result,
            uses: 0,
            max_uses,
            reward_exp: true,
            special_price_diff: 0,
            demand: 0,
            price_multiplier: multiplier,
            xp,
        };
        let emeralds = |n: i32| ItemStack::new("minecraft:emerald", n.max(0) as u32);
        let multiplier = l["priceMultiplier"].as_f64().unwrap_or(0.05) as f32;
        match l["type"].as_str()? {
            "EmeraldForItems" => Some(offer(
                stack(&l["itemStack"]),
                None,
                emeralds(int("emeraldAmount")),
                int("maxUses"),
                int("villagerXp"),
                multiplier,
            )),
            "ItemsForEmeralds" => Some(offer(
                emeralds(int("emeraldCost")),
                None,
                stack(&l["itemStack"]),
                int("maxUses"),
                int("villagerXp"),
                multiplier,
            )),
            "ItemsAndEmeraldsToItems" => Some(offer(
                emeralds(int("emeraldCost")),
                Some(stack(&l["fromItem"])),
                stack(&l["toItem"]),
                int("maxUses"),
                int("villagerXp"),
                multiplier,
            )),
            "SuspiciousStewForEmerald" => {
                let mut result = ItemStack::new("minecraft:suspicious_stew", 1);
                for e in l["effects"].as_array().into_iter().flatten() {
                    result.data_mut().stew_effects.push((
                        Arc::from(e["effect"].as_str().unwrap_or("")),
                        e["duration"].as_i64().unwrap_or(0) as i32,
                    ));
                }
                Some(offer(emeralds(1), None, result, 12, int("xp"), multiplier))
            }
            "TippedArrowForItemsAndEmeralds" => {
                // Util.getRandom over the brewable potions with effects.
                let potions = legacy_table()["tipped_arrow_potions"].as_array()?;
                let pick = random.next_int_bound(potions.len() as i32).unwrap_or(0) as usize;
                let result = ItemStack::new(
                    l["toItem"]["item"]
                        .as_str()
                        .unwrap_or("minecraft:tipped_arrow"),
                    int("toCount") as u32,
                )
                .with_potion(potions[pick].as_str().unwrap_or("minecraft:water"));
                Some(offer(
                    emeralds(int("emeraldCost")),
                    Some(ItemStack::new(
                        l["fromItem"].as_str().unwrap_or("minecraft:arrow"),
                        int("fromCount") as u32,
                    )),
                    result,
                    int("maxUses"),
                    int("villagerXp"),
                    multiplier,
                ))
            }
            "EmeraldsForVillagerTypeItem" => {
                let item = l["trades"][ctx.variant].as_str()?;
                Some(offer(
                    ItemStack::new(item, int("cost") as u32),
                    None,
                    emeralds(1),
                    int("maxUses"),
                    int("villagerXp"),
                    0.05,
                ))
            }
            "TypeSpecificTrade" => self.listing_offer(ctx, l["trades"].get(ctx.variant)?, random),
            "EnchantBookForEmeralds" => {
                let e = ctx.enchantments;
                let pool = e.tag(l["tradeableEnchantments"].as_str().unwrap_or(""));
                let (price, result) = if pool.is_empty() {
                    (1, ItemStack::new("minecraft:book", 1))
                } else {
                    // HolderSet.getRandomElement, then Mth.nextInt over the
                    // enchantment's levels within the listing's.
                    let id = pool[random.next_int_bound(pool.len() as i32).unwrap_or(0) as usize]
                        .clone();
                    let max_level = e.get(&id).map_or(1, |d| d.max_level) as i32;
                    let low = 1.max(int("minLevel"));
                    let high = max_level.min(int("maxLevel"));
                    let level = if low >= high {
                        low
                    } else {
                        random.next_int_bound(high - low + 1).unwrap_or(0) + low
                    };
                    let mut book = ItemStack::new("minecraft:enchanted_book", 1);
                    book.enchant(&id, level as u32);
                    let mut price =
                        2 + random.next_int_bound(5 + level * 10).unwrap_or(0) + 3 * level;
                    if e.in_tag("minecraft:double_trade_price", &id) {
                        price *= 2;
                    }
                    (price.min(64), book)
                };
                Some(offer(
                    emeralds(price),
                    Some(ItemStack::new("minecraft:book", 1)),
                    result,
                    12,
                    int("villagerXp"),
                    0.2,
                ))
            }
            "EnchantedItemForEmeralds" => {
                let levels = 5 + random.next_int_bound(15).unwrap_or(0);
                let item = l["itemStack"]["item"].as_str()?;
                let pool = ctx
                    .enchantments
                    .tag("minecraft:on_traded_equipment")
                    .to_vec();
                let chosen = ctx
                    .enchantments
                    .select(ctx.items, random, item, levels, &pool);
                let mut result = ItemStack::new(item, 1);
                for (id, level) in chosen {
                    result.enchant(&id, level);
                }
                Some(offer(
                    emeralds((int("baseEmeraldCost") + levels).min(64)),
                    None,
                    result,
                    int("maxUses"),
                    int("villagerXp"),
                    multiplier,
                ))
            }
            "DyedArmorForEmeralds" => {
                let mut dyes = vec![random.next_int_bound(16).unwrap_or(0) as usize];
                if random.next_float() > 0.7 {
                    dyes.push(random.next_int_bound(16).unwrap_or(0) as usize);
                }
                if random.next_float() > 0.8 {
                    dyes.push(random.next_int_bound(16).unwrap_or(0) as usize);
                }
                let mut result = ItemStack::new(l["item"].as_str()?, 1);
                result.data_mut().dyed_color = Some(crate::crafting::apply_dyes(None, &dyes));
                Some(offer(
                    emeralds(int("value")),
                    None,
                    result,
                    int("maxUses"),
                    int("villagerXp"),
                    0.2,
                ))
            }
            "TreasureMapForEmeralds" => {
                let maps = ctx.maps?;
                let map = ExplorationMap {
                    destination: l["destination"]
                        .as_str()?
                        .trim_start_matches('#')
                        .to_owned(),
                    decoration: l["destinationType"]
                        .as_str()
                        .unwrap_or("minecraft:mansion")
                        .to_owned(),
                    zoom: 2,
                    search_radius: 100,
                    skip_existing_chunks: true,
                };
                let plain = ItemStack::new("minecraft:filled_map", 1);
                let mut result = maps.exploration_map(plain.clone(), &map, ctx.origin);
                // The structure was not found: the stack comes back as it was.
                if result == plain {
                    return None;
                }
                result.data_mut().other.push((
                    "minecraft:item_name".into(),
                    horizon_world::nbt::Tag::compound([(
                        "translate",
                        horizon_world::nbt::Tag::String(
                            l["displayName"].as_str().unwrap_or("").into(),
                        ),
                    )]),
                ));
                Some(offer(
                    emeralds(int("emeraldCost")),
                    Some(ItemStack::new("minecraft:compass", 1)),
                    result,
                    int("maxUses"),
                    int("villagerXp"),
                    0.2,
                ))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn items() -> Items {
        Items::for_tests(HashMap::new())
    }
    fn offer(cost: u32, b: Option<u32>) -> MerchantOffer {
        MerchantOffer {
            base_cost_a: ItemCost {
                stack: ItemStack::new("minecraft:emerald", cost),
            },
            cost_b: b.map(|n| ItemCost {
                stack: ItemStack::new("minecraft:book", n),
            }),
            result: ItemStack::new("minecraft:iron_boots", 1),
            uses: 0,
            max_uses: 12,
            reward_exp: true,
            special_price_diff: 0,
            demand: 0,
            price_multiplier: 0.2,
            xp: 1,
        }
    }

    /// A shift-click trades several times in one session: each `Traded`
    /// event keeps the offer as it was right after its own trade, which is
    /// what the mods hear (`TradeWithVillagerEvent` per `onTake`).
    #[test]
    fn each_trade_event_keeps_its_own_offer() {
        let items = items();
        let mut s = Session::new(vec![offer(4, None), offer(2, None)], false);
        s.notify_trade(1, None, &items);
        s.notify_trade(1, None, &items);
        s.notify_trade(0, None, &items);
        let seen: Vec<_> = s
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Traded(i, o) => Some((*i, o.uses, o.base_cost_a.stack.count)),
                _ => None,
            })
            .collect();
        assert_eq!(seen, [(1, 1, 2), (1, 2, 2), (0, 1, 4)]);
        assert_eq!((s.offers[0].uses, s.offers[1].uses), (1, 2));
    }

    #[test]
    fn demand_raises_prices() {
        let items = items();
        let mut o = offer(4, None);
        assert_eq!(o.cost_a_count(&items), 4);
        o.uses = 12;
        o.update_demand();
        assert_eq!(o.demand, 12);
        // 4 + floor(4 * 12 * 0.2) = 13.
        assert_eq!(o.cost_a_count(&items), 13);
        o.special_price_diff = -20;
        assert_eq!(o.cost_a_count(&items), 1);
    }

    #[test]
    fn restocks_twice_a_day() {
        let mut t = Trader {
            offers: vec![offer(4, None)],
            ..Default::default()
        };
        assert!(!t.should_restock(100, 1000), "nothing used yet");
        assert_eq!(t.check_day, 1000, "the full day time is stamped");
        t.offers[0].uses = 12;
        assert!(t.should_restock(100, 1000));
        t.restock(100);
        assert_eq!(
            (t.offers[0].uses, t.offers[0].demand, t.restocks_today),
            (0, 12, 1)
        );
        t.offers[0].uses = 1;
        // The second restock needs 2400 ticks since the first.
        assert!(!t.should_restock(2000, 2000));
        assert!(t.should_restock(2600, 2600));
        t.restock(2600);
        t.offers[0].uses = 1;
        assert!(!t.should_restock(6000, 6000), "two a day");
        // A new day resets the count and catches up on demand.
        assert!(t.should_restock(30000, 24000));
        assert_eq!(t.restocks_today, 0);
    }

    /// 1.21.5 stamps `lastRestockCheckDayTime` with the level's full day time
    /// and compares the day of `div_euclid(24000)`, not raw times or a day
    /// number passed in place of the time.
    #[test]
    fn restock_day_check_uses_full_day_times() {
        let mut t = Trader {
            last_restock: 40_000,
            check_day: 25_000,
            ..Default::default()
        };
        // Same day (day 1): neither 12 000 ticks nor a new day.
        assert!(!t.restock_is_new_day(40_000, 30_000));
        // Day 2 is a new day even before the 12 000-tick mark.
        assert!(t.restock_is_new_day(40_000, 49_000));
        // `should_restock` stamps the full time even when it does not restock.
        let mut t = Trader {
            offers: vec![offer(4, None)],
            last_restock: 40_000,
            check_day: 25_000,
            ..Default::default()
        };
        assert!(!t.should_restock(40_000, 30_000));
        assert_eq!(t.check_day, 30_000);
    }

    /// `Villager.rewardTradeXp` with the threshold reached: the 40-tick
    /// `updateMerchantTimer` and `increaseProfessionLevelOnUpdate` are set
    /// (with +5 to the orb), but the level and offers stay as they are until
    /// the deferred career increase.
    #[test]
    fn trade_xp_defers_the_level_up_to_the_custom_ai_timer() {
        let items = items();
        let mut s = Session::new(vec![offer(4, None)], true);
        s.xp = 9;
        let mut expected_pop = {
            let mut r = s.random.clone();
            3 + r.next_int_bound(4).unwrap_or(0)
        };
        assert!(!s.notify_trade(0, None, &items));
        assert_eq!(
            (
                s.xp,
                s.level,
                s.update_merchant_timer,
                s.increase_profession_level_on_update
            ),
            (10, 1, 40, true)
        );
        assert_eq!(s.offers.len(), 1, "no next-level offers yet");
        assert!(
            !s.events
                .iter()
                .any(|e| matches!(e, Event::LevelUp(_))),
            "no immediate level-up event"
        );
        expected_pop += 5;
        assert!(matches!(
            s.events.as_slice(),
            [Event::Traded(0, _), Event::Orb(pop)] if *pop == expected_pop
        ));
        // A second trade while the level-up is still pending sets the timer
        // again and takes the +5 orb bonus again (the level has not moved).
        let mut r = s.random.clone();
        let second_pop = 3 + r.next_int_bound(4).unwrap_or(0) + 5;
        assert!(!s.notify_trade(0, None, &items));
        assert_eq!((s.xp, s.level, s.update_merchant_timer), (11, 1, 40));
        assert!(s.events.iter().any(|e| matches!(e, Event::Orb(v) if *v == second_pop)));
        assert_eq!(s.offers.len(), 1);
    }

    #[test]
    fn payment_and_selection() {
        let items = items();
        let offers = vec![offer(5, None), offer(1, Some(1))];
        let mut a = Some(ItemStack::new("minecraft:emerald", 6));
        let mut b = None;
        assert_eq!(
            sell_item(&offers, &items, a.as_ref(), b.as_ref(), None).0,
            Some(0)
        );
        assert!(offers[0].take(&items, &mut a, &mut b));
        assert_eq!(a.as_ref().unwrap().count, 1);
        // Payment in the second slot only still matches (A and B swap).
        let book = Some(ItemStack::new("minecraft:book", 1));
        let (i, r) = sell_item(
            &offers,
            &items,
            None,
            Some(&ItemStack::new("minecraft:emerald", 5)),
            None,
        );
        assert_eq!(
            (i, r.map(|r| r.item)),
            (Some(0), Some(Arc::from("minecraft:iron_boots")))
        );
        assert_eq!(
            sell_item(&offers, &items, a.as_ref(), book.as_ref(), Some(1)).0,
            Some(1)
        );
        let mut out = offers[0].clone();
        out.uses = 12;
        assert_eq!(
            sell_item(
                &[out],
                &items,
                Some(&ItemStack::new("minecraft:emerald", 5)),
                None,
                None
            )
            .1,
            None
        );
    }

    #[test]
    fn sequence_random_is_stable() {
        let mut a = sequence_random(12345, "minecraft:trade_set/armorer/level_1");
        let mut b = sequence_random(12345, "minecraft:trade_set/armorer/level_1");
        let mut c = sequence_random(12345, "minecraft:trade_set/butcher/level_1");
        let (x, y, z) = (a.next_long(), b.next_long(), c.next_long());
        assert_eq!(x, y);
        assert_ne!(x, z);
        assert_eq!(min_xp(2), 10);
        assert_eq!(max_xp(2), 70);
        assert!(!can_level_up(5));
    }

    #[test]
    fn reputation_and_heroes_lower_prices() {
        let items = items();
        let mut offers = vec![offer(10, None), offer(1, None)];
        // Reputation 50 with a 0.2 multiplier: 10 off, floored per offer.
        update_special_prices(&mut offers, 50, None);
        assert_eq!(offers[0].special_price_diff, -10);
        assert_eq!(offers[0].cost_a_count(&items), 1);
        assert_eq!(offers[1].special_price_diff, -10);
        // Bad reputation raises the price (-30 * 0.2 = -6 floors to -6).
        update_special_prices(&mut offers, -30, None);
        assert_eq!(offers[0].special_price_diff, 6);
        assert_eq!(offers[0].cost_a_count(&items), 16);
        // Hero of the Village I: 0.3 * 10 = 3 off, at least 1.
        update_special_prices(&mut offers, 0, Some(0));
        assert_eq!(offers[0].special_price_diff, -3);
        assert_eq!(offers[1].special_price_diff, -1);
        // Level III: 0.3 + 0.125 = 0.425 -> 4 off a ten emerald price.
        update_special_prices(&mut offers, 0, Some(2));
        assert_eq!(offers[0].special_price_diff, -4);
        // Both stack, from scratch each time.
        update_special_prices(&mut offers, 25, Some(0));
        assert_eq!(offers[0].special_price_diff, -5 - 3);
        update_special_prices(&mut offers, 0, None);
        assert_eq!(offers[0].special_price_diff, 0);
    }
    /// 1.21.5's trades are in code: every profession's levels give offers
    /// from `getOffer` on the villager's own random, and the type-specific
    /// listings follow the villager type.
    #[test]
    fn legacy_trades_follow_villager_trades() {
        let items = items();
        let e = crate::enchant::tests::sample();
        let t = Trades {
            trades: HashMap::new(),
            tags: HashMap::new(),
            sets: HashMap::new(),
            potion_tags: HashMap::new(),
        };
        assert!(t.is_legacy());
        let ctx = TradeContext {
            items: &items,
            enchantments: &e,
            variant: "minecraft:desert",
            origin: [0.0; 3],
            maps: None,
        };
        let mut random = horizon_core::random::LegacyRandom::new(7);
        // Farmer level 1: wheat, potato, carrot, beetroot for emeralds, bread
        // for an emerald; two of them.
        let offers = t.legacy_level_offers(&ctx, "minecraft:farmer", 1, &mut random);
        assert_eq!(offers.len(), 2);
        for o in &offers {
            let emerald = |s: &ItemStack| &*s.item == "minecraft:emerald";
            assert!(emerald(&o.base_cost_a.stack) || emerald(&o.result));
            assert_eq!(o.xp, if emerald(&o.result) { 2 } else { 1 });
            assert!(o.max_uses == 16);
        }
        // Level 5 fisherman: the boat follows the villager type.
        let fisher = legacy_table()["professions"]["fisherman"]["5"]
            .as_array()
            .unwrap();
        let boat = fisher
            .iter()
            .find(|l| l["type"] == "EmeraldsForVillagerTypeItem")
            .unwrap();
        let offer = t.listing_offer(&ctx, boat, &mut random).unwrap();
        assert_eq!(&*offer.base_cost_a.stack.item, "minecraft:jungle_boat");
        assert_eq!((offer.max_uses, offer.xp), (12, 30));
        // Every listing of every profession and level is understood.
        for (profession, levels) in legacy_table()["professions"].as_object().unwrap() {
            for (level, listings) in levels.as_object().unwrap() {
                for l in listings.as_array().unwrap() {
                    let ty = l["type"].as_str().unwrap();
                    assert!(
                        matches!(
                            ty,
                            "EmeraldForItems"
                                | "ItemsForEmeralds"
                                | "ItemsAndEmeraldsToItems"
                                | "SuspiciousStewForEmerald"
                                | "EmeraldsForVillagerTypeItem"
                                | "TypeSpecificTrade"
                                | "EnchantBookForEmeralds"
                                | "EnchantedItemForEmeralds"
                                | "DyedArmorForEmeralds"
                                | "TreasureMapForEmeralds"
                                | "TippedArrowForItemsAndEmeralds"
                        ),
                        "{profession} {level}: {ty}"
                    );
                }
            }
        }
        // The wandering trader: 2 + 2 + 5 offers.
        let wandering = t.legacy_wandering_offers(&ctx, &mut random);
        assert_eq!(wandering.len(), 9);
    }
    #[test]
    fn offers_follow_the_trade_data() {
        let items = items();
        let e = crate::enchant::tests::sample();
        let mut trades = HashMap::new();
        trades.insert("minecraft:t/boots".into(), json!({"gives":{"id":"minecraft:iron_boots"},"max_uses":12,"reputation_discount":0.2,"wants":{"count":4,"id":"minecraft:emerald"}}));
        trades.insert("minecraft:t/helmet".into(), json!({"gives":{"id":"minecraft:iron_helmet"},"max_uses":12,"reputation_discount":0.2,"wants":{"count":5,"id":"minecraft:emerald"}}));
        trades.insert("minecraft:t/desert".into(), json!({"gives":{"id":"minecraft:sand"},"wants":{"id":"minecraft:emerald"},"merchant_predicate":{"entity":"this","predicate":{"minecraft:predicates":{"minecraft:villager/variant":"minecraft:desert"}},"type":"minecraft:entity_properties"}}));
        let mut tags = HashMap::new();
        tags.insert(
            "minecraft:t/level_1".into(),
            vec![
                "minecraft:t/boots".into(),
                "minecraft:t/helmet".into(),
                "minecraft:t/desert".into(),
            ],
        );
        let mut sets = HashMap::new();
        sets.insert(
            "minecraft:t/level_1".into(),
            json!({"amount": 5, "trades": "#minecraft:t/level_1"}),
        );
        let t = Trades {
            trades,
            tags,
            sets,
            potion_tags: HashMap::new(),
        };
        let ctx = TradeContext {
            items: &items,
            enchantments: &e,
            variant: "minecraft:plains",
            origin: [0.0; 3],
            maps: None,
        };
        let offers = t.offers_from_set(&ctx, "minecraft:t/level_1", &mut sequence_random(1, "x"));
        // The desert-only trade is skipped for a plains villager; no duplicates.
        assert_eq!(offers.len(), 2);
        assert_ne!(offers[0].result.item, offers[1].result.item);
        assert!(
            offers
                .iter()
                .all(|o| o.max_uses == 12 && (o.price_multiplier - 0.2).abs() < 1e-6)
        );
    }
}
