package dev.horizon.host;

import dev.horizon.facade.ArrayContainer;
import dev.horizon.facade.HorizonItems;
import dev.horizon.facade.Outbox;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import java.util.Set;
import net.minecraft.client.ClientRecipeBook;
import net.minecraft.client.gui.screens.recipebook.GhostSlots;
import net.minecraft.client.gui.screens.recipebook.PlaceRecipeHelper;
import net.minecraft.client.gui.screens.recipebook.RecipeBookComponent;
import net.minecraft.client.gui.screens.recipebook.RecipeCollection;
import net.minecraft.tags.ItemTags;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.inventory.CraftingMenu;
import net.minecraft.world.inventory.RecipeBookMenu;
import net.minecraft.world.inventory.RecipeBookType;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.Ingredient;
import net.minecraft.world.item.crafting.RecipeBookCategories;
import net.minecraft.world.item.crafting.RecipeBookCategory;
import net.minecraft.world.item.crafting.display.AnyFuelSlotDisplay;
import net.minecraft.world.item.crafting.display.RecipeDisplayEntry;
import net.minecraft.world.item.crafting.display.RecipeDisplayId;
import net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay;
import net.minecraft.world.item.crafting.display.SlotDisplay;
import net.minecraft.world.item.crafting.display.SlotDisplayContext;
import net.minecraft.world.item.crafting.display.TagSlotDisplay;
import net.minecraft.world.item.crafting.display.WithRemainderSlotDisplay;

/**
 * Horizon-only probes for the recipe book facade: paging, ghost slot cycling, shaped ghost placement through
 * PlaceRecipeHelper, category grouping, Ingredient/SlotDisplay variants and the SeenRecipe outbox op. Each returns
 * the same single-line diagnostic shape as the Bridge probes; no Bridge edit is needed.
 */
public final class HorizonRecipeProbe {
    private HorizonRecipeProbe() {
    }

