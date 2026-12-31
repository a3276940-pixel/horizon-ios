//! `/item` (ItemCommands) and `if items`: addressing the item
//! slots of the player, mobs, armor stands, item frames and containers.
use super::{Arg, Context, Game, R, Target, err};
use horizon_client::{
    command::{CommandError, args::ItemInput},
    containers::BlockEntity,
    furnace::FurnaceCooking,
    items::ItemStack,
    projectiles::ProjectileKind,
    scoreboard_cmd::Holder,
    text::Text,
};
use horizon_world::nbt::Tag;

/// One addressable slot.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::game) enum Slot {
    /// `inventory[0..36]`: hotbar then the main rows.
    Inv(usize),
    /// The selected hotbar slot as `weapon.mainhand` names it: the equipment's
    /// `setItemSlot`, where `hotbar.N` is the inventory's `setItem`.
    MainHand,
    /// `armor[0..4]` (head, chest, legs, feet).
    Armor(usize),
    Offhand,
    Ender(usize),
    /// A mob's equipment by name (`mainhand`, `offhand`, `head`, ...).
    Mob(u32, &'static str),
    /// A villager or wandering trader inventory slot (`AbstractVillager.getSlot`, id 300 + index).
    Villager(u32, usize),
    /// A chested horse's chest item (`AbstractChestedHorse.getSlot`, id 499).
    HorseChest(u32),
    /// A horse's chest inventory slot (`AbstractHorse.getSlot`, ids 500..514).
    Horse(u32, usize),
    /// An armor stand's equipment (`ArmorStand::SLOTS` index).
    Stand(u32, usize),
    Frame(u32),
    /// A dropped item's stack (`ItemEntity.getSlot(0)`).
    Item(u32),
    /// A chest or hopper minecart's slot (`ContainerEntity.getChestVehicleSlot`).
    Cart(u32, usize),
    /// An arrow's pickup stack (`AbstractArrow.getSlot(0)`), by projectile id.
    Projectile(u32),
    /// A fireball's drawn item (`Fireball.getSlot(0)`), by projectile id.
    Fireball(u32),
    /// A thrown trident's pickup stack (`AbstractArrow.getSlot(0)`, inherited).
    Trident(u32),
    Block([i32; 3], usize),
    /// A slot of another player (`for_player`): reached with their state in place.
    Guest(u32, Box<Slot>),
}
/// Whose slots a command addresses.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::game) enum Owner {
    Entity(Target),
    Block([i32; 3]),
}

/// The player's slot names and the inventory index each addresses.
fn player_slot_names() -> Vec<(String, usize)> {
    let mut v = Vec::new();
    for i in 0..36 {
        v.push((format!("container.{i}"), i));
    }
    for i in 0..9 {
        v.push((format!("hotbar.{i}"), i));
    }
    for i in 0..27 {
        v.push((format!("inventory.{i}"), 9 + i));
    }
    v
}
/// `name` against a group: `container.*` matches every `container.N`.
fn matches_name(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix(".*") {
        Some(prefix) => name.starts_with(&format!("{prefix}.")),
        None => pattern == name,
    }
}
/// `AbstractChestedHorse`: the species that carry a chest (donkeys, mules,
/// llamas and trader llamas).
fn is_chested_horse(species: horizon_client::mobs::Species) -> bool {
    use horizon_client::mobs::Species;
    matches!(species, Species::Donkey | Species::Mule)
        || horizon_client::mobs::llama::is_llama(species)
}
/// `AbstractChestedHorse.INV_CHEST_COUNT`: a chest holds three rows of five.
const HORSE_CHEST_SIZE: usize = 15;
/// `AbstractHorse.getInventorySize`: three rows of `getInventoryColumns()`
/// slots; only a chested donkey, mule or llama has any.
fn horse_inventory_size(m: &horizon_client::mobs::Mob) -> usize {
    crate::game::mount_menu::mount_columns(m) * 3
}

