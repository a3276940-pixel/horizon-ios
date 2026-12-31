package net.minecraft.client.gui.screens.recipebook;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.display.SlotDisplay;
import net.minecraft.world.item.crafting.display.SlotDisplayContext;

/**
 * FACADE GhostSlots: the recipe book's ghost ingredient slots. ItemScroller's IMixinRecipeBookWidget exposes the
 * GhostSlots instance held by RecipeBookComponent; the facade keeps a small list-backed implementation with the
 * vanilla methods and draws each ghost stack at its target slot position.
 *
 * <p>Multi-alternative ghost slots cycle through their items ({@link GhostSlot#getItem(int)} wraps with
 * {@link Math#floorMod(int, int)}). {@link #render(GuiGraphics, SlotSelectTime, boolean)} takes an explicit cycle
 * index; the Minecraft-shaped overloads advance a tick counter and cycle every 30 ticks.
 */
public class GhostSlots {
    public static final int TICKS_PER_SLOT = 30;
    private final List<GhostSlot> slots = new ArrayList<>();
    private final List<Slot> targetSlots = new ArrayList<>();
    private int horizon$offsetX;
    private int horizon$offsetY;
    private int horizon$ticks;

    public GhostSlots() {
    }

    public void clear() {
        this.slots.clear();
        this.targetSlots.clear();
    }

    /** Advances the ghost slot selection timer (called from RecipeBookComponent.tick). */
    public void tick() {
        this.horizon$ticks++;
    }

    /** Horizon: cycle index used by the Minecraft-shaped render overloads. */
    public SlotSelectTime horizon$slotSelectTime() {
        return () -> this.horizon$ticks / TICKS_PER_SLOT;
    }

    public boolean hasItem() {
        return !this.slots.isEmpty();
    }

    public int size() {
        return this.slots.size();
    }

    public List<GhostSlot> getItems() {
        return this.slots;
    }

    /** Horizon accessor: the same list as {@link #getItems()}. */
    public List<GhostSlot> horizon$items() {
        return this.slots;
    }

    /** Horizon: the slot each ghost item targets, parallel to {@link #getItems()}. */
    public Slot getTargetSlot(int index) {
        if (index < 0 || index >= this.targetSlots.size()) return null;
        return this.targetSlots.get(index);
    }

    public List<Slot> getTargetSlots() {
        return this.targetSlots;
    }

    /** Horizon: screen offset applied when drawing the slot coordinates. */
    public void horizon$setOffset(int x, int y) {
        this.horizon$offsetX = x;
        this.horizon$offsetY = y;
    }

    public void setSlot(Slot slot, ContextMap context, SlotDisplay display, boolean isResultSlot) {
        if (slot == null || display == null) return;
        ContextMap ctx = context != null ? context : SlotDisplayContext.fromLevel(null);
        List<ItemStack> items = display.resolveForStacks(ctx);
        if (items == null || items.isEmpty()) return;
        this.slots.add(new GhostSlot(items, isResultSlot));
        this.targetSlots.add(slot);
    }

    public void setSlot(Slot slot, ContextMap context, SlotDisplay display) {
        this.setSlot(slot, context, display, false);
    }

    public void setInput(Slot slot, ContextMap context, SlotDisplay display) {
        this.setSlot(slot, context, display, false);
    }

    public void setResult(Slot slot, ContextMap context, SlotDisplay display) {
        this.setSlot(slot, context, display, true);
    }

    public void render(GuiGraphics g, Minecraft minecraft, boolean isVisible) {
        this.render(g, this.horizon$slotSelectTime(), isVisible);
    }

    /** Vanilla-shaped render hook with an explicit slot selection time. */
    public void render(GuiGraphics g, SlotSelectTime slotSelectTime, boolean isVisible) {
        if (g == null || !isVisible) return;
        int index = slotSelectTime != null ? slotSelectTime.currentIndex() : 0;
        this.horizon$renderItems(g, index);
    }

    public void render(GuiGraphics g, SlotSelectTime slotSelectTime, Minecraft minecraft, boolean isVisible) {
        this.render(g, slotSelectTime, isVisible);
    }

    /** Vanilla-shaped two-argument render hook. */
    public void render(GuiGraphics g, Minecraft minecraft) {
        this.render(g, minecraft, true);
    }

    /** Screen-style render overload (partialTick unused by the facade). */
    public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        this.render(g, this.horizon$slotSelectTime(), true);
    }

    private void horizon$renderItems(GuiGraphics g, int selectIndex) {
        for (int i = 0; i < this.slots.size(); i++) {
            GhostSlot ghost = this.slots.get(i);
            if (ghost == null) continue;
            ItemStack stack = ghost.getItem(selectIndex);
            if (stack == null || stack.isEmpty()) continue;
            int x = this.horizon$offsetX;
            int y = this.horizon$offsetY;
            if (i < this.targetSlots.size()) {
                Slot slot = this.targetSlots.get(i);
                if (slot != null) {
                    x += slot.x;
                    y += slot.y;
                }
            }
            g.fill(x, y, x + 16, y + 16, 0x60FFFFFF);
            g.renderItem(stack, x, y);
        }
    }

    public void renderTooltip(GuiGraphics g, Minecraft minecraft, int mouseX, int mouseY, Slot slot) {
    }

    public record GhostSlot(List<ItemStack> items, boolean isResultSlot) {
        public GhostSlot {
            items = items == null ? List.of() : items;
        }

        /** Vanilla wrap-around selection: cycles through every alternative (empty when the list is empty). */
        public ItemStack getItem(int index) {
            if (this.items == null || this.items.isEmpty()) return ItemStack.EMPTY;
            int wrapped = Math.floorMod(index, this.items.size());
            ItemStack stack = this.items.get(wrapped);
            return stack == null ? ItemStack.EMPTY : stack;
        }
    }
}
