package net.minecraft.client;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import net.minecraft.client.gui.screens.recipebook.RecipeCollection;
import net.minecraft.stats.RecipeBook;
import net.minecraft.world.item.crafting.ExtendedRecipeBookCategory;
import net.minecraft.world.item.crafting.RecipeBookCategory;
import net.minecraft.world.item.crafting.SearchRecipeBookCategory;
import net.minecraft.world.item.crafting.display.RecipeDisplayEntry;
import net.minecraft.world.item.crafting.display.RecipeDisplayId;

/**
 * FACADE ClientRecipeBook: the client's known recipe displays. ItemScroller's MixinClientRecipeBook reads the
 * {@code known} map (field_54810) and injects at the RETURN of add(RecipeDisplayEntry), so entries added here are
 * also picked up by its recipe storage.
 *
 * <p>Entries are grouped by category into {@link RecipeCollection}s: {@code collectionsByTab} maps each category to
 * its collections and {@code allCollections} holds every collection (vanilla shape). The legacy entry-list APIs
 * ({@link #getCollections()}, {@link #getCollection(ExtendedRecipeBookCategory)}) remain for existing callers and
 * return the flattened entries.
 */
public class ClientRecipeBook extends RecipeBook {
    private final Map<RecipeDisplayId, RecipeDisplayEntry> known = new HashMap<>();
    private final Set<RecipeDisplayId> highlight = new HashSet<>();
    private final Map<ExtendedRecipeBookCategory, List<RecipeCollection>> collectionsByTab = new HashMap<>();
    private final List<RecipeCollection> allCollections = new ArrayList<>();

    public ClientRecipeBook() {
        super();
    }

    public void add(RecipeDisplayEntry entry) {
        if (entry == null) return;
        RecipeDisplayId id = entry.id();
        if (id != null) this.known.put(id, entry);
        this.rebuildCollections();
    }

    public void remove(RecipeDisplayId id) {
        if (id == null) return;
        this.known.remove(id);
        this.highlight.remove(id);
        this.rebuildCollections();
    }

    public void clear() {
        this.known.clear();
        this.highlight.clear();
        this.collectionsByTab.clear();
        this.allCollections.clear();
    }

    public boolean willHighlight(RecipeDisplayId id) {
        return id != null && this.highlight.contains(id);
    }

    public void removeHighlight(RecipeDisplayId id) {
        if (id != null) this.highlight.remove(id);
    }

    public void addHighlight(RecipeDisplayId id) {
        if (id != null) this.highlight.add(id);
    }

    /** Horizon: number of known recipe displays (probe/test accessor). */
    public int horizon$knownCount() {
        return this.known.size();
    }

    /** Horizon: the known entry with the lowest display id, or null when empty (deterministic "first"). */
    public RecipeDisplayEntry horizon$firstEntry() {
        RecipeDisplayEntry best = null;
        int bestId = Integer.MAX_VALUE;
        for (RecipeDisplayEntry entry : this.known.values()) {
            if (entry == null) continue;
            RecipeDisplayId id = entry.id();
            int index = id == null ? 0 : id.index();
            if (best == null || index < bestId) {
                best = entry;
                bestId = index;
            }
        }
        return best;
    }

    /** Horizon: all known entries ordered by display id (probe/test accessor). */
    public List<RecipeDisplayEntry> horizon$knownEntries() {
        List<RecipeDisplayEntry> entries = new ArrayList<>();
        for (RecipeDisplayEntry entry : this.known.values()) if (entry != null) entries.add(entry);
        entries.sort((a, b) -> {
            RecipeDisplayId ia = a.id();
            RecipeDisplayId ib = b.id();
            return Integer.compare(ia == null ? 0 : ia.index(), ib == null ? 0 : ib.index());
        });
        return entries;
    }

    /** Horizon: lookup one known entry by its display id. */
    public RecipeDisplayEntry horizon$findEntry(RecipeDisplayId id) {
        return id == null ? null : this.known.get(id);
    }

    public void rebuildCollections() {
        this.allCollections.clear();
        this.collectionsByTab.clear();
        List<RecipeDisplayEntry> entries = this.horizon$knownEntries();
        Map<ExtendedRecipeBookCategory, List<RecipeDisplayEntry>> grouped = new LinkedHashMap<>();
        for (RecipeDisplayEntry entry : entries) {
            if (entry == null) continue;
            ExtendedRecipeBookCategory category = entry.category();
            if (category == null) continue;
            grouped.computeIfAbsent(category, k -> new ArrayList<>()).add(entry);
        }
        for (Map.Entry<ExtendedRecipeBookCategory, List<RecipeDisplayEntry>> group : grouped.entrySet()) {
            RecipeCollection collection = new RecipeCollection(group.getValue());
            this.allCollections.add(collection);
            List<RecipeCollection> list = new ArrayList<>();
            list.add(collection);
            this.collectionsByTab.put(group.getKey(), list);
        }
    }

    private void horizon$ensureCollections() {
        if (this.allCollections.isEmpty() && !this.known.isEmpty()) this.rebuildCollections();
    }

    /** Legacy facade API: all known entries ordered by display id (same order as before collection grouping). */
    public List<RecipeDisplayEntry> getCollections() {
        this.horizon$ensureCollections();
        return this.horizon$knownEntries();
    }

    /** Legacy facade API: the entries in one category (null / search / unknown category returns all entries). */
    public List<RecipeDisplayEntry> getCollection(ExtendedRecipeBookCategory category) {
        this.horizon$ensureCollections();
        if (category == null || category instanceof SearchRecipeBookCategory) return this.horizon$knownEntries();
        List<RecipeCollection> list = this.collectionsByTab.get(category);
        if (list == null) return this.horizon$knownEntries();
        List<RecipeDisplayEntry> out = new ArrayList<>();
        for (RecipeCollection collection : list) {
            if (collection != null) out.addAll(collection.getRecipes());
        }
        return out;
    }

    /** Overload for callers holding a facade {@code RecipeBookCategory}. */
    public List<RecipeDisplayEntry> getCollection(RecipeBookCategory category) {
        return this.getCollection((ExtendedRecipeBookCategory) category);
    }

    /** Overload for untyped/legacy callers. */
    public List<RecipeDisplayEntry> getCollection(Object category) {
        this.horizon$ensureCollections();
        if (category instanceof ExtendedRecipeBookCategory extended) return this.getCollection(extended);
        return this.horizon$knownEntries();
    }

    /** Vanilla-shaped collection API: every category's {@link RecipeCollection}s. */
    public List<RecipeCollection> getRecipeCollections() {
        this.horizon$ensureCollections();
        return this.allCollections;
    }

    /** The collections for one category (null or search returns all collections). */
    public List<RecipeCollection> getRecipeCollection(ExtendedRecipeBookCategory category) {
        this.horizon$ensureCollections();
        if (category == null || category instanceof SearchRecipeBookCategory) return this.allCollections;
        List<RecipeCollection> list = this.collectionsByTab.get(category);
        return list != null ? list : List.of();
    }

    public List<RecipeCollection> getRecipeCollection(RecipeBookCategory category) {
        return this.getRecipeCollection((ExtendedRecipeBookCategory) category);
    }

    /** Probes: the category map backing the grouped collections. */
    public Map<ExtendedRecipeBookCategory, List<RecipeCollection>> horizon$collectionsByTab() {
        this.horizon$ensureCollections();
        return this.collectionsByTab;
    }
}
