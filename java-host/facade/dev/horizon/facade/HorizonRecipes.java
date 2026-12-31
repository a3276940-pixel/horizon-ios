package dev.horizon.facade;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CharsetDecoder;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.OptionalInt;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.Ingredient;
import net.minecraft.world.item.crafting.RecipeBookCategories;
import net.minecraft.world.item.crafting.RecipeBookCategory;
import net.minecraft.world.item.crafting.display.FurnaceRecipeDisplay;
import net.minecraft.world.item.crafting.display.RecipeDisplay;
import net.minecraft.world.item.crafting.display.RecipeDisplayEntry;
import net.minecraft.world.item.crafting.display.RecipeDisplayId;
import net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay;
import net.minecraft.world.item.crafting.display.ShapelessCraftingRecipeDisplay;
import net.minecraft.world.item.crafting.display.SlotDisplay;
import net.minecraft.world.item.trading.ItemCost;
import net.minecraft.world.item.trading.MerchantOffer;
import net.minecraft.world.item.trading.MerchantOffers;

/**
 * Decoders for the two structured blobs Horizon sends to the facade:
 * {@code Bridge.setRecipes} ({@code wire::encode_recipes}, recipe wire v2) and
 * {@code Bridge.setMerchantOffers} ({@code wire::encode_merchant_offers}). Both are strict
 * little-endian parsers: malformed input throws (the Bridge keeps the previous data), while
 * per-entry semantic problems in merchant offers skip that offer.
 *
 * <p>Recipe wire v2 (all little-endian; {@code str} is a u16 byte length plus strict UTF-8 bytes):
 * the {@code encode_recipes} blob is {@code i32 count} then {@code count} records. One record is
 * {@code i32 id, u8 kind (0 shaped, 1 shapeless, 2 furnace), u8 width (<=9), u8 height (<=9),
 * i32 category, i32 group (>=0; 0 = no group), u16 cell_count (<=81; shaped must equal
 * width*height with width and height > 0; shapeless and furnace need at least one cell),
 * cell_count cells, str result (non-empty), u32 result_count (>=1),
 * u16 requirement_count (<=81), requirement_count requirements}. A cell is
 * {@code u16 option_count (0..=256; 0 = empty cell), option_count x str item_id (non-empty)};
 * a requirement is {@code u16 option_count (1..=256), option_count x str item_id (non-empty)}.
 * A ghost recipe blob is {@code i32 container, i32 id,} then the same recipe record body after
 * the id (kind through requirements, no trailing bytes). {@code category} is an index into
 * {@link RecipeBookCategories#allCategories()} (0 crafting_building_blocks, 1 crafting_redstone,
 * 2 crafting_equipment, 3 crafting_misc, 4 furnace_blocks, 5 furnace_food, 6 furnace_misc,
 * 7 blast_furnace_blocks, 8 blast_furnace_misc, 9 smoker_food, 10 stonecutter, 11 smithing,
 * 12 campfire); any other id (or an unresolved id) falls back to
 * {@code new RecipeBookCategory()} (crafting_misc).
 */
public final class HorizonRecipes {
    private HorizonRecipes() {}

