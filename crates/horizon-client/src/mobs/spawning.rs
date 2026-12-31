//! Natural spawning rules: `SpawnPlacements` placement types and each
//! species' spawn predicate (`checkAnimalSpawnRules`, `checkMonsterSpawnRules`,
//! water animals, bats...), and `finalizeSpawn` (variants, colours, babies,
//! equipment).
use super::finalize as fin;
use super::{
    Mob, MobWorld, Species,
    farm::Climate,
    finalize::{
        Ageable, Attr, Group, OFFHAND, Reason, ageable as is_ageable, set_age, set_baby, set_base,
        set_drop_chance, set_item,
    },
};
use horizon_core::random::{LegacyRandom, RandomSource};

/// Biome facts finalizeSpawn and the spawn rules read.
#[derive(Clone, Copy, Debug, Default)]
pub struct BiomeFacts {
    pub climate: Climate,
    /// Biome temperature at the position (strays in cold biomes, snow foxes).
    pub temperature: f32,
    pub snowy: bool,
    /// `#minecraft:spawns_snow_foxes` (`Fox.Variant.byBiome`: snow, else red).
    pub snow_fox: bool,
    pub swamp: bool,
    pub ocean: bool,
    pub mushroom: bool,
    pub desert: bool,
    pub jungle: bool,
    /// Frog variant from `spawns_warm/cold_variant_frogs` (0 temperate, 1 warm, 2 cold).
    pub frog: u8,
    /// Wolf variant index (`tame::WOLF_VARIANTS`).
    pub wolf: u8,
    /// `MoonBrightnessCheck(>= 0.9)`: the full moon.
    pub full_moon: bool,
    /// `spawns_coral_variant_zombie_nautilus` (the warm ocean).
    pub coral_nautilus: bool,
}
/// `SpawnPlacements.isSpawnPositionOk` for the species.
pub fn placement_ok(species: Species, w: &MobWorld, x: i32, y: i32, z: i32) -> bool {
    super::spawn_rules::is_spawn_position_ok(species, w, x, y, z)
}
/// Mob.finalizeSpawn for natural, chunk-generation and summoned mobs.
/// `DifficultyInstance`: the local difficulty at a position.
#[derive(Clone, Copy, Debug)]
pub struct LocalDifficulty {
    /// The world difficulty id, 0 peaceful to 3 hard.
    pub base: u8,
    pub effective: f32,
    /// The world difficulty is normal.
    pub normal: bool,
    /// The world difficulty is hard.
    pub hard: bool,
    /// `Difficulty.getId`: 0 peaceful to 3 hard.
    pub id: u8,
}
/// `DimensionType.MOON_BRIGHTNESS_PER_PHASE`.
pub const MOON_BRIGHTNESS: [f32; 8] = [1.0, 0.75, 0.5, 0.25, 0.0, 0.25, 0.5, 0.75];
impl LocalDifficulty {
    /// `calculateDifficulty` from the difficulty id (0 peaceful to 3 hard),
    /// the overworld clock, the chunk's inhabited time and the moon.
    pub fn new(base: u8, total: i64, inhabited: i64, moon: f32) -> Self {
        let hard = base == 3;
        let normal = base == 2;
        if base == 0 {
            return Self {
                base,
                effective: 0.0,
                normal,
                hard,
                id: base,
            };
        }
        let global = ((total as f32 - 72000.0) / 1_440_000.0).clamp(0.0, 1.0) * 0.25;
        let mut local =
            (inhabited as f32 / 3_600_000.0).clamp(0.0, 1.0) * if hard { 1.0 } else { 0.75 };
        local += (moon * 0.25).clamp(0.0, global);
        if base == 1 {
            local *= 0.5;
        }
        Self {
            base,
            effective: f32::from(base) * (0.75 + global + local),
            normal,
            hard,
            id: base,
        }
    }
    /// `getSpecialMultiplier`.
    pub fn special(&self) -> f32 {
        if self.effective < 2.0 {
            0.0
        } else if self.effective > 4.0 {
            1.0
        } else {
            (self.effective - 2.0) / 2.0
        }
    }
}
/// The armour and toughness each vanilla armour piece adds.
pub fn armor_stats(item: &str) -> (f32, f32) {
    let Some(name) = item.strip_prefix("minecraft:") else {
        return (0.0, 0.0);
    };
    let slot = ["helmet", "chestplate", "leggings", "boots"]
        .iter()
        .position(|p| name.ends_with(p));
    let Some(slot) = slot else { return (0.0, 0.0) };
    let (points, toughness): ([f32; 4], f32) = match name.split('_').next() {
        Some("leather") => ([1.0, 3.0, 2.0, 1.0], 0.0),
        Some("golden") => ([2.0, 5.0, 3.0, 1.0], 0.0),
        Some("chainmail") => ([2.0, 5.0, 4.0, 1.0], 0.0),
        Some("iron") => ([2.0, 6.0, 5.0, 2.0], 0.0),
        Some("turtle") => ([2.0, 0.0, 0.0, 0.0], 0.0),
        Some("diamond") => ([3.0, 8.0, 6.0, 3.0], 2.0),
        _ => return (0.0, 0.0),
    };
    (points[slot], toughness)
}
/// The armour and toughness a horse armor item adds in the body slot
/// (`ArmorMaterial.createAttributes(ArmorType.BODY)`).
pub fn horse_armor_stats(item: &str) -> (f32, f32) {
    match item.strip_prefix("minecraft:") {
        Some("leather_horse_armor") => (3.0, 0.0),
        Some("iron_horse_armor") => (5.0, 0.0),
        Some("golden_horse_armor") => (7.0, 0.0),
        Some("diamond_horse_armor") => (11.0, 2.0),
        _ => (0.0, 0.0),
    }
}

