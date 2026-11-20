package net.minecraft.world.inventory;

import java.util.OptionalInt;
import net.minecraft.core.NonNullList;
import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;

/**
 * FACADE AbstractContainerMenu: slots + carried stack + the client-side click prediction
 * (PICKUP / QUICK_MOVE / SWAP, following vanilla doClick; QUICK_CRAFT/THROW/CLONE/PICKUP_ALL are not; Horizon predicts every click again when it sends it).
 */
public abstract class AbstractContainerMenu {
    public final NonNullList<Slot> slots = NonNullList.create();
    public final int containerId;
    private ItemStack carried = ItemStack.EMPTY;
    private int stateId;

    protected AbstractContainerMenu(MenuType<?> type, int id) { this.containerId = id; }
    public AbstractContainerMenu() { this(null, 0); }

    protected Slot addSlot(Slot s) { s.index = this.slots.size(); this.slots.add(s); return s; }
    public Slot getSlot(int i) { return this.slots.get(i); }
    public ItemStack getCarried() { return this.carried; }
    public void setCarried(ItemStack s) { this.carried = s; }
    public int getStateId() { return this.stateId; }
    public void horizon$setStateId(int s) { this.stateId = s; }
    public int incrementStateId() { this.stateId = this.stateId + 1 & 32767; return this.stateId; }
    public abstract ItemStack quickMoveStack(Player p, int slot);
    public OptionalInt findSlot(Container c, int slotIndex) {
        for (int i = 0; i < this.slots.size(); i++) { Slot s = this.slots.get(i); if (s.container == c && slotIndex == s.getContainerSlot()) return OptionalInt.of(i); }
        return OptionalInt.empty();
    }

    public void clicked(int slotId, int button, ClickType type, Player player) {
        if ((type == ClickType.PICKUP || type == ClickType.QUICK_MOVE) && (button == 0 || button == 1)) {
            boolean primary = button == 0;
            if (slotId == -999) {
                if (!this.carried.isEmpty()) { if (primary) this.carried = ItemStack.EMPTY; else this.carried.split(1); }
            } else if (type == ClickType.QUICK_MOVE) {
                if (slotId < 0) return;
                Slot slot = this.slots.get(slotId);
                if (!slot.mayPickup(player)) return;
                ItemStack moved = this.quickMoveStack(player, slotId);
                while (!moved.isEmpty() && ItemStack.isSameItem(slot.getItem(), moved)) moved = this.quickMoveStack(player, slotId);
            } else {
                if (slotId < 0) return;
                Slot slot = this.slots.get(slotId);
                ItemStack inSlot = slot.getItem(), held = this.carried;
                if (inSlot.isEmpty()) {
                    if (!held.isEmpty()) this.carried = slot.safeInsert(held, primary ? held.getCount() : 1);
                } else if (slot.mayPickup(player)) {
                    if (held.isEmpty()) {
                        int n = primary ? inSlot.getCount() : (inSlot.getCount() + 1) / 2;
                        this.carried = slot.remove(n);
                        if (slot.getItem().isEmpty()) slot.set(ItemStack.EMPTY);
                    } else if (slot.mayPlace(held)) {
                        if (ItemStack.isSameItemSameComponents(inSlot, held)) this.carried = slot.safeInsert(held, primary ? held.getCount() : 1);
                        else if (held.getCount() <= slot.getMaxStackSize(held)) { this.carried = inSlot; slot.set(held); }
                    } else if (ItemStack.isSameItemSameComponents(inSlot, held)) {
                        int n = inSlot.getCount();
                        if (n + held.getCount() <= held.getMaxStackSize()) { held.grow(n); slot.remove(n); }
                    }
                }
                slot.setChanged();
            }
        } else if (type == ClickType.SWAP && (button >= 0 && button < 9 || button == 40)) {
            Slot slot = this.slots.get(slotId);
            Container inv = player.getInventory();
            ItemStack a = inv.getItem(button), b = slot.getItem();
            if (!a.isEmpty() || !b.isEmpty()) { inv.setItem(button, b); slot.set(a); }
        } else {
            dev.horizon.facade.Miss.hit("AbstractContainerMenu.clicked " + type + " (not predicted by the facade; Horizon predicts the click it sends)");
        }
    }

    protected boolean moveItemStackTo(ItemStack stack, int start, int end, boolean reverse) {
        boolean moved = false;
        int i = reverse ? end - 1 : start;
        if (stack.isStackable()) {
            while (!stack.isEmpty() && (reverse ? i >= start : i < end)) {
                Slot s = this.slots.get(i); ItemStack t = s.getItem();
                if (!t.isEmpty() && ItemStack.isSameItemSameComponents(stack, t)) {
                    int total = t.getCount() + stack.getCount(), max = s.getMaxStackSize(t);
                    if (total <= max) { stack.setCount(0); t.setCount(total); s.setChanged(); moved = true; }
                    else if (t.getCount() < max) { stack.shrink(max - t.getCount()); t.setCount(max); s.setChanged(); moved = true; }
                }
                i += reverse ? -1 : 1;
            }
        }
        if (!stack.isEmpty()) {
            i = reverse ? end - 1 : start;
            while (reverse ? i >= start : i < end) {
                Slot s = this.slots.get(i); ItemStack t = s.getItem();
                if (t.isEmpty() && s.mayPlace(stack)) {
                    int max = s.getMaxStackSize(stack);
                    s.setByPlayer(stack.split(Math.min(stack.getCount(), max)));
                    s.setChanged(); moved = true; break;
                }
                i += reverse ? -1 : 1;
            }
        }
        return moved;
    }
}
