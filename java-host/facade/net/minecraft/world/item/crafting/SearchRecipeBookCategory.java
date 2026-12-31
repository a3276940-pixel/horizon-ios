package net.minecraft.world.item.crafting;

/**
 * FACADE SearchRecipeBookCategory: the search pseudo-category used by the recipe book's search tab.
 */
public class SearchRecipeBookCategory implements ExtendedRecipeBookCategory {
    public static final String DEFAULT_ID = "minecraft:search";
    private final String id;

    public SearchRecipeBookCategory() {
        this(DEFAULT_ID);
    }

    public SearchRecipeBookCategory(String id) {
        this.id = id == null || id.isEmpty() ? DEFAULT_ID : id;
    }

    public String id() {
        return this.id;
    }

    @Override
    public boolean equals(Object other) {
        if (this == other) return true;
        return other instanceof SearchRecipeBookCategory category && this.id.equals(category.id);
    }

    @Override
    public int hashCode() {
        return this.id.hashCode();
    }

    @Override
    public String toString() {
        return "SearchRecipeBookCategory[" + this.id + "]";
    }
}