/// The random streams finalizeSpawn reads. Vanilla draws from `level.random`
/// (`$$0.getRandom()`) for most rules and from the entity's own random for
/// variants, sound variants, piglin weapons, zombie attributes and salmon
/// sizes. The single-stream entry point borrows one stream for both, so a
/// caller that only has the mob's random sees the draws in vanilla's order.
enum Randoms<'a> {
    Same(&'a mut LegacyRandom),
    Split {
        level: &'a mut LegacyRandom,
        entity: &'a mut LegacyRandom,
    },
}
impl<'a> Randoms<'a> {
    fn level(&mut self) -> &mut LegacyRandom {
        match self {
            Self::Same(r) => &mut **r,
            Self::Split { level, .. } => &mut **level,
        }
    }
    fn entity(&mut self) -> &mut LegacyRandom {
        match self {
            Self::Same(r) => &mut **r,
            Self::Split { entity, .. } => &mut **entity,
        }
    }
    fn entity_state(&self) -> u64 {
        match self {
            Self::Same(r) => r.state(),
            Self::Split { entity, .. } => entity.state(),
        }
    }
    fn level_float(&mut self) -> f32 {
        self.level().next_float()
    }
    fn level_double(&mut self) -> f64 {
        self.level().next_double()
    }
    fn level_int(&mut self, bound: i32) -> i32 {
        self.level().next_int_bound(bound).unwrap_or(0)
    }
    fn level_uniform(&mut self, min: i32, max: i32) -> i32 {
        self.level()
            .next_int_between_inclusive(min, max)
            .unwrap_or(min)
    }
    fn level_bool(&mut self) -> bool {
        self.level().next_boolean()
    }
    fn entity_float(&mut self) -> f32 {
        self.entity().next_float()
    }
    fn entity_int(&mut self, bound: i32) -> i32 {
        self.entity().next_int_bound(bound).unwrap_or(0)
    }
}

/// `AgeableMob.AgeableMobGroupData`, shared by a pack.
fn group_ageable(g: &mut Group) -> Option<&mut Ageable> {
    match g {
        Group::Ageable(a)
        | Group::Horse(a, _)
        | Group::Llama(a, _)
        | Group::Fox(a, _)
        | Group::Rabbit(a, _)
        | Group::Axolotl(a, _)
        | Group::Wolf(a, _) => Some(a),
        _ => None,
    }
}
/// `Mob.finalizeSpawn`: the follow range spawn bonus and left-handedness.
fn mob(m: &mut Mob, g: Option<Group>, rng: &mut Randoms) -> Option<Group> {
    fin::mob_spawn(m, rng.level());
    g
}
/// `AgeableMob.finalizeSpawn`: the group's baby roll, then `Mob`.
fn ageable(m: &mut Mob, g: Option<Group>, rng: &mut Randoms) -> Option<Group> {
    let mut g = g.unwrap_or(Group::Ageable(Ageable::babies(true)));
    if let Some(a) = group_ageable(&mut g) {
        let (should, size, chance) = (a.should_spawn_baby, a.size, a.baby_chance);
        if should && size > 0 && rng.level_float() <= chance {
            // 1.21.5 AgeableMob.finalizeSpawn uses -24000 for every species
            // (a sniffer's baby start age is -48000 only in later versions).
            set_age(m, -24000);
        }
        if let Some(a) = group_ageable(&mut g) {
            a.size += 1;
        }
    }
    mob(m, Some(g), rng)
}

/// A brain memory finalizeSpawn sets: value and ticks until it expires.
fn set_memory(m: &mut Mob, name: &'static str, value: i64, ttl: i64) {
    match m.extra.memories.iter_mut().find(|x| x.0 == name) {
        Some(x) => *x = (name, value, ttl),
        None => m.extra.memories.push((name, value, ttl)),
    }
}

/// `Mob.populateDefaultEquipmentSlots`: sometimes a set of armour, from the
/// head down, of one random material (1.21.5: no copper tier).
fn populate_armor(m: &mut Mob, d: &LocalDifficulty, rng: &mut Randoms) {
    if rng.level_float() >= 0.15 * d.special() {
        return;
    }
    let mut kind = rng.level_int(2);
    for _ in 1..=3 {
        if rng.level_float() < 0.095 {
            kind += 1;
        }
    }
    let partial = if d.hard { 0.1 } else { 0.25 };
    const MATERIAL: [&str; 5] = ["leather", "golden", "chainmail", "iron", "diamond"];
    let mut first = true;
    // EQUIPMENT_POPULATION_ORDER: head, chest, legs, feet.
    for (slot, piece) in [
        (fin::HEAD, "helmet"),
        (fin::CHEST, "chestplate"),
        (fin::LEGS, "leggings"),
        (fin::FEET, "boots"),
    ] {
        if !first && rng.level_float() < partial {
            break;
        }
        first = false;
        if fin::item(m, slot).is_none()
            && let Some(material) = MATERIAL.get(kind as usize)
        {
            set_item(m, slot, &format!("minecraft:{material}_{piece}"));
        }
    }
}