    /** Checks page count/scroll, ghost cycling, shaped placement, categories, Ingredient and SlotDisplay variants. */
    public static String probeRecipeBookFidelity() {
        try {
            Item a = HorizonItems.item("minecraft:oak_planks");
            Item b = HorizonItems.item("minecraft:stick");
            Item c = HorizonItems.item("minecraft:cobblestone");
            ContextMap ctx = SlotDisplayContext.fromLevel(null);

            // GhostSlot cycling across a multi-alternative Composite display.
            GhostSlots ghostSlots = new GhostSlots();
            Slot target = new Slot(new ArrayContainer(1), 0, 10, 20);
            SlotDisplay composite = new SlotDisplay.Composite(List.of(
                SlotDisplay.itemStack(new ItemStack(a, 1)),
                SlotDisplay.itemStack(new ItemStack(b, 1))));
            ghostSlots.setSlot(target, ctx, composite, false);
            boolean cycle = false;
            if (ghostSlots.size() == 1 && ghostSlots.getItems().get(0) != null) {
                GhostSlots.GhostSlot ghost = ghostSlots.getItems().get(0);
                ItemStack first = ghost.getItem(0);
                ItemStack second = ghost.getItem(1);
                ItemStack third = ghost.getItem(2);
                cycle = !first.isEmpty() && !second.isEmpty() && !third.isEmpty()
                    && first.getItem() != second.getItem()
                    && third.getItem() == first.getItem();
            }

            // Ingredient matches every alternative and displays as a Composite when there is more than one.
            Ingredient ingredient = Ingredient.of(a, b);
            boolean ingredientTest = ingredient.test(new ItemStack(a, 1))
                && ingredient.test(new ItemStack(b, 1))
                && !ingredient.test(new ItemStack(c, 1));
            SlotDisplay ingredientDisplay = ingredient.display();
            boolean ingredientDisplayOk = ingredientDisplay instanceof SlotDisplay.Composite;
            List<ItemStack> ingredientStacks = ingredientDisplay.resolveForStacks(ctx);
            ingredientDisplayOk = ingredientDisplayOk && ingredientStacks.size() >= 2
                && !ingredientStacks.get(0).isEmpty() && !ingredientStacks.get(1).isEmpty()
                && ingredientStacks.get(0).getItem() != ingredientStacks.get(1).getItem();

            // Tag / remainder / any-fuel variants construct and resolve safely.
            TagSlotDisplay topTag = new TagSlotDisplay(ItemTags.WEAPON_ENCHANTABLE);
            SlotDisplay nestedTag = SlotDisplay.tag(ItemTags.WEAPON_ENCHANTABLE);
            boolean variants = topTag.resolveForStacks(ctx) != null && nestedTag.resolveForStacks(ctx) != null;
            WithRemainderSlotDisplay topRemainder = new WithRemainderSlotDisplay(composite, SlotDisplay.itemStack(new ItemStack(c, 1)));
            SlotDisplay nestedRemainder = SlotDisplay.withRemainder(composite, new ItemStack(c, 1));
            List<ItemStack> remainderStacks = topRemainder.resolveForStacks(ctx);
            List<ItemStack> nestedRemainderStacks = nestedRemainder.resolveForStacks(ctx);
            variants = variants && remainderStacks.size() >= 2 && nestedRemainderStacks.size() >= 2;
            SlotDisplay anyFuel = SlotDisplay.anyFuel();
            variants = variants && anyFuel.resolveForStacks(ctx) != null
                && AnyFuelSlotDisplay.INSTANCE.resolveForStacks(ctx) != null;

            // PlaceRecipeHelper: 2x2 in 3x3 starts at (0,0); 1x1 in 3x3 is centred at (1,1).
            List<String> cells = new ArrayList<>();
            PlaceRecipeHelper.placeRecipe(3, 3, 2, 2, List.of("a", "b", "c", "d"), (x, y, value) -> cells.add(x + "," + y + ":" + value));
            boolean helperShaped = cells.size() == 4 && cells.contains("0,0:a") && cells.contains("1,0:b")
                && cells.contains("0,1:c") && cells.contains("1,1:d");
            List<String> centerCells = new ArrayList<>();
            PlaceRecipeHelper.placeRecipe(3, 3, 1, 1, List.of("x"), (x, y, value) -> centerCells.add(x + "," + y + ":" + value));
            boolean helperCentered = centerCells.size() == 1 && "1,1:x".equals(centerCells.get(0));

            // Shaped 2x2 ghost in a 3x3 CraftingMenu grid: cells map to menu slots 1,2,4,5 (result is slot 0).
            RecipeBookComponent<RecipeBookMenu> comp = new RecipeBookComponent<>(new CraftingMenu(0, null));
            ItemStack resultStack = new ItemStack(c, 1);
            List<SlotDisplay> shapedIngredients = List.of(
                SlotDisplay.itemStack(new ItemStack(a, 1)), SlotDisplay.itemStack(new ItemStack(b, 1)),
                SlotDisplay.itemStack(new ItemStack(a, 1)), SlotDisplay.itemStack(new ItemStack(b, 1)));
            ShapedCraftingRecipeDisplay shaped22 = new ShapedCraftingRecipeDisplay(2, 2, shapedIngredients, resultStack);
            comp.fillGhostRecipe(shaped22);
            GhostSlots shapedGhost = comp.getGhostSlots();
            Set<Integer> shapedSlots = new HashSet<>();
            int shapedInputCount = 0;
            for (int i = 0; i < shapedGhost.size(); i++) {
                GhostSlots.GhostSlot ghost = shapedGhost.getItems().get(i);
                if (ghost == null || ghost.isResultSlot()) continue;
                Slot slot = shapedGhost.getTargetSlot(i);
                if (slot != null) {
                    shapedSlots.add(slot.index);
                    shapedInputCount++;
                }
            }
            boolean shaped = shapedInputCount == 4
                && shapedSlots.equals(Set.of(1, 2, 4, 5))
                && shapedGhost.size() >= 5;

            // Shaped 1x1 ghost in 3x3: centred at grid (1,1) -> grid index 4 -> menu slot 5.
            ShapedCraftingRecipeDisplay shaped11 = new ShapedCraftingRecipeDisplay(1, 1,
                List.of(SlotDisplay.itemStack(new ItemStack(a, 1))), resultStack);
            comp.fillGhostRecipe(shaped11);
            GhostSlots centerGhost = comp.getGhostSlots();
            int centerMenuSlot = -1;
            for (int i = 0; i < centerGhost.size(); i++) {
                GhostSlots.GhostSlot ghost = centerGhost.getItems().get(i);
                if (ghost == null || ghost.isResultSlot()) continue;
                Slot slot = centerGhost.getTargetSlot(i);
                if (slot != null) centerMenuSlot = slot.index;
            }
            boolean centered = helperCentered && centerMenuSlot == 5;

            // 25 entries -> 2 pages of 20/5; scroll wheel changes page; categories group into RecipeCollections.
            ClientRecipeBook book = new ClientRecipeBook();
            RecipeBookCategory[] categories = {
                RecipeBookCategories.CRAFTING_BUILDING_BLOCKS,
                RecipeBookCategories.CRAFTING_REDSTONE,
                RecipeBookCategories.CRAFTING_EQUIPMENT,
                RecipeBookCategories.CRAFTING_MISC
            };
            for (int i = 0; i < 25; i++) {
                SlotDisplay input = SlotDisplay.itemStack(new ItemStack(i % 2 == 0 ? a : b, 1));
                ShapedCraftingRecipeDisplay display = new ShapedCraftingRecipeDisplay(1, 1, List.of(input), new ItemStack(c, 1));
                RecipeDisplayEntry entry = new RecipeDisplayEntry(new RecipeDisplayId(i), display,
                    categories[i % categories.length], Optional.of(List.of(Ingredient.of(a))));
                book.add(entry);
            }
            book.rebuildCollections();
            List<RecipeCollection> collections = book.getRecipeCollections();
            List<RecipeCollection> miscCollections = book.getRecipeCollection(RecipeBookCategories.CRAFTING_MISC);
            int miscCount = 0;
            if (miscCollections != null) {
                for (RecipeCollection collection : miscCollections) {
                    if (collection != null) miscCount += collection.size();
                }
            }
            boolean cat = collections != null && collections.size() == 4
                && miscCount >= 6
                && book.getCollection(RecipeBookCategories.CRAFTING_MISC).size() >= 6
                && RecipeBookCategories.getCategories(RecipeBookType.CRAFTING).size() == 4
                && RecipeBookCategories.getCategoriesForSearch(RecipeBookType.CRAFTING).contains(RecipeBookCategories.SEARCH)
                && !RecipeBookCategories.CRAFTING_MISC.equals(RecipeBookCategories.CRAFTING_REDSTONE);

            RecipeBookComponent<RecipeBookMenu> pageComp = new RecipeBookComponent<>();
            pageComp.horizon$setRecipeBook(book);
            pageComp.horizon$setVisibleInternal(true);
            pageComp.recipesUpdated();
            int pages = pageComp.getTotalPages();
            int page0 = pageComp.getPage();
            List<RecipeDisplayEntry> page0Entries = pageComp.horizon$pageEntries();
            boolean scrolled = pageComp.mouseScrolled(0, 0, 0, -1);
            int page1 = pageComp.getPage();
            List<RecipeDisplayEntry> page1Entries = pageComp.horizon$pageEntries();
            boolean scrolledBack = pageComp.mouseScrolled(0, 0, 0, 1);
            int pageBack = pageComp.getPage();
            boolean paging = pages > 1 && page0 == 0 && page1 == 1 && scrolled && scrolledBack && pageBack == 0
                && page0Entries.size() == 20 && page1Entries.size() == 5;

            boolean ok = cycle && ingredientTest && ingredientDisplayOk && variants
                && helperShaped && helperCentered && shaped && centered && cat && paging;
            return String.format(Locale.ROOT,
                "%s pages=%d cycle=%s shaped=%s centered=%s cat=%s ingredient=%s helper=%s variants=%s paging=%s",
                ok ? "ok=true" : "ok=false", pages, cycle, shaped, centered, cat,
                ingredientTest && ingredientDisplayOk, helperShaped, variants, paging);
        } catch (Throwable t) {
            return "ok=false error=" + t;
        }
    }

