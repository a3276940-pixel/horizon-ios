package net.minecraft.client.renderer.block;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import dev.horizon.facade.HorizonBlockModel;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.color.block.BlockColors;
import net.minecraft.client.renderer.LightTexture;
import net.minecraft.client.renderer.block.model.BakedQuad;
import net.minecraft.client.renderer.block.model.BlockModelPart;
import net.minecraft.client.renderer.block.model.BlockStateModel;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.BlockAndTintGetter;
import net.minecraft.world.level.LightLayer;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;

/**
 * FACADE ModelBlockRenderer: renders a {@link BlockStateModel}'s parts into a {@link VertexConsumer}.
 * Vanilla bakes and caches chunk meshes in this class; the facade supplies a straightforward quad loop
 * (per-direction cull lists plus the unculled list) with block tints, directional shading, packed
 * per-quad light (including fed v3 block/sky light) and a real per-vertex ambient-occlusion pass for
 * cubic faces when the state, part and options allow it.
 */
public class ModelBlockRenderer {
    private static final Direction[] DIRECTIONS = Direction.values();
    private final BlockColors blockColors;

    public ModelBlockRenderer(BlockColors blockColors) {
        this.blockColors = blockColors != null ? blockColors : new BlockColors();
    }

    public void tesselateBlock(BlockAndTintGetter level, List<BlockModelPart> parts, BlockState state, BlockPos pos,
                               PoseStack pose, VertexConsumer consumer, boolean cull, int packedOverlay) {
        this.horizon$tesselate(level, parts, state, pos, pose, consumer, cull, packedOverlay, true);
    }

    private void horizon$tesselate(BlockAndTintGetter level, List<BlockModelPart> parts, BlockState state, BlockPos pos,
                                   PoseStack pose, VertexConsumer consumer, boolean cull, int packedOverlay, boolean allowAo) {
        if (parts == null || state == null || pose == null || consumer == null) return;
        try {
            int packedLight = horizon$packedLight(level, pos);
            for (BlockModelPart part : parts) {
                if (part == null) continue;
                boolean partAo = allowAo && horizon$usesAmbientOcclusion(state, part, level, pos);
                for (Direction direction : DIRECTIONS) {
                    if (cull && level != null && pos != null) {
                        try {
                            BlockState neighbor = level.getBlockState(pos.relative(direction));
                            if (!Block.shouldRenderFace(state, neighbor, direction)) continue;
                        } catch (Throwable ignored) {}
                    }
                    List<BakedQuad> quads = part.getQuads(direction);
                    if (quads == null || quads.isEmpty()) continue;
                    for (BakedQuad quad : quads) {
                        horizon$drawQuad(pose, consumer, quad, state, level, pos, packedLight, packedOverlay, direction, partAo);
                    }
                }
                List<BakedQuad> unculled = part.getQuads(null);
                if (unculled != null) {
                    for (BakedQuad quad : unculled) {
                        if (quad == null) continue;
                        horizon$drawQuad(pose, consumer, quad, state, level, pos, packedLight, packedOverlay, quad.direction(), partAo);
                    }
                }
            }
        } catch (Throwable ignored) {}
    }

    public boolean shouldRenderFace(BlockAndTintGetter level, BlockState state, boolean cull, Direction direction, BlockPos pos) {
        if (!cull) return true;
        try {
            if (level == null || state == null || direction == null || pos == null) return true;
            BlockState neighbor = level.getBlockState(pos.relative(direction));
            return Block.shouldRenderFace(state, neighbor, direction);
        } catch (Throwable ignored) {
            return true;
        }
    }

    /** Vanilla API compatibility: explicit AO pass, still gated by state emission/options. */
    public void tesselateWithAO(BlockAndTintGetter level, List<BlockModelPart> parts, BlockState state, BlockPos pos,
                                PoseStack pose, VertexConsumer consumer, boolean cull, int packedOverlay) {
        this.horizon$tesselate(level, parts, state, pos, pose, consumer, cull, packedOverlay, true);
    }

