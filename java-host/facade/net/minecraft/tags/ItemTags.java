package net.minecraft.tags;

import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.item.Item;

/** FACADE ItemTags: the vanilla tag key constants, created lazily from the registry key and tag id. */
public final class ItemTags {
    private ItemTags() {}

    private static TagKey<Item> tag(String path) {
        return TagKey.create(Registries.ITEM, ResourceLocation.withDefaultNamespace(path));
    }

    public static final TagKey<Item> WEAPON_ENCHANTABLE = tag("weapon_enchantable");
    public static final TagKey<Item> MINING_ENCHANTABLE = tag("mining_enchantable");
    public static final TagKey<Item> EQUIPPABLE_ENCHANTABLE = tag("equippable_enchantable");
}