/// `populateDefaultEquipmentSlots` of each class (1.21.5: no spears, no
/// copper).
fn populate(m: &mut Mob, d: &LocalDifficulty, rng: &mut Randoms) {
    use Species as S;
    match m.species() {
        S::Zombie | S::Husk | S::ZombieVillager => {
            populate_armor(m, d, rng);
            let chance = if d.hard { 0.05 } else { 0.01 };
            if rng.level_float() < chance {
                let weapon = if rng.level_int(3) == 0 {
                    "minecraft:iron_sword"
                } else {
                    "minecraft:iron_shovel"
                };
                set_item(m, fin::MAINHAND, weapon);
            }
        }
        S::Drowned => {
            if f64::from(rng.level_float()) > 0.9 {
                let weapon = if rng.level_int(16) < 10 {
                    "minecraft:trident"
                } else {
                    "minecraft:fishing_rod"
                };
                set_item(m, fin::MAINHAND, weapon);
            }
        }
        S::ZombifiedPiglin => set_item(m, fin::MAINHAND, "minecraft:golden_sword"),
        S::WitherSkeleton => set_item(m, fin::MAINHAND, "minecraft:stone_sword"),
        s if is_skeleton(s) => {
            populate_armor(m, d, rng);
            set_item(m, fin::MAINHAND, "minecraft:bow");
        }
        S::Pillager => set_item(m, fin::MAINHAND, "minecraft:crossbow"),
        S::Vindicator => {
            if super::raider::state(m).is_none_or(|s| s.raid_id.is_none()) {
                set_item(m, fin::MAINHAND, "minecraft:iron_axe");
            }
        }
        S::Piglin => {
            if !m.is_baby() {
                for (slot, piece) in [
                    (fin::HEAD, "helmet"),
                    (fin::CHEST, "chestplate"),
                    (fin::LEGS, "leggings"),
                    (fin::FEET, "boots"),
                ] {
                    if rng.level_float() < 0.1 {
                        set_item(m, slot, &format!("minecraft:golden_{piece}"));
                    }
                }
            }
        }
        S::PiglinBrute => set_item(m, fin::MAINHAND, "minecraft:golden_axe"),
        S::Vex => {
            set_item(m, fin::MAINHAND, "minecraft:iron_sword");
            set_drop_chance(m, fin::MAINHAND, 0.0);
        }
        S::Fox => populate_fox_equipment(m, rng.level()),
        _ => populate_armor(m, d, rng),
    }
}
fn is_skeleton(s: Species) -> bool {
    matches!(
        s,
        Species::Skeleton
            | Species::Stray
            | Species::Bogged
            | Species::Parched
            | Species::WitherSkeleton
    )
}
/// `Fox.populateDefaultEquipmentSlots`, from the level random.
fn populate_fox_equipment(m: &mut Mob, random: &mut impl RandomSource) {
    if random.next_float() < 0.2 {
        let odds = random.next_float();
        let held = if odds < 0.05 {
            "minecraft:emerald"
        } else if odds < 0.2 {
            "minecraft:egg"
        } else if odds < 0.4 {
            if random.next_boolean() {
                "minecraft:rabbit_foot"
            } else {
                "minecraft:rabbit_hide"
            }
        } else if odds < 0.6 {
            "minecraft:wheat"
        } else if odds < 0.8 {
            "minecraft:leather"
        } else {
            "minecraft:feather"
        };
        set_item(m, fin::MAINHAND, held);
    }
}

/// `AbstractHorse.randomizeAttributes` and its subclasses; Camel has none.
fn horse(m: &mut Mob, g: Option<Group>, rng: &mut Randoms) -> Option<Group> {
    let g = g.or(Some(Group::Ageable(Ageable::chance(0.2))));
    use Species as S;
    match m.species() {
        S::Horse => {
            let r = rng.level();
            let health = 15.0
                + r.next_int_bound(8).unwrap_or(0) as f32
                + r.next_int_bound(9).unwrap_or(0) as f32;
            set_base(m, Attr::MaxHealth, f64::from(health));
            let speed = (f64::from(0.45f32)
                + r.next_double() * 0.3
                + r.next_double() * 0.3
                + r.next_double() * 0.3)
                * 0.25;
            set_base(m, Attr::MovementSpeed, speed);
            let jump = f64::from(0.4f32)
                + r.next_double() * 0.2
                + r.next_double() * 0.2
                + r.next_double() * 0.2;
            set_base(m, Attr::JumpStrength, jump);
            m.extra.vector[0] = jump;
        }
        S::Donkey | S::Mule => {
            let r = rng.level();
            let health = 15.0
                + r.next_int_bound(8).unwrap_or(0) as f32
                + r.next_int_bound(9).unwrap_or(0) as f32;
            set_base(m, Attr::MaxHealth, f64::from(health));
            m.extra.vector[0] = 0.5;
        }
        S::Llama | S::TraderLlama => {
            let r = rng.level();
            let health = 15.0
                + r.next_int_bound(8).unwrap_or(0) as f32
                + r.next_int_bound(9).unwrap_or(0) as f32;
            set_base(m, Attr::MaxHealth, f64::from(health));
            m.extra.vector[0] = m.kind.jump_strength;
        }
        S::SkeletonHorse | S::ZombieHorse => {
            let r = rng.level();
            let jump = f64::from(0.4f32)
                + r.next_double() * 0.2
                + r.next_double() * 0.2
                + r.next_double() * 0.2;
            set_base(m, Attr::JumpStrength, jump);
            m.extra.vector[0] = jump;
        }
        _ => {}
    }
    ageable(m, g, rng)
}

/// `Zombie.finalizeSpawn` (Husk and the other subclasses inherit it; 1.21.5
/// has no husk camel, drowned nautilus or zombie horse jockey logic).
fn zombie_finalize(
    m: &mut Mob,
    _biome: &BiomeFacts,
    difficulty: &LocalDifficulty,
    reason: Reason,
    g: Option<Group>,
    rng: &mut Randoms,
) -> Option<Group> {
    let special = difficulty.special();
    let mut g = mob(m, g, rng);
    if reason != Reason::Conversion {
        m.extra.pick_up_loot = rng.level_float() < 0.55 * special;
    }
    if g.is_none() {
        g = Some(Group::Zombie {
            baby: rng.level_float() < 0.05,
            jockey: true,
        });
    }
    if let Some(Group::Zombie { baby, jockey }) = &g {
        if *baby {
            set_baby(m, true);
            // Chicken jockey mounts need the level's entities and are made by
            // the live spawn path (`game::passengers::spawn_jockeys`).
            let _ = *jockey;
        }
        let can_break_doors = rng.level_float() < special * 0.1;
        super::doors::set_can_break_doors(m, can_break_doors);
        if reason != Reason::Conversion {
            populate(m, difficulty, rng);
        }
    }
    fin::zombie_attributes_with(m, special, reason, rng.entity());
    g
}

