package net.minecraft.client.gui.screens.recipebook;

import dev.horizon.facade.Outbox;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import net.minecraft.client.ClientRecipeBook;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.network.protocol.game.ServerboundRecipeBookChangeSettingsPacket;
import net.minecraft.network.protocol.game.ServerboundRecipeBookSeenRecipePacket;
import net.minecraft.stats.RecipeBook;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.inventory.AbstractCraftingMenu;
import net.minecraft.world.inventory.RecipeBookMenu;
import net.minecraft.world.inventory.RecipeBookType;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.ExtendedRecipeBookCategory;
import net.minecraft.world.item.crafting.RecipeBookCategories;
import net.minecraft.world.item.crafting.RecipeBookCategory;
import net.minecraft.world.item.crafting.SearchRecipeBookCategory;
import net.minecraft.world.item.crafting.display.FurnaceRecipeDisplay;
import net.minecraft.world.item.crafting.display.RecipeDisplay;
import net.minecraft.world.item.crafting.display.RecipeDisplayEntry;
import net.minecraft.world.item.crafting.display.RecipeDisplayId;
import net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay;
import net.minecraft.world.item.crafting.display.ShapelessCraftingRecipeDisplay;
import net.minecraft.world.item.crafting.display.SlotDisplay;
import net.minecraft.world.item.crafting.display.SlotDisplayContext;
import net.minecraft.world.item.crafting.display.SmithingRecipeDisplay;
import net.minecraft.world.item.crafting.display.StonecutterRecipeDisplay;

/**
 * FACADE RecipeBookComponent: the recipe book panel. ItemScroller's mixins only mark the class and access the
 * {@code ghostSlots} (field_52843) and {@code lastRecipe} (field_53832) fields through accessors, while
 * AbstractRecipeBookScreen drives init/tick/render/visibility. The facade keeps those fields and methods safe
 * and provides the recipe list (5x4 paged, 20 entries per page, scroll wheel and page buttons), category filtering,
 * ghost recipe placement and the vanilla click routing (PlaceRecipe + SeenRecipe packets).
 */
public class RecipeBookComponent<T extends RecipeBookMenu> {
    public static final int GRID_COLS = 5;
    public static final int GRID_ROWS = 4;
    public static final int ITEMS_PER_PAGE = GRID_COLS * GRID_ROWS;
    public static final int CELL_SIZE = 20;
    public static final int GRID_PADDING = 4;
    public static final int PAGE_BAR_HEIGHT = 12;
    public static final int PAGE_BUTTON_WIDTH = 12;
    public static final int PAGE_BUTTON_HEIGHT = 10;
    public static final int PANEL_WIDTH = GRID_COLS * CELL_SIZE + GRID_PADDING * 2;
    public static final int PANEL_HEIGHT = GRID_ROWS * CELL_SIZE + GRID_PADDING * 2 + PAGE_BAR_HEIGHT;

    private GhostSlots ghostSlots = new GhostSlots();
    private RecipeDisplayId lastRecipe;
    private RecipeBookMenu menu;
    private Minecraft minecraft;
    private int width;
    private int height;
    private boolean visible;
    private boolean widthTooNarrow;
    public int xOffset;
    public int yOffset;
    private List<Slot> horizon$fallbackSlots;
    private ClientRecipeBook horizon$bookOverride;
    private final RecipeBookPage recipeBookPage = new RecipeBookPage();
    private int page;
    private int totalPages;
    private ExtendedRecipeBookCategory selectedCategory;

    public RecipeBookComponent() {
    }

    public RecipeBookComponent(RecipeBookMenu menu, List<?> tabInfos) {
        this.menu = menu;
    }

    public RecipeBookComponent(RecipeBookMenu menu) {
        this(menu, List.of());
    }

    public void init(int width, int height, Minecraft minecraft, boolean widthTooNarrow) {
        this.width = width;
        this.height = height;
        this.minecraft = minecraft;
        this.widthTooNarrow = widthTooNarrow;
        RecipeBook book = this.horizon$playerBook();
        if (book != null && this.menu != null) {
            this.visible = book.isOpen(this.menu.getRecipeBookType());
        }
        this.horizon$syncPage(false);
    }

    public void tick() {
        if (this.ghostSlots != null) this.ghostSlots.tick();
        this.recipeBookPage.tick();
    }

