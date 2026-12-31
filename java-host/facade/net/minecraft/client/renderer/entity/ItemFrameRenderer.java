package net.minecraft.client.renderer.entity;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.entity.state.ItemFrameRenderState;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.entity.decoration.ItemFrame;
import net.minecraft.world.item.ItemStack;

/** FACADE ItemFrameRenderer: keeps the itemRenderDistanceSq field / isRenderItem method used by mods. */
public class ItemFrameRenderer<T extends ItemFrame> extends EntityRenderer<T, ItemFrameRenderState> {
    private double itemRenderDistanceSq = 64.0;

    public ItemFrameRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public ItemFrameRenderState createRenderState() {
        return new ItemFrameRenderState();
    }

    @Override
    public void extractRenderState(T entity, ItemFrameRenderState state, float partialTick) {
        super.extractRenderState(entity, state, partialTick);
        if (entity == null || state == null) return;
        try {
            ItemStack item = entity.getItem();
            state.item = item != null ? item : ItemStack.EMPTY;
            state.pos = entity.blockPosition();
            Direction direction = entity.getDirection();
            state.direction = direction != null ? direction : Direction.NORTH;
            state.isGlow = entity.getType() != null && "minecraft:glow_item_frame".equals(entity.getType().horizon$id());
        } catch (Throwable ignored) {
            // keep the base state
        }
    }

    @Override
    public void render(ItemFrameRenderState state, PoseStack poseStack, MultiBufferSource bufferSource, int packedLight) {
        if (state == null) return;
        if (this.isRenderItem(state)) {
            super.render(state, poseStack, bufferSource, packedLight);
        }
    }

    @Override
    protected int getBlockLightLevel(T entity, BlockPos pos) {
        return super.getBlockLightLevel(entity, pos);
    }

    private boolean isRenderItem(ItemFrameRenderState state) {
        if (state == null) return false;
        if (state.horizon$schematic) return true;
        return state.distanceToCameraSq <= this.itemRenderDistanceSq;
    }
}
