package net.minecraft.client.renderer.block;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import dev.horizon.facade.HorizonBlockModel;
import dev.horizon.facade.HorizonWorld;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.color.block.BlockColors;
import net.minecraft.client.renderer.ItemBlockRenderTypes;
import net.minecraft.client.renderer.LightTexture;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.RenderType;
import net.minecraft.client.renderer.SpecialBlockModelRenderer;
import net.minecraft.client.renderer.block.model.BakedQuad;
import net.minecraft.client.renderer.block.model.BlockModelPart;
import net.minecraft.client.renderer.block.model.BlockStateModel;
import net.minecraft.client.resources.model.ModelManager;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.util.RandomSource;
import net.minecraft.world.item.ItemDisplayContext;
import net.minecraft.world.level.BlockAndTintGetter;
import net.minecraft.world.level.LightLayer;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.RenderShape;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.FluidState;

/**
 * FACADE BlockRenderDispatcher: wires the model shaper, liquid renderer, special block renderer and
 * single-block drawing to Horizon's facade models. Litematica's schematic renderer and MaLiLib's block
 * icons ask it for block models; batched and single-block drawing emit the model's quads through the
 * given consumer with block tints, directional shading, face culling (batched path) and special/liquid
 * fallbacks.
 */
public class BlockRenderDispatcher {
    private static final Direction[] DIRECTIONS = Direction.values();
    /** OverlayTexture.NO_OVERLAY is 0; kept as a literal so no facade stub is touched. */
    private static final int NO_OVERLAY = 0;

    private final BlockModelShaper blockModelShaper;
    private final LiquidBlockRenderer liquidBlockRenderer = new LiquidBlockRenderer();
    private final ModelBlockRenderer modelRenderer = new ModelBlockRenderer(new BlockColors());
    private final SpecialBlockModelRenderer specialBlockModelRenderer;

    public BlockRenderDispatcher() {
        ModelManager manager = null;
        try {
            Minecraft minecraft = Minecraft.getInstance();
            if (minecraft != null) manager = minecraft.getModelManager();
        } catch (Throwable ignored) {}
        if (manager == null) manager = new ModelManager();
        this.blockModelShaper = manager.getBlockModelShaper();
        SpecialBlockModelRenderer special = null;
        try {
            if (manager.specialBlockModelRenderer() != null) {
                special = manager.specialBlockModelRenderer().get();
            }
        } catch (Throwable ignored) {}
        this.specialBlockModelRenderer = special != null ? special : SpecialBlockModelRenderer.EMPTY;
    }

    public BlockModelShaper getBlockModelShaper() {
        return this.blockModelShaper;
    }

    public BlockStateModel getBlockModel(BlockState state) {
        return this.blockModelShaper.getBlockModel(state);
    }

    public ModelBlockRenderer getModelRenderer() {
        return this.modelRenderer;
    }

    public void renderLiquid(BlockPos pos, BlockAndTintGetter level, VertexConsumer consumer, BlockState state, FluidState fluid) {
        try {
            this.liquidBlockRenderer.tesselate(level, pos, consumer, state, fluid);
        } catch (Throwable ignored) {}
    }

