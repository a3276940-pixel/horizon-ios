package dev.horizon.facade;

import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;

/** FACADE ItemStack construction from the item registry ids carried in block entity payloads. */
public final class HorizonItems {
    private static volatile Item[] HORIZON_ALL = new Item[0];

    private HorizonItems() {}

    /** Horizon's item registry (called by the host when the item list is fed); copied to keep it stable. */
    public static void horizon$setRegistry(Item[] items) {
        HORIZON_ALL = items != null ? items.clone() : new Item[0];
    }

    /** Horizon's item registry in Horizon's index order. */
    public static Item[] horizon$all() {
        return HORIZON_ALL;
    }

    public static ItemStack stack(String id, int count, int components) {
        return stack(id, count, components, 0, 0);
    }

    public static ItemStack stack(String id, int count, int components, int damage, int maxDamage) {
        if (id == null || id.isEmpty() || count <= 0) return ItemStack.EMPTY;
        Item item = item(id);
        if (item == null) return ItemStack.EMPTY;
        ItemStack stack = new ItemStack(item, count);
        stack.horizonComponents = components;
        stack.horizonDamage = Math.max(0, damage);
        stack.horizonMaxDamage = Math.max(0, maxDamage);
        return stack;
    }

    public static Item horizon$find(String id) {
        if (id == null || id.isEmpty()) return null;
        ResourceLocation rl = ResourceLocation.tryParse(id);
        if (rl == null) return null;
        Object found = BuiltInRegistries.ITEM.getOptional(rl).orElse(null);
        return found instanceof Item item ? item : null;
    }

    public static Item item(String id) {
        ResourceLocation rl = ResourceLocation.tryParse(id);
        if (rl != null) {
            Object found = BuiltInRegistries.ITEM.getOptional(rl).orElse(null);
            if (found instanceof Item item) return item;
        }
        // The snapshot can name an item the host's initial item list did not include (the smoke
        // test's tiny list, or a mod item); make and register a placeholder so the stack resolves.
        String safe = id.indexOf(':') < 0 ? "minecraft:" + id : id;
        Item item = new Item(safe, 64, -1);
        BuiltInRegistries.horizon$setItem(safe, item);
        return item;
    }
}
