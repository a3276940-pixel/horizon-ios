package net.minecraft.core.component;

import com.mojang.datafixers.util.Pair;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import java.util.function.Supplier;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.Unit;
import net.minecraft.world.item.component.CustomData;
import net.minecraft.world.item.component.ItemLore;

/**
 * FACADE DataComponents: Horizon's fixed table of vanilla 1.21.5 component types. Each constant is
 * registered by its vanilla component id so NBT component maps can be encoded and decoded without
 * touching the facade's registry stubs. Codecs are lazy wrappers: no vanilla codec or component class
 * is initialised until a mod actually encodes or decodes through one of them.
 */
public final class DataComponents {
    private DataComponents() {}

    private static <T> Codec<T> lazyCodec(Supplier<Codec<T>> supplier) {
        return new LazyCodec<>(supplier);
    }

    /** Named public helper: inner classes of remapped facade classes must be accessible across packages. */
    public static final class LazyCodec<T> implements Codec<T> {
        private final Supplier<Codec<T>> supplier;

        public LazyCodec(Supplier<Codec<T>> supplier) {
            this.supplier = supplier;
        }

        @Override
        public <U> DataResult<Pair<T, U>> decode(DynamicOps<U> ops, U input) {
            try {
                Codec<T> codec = supplier != null ? supplier.get() : null;
                if (codec == null) return DataResult.error(() -> "component codec unavailable");
                return codec.decode(ops, input);
            } catch (Throwable t) {
                return DataResult.error(() -> "component codec unavailable: " + t);
            }
        }

        @Override
        public <U> DataResult<U> encode(T input, DynamicOps<U> ops, U prefix) {
            try {
                Codec<T> codec = supplier != null ? supplier.get() : null;
                if (codec == null) return DataResult.error(() -> "component codec unavailable");
                return codec.encode(input, ops, prefix);
            } catch (Throwable t) {
                return DataResult.error(() -> "component codec unavailable: " + t);
            }
        }
    }

    public static final DataComponentType<CustomData> CUSTOM_DATA =
        DataComponentType.<CustomData>horizon$create("minecraft:custom_data", lazyCodec(() -> CustomData.CODEC));
    public static final DataComponentType<Integer> MAX_STACK_SIZE =
        DataComponentType.<Integer>horizon$create("minecraft:max_stack_size", Codec.INT);
    public static final DataComponentType<Integer> MAX_DAMAGE =
        DataComponentType.<Integer>horizon$create("minecraft:max_damage", Codec.INT);
    public static final DataComponentType<Integer> DAMAGE =
        DataComponentType.<Integer>horizon$create("minecraft:damage", Codec.INT);
    public static final DataComponentType<Unit> UNBREAKABLE =
        DataComponentType.<Unit>horizon$create("minecraft:unbreakable", lazyCodec(() -> Unit.CODEC));
    public static final DataComponentType<Component> CUSTOM_NAME =
        DataComponentType.<Component>horizon$create("minecraft:custom_name", lazyCodec(() -> ComponentSerialization.CODEC));
    public static final DataComponentType<Component> ITEM_NAME =
        DataComponentType.<Component>horizon$create("minecraft:item_name", lazyCodec(() -> ComponentSerialization.CODEC));
    public static final DataComponentType<ResourceLocation> ITEM_MODEL =
        DataComponentType.<ResourceLocation>horizon$create("minecraft:item_model", lazyCodec(() -> ResourceLocation.CODEC));
    public static final DataComponentType<ItemLore> LORE =
        DataComponentType.<ItemLore>horizon$create("minecraft:lore", lazyCodec(() -> ItemLore.CODEC));
    public static final DataComponentType<Integer> REPAIR_COST =
        DataComponentType.<Integer>horizon$create("minecraft:repair_cost", Codec.INT);
    public static final DataComponentType<Boolean> ENCHANTMENT_GLINT_OVERRIDE =
        DataComponentType.<Boolean>horizon$create("minecraft:enchantment_glint_override", Codec.BOOL);
    public static final DataComponentType<ResourceLocation> TOOLTIP_STYLE =
        DataComponentType.<ResourceLocation>horizon$create("minecraft:tooltip_style", lazyCodec(() -> ResourceLocation.CODEC));

    // Typed vanilla components without a facade codec/type class: raw DataComponentType fields so
    // lookups and identity comparisons work the same as vanilla.
    public static final DataComponentType<CustomData> ENTITY_DATA =
        DataComponentType.<CustomData>horizon$create("minecraft:entity_data", lazyCodec(() -> CustomData.CODEC));
    public static final DataComponentType<CustomData> BUCKET_ENTITY_DATA =
        DataComponentType.<CustomData>horizon$create("minecraft:bucket_entity_data", lazyCodec(() -> CustomData.CODEC));
    public static final DataComponentType<CustomData> BLOCK_ENTITY_DATA =
        DataComponentType.<CustomData>horizon$create("minecraft:block_entity_data", lazyCodec(() -> CustomData.CODEC));
    public static final DataComponentType<ResourceLocation> NOTE_BLOCK_SOUND =
        DataComponentType.<ResourceLocation>horizon$create("minecraft:note_block_sound", lazyCodec(() -> ResourceLocation.CODEC));

