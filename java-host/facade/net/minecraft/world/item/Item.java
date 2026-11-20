package net.minecraft.world.item;

import net.minecraft.world.level.ItemLike;

/** FACADE Item: identity + the few properties the mods read. Horizon sends one per registry entry at start. */
public class Item implements ItemLike {
    public final String horizonId;
    public final int horizonMaxStack;
    /** Horizon's index of this item (its registry order), -1 for one Horizon did not send. */
    public final int horizonIndex;
    public Item(Item.Properties p) { this("minecraft:unknown", 64, -1); }
    public Item(String id, int maxStack, int index) { this.horizonId = id; this.horizonMaxStack = maxStack; this.horizonIndex = index; }
    @Override public Item asItem() { return this; }
    public int getDefaultMaxStackSize() { return this.horizonMaxStack; }
    @Override public String toString() { return this.horizonId; }

    public static class Properties { public Properties() {} }
}
