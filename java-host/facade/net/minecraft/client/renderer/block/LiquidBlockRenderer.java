package net.minecraft.client.renderer.block;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import java.util.Locale;
import net.minecraft.client.color.block.BlockColors;
import net.minecraft.client.renderer.BiomeColors;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.level.BlockAndTintGetter;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE LiquidBlockRenderer: emits a real fluid box (top, bottom and side quads textured with
 * {@code block/water_still}/{@code block/lava_still} and {@code block/water_flow}/{@code block/lava_flow})
 * for schematic and single-block rendering.
 *
 * <p>The vanilla {@link #tesselate} entry point emits block-local geometry offset by {@code pos} when a
 * position is given; {@link #horizon$tesselate} additionally accepts the caller's {@link PoseStack} so
 * {@link BlockRenderDispatcher}'s batched and single-block paths can place fluids exactly like model
 * quads. Fluid height comes from the state's own height/amount and falling flag, with vanilla's
 * weighted corner-height average; faces toward equal fluid or full solid neighbours are skipped when a
 * level is available. Water colour goes through {@link BiomeColors#getAverageWaterColor} when a level
 * is available.
 */
public class LiquidBlockRenderer {
    private static final Direction[] HORIZONTALS = {Direction.NORTH, Direction.SOUTH, Direction.WEST, Direction.EAST};
    private static final float SURFACE_EPSILON = 0.001F;

    public LiquidBlockRenderer() {}

    public void tesselate(BlockAndTintGetter level, BlockPos pos, VertexConsumer consumer, BlockState state, FluidState fluid) {
        this.horizon$tesselate(level, pos, consumer, state, fluid, null);
    }

    /** Horizon: tesselate at block-local coordinates transformed by {@code pose} (or offset by pos when pose is null). */
    public void horizon$tesselate(BlockAndTintGetter level, BlockPos pos, VertexConsumer consumer, BlockState state,
                                  FluidState fluid, PoseStack pose) {
        if (consumer == null || fluid == null) return;
        try {
            if (fluid.isEmpty()) return;
            Fluid type = null;
            try {
                type = fluid.getType();
            } catch (Throwable ignored) {}
            String family = "";
            String fluidId = "";
            try {
                if (type != null) {
                    family = type.horizon$family();
                    fluidId = type.horizon$id();
                }
            } catch (Throwable ignored) {}
            String norm = (String.valueOf(family) + " " + String.valueOf(fluidId)).toLowerCase(Locale.ROOT);
            boolean lava = norm.contains("lava");
            boolean water = norm.contains("water");

            TextureAtlasSprite stillSprite = null;
            TextureAtlasSprite flowSprite = null;
            try {
                stillSprite = TextureAtlasSprite.horizon$of(
                    ResourceLocation.withDefaultNamespace(lava ? "block/lava_still" : "block/water_still"));
            } catch (Throwable ignored) {}
            try {
                flowSprite = TextureAtlasSprite.horizon$of(
                    ResourceLocation.withDefaultNamespace(lava ? "block/lava_flow" : "block/water_flow"));
            } catch (Throwable ignored) {}
            if (flowSprite == null) flowSprite = stillSprite;
            if (stillSprite == null) stillSprite = flowSprite;
            if (stillSprite == null) stillSprite = TextureAtlasSprite.horizon$of(null);
            if (flowSprite == null) flowSprite = stillSprite;

            Vec3 flow = Vec3.ZERO;
            if (level != null && pos != null) {
                try {
                    Vec3 got = fluid.getFlow(level, pos);
                    if (got != null) flow = got;
                } catch (Throwable ignored) {}
            }
            boolean flowing = flow.x * flow.x + flow.y * flow.y + flow.z * flow.z > 1.0E-4;

            int color = 0xFFFFFF;
            if (water) {
                color = BlockColors.HORIZON_WATER_COLOR;
                boolean resolved = false;
                if (level != null && pos != null) {
                    try {
                        color = BiomeColors.getAverageWaterColor(level, pos) & 0xFFFFFF;
                        resolved = true;
                    } catch (Throwable ignored) {
                        resolved = false;
                    }
                }
                if (!resolved) {
                    try {
                        net.minecraft.core.Holder<net.minecraft.world.level.biome.Biome> holder = null;
                        if (level instanceof net.minecraft.world.level.Level l && pos != null) {
                            holder = l.getBiome(pos);
                        }
                        if ((holder == null || holder.value() == null) && pos != null) {
                            holder = dev.horizon.facade.HorizonWorld.getBiome(pos);
                        }
                        if (holder != null && holder.value() != null) {
                            color = holder.value().getWaterColor();
                        }
                    } catch (Throwable ignored) {}
                }
            }
            float cr = ((color >> 16) & 255) / 255.0F;
            float cg = ((color >> 8) & 255) / 255.0F;
            float cb = (color & 255) / 255.0F;

            float h = -1.0F;
            try {
                h = (level != null && pos != null) ? fluid.getHeight(level, pos) : fluid.getOwnHeight();
            } catch (Throwable ignored) {
                h = -1.0F;
            }
            if (!Float.isFinite(h) || h <= 0.0F) {
                try {
                    h = fluid.getOwnHeight();
                } catch (Throwable ignored) {}
            }
            if (!Float.isFinite(h) || h <= 0.0F) h = 8.0F / 9.0F;
            boolean falling = false;
            try {
                falling = fluid.horizon$isFalling();
            } catch (Throwable ignored) {}
            if (falling) h = 1.0F;

            boolean aboveSame = false;
            boolean belowSame = false;
            boolean belowSolid = false;
            boolean[] sideBlocked = new boolean[6];
            if (level != null && pos != null) {
                try {
                    BlockState above = level.getBlockState(pos.above());
                    if (above != null) aboveSame = isSameFluid(fluid, above.getFluidState());
                } catch (Throwable ignored) {}
                try {
                    BlockState below = level.getBlockState(pos.below());
                    if (below != null) {
                        belowSame = isSameFluid(fluid, below.getFluidState());
                        belowSolid = below.isSolidRender();
                    }
                } catch (Throwable ignored) {}
                for (Direction direction : HORIZONTALS) {
                    try {
                        BlockState neighbor = level.getBlockState(pos.relative(direction));
                        if (neighbor != null) {
                            boolean same = isSameFluid(fluid, neighbor.getFluidState());
                            sideBlocked[direction.ordinal()] = same || neighbor.isSolidRender();
                        }
                    } catch (Throwable ignored) {}
                }
            }
            float ownHeight = h;
            try {
                float oh = fluid.getOwnHeight();
                if (Float.isFinite(oh) && oh > 0.0F) ownHeight = oh;
            } catch (Throwable ignored) {}
            if (falling) ownHeight = 1.0F;
            ownHeight = Math.max(1.0F / 9.0F, Math.min(1.0F, ownHeight));
            if (aboveSame) h = 1.0F;
            h = Math.max(1.0F / 9.0F, Math.min(1.0F, h));

            float h00 = h;
            float h01 = h;
            float h10 = h;
            float h11 = h;
            if (aboveSame || falling) {
                h00 = 1.0F;
                h01 = 1.0F;
                h10 = 1.0F;
                h11 = 1.0F;
            } else if (level != null && pos != null) {
                h00 = cornerHeight(level, pos, fluid, ownHeight, 0, 0);
                h01 = cornerHeight(level, pos, fluid, ownHeight, 0, 1);
                h10 = cornerHeight(level, pos, fluid, ownHeight, 1, 0);
                h11 = cornerHeight(level, pos, fluid, ownHeight, 1, 1);
            }
            float t00 = Math.max(0.0F, h00 - SURFACE_EPSILON);
            float t01 = Math.max(0.0F, h01 - SURFACE_EPSILON);
            float t10 = Math.max(0.0F, h10 - SURFACE_EPSILON);
            float t11 = Math.max(0.0F, h11 - SURFACE_EPSILON);

            float ox = 0.0F;
            float oy = 0.0F;
            float oz = 0.0F;
            if (pose == null && pos != null) {
                ox = pos.getX();
                oy = pos.getY();
                oz = pos.getZ();
            }
            int baseLight = getLightColor(level, pos);
            int topLight = pos != null ? getLightColor(level, pos.above()) : baseLight;
            int bottomLight = pos != null ? getLightColor(level, pos.below()) : baseLight;
            TextureAtlasSprite topSprite = flowing ? flowSprite : stillSprite;

            if (!aboveSame) {
                int[] quadLight = {topLight, topLight, topLight, topLight};
                emitQuad(consumer, pose, ox, oy, oz, quadLight, topSprite, cr, cg, cb, 1.0F, 0.0F, 1.0F, 0.0F,
                    new float[]{0.0F, 0.0F, 1.0F, 1.0F},
                    new float[]{t00, t01, t11, t10},
                    new float[]{0.0F, 1.0F, 1.0F, 0.0F},
                    new float[]{topSprite.getU(0.0F), topSprite.getU(0.0F), topSprite.getU(1.0F), topSprite.getU(1.0F)},
                    new float[]{topSprite.getV(0.0F), topSprite.getV(1.0F), topSprite.getV(1.0F), topSprite.getV(0.0F)});
            }
            if (!belowSame && !belowSolid) {
                int[] quadLight = {bottomLight, bottomLight, bottomLight, bottomLight};
                emitQuad(consumer, pose, ox, oy, oz, quadLight, stillSprite, cr, cg, cb, 0.5F, 0.0F, -1.0F, 0.0F,
                    new float[]{0.0F, 1.0F, 1.0F, 0.0F},
                    new float[]{0.0F, 0.0F, 0.0F, 0.0F},
                    new float[]{0.0F, 0.0F, 1.0F, 1.0F},
                    new float[]{stillSprite.getU(0.0F), stillSprite.getU(1.0F), stillSprite.getU(1.0F), stillSprite.getU(0.0F)},
                    new float[]{stillSprite.getV(0.0F), stillSprite.getV(0.0F), stillSprite.getV(1.0F), stillSprite.getV(1.0F)});
            }
            float fu0 = flowSprite.getU(0.0F);
            float fu1 = flowSprite.getU(1.0F);
            float fv0 = flowSprite.getV(0.0F);
            float fBottom00 = flowSprite.getV(Math.min(1.0F, h00));
            float fBottom01 = flowSprite.getV(Math.min(1.0F, h01));
            float fBottom10 = flowSprite.getV(Math.min(1.0F, h10));
            float fBottom11 = flowSprite.getV(Math.min(1.0F, h11));
            if (!sideBlocked[Direction.NORTH.ordinal()]) {
                int sideLight = pos != null ? getLightColor(level, pos.relative(Direction.NORTH)) : baseLight;
                int[] quadLight = {sideLight, sideLight, sideLight, sideLight};
                emitQuad(consumer, pose, ox, oy, oz, quadLight, flowSprite, cr, cg, cb, 0.8F, 0.0F, 0.0F, -1.0F,
                    new float[]{0.0F, 0.0F, 1.0F, 1.0F},
                    new float[]{0.0F, t00, t10, 0.0F},
                    new float[]{0.0F, 0.0F, 0.0F, 0.0F},
                    new float[]{fu0, fu0, fu1, fu1},
                    new float[]{fBottom00, fv0, fv0, fBottom10});
            }
            if (!sideBlocked[Direction.SOUTH.ordinal()]) {
                int sideLight = pos != null ? getLightColor(level, pos.relative(Direction.SOUTH)) : baseLight;
                int[] quadLight = {sideLight, sideLight, sideLight, sideLight};
                emitQuad(consumer, pose, ox, oy, oz, quadLight, flowSprite, cr, cg, cb, 0.8F, 0.0F, 0.0F, 1.0F,
                    new float[]{1.0F, 1.0F, 0.0F, 0.0F},
                    new float[]{0.0F, t11, t01, 0.0F},
                    new float[]{1.0F, 1.0F, 1.0F, 1.0F},
                    new float[]{fu0, fu0, fu1, fu1},
                    new float[]{fBottom11, fv0, fv0, fBottom01});
            }
            if (!sideBlocked[Direction.EAST.ordinal()]) {
                int sideLight = pos != null ? getLightColor(level, pos.relative(Direction.EAST)) : baseLight;
                int[] quadLight = {sideLight, sideLight, sideLight, sideLight};
                emitQuad(consumer, pose, ox, oy, oz, quadLight, flowSprite, cr, cg, cb, 0.6F, 1.0F, 0.0F, 0.0F,
                    new float[]{1.0F, 1.0F, 1.0F, 1.0F},
                    new float[]{0.0F, t10, t11, 0.0F},
                    new float[]{0.0F, 0.0F, 1.0F, 1.0F},
                    new float[]{fu0, fu0, fu1, fu1},
                    new float[]{fBottom10, fv0, fv0, fBottom11});
            }
            if (!sideBlocked[Direction.WEST.ordinal()]) {
                int sideLight = pos != null ? getLightColor(level, pos.relative(Direction.WEST)) : baseLight;
                int[] quadLight = {sideLight, sideLight, sideLight, sideLight};
                emitQuad(consumer, pose, ox, oy, oz, quadLight, flowSprite, cr, cg, cb, 0.6F, -1.0F, 0.0F, 0.0F,
                    new float[]{0.0F, 0.0F, 0.0F, 0.0F},
                    new float[]{0.0F, t01, t00, 0.0F},
                    new float[]{1.0F, 1.0F, 0.0F, 0.0F},
                    new float[]{fu0, fu0, fu1, fu1},
                    new float[]{fBottom01, fv0, fv0, fBottom00});
            }
        } catch (Throwable ignored) {}
    }

    private static boolean isSameFluid(FluidState fluid, FluidState other) {
        if (fluid == null || other == null || other.isEmpty()) return false;
        try {
            Fluid a = fluid.getType();
            Fluid b = other.getType();
            if (a == null || b == null) return false;
            return a == b || a.isSame(b);
        } catch (Throwable ignored) {
            return false;
        }
    }

    /**
     * Horizon: vanilla's weighted average fluid surface height around one corner of the block at
     * {@code pos}: cells carrying the same fluid contribute their height with weight 10 when at least
     * 0.8 else 1; non-fluid non-solid cells contribute 0 height with weight 1; solid cells are
     * skipped. Cells without fluid use the block's own height.
     */
    private static float cornerHeight(BlockAndTintGetter level, BlockPos pos, FluidState fluid,
                                      float ownHeight, int dx, int dz) {
        float sum = 0.0F;
        float weight = 0.0F;
        for (int i = 0; i < 2; i++) {
            for (int j = 0; j < 2; j++) {
                try {
                    BlockPos neighborPos = new BlockPos(pos.getX() + dx - 1 + i, pos.getY(),
                        pos.getZ() + dz - 1 + j);
                    BlockState neighbor = level.getBlockState(neighborPos);
                    if (neighbor == null) {
                        sum += ownHeight;
                        weight += 1.0F;
                        continue;
                    }
                    FluidState neighborFluid = neighbor.getFluidState();
                    if (isSameFluid(fluid, neighborFluid)) {
                        float height = neighborFluid.getHeight(level, neighborPos);
                        if (!Float.isFinite(height) || height <= 0.0F) height = ownHeight;
                        if (height >= 0.8F) {
                            sum += height * 10.0F;
                            weight += 10.0F;
                        } else {
                            sum += height;
                            weight += 1.0F;
                        }
                    } else if (!neighbor.isSolidRender()) {
                        weight += 1.0F;
                    }
                } catch (Throwable ignored) {
                    sum += ownHeight;
                    weight += 1.0F;
                }
            }
        }
        if (weight <= 0.0F) return Math.max(1.0F / 9.0F, Math.min(1.0F, ownHeight));
        float average = sum / weight;
        return Math.max(1.0F / 9.0F, Math.min(1.0F, average));
    }

    private static int getLightColor(BlockAndTintGetter level, BlockPos pos) {
        return BlockRenderDispatcher.horizon$packedLight(level, pos);
    }

    @SuppressWarnings("unused")
    private void vertex(VertexConsumer consumer, float x, float y, float z, float r, float g, float b, float u, float v, int packedLight) {
        if (consumer == null) return;
        VertexConsumer c = consumer.addVertex(x, y, z);
        if (c == null) return;
        c.setColor((int) (r * 255.0F + 0.5F), (int) (g * 255.0F + 0.5F), (int) (b * 255.0F + 0.5F), 255);
        c.setUv(u, v);
        c.setLight(packedLight);
        c.setNormal(0.0F, 1.0F, 0.0F);
    }

    private static void emitQuad(VertexConsumer consumer, PoseStack pose, float ox, float oy, float oz, int[] quadLight,
                                 TextureAtlasSprite sprite, float cr, float cg, float cb, float shade,
                                 float nx, float ny, float nz,
                                 float[] xs, float[] ys, float[] zs, float[] us, float[] vs) {
        try {
            PoseStack.Pose last = null;
            if (pose != null) {
                try {
                    last = pose.last();
                } catch (Throwable ignored) {
                    last = null;
                }
            }
            for (int i = 0; i < 4; i++) {
                float x = xs[i];
                float y = ys[i];
                float z = zs[i];
                VertexConsumer c;
                if (last != null) {
                    c = consumer.addVertex(last, x, y, z);
                } else {
                    c = consumer.addVertex(x + ox, y + oy, z + oz);
                }
                if (c == null) continue;
                c.setColor((int) (cr * shade * 255.0F + 0.5F), (int) (cg * shade * 255.0F + 0.5F),
                    (int) (cb * shade * 255.0F + 0.5F), 255);
                c.setUv(us[i], vs[i]);
                c.setLight(quadLight != null && i < quadLight.length ? quadLight[i] : 0);
                c.setNormal(nx, ny, nz);
            }
        } catch (Throwable ignored) {}
    }
}
