package net.minecraft.tags;

import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.level.block.Block;

/** FACADE BlockTags: the vanilla tag key constants, created lazily from the registry key and tag id. */
public final class BlockTags {
    private BlockTags() {}

    private static TagKey<Block> tag(String path) {
        return TagKey.create(Registries.BLOCK, ResourceLocation.withDefaultNamespace(path));
    }

    public static final TagKey<Block> WOOL = tag("wool");
    public static final TagKey<Block> PLANKS = tag("planks");
    public static final TagKey<Block> BUTTONS = tag("buttons");
    public static final TagKey<Block> WOOL_CARPETS = tag("wool_carpets");
    public static final TagKey<Block> PRESSURE_PLATES = tag("pressure_plates");
    public static final TagKey<Block> DOORS = tag("doors");
    public static final TagKey<Block> SAPLINGS = tag("saplings");
    public static final TagKey<Block> LOGS = tag("logs");
    public static final TagKey<Block> SAND = tag("sand");
    public static final TagKey<Block> STAIRS = tag("stairs");
    public static final TagKey<Block> SLABS = tag("slabs");
    public static final TagKey<Block> WALLS = tag("walls");
    public static final TagKey<Block> ANVIL = tag("anvil");
    public static final TagKey<Block> LEAVES = tag("leaves");
    public static final TagKey<Block> TRAPDOORS = tag("trapdoors");
    public static final TagKey<Block> BEDS = tag("beds");
    public static final TagKey<Block> FENCES = tag("fences");
    public static final TagKey<Block> FLOWERS = tag("flowers");
    public static final TagKey<Block> GOLD_ORES = tag("gold_ores");
    public static final TagKey<Block> IRON_ORES = tag("iron_ores");
    public static final TagKey<Block> DIAMOND_ORES = tag("diamond_ores");
    public static final TagKey<Block> REDSTONE_ORES = tag("redstone_ores");
    public static final TagKey<Block> LAPIS_ORES = tag("lapis_ores");
    public static final TagKey<Block> COAL_ORES = tag("coal_ores");
    public static final TagKey<Block> EMERALD_ORES = tag("emerald_ores");
    public static final TagKey<Block> COPPER_ORES = tag("copper_ores");
    public static final TagKey<Block> CANDLES = tag("candles");
    public static final TagKey<Block> TERRACOTTA = tag("terracotta");
    public static final TagKey<Block> CONCRETE_POWDER = tag("concrete_powder");
    public static final TagKey<Block> SHULKER_BOXES = tag("shulker_boxes");
    public static final TagKey<Block> FLOWER_POTS = tag("flower_pots");
    public static final TagKey<Block> IMPERMEABLE = tag("impermeable");
    public static final TagKey<Block> WALL_CORALS = tag("wall_corals");
    public static final TagKey<Block> CORAL_PLANTS = tag("coral_plants");
    public static final TagKey<Block> CORALS = tag("corals");
    public static final TagKey<Block> STANDING_SIGNS = tag("standing_signs");
    public static final TagKey<Block> WALL_SIGNS = tag("wall_signs");
    public static final TagKey<Block> CEILING_HANGING_SIGNS = tag("ceiling_hanging_signs");
    public static final TagKey<Block> WALL_HANGING_SIGNS = tag("wall_hanging_signs");
    public static final TagKey<Block> ALL_SIGNS = tag("all_signs");
    public static final TagKey<Block> WALL_POST_OVERRIDE = tag("wall_post_override");
    public static final TagKey<Block> FALL_DAMAGE_RESETTING = tag("fall_damage_resetting");
    public static final TagKey<Block> FENCE_GATES = tag("fence_gates");
    public static final TagKey<Block> CANDLE_CAKES = tag("candle_cakes");
    public static final TagKey<Block> AIR = tag("air");
}
