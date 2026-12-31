package net.minecraft.world.item;

import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Objects;
import java.util.function.Supplier;
import net.minecraft.core.HolderLookup;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.flag.FeatureFlagSet;

/**
 * FACADE CreativeModeTab: the real creative tab model (vanilla 1.21.5 shape): display name, icon,
 * row/column/type, flags, display-items generator and the built item lists. Content comes from
 * {@link dev.horizon.facade.HorizonCreativeTabs} (fed by Horizon or the synthetic fallback), but
 * mods can also register their own tabs through the vanilla {@link #builder} API.
 */
public class CreativeModeTab {
    public static final int MAX_COLUMNS = 9;
    public static final ResourceLocation DEFAULT_BACKGROUND =
        ResourceLocation.withDefaultNamespace("textures/gui/container/creative_inventory/tab_items.png");

    private Component displayName = Component.empty();
    private Supplier<ItemStack> iconGenerator = () -> ItemStack.EMPTY;
    private DisplayItemsGenerator displayItemsGenerator = (parameters, output) -> {};
    private boolean alignedRight;
    private boolean canScroll = true;
    private boolean showTitle = true;
    private ResourceLocation backgroundTexture = DEFAULT_BACKGROUND;
    private Type type = Type.CATEGORY;
    private int row;
    private int column;
    private final List<ItemStack> displayItems = new ArrayList<>();
    private final List<ItemStack> displayItemsSearchTab = new ArrayList<>();
    private ItemDisplayParameters itemDisplayParameters;
    private boolean hasPermissions;

    public CreativeModeTab(Builder builder) {
        this.displayName = builder.displayName;
        this.iconGenerator = builder.iconGenerator;
        this.displayItemsGenerator = builder.displayItemsGenerator;
        this.alignedRight = builder.alignedRight;
        this.canScroll = builder.canScroll;
        this.showTitle = builder.showTitle;
        this.backgroundTexture = builder.backgroundTexture;
        this.type = builder.type;
        this.row = builder.row;
        this.column = builder.column;
    }

    public static Builder builder(Row row, int column) {
        return new Builder(row, column);
    }

    public Component getDisplayName() {
        return this.displayName;
    }

    public ItemStack getIconItem() {
        try {
            Supplier<ItemStack> supplier = this.iconGenerator;
            ItemStack stack = supplier == null ? null : supplier.get();
            return stack == null ? ItemStack.EMPTY : stack;
        } catch (Throwable ignored) {
            return ItemStack.EMPTY;
        }
    }

    public ResourceLocation getBackgroundTexture() {
        return this.backgroundTexture == null ? DEFAULT_BACKGROUND : this.backgroundTexture;
    }

    public boolean showTitle() {
        return this.showTitle;
    }

    public boolean canScroll() {
        return this.canScroll;
    }

    public int column() {
        return this.column;
    }

    public int row() {
        return this.row;
    }

    public int getColumn() {
        return this.column;
    }

    public int getRow() {
        return this.row;
    }

    public boolean hasAnyItems() {
        return !this.displayItems.isEmpty();
    }

    public boolean shouldDisplay() {
        return this.type == Type.CATEGORY ? this.hasAnyItems() : true;
    }

    public boolean isAlignedRight() {
        return this.alignedRight;
    }

    public Type getType() {
        return this.type == null ? Type.CATEGORY : this.type;
    }

    public ItemDisplayParameters getItemDisplayParameters() {
        return this.itemDisplayParameters;
    }

    public boolean hasPermissions() {
        return this.hasPermissions;
    }

    public void buildContents(ItemDisplayParameters parameters) {
        if (parameters == null) {
            parameters = new ItemDisplayParameters(null, this.hasPermissions, null);
        }
        this.itemDisplayParameters = parameters;
        this.hasPermissions = parameters.hasPermissions();
        this.displayItems.clear();
        this.displayItemsSearchTab.clear();
        DisplayItemsGenerator generator = this.displayItemsGenerator;
        if (generator == null) return;
        Output output = new HorizonOutput(this);
        try {
            generator.accept(parameters, output);
        } catch (Throwable ignored) {
            // never let a tab's generator crash a mod's buildContents call
        }
    }

    /** Output sink used by {@link #buildContents} and mods. */
    public void horizon$acceptOutputItem(ItemStack stack, TabVisibility visibility) {
        if (stack == null || stack.isEmpty()) return;
        if (visibility != TabVisibility.SEARCH_TAB_ONLY) {
            this.displayItems.add(stack);
        }
        if (visibility != TabVisibility.PARENT_TAB_ONLY) {
            this.displayItemsSearchTab.add(stack);
        }
    }

    /** Named {@link Output} implementation for {@link #buildContents}; public so it is reachable across packages. */
    public static final class HorizonOutput implements Output {
        private final CreativeModeTab tab;

        public HorizonOutput(CreativeModeTab tab) {
            this.tab = tab;
        }

        @Override
        public void accept(ItemStack stack, TabVisibility visibility) {
            this.tab.horizon$acceptOutputItem(stack, visibility);
        }

        @Override
        public void acceptAll(Collection<ItemStack> stacks, TabVisibility visibility) {
            if (stacks == null || stacks.isEmpty()) return;
            for (ItemStack stack : stacks) {
                this.accept(stack, visibility);
            }
        }

