package net.minecraft.world.inventory;

import dev.horizon.facade.ArrayContainer;
import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.trading.Merchant;

/** FACADE MerchantResultSlot: vanilla's trade output slot. */
public class MerchantResultSlot extends Slot {
    private final MerchantContainer slots;
    private final Player player;
    private int removeCount;
    private final Merchant merchant;

    public MerchantResultSlot(Player player, Merchant merchant, MerchantContainer container, int slot, int x, int y) {
        super(container != null ? (Container) container : new ArrayContainer(3), slot, x, y);
        this.player = player;
        this.merchant = merchant;
        this.slots = container;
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

    public void onQuickCraft(ItemStack stack, int amount) {
        this.removeCount += amount;
    }

    public void onSwapCraft(int amount) {
        this.removeCount += amount;
    }

    public void checkTakeAchievements(ItemStack stack) {
        this.removeCount = 0;
    }

    public void onTake(Player player, ItemStack stack) {
        this.checkTakeAchievements(stack);
    }

    @Override public boolean mayPickup(Player player) {
        return true;
    }
}
