package net.minecraft.world.item.crafting;

/**
 * FACADE RecipeBookCategory: a recipe book category. Vanilla categories are identified by their registry id; the
 * facade keeps the name so categories compare/group by id and {@code new RecipeBookCategory()} (what the v1 recipe
 * wire creates for every entry) groups as the default crafting-misc category.
 */
public class RecipeBookCategory implements ExtendedRecipeBookCategory {
    public static final String DEFAULT_ID = "minecraft:crafting_misc";
    private final String id;

    public RecipeBookCategory() {
        this(DEFAULT_ID);
    }

    public RecipeBookCategory(String id) {
        this.id = id == null || id.isEmpty() ? DEFAULT_ID : id;
    }

    public String id() {
        return this.id;
    }

    @Override
    public boolean equals(Object other) {
        if (this == other) return true;
        return other instanceof RecipeBookCategory category && this.id.equals(category.id);
    }

    @Override
    public int hashCode() {
        return this.id.hashCode();
    }

    @Override
    public String toString() {
        return "RecipeBookCategory[" + this.id + "]";
    }
}