/// `finalizeSpawn` of the mob's class, with the two vanilla random streams.
fn finalize_inner(
    m: &mut Mob,
    biome: &BiomeFacts,
    difficulty: &LocalDifficulty,
    reason: Reason,
    g: Option<Group>,
    rng: &mut Randoms,
) -> Option<Group> {
    use Species as S;
    // `EntityType.create` runs the bee goal constructors' level random draws
    // before finalizeSpawn.
    fin::constructor_level_draws(&m.kind.id, rng.level());
    let s = m.species();
    let climate_index = match biome.climate {
        Climate::Temperate => 0,
        Climate::Warm => 1,
        Climate::Cold => 2,
    };
    match s {
        S::Pig | S::Cow | S::Chicken => {
            // `VariantUtils.selectVariantToSpawn` still draws one entry from
            // the entity's own random even when only one variant matches.
            let _ = rng.entity_int(1);
            m.extra.variant = climate_index;
            ageable(m, g, rng)
        }
        S::Cat => {
            let g = ageable(m, g, rng);
            // CatVariants.selectVariantToSpawn: the entries are in registry
            // (name) order; the others are the fallback priority-0 entries and
            // all_black joins on a full moon.
            m.extra.variant = if biome.full_moon {
                const FULL: [u8; 11] = [10, 1, 4, 5, 9, 6, 7, 2, 3, 0, 8];
                FULL[rng.entity_int(11) as usize]
            } else {
                const NORMAL: [u8; 10] = [1, 4, 5, 9, 6, 7, 2, 3, 0, 8];
                NORMAL[rng.entity_int(10) as usize]
            };
            g
        }
        S::Wolf => {
            let g = match g {
                Some(Group::Wolf(a, v)) => {
                    m.extra.variant = v;
                    Some(Group::Wolf(a, v))
                }
                _ => {
                    // WolfVariants.selectVariantToSpawn: one matching entry.
                    let _ = rng.entity_int(1);
                    m.extra.variant = biome.wolf;
                    Some(Group::Wolf(Ageable::babies(false), biome.wolf))
                }
            };
            // WolfSoundVariants.pickRandomSoundVariant (1.21.5: wolves are
            // the only mobs with sound variants, drawn from this.random).
            let sounds = fin::sound_variants(Species::Wolf).len() as i32;
            m.extra.sound_variant = Some(rng.entity_int(sounds) as u8);
            ageable(m, g, rng)
        }
        S::Frog => {
            let _ = rng.entity_int(1);
            m.extra.variant = biome.frog;
            let jump = rng.level_uniform(100, 140);
            set_memory(m, "long_jump_cooling_down", i64::from(jump), i64::MAX);
            ageable(m, g, rng)
        }
        S::ZombieNautilus => {
            // `zombie_nautilus_variant` has no entries in 1.21.5; the
            // cooldown still comes from the level random.
            let cooldown = rng.level_uniform(2400, 3600);
            set_memory(m, "attack_target_cooldown", i64::from(cooldown), i64::MAX);
            m.extra.counter = cooldown;
            ageable(m, g, rng)
        }
        S::Nautilus => {
            let cooldown = rng.level_uniform(2400, 3600);
            set_memory(m, "attack_target_cooldown", i64::from(cooldown), i64::MAX);
            m.extra.counter = cooldown;
            ageable(m, g, rng)
        }
        S::Sheep => {
            m.extra.color = super::farm::sheep_color(biome.climate, rng.level());
            ageable(m, g, rng)
        }
        S::Rabbit => {
            let roll = rng.level_int(100);
            let mut variant = if biome.snow_fox {
                if roll < 80 { 1 } else { 3 }
            } else if biome.desert {
                4
            } else if roll < 50 {
                0
            } else if roll < 90 {
                5
            } else {
                2
            };
            let g = match g {
                Some(Group::Rabbit(a, v)) => {
                    variant = v;
                    Group::Rabbit(a, v)
                }
                _ => Group::Rabbit(Ageable::chance(1.0), variant),
            };
            m.extra.variant = variant;
            ageable(m, Some(g), rng)
        }
        S::Horse => {
            let (g, variant) = match g {
                Some(Group::Horse(a, v)) => (Group::Horse(a, v), v),
                _ => {
                    let v = rng.level_int(7) as u8;
                    (Group::Horse(Ageable::babies(true), v), v)
                }
            };
            let markings = rng.level_int(5) as u8;
            m.extra.variant = variant;
            m.extra.variant2 = markings;
            horse(m, Some(g), rng)
        }
        S::Llama | S::TraderLlama => {
            let mut g = g;
            if s == S::TraderLlama {
                if reason == Reason::Event {
                    set_age(m, 0);
                }
                if g.is_none() {
                    g = Some(Group::Ageable(Ageable::babies(false)));
                }
            }
            let max = if rng.level_float() < 0.04 { 5 } else { 3 };
            m.extra.variant2 = (1 + rng.level_int(max)) as u8;
            let g = match g {
                Some(Group::Llama(a, v)) => {
                    m.extra.variant = v;
                    Group::Llama(a, v)
                }
                _ => {
                    let v = rng.level_int(4) as u8;
                    m.extra.variant = v;
                    Group::Llama(Ageable::babies(true), v)
                }
            };
            horse(m, Some(g), rng)
        }
        S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse => horse(m, g, rng),
        S::Camel | S::CamelHusk => {
            super::camel::stand_up_instantly(m);
            horse(m, g, rng)
        }
        S::Goat => {
            fin::goat_init_memories(m, rng.level());
            m.extra.screaming = rng.level_double() < 0.02;
            let baby = m.is_baby();
            set_base(m, Attr::AttackDamage, if baby { 1.0 } else { 2.0 });
            m.extra.lost_horns = [baby, baby];
            if !m.is_baby() && rng.level_float() < 0.1 {
                let left = rng.level_bool();
                m.extra.lost_horns[usize::from(!left)] = true;
            }
            ageable(m, g, rng)
        }
        S::Panda => {
            let main = fin::panda_gene(rng.level_int(16));
            let hidden = fin::panda_gene(rng.level_int(16));
            m.extra.variant = main;
            m.extra.variant2 = hidden;
            super::panda::set_attributes(m);
            ageable(m, g.or(Some(Group::Ageable(Ageable::chance(0.2)))), rng)
        }
        S::PolarBear | S::Ocelot => {
            ageable(m, g.or(Some(Group::Ageable(Ageable::chance(1.0)))), rng)
        }
        S::Fox => {
            let mut variant = u8::from(biome.snow_fox);
            let mut baby = false;
            let g = match g {
                Some(Group::Fox(a, v)) => {
                    variant = v;
                    baby = a.size >= 2;
                    Group::Fox(a, v)
                }
                _ => Group::Fox(Ageable::babies(false), variant),
            };
            m.extra.variant = variant;
            if baby {
                set_age(m, -24000);
            }
            populate_fox_equipment(m, rng.level());
            ageable(m, Some(g), rng)
        }
        S::Parrot => {
            m.extra.variant = rng.level_int(5) as u8;
            ageable(m, g.or(Some(Group::Ageable(Ageable::babies(false)))), rng)
        }
        S::Axolotl => {
            if reason == Reason::Bucket {
                return g;
            }
            let mut baby = false;
            let g = match g {
                Some(Group::Axolotl(a, types)) => {
                    baby = a.size >= 2;
                    Group::Axolotl(a, types)
                }
                _ => {
                    let a = rng.level_int(4) as u8;
                    let b = rng.level_int(4) as u8;
                    Group::Axolotl(Ageable::babies(false), [a, b])
                }
            };
            if let Group::Axolotl(_, types) = g {
                m.extra.variant = types[rng.level_int(2) as usize];
            }
            if baby {
                set_age(m, -24000);
            }
            ageable(m, Some(g), rng)
        }
        S::Squid | S::GlowSquid => {
            ageable(m, g.or(Some(Group::Ageable(Ageable::chance(0.05)))), rng)
        }
        S::Dolphin => {
            m.air = 4800;
            m.head_pitch = 0.0;
            ageable(m, g.or(Some(Group::Ageable(Ageable::chance(0.1)))), rng)
        }
        S::Turtle => {
            m.extra.home = Some([
                m.position.x.floor() as i32,
                m.position.y.floor() as i32,
                m.position.z.floor() as i32,
            ]);
            ageable(m, g, rng)
        }
        S::Villager | S::WanderingTrader => {
            if s == S::Villager {
                if reason == Reason::Breeding {
                    m.extra.variant2 = 0;
                }
                // Villager.finalizeSpawn: only these spawn reasons pull the
                // type from the biome.
                if matches!(
                    reason,
                    Reason::Command
                        | Reason::SpawnItemUse
                        | Reason::Spawner
                        | Reason::TrialSpawner
                        | Reason::Dispenser
                ) {
                    m.extra.variant = villager_type(biome);
                }
            }
            ageable(m, g.or(Some(Group::Ageable(Ageable::babies(false)))), rng)
        }
        S::Hoglin => {
            if rng.level_float() < 0.2 {
                set_baby(m, true);
            }
            ageable(m, g, rng)
        }
        S::Zoglin => {
            if rng.level_float() < 0.2 {
                set_baby(m, true);
            }
            mob(m, g, rng)
        }
        S::Strider => {
            // The jockey rolls make entities and live in `spawn_jockeys`; the
            // strider itself only gets its group's baby chance here.
            if m.is_baby() {
                return ageable(m, g, rng);
            }
            ageable(m, g.or(Some(Group::Ageable(Ageable::chance(0.5)))), rng)
        }
        S::SulfurCube => {
            let g = ageable(m, g, rng);
            super::sulfur_cube::finalize(m);
            g
        }
        S::Slime | S::MagmaCube => {
            let mut scale = rng.level_int(3);
            if scale < 2 && rng.level_float() < 0.5 * difficulty.special() {
                scale += 1;
            }
            super::cube::set_size(m, 1 << scale);
            mob(m, g, rng)
        }
        S::Cod | S::Salmon | S::TropicalFish => {
            if s == S::Salmon {
                // WeightedList (small 30, medium 50, large 15) on the
                // salmon's own random.
                let r = rng.entity_int(95);
                m.extra.variant = if r < 30 {
                    0
                } else if r < 80 {
                    1
                } else {
                    2
                };
            }
            let given = g;
            let _ = mob(m, None, rng);
            let g = match given {
                None => Group::School(m.id, None),
                Some(Group::School(leader, v)) => {
                    m.extra.leader = Some(leader);
                    Group::School(leader, v)
                }
                Some(other) => other,
            };
            if s != S::TropicalFish {
                return Some(g);
            }
            let (g, (p, b, c)) = match g {
                Group::School(leader, Some(v)) => (Group::School(leader, Some(v)), v),
                other => {
                    if f64::from(rng.level_float()) < 0.9 {
                        let v = super::aquatic::COMMON_TROPICAL[rng.level_int(22) as usize];
                        (Group::School(m.id, Some(v)), v)
                    } else {
                        m.extra.lone = true;
                        let p = rng.level_int(12) as u8;
                        let b = rng.level_int(16) as u8;
                        let c = rng.level_int(16) as u8;
                        (other, (p, b, c))
                    }
                }
            };
            m.extra.variant = p;
            m.extra.variant2 = b;
            m.extra.variant3 = c;
            Some(g)
        }
        S::Zombie | S::Husk | S::ZombifiedPiglin => {
            zombie_finalize(m, biome, difficulty, reason, g, rng)
        }
        S::ZombieVillager => {
            m.extra.variant = villager_type(biome);
            // ZombieVillager's constructor picks the profession from the
            // fresh entity's random, before anything seeds it.
            let mut fresh = LegacyRandom::new(
                (rng.entity_state() as i64).wrapping_mul(0x5851_F42D_4C95_7F2D) ^ i64::from(m.id),
            );
            m.extra.variant2 = fresh.next_int_bound(15).unwrap_or(0) as u8;
            zombie_finalize(m, biome, difficulty, reason, g, rng)
        }
        S::Drowned => {
            let g = zombie_finalize(m, biome, difficulty, reason, g, rng);
            if fin::item(m, OFFHAND).is_none() && rng.level_float() < 0.03 {
                set_item(m, OFFHAND, "minecraft:nautilus_shell");
                set_drop_chance(m, OFFHAND, 2.0);
            }
            g
        }
        s if is_skeleton(s) => {
            let g = mob(m, g, rng);
            populate(m, difficulty, rng);
            m.extra.pick_up_loot = rng.level_float() < 0.55 * difficulty.special();
            if s == S::WitherSkeleton {
                set_base(m, Attr::AttackDamage, 4.0);
            }
            g
        }
        S::Spider => {
            let mut g = mob(m, g, rng);
            // The skeleton jockey roll (one in a hundred) creates an entity
            // and lives in `spawn_jockeys`; the effects group is here.
            if g.is_none() {
                let mut effect = None;
                if difficulty.hard && rng.level_float() < 0.1 * difficulty.special() {
                    effect = Some(match rng.level_int(5) {
                        0 | 1 => "minecraft:speed",
                        2 => "minecraft:strength",
                        3 => "minecraft:regeneration",
                        _ => "minecraft:invisibility",
                    });
                }
                g = Some(Group::Spider(effect));
            }
            if let Some(Group::Spider(Some(effect))) = g {
                m.add_effect(effect, -1, 0);
            }
            g
        }
        S::CaveSpider => g,
        S::Pillager => {
            populate(m, difficulty, rng);
            mob(m, g, rng)
        }
        S::Vindicator => {
            let g = mob(m, g, rng);
            populate(m, difficulty, rng);
            g
        }
        S::Illusioner => {
            set_item(m, fin::MAINHAND, "minecraft:bow");
            mob(m, g, rng)
        }
        S::Piglin => {
            if reason != Reason::Structure {
                if rng.level_float() < 0.2 {
                    set_baby(m, true);
                } else if !m.is_baby() {
                    // createSpawnWeapon, from the piglin's own random.
                    let weapon = if rng.entity_float() < 0.5 {
                        "minecraft:crossbow"
                    } else {
                        "minecraft:golden_sword"
                    };
                    set_item(m, fin::MAINHAND, weapon);
                }
            }
            let hunt = rng.level_uniform(600, 2400);
            set_memory(m, "hunted_recently", 1, i64::from(hunt));
            populate(m, difficulty, rng);
            mob(m, g, rng)
        }
        S::PiglinBrute => {
            let home = [
                m.position.x.floor() as i32,
                m.position.y.floor() as i32,
                m.position.z.floor() as i32,
            ];
            m.extra.home = Some(home);
            set_memory(m, "home", 0, i64::MAX);
            populate(m, difficulty, rng);
            mob(m, g, rng)
        }
        S::Vex => {
            populate(m, difficulty, rng);
            mob(m, g, rng)
        }
        S::Warden => {
            super::warden::finalize(m, false, &mut Vec::new());
            mob(m, g, rng)
        }
        S::Phantom => {
            let at = [
                m.position.x.floor() as i32,
                m.position.y.floor() as i32,
                m.position.z.floor() as i32,
            ];
            m.extra.home = Some([at[0], at[1] + 5, at[2]]);
            m.extra.size = 0;
            mob(m, g, rng)
        }
        S::Shulker => {
            m.yaw = 0.0;
            m.head_yaw = 0.0;
            m.previous_yaw = 0.0;
            m.previous_head_yaw = 0.0;
            mob(m, g, rng)
        }
        _ if is_ageable(s) => ageable(m, g, rng),
        _ => mob(m, g, rng),
    }
}

