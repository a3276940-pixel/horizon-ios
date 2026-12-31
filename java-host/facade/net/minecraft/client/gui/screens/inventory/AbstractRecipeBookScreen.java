package net.minecraft.client.gui.screens.inventory;

import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.recipebook.GhostSlots;
import net.minecraft.client.gui.screens.recipebook.RecipeBookComponent;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.RecipeBookMenu;

/**
 * FACADE AbstractRecipeBookScreen: a container screen with a recipe book panel. ItemScroller's
 * IMixinRecipeBookScreen reads the {@code recipeBookComponent} field (field_54474), so it is a real field
 * assigned from the constructor argument.
 */
public abstract class AbstractRecipeBookScreen<T extends RecipeBookMenu> extends AbstractContainerScreen<T> {
    protected RecipeBookComponent<?> recipeBookComponent;
    protected boolean widthTooNarrow;

    public AbstractRecipeBookScreen(T menu, RecipeBookComponent<?> book, Inventory inv, Component title) {
        super(menu, inv, title);
        this.recipeBookComponent = book;
    }

    @Override protected void init() {
        super.init();
        this.widthTooNarrow = this.width < 379;
        if (this.recipeBookComponent != null) {
            this.recipeBookComponent.init(this.width, this.height, this.minecraft, this.widthTooNarrow);
        }
    }

    @Override public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        super.render(g, mouseX, mouseY, partialTick);
        if (this.recipeBookComponent != null) {
            if (this.recipeBookComponent.isVisible()) {
                this.recipeBookComponent.render(g, mouseX, mouseY, partialTick);
            } else {
                this.renderGhostRecipe(g);
            }
        }
    }

    /** Horizon: ghosts stay visible over the container even while the recipe book panel is closed. */
    protected void renderGhostRecipe(GuiGraphics g) {
        if (this.recipeBookComponent == null || g == null) return;
        GhostSlots slots = this.recipeBookComponent.getGhostSlots();
        if (slots == null) return;
        slots.horizon$setOffset(this.leftPos, this.topPos);
        slots.render(g, this.minecraft);
    }

    @Override public boolean mouseClicked(double mouseX, double mouseY, int button) {
        if (this.recipeBookComponent != null && this.recipeBookComponent.isVisible()
                && this.recipeBookComponent.mouseClicked(mouseX, mouseY, button)) {
            return true;
        }
        return super.mouseClicked(mouseX, mouseY, button);
    }

    /** Horizon: the recipe book component driven by this screen (ghost recipe packets fill its ghost slots). */
    public RecipeBookComponent<?> horizon$recipeBookComponent() {
        return this.recipeBookComponent;
    }
}
