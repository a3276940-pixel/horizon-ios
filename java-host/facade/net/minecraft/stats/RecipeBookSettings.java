package net.minecraft.stats;

import java.util.Arrays;
import java.util.Locale;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.inventory.RecipeBookType;

/**
 * FACADE RecipeBookSettings: per-recipe-book open/filtering flags for the four book types
 * (CRAFTING, FURNACE, BLAST_FURNACE, SMOKER), indexed by {@link RecipeBookType#ordinal()}.
 */
public class RecipeBookSettings {
    private static final int TYPE_COUNT = RecipeBookType.values().length;
    public static final RecipeBookSettings DEFAULT = new RecipeBookSettings();
    private final boolean[] open = new boolean[TYPE_COUNT];
    private final boolean[] filtering = new boolean[TYPE_COUNT];

    public RecipeBookSettings() {
    }

    public RecipeBookSettings(RecipeBookSettings other) {
        if (other != null) this.replaceFrom(other);
    }

    private static int horizon$index(RecipeBookType type) {
        if (type == null) return -1;
        int ordinal = type.ordinal();
        return ordinal >= 0 && ordinal < TYPE_COUNT ? ordinal : -1;
    }

    public boolean isOpen(RecipeBookType type) {
        int i = horizon$index(type);
        return i >= 0 && this.open[i];
    }

    public void setOpen(RecipeBookType type, boolean open) {
        int i = horizon$index(type);
        if (i >= 0) this.open[i] = open;
    }

    public boolean isFiltering(RecipeBookType type) {
        int i = horizon$index(type);
        return i >= 0 && this.filtering[i];
    }

    public void setFiltering(RecipeBookType type, boolean filtering) {
        int i = horizon$index(type);
        if (i >= 0) this.filtering[i] = filtering;
    }

    public void set(RecipeBookType type, boolean open, boolean filtering) {
        this.setOpen(type, open);
        this.setFiltering(type, filtering);
    }

    public RecipeBookSettings copy() {
        return new RecipeBookSettings(this);
    }

    public void replaceFrom(RecipeBookSettings other) {
        if (other == null || other == this) return;
        System.arraycopy(other.open, 0, this.open, 0, TYPE_COUNT);
        System.arraycopy(other.filtering, 0, this.filtering, 0, TYPE_COUNT);
    }

    private static String horizon$key(RecipeBookType type) {
        return type == null ? "" : type.name().toLowerCase(Locale.ROOT);
    }

    @Override
    public boolean equals(Object other) {
        if (this == other) return true;
        if (!(other instanceof RecipeBookSettings settings)) return false;
        return Arrays.equals(this.open, settings.open) && Arrays.equals(this.filtering, settings.filtering);
    }

    @Override
    public int hashCode() {
        return 31 * Arrays.hashCode(this.open) + Arrays.hashCode(this.filtering);
    }

    public void write(CompoundTag tag) {
        if (tag == null) return;
        for (RecipeBookType type : RecipeBookType.values()) {
            if (type == null) continue;
            CompoundTag sub = new CompoundTag();
            sub.putBoolean("isGuiOpen", this.isOpen(type));
            sub.putBoolean("isFiltering", this.isFiltering(type));
            tag.put(horizon$key(type), sub);
        }
        // Legacy flat CRAFTING keys, also accepted by read().
        tag.putBoolean("isGuiOpen", this.isOpen(RecipeBookType.CRAFTING));
        tag.putBoolean("isFiltering", this.isFiltering(RecipeBookType.CRAFTING));
    }

    public static RecipeBookSettings read(CompoundTag tag) {
        RecipeBookSettings settings = new RecipeBookSettings();
        if (tag == null) return settings;
        for (RecipeBookType type : RecipeBookType.values()) {
            if (type == null) continue;
            String key = horizon$key(type);
            boolean read = false;
            if (tag.contains(key)) {
                CompoundTag sub = tag.getCompoundOrEmpty(key);
                if (sub != null && !sub.isEmpty()) {
                    settings.setOpen(type, sub.getBooleanOr("isGuiOpen", false));
                    settings.setFiltering(type, sub.getBooleanOr("isFiltering", false));
                    read = true;
                }
            }
            if (!read && type == RecipeBookType.CRAFTING && (tag.contains("isGuiOpen") || tag.contains("isFiltering"))) {
                settings.setOpen(type, tag.getBooleanOr("isGuiOpen", false));
                settings.setFiltering(type, tag.getBooleanOr("isFiltering", false));
            }
        }
        return settings;
    }
}
