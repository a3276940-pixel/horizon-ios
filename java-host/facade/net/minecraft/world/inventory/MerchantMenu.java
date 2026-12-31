package net.minecraft.world.inventory;

import dev.horizon.facade.ArrayContainer;
import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.trading.Merchant;
import net.minecraft.world.item.trading.MerchantOffers;

/**
 * FACADE MerchantMenu: vanilla's villager trading menu with the trader field and the offer hooks
 * (getOffers/setOffers/setCanRestock/...) mods inject into.
 */
public class MerchantMenu extends AbstractContainerMenu {
    private static final int PAYMENT1_SLOT = 0;
    private static final int PAYMENT2_SLOT = 1;
    private static final int RESULT_SLOT = 2;
    private static final int INV_SLOT_START = 3;
    private static final int INV_SLOT_END = 30;
    private static final int USE_ROW_SLOT_START = 30;
    private static final int USE_ROW_SLOT_END = 39;

    private final Merchant trader;
    private final Player player;
    private MerchantOffers horizonOffers = new MerchantOffers();
    private int merchantLevel;
    private boolean showProgressBar;
    private boolean canRestock;
    private int xp;
    private int selectionHint;

    public MerchantMenu(int containerId, Inventory inv) {
        this(containerId, inv, null);
    }

    public MerchantMenu(int containerId, Inventory inv, Merchant trader) {
        super(null, containerId);
        this.trader = trader;
        this.player = inv != null ? inv.player : null;
        if (trader != null) {
            MerchantOffers initial = trader.getOffers();
            if (initial != null) this.horizonOffers = initial;
        }
        ArrayContainer payments = new ArrayContainer(3);
        this.addSlot(new Slot(payments, PAYMENT1_SLOT, 36, 37));
        this.addSlot(new Slot(payments, PAYMENT2_SLOT, 62, 37));
        this.addSlot(new MerchantResultSlot(this.player, trader, null, RESULT_SLOT, 120, 37));
        this.addStandardInventorySlots(inv, 8, 84);
    }

    public MerchantOffers getOffers() {
        if (this.trader != null) {
            MerchantOffers offers = this.trader.getOffers();
            if (offers != null) return offers;
        }
        return this.horizonOffers;
    }

    public void setOffers(MerchantOffers offers) {
        if (offers != null) this.horizonOffers = offers;
        if (this.trader != null && offers != null) {
            this.trader.overrideOffers(offers);
        }
    }

    public void setSelectionHint(int hint) {
        this.selectionHint = hint;
    }

    public int horizon$selectionHint() {
        return this.selectionHint;
    }

    public int getSelectionHint() {
        return this.selectionHint;
    }

    public void tryMoveItems(int index) {
        int clamped = Math.max(0, index);
        try {
            MerchantOffers offers = this.getOffers();
            if (offers != null && offers.size() > 0) clamped = Math.min(clamped, offers.size() - 1);
        } catch (Throwable ignored) {}
        try {
            net.minecraft.client.Minecraft mc = net.minecraft.client.Minecraft.getInstance();
            if (mc != null && mc.getConnection() != null) {
                mc.getConnection().send(new net.minecraft.network.protocol.game.ServerboundSelectTradePacket(clamped));
            }
        } catch (Throwable ignored) {}
    }

    public void moveFromInventoryToPaymentSlot(int index, net.minecraft.world.item.trading.ItemCost cost) {
    }

    public boolean canTakeItemForPickAll(ItemStack stack, Slot slot) {
        return slot != null;
    }

    public void setShowProgressBar(boolean showProgressBar) {
        this.showProgressBar = showProgressBar;
    }

    public boolean showProgressBar() {
        return this.showProgressBar;
    }

    public void setXp(int xp) {
        this.xp = xp;
    }

    public int getTraderXp() {
        if (this.trader != null) {
            int traderXp = this.trader.getVillagerXp();
            if (traderXp != 0 || this.xp == 0) return traderXp;
        }
        return this.xp;
    }

    public int getFutureTraderXp() {
        return this.xp;
    }

    public void setMerchantLevel(int level) {
        this.merchantLevel = level;
    }

    public int getTraderLevel() {
        return this.merchantLevel;
    }

    public void setCanRestock(boolean canRestock) {
        this.canRestock = canRestock;
    }

    public boolean canRestock() {
        return this.canRestock;
    }

    @Override public void slotsChanged(Container container) {
    }

    @Override public boolean stillValid(Player player) {
        return true;
    }

    public void removed(Player player) {
    }

    public void playTradeSound() {
    }

    @Override public ItemStack quickMoveStack(Player player, int index) {
        if (index < 0 || index >= this.slots.size()) return ItemStack.EMPTY;
        ItemStack ret = ItemStack.EMPTY;
        Slot slot = this.slots.get(index);
        if (slot.hasItem()) {
            ItemStack stack = slot.getItem();
            ret = stack.copy();
            if (index == RESULT_SLOT) {
                if (!this.moveItemStackTo(stack, INV_SLOT_START, USE_ROW_SLOT_END, true)) return ItemStack.EMPTY;
                slot.onTake(player, stack);
            } else if (index >= INV_SLOT_START && index < USE_ROW_SLOT_END) {
                if (!this.moveItemStackTo(stack, PAYMENT1_SLOT, PAYMENT2_SLOT + 1, false)
                    && !this.moveItemStackTo(stack, INV_SLOT_START, USE_ROW_SLOT_END, false)) {
                    return ItemStack.EMPTY;
                }
            } else if (index >= PAYMENT1_SLOT && index < RESULT_SLOT) {
                if (!this.moveItemStackTo(stack, INV_SLOT_START, USE_ROW_SLOT_END, false)) return ItemStack.EMPTY;
            } else if (!this.moveItemStackTo(stack, INV_SLOT_START, USE_ROW_SLOT_END, false)) {
                return ItemStack.EMPTY;
            }
            if (stack.isEmpty()) slot.setByPlayer(ItemStack.EMPTY);
            else slot.setChanged();
            if (stack.getCount() == ret.getCount()) return ItemStack.EMPTY;
        }
        return ret;
    }
}
