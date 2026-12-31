package net.minecraft.world.item.crafting.display;

import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.OptionalInt;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.Ingredient;
import net.minecraft.world.item.crafting.RecipeBookCategory;

/**
 * FACADE RecipeDisplayEntry: vanilla record (id, display, group, category, craftingRequirements) with
 * resultItems(ContextMap) resolving the display's result SlotDisplay. ItemScroller reads every component
 * (comp_3262..3266 in intermediary names) and calls resultItems for recipe matching.
 */
public record RecipeDisplayEntry(RecipeDisplayId id, RecipeDisplay display, OptionalInt group,
                                 RecipeBookCategory category, Optional<List<Ingredient>> craftingRequirements) {
    public RecipeDisplayEntry(RecipeDisplayId id, RecipeDisplay display, RecipeBookCategory category,
                              Optional<List<Ingredient>> craftingRequirements) {
        this(id, display, OptionalInt.empty(), category, craftingRequirements);
    }

    public RecipeDisplayEntry(RecipeDisplayId id, RecipeDisplay display, RecipeBookCategory category,
                              List<Ingredient> craftingRequirements) {
        this(id, display, OptionalInt.empty(), category,
            craftingRequirements == null ? Optional.empty() : Optional.of(List.copyOf(craftingRequirements)));
    }

    public List<ItemStack> resultItems(ContextMap context) {
        if (this.display == null) return List.of();
        SlotDisplay result = this.display.result();
        if (result == null) return List.of();
        List<ItemStack> stacks = result.resolveForStacks(context);
        if (stacks == null || stacks.isEmpty()) return List.of();
        List<ItemStack> out = new java.util.ArrayList<>(stacks.size());
        for (ItemStack stack : stacks) {
            if (stack != null) out.add(stack);
        }
        return out;
    }
}