    /** Decodes recipe wire v2 recipes into recipe-book entries (keyed by display id, last duplicate wins). */
    public static List<RecipeDisplayEntry> parseRecipes(byte[] data) throws Exception {
        if (data == null) throw new IllegalArgumentException("recipes: null");
        ByteBuffer buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);
        if (buf.remaining() < 4) throw new IllegalArgumentException("recipes: truncated count");
        int count = buf.getInt();
        if (count < 0) throw new IllegalArgumentException("recipes: negative count " + count);
        if (count > buf.remaining() / 16) throw new IllegalArgumentException("recipes: count exceeds buffer");
        Map<Integer, RecipeDisplayEntry> byId = new LinkedHashMap<>();
        for (int r = 0; r < count; r++) {
            if (buf.remaining() < 4) throw new IllegalArgumentException("recipes: truncated id");
            int id = buf.getInt();
            byId.put(id, parseOne(buf, id));
        }
        if (buf.hasRemaining()) throw new IllegalArgumentException("recipes: trailing bytes");
        return Collections.unmodifiableList(new ArrayList<>(byId.values()));
    }

    /**
     * Decodes one wire v2 recipe record after its id: kind, width, height, category, group,
     * cells, result, result count and requirements. Bytes left in {@code buf} are not rejected
     * (the caller decodes the next record or checks for trailing bytes). Empty cells (0 options)
     * become {@link SlotDisplay.Empty}; wire requirements, when non-empty, become the entry's
     * craftingRequirements, otherwise the non-empty cells' ingredients are used.
     */
    public static RecipeDisplayEntry parseOne(ByteBuffer buf, int id) throws Exception {
        if (buf == null) throw new IllegalArgumentException("recipes: null buffer");
        if (buf.remaining() < 1) throw new IllegalArgumentException("recipes: truncated kind");
        int kind = buf.get() & 0xff;
        if (kind > 2) throw new IllegalArgumentException("recipes: bad kind " + kind);
        if (buf.remaining() < 2) throw new IllegalArgumentException("recipes: truncated grid size");
        int width = buf.get() & 0xff;
        int height = buf.get() & 0xff;
        if (width > 9 || height > 9) throw new IllegalArgumentException("recipes: grid above 9x9");
        if (kind == 0 && (width == 0 || height == 0)) throw new IllegalArgumentException("recipes: empty shaped grid");
        if (buf.remaining() < 4) throw new IllegalArgumentException("recipes: truncated category");
        int categoryId = buf.getInt();
        if (buf.remaining() < 4) throw new IllegalArgumentException("recipes: truncated group");
        int group = buf.getInt();
        if (group < 0) throw new IllegalArgumentException("recipes: negative group " + group);
        if (buf.remaining() < 2) throw new IllegalArgumentException("recipes: truncated cell count");
        int cellCount = buf.getShort() & 0xffff;
        if (cellCount > 81) throw new IllegalArgumentException("recipes: too many cells");
        if (kind == 0 && cellCount != width * height) throw new IllegalArgumentException("recipes: shaped grid mismatch");
        if (kind != 0 && cellCount == 0) throw new IllegalArgumentException("recipes: empty ingredient cells");
        List<List<String>> cellOptions = new ArrayList<>(cellCount);
        for (int i = 0; i < cellCount; i++) {
            cellOptions.add(readOptions(buf, "cell", true));
        }
        String resultId = readString(buf);
        if (resultId.isEmpty()) throw new IllegalArgumentException("recipes: empty result item");
        if (buf.remaining() < 4) throw new IllegalArgumentException("recipes: truncated result count");
        long rawCount = buf.getInt() & 0xffffffffL;
        if (rawCount == 0L) throw new IllegalArgumentException("recipes: zero result count");
        int resultCount = (int) Math.max(1L, Math.min(rawCount, Integer.MAX_VALUE));
        if (buf.remaining() < 2) throw new IllegalArgumentException("recipes: truncated requirement count");
        int requirementCount = buf.getShort() & 0xffff;
        if (requirementCount > 81) throw new IllegalArgumentException("recipes: too many requirements");
        List<List<String>> requirementOptions = new ArrayList<>(requirementCount);
        for (int i = 0; i < requirementCount; i++) {
            requirementOptions.add(readOptions(buf, "requirement", false));
        }

        Item resultItem = HorizonItems.item(resultId);
        if (resultItem == null) throw new IllegalArgumentException("recipes: unknown result item " + resultId);
        ItemStack result = new ItemStack(resultItem, resultCount);
        if (result.isEmpty()) throw new IllegalArgumentException("recipes: empty result stack");

        List<SlotDisplay> cellDisplays = new ArrayList<>(cellCount);
        List<SlotDisplay> nonEmptyDisplays = new ArrayList<>();
        List<Ingredient> derivedRequirements = new ArrayList<>();
        SlotDisplay firstNonEmpty = null;
        for (List<String> options : cellOptions) {
            List<Item> items = resolveItems(options);
            SlotDisplay display = displayFor(items);
            cellDisplays.add(display);
            if (!items.isEmpty()) {
                nonEmptyDisplays.add(display);
                derivedRequirements.add(ingredientFor(items));
                if (firstNonEmpty == null) firstNonEmpty = display;
            }
        }

        List<Ingredient> wireRequirements = new ArrayList<>(requirementOptions.size());
        for (List<String> options : requirementOptions) {
            List<Item> items = resolveItems(options);
            if (!items.isEmpty()) wireRequirements.add(ingredientFor(items));
        }
        List<Ingredient> requirements = wireRequirements.isEmpty() ? derivedRequirements : wireRequirements;

        RecipeDisplay display;
        if (kind == 0) {
            display = new ShapedCraftingRecipeDisplay(width, height, List.copyOf(cellDisplays), result);
        } else if (kind == 1) {
            display = new ShapelessCraftingRecipeDisplay(List.copyOf(nonEmptyDisplays), result);
        } else {
            SlotDisplay ingredient = firstNonEmpty == null ? SlotDisplay.Empty.INSTANCE : firstNonEmpty;
            display = new FurnaceRecipeDisplay(ingredient, result, 200, 0.0F);
        }

        RecipeBookCategory category = categoryFor(categoryId);
        if (group > 0) {
            return new RecipeDisplayEntry(new RecipeDisplayId(id), display, OptionalInt.of(group), category,
                Optional.of(List.copyOf(requirements)));
        }
        return new RecipeDisplayEntry(new RecipeDisplayId(id), display, category, requirements);
    }

    /**
     * Decodes a ghost recipe blob: {@code i32 container}, then {@code i32 id}, then one wire v2
     * recipe record body after its id (kind through requirements). Trailing bytes are rejected.
     */
    public static GhostRecipe parseGhostRecipe(byte[] data) throws Exception {
        if (data == null) throw new IllegalArgumentException("ghost recipe: null");
        ByteBuffer buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);
        if (buf.remaining() < 4) throw new IllegalArgumentException("ghost recipe: truncated container");
        int container = buf.getInt();
        if (buf.remaining() < 4) throw new IllegalArgumentException("ghost recipe: truncated recipe id");
        int id = buf.getInt();
        RecipeDisplayEntry entry = parseOne(buf, id);
        if (buf.hasRemaining()) throw new IllegalArgumentException("ghost recipe: trailing bytes");
        return new GhostRecipe(container, entry.display());
    }

    /** Decodes villager trade offers; malformed structure throws, invalid individual offers are skipped. */
    public static MerchantOffers parseOffers(byte[] data) throws Exception {
        if (data == null) throw new IllegalArgumentException("merchant offers: null");
        ByteBuffer buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);
        if (buf.remaining() < 4) throw new IllegalArgumentException("merchant offers: truncated count");
        int count = buf.getInt();
        if (count < 0) throw new IllegalArgumentException("merchant offers: negative count " + count);
        if (count > buf.remaining() / 40) throw new IllegalArgumentException("merchant offers: count exceeds buffer");
        MerchantOffers offers = new MerchantOffers();
        for (int i = 0; i < count; i++) {
            String costAId = readString(buf);
            int costACount = buf.getInt();
            int hasCostB = buf.get() & 0xff;
            if (hasCostB != 0 && hasCostB != 1) throw new IllegalArgumentException("merchant offers: bad has_cost_b");
            String costBId = null;
            int costBCount = 0;
            if (hasCostB == 1) {
                costBId = readString(buf);
                costBCount = buf.getInt();
            }
            String resultId = readString(buf);
            int resultCount = buf.getInt();
            int uses = buf.getInt();
            int maxUses = buf.getInt();
            int rewardExp = buf.get() & 0xff;
            if (rewardExp != 0 && rewardExp != 1) throw new IllegalArgumentException("merchant offers: bad reward_exp");
            int specialPriceDiff = buf.getInt();
            int demand = buf.getInt();
            float priceMultiplier = buf.getFloat();
            int xp = buf.getInt();

            if (costAId.isEmpty() || resultId.isEmpty()) continue;
            if (hasCostB == 1 && (costBId == null || costBId.isEmpty())) continue;
            if (!Float.isFinite(priceMultiplier)) continue;

            Item costAItem = HorizonItems.item(costAId);
            if (costAItem == null) continue;
            ItemCost costA = new ItemCost(costAItem, Math.max(1, costACount));
            ItemCost costB = null;
            if (hasCostB == 1) {
                Item costBItem = HorizonItems.item(costBId);
                if (costBItem == null) continue;
                costB = new ItemCost(costBItem, Math.max(1, costBCount));
            }
            Item resultItem = HorizonItems.item(resultId);
            if (resultItem == null) continue;
            ItemStack result = new ItemStack(resultItem, Math.max(1, resultCount));
            if (result.isEmpty()) continue;
            offers.add(new MerchantOffer(costA, Optional.ofNullable(costB), result, uses, Math.max(0, maxUses),
                rewardExp == 1, specialPriceDiff, demand, priceMultiplier, xp));
        }
        if (buf.hasRemaining()) throw new IllegalArgumentException("merchant offers: trailing bytes");
        return offers;
    }

    /** Reads one cell/requirement option list: u16 count, then count non-empty item ids. */
    private static List<String> readOptions(ByteBuffer buf, String what, boolean allowEmpty) throws Exception {
        if (buf.remaining() < 2) throw new IllegalArgumentException("recipes: truncated " + what + " option count");
        int count = buf.getShort() & 0xffff;
        if (count > 256) throw new IllegalArgumentException("recipes: too many " + what + " options " + count);
        if (!allowEmpty && count == 0) throw new IllegalArgumentException("recipes: empty " + what + " options");
        List<String> out = new ArrayList<>(count);
        for (int i = 0; i < count; i++) {
            String itemId = readString(buf);
            if (itemId.isEmpty()) throw new IllegalArgumentException("recipes: empty " + what + " option item");
            out.add(itemId);
        }
        return out;
    }

    /** Resolves option ids to items, skipping null registry results. */
    private static List<Item> resolveItems(List<String> ids) {
        List<Item> items = new ArrayList<>(ids.size());
        for (String id : ids) {
            Item item = HorizonItems.item(id);
            if (item != null) items.add(item);
        }
        return items;
    }

    /** One SlotDisplay for a resolved option list: empty, single item stack, or a Composite. */
    private static SlotDisplay displayFor(List<Item> items) {
        if (items.isEmpty()) return SlotDisplay.Empty.INSTANCE;
        if (items.size() == 1) return SlotDisplay.itemStack(new ItemStack(items.get(0), 1));
        List<SlotDisplay> parts = new ArrayList<>(items.size());
        for (Item item : items) parts.add(SlotDisplay.itemStack(new ItemStack(item, 1)));
        return SlotDisplay.composite(parts);
    }

    /** One Ingredient matching every resolved alternative. */
    private static Ingredient ingredientFor(List<Item> items) {
        return Ingredient.of(items.toArray(new Item[0]));
    }

    /** Maps a wire category id (index into RecipeBookCategories.allCategories()) to its category. */
    private static RecipeBookCategory categoryFor(int id) {
        List<RecipeBookCategory> categories = RecipeBookCategories.allCategories();
        if (id < 0 || id >= categories.size()) return new RecipeBookCategory();
        RecipeBookCategory listed = categories.get(id);
        RecipeBookCategory resolved = listed == null ? null : RecipeBookCategories.byId(listed.id());
        return resolved != null ? resolved : new RecipeBookCategory();
    }

    private static String readString(ByteBuffer buf) throws CharacterCodingException {
        if (buf.remaining() < 2) throw new IllegalArgumentException("truncated string length");
        int len = buf.getShort() & 0xffff;
        if (len > buf.remaining()) throw new IllegalArgumentException("truncated string");
        byte[] bytes = new byte[len];
        buf.get(bytes);
        if (len == 0) return "";
        CharsetDecoder decoder = StandardCharsets.UTF_8.newDecoder()
            .onMalformedInput(CodingErrorAction.REPORT)
            .onUnmappableCharacter(CodingErrorAction.REPORT);
        return decoder.decode(ByteBuffer.wrap(bytes)).toString();
    }

    /** A decoded ghost recipe: the target container id and the recipe display to overlay. */
    public record GhostRecipe(int container, RecipeDisplay display) {
    }
}
