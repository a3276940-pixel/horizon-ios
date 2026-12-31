package net.minecraft.client.gui.screens.recipebook;

import java.util.Collections;
import java.util.Iterator;
import net.minecraft.util.Mth;

/**
 * FACADE PlaceRecipeHelper: vanilla's centred recipe-grid placement. A recipeWidth x recipeHeight grid of displays
 * is placed at (floor(gridWidth/2 - recipeWidth/2), floor(gridHeight/2 - recipeHeight/2)); the callback receives
 * grid-space (x, y) coordinates, which RecipeBookComponent maps to crafting grid slots.
 */
public final class PlaceRecipeHelper {
    private PlaceRecipeHelper() {
    }

    public static <T> void placeRecipe(int gridWidth, int gridHeight, int recipeWidth, int recipeHeight,
                                       Iterable<? extends T> displays, Output<T> output) {
        if (output == null) return;
        int offsetRow = Mth.floor(gridHeight / 2.0F - recipeHeight / 2.0F);
        int offsetCol = Mth.floor(gridWidth / 2.0F - recipeWidth / 2.0F);
        Iterator<? extends T> iterator = displays == null ? Collections.emptyIterator() : displays.iterator();
        for (int row = 0; row < recipeHeight; row++) {
            for (int col = 0; col < recipeWidth; col++) {
                T display = iterator.hasNext() ? iterator.next() : null;
                if (display == null) continue;
                output.accept(offsetCol + col, offsetRow + row, display);
            }
        }
    }

    public interface Output<T> {
        void accept(int gridX, int gridY, T display);
    }
}
