package net.minecraft.world.item.crafting;

import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.function.Predicate;
import java.util.stream.Stream;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderSet;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.display.SlotDisplay;
import net.minecraft.world.level.ItemLike;

/**
 * FACADE Ingredient: vanilla's predicate over ItemStacks backed by a HolderSet of items stored in the
 * {@code values} field (ItemScroller's ingredient mixin reads that field and streams it to match recipes).
 * Every alternative in {@code values} is matched by {@link #test(ItemStack)}; {@link #display()} returns a
 * {@link SlotDisplay.Composite} of one item display per alternative when there is more than one.
 */
public class Ingredient implements Predicate<ItemStack> {
    private final HolderSet<Item> values;

    public Ingredient(HolderSet<Item> values) {
        this.values = values == null ? HolderSet.<Item>empty() : values;
    }

    public static Ingredient of(ItemLike item) {
        if (item == null) return new Ingredient(HolderSet.<Item>empty());
        List<Holder<Item>> holders = new ArrayList<>();
        Item value = item.asItem();
        if (value != null) holders.add(Holder.direct(value));
        return new Ingredient(HolderSet.direct(holders));
    }

    @SafeVarargs
    public static Ingredient of(ItemLike... items) {
        List<Holder<Item>> holders = new ArrayList<>();
        if (items != null) {
            for (ItemLike item : items) {
                if (item == null) continue;
                Item value = item.asItem();
                if (value != null) holders.add(Holder.direct(value));
            }
        }
        return new Ingredient(HolderSet.<Item>direct(holders));
    }

    public static Ingredient of(Stream<? extends Holder<Item>> items) {
        List<Holder<Item>> holders = new ArrayList<>();
        if (items != null) {
            java.util.Iterator<? extends Holder<Item>> it = items.iterator();
            while (it.hasNext()) {
                Holder<Item> holder = it.next();
                if (holder != null) holders.add(holder);
            }
        }
        return new Ingredient(HolderSet.<Item>direct(holders));
    }

    public static Ingredient of(HolderSet<Item> values) {
        return new Ingredient(values);
    }

    public boolean testOptionalIngredient(java.util.Optional<Ingredient> ingredient, ItemStack stack) {
        return ingredient != null && ingredient.isPresent() && ingredient.get().test(stack);
    }

    public Stream<Holder<Item>> items() {
        return this.values.stream();
    }

    /** Horizon/ItemScroller accessor: the backing HolderSet of alternatives (the {@code values} field). */
    public HolderSet<Item> values() {
        return this.values;
    }

    public HolderSet<Item> getValues() {
        return this.values;
    }

    public int size() {
        return this.values.size();
    }

    public boolean isEmpty() {
        return this.values.size() == 0;
    }

    @Override
    public boolean test(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return false;
        Item item = stack.getItem();
        if (item == null) return false;
        java.util.Iterator<Holder<Item>> it = this.values.stream().iterator();
        while (it.hasNext()) {
            Holder<Item> holder = it.next();
            if (holder != null && holder.value() == item) return true;
        }
        return false;
    }

    public boolean acceptsItem(Holder<Item> holder) {
        return holder != null && this.values.contains(holder);
    }

    @Override
    public boolean equals(Object o) {
        return o instanceof Ingredient other && Objects.equals(this.values, other.values);
    }

    @Override
    public int hashCode() {
        return Objects.hashCode(this.values);
    }

    public SlotDisplay display() {
        if (this.values.size() == 0) return SlotDisplay.Empty.INSTANCE;
        if (this.values.size() == 1) {
            Holder<Item> holder = this.values.get(0);
            return holder == null ? SlotDisplay.Empty.INSTANCE : new SlotDisplay.ItemSlotDisplay(holder);
        }
        List<SlotDisplay> parts = new ArrayList<>();
        java.util.Iterator<Holder<Item>> it = this.values.stream().iterator();
        while (it.hasNext()) {
            Holder<Item> holder = it.next();
            if (holder != null) parts.add(new SlotDisplay.ItemSlotDisplay(holder));
        }
        if (parts.isEmpty()) return SlotDisplay.Empty.INSTANCE;
        if (parts.size() == 1) return parts.get(0);
        return new SlotDisplay.Composite(parts);
    }

    public static SlotDisplay optionalIngredientToDisplay(java.util.Optional<Ingredient> ingredient) {
        return ingredient != null && ingredient.isPresent() ? ingredient.get().display() : SlotDisplay.Empty.INSTANCE;
    }

    public static SlotDisplay displayForSingleItem(Holder<Item> item) {
        return new SlotDisplay.ItemSlotDisplay(item);
    }
}
