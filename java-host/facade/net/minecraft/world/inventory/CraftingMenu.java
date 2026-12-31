package net.minecraft.world.inventory;

import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.RecipeHolder;

/** FACADE CraftingMenu: the crafting table menu (3x3 grid, result slot and player inventory). */
public class CraftingMenu extends AbstractCraftingMenu {
    private final ContainerLevelAccess access;
    private final Player player;
    private boolean placingRecipe;

    public CraftingMenu(int containerId, Inventory inv) {
        this(containerId, inv, (ContainerLevelAccess) null);
    }

    public CraftingMenu(int containerId, Inventory inv, ContainerLevelAccess access) {
        super(null, containerId, 3, 3);
        this.access = access;
        this.player = inv != null ? inv.player : null;
        this.addSlot(new ResultSlot(this.player, this.craftSlots, this.resultSlots, 0, 124, 35));
        for (int i = 0; i < 9; i++) {
            this.addSlot(new Slot(this.craftSlots, i, 30 + (i % 3) * 18, 17 + (i / 3) * 18));
        }
        this.addStandardInventorySlots(inv, 8, 84);
    }

    public static void slotChangedCraftingGrid(AbstractContainerMenu menu, ServerLevel level, Player player,
                                               CraftingContainer craftSlots, ResultContainer resultSlots,
                                               RecipeHolder<?> recipe) {
        // The facade mirrors Horizon's crafting result; mods inject at RETURN of this vanilla hook.
    }

    @Override public void slotsChanged(Container container) {
    }

    public void beginPlacingRecipe() {
        this.placingRecipe = true;
    }

    public void finishPlacingRecipe(ServerLevel level, RecipeHolder<?> recipe) {
        this.placingRecipe = false;
    }

    public void removed(Player player) {
    }

    @Override public RecipeBookType getRecipeBookType() {
        return RecipeBookType.CRAFTING;
    }

    @Override public boolean stillValid(Player player) {
        return true;
    }

    @Override public Player owner() {
        return this.player;
    }

    @Override public ItemStack quickMoveStack(Player player, int index) {
        if (index < 0 || index >= this.slots.size()) return ItemStack.EMPTY;
        ItemStack ret = ItemStack.EMPTY;
        Slot slot = this.slots.get(index);
        if (slot.hasItem()) {
            ItemStack stack = slot.getItem();
            ret = stack.copy();
            if (index == 0) {
                if (!this.moveItemStackTo(stack, 10, 46, true)) return ItemStack.EMPTY;
                slot.onTake(player, stack);
            } else if (index >= 1 && index < 10) {
                if (!this.moveItemStackTo(stack, 10, 46, false)) return ItemStack.EMPTY;
            } else if (index >= 10 && index < 37) {
                if (!this.moveItemStackTo(stack, 37, 46, false)) return ItemStack.EMPTY;
            } else if (index >= 37 && index < 46) {
                if (!this.moveItemStackTo(stack, 10, 37, false)) return ItemStack.EMPTY;
            } else if (!this.moveItemStackTo(stack, 10, 46, false)) {
                return ItemStack.EMPTY;
            }
            if (stack.isEmpty()) slot.setByPlayer(ItemStack.EMPTY);
            else slot.setChanged();
            if (stack.getCount() == ret.getCount()) return ItemStack.EMPTY;
        }
        return ret;
    }

    public boolean canTakeItemForPickAll(ItemStack stack, Slot slot) {
        return slot != null && slot.container != this.resultSlots;
    }
}