impl Game<'_> {
    /// The slots a name (or wildcard group) addresses on an owner.
    pub(in crate::game) fn slots_named(&mut self, owner: &Owner, name: &str) -> Vec<Slot> {
        if let Owner::Entity(Target::Guest(conn)) = *owner {
            let slots = self.for_player(Target::Guest(conn), |g| {
                g.slots_named(&Owner::Entity(Target::Player), name)
            });
            return slots
                .unwrap_or_default()
                .into_iter()
                .map(|s| Slot::Guest(conn, Box::new(s)))
                .collect();
        }
        let mut out = Vec::new();
        let mut add = |s: Slot| out.push(s);
        match owner {
            Owner::Block(p) => {
                let size = self.block_container_size(*p).unwrap_or(0);
                for i in 0..size {
                    if matches_name(name, &format!("container.{i}")) {
                        add(Slot::Block(*p, i));
                    }
                }
            }
            Owner::Entity(Target::Player) => {
                for (n, i) in player_slot_names() {
                    if matches_name(name, &n) {
                        add(Slot::Inv(i));
                    }
                }
                for (i, n) in ["armor.head", "armor.chest", "armor.legs", "armor.feet"]
                    .into_iter()
                    .enumerate()
                {
                    if matches_name(name, n) {
                        add(Slot::Armor(i));
                    }
                }
                if matches_name(name, "weapon") || matches_name(name, "weapon.mainhand") {
                    add(Slot::MainHand);
                }
                if matches_name(name, "weapon.offhand") {
                    add(Slot::Offhand);
                }
                for i in 0..27 {
                    if matches_name(name, &format!("enderchest.{i}")) {
                        add(Slot::Ender(i));
                    }
                }
            }
            Owner::Entity(Target::Mob(id)) => {
                for (n, key) in [
                    ("weapon", "mainhand"),
                    ("weapon.mainhand", "mainhand"),
                    ("weapon.offhand", "offhand"),
                    ("armor.head", "head"),
                    ("armor.chest", "chest"),
                    ("armor.legs", "legs"),
                    ("armor.feet", "feet"),
                    ("armor.body", "body"),
                    ("saddle", "saddle"),
                ] {
                    if matches_name(name, n) {
                        add(Slot::Mob(*id, key));
                    }
                }
                // AbstractVillager.getSlot: inventory slots `villager.N` (ids 300..307).
                let villager = self.mobs.iter().find(|m| m.id == *id).is_some_and(|m| {
                    matches!(
                        m.species(),
                        horizon_client::mobs::Species::Villager
                            | horizon_client::mobs::Species::WanderingTrader
                    )
                });
                if villager {
                    for i in 0..8 {
                        if matches_name(name, &format!("villager.{i}")) {
                            add(Slot::Villager(*id, i));
                        }
                    }
                }
                let mob = self.mobs.iter().find(|m| m.id == *id);
                // AbstractChestedHorse.getSlot(499): `horse.chest` on
                // donkeys, mules, llamas and trader llamas.
                if name == "horse.chest" && mob.is_some_and(|m| is_chested_horse(m.species())) {
                    add(Slot::HorseChest(*id));
                }
                // AbstractHorse.getSlot: `horse.N` (ids 500..514) addresses
                // the chest inventory; unchested and chestless species have
                // no slots.
                if let Some(m) = mob {
                    for i in 0..horse_inventory_size(m) {
                        if matches_name(name, &format!("horse.{i}")) {
                            add(Slot::Horse(*id, i));
                        }
                    }
                }
            }
            Owner::Entity(Target::Stand(id)) => {
                for (i, key) in horizon_client::entities::ArmorStand::SLOTS
                    .iter()
                    .enumerate()
                {
                    let aliases: &[&str] = match *key {
                        "mainhand" => &["weapon", "weapon.mainhand"],
                        "offhand" => &["weapon.offhand"],
                        "feet" => &["armor.feet"],
                        "legs" => &["armor.legs"],
                        "chest" => &["armor.chest"],
                        _ => &["armor.head"],
                    };
                    if aliases.iter().any(|a| matches_name(name, a)) {
                        add(Slot::Stand(*id, i));
                    }
                }
            }
            Owner::Entity(Target::Frame(id)) => {
                if matches_name(name, "container.0") || matches_name(name, "contents") {
                    add(Slot::Frame(*id));
                }
            }
            // `ItemEntity.getSlot(0)`: the dropped stack is entity slot 0, which
            // the 1.21.5 slot names `contents` and `container.0` both address.
            Owner::Entity(Target::Item(id)) => {
                if matches_name(name, "container.0") || matches_name(name, "contents") {
                    add(Slot::Item(*id));
                }
            }
            // `getChestVehicleSlot` takes any index below `getContainerSize`.
            Owner::Entity(Target::Cart(id)) => {
                let size = self
                    .carts
                    .iter()
                    .find(|c| c.id == *id)
                    .map_or(0, |c| c.kind.slots());
                for i in 0..size {
                    if matches_name(name, &format!("container.{i}")) {
                        add(Slot::Cart(*id, i));
                    }
                }
            }
            // `AbstractArrow.getSlot(0)` and `Fireball.getSlot(0)`: slot 0 (the
            // names `contents` and `container.0`) is the arrow's pickup stack or
            // the fireball's drawn item.
            Owner::Entity(Target::Projectile(id)) => {
                if matches_name(name, "contents") || matches_name(name, "container.0") {
                    let p = self.creatures.projectiles.iter().find(|p| p.id == *id);
                    if p.is_some_and(|p| p.arrow.is_some()) {
                        add(Slot::Projectile(*id));
                    } else if p.is_some_and(|p| p.kind.is_item_fireball()) {
                        add(Slot::Fireball(*id));
                    }
                }
            }
            // ThrownTrident extends AbstractArrow and inherits getSlot(0).
            Owner::Entity(Target::Trident(id)) => {
                let trident = self.tridents.iter().any(|t| t.id == *id);
                if trident && (matches_name(name, "contents") || matches_name(name, "container.0"))
                {
                    add(Slot::Trident(*id));
                }
            }
            Owner::Entity(_) => {}
        }
        out
    }
    pub(in crate::game) fn slot_get(&mut self, s: &Slot) -> Option<ItemStack> {
        match s {
            Slot::Guest(conn, slot) => self
                .for_player(Target::Guest(*conn), |g| g.slot_get(slot))
                .flatten(),
            Slot::Inv(i) => self.inventory.get(*i).cloned().flatten(),
            Slot::MainHand => self.inventory.get(self.selected).cloned().flatten(),
            Slot::Armor(i) => self.armor.get(*i).cloned().flatten(),
            Slot::Offhand => self.offhand.clone(),
            Slot::Ender(i) => self.ender_items.get(*i).cloned().flatten(),
            Slot::Mob(id, key) => {
                let m = self.mobs.iter().find(|m| m.id == *id)?;
                let item = match *key {
                    "mainhand" => &m.extra.main_hand,
                    "offhand" => &m.extra.off_hand,
                    "head" => &m.extra.head,
                    "body" => &m.extra.body,
                    "chest" => &m.extra.chest,
                    "legs" => &m.extra.legs,
                    "feet" => &m.extra.feet,
                    _ => return None,
                };
                item.as_ref().map(|i| ItemStack {
                    item: i.clone(),
                    count: 1,
                    damage: 0,
                    extra: None,
                })
            }
            Slot::Villager(id, i) => {
                let m = self.mobs.iter().find(|m| m.id == *id)?;
                let stack = horizon_client::mobs::villager::ext(m)?.inventory.get(*i)?;
                (stack.count > 0 && &*stack.item != "minecraft:air").then(|| stack.clone())
            }
            Slot::HorseChest(id) => {
                let m = self.mobs.iter().find(|m| m.id == *id)?;
                (is_chested_horse(m.species()) && m.extra.chested)
                    .then_some(ItemStack::new("minecraft:chest", 1))
            }
            Slot::Horse(id, i) => {
                let m = self.mobs.iter().find(|m| m.id == *id)?;
                if *i >= horse_inventory_size(m) {
                    return None;
                }
                let stack = m.extra.items.get(*i)?.as_ref()?;
                (stack.count > 0 && &*stack.item != "minecraft:air").then(|| stack.clone())
            }
            Slot::Stand(id, i) => self
                .armor_stands
                .iter()
                .find(|a| a.id == *id)?
                .equipment
                .get(*i)
                .cloned()
                .flatten(),
            Slot::Frame(id) => self.item_frames.iter().find(|f| f.id == *id)?.item.clone(),
            Slot::Item(id) => self
                .dropped
                .iter()
                .find(|i| i.id == *id)
                .map(|i| i.stack.clone()),
            Slot::Cart(id, i) => self.cart_slots(*id)?.get(*i).cloned().flatten(),
            Slot::Projectile(id) => self
                .creatures
                .projectiles
                .iter()
                .find(|p| p.id == *id)?
                .arrow
                .as_ref()
                .map(|a| a.pickup_item.clone()),
            Slot::Fireball(id) => self
                .creatures
                .projectiles
                .iter()
                .find(|p| p.id == *id)?
                .item
                .clone(),
            Slot::Trident(id) => self
                .tridents
                .iter()
                .find(|t| t.id == *id)
                .map(|t| t.stack.clone()),
            Slot::Block(p, i) => self
                .world
                .block_entities
                .get(&(p[0], p[1], p[2]))?
                .slots()
                .get(*i)
                .cloned()
                .flatten(),
        }
    }
    pub(in crate::game) fn slot_accepts(&self, s: &Slot, stack: Option<&ItemStack>) -> bool {
        let Slot::Block(p, i) = s else {
            return true;
        };
        let air = ItemStack {
            item: "minecraft:air".into(),
            count: 0,
            damage: 0,
            extra: None,
        };
        self.block_can_place(*p, *i, stack.unwrap_or(&air))
    }
    fn block_container_size(&self, p: [i32; 3]) -> Option<usize> {
        let size = match self.world.block_entities.get(&(p[0], p[1], p[2]))? {
            BlockEntity::Mod(m) if m.id.is_empty() => 0,
            BlockEntity::Mod(_) => self
                .world
                .block_entities
                .mod_container(self.world.block(p[0], p[1], p[2]).0)
                .map_or(0, |c| c.slots),
            entity => entity.slots().len(),
        };
        (size > 0).then_some(size)
    }
    fn block_slot_set(&mut self, p: [i32; 3], i: usize, stack: Option<ItemStack>) -> bool {
        let key = (p[0], p[1], p[2]);
        let Some(size) = self.block_container_size(p).filter(|&size| i < size) else {
            return false;
        };
        let book = stack.as_ref().is_none_or(|s| {
            self.items()
                .item_tags
                .get("minecraft:bookshelf_books")
                .is_some_and(|m| m.contains(&*s.item))
        });
        let recipes = world_recipes!(self);
        match self.world.block_entities.get_mut(&key) {
            Some(BlockEntity::Furnace(f)) if i == 0 => f.set_input(recipes, stack),
            Some(BlockEntity::Furnace(f)) => {
                f.items[i] = stack;
                self.world.modified.insert((p[0] >> 4, p[2] >> 4));
                return true;
            }
            Some(BlockEntity::ChiseledBookshelf(_)) if !book => return true,
            Some(BlockEntity::Jukebox(_)) => {
                self.jukebox_set_item(p, stack);
                return true;
            }
            Some(BlockEntity::Crafter(c)) => {
                c.disabled[i] = false;
                c.items[i] = stack;
            }
            Some(BlockEntity::Mod(m)) => {
                if m.items.len() < size {
                    m.items.resize(size, None);
                }
                m.items[i] = stack;
            }
            Some(entity) => entity.slots_mut()[i] = stack,
            None => return false,
        }
        self.container_changed(key);
        true
    }
    /// `LivingEntity.createEquipmentSlotAccess`: every slot but head, mainhand
    /// and offhand takes only an empty stack or one whose
    /// `getEquipmentSlotForItem` is that slot (a non-equippable item is mainhand).
    fn equipment_slot_accepts(&self, s: &Slot, stack: Option<&ItemStack>) -> bool {
        let name = match s {
            Slot::Guest(_, inner) => return self.equipment_slot_accepts(inner, stack),
            Slot::Armor(i @ 1..=3) => ["head", "chest", "legs", "feet"][*i],
            Slot::Mob(_, key) if matches!(*key, "chest" | "legs" | "feet") => key,
            _ => return true,
        };
        // ItemStack.isEmpty: air or a count of 0.
        let Some(stack) = stack.filter(|s| &*s.item != "minecraft:air" && s.count > 0) else {
            return true;
        };
        self.items()
            .get(&stack.item)
            .is_some_and(|info| info.equip_slot.as_deref() == Some(name))
    }
    /// Put a stack (or nothing) in a slot; false when the slot cannot take it.
    pub(in crate::game) fn slot_set(&mut self, s: &Slot, stack: Option<ItemStack>) -> bool {
        match s {
            Slot::Guest(conn, slot) => self
                .for_player(Target::Guest(*conn), |g| g.slot_set(slot, stack))
                .unwrap_or(false),
            Slot::Inv(i) => match self.inventory.get_mut(*i) {
                Some(slot) => {
                    *slot = stack;
                    true
                }
                None => false,
            },
            // LivingEntity's equipment SlotAccess: setItemSlot, so onEquipItem.
            Slot::MainHand => match self.inventory.get_mut(self.selected) {
                Some(slot) => {
                    let old = std::mem::replace(slot, stack.clone());
                    self.player_on_equip("mainhand", old.as_ref(), stack.as_ref());
                    true
                }
                None => false,
            },
            Slot::Armor(i) => match self.armor.get_mut(*i) {
                Some(slot) => {
                    let old = std::mem::replace(slot, stack.clone());
                    let name = ["head", "chest", "legs", "feet"][*i];
                    self.player_on_equip(name, old.as_ref(), stack.as_ref());
                    self.apply_equipment();
                    true
                }
                None => false,
            },
            Slot::Offhand => {
                let old = std::mem::replace(&mut self.offhand, stack.clone());
                self.player_on_equip("offhand", old.as_ref(), stack.as_ref());
                true
            }
            Slot::Ender(i) => match self.ender_items.get_mut(*i) {
                Some(slot) => {
                    *slot = stack;
                    true
                }
                None => false,
            },
            Slot::Mob(id, key) => {
                let Some(m) = self.mobs.iter_mut().find(|m| m.id == *id) else {
                    return false;
                };
                let item = stack.as_ref().map(|s| s.item.clone());
                // The worn armour stack goes with the id: a kept stack of the
                // previous piece would otherwise still be what the mob wears.
                let worn = match *key {
                    "head" => Some(0),
                    "chest" => Some(1),
                    "legs" => Some(2),
                    "feet" => Some(3),
                    _ => None,
                };
                if let Some(i) = worn {
                    m.extra.armor[i] = stack.clone();
                }
                match *key {
                    "mainhand" => m.extra.set_main_hand_stack(stack),
                    "offhand" => m.extra.off_hand = item,
                    "head" => m.extra.head = item,
                    "body" => m.extra.body = item,
                    "chest" => m.extra.chest = item,
                    "legs" => m.extra.legs = item,
                    "feet" => m.extra.feet = item,
                    _ => return false,
                }
                true
            }
            Slot::Villager(id, i) => {
                let Some(m) = self.mobs.iter_mut().find(|m| m.id == *id) else {
                    return false;
                };
                if !matches!(
                    m.species(),
                    horizon_client::mobs::Species::Villager
                        | horizon_client::mobs::Species::WanderingTrader
                ) || *i >= 8
                {
                    return false;
                }
                let stack = stack.filter(|s| &*s.item != "minecraft:air" && s.count > 0);
                let inv = &mut horizon_client::mobs::villager::ext_mut(m).inventory;
                // SimpleContainer has a fixed eight-slot size: pad missing
                // slots with empty entries so a later index stays that index.
                if *i >= inv.len() {
                    inv.resize_with(*i + 1, || ItemStack::new("minecraft:air", 0));
                }
                inv[*i] = stack.unwrap_or_else(|| ItemStack::new("minecraft:air", 0));
                true
            }
            Slot::HorseChest(id) => {
                let Some(m) = self.mobs.iter_mut().find(|m| m.id == *id) else {
                    return false;
                };
                if !is_chested_horse(m.species()) {
                    return false;
                }
                let empty = stack
                    .as_ref()
                    .is_none_or(|s| &*s.item == "minecraft:air" || s.count == 0);
                if empty {
                    // `setChest(false)` then `createInventory()`: the chest
                    // and everything in it are gone.
                    m.extra.chested = false;
                    m.extra.items.clear();
                    true
                } else if stack
                    .as_ref()
                    .is_some_and(|s| &*s.item == "minecraft:chest")
                {
                    // `setChest(true)` then `createInventory()`.
                    m.extra.chested = true;
                    if m.extra.items.len() < HORSE_CHEST_SIZE {
                        m.extra.items.resize(HORSE_CHEST_SIZE, None);
                    }
                    true
                } else {
                    false
                }
            }
            Slot::Horse(id, i) => {
                let Some(m) = self.mobs.iter_mut().find(|m| m.id == *id) else {
                    return false;
                };
                let size = horse_inventory_size(m);
                if *i >= size {
                    return false;
                }
                let stack = stack.filter(|s| &*s.item != "minecraft:air" && s.count > 0);
                if m.extra.items.len() < size {
                    m.extra.items.resize(size, None);
                }
                m.extra.items[*i] = stack;
                true
            }
            Slot::Stand(id, i) => match self
                .armor_stands
                .iter_mut()
                .find(|a| a.id == *id)
                .and_then(|a| a.equipment.get_mut(*i))
            {
                Some(slot) => {
                    *slot = stack;
                    true
                }
                None => false,
            },
            Slot::Frame(id) => match self.item_frames.iter_mut().find(|f| f.id == *id) {
                Some(f) => {
                    f.item = stack;
                    true
                }
                None => false,
            },
            Slot::Item(id) => {
                let Some(i) = self.dropped.iter().position(|i| i.id == *id) else {
                    return false;
                };
                // `ItemEntity.setItem`: an empty stack is discarded on the next tick.
                if stack
                    .as_ref()
                    .is_none_or(|s| &*s.item == "minecraft:air" || s.count == 0)
                {
                    self.remove_dropped(i);
                } else if let Some(stack) = stack {
                    self.dropped[i].stack = stack;
                }
                true
            }
            Slot::Cart(id, i) => match self.cart_slots(*id).and_then(|c| c.get_mut(*i)) {
                Some(slot) => {
                    *slot = stack;
                    true
                }
                None => false,
            },
            Slot::Projectile(id) => {
                let Some(p) = self.creatures.projectiles.iter_mut().find(|p| p.id == *id) else {
                    return false;
                };
                // `AbstractArrow.getDefaultPickupItem`, per subclass.
                let default_item = if p.arrow.as_ref().is_some_and(|a| a.spectral) {
                    "minecraft:spectral_arrow"
                } else if matches!(&p.kind, ProjectileKind::Trident) {
                    "minecraft:trident"
                } else {
                    "minecraft:arrow"
                };
                let Some(a) = p.arrow.as_mut() else {
                    return false;
                };
                // `AbstractArrow.setPickupItemStack`: an empty stack falls back to
                // the default pickup item.
                match stack {
                    Some(s) if &*s.item != "minecraft:air" && s.count > 0 => a.pickup_item = s,
                    _ => a.pickup_item = ItemStack::new(default_item, 1),
                }
                true
            }
            // `Fireball.getSlot(0)`: `setItem`, so an empty stack puts back the
            // fire charge and anything else is kept as a single one.
            Slot::Fireball(id) => {
                let Some(p) = self.creatures.projectiles.iter_mut().find(|p| p.id == *id) else {
                    return false;
                };
                if !p.kind.is_item_fireball() {
                    return false;
                }
                p.set_item(stack.unwrap_or_else(|| ItemStack::new("minecraft:air", 0)));
                true
            }
            Slot::Trident(id) => {
                let Some(t) = self.tridents.iter_mut().find(|t| t.id == *id) else {
                    return false;
                };
                match stack {
                    Some(s) if &*s.item != "minecraft:air" && s.count > 0 => {
                        t.loyalty = s.enchantment_level("minecraft:loyalty");
                        t.stack = s;
                    }
                    _ => {
                        t.loyalty = 0;
                        t.stack = ItemStack::new("minecraft:trident", 1);
                    }
                }
                true
            }
            Slot::Block(p, i) => self.block_slot_set(*p, *i, stack),
        }
    }
    fn owner_holder(&self, o: &Owner) -> Holder {
        match o {
            Owner::Entity(t) => Holder {
                name: String::new(),
                text: self.target_name(*t),
                display: None,
            },
            Owner::Block(p) => Holder {
                name: String::new(),
                text: Text::literal(format!("{}, {}, {}", p[0], p[1], p[2])),
                display: None,
            },
        }
    }
    fn stack_name(&self, s: &ItemStack) -> Text {
        self.stack_display_name(s)
    }
    fn item_from_input(&self, ctx: &Context) -> R<Option<ItemStack>> {
        let Some(Arg::Item(ItemInput { id, components, .. })) = ctx.get("item").cloned() else {
            return Ok(None);
        };
        let (damage, extra) = match components
            .as_deref()
            .map(horizon_client::item_data::command_components)
        {
            Some(Ok(tag)) => horizon_client::item_data::decode_components(Some(&tag)),
            Some(Err(e)) => return Err(CommandError::new(Text::literal(e))),
            None => (0, None),
        };
        let count = Self::int(ctx, "count").unwrap_or(1).max(1) as u32;
        let stack = ItemStack {
            item: id.as_str().into(),
            count,
            damage,
            extra,
        };
        // ItemInput.createItemStack: a count above the stack's max (its
        // max_stack_size component, else the item's) is refused.
        let max_stack = self.stack_max_size(&stack);
        if count > max_stack {
            return Err(err("arguments.item.overstacked", &[&id, &max_stack]));
        }
        Ok(Some(stack))
    }
    /// One item modifier (a typed object, a list or a datapack reference)
    /// applied to a stack; `None` when the stack ends up empty.
    fn apply_item_modifier(
        &self,
        m: &serde_json::Value,
        stack: Option<ItemStack>,
        rng: &mut horizon_core::random::LegacyRandom,
        this: Option<&horizon_client::advancements::EntityView>,
        origin: [f64; 3],
        depth: u32,
    ) -> Option<ItemStack> {
        use serde_json::Value;
        if depth > 16 {
            return stack;
        }
        // 1.21.5 item modifier JSON (`function`, `condition`, `functions`):
        // normalize it to the engine's `type`/`modifier` keys. Normalized
        // (26.3-shaped) input is left as is.
        let normalized;
        let m = match m {
            Value::Object(o)
                if o.get("function").is_some_and(Value::is_string)
                    || o.get("condition").is_some_and(Value::is_string)
                    || (o.contains_key("functions") && !o.contains_key("modifier")) =>
            {
                let mut v = m.clone();
                horizon_world::loot::normalize_1215(&mut v);
                normalized = v;
                &normalized
            }
            _ => m,
        };
        match m {
            Value::Array(list) => list.iter().fold(stack, |s, f| {
                self.apply_item_modifier(f, s, rng, this, origin, depth + 1)
            }),
            Value::String(id) => {
                let id = if id.contains(':') {
                    id.clone()
                } else {
                    format!("minecraft:{id}")
                };
                match self.fns.store.item_modifiers.get(&id) {
                    Some(f) => {
                        let mut f = f.clone();
                        horizon_world::loot::normalize_1215(&mut f);
                        self.apply_item_modifier(&f, stack, rng, this, origin, depth + 1)
                    }
                    None => stack,
                }
            }
            Value::Object(_) => {
                let mut stack = stack?;
                // Loot function conditions: a list in 1.21.5 (or a single
                // `condition` carried by older packs).
                let holds = if !m["conditions"].is_null() {
                    self.conditions_hold(&m["conditions"], this, origin)
                } else if !m["condition"].is_null() {
                    self.conditions_hold(&m["condition"], this, origin)
                } else {
                    true
                };
                if !holds {
                    return Some(stack);
                }
                let kind = m["type"]
                    .as_str()
                    .or_else(|| m["function"].as_str())
                    .unwrap_or("");
                match kind {
                    "minecraft:sequence" => {
                        #[allow(clippy::manual_try_fold)]
                        return m["functions"]
                            .as_array()
                            .or_else(|| m["modifier"].as_array())
                            .into_iter()
                            .flatten()
                            .fold(Some(stack), |s, f| {
                                self.apply_item_modifier(f, s, rng, this, origin, depth + 1)
                            });
                    }
                    "minecraft:set_count" => {
                        let n = modifier_int(&m["count"], rng);
                        let base = if m["add"].as_bool() == Some(true) {
                            stack.count as i32
                        } else {
                            0
                        };
                        let max = self.stack_max_size(&stack);
                        stack.count = (base + n).clamp(0, max as i32) as u32;
                    }
                    "minecraft:limit_count" => {
                        let limit = &m["limit"];
                        let (min, max) = if limit.is_object() {
                            let min = (!limit["min"].is_null())
                                .then(|| modifier_int(&limit["min"], rng));
                            let max = (!limit["max"].is_null())
                                .then(|| modifier_int(&limit["max"], rng));
                            (min, max)
                        } else if !limit.is_null() {
                            let n = modifier_int(limit, rng);
                            (Some(n), Some(n))
                        } else {
                            (None, None)
                        };
                        if let Some(min) = min {
                            stack.count = stack.count.max(min.max(0) as u32);
                        }
                        if let Some(max) = max {
                            stack.count = stack.count.min(max.max(0) as u32);
                        }
                    }
                    "minecraft:set_damage" => {
                        // SetItemDamageFunction: only damageable stacks draw
                        // their provider (`minecraft:max_damage` overrides the
                        // item's; `unbreakable` and removed max damage do not).
                        let unbreakable = stack
                            .data()
                            .and_then(|d| d.other("minecraft:unbreakable"))
                            .is_some();
                        let no_max = stack
                            .data()
                            .and_then(|d| d.other("!minecraft:max_damage"))
                            .is_some();
                        let no_damage = stack
                            .data()
                            .and_then(|d| d.other("!minecraft:damage"))
                            .is_some();
                        if stack.count > 0 && !unbreakable && !no_max && !no_damage {
                            let max = match stack
                                .data()
                                .and_then(|d| d.other("minecraft:max_damage"))
                            {
                                Some(Tag::Int(value)) => u32::try_from(*value).unwrap_or(0),
                                _ => self.items().get(&stack.item).map_or(0, |i| i.max_damage),
                            };
                            if max > 0 {
                                let f = modifier_float(&m["damage"], rng);
                                let base = if m["add"].as_bool() == Some(true) {
                                    1. - stack.damage as f32 / max as f32
                                } else {
                                    0.
                                };
                                let frac = (base + f).clamp(0., 1.);
                                stack.damage = ((1. - frac) * max as f32).floor() as u32;
                            }
                        }
                    }
                    "minecraft:set_name" => {
                        if m["name"].is_null() {
                            return Some(stack);
                        }
                        if m["target"].as_str() == Some("item_name") {
                            let name = horizon_client::scoreboard::json_to_tag(&m["name"]);
                            edit_components(&mut stack, |c| {
                                c.insert("minecraft:item_name".into(), name);
                            });
                        } else {
                            // SetNameFunction.run preserves the component when no entity resolver is requested.
                            stack
                                .data_mut()
                                .set_loot_name("minecraft:custom_name", &m["name"]);
                        }
                    }
                    "minecraft:set_enchantments" => {
                        let add = m["add"].as_bool() == Some(true);
                        let book = &*stack.item == "minecraft:enchanted_book";
                        let d = stack.extra.get_or_insert_with(Default::default);
                        let target = if book {
                            &mut d.stored_enchantments
                        } else {
                            &mut d.enchantments
                        };
                        for (id, level) in m["enchantments"].as_object().into_iter().flatten() {
                            let n = modifier_int(level, rng);
                            let id: std::sync::Arc<str> = if id.contains(':') {
                                id.as_str().into()
                            } else {
                                format!("minecraft:{id}").into()
                            };
                            let current = target
                                .iter()
                                .find(|(e, _)| *e == id)
                                .map_or(0, |(_, l)| *l as i32);
                            // `ItemEnchantments.Mutable.set`: a level of 0 or
                            // below removes the enchantment; levels cap at 255.
                            let value = if add { current + n } else { n };
                            target.retain(|(e, _)| *e != id);
                            if value > 0 {
                                target.push((id, value.min(255) as u32));
                            }
                        }
                    }
                    "minecraft:set_potion" => {
                        if let Some(p) = m["id"].as_str() {
                            stack.extra.get_or_insert_with(Default::default).potion =
                                Some(p.into());
                        }
                    }
                    "minecraft:set_lore" => {
                        let lines: Vec<Tag> = m["lore"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(horizon_client::scoreboard::json_to_tag)
                            .collect();
                        edit_components(&mut stack, |c| {
                            let old: Vec<Tag> = match c.get(&"minecraft:lore".into()) {
                                Some(Tag::List(l)) => l.clone(),
                                _ => Vec::new(),
                            };
                            let new = list_operation(m, old, lines);
                            c.insert("minecraft:lore".into(), Tag::List(new));
                        });
                    }
                    "minecraft:set_custom_data" => {
                        let tag = match &m["tag"] {
                            Value::String(snbt) => horizon_world::nbt::parse_snbt(snbt)
                                .map(|(t, _)| t)
                                .unwrap_or(Tag::Compound(Default::default())),
                            v => horizon_client::scoreboard::json_to_tag(v),
                        };
                        edit_components(&mut stack, |c| {
                            let mut data = match c.get(&"minecraft:custom_data".into()) {
                                Some(t @ Tag::Compound(_)) => t.clone(),
                                _ => Tag::Compound(Default::default()),
                            };
                            merge_compound(&mut data, &tag);
                            c.insert("minecraft:custom_data".into(), data);
                        });
                    }
                    "minecraft:set_components" => {
                        let patch = m["components"].clone();
                        edit_components(&mut stack, |c| {
                            for (k, v) in patch.as_object().into_iter().flatten() {
                                let (remove, key) = match k.strip_prefix('!') {
                                    Some(rest) => (true, rest),
                                    None => (false, k.as_str()),
                                };
                                let key = if key.contains(':') {
                                    key.to_owned()
                                } else {
                                    format!("minecraft:{key}")
                                };
                                if remove {
                                    c.remove(&key.as_str().into());
                                } else {
                                    c.insert(
                                        key.as_str().into(),
                                        horizon_client::scoreboard::json_to_tag(v),
                                    );
                                }
                            }
                        });
                    }
                    "minecraft:toggle_tooltips" => {
                        let toggles = m["toggles"].clone();
                        edit_components(&mut stack, |c| {
                            let mut hidden: Vec<String> = c
                                .get(&"minecraft:tooltip_display".into())
                                .and_then(|d| d.get("hidden_components"))
                                .and_then(|l| match l {
                                    Tag::List(l) => Some(
                                        l.iter()
                                            .filter_map(|t| match t {
                                                Tag::String(s) => Some(s.to_string_lossy()),
                                                _ => None,
                                            })
                                            .collect(),
                                    ),
                                    _ => None,
                                })
                                .unwrap_or_default();
                            let hide_tooltip = c
                                .get(&"minecraft:tooltip_display".into())
                                .and_then(|d| d.get("hide_tooltip"))
                                .cloned();
                            for (k, shown) in toggles.as_object().into_iter().flatten() {
                                let key = if k.contains(':') {
                                    k.clone()
                                } else {
                                    format!("minecraft:{k}")
                                };
                                hidden.retain(|h| *h != key);
                                if shown.as_bool() == Some(false) {
                                    hidden.push(key);
                                }
                            }
                            let mut display: Vec<(&str, Tag)> = Vec::new();
                            if let Some(h) = hide_tooltip {
                                display.push(("hide_tooltip", h));
                            }
                            if !hidden.is_empty() {
                                display.push((
                                    "hidden_components",
                                    Tag::List(
                                        hidden
                                            .iter()
                                            .map(|h| Tag::String(h.as_str().into()))
                                            .collect(),
                                    ),
                                ));
                            }
                            c.insert("minecraft:tooltip_display".into(), Tag::compound(display));
                        });
                    }
                    "minecraft:filtered" => {
                        // 1.21.5 FilteredFunction: `item_filter` and
                        // `modifier`, applied only when the filter passes
                        // (26.3's `on_pass`/`on_fail` branches still read).
                        let pass = self.loot_item_filter(&m["item_filter"], &stack);
                        let branch = if pass {
                            if !m["modifier"].is_null() {
                                &m["modifier"]
                            } else {
                                &m["on_pass"]
                            }
                        } else {
                            &m["on_fail"]
                        };
                        if branch.is_null() {
                            return Some(stack);
                        }
                        return self.apply_item_modifier(
                            branch,
                            Some(stack),
                            rng,
                            this,
                            origin,
                            depth + 1,
                        );
                    }
                    "minecraft:discard" => stack.count = 0,
                    _ => {}
                }
                (stack.count > 0).then_some(stack)
            }
            _ => stack,
        }
    }
    /// `ItemStack.getMaxStackSize`: the max_stack_size component, else the
    /// item's.
    pub(in crate::game) fn stack_max_size(&self, s: &ItemStack) -> u32 {
        let base = s.max_stack_size(self.items());
        // Carpet `stackableShulkerBoxes` (ItemStack mixin).
        crate::shulker_stack::effective_max(s, base)
    }
    /// `ResourceOrIdArgument.getItemModifier`: an inline modifier (SNBT) or
    /// a registered one.
    pub(super) fn item_modifier_arg(&mut self, ctx: &Context, name: &str) -> R<serde_json::Value> {
        let raw = match ctx.get(name) {
            Some(Arg::Resource(s) | Arg::Str(s)) => s.clone(),
            _ => return Err(err("command.failed", &[])),
        };
        if raw.starts_with('{') || raw.starts_with('[') {
            let (tag, _) = horizon_world::nbt::parse_snbt(&raw)
                .map_err(|e| err("argument.nbt.invalid", &[&e]))?;
            let mut modifier = horizon_client::scoreboard::tag_to_json(&tag);
            horizon_world::loot::normalize_1215(&mut modifier);
            return Ok(modifier);
        }
        let id = if raw.contains(':') {
            raw
        } else {
            format!("minecraft:{raw}")
        };
        let mut modifier = self
            .fns
            .store
            .item_modifiers
            .get(&id)
            .cloned()
            .ok_or_else(|| err("argument.item_modifier.unknown", &[&id]))?;
        horizon_world::loot::normalize_1215(&mut modifier);
        Ok(modifier)
    }
    /// Entity.getSlot / a container's slot for one 1.21.5 slot id (`SlotRanges`): a block's
    /// container takes any id below its size; an entity the slot its names give that id.
    fn command_slot_at(&mut self, owner: &Owner, id: i32) -> Option<Slot> {
        if let Owner::Block(p) = owner {
            let size = self.block_container_size(*p)?;
            return (id >= 0 && (id as usize) < size).then_some(Slot::Block(*p, id as usize));
        }
        let names = horizon_client::command::args::slot_names_for_id(id);
        names
            .iter()
            .find_map(|n| self.slots_named(owner, n).into_iter().next())
    }
    /// ItemCommands.getContainer: the block entity must be a Container.
    fn item_container(&self, p: [i32; 3], key: &str) -> R<()> {
        match self.block_container_size(p) {
            Some(_) => Ok(()),
            None => Err(err(key, &[&p[0], &p[1], &p[2]])),
        }
    }
    /// The one slot id an `item_slot` argument names.
    fn item_slot_arg(ctx: &Context, name: &str) -> i32 {
        match ctx.get(name) {
            Some(Arg::Str(s)) => horizon_client::command::args::slot_ids(s)
                .and_then(|ids| ids.first().copied())
                .unwrap_or(-1),
            _ => -1,
        }
    }
    /// ItemCommands.applyModifier: the modifier in a COMMAND loot context, then `limitSize`.
    fn item_command_modifier(
        &mut self,
        modifier: &serde_json::Value,
        stack: Option<ItemStack>,
    ) -> Option<ItemStack> {
        let stack = stack?;
        let source = self.command_source.unwrap_or_else(|| self.player_source());
        let view = source.entity.map(|t| self.entity_view_asked(t, modifier));
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as i64);
        let mut rng = horizon_core::random::LegacyRandom::new(seed);
        self.apply_item_modifier(
            modifier,
            Some(stack),
            &mut rng,
            view.as_ref(),
            source.pos,
            0,
        )
        .map(|mut s| {
            s.count = s.count.min(self.stack_max_size(&s));
            s
        })
        .filter(|s| &*s.item != "minecraft:air" && s.count > 0)
    }
    fn item_display(&self, stack: &Option<ItemStack>) -> Text {
        self.stack_name(
            &stack
                .clone()
                .unwrap_or_else(|| ItemStack::new("minecraft:air", 0)),
        )
    }
    /// `/item modify (block <pos> | entity <targets>) <slot> <modifier>` (ItemCommands 1.21.5).
    pub(super) fn cmd_item_modify(&mut self, ctx: &Context) -> R<i32> {
        self.ensure_datapacks();
        let slot = Self::item_slot_arg(ctx, "slot");
        let modifier = self.item_modifier_arg(ctx, "modifier")?;
        if ctx.has("block") {
            let p = self.block_pos_arg(ctx, "pos")?;
            self.item_container(p, "commands.item.target.not_a_container")?;
            let Some(s) = self.command_slot_at(&Owner::Block(p), slot) else {
                return Err(err("commands.item.target.no_such_slot", &[&slot]));
            };
            let current = self.slot_get(&s);
            let new = self.item_command_modifier(&modifier, current);
            self.slot_set(&s, new.clone());
            let name = self.item_display(&new);
            self.feedback(Text::translate(
                "commands.item.block.set.success",
                &[
                    Text::literal(p[0].to_string()),
                    Text::literal(p[1].to_string()),
                    Text::literal(p[2].to_string()),
                    name,
                ],
            ));
            return Ok(1);
        }
        let targets = self.entities(ctx, "targets", false)?;
        let mut changed: Vec<(Owner, Option<ItemStack>)> = Vec::new();
        for t in targets {
            let o = Owner::Entity(t);
            let Some(s) = self.command_slot_at(&o, slot) else {
                continue;
            };
            let current = self.slot_get(&s);
            let new = self.item_command_modifier(&modifier, current);
            if self.equipment_slot_accepts(&s, new.as_ref()) && self.slot_set(&s, new.clone()) {
                changed.push((o, new));
            }
        }
        match &changed[..] {
            [] => Err(err("commands.item.target.no_changes", &[&slot])),
            [(o, new)] => {
                let who = self.owner_holder(o).text;
                let name = self.item_display(new);
                self.feedback(Text::translate(
                    "commands.item.entity.set.success.single",
                    &[who, name],
                ));
                Ok(1)
            }
            many => {
                let n = many.len();
                self.feedback(Text::translate(
                    "commands.item.entity.set.success.multiple",
                    &[Text::literal(n.to_string())],
                ));
                Ok(n as i32)
            }
        }
    }
    /// `/item replace (block <pos> | entity <targets>) <slot> (with <item> [<count>] |
    /// from (block <source> | entity <source>) <sourceSlot> [<modifier>])` (ItemCommands 1.21.5).
    pub(super) fn cmd_item(&mut self, ctx: &Context) -> R<i32> {
        let slot = Self::item_slot_arg(ctx, "slot");
        let to_block = ctx
            .literals
            .iter()
            .find(|l| matches!(l.as_str(), "entity" | "block"))
            .is_some_and(|l| l == "block");
        // The stack to put in: the item argument, or a copy of the source's slot.
        let stack = if ctx.has("with") {
            self.item_from_input(ctx)?
                .filter(|s| &*s.item != "minecraft:air" && s.count > 0)
        } else {
            let source_slot = Self::item_slot_arg(ctx, "sourceSlot");
            let from_block = ctx
                .literals
                .iter()
                .filter(|l| matches!(l.as_str(), "entity" | "block"))
                .nth(1)
                .is_some_and(|l| l == "block");
            let owner = if from_block {
                let p = self.block_pos_arg(ctx, "source")?;
                self.item_container(p, "commands.item.source.not_a_container")?;
                Owner::Block(p)
            } else {
                let source = self.entities(ctx, "source", false)?;
                Owner::Entity(source[0])
            };
            let Some(s) = self.command_slot_at(&owner, source_slot) else {
                return Err(err("commands.item.source.no_such_slot", &[&source_slot]));
            };
            let found = self.slot_get(&s);
            if ctx.get("modifier").is_some() {
                let modifier = self.item_modifier_arg(ctx, "modifier")?;
                self.item_command_modifier(&modifier, found)
            } else {
                found
            }
        };
        let name = self.item_display(&stack);
        if to_block {
            let p = self.block_pos_arg(ctx, "pos")?;
            self.item_container(p, "commands.item.target.not_a_container")?;
            let Some(s) = self.command_slot_at(&Owner::Block(p), slot) else {
                return Err(err("commands.item.target.no_such_slot", &[&slot]));
            };
            self.slot_set(&s, stack);
            self.feedback(Text::translate(
                "commands.item.block.set.success",
                &[
                    Text::literal(p[0].to_string()),
                    Text::literal(p[1].to_string()),
                    Text::literal(p[2].to_string()),
                    name,
                ],
            ));
            return Ok(1);
        }
        let targets = self.entities(ctx, "targets", false)?;
        let mut changed = Vec::new();
        for t in targets {
            let o = Owner::Entity(t);
            let Some(s) = self.command_slot_at(&o, slot) else {
                continue;
            };
            if self.equipment_slot_accepts(&s, stack.as_ref()) && self.slot_set(&s, stack.clone()) {
                changed.push(o);
            }
        }
        match &changed[..] {
            [] => Err(CommandError::new(Text::translate(
                "commands.item.target.no_changed.known_item",
                &[name, Text::literal(slot.to_string())],
            ))),
            [o] => {
                let who = self.owner_holder(o).text;
                self.feedback(Text::translate(
                    "commands.item.entity.set.success.single",
                    &[who, name],
                ));
                Ok(1)
            }
            many => {
                let n = many.len();
                self.feedback(Text::translate(
                    "commands.item.entity.set.success.multiple",
                    &[Text::literal(n.to_string()), name],
                ));
                Ok(n as i32)
            }
        }
    }
    /// `if items (block <pos> | entity <entities>) <slots> <item_predicate>`
    /// (ExecuteCommand.countItems 1.21.5): the summed count of the matching stacks.
    pub(super) fn condition_items(&mut self, c: &Context) -> R<(bool, i32)> {
        let ids = match c.get("slots") {
            Some(Arg::Str(s)) => horizon_client::command::args::slot_ids(s).unwrap_or_default(),
            _ => Vec::new(),
        };
        let predicate = match c.get("item_predicate") {
            Some(Arg::Item(p)) => p.clone(),
            _ => return Ok((false, 0)),
        };
        let owners = if c.has("block") {
            let p = self.block_pos_arg(c, "pos")?;
            self.item_container(p, "commands.item.source.not_a_container")?;
            vec![Owner::Block(p)]
        } else {
            self.entities(c, "entities", false)?
                .into_iter()
                .map(Owner::Entity)
                .collect()
        };
        let mut count = 0i32;
        for o in owners {
            for &id in &ids {
                let stack = self
                    .command_slot_at(&o, id)
                    .and_then(|s| self.slot_get(&s))
                    .unwrap_or_else(|| ItemStack::new("minecraft:air", 0));
                if self.stack_matches(&predicate, &stack) {
                    count += stack.count as i32;
                }
            }
        }
        Ok((count > 0, count))
    }
}

