package net.minecraft.world.item.component;

import com.mojang.datafixers.util.Pair;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import dev.horizon.facade.HorizonNbt;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.function.Consumer;
import net.minecraft.core.component.DataComponentGetter;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.chat.Component;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.TooltipFlag;

/**
 * FACADE ItemLore: the item lore component (lines plus styled lines). The codec is lazy and maps
 * through a CompoundTag ({@code lines} / {@code styled_lines}) using the facade's component tag codec.
 */
public record ItemLore(List<Component> lines, List<Component> styledLines) {
    public static final ItemLore EMPTY = new ItemLore(List.of());
    public static final int MAX_LINES = 256;
    public static final net.minecraft.network.chat.Style LORE_STYLE = net.minecraft.network.chat.Style.EMPTY;
    public static final StreamCodec<RegistryFriendlyByteBuf, ItemLore> STREAM_CODEC = new EmptyStreamCodec();
    public static final Codec<ItemLore> CODEC = new LazyCodec();

    /** Named public helpers: inner classes of remapped facade classes must be accessible across packages. */
    public static final class EmptyStreamCodec implements StreamCodec<RegistryFriendlyByteBuf, ItemLore> {
        public EmptyStreamCodec() {}
        @Override public ItemLore decode(RegistryFriendlyByteBuf buf) { return EMPTY; }
        @Override public void encode(RegistryFriendlyByteBuf buf, ItemLore value) {}
    }

    public static final class LazyCodec implements Codec<ItemLore> {
        public LazyCodec() {}

        @Override
        public <T> DataResult<Pair<ItemLore, T>> decode(DynamicOps<T> ops, T input) {
            try {
                Codec<ItemLore> codec = ItemLore.horizon$codec();
                if (codec == null) return DataResult.error(() -> "lore codec unavailable");
                return codec.decode(ops, input);
            } catch (Throwable t) {
                return DataResult.error(() -> "lore codec unavailable: " + t);
            }
        }

        @Override
        public <T> DataResult<T> encode(ItemLore input, DynamicOps<T> ops, T prefix) {
            try {
                Codec<ItemLore> codec = ItemLore.horizon$codec();
                if (codec == null) return DataResult.error(() -> "lore codec unavailable");
                return codec.encode(input, ops, prefix);
            } catch (Throwable t) {
                return DataResult.error(() -> "lore codec unavailable: " + t);
            }
        }
    }

    public ItemLore(List<Component> lines) {
        this(lines, lines);
    }

    public ItemLore {
        lines = horizon$copy(lines);
        styledLines = styledLines == null ? lines : horizon$copy(styledLines);
    }

    private static List<Component> horizon$copy(List<Component> list) {
        if (list == null || list.isEmpty()) return List.of();
        return Collections.unmodifiableList(new ArrayList<>(list));
    }

    public ItemLore withLineAdded(Component line) {
        if (line == null) return this;
        List<Component> newLines = new ArrayList<>(this.lines);
        List<Component> newStyled = new ArrayList<>(this.styledLines);
        if (newLines.size() >= MAX_LINES) {
            newLines.remove(0);
            if (!newStyled.isEmpty()) newStyled.remove(0);
        }
        newLines.add(line);
        newStyled.add(line);
        return new ItemLore(newLines, newStyled);
    }

    /** No-op tooltip hook in the facade (kept with vanilla's descriptor for mods that call it). */
    public void addToTooltip(Item.TooltipContext context, Consumer<Component> consumer, TooltipFlag flag,
                             DataComponentGetter getter) {
    }

    public static Codec<ItemLore> horizon$codec() {
        return CompoundTag.CODEC.xmap(ItemLore::horizon$fromTag, ItemLore::horizon$toTag);
    }

    private static ItemLore horizon$fromTag(CompoundTag tag) {
        if (tag == null) return EMPTY;
        List<Component> lines = new ArrayList<>();
        ListTag lineTags = tag.getListOrEmpty("lines");
        for (int i = 0; i < lineTags.size(); i++) {
            Component component = HorizonNbt.parseCustomName(lineTags.get(i));
            if (component != null) lines.add(component);
        }
        List<Component> styled = new ArrayList<>();
        ListTag styledTags = tag.getListOrEmpty("styled_lines");
        for (int i = 0; i < styledTags.size(); i++) {
            Component component = HorizonNbt.parseCustomName(styledTags.get(i));
            if (component != null) styled.add(component);
        }
        if (styled.isEmpty() && !lines.isEmpty()) styled = lines;
        return new ItemLore(lines, styled);
    }

    private static CompoundTag horizon$toTag(ItemLore lore) {
        CompoundTag tag = new CompoundTag();
        ListTag lines = new ListTag();
        if (lore != null && lore.lines() != null) {
            for (Component component : lore.lines()) {
                if (component != null) lines.add(HorizonNbt.componentTag(component));
            }
        }
        tag.put("lines", lines);
        ListTag styled = new ListTag();
        if (lore != null && lore.styledLines() != null) {
            for (Component component : lore.styledLines()) {
                if (component != null) styled.add(HorizonNbt.componentTag(component));
            }
        }
        tag.put("styled_lines", styled);
        return tag;
    }
}