    public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        if (!this.visible || g == null) return;
        this.horizon$syncPage(false);
        g.fill(this.xOffset, this.yOffset, this.xOffset + PANEL_WIDTH, this.yOffset + PANEL_HEIGHT, 0xD0C6C6C6);
        g.renderOutline(this.xOffset, this.yOffset, PANEL_WIDTH, PANEL_HEIGHT, 0xFF373737);
        this.horizon$renderPageButtons(g);
        List<RecipeDisplayEntry> entries = this.recipeBookPage.getPageEntries();
        int limit = Math.min(entries.size(), ITEMS_PER_PAGE);
        ContextMap context = SlotDisplayContext.fromLevel(this.horizon$level());
        for (int i = 0; i < limit; i++) {
            RecipeDisplayEntry entry = entries.get(i);
            if (entry == null) continue;
            List<ItemStack> results = entry.resultItems(context);
            ItemStack stack = results == null || results.isEmpty() ? ItemStack.EMPTY : results.get(0);
            int cx = this.horizon$cellX(i);
            int cy = this.horizon$cellY(i);
            g.fill(cx, cy, cx + CELL_SIZE, cy + CELL_SIZE, 0x40FFFFFF);
            if (stack != null && !stack.isEmpty()) {
                g.renderItem(stack, cx + (CELL_SIZE - 16) / 2, cy + (CELL_SIZE - 16) / 2);
            }
            if (this.lastRecipe != null && this.lastRecipe.equals(entry.id())) {
                g.renderOutline(cx, cy, CELL_SIZE, CELL_SIZE, 0xFFFFFFFF);
            }
        }
        AbstractContainerScreen<?> screen = this.horizon$containerScreen();
        if (screen != null) this.ghostSlots.horizon$setOffset(screen.horizon$leftPos(), screen.horizon$topPos());
        this.ghostSlots.render(g, this.horizon$minecraft());
    }

    private void horizon$renderPageButtons(GuiGraphics g) {
        if (g == null) return;
        int by = this.horizon$pageButtonY();
        int bx = this.horizon$prevButtonX();
        int nx = this.horizon$nextButtonX();
        boolean prevEnabled = this.totalPages > 1 && this.page > 0;
        boolean nextEnabled = this.totalPages > 1 && this.page + 1 < this.totalPages;
        g.fill(bx, by, bx + PAGE_BUTTON_WIDTH, by + PAGE_BUTTON_HEIGHT, prevEnabled ? 0xFF8B8B8B : 0xFF5A5A5A);
        g.renderOutline(bx, by, PAGE_BUTTON_WIDTH, PAGE_BUTTON_HEIGHT, 0xFF373737);
        g.fill(bx + 4, by + 3, bx + 5, by + PAGE_BUTTON_HEIGHT - 3, prevEnabled ? 0xFFFFFFFF : 0xFFB0B0B0);
        g.fill(nx, by, nx + PAGE_BUTTON_WIDTH, by + PAGE_BUTTON_HEIGHT, nextEnabled ? 0xFF8B8B8B : 0xFF5A5A5A);
        g.renderOutline(nx, by, PAGE_BUTTON_WIDTH, PAGE_BUTTON_HEIGHT, 0xFF373737);
        g.fill(nx + PAGE_BUTTON_WIDTH - 5, by + 3, nx + PAGE_BUTTON_WIDTH - 4, by + PAGE_BUTTON_HEIGHT - 3, nextEnabled ? 0xFFFFFFFF : 0xFFB0B0B0);
    }

    /** Horizon: top-left of recipe-list cell index (0..19) in screen coordinates. */
    public int horizon$cellX(int index) {
        return this.xOffset + GRID_PADDING + (index % GRID_COLS) * CELL_SIZE;
    }

    public int horizon$cellY(int index) {
        return this.yOffset + GRID_PADDING + (index / GRID_COLS) * CELL_SIZE;
    }

    public int horizon$prevButtonX() {
        return this.xOffset + GRID_PADDING;
    }

    public int horizon$nextButtonX() {
        return this.xOffset + PANEL_WIDTH - GRID_PADDING - PAGE_BUTTON_WIDTH;
    }

    public int horizon$pageButtonY() {
        return this.yOffset + PANEL_HEIGHT - PAGE_BAR_HEIGHT + 1;
    }

    public void renderTooltip(GuiGraphics g, int mouseX, int mouseY, Slot slot) {
        this.ghostSlots.renderTooltip(g, this.horizon$minecraft(), mouseX, mouseY, slot);
    }

    public void setVisible(boolean visible) {
        this.visible = visible;
        RecipeBook book = this.horizon$playerBook();
        if (book != null && this.menu != null) {
            book.setOpen(this.menu.getRecipeBookType(), visible);
        }
    }

    public boolean isVisible() {
        return this.visible;
    }

    /** Horizon probe helper: flips visibility without touching the joined player's recipe book settings. */
    public void horizon$setVisibleInternal(boolean visible) {
        this.visible = visible;
    }

    public boolean isOpen() {
        RecipeBook book = this.horizon$playerBook();
        if (book != null && this.menu != null) return book.isOpen(this.menu.getRecipeBookType());
        return this.visible;
    }

    public boolean isFiltering() {
        RecipeBook book = this.horizon$playerBook();
        if (book != null && this.menu != null) return book.isFiltering(this.menu.getRecipeBookType());
        return false;
    }

    public void toggleVisibility() {
        this.setVisible(!this.visible);
        this.sendUpdateSettings();
    }

    public void sendUpdateSettings() {
        if (this.menu == null) return;
        Minecraft mc = this.horizon$minecraft();
        if (mc == null || mc.getConnection() == null) return;
        RecipeBookType type = this.menu.getRecipeBookType();
        if (type == null) type = RecipeBookType.CRAFTING;
        mc.getConnection().send(new ServerboundRecipeBookChangeSettingsPacket(type, this.isOpen(), this.isFiltering()));
    }

    public void clear() {
        if (this.ghostSlots != null) this.ghostSlots.clear();
        this.lastRecipe = null;
    }

    public GhostSlots getGhostSlots() {
        return this.ghostSlots;
    }

    public RecipeDisplayId getLastRecipe() {
        return this.lastRecipe;
    }

    public void setLastRecipe(RecipeDisplayId lastRecipe) {
        this.lastRecipe = lastRecipe;
    }

    public RecipeBookMenu getMenu() {
        return this.menu;
    }

    public int getXOffset() {
        return this.xOffset;
    }

    public int getYOffset() {
        return this.yOffset;
    }

    public List<?> children() {
        return List.of();
    }

    // ---- paging / categories ----

    public int getPage() {
        if (this.horizon$clientRecipeBook() != null) this.horizon$syncPage(false);
        return this.page;
    }

    public int getTotalPages() {
        if (this.horizon$clientRecipeBook() != null) this.horizon$syncPage(false);
        return this.totalPages;
    }

    public void setPage(int page) {
        this.horizon$syncPage(false);
        this.recipeBookPage.setPage(page);
        this.page = this.recipeBookPage.getCurrentPage();
        this.totalPages = this.recipeBookPage.getTotalPages();
    }

    public void horizon$setPage(int page) {
        this.setPage(page);
    }

    public boolean nextPage() {
        this.horizon$syncPage(false);
        boolean changed = this.recipeBookPage.nextPage();
        this.page = this.recipeBookPage.getCurrentPage();
        this.totalPages = this.recipeBookPage.getTotalPages();
        return changed;
    }

    public boolean previousPage() {
        this.horizon$syncPage(false);
        boolean changed = this.recipeBookPage.previousPage();
        this.page = this.recipeBookPage.getCurrentPage();
        this.totalPages = this.recipeBookPage.getTotalPages();
        return changed;
    }

    /** Horizon probe/ItemScroller helper: replace the client book used by this component. */
    public void horizon$setRecipeBook(ClientRecipeBook book) {
        this.horizon$bookOverride = book;
        this.horizon$syncPage(true);
    }

    public ExtendedRecipeBookCategory getSelectedCategory() {
        return this.selectedCategory;
    }

    public void setSelectedCategory(ExtendedRecipeBookCategory category) {
        this.selectedCategory = category;
        this.horizon$syncPage(true);
    }

    public void horizon$setCategory(ExtendedRecipeBookCategory category) {
        this.setSelectedCategory(category);
    }

    /** The categories of this menu's recipe book type (null menu -> crafting categories). */
    public List<RecipeBookCategory> getTabCategories() {
        RecipeBookType type = this.menu != null ? this.menu.getRecipeBookType() : null;
        if (type == null) type = RecipeBookType.CRAFTING;
        return RecipeBookCategories.getCategories(type);
    }

    /** The entries shown on the current page (after category filtering). */
    public List<RecipeDisplayEntry> horizon$pageEntries() {
        this.horizon$syncPage(false);
        return this.recipeBookPage.getPageEntries();
    }

    /** All filtered entries, ordered by display id. */
    public List<RecipeDisplayEntry> horizon$allVisibleEntries() {
        List<RecipeDisplayEntry> visible = this.horizon$syncPage(false);
        return new ArrayList<>(visible);
    }

    private List<RecipeDisplayEntry> horizon$syncPage(boolean resetPage) {
        ClientRecipeBook book = this.horizon$clientRecipeBook();
        List<RecipeDisplayEntry> visible = new ArrayList<>();
        if (book != null) {
            for (RecipeDisplayEntry entry : book.horizon$knownEntries()) {
                if (entry != null && this.horizon$matchesCategory(entry)) visible.add(entry);
            }
        }
        this.recipeBookPage.updateCollections(visible, resetPage);
        this.totalPages = this.recipeBookPage.getTotalPages();
        this.page = this.recipeBookPage.getCurrentPage();
        return visible;
    }

    private boolean horizon$matchesCategory(RecipeDisplayEntry entry) {
        ExtendedRecipeBookCategory selected = this.selectedCategory;
        if (selected == null || selected instanceof SearchRecipeBookCategory) return true;
        Object category = entry.category();
        if (category == null) return false;
        return Objects.equals(selected, category);
    }

    // ---- input ----

    public boolean mouseScrolled(double mouseX, double mouseY, double scrollX, double scrollY) {
        if (!this.visible || scrollY == 0.0) return false;
        this.horizon$syncPage(false);
        boolean changed = this.recipeBookPage.mouseScrolled(scrollY);
        this.page = this.recipeBookPage.getCurrentPage();
        this.totalPages = this.recipeBookPage.getTotalPages();
        return changed;
    }

    public boolean mouseClicked(double mouseX, double mouseY, int button) {
        if (!this.visible || button != 0) return false;
        this.horizon$syncPage(false);
        if (this.horizon$clickPageButtons(mouseX, mouseY)) return true;
        List<RecipeDisplayEntry> entries = this.recipeBookPage.getPageEntries();
        int limit = Math.min(entries.size(), ITEMS_PER_PAGE);
        for (int i = 0; i < limit; i++) {
            int cx = this.horizon$cellX(i);
            int cy = this.horizon$cellY(i);
            if (mouseX < cx || mouseX >= cx + CELL_SIZE || mouseY < cy || mouseY >= cy + CELL_SIZE) continue;
            RecipeDisplayEntry entry = entries.get(i);
            if (entry != null && entry.id() != null) {
                return this.horizon$clickRecipe(entry.id(), Screen.hasShiftDown());
            }
        }
        return false;
    }

    private boolean horizon$clickPageButtons(double mouseX, double mouseY) {
        int by = this.horizon$pageButtonY();
        int bx = this.horizon$prevButtonX();
        if (mouseX >= bx && mouseX < bx + PAGE_BUTTON_WIDTH && mouseY >= by && mouseY < by + PAGE_BUTTON_HEIGHT) {
            if (this.totalPages > 1) {
                this.previousPage();
                return true;
            }
            return false;
        }
        int nx = this.horizon$nextButtonX();
        if (mouseX >= nx && mouseX < nx + PAGE_BUTTON_WIDTH && mouseY >= by && mouseY < by + PAGE_BUTTON_HEIGHT) {
            if (this.totalPages > 1) {
                this.nextPage();
                return true;
            }
            return false;
        }
        return false;
    }

    /** Horizon: activate a recipe from the list (ghost display plus PlaceRecipe and SeenRecipe packets). */
    public boolean horizon$clickRecipe(RecipeDisplayId id, boolean placeAll) {
        if (id == null) return false;
        ClientRecipeBook book = this.horizon$clientRecipeBook();
        RecipeDisplayEntry entry = book != null ? book.horizon$findEntry(id) : null;
        if (entry == null) return false;
        this.lastRecipe = id;
        this.fillGhostRecipe(entry.display());
        this.lastRecipe = id;
        if (book != null) book.addHighlight(id);
        Minecraft mc = this.horizon$minecraft();
        if (mc != null && mc.gameMode != null && this.menu != null) {
            mc.gameMode.handlePlaceRecipe(this.menu.containerId, id, placeAll);
        }
        this.horizon$sendSeenRecipe(id);
        return true;
    }

    /** Horizon probe/click routing: sends ServerboundRecipeBookSeenRecipePacket for a display id (Outbox op 8). */
    public void horizon$sendSeenRecipe(RecipeDisplayId id) {
        if (id == null) return;
        Minecraft mc = this.horizon$minecraft();
        if (mc != null && mc.getConnection() != null) {
            mc.getConnection().send(new ServerboundRecipeBookSeenRecipePacket(id));
        } else {
            Outbox.send(new ServerboundRecipeBookSeenRecipePacket(id));
        }
    }

    public void horizon$sendSeenRecipe(int displayId) {
        this.horizon$sendSeenRecipe(new RecipeDisplayId(displayId));
    }

    public void recipesUpdated() {
        ClientRecipeBook book = this.horizon$clientRecipeBook();
        if (book != null) book.rebuildCollections();
        this.horizon$syncPage(true);
    }

    /** Clicking a slot clears the ghost overlay and the last placed recipe (vanilla-ish). */
    public void slotClicked(Slot slot) {
        if (slot == null) return;
        if (this.ghostSlots != null) this.ghostSlots.clear();
        this.lastRecipe = null;
    }

    protected boolean isCraftingSlot(Slot slot) {
        return false;
    }

    protected void fillGhostRecipe(GhostSlots ghostSlots, RecipeDisplay display, ContextMap context) {
        if (ghostSlots == null || display == null) return;
        ContextMap ctx = context != null ? context : SlotDisplayContext.fromLevel(this.horizon$level());
        if (display instanceof ShapedCraftingRecipeDisplay shaped) {
            this.horizon$fillShapedGhostRecipe(ghostSlots, shaped, ctx);
        } else if (display instanceof ShapelessCraftingRecipeDisplay shapeless) {
            List<SlotDisplay> inputs = shapeless.ingredients() == null ? List.of() : shapeless.ingredients();
            this.horizon$setSequentialGhost(ghostSlots, inputs, this.horizon$inputSlots(display, inputs.size()), ctx);
        } else if (display instanceof FurnaceRecipeDisplay furnace) {
            List<SlotDisplay> inputs = new ArrayList<>();
            inputs.add(furnace.ingredient());
            if (!horizon$isEmptyDisplay(furnace.fuel())) inputs.add(furnace.fuel());
            this.horizon$setSequentialGhost(ghostSlots, inputs, this.horizon$inputSlots(display, inputs.size()), ctx);
        } else if (display instanceof StonecutterRecipeDisplay stonecutter) {
            List<SlotDisplay> inputs = new ArrayList<>();
            inputs.add(stonecutter.input());
            this.horizon$setSequentialGhost(ghostSlots, inputs, this.horizon$inputSlots(display, 1), ctx);
        } else if (display instanceof SmithingRecipeDisplay smithing) {
            List<SlotDisplay> inputs = new ArrayList<>();
            inputs.add(smithing.template());
            inputs.add(smithing.base());
            inputs.add(smithing.addition());
            this.horizon$setSequentialGhost(ghostSlots, inputs, this.horizon$inputSlots(display, 3), ctx);
        }
        SlotDisplay result = display.result();
        if (!horizon$isEmptyDisplay(result)) {
            Slot resultSlot = this.horizon$resultSlot();
            if (resultSlot != null) ghostSlots.setResult(resultSlot, ctx, result);
        }
    }

    private void horizon$setSequentialGhost(GhostSlots ghostSlots, List<SlotDisplay> inputs, List<Slot> slots, ContextMap ctx) {
        if (inputs == null || slots == null) return;
        int count = Math.min(inputs.size(), slots.size());
        for (int i = 0; i < count; i++) {
            SlotDisplay input = inputs.get(i);
            if (horizon$isEmptyDisplay(input)) continue;
            Slot slot = slots.get(i);
            if (slot != null) ghostSlots.setInput(slot, ctx, input);
        }
    }

    private void horizon$fillShapedGhostRecipe(GhostSlots ghostSlots, ShapedCraftingRecipeDisplay shaped, ContextMap ctx) {
        List<SlotDisplay> ingredients = shaped.ingredients() == null ? List.of() : shaped.ingredients();
        List<Slot> gridSlots;
        int gridWidth;
        int gridHeight;
        if (this.menu instanceof AbstractCraftingMenu crafting) {
            gridWidth = Math.max(1, crafting.getGridWidth());
            gridHeight = Math.max(1, crafting.getGridHeight());
            gridSlots = crafting.getInputGridSlots();
        } else {
            List<Slot> all = this.horizon$inputSlots(shaped, 9);
            int take = all == null ? 0 : Math.min(9, all.size());
            gridSlots = all == null || take <= 0 ? List.of() : new ArrayList<>(all.subList(0, take));
            gridWidth = 3;
            gridHeight = Math.max(1, (take + 2) / 3);
        }
        if (gridSlots == null || gridSlots.isEmpty()) return;
        int recipeWidth = Math.max(0, shaped.width());
        int recipeHeight = Math.max(0, shaped.height());
        final int gw = gridWidth;
        final int gh = gridHeight;
        final List<Slot> slots = gridSlots;
        PlaceRecipeHelper.<SlotDisplay>placeRecipe(gw, gh, recipeWidth, recipeHeight, ingredients,
            (int gridX, int gridY, SlotDisplay slotDisplay) -> {
            if (slotDisplay == null || horizon$isEmptyDisplay(slotDisplay)) return;
            if (gridX < 0 || gridY < 0 || gridX >= gw || gridY >= gh) return;
            int index = gridY * gw + gridX;
            if (index < 0 || index >= slots.size()) return;
            Slot slot = slots.get(index);
            if (slot != null) ghostSlots.setInput(slot, ctx, slotDisplay);
        });
    }

    public void fillGhostRecipe(RecipeDisplay display) {
        if (this.ghostSlots == null) this.ghostSlots = new GhostSlots();
        this.ghostSlots.clear();
        if (display == null) {
            this.lastRecipe = null;
            return;
        }
        ContextMap context = SlotDisplayContext.fromLevel(this.horizon$level());
        AbstractContainerScreen<?> screen = this.horizon$containerScreen();
        if (screen != null) {
            this.ghostSlots.horizon$setOffset(screen.horizon$leftPos(), screen.horizon$topPos());
        } else {
            this.ghostSlots.horizon$setOffset(0, 0);
        }
        this.fillGhostRecipe(this.ghostSlots, display, context);
        this.lastRecipe = this.horizon$findRecipeId(display, context);
    }

    private static boolean horizon$isEmptyDisplay(SlotDisplay display) {
        return display == null || display == SlotDisplay.Empty.INSTANCE;
    }

    private List<Slot> horizon$inputSlots(RecipeDisplay display, int count) {
        if (this.menu instanceof AbstractCraftingMenu crafting) {
            List<Slot> grid = crafting.getInputGridSlots();
            if (grid != null && !grid.isEmpty()) return grid;
        }
        if (this.menu != null && this.menu.slots != null && this.menu.slots.size() > 1) {
            List<Slot> list = new ArrayList<>();
            for (int i = 1; i < this.menu.slots.size(); i++) {
                Slot slot = this.menu.slots.get(i);
                if (slot != null) list.add(slot);
            }
            if (!list.isEmpty()) return list;
        }
        List<Slot> fallback = this.horizon$fallbackSlots();
        if (fallback.size() > 1) return new ArrayList<>(fallback.subList(1, Math.min(fallback.size(), 10)));
        return fallback;
    }

    private Slot horizon$resultSlot() {
        if (this.menu instanceof AbstractCraftingMenu crafting) {
            Slot result = crafting.getResultSlot();
            if (result != null) return result;
        }
        if (this.menu != null && this.menu.slots != null && !this.menu.slots.isEmpty()) {
            Slot result = this.menu.slots.get(0);
            if (result != null) return result;
        }
        List<Slot> fallback = this.horizon$fallbackSlots();
        return fallback.isEmpty() ? null : fallback.get(0);
    }

    private List<Slot> horizon$fallbackSlots() {
        if (this.horizon$fallbackSlots == null) {
            List<Slot> slots = new ArrayList<>();
            net.minecraft.world.Container container = new dev.horizon.facade.ArrayContainer(46);
            for (int i = 0; i < 46; i++) {
                int x = i == 0 ? 124 : 30 + ((i - 1) % 3) * 18;
                int y = i == 0 ? 35 : 17 + ((i - 1) / 3) * 18;
                slots.add(new Slot(container, i, x, y));
            }
            this.horizon$fallbackSlots = slots;
        }
        return this.horizon$fallbackSlots;
    }

    private RecipeDisplayId horizon$findRecipeId(RecipeDisplay display, ContextMap context) {
        ClientRecipeBook book = this.horizon$clientRecipeBook();
        if (book == null || display == null) return null;
        for (RecipeDisplayEntry entry : book.horizon$knownEntries()) {
            if (entry == null) continue;
            if (entry.display() == display || Objects.equals(entry.display(), display)
                    || horizon$sameDisplay(entry.display(), display, context)) {
                return entry.id();
            }
        }
        return null;
    }

    private static boolean horizon$sameDisplay(RecipeDisplay a, RecipeDisplay b, ContextMap context) {
        if (a == b) return true;
        if (a == null || b == null) return false;
        if (a instanceof ShapedCraftingRecipeDisplay sa && b instanceof ShapedCraftingRecipeDisplay sb) {
            return sa.width() == sb.width() && sa.height() == sb.height()
                && horizon$sameSlot(sa.result(), sb.result(), context)
                && horizon$sameSlotList(sa.ingredients(), sb.ingredients(), context);
        }
        if (a instanceof ShapelessCraftingRecipeDisplay sa && b instanceof ShapelessCraftingRecipeDisplay sb) {
            return horizon$sameSlot(sa.result(), sb.result(), context)
                && horizon$sameSlotList(sa.ingredients(), sb.ingredients(), context);
        }
        if (a instanceof FurnaceRecipeDisplay fa && b instanceof FurnaceRecipeDisplay fb) {
            return horizon$sameSlot(fa.ingredient(), fb.ingredient(), context)
                && horizon$sameSlot(fa.fuel(), fb.fuel(), context)
                && horizon$sameSlot(fa.result(), fb.result(), context);
        }
        return Objects.equals(a, b);
    }

    private static boolean horizon$sameSlotList(List<SlotDisplay> a, List<SlotDisplay> b, ContextMap context) {
        if (a == null || b == null) return a == b;
        if (a.size() != b.size()) return false;
        for (int i = 0; i < a.size(); i++) {
            if (!horizon$sameSlot(a.get(i), b.get(i), context)) return false;
        }
        return true;
    }

    private static boolean horizon$sameSlot(SlotDisplay a, SlotDisplay b, ContextMap context) {
        if (a == b) return true;
        if (a == null || b == null) return false;
        if (a == SlotDisplay.Empty.INSTANCE || b == SlotDisplay.Empty.INSTANCE) return false;
        List<ItemStack> sa = a.resolveForStacks(context);
        List<ItemStack> sb = b.resolveForStacks(context);
        if (sa == null || sb == null || sa.size() != sb.size()) return Objects.equals(a, b);
        for (int i = 0; i < sa.size(); i++) {
            ItemStack ia = sa.get(i);
            ItemStack ib = sb.get(i);
            if (ia == null || ib == null) {
                if (ia != ib) return false;
                continue;
            }
            if (ia.isEmpty() && ib.isEmpty()) continue;
            if (ia.getItem() != ib.getItem() || ia.getCount() != ib.getCount()) return false;
        }
        return true;
    }

    private Minecraft horizon$minecraft() {
        return this.minecraft != null ? this.minecraft : Minecraft.getInstance();
    }

    private net.minecraft.world.level.Level horizon$level() {
        Minecraft mc = this.horizon$minecraft();
        return mc != null ? mc.level : null;
    }

    private ClientRecipeBook horizon$clientRecipeBook() {
        if (this.horizon$bookOverride != null) return this.horizon$bookOverride;
        Minecraft mc = this.horizon$minecraft();
        return mc != null && mc.player != null ? mc.player.getRecipeBook() : null;
    }

    private RecipeBook horizon$playerBook() {
        Minecraft mc = this.horizon$minecraft();
        return mc != null && mc.player != null ? mc.player.getRecipeBook() : null;
    }

    private AbstractContainerScreen<?> horizon$containerScreen() {
        Minecraft mc = this.horizon$minecraft();
        return mc != null && mc.screen instanceof AbstractContainerScreen<?> screen ? screen : null;
    }
}