    public static final DataComponentType RARITY = DataComponentType.horizon$create("minecraft:rarity", null);
    public static final DataComponentType ENCHANTMENTS = DataComponentType.horizon$create("minecraft:enchantments", null);
    public static final DataComponentType CAN_PLACE_ON = DataComponentType.horizon$create("minecraft:can_place_on", null);
    public static final DataComponentType CAN_BREAK = DataComponentType.horizon$create("minecraft:can_break", null);
    public static final DataComponentType ATTRIBUTE_MODIFIERS = DataComponentType.horizon$create("minecraft:attribute_modifiers", null);
    public static final DataComponentType CUSTOM_MODEL_DATA = DataComponentType.horizon$create("minecraft:custom_model_data", null);
    public static final DataComponentType TOOLTIP_DISPLAY = DataComponentType.horizon$create("minecraft:tooltip_display", null);
    public static final DataComponentType CREATIVE_SLOT_LOCK = DataComponentType.horizon$create("minecraft:creative_slot_lock", null);
    public static final DataComponentType INTANGIBLE_PROJECTILE = DataComponentType.horizon$create("minecraft:intangible_projectile", null);
    public static final DataComponentType FOOD = DataComponentType.horizon$create("minecraft:food", null);
    public static final DataComponentType CONSUMABLE = DataComponentType.horizon$create("minecraft:consumable", null);
    public static final DataComponentType USE_REMAINDER = DataComponentType.horizon$create("minecraft:use_remainder", null);
    public static final DataComponentType USE_COOLDOWN = DataComponentType.horizon$create("minecraft:use_cooldown", null);
    public static final DataComponentType DAMAGE_RESISTANT = DataComponentType.horizon$create("minecraft:damage_resistant", null);
    public static final DataComponentType TOOL = DataComponentType.horizon$create("minecraft:tool", null);
    public static final DataComponentType WEAPON = DataComponentType.horizon$create("minecraft:weapon", null);
    public static final DataComponentType ENCHANTABLE = DataComponentType.horizon$create("minecraft:enchantable", null);
    public static final DataComponentType EQUIPPABLE = DataComponentType.horizon$create("minecraft:equippable", null);
    public static final DataComponentType REPAIRABLE = DataComponentType.horizon$create("minecraft:repairable", null);
    public static final DataComponentType GLIDER = DataComponentType.horizon$create("minecraft:glider", null);
    public static final DataComponentType DEATH_PROTECTION = DataComponentType.horizon$create("minecraft:death_protection", null);
    public static final DataComponentType BLOCKS_ATTACKS = DataComponentType.horizon$create("minecraft:blocks_attacks", null);
    public static final DataComponentType STORED_ENCHANTMENTS = DataComponentType.horizon$create("minecraft:stored_enchantments", null);
    public static final DataComponentType DYED_COLOR = DataComponentType.horizon$create("minecraft:dyed_color", null);
    public static final DataComponentType MAP_COLOR = DataComponentType.horizon$create("minecraft:map_color", null);
    public static final DataComponentType MAP_ID = DataComponentType.horizon$create("minecraft:map_id", null);
    public static final DataComponentType MAP_DECORATIONS = DataComponentType.horizon$create("minecraft:map_decorations", null);
    public static final DataComponentType MAP_POST_PROCESSING = DataComponentType.horizon$create("minecraft:map_post_processing", null);
    public static final DataComponentType CHARGED_PROJECTILES = DataComponentType.horizon$create("minecraft:charged_projectiles", null);
    public static final DataComponentType BUNDLE_CONTENTS = DataComponentType.horizon$create("minecraft:bundle_contents", null);
    public static final DataComponentType POTION_CONTENTS = DataComponentType.horizon$create("minecraft:potion_contents", null);
    public static final DataComponentType POTION_DURATION_SCALE = DataComponentType.horizon$create("minecraft:potion_duration_scale", null);
    public static final DataComponentType SUSPICIOUS_STEW_EFFECTS = DataComponentType.horizon$create("minecraft:suspicious_stew_effects", null);
    public static final DataComponentType WRITABLE_BOOK_CONTENT = DataComponentType.horizon$create("minecraft:writable_book_content", null);
    public static final DataComponentType WRITTEN_BOOK_CONTENT = DataComponentType.horizon$create("minecraft:written_book_content", null);
    public static final DataComponentType TRIM = DataComponentType.horizon$create("minecraft:trim", null);
    public static final DataComponentType DEBUG_STICK_STATE = DataComponentType.horizon$create("minecraft:debug_stick_state", null);
    public static final DataComponentType INSTRUMENT = DataComponentType.horizon$create("minecraft:instrument", null);
    public static final DataComponentType PROVIDES_TRIM_MATERIAL = DataComponentType.horizon$create("minecraft:provides_trim_material", null);
    public static final DataComponentType OMINOUS_BOTTLE_AMPLIFIER = DataComponentType.horizon$create("minecraft:ominous_bottle_amplifier", null);
    public static final DataComponentType JUKEBOX_PLAYABLE = DataComponentType.horizon$create("minecraft:jukebox_playable", null);
    public static final DataComponentType PROVIDES_BANNER_PATTERNS = DataComponentType.horizon$create("minecraft:provides_banner_patterns", null);
    public static final DataComponentType RECIPES = DataComponentType.horizon$create("minecraft:recipes", null);
    public static final DataComponentType LODESTONE_TRACKER = DataComponentType.horizon$create("minecraft:lodestone_tracker", null);
    public static final DataComponentType FIREWORK_EXPLOSION = DataComponentType.horizon$create("minecraft:firework_explosion", null);
    public static final DataComponentType FIREWORKS = DataComponentType.horizon$create("minecraft:fireworks", null);
    public static final DataComponentType PROFILE = DataComponentType.horizon$create("minecraft:profile", null);
    public static final DataComponentType BANNER_PATTERNS = DataComponentType.horizon$create("minecraft:banner_patterns", null);
    public static final DataComponentType BASE_COLOR = DataComponentType.horizon$create("minecraft:base_color", null);
    public static final DataComponentType POT_DECORATIONS = DataComponentType.horizon$create("minecraft:pot_decorations", null);
    public static final DataComponentType CONTAINER = DataComponentType.horizon$create("minecraft:container", null);
    public static final DataComponentType BLOCK_STATE = DataComponentType.horizon$create("minecraft:block_state", null);
    public static final DataComponentType BEES = DataComponentType.horizon$create("minecraft:bees", null);
    public static final DataComponentType LOCK = DataComponentType.horizon$create("minecraft:lock", null);
    public static final DataComponentType CONTAINER_LOOT = DataComponentType.horizon$create("minecraft:container_loot", null);
    public static final DataComponentType BREAK_SOUND = DataComponentType.horizon$create("minecraft:break_sound", null);
    public static final DataComponentType VILLAGER_VARIANT = DataComponentType.horizon$create("minecraft:villager/variant", null);
    public static final DataComponentType WOLF_VARIANT = DataComponentType.horizon$create("minecraft:wolf/variant", null);
    public static final DataComponentType WOLF_SOUND_VARIANT = DataComponentType.horizon$create("minecraft:wolf/sound_variant", null);
    public static final DataComponentType WOLF_COLLAR = DataComponentType.horizon$create("minecraft:wolf/collar", null);
    public static final DataComponentType FOX_VARIANT = DataComponentType.horizon$create("minecraft:fox/variant", null);
    public static final DataComponentType SALMON_SIZE = DataComponentType.horizon$create("minecraft:salmon/size", null);
    public static final DataComponentType PARROT_VARIANT = DataComponentType.horizon$create("minecraft:parrot/variant", null);
    public static final DataComponentType TROPICAL_FISH_PATTERN = DataComponentType.horizon$create("minecraft:tropical_fish/pattern", null);
    public static final DataComponentType TROPICAL_FISH_BASE_COLOR = DataComponentType.horizon$create("minecraft:tropical_fish/base_color", null);
    public static final DataComponentType TROPICAL_FISH_PATTERN_COLOR = DataComponentType.horizon$create("minecraft:tropical_fish/pattern_color", null);
    public static final DataComponentType MOOSHROOM_VARIANT = DataComponentType.horizon$create("minecraft:mooshroom/variant", null);
    public static final DataComponentType RABBIT_VARIANT = DataComponentType.horizon$create("minecraft:rabbit/variant", null);
    public static final DataComponentType PIG_VARIANT = DataComponentType.horizon$create("minecraft:pig/variant", null);
    public static final DataComponentType COW_VARIANT = DataComponentType.horizon$create("minecraft:cow/variant", null);
    public static final DataComponentType CHICKEN_VARIANT = DataComponentType.horizon$create("minecraft:chicken/variant", null);
    public static final DataComponentType FROG_VARIANT = DataComponentType.horizon$create("minecraft:frog/variant", null);
    public static final DataComponentType HORSE_VARIANT = DataComponentType.horizon$create("minecraft:horse/variant", null);
    public static final DataComponentType PAINTING_VARIANT = DataComponentType.horizon$create("minecraft:painting/variant", null);
    public static final DataComponentType LLAMA_VARIANT = DataComponentType.horizon$create("minecraft:llama/variant", null);
    public static final DataComponentType AXOLOTL_VARIANT = DataComponentType.horizon$create("minecraft:axolotl/variant", null);
    public static final DataComponentType CAT_VARIANT = DataComponentType.horizon$create("minecraft:cat/variant", null);
    public static final DataComponentType CAT_COLLAR = DataComponentType.horizon$create("minecraft:cat/collar", null);
    public static final DataComponentType SHEEP_COLOR = DataComponentType.horizon$create("minecraft:sheep/color", null);
    public static final DataComponentType SHULKER_COLOR = DataComponentType.horizon$create("minecraft:shulker/color", null);
    public static final DataComponentMap COMMON_ITEM_COMPONENTS = DataComponentMap.EMPTY;
}
