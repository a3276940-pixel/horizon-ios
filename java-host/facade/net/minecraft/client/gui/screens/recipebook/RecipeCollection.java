package net.minecraft.client.gui.screens.recipebook;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import net.minecraft.world.item.crafting.display.RecipeDisplayEntry;

/**
 * FACADE RecipeCollection: a category's known recipe displays. ClientRecipeBook groups entries into one collection
 * per recipe book category; the recipe book page flattens collections back into display entries for paging.
 */
public class RecipeCollection {
    public static final RecipeCollection EMPTY = new RecipeCollection(List.of());
    private final List<RecipeDisplayEntry> entries;

    public RecipeCollection(List<RecipeDisplayEntry> entries) {
        List<RecipeDisplayEntry> copy = new ArrayList<>();
        if (entries != null) {
            for (RecipeDisplayEntry entry : entries) {
                if (entry != null) copy.add(entry);
            }
        }
        this.entries = Collections.unmodifiableList(copy);
    }

    public List<RecipeDisplayEntry> getRecipes() {
        return this.entries;
    }

    public List<RecipeDisplayEntry> getRecipes(boolean craftableOnly) {
        return this.entries;
    }

    public boolean hasCraftable() {
        return !this.entries.isEmpty();
    }

    public boolean isEmpty() {
        return this.entries.isEmpty();
    }

    public int size() {
        return this.entries.size();
    }

    public RecipeDisplayEntry get(int index) {
        return this.entries.get(index);
    }
}