    /**
     * Checks that RecipeBookComponent.horizon$sendSeenRecipe(int) writes Outbox op 8 with the display id, then
     * rolls the outbox header back so the probe leaves no packet behind.
     */
    public static String probeRecipeBookSeen() {
        int before = -1;
        try {
            before = Outbox.BUF.getInt(0);
            RecipeBookComponent<RecipeBookMenu> comp = new RecipeBookComponent<>();
            int id = 4242;
            comp.horizon$sendSeenRecipe(id);
            int after = Outbox.BUF.getInt(0);
            boolean wrote = after == before + 5 && before >= 4 && after <= Outbox.BUF.capacity();
            int op = -1;
            int gotId = -1;
            if (wrote) {
                op = Outbox.BUF.get(before) & 0xff;
                gotId = Outbox.BUF.getInt(before + 1);
                Outbox.BUF.putInt(0, before);
            }
            boolean ok = wrote && op == Outbox.RECIPE_BOOK_SEEN_RECIPE && gotId == id;
            return (ok ? "ok=true " : "ok=false ")
                + "op=" + op + " id=" + gotId + " before=" + before + " after=" + after;
        } catch (Throwable t) {
            try {
                if (before >= 4 && before <= Outbox.BUF.capacity()) Outbox.BUF.putInt(0, before);
            } catch (Throwable ignored) {
            }
            return "ok=false error=" + t;
        }
    }
}
