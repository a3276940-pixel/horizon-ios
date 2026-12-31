package dev.horizon.host;

import com.mojang.blaze3d.vertex.PoseStack;
import dev.horizon.facade.HorizonBiomes;
import dev.horizon.facade.HorizonBlockModel;
import dev.horizon.facade.HorizonBlocks;
import dev.horizon.facade.HorizonModels;
import dev.horizon.facade.HorizonWorld;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.renderer.BiomeColors;
import net.minecraft.client.renderer.LightTexture;
import net.minecraft.client.renderer.SpecialBlockModelRenderer;
import net.minecraft.client.renderer.block.model.BakedQuad;
import net.minecraft.client.renderer.block.model.BlockModelPart;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.util.RandomSource;
import net.minecraft.world.item.ItemDisplayContext;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeManager;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.FluidState;

/**
 * Horizon: self-contained probes for the model v3 light/AO feed, biome zoom algorithm, biome blend
 * radius colours and special/liquid paths. Every method catches Throwable and returns a compact
 * {@code ok=true/false ...} string; nothing here edits the Bridge.
 */
public final class HorizonModelColorsProbe {
    private HorizonModelColorsProbe() {}

    /** Tests a synthetic v3 model feed: per-quad light/AO fields, helpers, model/part AO flags and restore. */
    public static String probeModelLightAo() {
        byte[] previous = null;
        try {
            previous = HorizonModels.horizon$rawBytes();
            long versionBefore = HorizonModels.version();
            byte[] blob = horizon$syntheticV3Blob();
            boolean accepted = HorizonModels.set(blob);
            boolean versionBumped = HorizonModels.version() != versionBefore;
            HorizonModels.StateModel stateModel = HorizonModels.lookup("probe:block");
            HorizonModels.BakedModel baked = HorizonModels.model(0);
            boolean modelOk = baked != null && !baked.ambientOcclusion && baked.quads.size() == 1;
            HorizonModels.Quad quadMeta = baked != null && !baked.quads.isEmpty() ? baked.quads.get(0) : null;
            boolean quadMetaOk = quadMeta != null
                && "minecraft:block/stone".equals(quadMeta.sprite)
                && quadMeta.tintIndex == -1
                && quadMeta.cull == -1
                && quadMeta.facing == 1
                && quadMeta.shade
                && !quadMeta.ambientOcclusion
                && quadMeta.blockLight == 7
                && quadMeta.skyLight == 13
                && quadMeta.color == 0x80FF0000
                && quadMeta.hasLight;
            boolean lookupOk = stateModel != null && !stateModel.isMultipart()
                && stateModel.variant != null && !stateModel.variant.weighted
                && stateModel.variant.select(RandomSource.create(42L)) == 0;

            BlockState state = HorizonBlocks.state("probe:block", java.util.Collections.<String[]>emptyList(), FluidState.HORIZON_EMPTY,
                HorizonBlocks.F_SOLID_RENDER | HorizonBlocks.F_CAN_OCCLUDE | HorizonBlocks.F_FULL_COLLISION
                    | HorizonBlocks.F_LEGACY_SOLID | HorizonBlocks.F_SHAPE_OCCLUSION,
                0, 0, 0, java.util.Collections.<float[]>singletonList(new float[]{0.0F, 0.0F, 0.0F, 1.0F, 1.0F, 1.0F}));
            HorizonBlockModel model = new HorizonBlockModel(state);
            List<BlockModelPart> parts = model.collectParts(RandomSource.create(42L));
            BlockModelPart part = parts != null && !parts.isEmpty() ? parts.get(0) : null;
            BakedQuad quad = null;
            if (part != null) {
                for (net.minecraft.core.Direction direction : net.minecraft.core.Direction.values()) {
                    List<BakedQuad> quads = part.getQuads(direction);
                    if (quads != null && !quads.isEmpty()) {
                        quad = quads.get(0);
                        break;
                    }
                }
                if (quad == null) {
                    List<BakedQuad> quads = part.getQuads(null);
                    if (quads != null && !quads.isEmpty()) quad = quads.get(0);
                }
            }
            boolean partAoOk = part != null && !part.useAmbientOcclusion();
            boolean modelAoOk = !model.aoEnabled();
            boolean quadOk = quad != null
                && quad.lightEmission() == 13
                && !HorizonBlockModel.horizon$ambientOcclusion(quad, true)
                && HorizonBlockModel.horizon$ambientOcclusion(quad, false) == false
                && HorizonBlockModel.horizon$blockLight(quad) == 7
                && HorizonBlockModel.horizon$skyLight(quad) == 13
                && HorizonBlockModel.horizon$hasLight(quad)
                && HorizonBlockModel.horizon$light(quad, 0) == LightTexture.lightCoordsWithEmission(0, 13);
            boolean ok = accepted && versionBumped && lookupOk && modelOk && quadMetaOk
                && partAoOk && modelAoOk && quadOk;
            String detail = String.format(java.util.Locale.ROOT,
                "accepted=%s versionBumped=%s lookup=%s model=%s quadMeta=%s partAo=%s modelAo=%s quad=%s "
                    + "lightEmission=%s blockLight=%s skyLight=%s ao=%s",
                accepted, versionBumped, lookupOk, modelOk, quadMetaOk, partAoOk, modelAoOk, quadOk,
                quad == null ? "-" : String.valueOf(quad.lightEmission()),
                quad == null ? "-" : String.valueOf(HorizonBlockModel.horizon$blockLight(quad)),
                quad == null ? "-" : String.valueOf(HorizonBlockModel.horizon$skyLight(quad)),
                quad == null ? "-" : String.valueOf(HorizonBlockModel.horizon$ambientOcclusion(quad, true)));
            return (ok ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        } finally {
            try {
                if (previous != null) {
                    HorizonModels.set(previous);
                } else {
                    HorizonModels.horizon$clear();
                }
            } catch (Throwable ignored) {}
        }
    }

    private static byte[] horizon$syntheticV3Blob() {
        ByteBuffer buf = ByteBuffer.allocate(512).order(ByteOrder.LITTLE_ENDIAN);
        buf.putInt(3); // format_version 3
        buf.putInt(1); // state_count
        buf.putInt(1); // model_count
        // model 0: one quad, model_flags = 0 (model ambient occlusion false)
        buf.putShort((short) 1);
        buf.put((byte) 0);
        // quad: sprite, tint, cull, facing, flags (bit0 shade = 1, bit1 AO = 0), block/sky light, color
        horizon$putString(buf, "minecraft:block/stone");
        buf.put((byte) -1); // tint_index
        buf.put((byte) -1); // cull (unculled)
        buf.put((byte) 1); // facing UP
        buf.put((byte) 1); // flags: shade=1, ambient_occlusion=0
        buf.put((byte) 7); // block_light
        buf.put((byte) 13); // sky_light
        buf.putInt(0x80FF0000); // color
        float[][] positions = {
            {0.0F, 1.0F, 0.0F}, {0.0F, 1.0F, 1.0F}, {1.0F, 1.0F, 1.0F}, {1.0F, 1.0F, 0.0F}
        };
        float[][] uv = {{0.0F, 0.0F}, {0.0F, 1.0F}, {1.0F, 1.0F}, {1.0F, 0.0F}};
        for (int i = 0; i < 4; i++) {
            buf.putFloat(positions[i][0]);
            buf.putFloat(positions[i][1]);
            buf.putFloat(positions[i][2]);
            buf.putFloat(uv[i][0]);
            buf.putFloat(uv[i][1]);
        }
        // state 0: key "probe:block", variant choice, single model 0
        horizon$putString(buf, "probe:block");
        buf.put((byte) 0); // kind variant
        buf.put((byte) 0); // choice single
        buf.putInt(0); // model index
        byte[] out = new byte[buf.position()];
        buf.flip();
        buf.get(out);
        return out;
    }

    private static void horizon$putString(ByteBuffer buf, String value) {
        byte[] bytes = value.getBytes(StandardCharsets.UTF_8);
        buf.putShort((short) bytes.length);
        buf.put(bytes);
    }

    /** Tests the exact vanilla biome zoom algorithm, position helpers, source replacement and seed obfuscation. */
    public static String probeBiomeZoom() {
        try {
            int[] q0 = horizon$queryBiome(0L, new BlockPos(104, 70, -208));
            int[] q1 = horizon$queryBiome(12345L, new BlockPos(104, 70, -208));
            boolean seedsOk = q0[0] == 25 && q0[1] == 17 && q0[2] == -52
                && q1[0] == 26 && q1[1] == 17 && q1[2] == -53;

            int[] last = new int[]{Integer.MIN_VALUE, Integer.MIN_VALUE, Integer.MIN_VALUE};
            BiomeManager.NoiseBiomeSource recording = (x, y, z) -> {
                last[0] = x;
                last[1] = y;
                last[2] = z;
                return HorizonBiomes.empty();
            };
            BiomeManager manager = new BiomeManager(recording, 0L);
            manager.getNoiseBiomeAtPosition(104.9, 70.2, -207.5);
            boolean posOk = last[0] == 26 && last[1] == 17 && last[2] == -52;
            manager.getNoiseBiomeAtPosition(new BlockPos(104, 70, -208));
            boolean blockPosOk = last[0] == 26 && last[1] == 17 && last[2] == -52;
            manager.getNoiseBiomeAtQuart(3, 4, 5);
            boolean quartOk = last[0] == 3 && last[1] == 4 && last[2] == 5;
            BiomeManager different = manager.withDifferentSource((x, y, z) -> {
                last[0] = x;
                last[1] = y;
                last[2] = z;
                return HorizonBiomes.empty();
            });
            different.getNoiseBiomeAtQuart(1, 2, 3);
            boolean sourceOk = last[0] == 1 && last[1] == 2 && last[2] == 3;
            // withDifferentSource keeps the zoom seed: getBiome must still query (25,17,-52) for seed 0.
            different.getBiome(new BlockPos(104, 70, -208));
            boolean sameSeedOk = last[0] == 25 && last[1] == 17 && last[2] == -52;

            long obf0 = BiomeManager.obfuscateSeed(0L);
            long obf12345 = BiomeManager.obfuscateSeed(12345L);
            boolean obfOk = obf0 == 0x7a0b81a1f57055afL && obf12345 == 0x04139124513554e1L;
            boolean constantOk = BiomeManager.CHUNK_CENTER_QUART == 2;
            boolean ok = seedsOk && posOk && blockPosOk && quartOk && sourceOk && sameSeedOk && obfOk && constantOk;
            String detail = String.format(java.util.Locale.ROOT,
                "seed0=%d,%d,%d seed12345=%d,%d,%d pos=%s blockPos=%s quart=%s source=%s sameSeed=%s "
                    + "obf0=%016x obf12345=%016x obfOk=%s",
                q0[0], q0[1], q0[2], q1[0], q1[1], q1[2], posOk, blockPosOk, quartOk, sourceOk, sameSeedOk,
                obf0, obf12345, obfOk);
            return (ok ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        }
    }

    private static int[] horizon$queryBiome(long seed, BlockPos pos) {
        int[] out = new int[3];
        BiomeManager manager = new BiomeManager((x, y, z) -> {
            out[0] = x;
            out[1] = y;
            out[2] = z;
            return HorizonBiomes.empty();
        }, seed);
        manager.getBiome(pos);
        return out;
    }

    /** Tests biome blend radius colours against an independent per-biome channel average oracle. */
    public static String probeBiomeBlend() {
        Minecraft mc = Minecraft.getInstance();
        if (mc == null || mc.level == null || mc.options == null) return "ok=false no-level";
        ClientLevel level = mc.level;
        int oldRadius = 0;
        try {
            Integer old = mc.options.biomeBlendRadius().get();
            if (old != null) oldRadius = old;
        } catch (Throwable ignored) {}
        try {
            BlockPos smokePos = new BlockPos(104, 70, -208);
            BlockPos blendPos = new BlockPos(102, 70, -206);
            mc.options.horizon$setBiomeBlendRadius(0);
            level.clearTintCaches();
            int radius0 = BiomeColors.getAverageGrassColor(level, smokePos) & 0xFFFFFF;
            Biome smokeBiome = horizon$biomeAt(level, smokePos);
            int expected0 = smokeBiome != null
                ? smokeBiome.getGrassColor(smokePos.getX(), smokePos.getZ()) & 0xFFFFFF : -1;

            mc.options.horizon$setBiomeBlendRadius(2);
            level.clearTintCaches();
            int radius2 = BiomeColors.getAverageGrassColor(level, blendPos) & 0xFFFFFF;
            int expected2 = horizon$averageGrassOracle(level, blendPos, 2);

            mc.options.horizon$setBiomeBlendRadius(0);
            level.clearTintCaches();
            int dryAvg = BiomeColors.getAverageDryFoliageColor(level, blendPos) & 0xFFFFFF;
            Biome dryBiome = horizon$biomeAt(level, blendPos);
            int dryExpected = dryBiome != null ? dryBiome.getDryFoliageColor() & 0xFFFFFF : -1;
            int foliageAvg = BiomeColors.getAverageFoliageColor(level, blendPos) & 0xFFFFFF;
            int foliageExpected = dryBiome != null ? dryBiome.getFoliageColor() & 0xFFFFFF : -1;
            int waterAvg = BiomeColors.getAverageWaterColor(level, blendPos) & 0xFFFFFF;
            int waterExpected = dryBiome != null ? dryBiome.getWaterColor() & 0xFFFFFF : -1;
            boolean envOk = dryBiome != null
                && dryBiome.getSkyColor() >= 0 && dryBiome.getFogColor() >= 0 && dryBiome.getWaterFogColor() >= 0;

            boolean ok = expected0 >= 0 && radius0 == expected0
                && radius2 == expected2
                && dryAvg == dryExpected && foliageAvg == foliageExpected && waterAvg == waterExpected
                && envOk;
            String detail = String.format(java.util.Locale.ROOT,
                "pos0=%d,%d,%d radius0=%06X expected0=%06X pos2=%d,%d,%d radius2=%06X expected2=%06X "
                    + "dry=%06X/%06X foliage=%06X/%06X water=%06X/%06X env=%s",
                smokePos.getX(), smokePos.getY(), smokePos.getZ(), radius0, expected0,
                blendPos.getX(), blendPos.getY(), blendPos.getZ(), radius2, expected2,
                dryAvg, dryExpected, foliageAvg, foliageExpected, waterAvg, waterExpected, envOk);
            return (ok ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        } finally {
            try {
                mc.options.horizon$setBiomeBlendRadius(Math.max(0, Math.min(7, oldRadius)));
                level.clearTintCaches();
            } catch (Throwable ignored) {}
        }
    }

    private static Biome horizon$biomeAt(ClientLevel level, BlockPos pos) {
        if (pos == null) return null;
        try {
            Holder<Biome> holder;
            if (level != null && level.horizon$zoomFed()) {
                holder = level.getBiome(pos);
            } else {
                holder = HorizonWorld.getBiome(pos);
            }
            if (holder != null && holder.value() != null) return holder.value();
        } catch (Throwable ignored) {}
        return null;
    }

    private static int horizon$averageGrassOracle(ClientLevel level, BlockPos center, int radius) {
        int area = (radius * 2 + 1) * (radius * 2 + 1);
        int red = 0;
        int green = 0;
        int blue = 0;
        for (int dx = -radius; dx <= radius; dx++) {
            for (int dz = -radius; dz <= radius; dz++) {
                BlockPos pos = new BlockPos(center.getX() + dx, center.getY(), center.getZ() + dz);
                Biome biome = horizon$biomeAt(level, pos);
                int color = biome != null ? biome.getGrassColor(pos.getX(), pos.getZ()) : 0xFFFFFF;
                red += (color >> 16) & 0xFF;
                green += (color >> 8) & 0xFF;
                blue += color & 0xFF;
            }
        }
        return ((red / area) & 0xFF) << 16 | ((green / area) & 0xFF) << 8 | (blue / area) & 0xFF;
    }

    /** Tests special-path selection (beacon removed) and chest special geometry vertex count. */
    public static String probeSpecialLiquid() {
        try {
            boolean beacon = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:beacon");
            boolean chest = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:chest");
            boolean trapped = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:trapped_chest");
            boolean ender = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:ender_chest");
            boolean bed = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:red_bed");
            boolean skull = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:skeleton_skull");
            boolean shulker = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:purple_shulker_box");
            boolean pot = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:decorated_pot");
            boolean banner = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:white_banner");
            boolean sign = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:oak_sign");
            boolean conduit = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:conduit");
            boolean water = SpecialBlockModelRenderer.horizon$isSpecialPath("minecraft:water");
            boolean specialsOk = !beacon && chest && trapped && ender && bed && skull && shulker && pot
                && banner && sign && conduit && !water;

            int chestVerts = -1;
            try {
                BlockState chestState = HorizonBlocks.defaultState("minecraft:chest");
                if (chestState != null && chestState.getBlock() != null) {
                    Bridge.CountingVertexConsumer counting = new Bridge.CountingVertexConsumer();
                    Bridge.SingleConsumerBufferSource source = new Bridge.SingleConsumerBufferSource(counting);
                    SpecialBlockModelRenderer.EMPTY.renderByState(chestState, chestState.getBlock(),
                        ItemDisplayContext.NONE, new PoseStack(), source, 0, 0);
                    chestVerts = counting.vertices;
                }
            } catch (Throwable ignored) {
                chestVerts = -1;
            }
            boolean chestOk = chestVerts == 72;
            boolean ok = specialsOk && chestOk;
            String detail = String.format(java.util.Locale.ROOT,
                "beacon=%s chest=%s trapped=%s ender=%s bed=%s skull=%s shulker=%s pot=%s banner=%s sign=%s "
                    + "conduit=%s waterSpecial=%s chestVerts=%d",
                beacon, chest, trapped, ender, bed, skull, shulker, pot, banner, sign, conduit, water, chestVerts);
            return (ok ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        }
    }
}
