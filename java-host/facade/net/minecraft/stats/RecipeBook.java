package net.minecraft.stats;

import net.minecraft.world.inventory.RecipeBookType;

/** FACADE RecipeBook: the per-player recipe book settings shared by the client book and menus. */
public class RecipeBook {
    protected final RecipeBookSettings bookSettings = new RecipeBookSettings();

    public RecipeBook() {
    }

    public boolean isOpen(RecipeBookType type) {
        return this.bookSettings.isOpen(type);
    }

    public void setOpen(RecipeBookType type, boolean open) {
        this.bookSettings.setOpen(type, open);
    }

    public boolean isFiltering(RecipeBookType type) {
        return this.bookSettings.isFiltering(type);
    }

    public void setFiltering(RecipeBookType type, boolean filtering) {
        this.bookSettings.setFiltering(type, filtering);
    }

    public void setBookSettings(RecipeBookSettings settings) {
        this.bookSettings.replaceFrom(settings);
    }

    public RecipeBookSettings getBookSettings() {
        return this.bookSettings;
    }

    public void setBookSetting(RecipeBookType type, boolean open, boolean filtering) {
        this.bookSettings.setOpen(type, open);
        this.bookSettings.setFiltering(type, filtering);
    }
}
