package dev.horizon.facade;

import net.minecraft.world.entity.Display;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.ExperienceOrb;
import net.minecraft.world.entity.animal.Cat;
import net.minecraft.world.entity.animal.Chicken;
import net.minecraft.world.entity.animal.Cow;
import net.minecraft.world.entity.animal.Dolphin;
import net.minecraft.world.entity.animal.Fox;
import net.minecraft.world.entity.animal.IronGolem;
import net.minecraft.world.entity.animal.MushroomCow;
import net.minecraft.world.entity.animal.Panda;
import net.minecraft.world.entity.animal.Parrot;
import net.minecraft.world.entity.animal.Pig;
import net.minecraft.world.entity.animal.Rabbit;
import net.minecraft.world.entity.animal.Salmon;
import net.minecraft.world.entity.animal.TropicalFish;
import net.minecraft.world.entity.animal.axolotl.Axolotl;
import net.minecraft.world.entity.animal.frog.Frog;
import net.minecraft.world.entity.animal.horse.Horse;
import net.minecraft.world.entity.animal.horse.Llama;
import net.minecraft.world.entity.animal.sheep.Sheep;
import net.minecraft.world.entity.animal.wolf.Wolf;
import net.minecraft.world.entity.decoration.ArmorStand;
import net.minecraft.world.entity.decoration.ItemFrame;
import net.minecraft.world.entity.decoration.LeashFenceKnotEntity;
import net.minecraft.world.entity.decoration.Painting;
import net.minecraft.world.entity.item.FallingBlockEntity;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.entity.monster.Creeper;
import net.minecraft.world.entity.monster.MagmaCube;
import net.minecraft.world.entity.monster.Skeleton;
import net.minecraft.world.entity.monster.Slime;
import net.minecraft.world.entity.monster.Zombie;
import net.minecraft.world.entity.monster.ZombieVillager;
import net.minecraft.world.entity.monster.piglin.Piglin;
import net.minecraft.world.entity.monster.warden.Warden;
import net.minecraft.world.entity.npc.Villager;
import net.minecraft.world.entity.vehicle.AbstractChestBoat;
import net.minecraft.world.entity.vehicle.Boat;
import net.minecraft.world.entity.vehicle.Minecart;
import net.minecraft.world.entity.vehicle.MinecartChest;
import net.minecraft.world.entity.vehicle.MinecartHopper;
import net.minecraft.world.level.Level;

/**
 * FACADE entity factory: maps Horizon's entity type ids to their per-mob facade subclasses.
 * Unmapped ids return null so HorizonWorld keeps its generic WorldLivingEntity/WorldEntity fallbacks.
 */
public final class HorizonEntityFactory {
    private static final Class<? extends Entity> CHEST_BOAT_CLASS = AbstractChestBoat.class;
    private static final Class<? extends Entity> BOAT_CLASS = Boat.class;
    private static final Class<? extends Entity> MINECART_CLASS = Minecart.class;

    private HorizonEntityFactory() {}

    /** The facade subclass for an entity type id, or null when the id has no per-mob facade class. */
    public static Class<? extends Entity> entityClass(String id) {
        if (id == null || id.isEmpty()) return null;
        return switch (id) {
            case "minecraft:zombie" -> Zombie.class;
            case "minecraft:zombie_villager" -> ZombieVillager.class;
            case "minecraft:skeleton" -> Skeleton.class;
            case "minecraft:piglin" -> Piglin.class;
            case "minecraft:warden" -> Warden.class;
            case "minecraft:creeper" -> Creeper.class;
            case "minecraft:slime" -> Slime.class;
            case "minecraft:magma_cube" -> MagmaCube.class;
            case "minecraft:iron_golem" -> IronGolem.class;
            case "minecraft:villager" -> Villager.class;
            case "minecraft:pig" -> Pig.class;
            case "minecraft:cow" -> Cow.class;
            case "minecraft:mooshroom" -> MushroomCow.class;
            case "minecraft:sheep" -> Sheep.class;
            case "minecraft:chicken" -> Chicken.class;
            case "minecraft:rabbit" -> Rabbit.class;
            case "minecraft:wolf" -> Wolf.class;
            case "minecraft:cat" -> Cat.class;
            case "minecraft:fox" -> Fox.class;
            case "minecraft:panda" -> Panda.class;
            case "minecraft:parrot" -> Parrot.class;
            case "minecraft:dolphin" -> Dolphin.class;
            case "minecraft:axolotl" -> Axolotl.class;
            case "minecraft:frog" -> Frog.class;
            case "minecraft:salmon" -> Salmon.class;
            case "minecraft:tropical_fish" -> TropicalFish.class;
            case "minecraft:horse", "minecraft:donkey", "minecraft:mule",
                 "minecraft:skeleton_horse", "minecraft:zombie_horse" -> Horse.class;
            case "minecraft:llama", "minecraft:trader_llama" -> Llama.class;
            case "minecraft:armor_stand" -> ArmorStand.class;
            case "minecraft:painting" -> Painting.class;
            case "minecraft:item_frame", "minecraft:glow_item_frame" -> ItemFrame.class;
            case "minecraft:falling_block" -> FallingBlockEntity.class;
            case "minecraft:item" -> ItemEntity.class;
            case "minecraft:experience_orb" -> ExperienceOrb.class;
            case "minecraft:leash_knot" -> LeashFenceKnotEntity.class;
            case "minecraft:item_display", "minecraft:block_display", "minecraft:text_display" -> Display.class;
            case "minecraft:chest_minecart" -> MinecartChest.class;
            case "minecraft:hopper_minecart" -> MinecartHopper.class;
            default -> {
                if (isChestBoat(id)) yield CHEST_BOAT_CLASS;
                if (isBoat(id)) yield BOAT_CLASS;
                if (isMinecart(id)) yield MINECART_CLASS;
                yield null;
            }
        };
    }

