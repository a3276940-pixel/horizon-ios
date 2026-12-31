package net.minecraft.world.inventory;

import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;

/** FACADE ResultSlot: the crafting result slot (keeps vanilla's craftSlots/player field names). */
public class ResultSlot extends Slot {
    private final CraftingContainer craftSlots;
    private final Player player;
    private int removeCount;

    public ResultSlot(Player player, CraftingContainer craftSlots, Container container, int slot, int x, int y) {
        super(container, slot, x, y);
        this.player = player;
        this.craftSlots = craftSlots;
    }

    @Override public ItemStack getItem() {
        ItemStack stack = super.getItem();
        return stack != null ? stack : ItemStack.EMPTY;
    }

    @Override public boolean mayPlace(ItemStack stack) {
        return false;
    }

    @Override public ItemStack remove(int amount) {
        if (this.hasItem()) {
            this.removeCount += Math.min(amount, this.getItem().getCount());
        }
        return super.remove(amount);
    }

    public void onTake(Player player, ItemStack stack) {
        this.checkTakeAchievements(stack);
    }

    public void onQuickCraft(ItemStack stack, int amount) {
        this.removeCount += amount;
    }

    public void onSwapCraft(int amount) {
        this.removeCount += amount;
    }

    public void checkTakeAchievements(ItemStack stack) {
        this.removeCount = 0;
    }

    @Override public boolean mayPickup(Player player) {
        return true;
    }
}