    /** Vanilla API compatibility: flat lighting pass with ambient occlusion disabled. */
    public void tesselateWithoutAO(BlockAndTintGetter level, List<BlockModelPart> parts, BlockState state, BlockPos pos,
                                   PoseStack pose, VertexConsumer consumer, boolean cull, int packedOverlay) {
        this.horizon$tesselate(level, parts, state, pos, pose, consumer, cull, packedOverlay, false);
    }

    public void renderModel(PoseStack.Pose pose, VertexConsumer consumer, BlockStateModel model, float red, float green,
                            float blue, int packedLight, int packedOverlay) {
        if (pose == null || consumer == null || model == null) return;
        try {
            List<BlockModelPart> parts = model.collectParts(RandomSource.create(42L));
            if (parts == null) return;
            for (BlockModelPart part : parts) {
                if (part == null) continue;
                for (Direction direction : DIRECTIONS) {
                    this.renderQuadList(pose, consumer, red, green, blue, part.getQuads(direction), packedLight, packedOverlay);
                }
                this.renderQuadList(pose, consumer, red, green, blue, part.getQuads(null), packedLight, packedOverlay);
            }
        } catch (Throwable ignored) {}
    }

    public void renderQuadList(PoseStack.Pose pose, VertexConsumer consumer, float red, float green, float blue,
                               List<BakedQuad> quads, int packedLight, int packedOverlay) {
        if (pose == null || consumer == null || quads == null) return;
        for (BakedQuad quad : quads) {
            if (quad == null) continue;
            try {
                float[] brightness = {1.0F, 1.0F, 1.0F, 1.0F};
                int light = HorizonBlockModel.horizon$light(quad, packedLight);
                int[] lightmap = {light, light, light, light};
                consumer.putBulkData(pose, quad, brightness, red, green, blue, 1.0F, lightmap, packedOverlay, true);
            } catch (Throwable ignored) {}
        }
    }

    /** Vanilla caching hooks; the facade has no chunk mesh cache to enable or clear. */
    public static void enableCaching() {}

    /** Vanilla caching hooks; the facade has no chunk mesh cache to clear. */
    public static void clearCache() {}