/// Edit a stack's components as their saved compound.
fn edit_components(stack: &mut ItemStack, f: impl FnOnce(&mut horizon_world::nbt::Compound)) {
    let mut c = match horizon_client::item_data::encode_components(stack) {
        Some(Tag::Compound(c)) => c,
        _ => horizon_world::nbt::Compound::new(),
    };
    f(&mut c);
    let tag = Tag::Compound(c);
    let (damage, extra) = horizon_client::item_data::decode_components(Some(&tag));
    stack.damage = damage;
    stack.extra = extra;
    stack.tidy();
}
/// `CompoundTag.merge`: nested compounds merge, other values replace.
fn merge_compound(into: &mut Tag, from: &Tag) {
    let (Tag::Compound(a), Tag::Compound(b)) = (into, from) else {
        return;
    };
    for (k, v) in b {
        match (a.get_mut(k), v) {
            (Some(existing @ Tag::Compound(_)), Tag::Compound(_)) => merge_compound(existing, v),
            _ => {
                a.insert(k.clone(), v.clone());
            }
        }
    }
}
/// A loot `NumberProvider` as an int: a plain number, `constant {value}`,
/// `uniform {min, max}` (an inclusive draw, min then max) or `binomial
/// {n, p}`; an unknown kind is 0.
fn modifier_int(v: &serde_json::Value, rng: &mut horizon_core::random::LegacyRandom) -> i32 {
    use horizon_core::random::RandomSource;
    if let Some(n) = v.as_f64() {
        return n as i32;
    }
    match v["type"].as_str().unwrap_or("") {
        "minecraft:constant" | "constant" => modifier_int(&v["value"], rng),
        "minecraft:uniform" | "uniform" => {
            let min = modifier_int(&v["min"], rng);
            let max = modifier_int(&v["max"], rng);
            if max <= min {
                min
            } else {
                min + rng.next_int_bound(max - min + 1).unwrap_or(0)
            }
        }
        "minecraft:binomial" | "binomial" => {
            let n = modifier_int(&v["n"], rng).max(0) as u32;
            let p = modifier_float(&v["p"], rng);
            (0..n).filter(|_| rng.next_float() < p).count() as i32
        }
        _ => 0,
    }
}
/// A loot `NumberProvider` as a float (`UniformGenerator.getFloat`): a plain
/// number, `constant {value}`, `uniform {min, max}` (draws one float only when
/// max > min) or `binomial {n, p}`; an unknown kind is 0.
fn modifier_float(v: &serde_json::Value, rng: &mut horizon_core::random::LegacyRandom) -> f32 {
    use horizon_core::random::RandomSource;
    if let Some(n) = v.as_f64() {
        return n as f32;
    }
    match v["type"].as_str().unwrap_or("") {
        "minecraft:constant" | "constant" => modifier_float(&v["value"], rng),
        "minecraft:uniform" | "uniform" => {
            let lo = modifier_float(&v["min"], rng);
            let hi = modifier_float(&v["max"], rng);
            if hi <= lo {
                lo
            } else {
                lo + rng.next_float() * (hi - lo)
            }
        }
        "minecraft:binomial" | "binomial" => {
            let n = modifier_int(&v["n"], rng).max(0) as u32;
            let p = modifier_float(&v["p"], rng);
            (0..n).filter(|_| rng.next_float() < p).count() as f32
        }
        _ => 0.0,
    }
}
/// `ListOperation.apply` (`mode`: replace_all, replace_section, insert,
/// append) with a 256-entry limit.
fn list_operation(m: &serde_json::Value, old: Vec<Tag>, new: Vec<Tag>) -> Vec<Tag> {
    let mut out = horizon_world::loot::apply_list_operation(m, &old, new);
    out.truncate(256);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::execution_role::ExecutionRole;
    use crate::game::{Audio, Options, Progress, Settings, load_resources};
    use horizon_client::mobs::Who;
    use horizon_client::projectiles::{Projectile, ProjectileKind};
    use horizon_core::geometry::Vec3;

    /// `SetCountFunction`: the count clamps to `ItemStack.getMaxStackSize()`, including
    /// Carpet's and Servux's stackable shulker sizes through `stack_max_size`.
    #[test]
    fn set_count_clamps_to_the_effective_max_stack_size() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let game = crate::game::native_machines::tests::server_game();
        let before = horizon_server_mods::active::get();
        let set_count = |count: i32, add: bool| {
            let mut modifier = serde_json::json!({ "type": "minecraft:set_count", "count": count });
            if add {
                modifier["add"] = true.into();
            }
            let mut rng = horizon_core::random::LegacyRandom::new(1);
            game.apply_item_modifier(
                &modifier,
                Some(ItemStack::new("minecraft:shulker_box", 30)),
                &mut rng,
                None,
                [0.0; 3],
                0,
            )
            .map(|s| s.count)
        };

        horizon_server_mods::active::set(horizon_server_mods::active::ActiveRules::default());
        // Vanilla: an empty shulker box has max stack size 1.
        assert_eq!(set_count(80, false), Some(1));

        let mut rules = horizon_server_mods::active::ActiveRules::default();
        rules.servux_stackable_shulkers = true;
        rules.servux_stackable_shulkers_count = 32;
        horizon_server_mods::active::set(rules);
        assert_eq!(set_count(80, false), Some(32));
        // `add` starts from the current count and clamps to the same max.
        assert_eq!(set_count(5, true), Some(32));
        horizon_server_mods::active::set(before);
    }

    /// 1.21.5 item modifiers (`function`/`conditions`/`modifier`): inline and
    /// named functions apply, set_* mutate the item's components, and
    /// `filtered` applies its `modifier` only when `item_filter` passes.
    #[test]
    fn item_modifiers_1215_apply_through_normalization() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        use horizon_core::random::RandomSource;
        let mut game = crate::game::native_machines::tests::server_game();
        // A named modifier from the datapack store normalizes too.
        game.fns.store.item_modifiers.insert(
            "test:count".into(),
            serde_json::json!({"function": "minecraft:set_count", "count": 6}),
        );
        let run = |modifier: &serde_json::Value, stack: ItemStack| {
            let mut rng = horizon_core::random::LegacyRandom::new(1);
            game.apply_item_modifier(modifier, Some(stack), &mut rng, None, [0.0; 3], 0)
                .expect("a stack remains")
        };

        // Inline 1.21.5 JSON normalized before dispatch, and the raw shape
        // accepted directly.
        let mut count = serde_json::json!({
            "function": "minecraft:set_count",
            "count": 3
        });
        horizon_world::loot::normalize_1215(&mut count);
        assert_eq!(count["type"], "minecraft:set_count");
        let got = run(&count, ItemStack::new("minecraft:stone", 10));
        assert_eq!((&*got.item, got.count), ("minecraft:stone", 3));
        let raw = serde_json::json!({
            "function": "minecraft:set_count",
            "count": 4
        });
        assert_eq!(run(&raw, ItemStack::new("minecraft:stone", 10)).count, 4);

        // Conditions on a function: all_of [] holds, its inverted fails.
        let holds = serde_json::json!({
            "function": "minecraft:set_count",
            "count": 7,
            "conditions": [{"condition": "minecraft:all_of", "terms": []}]
        });
        assert_eq!(run(&holds, ItemStack::new("minecraft:stone", 1)).count, 7);
        let fails = serde_json::json!({
            "function": "minecraft:set_count",
            "count": 7,
            "conditions": [{"condition": "minecraft:inverted",
                "term": {"condition": "minecraft:all_of", "terms": []}}]
        });
        assert_eq!(run(&fails, ItemStack::new("minecraft:stone", 2)).count, 2);

        // A list applies in order; set_custom_data merges the tag.
        let list = serde_json::json!([
            {"function": "minecraft:set_count", "count": 2},
            {"function": "minecraft:set_custom_data", "tag": {"a": true}}
        ]);
        let got = run(&list, ItemStack::new("minecraft:stone", 10));
        assert_eq!(got.count, 2);
        assert_eq!(
            got.data().and_then(|d| d.other("minecraft:custom_data")),
            Some(&horizon_client::scoreboard::json_to_tag(
                &serde_json::json!({"a": true})
            ))
        );

        // set_name targets custom_name (italic) and item_name; set_lore sets
        // the lore list.
        let got = run(
            &serde_json::json!({"function": "minecraft:set_name", "name": "Rock"}),
            ItemStack::new("minecraft:stone", 1),
        );
        assert_eq!(got.custom_name().as_deref(), Some("Rock"));
        let got = run(
            &serde_json::json!({
                "function": "minecraft:set_name",
                "name": {"text": "Item", "color": "red"},
                "target": "item_name"
            }),
            got,
        );
        assert_eq!(
            got.data().and_then(|d| d.other("minecraft:item_name")),
            Some(&horizon_client::scoreboard::json_to_tag(
                &serde_json::json!({"text": "Item", "color": "red"})
            ))
        );
        let got = run(
            &serde_json::json!({
                "function": "minecraft:set_lore",
                "lore": ["one", "two"],
                "mode": "replace_all"
            }),
            got,
        );
        assert_eq!(
            got.data().and_then(|d| d.other("minecraft:lore")),
            Some(&horizon_client::scoreboard::json_to_tag(
                &serde_json::json!(["one", "two"])
            ))
        );

        // set_components max_stack_size limits a later set_count.
        let got = run(
            &serde_json::json!({
                "function": "minecraft:set_components",
                "components": {"minecraft:max_stack_size": 16}
            }),
            ItemStack::new("minecraft:stone", 1),
        );
        assert_eq!(game.stack_max_size(&got), 16);
        assert_eq!(
            run(
                &serde_json::json!({"function": "minecraft:set_count", "count": 80}),
                got
            )
            .count,
            16
        );

        // set_enchantments sets then adds (clamped to 255); toggle_tooltips
        // hides the enchantments component.
        let sword = run(
            &serde_json::json!({
                "function": "minecraft:set_enchantments",
                "enchantments": {"minecraft:sharpness": 3}
            }),
            ItemStack::new("minecraft:diamond_sword", 1),
        );
        assert_eq!(sword.enchantment_level("minecraft:sharpness"), 3);
        let sword = run(
            &serde_json::json!({
                "function": "minecraft:set_enchantments",
                "enchantments": {"minecraft:sharpness": 1},
                "add": true
            }),
            sword,
        );
        assert_eq!(sword.enchantment_level("minecraft:sharpness"), 4);
        let sword = run(
            &serde_json::json!({
                "function": "minecraft:toggle_tooltips",
                "toggles": {"minecraft:enchantments": false}
            }),
            sword,
        );
        assert_eq!(
            sword.data().and_then(|d| d.other("minecraft:tooltip_display")),
            Some(&horizon_client::scoreboard::json_to_tag(
                &serde_json::json!({"hidden_components": ["minecraft:enchantments"]})
            ))
        );

        // filtered: 1.21.5 `modifier` runs only when item_filter passes.
        let filtered = serde_json::json!({
            "function": "minecraft:filtered",
            "item_filter": {"items": "minecraft:dirt"},
            "modifier": {"function": "minecraft:set_count", "count": 1}
        });
        assert_eq!(
            run(&filtered, ItemStack::new("minecraft:stone", 5)).count,
            5
        );
        let filtered = serde_json::json!({
            "function": "minecraft:filtered",
            "item_filter": {"items": "minecraft:stone"},
            "modifier": {"function": "minecraft:set_count", "count": 1}
        });
        assert_eq!(
            run(&filtered, ItemStack::new("minecraft:stone", 5)).count,
            1
        );

        // set_damage: 0.5 of 1561 is 780; a uniform provider draws exactly one
        // float; an ineligible stack draws nothing.
        let got = run(
            &serde_json::json!({"function": "minecraft:set_damage", "damage": 0.5}),
            ItemStack::new("minecraft:diamond_sword", 1),
        );
        assert_eq!(got.damage, 780);
        let uniform = serde_json::json!({
            "function": "minecraft:set_damage",
            "damage": {"type": "minecraft:uniform", "min": 0.2, "max": 0.8}
        });
        let mut a = horizon_core::random::LegacyRandom::new(42);
        let got = game
            .apply_item_modifier(
                &uniform,
                Some(ItemStack::new("minecraft:diamond_sword", 1)),
                &mut a,
                None,
                [0.0; 3],
                0,
            )
            .unwrap();
        let mut b = horizon_core::random::LegacyRandom::new(42);
        let f = b.next_float();
        let remaining = (0.2_f32 + f * (0.8_f32 - 0.2_f32)).clamp(0.0, 1.0);
        assert_eq!(got.damage, ((1.0 - remaining) * 1561.0_f32).floor() as u32);
        assert_eq!(a.next_int_bound(1_000_000), b.next_int_bound(1_000_000));
        let mut c = horizon_core::random::LegacyRandom::new(42);
        let got = game
            .apply_item_modifier(
                &uniform,
                Some(ItemStack::new("minecraft:stone", 1)),
                &mut c,
                None,
                [0.0; 3],
                0,
            )
            .unwrap();
        let mut d = horizon_core::random::LegacyRandom::new(42);
        assert_eq!(
            (got.damage, c.next_int_bound(1_000_000)),
            (0, d.next_int_bound(1_000_000))
        );

        let got = run(
            &serde_json::Value::String("test:count".into()),
            ItemStack::new("minecraft:stone", 1),
        );
        assert_eq!(got.count, 6);
    }

    /// `AbstractArrow.getSlot(0)`: slot id 0 (the names `contents` and
    /// `container.0`) is the arrow's pickup stack, and setting an empty stack
    /// puts back the subclass's default pickup item.
    #[test]
    fn an_arrow_slot_0_addresses_its_pickup_stack() {
        let Some(root) = std::env::var_os("HORIZON_TEST_RESOURCES").map(std::path::PathBuf::from)
        else {
            return;
        };
        let settings = Settings::default();
        let loaded = load_resources(
            root.clone(),
            None,
            &root,
            &settings,
            std::time::Instant::now(),
            false,
            true,
            &Progress::new(),
            &mut |_, _| unreachable!(),
        )
        .unwrap();
        let mut options = Options::parse(std::iter::empty()).unwrap().unwrap();
        options.resources = root.clone();
        options.execution_role = ExecutionRole::IntegratedServer;
        let mut game = Game::new(
            &loaded.resources,
            loaded.pack,
            loaded.gui.unwrap(),
            options,
            settings,
            Audio::silent(&root),
            None,
        )
        .unwrap();
        game.build_registries();

        let arrow_kind = ProjectileKind::Arrow {
            base_damage: 2.0,
            critical: false,
            effect: None,
        };
        let mut p = Projectile::new(arrow_kind, Vec3::new(0.0, 64.0, 0.0), Some(Who::Player));
        p.id = 7;
        let mut a = p.arrow.take().unwrap();
        a.set_item(&ItemStack::new("minecraft:arrow", 1));
        p.arrow = Some(a);
        game.creatures.projectiles.push(p);

        let owner = Owner::Entity(Target::Projectile(7));
        assert_eq!(game.slots_named(&owner, "contents").len(), 1);
        assert_eq!(game.slots_named(&owner, "container.0").len(), 1);
        assert!(game.slots_named(&owner, "weapon.mainhand").is_empty());
        let slot = game.slots_named(&owner, "contents")[0].clone();
        assert_eq!(&*game.slot_get(&slot).unwrap().item, "minecraft:arrow");
        assert!(game.slot_set(&slot, Some(ItemStack::new("minecraft:diamond", 1))));
        assert_eq!(&*game.slot_get(&slot).unwrap().item, "minecraft:diamond");
        // An empty stack puts back the default pickup item.
        assert!(game.slot_set(&slot, Some(ItemStack::new("minecraft:air", 0))));
        let back = game.slot_get(&slot).unwrap();
        assert_eq!((&*back.item, back.count), ("minecraft:arrow", 1));
        // Set, not cleared: the stack given stays.
        assert!(game.slot_set(&slot, None));
        assert_eq!(&*game.slot_get(&slot).unwrap().item, "minecraft:arrow");

        // A spectral arrow's default pickup item is a spectral arrow.
        let mut a = game.creatures.projectiles[0].arrow.take().unwrap();
        a.spectral = true;
        game.creatures.projectiles[0].arrow = Some(a);
        assert!(game.slot_set(&slot, Some(ItemStack::new("minecraft:diamond", 1))));
        assert!(game.slot_set(&slot, None));
        assert_eq!(
            &*game.slot_get(&slot).unwrap().item,
            "minecraft:spectral_arrow"
        );

        // Another projectile has no slot 0 (Entity.getSlot returns NULL).
        let mut fire = Projectile::new(ProjectileKind::Snowball, Vec3::new(0.0, 64.0, 0.0), None);
        fire.id = 8;
        game.creatures.projectiles.push(fire);
        assert!(
            game.slots_named(&Owner::Entity(Target::Projectile(8)), "contents")
                .is_empty()
        );
    }

    /// `Fireball.getSlot(0)`: slot 0 (`contents`, `container.0`) is the item
    /// the fireball is drawn as; setting it goes through `Fireball.setItem`,
    /// so an empty stack puts the default fire charge back and a larger stack
    /// is kept as a single item.
    #[test]
    fn a_fireball_slot_0_is_its_item() {
        let Some(root) = std::env::var_os("HORIZON_TEST_RESOURCES").map(std::path::PathBuf::from)
        else {
            return;
        };
        let settings = Settings::default();
        let loaded = load_resources(
            root.clone(),
            None,
            &root,
            &settings,
            std::time::Instant::now(),
            false,
            true,
            &Progress::new(),
            &mut |_, _| unreachable!(),
        )
        .unwrap();
        let mut options = Options::parse(std::iter::empty()).unwrap().unwrap();
        options.resources = root.clone();
        options.execution_role = ExecutionRole::IntegratedServer;
        let mut game = Game::new(
            &loaded.resources,
            loaded.pack,
            loaded.gui.unwrap(),
            options,
            settings,
            Audio::silent(&root),
            None,
        )
        .unwrap();
        game.build_registries();

        let mut fire = Projectile::new(
            ProjectileKind::SmallFireball,
            Vec3::new(0.0, 64.0, 0.0),
            None,
        );
        fire.id = 11;
        game.creatures.projectiles.push(fire);

        let owner = Owner::Entity(Target::Projectile(11));
        assert_eq!(game.slots_named(&owner, "contents").len(), 1);
        assert_eq!(game.slots_named(&owner, "container.0").len(), 1);
        assert!(game.slots_named(&owner, "weapon.mainhand").is_empty());
        let slot = game.slots_named(&owner, "contents")[0].clone();
        let got = game.slot_get(&slot).unwrap();
        assert_eq!((&*got.item, got.count), ("minecraft:fire_charge", 1));
        assert!(game.slot_set(&slot, Some(ItemStack::new("minecraft:blaze_powder", 5))));
        let got = game.slot_get(&slot).unwrap();
        assert_eq!((&*got.item, got.count), ("minecraft:blaze_powder", 1));
        // An empty stack puts the default fire charge back.
        assert!(game.slot_set(&slot, Some(ItemStack::new("minecraft:air", 0))));
        let got = game.slot_get(&slot).unwrap();
        assert_eq!((&*got.item, got.count), ("minecraft:fire_charge", 1));
        assert!(game.slot_set(&slot, None));
        let got = game.slot_get(&slot).unwrap();
        assert_eq!((&*got.item, got.count), ("minecraft:fire_charge", 1));
    }

    /// `ItemEntity.getSlot(0)`: slot id 0 (`contents`, `container.0`) is the
    /// dropped stack, and setting an empty stack discards the item.
    #[test]
    fn a_dropped_item_slot_0_is_its_stack() {
        let Some(root) = std::env::var_os("HORIZON_TEST_RESOURCES").map(std::path::PathBuf::from)
        else {
            return;
        };
        let settings = Settings::default();
        let loaded = load_resources(
            root.clone(),
            None,
            &root,
            &settings,
            std::time::Instant::now(),
            false,
            true,
            &Progress::new(),
            &mut |_, _| unreachable!(),
        )
        .unwrap();
        let mut options = Options::parse(std::iter::empty()).unwrap().unwrap();
        options.resources = root.clone();
        options.execution_role = ExecutionRole::IntegratedServer;
        let mut game = Game::new(
            &loaded.resources,
            loaded.pack,
            loaded.gui.unwrap(),
            options,
            settings,
            Audio::silent(&root),
            None,
        )
        .unwrap();
        game.build_registries();

        let dropped = |id: u32, item: &str, count: u32| horizon_client::entities::ItemEntity {
            rotation: [0.0, 0.0],
            join: Default::default(),
            health: 5,
            fire_ticks: 0,
            id,
            stack: ItemStack::new(item, count),
            thrower: None,
            target: None,
            position: Vec3::new(0.5, 64.0, 0.5),
            previous: Vec3::new(0.5, 64.0, 0.5),
            velocity: Vec3::ZERO,
            on_ground: false,
            age: 0,
            pickup_delay: 0,
            bob_offset: 0.0,
            ticks: 0,
            needs_sync: false,
            stuck: Vec3::ZERO,
            was_touching_water: false,
            no_gravity: false,
            vertical_collision: false,
            horizontal_collision: false,
        };
        game.dropped.push(dropped(9, "minecraft:diamond", 3));

        let owner = Owner::Entity(Target::Item(9));
        assert_eq!(game.slots_named(&owner, "contents").len(), 1);
        assert_eq!(game.slots_named(&owner, "container.0").len(), 1);
        assert!(game.slots_named(&owner, "weapon.mainhand").is_empty());
        let slot = game.slots_named(&owner, "contents")[0].clone();
        let got = game.slot_get(&slot).unwrap();
        assert_eq!((&*got.item, got.count), ("minecraft:diamond", 3));
        assert!(game.slot_set(&slot, Some(ItemStack::new("minecraft:emerald", 2))));
        let got = game.slot_get(&slot).unwrap();
        assert_eq!((&*got.item, got.count), ("minecraft:emerald", 2));
        // An empty stack discards the entity, and the slot is then gone.
        assert!(game.slot_set(&slot, None));
        assert!(game.dropped.is_empty());
        assert!(!game.slot_set(&slot, Some(ItemStack::new("minecraft:diamond", 1))));
        game.dropped.push(dropped(10, "minecraft:stick", 1));
        let slot = game.slots_named(&Owner::Entity(Target::Item(10)), "contents")[0].clone();
        assert!(game.slot_set(&slot, Some(ItemStack::new("minecraft:air", 0))));
        assert!(game.dropped.is_empty());
    }

    /// `AbstractVillager.getSlot`: slots 300..307 (`villager.N`) address the
    /// villager's or wandering trader's eight-slot inventory.
    #[test]
    fn a_villager_inventory_slot_is_addressable() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        use horizon_client::mobs::Mob;
        let mut game = crate::game::native_machines::tests::server_game();
        let villager = game
            .res
            .mob_types()
            .get("minecraft:villager")
            .unwrap()
            .clone();
        game.mobs
            .push(Mob::new(5, villager, Vec3::new(0.5, 64.0, 0.5), 0.0));
        let owner = Owner::Entity(Target::Mob(5));
        assert_eq!(game.slots_named(&owner, "villager.*").len(), 8);
        assert!(game.slots_named(&owner, "villager.8").is_empty());
        assert_eq!(game.slots_named(&owner, "villager.3").len(), 1);
        let slot = game.slots_named(&owner, "villager.3")[0].clone();
        assert!(game.slot_get(&slot).is_none());
        assert!(game.slot_set(&slot, Some(ItemStack::new("minecraft:bread", 2))));
        let got = game.slot_get(&slot).unwrap();
        assert_eq!((&*got.item, got.count), ("minecraft:bread", 2));
        // Slot 3 stays slot 3 even though lower slots are empty.
        let s0 = game.slots_named(&owner, "villager.0")[0].clone();
        assert!(game.slot_get(&s0).is_none());
        assert_eq!(game.command_slot_at(&owner, 303), Some(slot.clone()));
        assert!(game.slot_set(&slot, None));
        assert!(game.slot_get(&slot).is_none());
        // A mob without an AbstractVillager inventory has no such slot.
        let pig = game.res.mob_types().get("minecraft:pig").unwrap().clone();
        game.mobs
            .push(Mob::new(6, pig, Vec3::new(0.5, 64.0, 0.5), 0.0));
        assert!(
            game.slots_named(&Owner::Entity(Target::Mob(6)), "villager.0")
                .is_empty()
        );
    }

    /// `AbstractChestedHorse.getSlot(499)`: `horse.chest` holds a
    /// `minecraft:chest` while a donkey, mule or llama is chested and is
    /// empty otherwise; setting it fits or removes the chest and its items.
    #[test]
    fn a_chested_horses_chest_slot_is_its_chest_item() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        use horizon_client::mobs::Mob;
        let mut game = crate::game::native_machines::tests::server_game();
        let donkey = game
            .res
            .mob_types()
            .get("minecraft:donkey")
            .unwrap()
            .clone();
        game.mobs
            .push(Mob::new(5, donkey, Vec3::new(0.5, 64.0, 0.5), 0.0));
        let owner = Owner::Entity(Target::Mob(5));
        assert_eq!(game.slots_named(&owner, "horse.chest").len(), 1);
        assert_eq!(game.command_slot_at(&owner, 499), Some(Slot::HorseChest(5)));
        // Unchested: the slot exists but reads empty and has no inventory.
        assert!(game.slot_get(&Slot::HorseChest(5)).is_none());
        assert!(game.slots_named(&owner, "horse.*").is_empty());
        // Any other item is refused and leaves the horse unchested.
        assert!(!game.slot_set(
            &Slot::HorseChest(5),
            Some(ItemStack::new("minecraft:bread", 1))
        ));
        assert!(!game.mobs[0].extra.chested);
        assert!(game.mobs[0].extra.items.is_empty());
        // A chest fits and sizes the chest to its 15 slots.
        assert!(game.slot_set(
            &Slot::HorseChest(5),
            Some(ItemStack::new("minecraft:chest", 1))
        ));
        assert!(game.mobs[0].extra.chested);
        assert_eq!(game.mobs[0].extra.items.len(), 15);
        let got = game.slot_get(&Slot::HorseChest(5)).unwrap();
        assert_eq!((&*got.item, got.count), ("minecraft:chest", 1));
        assert_eq!(game.slots_named(&owner, "horse.*").len(), 15);
        // Taking the chest off clears the inventories with it.
        let slot = game.slots_named(&owner, "horse.3")[0].clone();
        assert!(game.slot_set(&slot, Some(ItemStack::new("minecraft:apple", 4))));
        assert!(game.slot_set(&Slot::HorseChest(5), None));
        assert!(!game.mobs[0].extra.chested);
        assert!(game.mobs[0].extra.items.is_empty());
        assert!(game.slot_get(&Slot::HorseChest(5)).is_none());
        assert!(game.slots_named(&owner, "horse.*").is_empty());
        // An empty (air) stack clears it too.
        assert!(game.slot_set(
            &Slot::HorseChest(5),
            Some(ItemStack::new("minecraft:chest", 1))
        ));
        assert!(game.slot_set(
            &Slot::HorseChest(5),
            Some(ItemStack::new("minecraft:air", 0))
        ));
        assert!(!game.mobs[0].extra.chested);
        // A mule is an AbstractChestedHorse too.
        let mule = game.res.mob_types().get("minecraft:mule").unwrap().clone();
        game.mobs
            .push(Mob::new(6, mule, Vec3::new(0.5, 64.0, 0.5), 0.0));
        assert_eq!(
            game.command_slot_at(&Owner::Entity(Target::Mob(6)), 499),
            Some(Slot::HorseChest(6))
        );
        // A plain horse has no chest slot.
        let horse = game.res.mob_types().get("minecraft:horse").unwrap().clone();
        game.mobs
            .push(Mob::new(7, horse, Vec3::new(0.5, 64.0, 0.5), 0.0));
        let horse_owner = Owner::Entity(Target::Mob(7));
        assert!(game.slots_named(&horse_owner, "horse.chest").is_empty());
        assert!(game.command_slot_at(&horse_owner, 499).is_none());
        assert!(!game.slot_set(
            &Slot::HorseChest(7),
            Some(ItemStack::new("minecraft:chest", 1))
        ));
    }

    /// `AbstractHorse.getSlot`: `horse.N` (ids 500..514) addresses the chest
    /// inventory of a chested donkey, mule or llama, sized by
    /// `getInventoryColumns`; other species have no horse inventory slots.
    #[test]
    fn a_horses_inventory_slot_addresses_its_chest_items() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        use horizon_client::mobs::Mob;
        let mut game = crate::game::native_machines::tests::server_game();
        let llama = game.res.mob_types().get("minecraft:llama").unwrap().clone();
        let mut llama = Mob::new(7, llama, Vec3::new(0.5, 64.0, 0.5), 0.0);
        llama.extra.variant2 = 3; // strength 3: three columns, nine slots.
        llama.extra.chested = true;
        game.mobs.push(llama);
        let owner = Owner::Entity(Target::Mob(7));
        assert_eq!(game.slots_named(&owner, "horse.*").len(), 9);
        assert_eq!(game.slots_named(&owner, "horse.8").len(), 1);
        assert!(game.slots_named(&owner, "horse.9").is_empty());
        let slot = game.slots_named(&owner, "horse.3")[0].clone();
        assert_eq!(game.command_slot_at(&owner, 503), Some(slot.clone()));
        assert!(game.command_slot_at(&owner, 509).is_none());
        assert!(game.slot_get(&slot).is_none());
        assert!(game.slot_set(&slot, Some(ItemStack::new("minecraft:diamond", 2))));
        let got = game.slot_get(&slot).unwrap();
        assert_eq!((&*got.item, got.count), ("minecraft:diamond", 2));
        // Reading returns a copy of the stack.
        let mut copy = game.slot_get(&slot).unwrap();
        copy.count = 5;
        assert_eq!(copy.count, 5);
        assert_eq!(game.slot_get(&slot).unwrap().count, 2);
        // `/item replace ... from` copies a slot through get and set.
        let other = game.slots_named(&owner, "horse.8")[0].clone();
        let copied = game.slot_get(&slot);
        assert!(game.slot_set(&other, copied));
        assert_eq!(game.slot_get(&other).unwrap().count, 2);
        // An empty stack clears the slot, and slot 3 stays slot 3.
        assert!(game.slot_set(&slot, Some(ItemStack::new("minecraft:air", 0))));
        assert!(game.slot_get(&slot).is_none());
        assert!(game.slot_get(&other).is_some());
        assert!(!game.slot_set(
            &Slot::Horse(7, 9),
            Some(ItemStack::new("minecraft:stick", 1))
        ));
        // A chested donkey has all 15 slots (ids 500..514).
        let donkey = game
            .res
            .mob_types()
            .get("minecraft:donkey")
            .unwrap()
            .clone();
        let mut donkey = Mob::new(8, donkey, Vec3::new(0.5, 64.0, 0.5), 0.0);
        donkey.extra.chested = true;
        game.mobs.push(donkey);
        let owner = Owner::Entity(Target::Mob(8));
        assert_eq!(game.slots_named(&owner, "horse.*").len(), 15);
        let last = game.slots_named(&owner, "horse.14")[0].clone();
        assert_eq!(game.command_slot_at(&owner, 514), Some(last.clone()));
        assert!(game.command_slot_at(&owner, 515).is_none());
        assert!(game.slot_set(&last, Some(ItemStack::new("minecraft:gold_ingot", 3))));
        assert_eq!(&*game.slot_get(&last).unwrap().item, "minecraft:gold_ingot");
        // An unchested mule has no inventory slots and refuses direct writes.
        let mule = game.res.mob_types().get("minecraft:mule").unwrap().clone();
        game.mobs
            .push(Mob::new(9, mule, Vec3::new(0.5, 64.0, 0.5), 0.0));
        let owner = Owner::Entity(Target::Mob(9));
        assert!(game.slots_named(&owner, "horse.0").is_empty());
        assert!(!game.slot_set(
            &Slot::Horse(9, 0),
            Some(ItemStack::new("minecraft:stick", 1))
        ));
        // A plain horse never has a horse inventory, chested flag or not.
        let horse = game.res.mob_types().get("minecraft:horse").unwrap().clone();
        let mut horse = Mob::new(10, horse, Vec3::new(0.5, 64.0, 0.5), 0.0);
        horse.extra.chested = true;
        game.mobs.push(horse);
        let owner = Owner::Entity(Target::Mob(10));
        assert!(game.slots_named(&owner, "horse.0").is_empty());
        assert!(game.command_slot_at(&owner, 500).is_none());
        assert!(!game.slot_set(
            &Slot::Horse(10, 0),
            Some(ItemStack::new("minecraft:stick", 1))
        ));
        // A mob without a horse inventory has no horse slots either.
        let pig = game.res.mob_types().get("minecraft:pig").unwrap().clone();
        game.mobs
            .push(Mob::new(11, pig, Vec3::new(0.5, 64.0, 0.5), 0.0));
        assert!(
            game.slots_named(&Owner::Entity(Target::Mob(11)), "horse.*")
                .is_empty()
        );
    }

    /// `/item replace entity ... horse.chest` and `horse.3`: the command's
    /// slot ids reach the chest and the chest inventory.
    #[test]
    fn item_replace_entity_reaches_horse_slots() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        use horizon_client::mobs::Mob;
        let mut game = crate::game::native_machines::tests::server_game();
        let donkey = game
            .res
            .mob_types()
            .get("minecraft:donkey")
            .unwrap()
            .clone();
        game.mobs
            .push(Mob::new(12, donkey, Vec3::new(0.5, 64.0, 0.5), 0.0));
        game.build_registries();
        game.set_allow_commands(true);
        assert!(game.run_command(
            "item replace entity @e[type=minecraft:donkey,limit=1] horse.chest with minecraft:chest"
        ));
        let mob = game.mobs.iter().find(|m| m.id == 12).unwrap();
        assert!(mob.extra.chested);
        assert_eq!(mob.extra.items.len(), 15);
        assert!(game.run_command(
            "item replace entity @e[type=minecraft:donkey,limit=1] horse.3 with minecraft:diamond 2"
        ));
        let mob = game.mobs.iter().find(|m| m.id == 12).unwrap();
        let stack = mob.extra.items[3].as_ref().unwrap();
        assert_eq!((&*stack.item, stack.count), ("minecraft:diamond", 2));
        // A non-chest item fails on horse.chest: no target changed.
        assert!(!game.run_command(
            "item replace entity @e[type=minecraft:donkey,limit=1] horse.chest with minecraft:dirt"
        ));
        // Air clears the chest and its items.
        assert!(game.run_command(
            "item replace entity @e[type=minecraft:donkey,limit=1] horse.chest with minecraft:air"
        ));
        let mob = game.mobs.iter().find(|m| m.id == 12).unwrap();
        assert!(!mob.extra.chested);
        assert!(mob.extra.items.is_empty());
    }
}
