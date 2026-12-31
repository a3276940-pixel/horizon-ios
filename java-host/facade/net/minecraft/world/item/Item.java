package net.minecraft.world.item;

import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.component.DataComponents;
import net.minecraft.network.chat.Component;
import net.minecraft.world.item.component.TooltipDisplay;
import net.minecraft.world.level.ItemLike;
import java.util.function.Consumer;

/** FACADE Item: identity + the few properties the mods read. Horizon sends one per registry entry at start. */
public class Item implements ItemLike {
    public final String horizonId;
    public final int horizonMaxStack;
    /** Horizon's index of this item (its registry order), -1 for one Horizon did not send. */
    public final int horizonIndex;
    /** Max damage reported by Horizon for this item (0 when unknown/not damageable). */
    public int horizonMaxDamage;
    public Item() { this("minecraft:unknown", 64, -1); }
    public Item(Item.Properties p) { this("minecraft:unknown", 64, -1); }
    public Item(String id, int maxStack, int index) { this.horizonId = id; this.horizonMaxStack = maxStack; this.horizonIndex = index; }
    @Override public Item asItem() { return this; }
    public int getDefaultMaxStackSize() { return this.horizonMaxStack; }

    /** Default item components (vanilla prototype map shape): max stack size and max damage when known. */
    public DataComponentMap components() {
        if (this.horizonMaxStack <= 0 && this.horizonMaxDamage <= 0) return DataComponentMap.EMPTY;
        DataComponentMap.Builder builder = DataComponentMap.builder();
        if (this.horizonMaxStack > 0) builder.set(DataComponents.MAX_STACK_SIZE, Integer.valueOf(this.horizonMaxStack));
        if (this.horizonMaxDamage > 0) builder.set(DataComponents.MAX_DAMAGE, Integer.valueOf(this.horizonMaxDamage));
        return builder.build();
    }

    public void appendHoverText(ItemStack stack, Item.TooltipContext context, TooltipDisplay display, Consumer<Component> consumer, TooltipFlag flag) {
    }

    @Override public String toString() { return this.horizonId; }

    public static class Properties { public Properties() {} }

    /** Vanilla's tooltip context marker type; the facade's tooltip methods do not use it. */
    public interface TooltipContext {
    }
}
