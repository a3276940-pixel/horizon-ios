package net.minecraft.core.registries;

import dev.horizon.facade.FacadeRegistry;
import dev.horizon.facade.HorizonBiomes;
import net.minecraft.core.DefaultedRegistry;
import net.minecraft.core.Registry;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.item.CreativeModeTab;
import net.minecraft.world.item.CreativeModeTabs;

/**
 * FACADE BuiltInRegistries: non-null registries for the built-in types mods look up during init and config load
 * (item parsing, block/fluid checks). Horizon registers its item list into ITEM from Bridge.setItems.
 */
public class BuiltInRegistries {
    private static final FacadeRegistry ITEM_IMPL = new FacadeRegistry("item", "minecraft:air");
    private static final FacadeRegistry BLOCK_IMPL = new FacadeRegistry("block", "minecraft:air");
    private static final FacadeRegistry FLUID_IMPL = new FacadeRegistry("fluid", "minecraft:empty");
    private static final FacadeRegistry MOB_EFFECT_IMPL = new FacadeRegistry("mob_effect", "minecraft:speed");
    private static final FacadeRegistry ENTITY_TYPE_IMPL = new FacadeRegistry("entity_type", "minecraft:pig");
    private static final FacadeRegistry BLOCK_ENTITY_TYPE_IMPL = new FacadeRegistry("block_entity_type", "minecraft:furnace");
    private static final FacadeRegistry MEMORY_MODULE_TYPE_IMPL = new FacadeRegistry("memory_module_type", "minecraft:dummy");
    private static final FacadeRegistry BIOME_IMPL = new FacadeRegistry("worldgen/biome", "minecraft:plains",
        id -> HorizonBiomes.holder(id.toString()).value());
    private static final FacadeRegistry CREATIVE_MODE_TAB_IMPL = new FacadeRegistry("creative_mode_tab", "minecraft:building_blocks");

    @SuppressWarnings("rawtypes")
    public static final DefaultedRegistry ITEM = (DefaultedRegistry) ITEM_IMPL.proxy();
    @SuppressWarnings("rawtypes")
    public static final DefaultedRegistry BLOCK = (DefaultedRegistry) BLOCK_IMPL.proxy();
    @SuppressWarnings("rawtypes")
    public static final DefaultedRegistry FLUID = (DefaultedRegistry) FLUID_IMPL.proxy();
    @SuppressWarnings("rawtypes")
    public static final Registry MOB_EFFECT = (Registry) MOB_EFFECT_IMPL.proxy();
    @SuppressWarnings("rawtypes")
    public static final DefaultedRegistry ENTITY_TYPE = (DefaultedRegistry) ENTITY_TYPE_IMPL.proxy();
    @SuppressWarnings("rawtypes")
    public static final Registry BLOCK_ENTITY_TYPE = (Registry) BLOCK_ENTITY_TYPE_IMPL.proxy();
    @SuppressWarnings("rawtypes")
    public static final DefaultedRegistry MEMORY_MODULE_TYPE = (DefaultedRegistry) MEMORY_MODULE_TYPE_IMPL.proxy();
    /** Horizon extra: the snapshot biome palette registry (1.21.5 has it as a dynamic registry). */
    @SuppressWarnings("rawtypes")
    public static final Registry BIOME = (Registry) BIOME_IMPL.proxy();
    /** The creative-mode tab registry (vanilla ids minecraft:building_blocks ... minecraft:inventory). */
    @SuppressWarnings("unchecked")
    public static final Registry<CreativeModeTab> CREATIVE_MODE_TAB = (Registry<CreativeModeTab>) CREATIVE_MODE_TAB_IMPL.proxy();

    static {
        try {
            CreativeModeTabs.horizon$bootstrap();
        } catch (Throwable ignored) {
            // tabs still bootstrap lazily when CreativeModeTabs is first touched
        }
    }

    public static void horizon$setItem(String id, Object item) {
        ITEM_IMPL.put(ResourceLocation.tryParse(id), item);
    }
    public static void horizon$clearItems() { ITEM_IMPL.clear(); }
    public static void horizon$setBlock(String id, Object block) {
        BLOCK_IMPL.put(ResourceLocation.tryParse(id), block);
    }
    public static void horizon$setFluid(String id, Object fluid) {
        FLUID_IMPL.put(ResourceLocation.tryParse(id), fluid);
    }
    public static void horizon$setEntityType(String id, Object type) {
        ENTITY_TYPE_IMPL.put(ResourceLocation.tryParse(id), type);
    }
    public static void horizon$setBlockEntityType(String id, Object type) {
        BLOCK_ENTITY_TYPE_IMPL.put(ResourceLocation.tryParse(id), type);
    }
    public static void horizon$setBiome(String id, Object biome) {
        BIOME_IMPL.put(ResourceLocation.tryParse(id), biome);
    }
    public static void horizon$setCreativeModeTab(String id, Object tab) {
        CREATIVE_MODE_TAB_IMPL.put(ResourceLocation.tryParse(id), tab);
    }
    public static void horizon$clearCreativeModeTabs() { CREATIVE_MODE_TAB_IMPL.clear(); }
}
