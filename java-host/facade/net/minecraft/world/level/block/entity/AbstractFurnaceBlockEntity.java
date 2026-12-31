package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE AbstractFurnaceBlockEntity: input/fuel/result slots from the snapshot payload. */
public abstract class AbstractFurnaceBlockEntity extends BaseContainerBlockEntity {
    /** Recipe usage counts for the XP calc mods read (empty: the snapshot does not carry furnace progress). */
    @SuppressWarnings("rawtypes")
    public final it.unimi.dsi.fastutil.objects.Reference2IntOpenHashMap recipesUsed =
        new it.unimi.dsi.fastutil.objects.Reference2IntOpenHashMap();

    protected AbstractFurnaceBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) {
        super(type, pos, state);
    }
    protected AbstractFurnaceBlockEntity() { super(); }

    @Override public int getContainerSize() {
        return this.horizonItems.isEmpty() ? 3 : this.horizonItems.size();
    }
    public int[] getSlotsForFace(net.minecraft.core.Direction side) { return new int[]{0, 1, 2}; }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        // 1.21.5 vanilla key names; the snapshot carries neither cook nor burn progress.
        tag.putShort("cooking_time_spent", (short) 0);
        tag.putShort("cooking_total_time", (short) 0);
        tag.putShort("lit_time_remaining", (short) 0);
        tag.putShort("lit_total_time", (short) 0);
        if (!this.recipesUsed.isEmpty()) {
            CompoundTag used = new CompoundTag();
            for (Object key : this.recipesUsed.keySet()) {
                if (key instanceof ResourceKey<?> rk) {
                    used.putInt(rk.location().toString(), this.recipesUsed.getInt(key));
                }
            }
            if (!used.isEmpty()) tag.put("RecipesUsed", used);
        }
    }
}