    public void renderBatched(BlockState state, BlockPos pos, BlockAndTintGetter level, PoseStack pose,
                              VertexConsumer consumer, boolean cull, List<BlockModelPart> parts) {
        if (state == null || pose == null || consumer == null) return;
        try {
            if (state.isAir() || state.getRenderShape() == RenderShape.INVISIBLE) return;
            Block block = state.getBlock();
            boolean special = this.specialBlockModelRenderer.horizon$handles(state, block);
            int drawn = 0;
            int packedLight = horizon$packedLight(level, pos);
            if (!special) {
                List<BlockModelPart> modelParts = parts;
                try {
                    if (modelParts == null || modelParts.isEmpty()) {
                        BlockStateModel model = this.getBlockModel(state);
                        if (model != null) {
                            long seed = pos != null
                                ? HorizonBlockModel.horizon$positionSeed(pos.getX(), pos.getY(), pos.getZ())
                                : 42L;
                            modelParts = model.collectParts(RandomSource.create(seed));
                        }
                    }
                } catch (Throwable ignored) {
                    modelParts = null;
                }
                if (modelParts != null) {
                    for (BlockModelPart part : modelParts) {
                        if (part == null) continue;
                        boolean partAo = ModelBlockRenderer.horizon$usesAmbientOcclusion(state, part, level, pos);
                        for (Direction direction : DIRECTIONS) {
                            List<BakedQuad> quads = part.getQuads(direction);
                            if (quads == null || quads.isEmpty()) continue;
                            if (cull && level != null && pos != null) {
                                try {
                                    BlockState neighbor = level.getBlockState(pos.relative(direction));
                                    if (!Block.shouldRenderFace(state, neighbor, direction)) continue;
                                } catch (Throwable ignored) {}
                            }
                            for (BakedQuad quad : quads) {
                                if (quad == null) continue;
                                horizon$drawQuad(pose, consumer, quad, state, level, pos, packedLight, NO_OVERLAY, direction, partAo);
                                drawn++;
                            }
                        }
                        List<BakedQuad> unculled = part.getQuads(null);
                        if (unculled != null) {
                            for (BakedQuad quad : unculled) {
                                if (quad == null) continue;
                                horizon$drawQuad(pose, consumer, quad, state, level, pos, packedLight, NO_OVERLAY, quad.direction(), partAo);
                                drawn++;
                            }
                        }
                    }
                }
            }
            if (special && block != null) {
                try {
                    this.specialBlockModelRenderer.horizon$renderInto(state, block, pos, pose, consumer, packedLight, NO_OVERLAY);
                    drawn++;
                } catch (Throwable ignored) {}
            }
            if (drawn == 0 && !special && block != null) {
                try {
                    if (state.horizon$renderShape() == 2) {
                        this.specialBlockModelRenderer.horizon$renderDefaultInto(block, pose, consumer, packedLight, NO_OVERLAY);
                        drawn++;
                    }
                } catch (Throwable ignored) {}
            }
            if (drawn == 0) {
                try {
                    FluidState fluid = state.getFluidState();
                    if (fluid != null && !fluid.isEmpty()) {
                        this.liquidBlockRenderer.horizon$tesselate(level, pos, consumer, state, fluid, pose);
                    }
                } catch (Throwable ignored) {}
            }
        } catch (Throwable ignored) {}
    }

    public void renderBreakingTexture(BlockState state, BlockPos pos, BlockAndTintGetter level, PoseStack pose,
                                      VertexConsumer consumer) {
    }