    /** Horizon: whether AO applies to {@code part}/{@code state} at {@code pos} for the current options. */
    public static boolean horizon$usesAmbientOcclusion(BlockState state, BlockModelPart part,
                                                       BlockAndTintGetter level, BlockPos pos) {
        if (state == null || part == null || level == null || pos == null) return false;
        try {
            if (state.getLightEmission() != 0) return false;
            if (!part.useAmbientOcclusion()) return false;
            Minecraft minecraft = Minecraft.getInstance();
            if (minecraft != null && minecraft.options != null && minecraft.options.ambientOcclusion() != null) {
                Boolean enabled = minecraft.options.ambientOcclusion().get();
                if (Boolean.FALSE.equals(enabled)) return false;
            }
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }

    /** Horizon: true when the quad is a full axis-aligned block face in {@code direction}. */
    public static boolean horizon$isCubicFace(BakedQuad quad, Direction direction) {
        if (quad == null || direction == null) return false;
        try {
            int[] vertices = quad.vertices();
            if (vertices == null || vertices.length < 32) return false;
            float minX = Float.POSITIVE_INFINITY, minY = Float.POSITIVE_INFINITY, minZ = Float.POSITIVE_INFINITY;
            float maxX = Float.NEGATIVE_INFINITY, maxY = Float.NEGATIVE_INFINITY, maxZ = Float.NEGATIVE_INFINITY;
            for (int i = 0; i < 4; i++) {
                int o = i * 8;
                float x = Float.intBitsToFloat(vertices[o]);
                float y = Float.intBitsToFloat(vertices[o + 1]);
                float z = Float.intBitsToFloat(vertices[o + 2]);
                if (!Float.isFinite(x) || !Float.isFinite(y) || !Float.isFinite(z)) return false;
                if (x < minX) minX = x;
                if (x > maxX) maxX = x;
                if (y < minY) minY = y;
                if (y > maxY) maxY = y;
                if (z < minZ) minZ = z;
                if (z > maxZ) maxZ = z;
            }
            final float eps = 1.0E-4F;
            return switch (direction) {
                case DOWN -> Math.abs(maxY - minY) <= eps && minY <= eps
                    && minX <= eps && maxX >= 1.0F - eps && minZ <= eps && maxZ >= 1.0F - eps;
                case UP -> Math.abs(maxY - minY) <= eps && maxY >= 1.0F - eps
                    && minX <= eps && maxX >= 1.0F - eps && minZ <= eps && maxZ >= 1.0F - eps;
                case NORTH -> Math.abs(maxZ - minZ) <= eps && minZ <= eps
                    && minX <= eps && maxX >= 1.0F - eps && minY <= eps && maxY >= 1.0F - eps;
                case SOUTH -> Math.abs(maxZ - minZ) <= eps && maxZ >= 1.0F - eps
                    && minX <= eps && maxX >= 1.0F - eps && minY <= eps && maxY >= 1.0F - eps;
                case WEST -> Math.abs(maxX - minX) <= eps && minX <= eps
                    && minY <= eps && maxY >= 1.0F - eps && minZ <= eps && maxZ >= 1.0F - eps;
                case EAST -> Math.abs(maxX - minX) <= eps && maxX >= 1.0F - eps
                    && minY <= eps && maxY >= 1.0F - eps && minZ <= eps && maxZ >= 1.0F - eps;
            };
        } catch (Throwable ignored) {
            return false;
        }
    }

    /**
     * Horizon: fills per-vertex {@code brightness[4]} (directional shade times AO) and
     * {@code lightmap[4]} (packed light, smooth-blended over corner cells for AO cubic faces).
     */
    public static void horizon$quadLighting(BakedQuad quad, BlockAndTintGetter level, BlockPos pos, Direction face,
                                            boolean aoEligible, int fallbackPackedLight,
                                            float[] brightness, int[] lightmap) {
        if (quad == null || brightness == null || brightness.length < 4 || lightmap == null || lightmap.length < 4) return;
        Direction direction = face != null ? face : quad.direction();
        if (direction == null) direction = Direction.UP;
        float directional = 1.0F;
        try {
            if (quad.shade()) {
                if (level != null) {
                    try {
                        directional = level.getShade(direction, true);
                    } catch (Throwable ignored) {
                        directional = 1.0F;
                    }
                    if (directional == 1.0F) directional = horizon$faceShade(direction);
                } else {
                    directional = horizon$faceShade(direction);
                }
            }
        } catch (Throwable ignored) {
            directional = 1.0F;
        }
        int baseLight;
        try {
            baseLight = HorizonBlockModel.horizon$light(quad, fallbackPackedLight);
        } catch (Throwable ignored) {
            baseLight = fallbackPackedLight;
        }
        boolean ao = aoEligible && HorizonBlockModel.horizon$ambientOcclusion(quad, true)
            && level != null && pos != null && horizon$isCubicFace(quad, direction);
        if (!ao) {
            for (int i = 0; i < 4; i++) {
                brightness[i] = directional;
                lightmap[i] = baseLight;
            }
            return;
        }
        try {
            BlockPos front = pos.relative(direction);
            int[] vertices = quad.vertices();
            int centerLight = horizon$packedLight(level, front);
            float centerShade = horizon$shadeBrightness(level, front);
            for (int i = 0; i < 4; i++) {
                int o = i * 8;
                float x = vertices != null && vertices.length >= o + 3 ? Float.intBitsToFloat(vertices[o]) : 0.5F;
                float y = vertices != null && vertices.length >= o + 3 ? Float.intBitsToFloat(vertices[o + 1]) : 0.5F;
                float z = vertices != null && vertices.length >= o + 3 ? Float.intBitsToFloat(vertices[o + 2]) : 0.5F;
                if (!Float.isFinite(x)) x = 0.5F;
                if (!Float.isFinite(y)) y = 0.5F;
                if (!Float.isFinite(z)) z = 0.5F;
                Direction tangent1;
                Direction tangent2;
                switch (direction) {
                    case DOWN, UP -> {
                        tangent1 = x < 0.5F ? Direction.WEST : Direction.EAST;
                        tangent2 = z < 0.5F ? Direction.NORTH : Direction.SOUTH;
                    }
                    case NORTH, SOUTH -> {
                        tangent1 = x < 0.5F ? Direction.WEST : Direction.EAST;
                        tangent2 = y < 0.5F ? Direction.DOWN : Direction.UP;
                    }
                    case WEST, EAST -> {
                        tangent1 = z < 0.5F ? Direction.NORTH : Direction.SOUTH;
                        tangent2 = y < 0.5F ? Direction.DOWN : Direction.UP;
                    }
                    default -> {
                        tangent1 = Direction.WEST;
                        tangent2 = Direction.NORTH;
                    }
                }
                BlockPos side1 = front.relative(tangent1);
                BlockPos side2 = front.relative(tangent2);
                BlockPos corner = side1.relative(tangent2);
                float smooth = (centerShade + horizon$shadeBrightness(level, side1)
                    + horizon$shadeBrightness(level, side2) + horizon$shadeBrightness(level, corner)) * 0.25F;
                brightness[i] = Math.max(0.0F, Math.min(1.0F, smooth * directional));
                int light1 = horizon$packedLight(level, side1);
                int light2 = horizon$packedLight(level, side2);
                int lightCorner = horizon$packedLight(level, corner);
                int blended = horizon$blendLight(light1, light2, lightCorner, centerLight);
                lightmap[i] = HorizonBlockModel.horizon$light(quad, blended);
            }
        } catch (Throwable ignored) {
            for (int i = 0; i < 4; i++) {
                brightness[i] = directional;
                lightmap[i] = baseLight;
            }
        }
    }

    private static float horizon$shadeBrightness(BlockAndTintGetter level, BlockPos pos) {
        try {
            BlockState state = level.getBlockState(pos);
            if (state == null) return 1.0F;
            return state.getShadeBrightness(level, pos);
        } catch (Throwable ignored) {
            return 1.0F;
        }
    }

    private static int horizon$blendLight(int a, int b, int c, int center) {
        if (a == 0) a = center;
        if (b == 0) b = center;
        if (c == 0) c = center;
        return (a + b + c + center) >> 2 & 0x00FF00FF;
    }

    private void horizon$drawQuad(PoseStack pose, VertexConsumer consumer, BakedQuad quad, BlockState state,
                                  BlockAndTintGetter level, BlockPos pos, int packedLight, int packedOverlay,
                                  Direction face, boolean aoEligible) {
        if (quad == null || pose == null || consumer == null) return;
        try {
            float red = 1.0F;
            float green = 1.0F;
            float blue = 1.0F;
            int tint = quad.tintIndex();
            if (tint >= 0) {
                int color = this.blockColors.getColor(state, level, pos, tint);
                if (color != -1) {
                    red = ((color >> 16) & 255) / 255.0F;
                    green = ((color >> 8) & 255) / 255.0F;
                    blue = (color & 255) / 255.0F;
                }
            }
            float[] brightness = new float[4];
            int[] lightmap = new int[4];
            horizon$quadLighting(quad, level, pos, face, aoEligible, packedLight, brightness, lightmap);
            consumer.putBulkData(pose.last(), quad, brightness, red, green, blue, 1.0F, lightmap, packedOverlay, true);
        } catch (Throwable ignored) {}
    }

    public static float horizon$faceShade(Direction direction) {
        if (direction == null) return 1.0F;
        return switch (direction) {
            case DOWN -> 0.5F;
            case UP -> 1.0F;
            case NORTH, SOUTH -> 0.8F;
            case WEST, EAST -> 0.6F;
        };
    }

    public static int horizon$packedLight(BlockAndTintGetter level, BlockPos pos) {
        if (pos == null) return 0;
        int block = 0;
        int sky = 0;
        if (level != null) {
            try {
                block = level.getBrightness(LightLayer.BLOCK, pos);
                sky = level.getBrightness(LightLayer.SKY, pos);
            } catch (Throwable ignored) {}
        }
        try {
            return LightTexture.pack(block, sky);
        } catch (Throwable ignored) {
            return 0;
        }
    }
}
