package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonNbt;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderLookup;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.Nameable;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE BannerBlockEntity: base colour, pattern layers and custom name from the snapshot payload. */
public class BannerBlockEntity extends BlockEntity implements Nameable {
    public static final int MAX_PATTERNS = 6;
    private BannerPatternLayers patterns = BannerPatternLayers.EMPTY;
    private DyeColor baseColor = DyeColor.WHITE;
    private Component customName;

    public BannerBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    public BannerBlockEntity(BlockPos pos, BlockState state, DyeColor color) { this(pos, state); this.baseColor = color; }
    protected BannerBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected BannerBlockEntity() { super(); }

    public BannerPatternLayers getPatterns() { return this.patterns; }
    public DyeColor getBaseColor() { return this.baseColor; }
    @Override public Component getName() {
        return this.customName != null ? this.customName : Component.translatable("block.minecraft.banner");
    }
    @Override public Component getCustomName() { return this.customName; }
    public void setCustomName(Component name) { this.customName = name; }
    public ItemStack getItem() { return ItemStack.EMPTY; }

    public void horizon$configure(BannerPatternLayers patterns, DyeColor baseColor, String name) {
        this.patterns = patterns != null ? patterns : BannerPatternLayers.EMPTY;
        this.baseColor = baseColor != null ? baseColor : DyeColor.WHITE;
        this.customName = name != null && !name.isEmpty() ? Component.literal(name) : null;
    }

    private static BannerPattern horizon$pattern(String id) {
        ResourceLocation rl = ResourceLocation.tryParse(id);
        String path = rl != null ? rl.getPath() : id;
        return new BannerPattern(rl, "block.minecraft.banner." + path);
    }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null) return;
        if (tag.contains("CustomName")) {
            Component name = HorizonNbt.parseCustomName(tag.get("CustomName"));
            if (name != null) this.customName = name;
        }
        if (tag.contains("Base")) {
            int base = tag.getIntOr("Base", this.baseColor != null ? this.baseColor.getId() : 0);
            DyeColor color = DyeColor.byId(base);
            if (color != null) this.baseColor = color;
        }
        List<BannerPatternLayers.Layer> layers = new ArrayList<>();
        if (tag.contains("patterns")) {
            ListTag list = tag.getListOrEmpty("patterns");
            for (int i = 0; i < list.size(); i++) {
                CompoundTag entry = list.getCompoundOrEmpty(i);
                String pattern = entry.getStringOr("pattern", "");
                if (pattern.isEmpty()) continue;
                DyeColor color = DyeColor.WHITE;
                String colorName = entry.getStringOr("color", "");
                for (DyeColor candidate : DyeColor.values()) {
                    if (candidate.getName().equalsIgnoreCase(colorName)) { color = candidate; break; }
                }
                layers.add(new BannerPatternLayers.Layer(Holder.direct(horizon$pattern(pattern)), color));
            }
            if (!layers.isEmpty()) this.patterns = new BannerPatternLayers(layers);
        } else if (tag.contains("Patterns")) {
            ListTag list = tag.getListOrEmpty("Patterns");
            for (int i = 0; i < list.size(); i++) {
                CompoundTag entry = list.getCompoundOrEmpty(i);
                String pattern = entry.getStringOr("Pattern", "");
                if (pattern.isEmpty()) continue;
                DyeColor color = DyeColor.byId(entry.getIntOr("Color", 0));
                if (color == null) color = DyeColor.WHITE;
                layers.add(new BannerPatternLayers.Layer(Holder.direct(horizon$pattern(pattern)), color));
            }
            if (!layers.isEmpty()) this.patterns = new BannerPatternLayers(layers);
        }
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        int base = this.baseColor != null ? this.baseColor.getId() : DyeColor.WHITE.getId();
        tag.putInt("Base", base);
        tag.put("Patterns", HorizonNbt.legacyBannerPatternsTag(this.patterns));
        if (this.patterns != null && !this.patterns.layers().isEmpty()) {
            // 1.21.5 vanilla shape: list of {pattern: <registry id>, color: <dye name>}.
            tag.put("patterns", HorizonNbt.bannerPatternsTag(this.patterns));
        }
        if (this.customName != null) HorizonNbt.putComponent(tag, "CustomName", this.customName);
    }
}