    public void renderSingleBlock(BlockState state, PoseStack pose, MultiBufferSource buffers, int packedLight, int packedOverlay) {
        if (state == null || pose == null || buffers == null) return;
        try {
            if (state.isAir() || state.getRenderShape() == RenderShape.INVISIBLE) return;
            Block block = state.getBlock();
            boolean special = this.specialBlockModelRenderer.horizon$handles(state, block);
            int drawn = 0;
            if (!special) {
                RenderType renderType = ItemBlockRenderTypes.getRenderType(state);
                VertexConsumer consumer = buffers.getBuffer(renderType);
                if (consumer != null) {
                    BlockStateModel model = this.getBlockModel(state);
                    if (model != null) {
                        List<BlockModelPart> parts = model.collectParts(RandomSource.create(42L));
                        if (parts != null) {
                            for (BlockModelPart part : parts) {
                                if (part == null) continue;
                                for (Direction direction : DIRECTIONS) {
                                    List<BakedQuad> quads = part.getQuads(direction);
                                    if (quads == null) continue;
                                    for (BakedQuad quad : quads) {
                                        if (quad == null) continue;
                                        horizon$drawQuad(pose, consumer, quad, state, null, null, packedLight, packedOverlay, direction, false);
                                        drawn++;
                                    }
                                }
                                List<BakedQuad> unculled = part.getQuads(null);
                                if (unculled == null) continue;
                                for (BakedQuad quad : unculled) {
                                    if (quad == null) continue;
                                    horizon$drawQuad(pose, consumer, quad, state, null, null, packedLight, packedOverlay, quad.direction(), false);
                                    drawn++;
                                }
                            }
                        }
                    }
                }
            }
            if (special && block != null) {
                try {
                    this.specialBlockModelRenderer.renderByState(state, block, ItemDisplayContext.NONE, pose, buffers, packedLight, packedOverlay);
                    drawn++;
                } catch (Throwable ignored) {}
            }
            if (drawn == 0 && !special && block != null) {
                try {
                    if (state.horizon$renderShape() == 2) {
                        this.specialBlockModelRenderer.renderByBlock(block, ItemDisplayContext.NONE, pose, buffers, packedLight, packedOverlay);
                        drawn++;
                    }
                } catch (Throwable ignored) {}
            }
            if (drawn == 0) {
                try {
                    FluidState fluid = state.getFluidState();
                    if (fluid != null && !fluid.isEmpty()) {
                        RenderType fluidType = ItemBlockRenderTypes.getRenderLayer(fluid);
                        if (fluidType == null) fluidType = ItemBlockRenderTypes.getRenderType(state);
                        VertexConsumer fluidConsumer = buffers.getBuffer(fluidType);
                        if (fluidConsumer != null) {
                            this.liquidBlockRenderer.horizon$tesselate(null, null, fluidConsumer, state, fluid, pose);
                        }
                    }
                } catch (Throwable ignored) {}
            }
        } catch (Throwable ignored) {}
    }

    private static void horizon$drawQuad(PoseStack pose, VertexConsumer consumer, BakedQuad quad, BlockState state,
                                         BlockAndTintGetter level, BlockPos pos, int packedLight, int packedOverlay,
                                         Direction face, boolean aoEligible) {
        if (quad == null || pose == null || consumer == null) return;
        try {
            float r = 1.0F;
            float g = 1.0F;
            float b = 1.0F;
            int tintIndex = quad.tintIndex();
            if (tintIndex >= 0) {
                int color = horizon$tintColor(state, level, pos, tintIndex);
                if (color != -1) {
                    r = ((color >> 16) & 255) / 255.0F;
                    g = ((color >> 8) & 255) / 255.0F;
                    b = (color & 255) / 255.0F;
                }
            }
            float[] brightness = new float[4];
            int[] lightmap = new int[4];
            ModelBlockRenderer.horizon$quadLighting(quad, level, pos, face, aoEligible, packedLight, brightness, lightmap);
            consumer.putBulkData(pose.last(), quad, brightness, r, g, b, 1.0F, lightmap, packedOverlay, true);
        } catch (Throwable ignored) {}
    }

    private static int horizon$tintColor(BlockState state, BlockAndTintGetter level, BlockPos pos, int tintIndex) {
        if (state == null || tintIndex < 0) return -1;
        try {
            Minecraft minecraft = Minecraft.getInstance();
            BlockColors colors = minecraft != null ? minecraft.getBlockColors() : null;
            if (colors == null) colors = new BlockColors();
            return colors.getColor(state, level, pos, tintIndex);
        } catch (Throwable ignored) {
            try {
                return new BlockColors().getColor(state, level, pos, tintIndex);
            } catch (Throwable ignored2) {
                return -1;
            }
        }
    }

    static int horizon$packedLight(BlockAndTintGetter level, BlockPos pos) {
        if (pos == null) return 0;
        int block = 0;
        int sky = 0;
        if (level != null) {
            try {
                block = level.getBrightness(LightLayer.BLOCK, pos);
                sky = level.getBrightness(LightLayer.SKY, pos);
            } catch (Throwable ignored) {}
        }
        if (block == 0 && sky == 0) {
            try {
                int raw = HorizonWorld.getPackedLight(pos.getX(), pos.getY(), pos.getZ());
                block = raw & 15;
                sky = (raw >> 4) & 15;
            } catch (Throwable ignored) {}
        }
        try {
            return LightTexture.pack(block, sky);
        } catch (Throwable ignored) {
            return 0;
        }
    }
}
