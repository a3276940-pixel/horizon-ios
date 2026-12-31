package net.minecraft.client.renderer;

import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.FluidState;

/**
 * FACADE ItemBlockRenderTypes: picks a stable, non-null RenderType for a block state, item or fluid.
 * Litematica compares layers by identity and asks for the chunk layer, moving-block layer and fluid
 * layer; the facade uses Horizon's own mesher for real world rendering, so these only group mod draws.
 */
public class ItemBlockRenderTypes {
    private static boolean renderCutout = true;

    private ItemBlockRenderTypes() {}

    public static RenderType getChunkRenderType(BlockState state) {
        if (state == null) return RenderType.solid();
        String path = horizon$path(state);
        if ("lava".equals(path) || "flowing_lava".equals(path)) return RenderType.solid();
        if ("water".equals(path) || "flowing_water".equals(path) || "bubble_column".equals(path)) {
            return RenderType.translucent();
        }
        if ("ice".equals(path) || "blue_ice".equals(path) || "frosted_ice".equals(path)) {
            return RenderType.translucent();
        }
        if (path.contains("leaves")) {
            return renderCutout ? RenderType.cutoutMipped() : RenderType.solid();
        }
        if (path.contains("glass") || path.contains("door") || path.contains("trapdoor")
            || path.contains("rail") || path.contains("plant") || path.contains("sapling")
            || path.contains("flower") || path.contains("torch") || path.contains("sign")
            || path.contains("banner") || path.contains("carpet") || path.contains("pane")
            || path.contains("coral") || path.contains("candle") || path.contains("vine")
            || path.contains("fern") || path.contains("grass") || path.contains("mushroom")
            || path.contains("bush") || path.contains("lily_pad") || path.contains("sugar_cane")
            || path.contains("button") || path.contains("pressure_plate")
            || "ladder".equals(path) || "lever".equals(path) || "redstone_wire".equals(path)
            || "tripwire".equals(path) || "cobweb".equals(path) || "spawner".equals(path)) {
            return RenderType.cutout();
        }
        return RenderType.solid();
    }

    public static RenderType getMovingBlockRenderType(BlockState state) {
        if (state == null) return RenderType.solid();
        String path = horizon$path(state);
        if (path.contains("leaves")) {
            return renderCutout ? RenderType.cutoutMipped() : RenderType.solid();
        }
        RenderType layer = getChunkRenderType(state);
        return layer == RenderType.translucent() ? RenderType.translucentMovingBlock() : layer;
    }

    public static RenderType getRenderType(BlockState state) {
        return getChunkRenderType(state);
    }

    public static RenderType getRenderType(ItemStack stack) {
        return RenderType.solid();
    }

    public static RenderType getRenderLayer(FluidState fluid) {
        if (fluid == null || fluid.isEmpty()) return RenderType.solid();
        String id = null;
        try {
            Fluid type = fluid.getType();
            id = type != null ? type.horizon$id() : null;
        } catch (Throwable ignored) {}
        if (id != null && (id.contains("water") || id.contains("frozen"))) return RenderType.translucent();
        return RenderType.solid();
    }

    public static void setFancy(boolean fancy) {
        renderCutout = fancy;
    }

    private static String horizon$path(BlockState state) {
        String id = null;
        try {
            if (state.getBlock() != null) id = state.getBlock().horizon$id();
        } catch (Throwable ignored) {}
        if (id == null || id.isEmpty()) return "";
        int colon = id.indexOf(':');
        return colon >= 0 && colon + 1 < id.length() ? id.substring(colon + 1) : id;
    }
}
