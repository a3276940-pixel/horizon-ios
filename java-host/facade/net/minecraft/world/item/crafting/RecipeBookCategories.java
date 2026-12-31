package net.minecraft.world.item.crafting;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.world.inventory.RecipeBookType;

/**
 * FACADE RecipeBookCategories: the vanilla recipe book category constants and the per-book-type category lists.
 * The v1 recipe wire (HorizonRecipes) has no category field, so every entry gets {@code new RecipeBookCategory()},
 * which equals {@link #CRAFTING_MISC}; richer wire data can name any of these constants by id.
 */
public final class RecipeBookCategories {
    private RecipeBookCategories() {
    }

    public static final RecipeBookCategory CRAFTING_BUILDING_BLOCKS = new RecipeBookCategory("minecraft:crafting_building_blocks");
    public static final RecipeBookCategory CRAFTING_REDSTONE = new RecipeBookCategory("minecraft:crafting_redstone");
    public static final RecipeBookCategory CRAFTING_EQUIPMENT = new RecipeBookCategory("minecraft:crafting_equipment");
    public static final RecipeBookCategory CRAFTING_MISC = new RecipeBookCategory("minecraft:crafting_misc");
    public static final RecipeBookCategory FURNACE_BLOCKS = new RecipeBookCategory("minecraft:furnace_blocks");
    public static final RecipeBookCategory FURNACE_FOOD = new RecipeBookCategory("minecraft:furnace_food");
    public static final RecipeBookCategory FURNACE_MISC = new RecipeBookCategory("minecraft:furnace_misc");
    public static final RecipeBookCategory BLAST_FURNACE_BLOCKS = new RecipeBookCategory("minecraft:blast_furnace_blocks");
    public static final RecipeBookCategory BLAST_FURNACE_MISC = new RecipeBookCategory("minecraft:blast_furnace_misc");
    public static final RecipeBookCategory SMOKER_FOOD = new RecipeBookCategory("minecraft:smoker_food");
    public static final RecipeBookCategory STONECUTTER = new RecipeBookCategory("minecraft:stonecutter");
    public static final RecipeBookCategory SMITHING = new RecipeBookCategory("minecraft:smithing");
    public static final RecipeBookCategory CAMPFIRE = new RecipeBookCategory("minecraft:campfire");
    public static final ExtendedRecipeBookCategory SEARCH = new SearchRecipeBookCategory();

    /** The tab categories shown for one recipe book type, in vanilla order. */
    public static List<RecipeBookCategory> getCategories(RecipeBookType type) {
        if (type == RecipeBookType.CRAFTING) {
            return List.of(CRAFTING_BUILDING_BLOCKS, CRAFTING_REDSTONE, CRAFTING_EQUIPMENT, CRAFTING_MISC);
        }
        if (type == RecipeBookType.FURNACE) {
            return List.of(FURNACE_BLOCKS, FURNACE_FOOD, FURNACE_MISC);
        }
        if (type == RecipeBookType.BLAST_FURNACE) {
            return List.of(BLAST_FURNACE_BLOCKS, BLAST_FURNACE_MISC);
        }
        if (type == RecipeBookType.SMOKER) {
            return List.of(SMOKER_FOOD);
        }
        return List.of();
    }

    /** The search tab plus every category of the type (vanilla's search pseudo-category) in a stable order. */
    public static List<ExtendedRecipeBookCategory> getCategoriesForSearch(RecipeBookType type) {
        List<ExtendedRecipeBookCategory> categories = new ArrayList<>();
        categories.add(SEARCH);
        categories.addAll(getCategories(type));
        return categories;
    }

    /** All known recipe book categories (facade helper for probes and future wire v2 decoding). */
    public static List<RecipeBookCategory> allCategories() {
        return List.of(CRAFTING_BUILDING_BLOCKS, CRAFTING_REDSTONE, CRAFTING_EQUIPMENT, CRAFTING_MISC,
            FURNACE_BLOCKS, FURNACE_FOOD, FURNACE_MISC, BLAST_FURNACE_BLOCKS, BLAST_FURNACE_MISC,
            SMOKER_FOOD, STONECUTTER, SMITHING, CAMPFIRE);
    }

    /** Looks up a category by its id, or null when the id is unknown. */
    public static RecipeBookCategory byId(String id) {
        if (id == null || id.isEmpty()) return null;
        if (SEARCH instanceof SearchRecipeBookCategory search && search.id().equals(id)) {
            // The search category is an ExtendedRecipeBookCategory, not a RecipeBookCategory.
            return null;
        }
        for (RecipeBookCategory category : allCategories()) {
            if (category.id().equals(id)) return category;
        }
        return null;
    }

    /** Looks up any extended category (search or regular) by id, or null. */
    public static ExtendedRecipeBookCategory extendedById(String id) {
        if (id == null || id.isEmpty()) return null;
        if (SEARCH instanceof SearchRecipeBookCategory search && search.id().equals(id)) return SEARCH;
        return byId(id);
    }
}