        @Override
        public void acceptAll(Collection<ItemStack> stacks) {
            this.acceptAll(stacks, TabVisibility.PARENT_AND_SEARCH_TABS);
        }
    }

    public Collection<ItemStack> getDisplayItems() {
        return this.displayItems;
    }

    public Collection<ItemStack> getSearchTabDisplayItems() {
        return this.displayItemsSearchTab;
    }

    public boolean contains(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return false;
        for (ItemStack item : this.displayItems) {
            if (item != null && ItemStack.isSameItemSameComponents(item, stack)) return true;
        }
        for (ItemStack item : this.displayItemsSearchTab) {
            if (item != null && ItemStack.isSameItemSameComponents(item, stack)) return true;
        }
        return false;
    }

    // ---- Horizon-only helpers (feed/render support) ----

    /** Appends search-tab items that are not already present (used for the search tab's union fallback). */
    public void horizon$appendDisplayItems(Collection<ItemStack> stacks) {
        if (stacks == null) return;
        for (ItemStack stack : stacks) {
            if (stack == null || stack.isEmpty()) continue;
            boolean found = false;
            for (ItemStack existing : this.displayItems) {
                if (existing != null && ItemStack.isSameItemSameComponents(existing, stack)) {
                    found = true;
                    break;
                }
            }
            if (found) continue;
            this.displayItems.add(stack);
            this.displayItemsSearchTab.add(stack);
        }
    }

    public void horizon$setDisplayName(Component name) {
        if (name != null) this.displayName = name;
    }

    public void horizon$setIcon(Supplier<ItemStack> icon) {
        if (icon != null) this.iconGenerator = icon;
    }

    public void horizon$setRow(int row) {
        this.row = row;
    }

    public void horizon$setColumn(int column) {
        this.column = column;
    }

    public void horizon$setType(Type type) {
        if (type != null) this.type = type;
    }

    public void horizon$setAlignedRight(boolean alignedRight) {
        this.alignedRight = alignedRight;
    }

    public void horizon$setShowTitle(boolean showTitle) {
        this.showTitle = showTitle;
    }

    public void horizon$setCanScroll(boolean canScroll) {
        this.canScroll = canScroll;
    }

    public void horizon$setBackgroundTexture(ResourceLocation texture) {
        if (texture != null) this.backgroundTexture = texture;
    }

    public enum Row {
        TOP,
        BOTTOM
    }

    public enum Type {
        CATEGORY,
        INVENTORY,
        HOTBAR,
        SEARCH
    }

    public enum TabVisibility {
        PARENT_AND_SEARCH_TABS,
        PARENT_TAB_ONLY,
        SEARCH_TAB_ONLY
    }

    public interface DisplayItemsGenerator {
        void accept(ItemDisplayParameters parameters, Output output);
    }

    public interface Output {
        void accept(ItemStack stack, TabVisibility visibility);

        default void accept(ItemStack stack) {
            this.accept(stack, TabVisibility.PARENT_AND_SEARCH_TABS);
        }

        void acceptAll(Collection<ItemStack> stacks, TabVisibility visibility);

        default void acceptAll(Collection<ItemStack> stacks) {
            this.acceptAll(stacks, TabVisibility.PARENT_AND_SEARCH_TABS);
        }
    }

    public record ItemDisplayParameters(FeatureFlagSet enabledFeatures, boolean hasPermissions,
                                        HolderLookup.Provider holders) {
        public boolean needsUpdate(FeatureFlagSet enabledFeatures, boolean hasPermissions, HolderLookup.Provider holders) {
            return this.hasPermissions != hasPermissions
                || !Objects.equals(this.enabledFeatures, enabledFeatures)
                || this.holders != holders;
        }
    }

    public static final class Builder {
        Component displayName = Component.empty();
        Supplier<ItemStack> iconGenerator = () -> ItemStack.EMPTY;
        DisplayItemsGenerator displayItemsGenerator = (parameters, output) -> {};
        boolean alignedRight;
        boolean canScroll = true;
        boolean showTitle = true;
        ResourceLocation backgroundTexture = DEFAULT_BACKGROUND;
        Type type = Type.CATEGORY;
        final int row;
        final int column;

        public Builder(Row row, int column) {
            this.row = row == Row.BOTTOM ? 1 : 0;
            this.column = Math.max(0, Math.min(MAX_COLUMNS - 1, column));
        }

        public Builder title(Component title) {
            if (title != null) this.displayName = title;
            return this;
        }

        public Builder icon(Supplier<ItemStack> icon) {
            if (icon != null) this.iconGenerator = icon;
            return this;
        }

        public Builder icon(ItemStack stack) {
            ItemStack copy = stack == null ? ItemStack.EMPTY : stack;
            this.iconGenerator = () -> copy;
            return this;
        }

        public Builder displayItems(DisplayItemsGenerator generator) {
            if (generator != null) this.displayItemsGenerator = generator;
            return this;
        }

        public Builder alignedRight() {
            this.alignedRight = true;
            return this;
        }

        public Builder hideTitle() {
            this.showTitle = false;
            return this;
        }

        public Builder noScrollBar() {
            this.canScroll = false;
            return this;
        }

        public Builder type(Type type) {
            if (type != null) this.type = type;
            return this;
        }

        public Builder backgroundTexture(ResourceLocation texture) {
            if (texture != null) this.backgroundTexture = texture;
            return this;
        }

        public CreativeModeTab build() {
            return new CreativeModeTab(this);
        }
    }
}
