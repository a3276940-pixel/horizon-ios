package dev.horizonlab.parity;

import java.lang.reflect.Array;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import net.minecraft.SharedConstants;
import net.minecraft.core.Holder;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.tags.TagKey;
import net.minecraft.world.entity.npc.VillagerTrades;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.alchemy.PotionContents;
import net.minecraft.world.item.component.SuspiciousStewEffects;
import net.minecraft.world.item.trading.ItemCost;
import net.minecraft.world.level.ItemLike;

/**
 * Dumps 1.21.5's VillagerTrades.TRADES and WANDERING_TRADER_TRADES (the listing classes' fields, by
 * reflection) as JSON, for Horizon's merchant code (crates/horizon-client/src/merchant_legacy.json).
 * Run: java -cp (server jar, libraries, compiled classes) dev.horizonlab.parity.VanillaTradesDump out.json
 */
public final class VanillaTradesDump {
    private static final StringBuilder out = new StringBuilder();

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        out.append("{\"professions\":{");
        List<Map.Entry<ResourceKey<net.minecraft.world.entity.npc.VillagerProfession>, it.unimi.dsi.fastutil.ints.Int2ObjectMap<VillagerTrades.ItemListing[]>>> professions =
            new ArrayList<>(VillagerTrades.TRADES.entrySet());
        professions.sort(Comparator.comparing(e -> e.getKey().location().getPath()));
        boolean first = true;
        for (var profession : professions) {
            if (!first) out.append(',');
            first = false;
            out.append('"').append(profession.getKey().location().getPath()).append("\":{");
            boolean firstLevel = true;
            for (int level = 1; level <= 5; level++) {
                var listings = profession.getValue().get(level);
                if (listings == null) continue;
                if (!firstLevel) out.append(',');
                firstLevel = false;
                out.append('"').append(level).append("\":");
                value(listings);
            }
            out.append('}');
        }
        out.append("},\"wandering\":[");
        boolean firstPair = true;
        for (var pair : VillagerTrades.WANDERING_TRADER_TRADES) {
            if (!firstPair) out.append(',');
            firstPair = false;
            out.append("{\"count\":").append(pair.getRight()).append(",\"listings\":");
            value(pair.getLeft());
            out.append('}');
        }
        // TippedArrowForItemsAndEmeralds: the brewable potions with effects, in registry order.
        out.append("],\"tipped_arrow_potions\":[");
        var brewing = net.minecraft.world.item.alchemy.PotionBrewing.bootstrap(net.minecraft.world.flag.FeatureFlags.DEFAULT_FLAGS);
        boolean firstPotion = true;
        for (var potion : (Iterable<Holder.Reference<net.minecraft.world.item.alchemy.Potion>>) BuiltInRegistries.POTION.listElements()::iterator) {
            if (potion.value().getEffects().isEmpty() || !brewing.isBrewablePotion(potion)) continue;
            if (!firstPotion) out.append(',');
            firstPotion = false;
            str(potion.key().location().toString());
        }
        out.append("]}");
        java.nio.file.Files.writeString(java.nio.file.Path.of(args[0]), out.toString());
    }

    private static void str(String s) {
        out.append('"').append(s.replace("\\", "\\\\").replace("\"", "\\\"")).append('"');
    }

    private static void potion(PotionContents potion) {
        if (potion != null && potion.potion().isPresent()) {
            out.append(",\"potion\":");
            str(potion.potion().get().unwrapKey().get().location().toString());
        }
    }

    private static void value(Object v) throws Exception {
        if (v == null) {
            out.append("null");
        } else if (v instanceof Number || v instanceof Boolean) {
            out.append(v);
        } else if (v instanceof String s) {
            str(s);
        } else if (v instanceof Item item) {
            str(BuiltInRegistries.ITEM.getKey(item).toString());
        } else if (v instanceof ItemLike like) {
            str(BuiltInRegistries.ITEM.getKey(like.asItem()).toString());
        } else if (v instanceof ItemStack s) {
            out.append("{\"item\":");
            str(BuiltInRegistries.ITEM.getKey(s.getItem()).toString());
            out.append(",\"count\":").append(s.getCount());
            potion(s.get(DataComponents.POTION_CONTENTS));
            out.append('}');
        } else if (v instanceof ItemCost c) {
            out.append("{\"item\":");
            str(BuiltInRegistries.ITEM.getKey(c.item().value()).toString());
            out.append(",\"count\":").append(c.count());
            var expected = c.components().asPatch().get(DataComponents.POTION_CONTENTS);
            if (expected != null && expected.isPresent()) {
                potion((PotionContents) expected.get());
            }
            out.append('}');
        } else if (v instanceof TagKey<?> t) {
            str("#" + t.location());
        } else if (v instanceof ResourceKey<?> k) {
            str(k.location().toString());
        } else if (v instanceof Holder<?> h) {
            str(h.unwrapKey().get().location().toString());
        } else if (v instanceof Optional<?> o) {
            if (o.isEmpty()) out.append("null"); else value(o.get());
        } else if (v instanceof SuspiciousStewEffects e) {
            out.append('[');
            boolean first = true;
            for (var entry : e.effects()) {
                if (!first) out.append(',');
                first = false;
                out.append("{\"effect\":");
                str(entry.effect().unwrapKey().get().location().toString());
                out.append(",\"duration\":").append(entry.duration()).append('}');
            }
            out.append(']');
        } else if (v instanceof Map<?, ?> m) {
            List<Map.Entry<?, ?>> entries = new ArrayList<>(m.entrySet());
            entries.sort(Comparator.comparing(e -> String.valueOf(((ResourceKey<?>) e.getKey()).location())));
            out.append('{');
            boolean first = true;
            for (var e : entries) {
                if (!first) out.append(',');
                first = false;
                str(((ResourceKey<?>) e.getKey()).location().toString());
                out.append(':');
                value(e.getValue());
            }
            out.append('}');
        } else if (v.getClass().isArray()) {
            out.append('[');
            for (int i = 0; i < Array.getLength(v); i++) {
                if (i > 0) out.append(',');
                value(Array.get(v, i));
            }
            out.append(']');
        } else if (v instanceof VillagerTrades.ItemListing) {
            Class<?> type = v.getClass();
            out.append("{\"type\":");
            str(type.getSimpleName());
            for (Field f : type.getDeclaredFields()) {
                if (Modifier.isStatic(f.getModifiers())) continue;
                f.setAccessible(true);
                out.append(',');
                str(f.getName());
                out.append(':');
                value(f.get(v));
            }
            out.append('}');
        } else {
            throw new IllegalStateException("unhandled " + v.getClass());
        }
    }
}