/// `Mob.finalizeSpawn` for natural, chunk-generation and summoned mobs.
/// Single-stream: every draw comes from `m.random` in vanilla's order.
pub fn finalize(m: &mut Mob, biome: &BiomeFacts, difficulty: &LocalDifficulty) {
    let _ = finalize_with_reason(m, biome, difficulty, Reason::Natural, None);
}
/// [`finalize`] with the spawn reason and pack group data.
pub fn finalize_with_reason(
    m: &mut Mob,
    biome: &BiomeFacts,
    difficulty: &LocalDifficulty,
    reason: Reason,
    group: Option<Group>,
) -> Option<Group> {
    let mut stream = std::mem::replace(&mut m.random, LegacyRandom::new(0));
    let mut rng = Randoms::Same(&mut stream);
    let out = finalize_inner(m, biome, difficulty, reason, group, &mut rng);
    m.random = stream;
    out
}
/// [`finalize`] with the level random passed apart from the entity's own
/// random (`m.random`), as vanilla's `finalizeSpawn` draws.
pub fn finalize_with_randoms(
    m: &mut Mob,
    biome: &BiomeFacts,
    difficulty: &LocalDifficulty,
    level_random: &mut LegacyRandom,
    reason: Reason,
    group: Option<Group>,
) -> Option<Group> {
    let mut entity = std::mem::replace(&mut m.random, LegacyRandom::new(0));
    let mut rng = Randoms::Split {
        level: level_random,
        entity: &mut entity,
    };
    let out = finalize_inner(m, biome, difficulty, reason, group, &mut rng);
    m.random = entity;
    out
}
/// A baby from `Animal.spawnChildFromBreeding`: `getBreedOffspring` creates
/// it without `finalizeSpawn`, so it never ran `Mob.finalizeSpawn`. Undoes
/// that part of `finalize`: no `random_spawn_bonus`, right-handed.
pub fn bred_offspring(m: &mut Mob) {
    use super::finalize::{Attr, remove_modifier};
    remove_modifier(m, Attr::FollowRange, "minecraft:random_spawn_bonus");
    m.extra.left_handed = false;
}
/// VillagerType.byBiome
pub fn villager_type(b: &BiomeFacts) -> u8 {
    if b.desert {
        1
    } else if b.jungle {
        2
    } else if b.snowy {
        4
    } else if b.swamp {
        5
    } else if b.climate == Climate::Warm {
        3
    } else if b.climate == Climate::Cold && b.temperature < 0.4 {
        6
    } else {
        0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::finalize::{Attr, has_modifier, value};

    fn types() -> Option<crate::mobs::MobTypes> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return None;
        }
        Some(crate::mobs::MobTypes::load(&root).unwrap())
    }
    fn spawn(types: &crate::mobs::MobTypes, kind: &str, id: u32) -> Mob {
        let kind = std::sync::Arc::new(types.types.get(kind).unwrap().clone());
        let mut m = Mob::new(
            id,
            kind,
            horizon_core::geometry::Vec3::new(0.5, 64.0, 0.5),
            0.0,
        );
        let difficulty = LocalDifficulty::new(3, 0, 0, 1.0);
        finalize(&mut m, &BiomeFacts::default(), &difficulty);
        m
    }
    /// #2783: `/summon`, eggs, spawners and natural spawns run
    /// `WitherSkeleton.finalizeSpawn`: attack damage base 4.0, not the
    /// default 2.0.
    #[test]
    fn runtime_wither_skeletons_hit_for_four() {
        let Some(types) = types() else { return };
        let w = spawn(&types, "minecraft:wither_skeleton", 1);
        assert_eq!(value(&w, Attr::AttackDamage), 4.0);
        assert_eq!(w.attrs.attack_damage, 4.0);
    }
    /// #2783: runtime spawns run `Mob.finalizeSpawn`: the follow range
    /// bonus and 5 percent left-handed mobs.
    #[test]
    fn runtime_spawns_run_the_mob_finalize_spawn() {
        let Some(types) = types() else { return };
        let mut left = 0;
        for id in 1..=400 {
            let m = spawn(&types, "minecraft:skeleton", id);
            assert!(has_modifier(
                &m,
                Attr::FollowRange,
                "minecraft:random_spawn_bonus"
            ));
            left += usize::from(m.extra.left_handed);
        }
        // 5 percent of 400 is 20.
        assert!((5..=40).contains(&left), "{left} of 400 left-handed");
        // A bred baby never ran it.
        let mut cow = spawn(&types, "minecraft:cow", 1);
        cow.extra.left_handed = true;
        bred_offspring(&mut cow);
        assert!(!has_modifier(
            &cow,
            Attr::FollowRange,
            "minecraft:random_spawn_bonus"
        ));
        assert!(!cow.extra.left_handed);
        assert_eq!(cow.attrs.follow_range, value(&cow, Attr::FollowRange));
        // CaveSpider.finalizeSpawn does not call super.
        let c = spawn(&types, "minecraft:cave_spider", 1);
        assert!(!has_modifier(
            &c,
            Attr::FollowRange,
            "minecraft:random_spawn_bonus"
        ));
    }
    /// `Zombie` / `AbstractSkeleton` halloween garb: 25% of empty heads, never
    /// on other mobs, and not when it is not Halloween.
    #[test]
    fn halloween_pumpkins_only_undead_on_halloween() {
        let Some(types) = types() else { return };
        let mut pumpkins = 0;
        let mut lanterns = 0;
        for id in 1..=400 {
            let mut m = spawn(&types, "minecraft:skeleton", id);
            m.extra.head = None;
            let mut random = m.random.clone();
            crate::mobs::finalize::halloween_head(&mut m, &mut random, true);
            match m.extra.head.as_deref() {
                Some("minecraft:jack_o_lantern") => {
                    pumpkins += 1;
                    lanterns += 1;
                    assert_eq!(crate::mobs::finalize::stored_drop_chance(&m, 5), 0.0);
                }
                Some("minecraft:carved_pumpkin") => {
                    pumpkins += 1;
                    assert_eq!(crate::mobs::finalize::stored_drop_chance(&m, 5), 0.0);
                }
                Some(other) => panic!("unexpected head {other}"),
                None => {}
            }
        }
        assert!(
            (70..=130).contains(&pumpkins),
            "{pumpkins} of 400 skeletons"
        );
        assert!(lanterns < pumpkins / 2, "{lanterns} lanterns of {pumpkins}");
        let mut m = spawn(&types, "minecraft:skeleton", 1);
        m.extra.head = None;
        let mut random = m.random.clone();
        crate::mobs::finalize::halloween_head(&mut m, &mut random, false);
        assert!(m.extra.head.is_none());
        let mut cow = spawn(&types, "minecraft:cow", 1);
        cow.extra.head = None;
        let mut random = cow.random.clone();
        crate::mobs::finalize::halloween_head(&mut cow, &mut random, true);
        assert!(cow.extra.head.is_none());
    }
    /// 1.21.5 zombie and skeleton gear: no copper tier and no spears; a
    /// zombified piglin always carries a golden sword and draws nothing for
    /// it.
    #[test]
    fn spawn_gear_is_1215_not_263() {
        let Some(types) = types() else { return };
        for id in 1..=200 {
            let z = spawn(&types, "minecraft:zombie", id);
            for slot in 0..=7 {
                if let Some(item) = crate::mobs::finalize::item(&z, slot) {
                    assert!(
                        !item.contains("copper") && !item.contains("spear"),
                        "{item}"
                    );
                }
            }
            let s = spawn(&types, "minecraft:skeleton", id);
            for slot in 0..=7 {
                if let Some(item) = crate::mobs::finalize::item(&s, slot) {
                    assert!(
                        !item.contains("copper") && !item.contains("spear"),
                        "{item}"
                    );
                }
            }
            let zp = spawn(&types, "minecraft:zombified_piglin", id);
            assert_eq!(
                crate::mobs::finalize::item(&zp, fin::MAINHAND).as_deref(),
                Some("minecraft:golden_sword")
            );
            let p = spawn(&types, "minecraft:piglin", id);
            if !p.is_baby() {
                let held = crate::mobs::finalize::item(&p, fin::MAINHAND);
                assert!(matches!(
                    held.as_deref(),
                    Some("minecraft:crossbow" | "minecraft:golden_sword")
                ));
            }
        }
    }
    /// 1.21.5 sound variants belong to wolves only; pigs, cows, chickens and
    /// cats leave `sound_variant` unset.
    #[test]
    fn only_wolves_pick_a_sound_variant() {
        let Some(types) = types() else { return };
        for id in 1..=40 {
            for kind in [
                "minecraft:pig",
                "minecraft:cow",
                "minecraft:chicken",
                "minecraft:cat",
            ] {
                let m = spawn(&types, kind, id);
                assert_eq!(m.extra.sound_variant, None, "{kind}");
            }
            let w = spawn(&types, "minecraft:wolf", id);
            assert!(w.extra.sound_variant.is_some_and(|v| v < 7));
        }
    }
    /// 1.21.5 villager type is pulled from the biome only for commands, spawn
    /// eggs, spawners, trial spawners and dispensers; natural spawns keep the
    /// default plains type.
    #[test]
    fn villager_biome_type_only_for_command_like_spawns() {
        let Some(types) = types() else { return };
        let kind = std::sync::Arc::new(types.types.get("minecraft:villager").unwrap().clone());
        let biome = BiomeFacts {
            desert: true,
            climate: Climate::Warm,
            ..BiomeFacts::default()
        };
        let difficulty = LocalDifficulty::new(2, 0, 0, 1.0);
        for (reason, expected) in [
            (crate::mobs::finalize::Reason::Natural, 0),
            (crate::mobs::finalize::Reason::ChunkGeneration, 0),
            (crate::mobs::finalize::Reason::Breeding, 0),
            (crate::mobs::finalize::Reason::Command, 1),
            (crate::mobs::finalize::Reason::SpawnItemUse, 1),
            (crate::mobs::finalize::Reason::Spawner, 1),
            (crate::mobs::finalize::Reason::TrialSpawner, 1),
            (crate::mobs::finalize::Reason::Dispenser, 1),
        ] {
            let mut m = Mob::new(
                1,
                kind.clone(),
                horizon_core::geometry::Vec3::new(0.5, 64.0, 0.5),
                0.0,
            );
            let _ = finalize_with_reason(&mut m, &biome, &difficulty, reason, None);
            assert_eq!(m.extra.variant, expected, "{reason:?}");
        }
    }
    /// 1.21.5 `AgeableMob.finalizeSpawn` makes a pack's later sniffer a baby
    /// at age -24000; slimes are not ageable and ignore group data.
    #[test]
    fn ageable_group_babies_are_1215() {
        let Some(types) = types() else { return };
        let difficulty = LocalDifficulty::new(2, 0, 0, 1.0);
        let biome = BiomeFacts::default();
        let group = crate::mobs::finalize::Group::Ageable(crate::mobs::finalize::Ageable {
            size: 1,
            should_spawn_baby: true,
            baby_chance: 1.0,
        });
        let sniffer_kind =
            std::sync::Arc::new(types.types.get("minecraft:sniffer").unwrap().clone());
        let mut sniffer = Mob::new(
            1,
            sniffer_kind,
            horizon_core::geometry::Vec3::new(0.5, 64.0, 0.5),
            0.0,
        );
        let _ = finalize_with_reason(
            &mut sniffer,
            &biome,
            &difficulty,
            crate::mobs::finalize::Reason::Natural,
            Some(group.clone()),
        );
        assert_eq!(sniffer.extra.age, -24000);
        assert!(sniffer.is_baby());
        let slime_kind = std::sync::Arc::new(types.types.get("minecraft:slime").unwrap().clone());
        let mut slime = Mob::new(
            1,
            slime_kind,
            horizon_core::geometry::Vec3::new(0.5, 64.0, 0.5),
            0.0,
        );
        let _ = finalize_with_reason(
            &mut slime,
            &biome,
            &difficulty,
            crate::mobs::finalize::Reason::Natural,
            Some(group),
        );
        assert_eq!(slime.extra.age, 0);
        assert!(!slime.is_baby());
    }
}
