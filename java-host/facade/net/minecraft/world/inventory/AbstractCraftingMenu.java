package net.minecraft.world.inventory;

import java.util.List;
import net.minecraft.core.NonNullList;
import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;

/**
 * FACADE AbstractCraftingMenu: owns the vanilla craftSlots/resultSlots fields and the 2x2/3x3 grid
 * backing container behind InventoryMenu and CraftingMenu.
 */
public abstract class AbstractCraftingMenu extends RecipeBookMenu {
    protected final CraftingContainer craftSlots;
    protected final ResultContainer resultSlots;
    protected final int width;
    protected final int height;

    public AbstractCraftingMenu(MenuType<?> type, int id, int width, int height) {
        super(type, id);
        this.width = Math.max(1, width);
        this.height = Math.max(1, height);
        this.craftSlots = new HorizonCraftingContainer(this, this.width, this.height);
        this.resultSlots = new ResultContainer();
    }

    public int getGridWidth() {
        return this.width;
    }

    public int getGridHeight() {
        return this.height;
    }

    public Slot getResultSlot() {
        return this.slots.isEmpty() ? null : this.slots.get(0);
    }

    public List<Slot> getInputGridSlots() {
        int end = Math.min(this.slots.size(), 1 + this.width * this.height);
        return end <= 1 ? List.of() : this.slots.subList(1, end);
    }

    public Player owner() {
        return null;
    }

    /** Minimal list-backed crafting grid implementing the facade CraftingContainer interface. */
    public static final class HorizonCraftingContainer implements CraftingContainer {
        private final AbstractContainerMenu menu;
        private final NonNullList<ItemStack> items;
        private final int width;
        private final int height;

        public HorizonCraftingContainer(AbstractContainerMenu menu, int width, int height) {
            this.menu = menu;
            this.width = width;
            this.height = height;
            this.items = NonNullList.withSize(width * height, ItemStack.EMPTY);
        }

        @Override public int getWidth() { return this.width; }

        @Override public int getHeight() { return this.height; }

        @Override public List<ItemStack> getItems() { return this.items; }

        @Override public int getContainerSize() { return this.items.size(); }

        @Override public boolean isEmpty() {
            for (ItemStack stack : this.items) if (stack != null && !stack.isEmpty()) return false;
            return true;
        }

        @Override public ItemStack getItem(int slot) {
            if (slot < 0 || slot >= this.items.size()) return ItemStack.EMPTY;
            ItemStack stack = this.items.get(slot);
            return stack != null ? stack : ItemStack.EMPTY;
        }

        @Override public ItemStack removeItem(int slot, int amount) {
            if (slot < 0 || slot >= this.items.size()) return ItemStack.EMPTY;
            ItemStack stack = this.items.get(slot);
            if (stack == null || stack.isEmpty()) return ItemStack.EMPTY;
            ItemStack removed = stack.split(Math.max(0, amount));
            if (stack.isEmpty()) this.items.set(slot, ItemStack.EMPTY);
            return removed != null ? removed : ItemStack.EMPTY;
        }

        @Override public ItemStack removeItemNoUpdate(int slot) {
            if (slot < 0 || slot >= this.items.size()) return ItemStack.EMPTY;
            ItemStack stack = this.items.get(slot);
            this.items.set(slot, ItemStack.EMPTY);
            return stack != null ? stack : ItemStack.EMPTY;
        }

        @Override public void setItem(int slot, ItemStack stack) {
            if (slot >= 0 && slot < this.items.size()) {
                this.items.set(slot, stack != null ? stack : ItemStack.EMPTY);
                this.setChanged();
            }
        }

        @Override public void setChanged() {
            if (this.menu != null) this.menu.slotsChanged(this);
        }

        @Override public boolean stillValid(Player player) { return true; }

        @Override public void clearContent() {
            for (int i = 0; i < this.items.size(); i++) this.items.set(i, ItemStack.EMPTY);
        }
    }
}
