package net.minecraft.world.inventory;

import dev.horizon.facade.ArrayContainer;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;

/** FACADE InventoryMenu: vanilla slot layout (0 result, 1-4 grid, 5-8 armor, 9-35 main, 36-44 hotbar, 45 offhand) and quickMoveStack. */
public class InventoryMenu extends AbstractCraftingMenu {
    private final Player owner;

    public InventoryMenu(Inventory inv, boolean active, Player owner) {
        super(null, 0, 2, 2);
        this.owner = owner;
        ArrayContainer result = new ArrayContainer(1), grid = new ArrayContainer(4);
        this.addSlot(new Slot(result, 0, 154, 28));
        for (int i = 0; i < 4; i++) this.addSlot(new Slot(grid, i, 98 + (i % 2) * 18, 18 + (i / 2) * 18));
        for (int i = 0; i < 4; i++) this.addSlot(new Slot(inv, 39 - i, 8, 8 + i * 18));
        for (int r = 0; r < 3; r++) for (int c = 0; c < 9; c++) this.addSlot(new Slot(inv, c + (r + 1) * 9, 8 + c * 18, 84 + r * 18));
        for (int c = 0; c < 9; c++) this.addSlot(new Slot(inv, c, 8 + c * 18, 142));
        this.addSlot(new Slot(inv, 40, 77, 62));
    }

    @Override public ItemStack quickMoveStack(Player p, int index) {
        ItemStack ret = ItemStack.EMPTY;
        Slot slot = this.slots.get(index);
        if (slot.hasItem()) {
            ItemStack s = slot.getItem();
            ret = s.copy();
            if (index == 0) { if (!this.moveItemStackTo(s, 9, 45, true)) return ItemStack.EMPTY; }
            else if (index >= 1 && index < 5) { if (!this.moveItemStackTo(s, 9, 45, false)) return ItemStack.EMPTY; }
            else if (index >= 5 && index < 9) { if (!this.moveItemStackTo(s, 9, 45, false)) return ItemStack.EMPTY; }
            else if (index >= 9 && index < 36) { if (!this.moveItemStackTo(s, 36, 45, false)) return ItemStack.EMPTY; }
            else if (index >= 36 && index < 45) { if (!this.moveItemStackTo(s, 9, 36, false)) return ItemStack.EMPTY; }
            else if (!this.moveItemStackTo(s, 9, 45, false)) return ItemStack.EMPTY;
            if (s.isEmpty()) slot.setByPlayer(ItemStack.EMPTY); else slot.setChanged();
            if (s.getCount() == ret.getCount()) return ItemStack.EMPTY;
        }
        return ret;
    }
}
