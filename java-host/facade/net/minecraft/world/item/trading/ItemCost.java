package net.minecraft.world.item.trading;

import java.util.function.UnaryOperator;
import net.minecraft.core.Holder;
import net.minecraft.core.component.DataComponentExactPredicate;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.ItemLike;

/** FACADE ItemCost: vanilla's 1.21.5 item cost record (item holder + count + components + cached stack). */
public record ItemCost(Holder<Item> item, int count, DataComponentExactPredicate components, ItemStack itemStack) {
    public ItemCost {
        if (count <= 0) count = 1;
        if (itemStack == null) itemStack = item == null || item.value() == null ? ItemStack.EMPTY : new ItemStack(item, count);
    }

    public ItemCost(ItemLike item) {
        this(item, 1);
    }

    public ItemCost(ItemLike item, int count) {
        this(item == null ? null : new Holder.Reference<>(item.asItem()), count, null, null);
    }

    public ItemCost(Holder<Item> item, int count, DataComponentExactPredicate components) {
        this(item, count, components, null);
    }

    public ItemCost withComponents(UnaryOperator<DataComponentExactPredicate> updater) {
        DataComponentExactPredicate next = this.components;
        if (updater != null) {
            try {
                next = updater.apply(this.components);
            } catch (Throwable ignored) {
                next = this.components;
            }
        }
        return new ItemCost(this.item, this.count, next, this.itemStack);
    }

    public static ItemStack createStack(Holder<Item> item, int count, DataComponentExactPredicate components) {
        if (item == null || item.value() == null || count <= 0) return ItemStack.EMPTY;
        return new ItemStack(item, count);
    }

    public boolean test(ItemStack stack) {
        if (stack == null || stack.isEmpty() || this.item == null || this.item.value() == null) return false;
        if (!stack.is(this.item.value())) return false;
        return stack.getCount() >= this.count;
    }
}
