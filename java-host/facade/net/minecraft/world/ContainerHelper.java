package net.minecraft.world;

import net.minecraft.core.HolderLookup;
import net.minecraft.core.NonNullList;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.Tag;
import net.minecraft.world.item.ItemStack;

/**
 * FACADE ContainerHelper: vanilla's item-list NBT load/save over the facade "Items" list shape
 * (each entry is a compound with a byte "Slot" and the item stack's saved fields).
 */
public class ContainerHelper {
    public static final String TAG_ITEMS = "Items";

    public ContainerHelper() {}

    public static void loadAllItems(CompoundTag tag, NonNullList<ItemStack> items, HolderLookup.Provider registries) {
        if (tag == null || items == null) return;
        ListTag list = tag.getListOrEmpty(TAG_ITEMS);
        if (list == null) return;
        for (int i = 0; i < list.size(); i++) {
            CompoundTag entry = list.getCompoundOrEmpty(i);
            if (entry == null) continue;
            int slot = entry.getByteOr("Slot", (byte) 0) & 255;
            if (slot < items.size()) {
                items.set(slot, ItemStack.parse(registries, entry).orElse(ItemStack.EMPTY));
            }
        }
    }

    public static CompoundTag saveAllItems(CompoundTag tag, NonNullList<ItemStack> items, HolderLookup.Provider registries) {
        return saveAllItems(tag, items, true, registries);
    }

    public static CompoundTag saveAllItems(CompoundTag tag, NonNullList<ItemStack> items, boolean saveEmpty, HolderLookup.Provider registries) {
        CompoundTag out = tag != null ? tag : new CompoundTag();
        if (items == null) return out;
        ListTag list = new ListTag();
        for (int i = 0; i < items.size(); i++) {
            ItemStack stack = items.get(i);
            if (stack == null || stack.isEmpty()) continue;
            CompoundTag entry = new CompoundTag();
            entry.putByte("Slot", (byte) i);
            Tag saved = stack.save(registries, entry);
            list.add(saved != null ? saved : entry);
        }
        if (!list.isEmpty() || saveEmpty) out.put(TAG_ITEMS, list);
        return out;
    }
}