    /** Builds the per-mob facade entity for {@code type}, or null when the id falls back to a generic entity. */
    @SuppressWarnings({"unchecked", "rawtypes"})
    public static Entity create(EntityType<?> type, Level level) {
        if (type == null) return null;
        String id = type.horizon$id();
        if (id == null || id.isEmpty()) return null;
        return switch (id) {
            case "minecraft:zombie" -> new Zombie((EntityType) type, level);
            case "minecraft:zombie_villager" -> new ZombieVillager((EntityType) type, level);
            case "minecraft:skeleton" -> new Skeleton((EntityType) type, level);
            case "minecraft:piglin" -> new Piglin((EntityType) type, level);
            case "minecraft:warden" -> new Warden((EntityType) type, level);
            case "minecraft:creeper" -> new Creeper((EntityType) type, level);
            case "minecraft:slime" -> new Slime((EntityType) type, level);
            case "minecraft:magma_cube" -> new MagmaCube((EntityType) type, level);
            case "minecraft:iron_golem" -> new IronGolem((EntityType) type, level);
            case "minecraft:villager" -> new Villager((EntityType) type, level);
            case "minecraft:pig" -> new Pig((EntityType) type, level);
            case "minecraft:cow" -> new Cow((EntityType) type, level);
            case "minecraft:mooshroom" -> new MushroomCow((EntityType) type, level);
            case "minecraft:sheep" -> new Sheep((EntityType) type, level);
            case "minecraft:chicken" -> new Chicken((EntityType) type, level);
            case "minecraft:rabbit" -> new Rabbit((EntityType) type, level);
            case "minecraft:wolf" -> new Wolf((EntityType) type, level);
            case "minecraft:cat" -> new Cat((EntityType) type, level);
            case "minecraft:fox" -> new Fox((EntityType) type, level);
            case "minecraft:panda" -> new Panda((EntityType) type, level);
            case "minecraft:parrot" -> new Parrot((EntityType) type, level);
            case "minecraft:dolphin" -> new Dolphin((EntityType) type, level);
            case "minecraft:axolotl" -> new Axolotl((EntityType) type, level);
            case "minecraft:frog" -> new Frog((EntityType) type, level);
            case "minecraft:salmon" -> new Salmon((EntityType) type, level);
            case "minecraft:tropical_fish" -> new TropicalFish((EntityType) type, level);
            case "minecraft:horse", "minecraft:donkey", "minecraft:mule",
                 "minecraft:skeleton_horse", "minecraft:zombie_horse" -> new Horse((EntityType) type, level);
            case "minecraft:llama", "minecraft:trader_llama" -> new Llama((EntityType) type, level);
            case "minecraft:armor_stand" -> new ArmorStand((EntityType) type, level);
            case "minecraft:painting" -> new Painting((EntityType) type, level);
            case "minecraft:item_frame", "minecraft:glow_item_frame" -> new ItemFrame((EntityType) type, level);
            case "minecraft:falling_block" -> new FallingBlockEntity((EntityType) type, level);
            case "minecraft:item" -> new ItemEntity((EntityType) type, level);
            case "minecraft:experience_orb" -> new ExperienceOrb((EntityType) type, level);
            case "minecraft:leash_knot" -> new LeashFenceKnotEntity((EntityType) type, level);
            case "minecraft:item_display", "minecraft:block_display", "minecraft:text_display" ->
                new Display(type, level);
            case "minecraft:chest_minecart" -> new MinecartChest((EntityType) type, level);
            case "minecraft:hopper_minecart" -> new MinecartHopper((EntityType) type, level);
            default -> {
                if (isChestBoat(id)) {
                    yield new AbstractChestBoat((EntityType) type, level, () -> null);
                }
                if (isBoat(id)) {
                    yield new Boat((EntityType) type, level);
                }
                if (isMinecart(id)) {
                    yield new Minecart((EntityType) type, level);
                }
                yield null;
            }
        };
    }

    private static boolean isChestBoat(String id) {
        return id.equals("minecraft:chest_boat") || id.equals("minecraft:chest_raft")
            || id.endsWith("_chest_boat") || id.endsWith("_chest_raft");
    }

    private static boolean isBoat(String id) {
        return id.equals("minecraft:boat") || id.equals("minecraft:raft")
            || id.endsWith("_boat") || id.endsWith("_raft");
    }

    private static boolean isMinecart(String id) {
        return id.equals("minecraft:minecart") || id.endsWith("_minecart");
    }
}
