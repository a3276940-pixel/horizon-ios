package net.minecraft.client.gui.screens.recipebook;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.world.item.crafting.display.RecipeDisplayEntry;

/**
 * FACADE RecipeBookPage: pages the visible recipe displays 20 at a time (5 columns x 4 rows) and tracks the current
 * page. RecipeBookComponent synchronises its page state with this object after every recipe-book update.
 */
public class RecipeBookPage {
    public static final int ITEMS_PER_PAGE = 20;
    private List<RecipeDisplayEntry> entries = List.of();
    private int currentPage;
    private int totalPages;

    public void updateCollections(List<RecipeDisplayEntry> entries, boolean resetPage) {
        List<RecipeDisplayEntry> copy = new ArrayList<>();
        if (entries != null) {
            for (RecipeDisplayEntry entry : entries) {
                if (entry != null) copy.add(entry);
            }
        }
        this.entries = copy;
        this.totalPages = (copy.size() + ITEMS_PER_PAGE - 1) / ITEMS_PER_PAGE;
        if (resetPage) this.currentPage = 0;
        this.normalizePage();
    }

    private void normalizePage() {
        if (this.totalPages <= 0) {
            this.currentPage = 0;
        } else {
            this.currentPage = Math.floorMod(this.currentPage, this.totalPages);
        }
    }

    public List<RecipeDisplayEntry> getEntries() {
        return this.entries;
    }

    public List<RecipeDisplayEntry> getPageEntries() {
        if (this.totalPages <= 0) return List.of();
        int start = this.getCurrentPage() * ITEMS_PER_PAGE;
        int end = Math.min(this.entries.size(), start + ITEMS_PER_PAGE);
        if (start < 0 || start >= end) return List.of();
        return List.copyOf(this.entries.subList(start, end));
    }

    public int getCurrentPage() {
        return this.totalPages <= 0 ? 0 : Math.floorMod(this.currentPage, this.totalPages);
    }

    public int getTotalPages() {
        return this.totalPages;
    }

    public boolean hasNextPage() {
        return this.getCurrentPage() + 1 < this.totalPages;
    }

    public boolean hasPreviousPage() {
        return this.getCurrentPage() > 0;
    }

    public boolean setPage(int page) {
        int previous = this.getCurrentPage();
        this.currentPage = this.totalPages <= 0 ? 0 : Math.floorMod(page, this.totalPages);
        return this.currentPage != previous;
    }

    public boolean nextPage() {
        return this.setPage(this.getCurrentPage() + 1);
    }

    public boolean previousPage() {
        return this.setPage(this.getCurrentPage() - 1);
    }

    /** Scroll wheel: negative scroll (wheel down) goes to the next page, positive to the previous one (wrapping). */
    public boolean mouseScrolled(double scrollY) {
        if (this.totalPages <= 1 || scrollY == 0.0) return false;
        int direction = scrollY < 0.0 ? 1 : -1;
        return this.setPage(this.getCurrentPage() + direction);
    }

    public void tick() {
    }
}
