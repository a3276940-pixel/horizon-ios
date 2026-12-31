package net.minecraft.client.renderer;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import dev.horizon.facade.HorizonBlockModel;
import dev.horizon.facade.HorizonSprites;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.block.BlockRenderDispatcher;
import net.minecraft.client.renderer.block.ModelBlockRenderer;
import net.minecraft.client.renderer.block.model.BakedQuad;
import net.minecraft.client.renderer.block.model.BlockModelPart;
import net.minecraft.client.renderer.block.model.BlockStateModel;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.RandomSource;
import net.minecraft.world.item.ItemDisplayContext;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import org.joml.Quaternionf;

/**
 * FACADE SpecialBlockModelRenderer: draws simple textured boxes for blocks whose vanilla geometry comes
 * from block entity / special model renderers (chests, signs, banners, beds, skulls, shulker boxes,
 * conduit, decorated pot) so schematics and block icons show more than nothing. Beacon is
 * intentionally not special: its fed block model renders like any other model.
 *
 * <p>Everything is defensive: unknown blocks handed to {@link #renderByBlock} fall back to the quads of
 * their default-state facade model, read directly from the block model (never through
 * {@code renderSingleBlock}, so there is no recursion).
 */
public class SpecialBlockModelRenderer {
    public static final SpecialBlockModelRenderer EMPTY = new SpecialBlockModelRenderer(Map.of());
    private final Map<?, ?> renderers;

    public SpecialBlockModelRenderer(Map<?, ?> renderers) {
        this.renderers = renderers != null ? renderers : Map.of();
    }

    public void renderByBlock(Block block, ItemDisplayContext displayContext, PoseStack pose,
                              MultiBufferSource bufferSource, int packedLight, int packedOverlay) {
        if (block == null || pose == null || bufferSource == null) return;
        renderByState(block.defaultBlockState(), block, displayContext, pose, bufferSource, packedLight, packedOverlay);
    }

    /** Horizon state-aware special/fallback renderer: passes block-state properties to the special models. */
    public void renderByState(BlockState state, Block block, ItemDisplayContext displayContext, PoseStack pose,
                              MultiBufferSource bufferSource, int packedLight, int packedOverlay) {
        if (pose == null || bufferSource == null) return;
        Block resolved = block;
        if (resolved == null && state != null) {
            try {
                resolved = state.getBlock();
            } catch (Throwable ignored) {
                resolved = null;
            }
        }
        if (resolved == null) return;
        try {
            String path = horizon$path(resolved);
            if (horizon$isSpecialPath(path)) {
                VertexConsumer consumer = bufferSource.getBuffer(RenderType.cutout());
                if (consumer == null) return;
                horizon$renderSpecial(path, state, pose, consumer, packedLight, packedOverlay);
            } else {
                horizon$renderDefaultModel(resolved, pose, bufferSource, packedLight, packedOverlay);
            }
        } catch (Throwable ignored) {}
    }

    /** Horizon: true when {@link #renderByBlock}/{@link #horizon$renderInto} draws dedicated geometry. */
    public boolean horizon$handles(Block block) {
        try {
            return horizon$isSpecialPath(horizon$path(block));
        } catch (Throwable ignored) {
            return false;
        }
    }

    /** Horizon: state-aware special-handling check (currently the same path test as the block id). */
    public boolean horizon$handles(BlockState state, Block block) {
        return this.horizon$handles(block);
    }

    /** Horizon: render known special geometry into an existing consumer (used by batched rendering). */
    public void horizon$renderInto(Block block, PoseStack pose, VertexConsumer consumer, int packedLight, int packedOverlay) {
        BlockState state = null;
        if (block != null) {
            try {
                state = block.defaultBlockState();
            } catch (Throwable ignored) {}
        }
        this.horizon$renderInto(state, block, null, pose, consumer, packedLight, packedOverlay);
    }

    /** Horizon: state-aware special geometry entry point used by batched block rendering. */
    public void horizon$renderInto(BlockState state, Block block, BlockPos pos, PoseStack pose,
                                   VertexConsumer consumer, int packedLight, int packedOverlay) {
        if (block == null || pose == null || consumer == null) return;
        try {
            String path = horizon$path(block);
            if (!horizon$isSpecialPath(path)) return;
            horizon$renderSpecial(path, state, pose, consumer, packedLight, packedOverlay);
        } catch (Throwable ignored) {}
    }

    /**
     * Horizon: true for block paths/ids that use the dedicated simple-box special renderer. Accepts a
     * bare path ({@code chest}) or a full id ({@code minecraft:chest}); non-minecraft ids are false.
     */
    public static boolean horizon$isSpecialPath(String pathOrId) {
        if (pathOrId == null || pathOrId.isEmpty()) return false;
        String path = pathOrId;
        int colon = path.indexOf(':');
        if (colon >= 0) {
            if (colon > 0 && !"minecraft".equals(path.substring(0, colon))) return false;
            path = colon + 1 < path.length() ? path.substring(colon + 1) : "";
        }
        if (path.isEmpty()) return false;
        return "chest".equals(path) || "trapped_chest".equals(path) || "ender_chest".equals(path)
            || "conduit".equals(path) || "decorated_pot".equals(path)
            || "shulker_box".equals(path) || path.endsWith("_shulker_box")
            || path.endsWith("_banner") || path.endsWith("_sign") || path.endsWith("_bed")
            || path.endsWith("_head") || path.endsWith("_skull");
    }

    private static String horizon$path(Block block) {
        if (block == null) return "";
        try {
            String id = block.horizon$id();
            if (id == null || id.isEmpty()) return "";
            int colon = id.indexOf(':');
            if (colon > 0 && !"minecraft".equals(id.substring(0, colon))) return "";
            if (colon >= 0) return colon + 1 < id.length() ? id.substring(colon + 1) : "";
            return id;
        } catch (Throwable ignored) {
            return "";
        }
    }

    private static void horizon$renderSpecial(String path, PoseStack pose, VertexConsumer consumer,
                                              int packedLight, int packedOverlay) {
        horizon$renderSpecial(path, null, pose, consumer, packedLight, packedOverlay);
    }

    private static void horizon$renderSpecial(String path, BlockState state, PoseStack pose, VertexConsumer consumer,
                                              int packedLight, int packedOverlay) {
        if (path == null || consumer == null || pose == null) return;
        if ("chest".equals(path)) {
            TextureAtlasSprite sprite = horizon$sprite("entity/chest/normal", "block/oak_planks");
            TextureAtlasSprite latch = horizon$sprite("block/iron_block", "block/oak_planks");
            horizon$drawChest(pose, consumer, sprite, latch, state, packedLight, packedOverlay);
        } else if ("trapped_chest".equals(path)) {
            TextureAtlasSprite sprite = horizon$sprite("entity/chest/trapped", "entity/chest/normal", "block/oak_planks");
            TextureAtlasSprite latch = horizon$sprite("block/iron_block", "block/oak_planks");
            horizon$drawChest(pose, consumer, sprite, latch, state, packedLight, packedOverlay);
        } else if ("ender_chest".equals(path)) {
            TextureAtlasSprite sprite = horizon$sprite("entity/chest/ender", "entity/chest/normal", "block/obsidian");
            TextureAtlasSprite latch = horizon$sprite("block/iron_block", "block/obsidian");
            horizon$drawChest(pose, consumer, sprite, latch, state, packedLight, packedOverlay);
        } else if ("conduit".equals(path)) {
            TextureAtlasSprite frame = horizon$sprite("block/prismarine", "block/conduit");
            horizon$drawBox(pose, consumer, 4.0F / 16.0F, 4.0F / 16.0F, 4.0F / 16.0F,
                12.0F / 16.0F, 12.0F / 16.0F, 12.0F / 16.0F, frame, packedLight, packedOverlay);
            TextureAtlasSprite core = horizon$sprite("block/conduit", "block/prismarine");
            horizon$drawBox(pose, consumer, 5.0F / 16.0F, 5.0F / 16.0F, 5.0F / 16.0F,
                11.0F / 16.0F, 11.0F / 16.0F, 11.0F / 16.0F, core, packedLight, packedOverlay);
        } else if ("decorated_pot".equals(path)) {
            Direction facing = horizon$propDirection(state, "facing", Direction.NORTH);
            float yaw = -horizon$yRot(facing);
            pose.pushPose();
            horizon$rotateAroundCenter(pose, yaw, false);
            TextureAtlasSprite sprite = horizon$sprite("block/decorated_pot_side", "entity/decorated_pot/decorated_pot_side",
                "block/decorated_pot_base", "block/terracotta");
            TextureAtlasSprite base = horizon$sprite("block/decorated_pot_base", "block/decorated_pot_side", "block/terracotta");
            horizon$drawBox(pose, consumer, 1.0F / 16.0F, 0.0F, 1.0F / 16.0F,
                15.0F / 16.0F, 14.0F / 16.0F, 15.0F / 16.0F, sprite, packedLight, packedOverlay);
            horizon$drawBox(pose, consumer, 5.0F / 16.0F, 0.0F, 5.0F / 16.0F,
                11.0F / 16.0F, 1.0F / 16.0F, 11.0F / 16.0F, base, packedLight, packedOverlay);
            horizon$drawBox(pose, consumer, 4.0F / 16.0F, 14.0F / 16.0F, 4.0F / 16.0F,
                12.0F / 16.0F, 1.0F, 12.0F / 16.0F, sprite, packedLight, packedOverlay);
            pose.popPose();
        } else if (path.endsWith("_banner")) {
            boolean wall = path.endsWith("_wall_banner");
            String color = wall
                ? path.substring(0, path.length() - "_wall_banner".length())
                : path.substring(0, path.length() - "_banner".length());
            if (color.isEmpty()) color = "white";
            TextureAtlasSprite sprite = horizon$sprite("block/" + color + "_banner", "block/" + color + "_wool", "block/white_wool");
            if (wall) {
                horizon$drawBox(pose, consumer, 1.0F / 16.0F, 0.0F, 0.0F,
                    15.0F / 16.0F, 1.0F, 2.0F / 16.0F, sprite, packedLight, packedOverlay);
                horizon$drawBox(pose, consumer, 0.0F, 15.0F / 16.0F, 0.0F,
                    1.0F, 1.0F, 3.0F / 16.0F, sprite, packedLight, packedOverlay);
            } else {
                horizon$drawBox(pose, consumer, 1.0F / 16.0F, 0.0F, 7.0F / 16.0F,
                    15.0F / 16.0F, 1.0F, 9.0F / 16.0F, sprite, packedLight, packedOverlay);
                horizon$drawBox(pose, consumer, 0.0F, 15.0F / 16.0F, 6.0F / 16.0F,
                    1.0F, 1.0F, 10.0F / 16.0F, sprite, packedLight, packedOverlay);
            }
        } else if (path.endsWith("_sign")) {
            boolean wallHanging = path.endsWith("_wall_hanging_sign");
            boolean hanging = !wallHanging && path.endsWith("_hanging_sign");
            boolean wall = !wallHanging && !hanging && path.endsWith("_wall_sign");
            String wood = path;
            String[] suffixes = {"_wall_hanging_sign", "_wall_sign", "_hanging_sign", "_sign"};
            for (String suffix : suffixes) {
                if (wood.endsWith(suffix) && wood.length() > suffix.length()) {
                    wood = wood.substring(0, wood.length() - suffix.length());
                    break;
                }
            }
            TextureAtlasSprite sprite = horizon$sprite("block/" + wood + "_planks", "block/oak_planks");
            if (wallHanging || hanging) {
                horizon$drawBox(pose, consumer, 6.0F / 16.0F, 15.0F / 16.0F, 7.0F / 16.0F,
                    7.0F / 16.0F, 1.0F, 9.0F / 16.0F, sprite, packedLight, packedOverlay);
                horizon$drawBox(pose, consumer, 10.0F / 16.0F, 15.0F / 16.0F, 7.0F / 16.0F,
                    11.0F / 16.0F, 1.0F, 9.0F / 16.0F, sprite, packedLight, packedOverlay);
                horizon$drawBox(pose, consumer, 1.0F / 16.0F, 6.0F / 16.0F, 7.0F / 16.0F,
                    15.0F / 16.0F, 15.0F / 16.0F, 9.0F / 16.0F, sprite, packedLight, packedOverlay);
            } else if (wall) {
                horizon$drawBox(pose, consumer, 1.0F / 16.0F, 4.0F / 16.0F, 0.0F,
                    15.0F / 16.0F, 12.0F / 16.0F, 3.0F / 16.0F, sprite, packedLight, packedOverlay);
                horizon$drawBox(pose, consumer, 6.0F / 16.0F, 6.0F / 16.0F, 3.0F / 16.0F,
                    10.0F / 16.0F, 10.0F / 16.0F, 5.0F / 16.0F, sprite, packedLight, packedOverlay);
            } else {
                horizon$drawBox(pose, consumer, 7.0F / 16.0F, 0.0F, 7.0F / 16.0F,
                    9.0F / 16.0F, 9.0F / 16.0F, 9.0F / 16.0F, sprite, packedLight, packedOverlay);
                horizon$drawBox(pose, consumer, 1.0F / 16.0F, 9.0F / 16.0F, 7.0F / 16.0F,
                    15.0F / 16.0F, 15.0F / 16.0F, 9.0F / 16.0F, sprite, packedLight, packedOverlay);
            }
        } else if ("shulker_box".equals(path) || path.endsWith("_shulker_box")) {
            String color = path.endsWith("_shulker_box") && path.length() > "_shulker_box".length()
                ? path.substring(0, path.length() - "_shulker_box".length()) : path;
            TextureAtlasSprite sprite = horizon$sprite("block/" + path, "block/" + color + "_shulker_box",
                "entity/shulker/shulker_" + color, "entity/shulker/shulker", "block/purpur_block");
            Direction facing = horizon$propDirection(state, "facing", Direction.UP);
            pose.pushPose();
            if (facing == Direction.DOWN) {
                horizon$rotateAroundCenter(pose, 0.0F, true);
            } else if (facing == Direction.NORTH || facing == Direction.SOUTH
                || facing == Direction.WEST || facing == Direction.EAST) {
                horizon$rotateAroundCenter(pose, -horizon$yRot(facing), false);
            }
            horizon$drawBox(pose, consumer, 1.0F / 16.0F, 0.0F, 1.0F / 16.0F,
                15.0F / 16.0F, 6.0F / 16.0F, 15.0F / 16.0F, sprite, packedLight, packedOverlay);
            horizon$drawBox(pose, consumer, 1.0F / 16.0F, 6.0F / 16.0F, 1.0F / 16.0F,
                15.0F / 16.0F, 15.0F / 16.0F, 15.0F / 16.0F, sprite, packedLight, packedOverlay);
            pose.popPose();
        } else if (path.endsWith("_bed")) {
            String color = path.length() > "_bed".length() ? path.substring(0, path.length() - "_bed".length()) : "white";
            TextureAtlasSprite sprite = horizon$sprite("block/" + color + "_wool", "entity/bed/" + color, "block/white_wool");
            Direction facing = horizon$propDirection(state, "facing", Direction.NORTH);
            String part = horizon$prop(state, "part");
            boolean head = "head".equals(part);
            pose.pushPose();
            horizon$rotateAroundCenter(pose, -horizon$yRot(facing), false);
            horizon$drawBox(pose, consumer, 0.0F, 0.0F, 0.0F,
                1.0F, 9.0F / 16.0F, 1.0F, sprite, packedLight, packedOverlay);
            if (head) {
                horizon$drawBox(pose, consumer, 1.0F / 16.0F, 9.0F / 16.0F, 10.0F / 16.0F,
                    15.0F / 16.0F, 11.0F / 16.0F, 15.0F / 16.0F, sprite, packedLight, packedOverlay);
            } else {
                horizon$drawBox(pose, consumer, 1.0F / 16.0F, 9.0F / 16.0F, 1.0F / 16.0F,
                    15.0F / 16.0F, 12.0F / 16.0F, 10.0F / 16.0F, sprite, packedLight, packedOverlay);
            }
            pose.popPose();
        } else if (path.endsWith("_head") || path.endsWith("_skull")) {
            boolean wall = path.endsWith("_wall_skull") || path.endsWith("_wall_head");
            String base = path;
            if (base.endsWith("_wall_skull")) base = base.substring(0, base.length() - "_wall_skull".length());
            else if (base.endsWith("_wall_head")) base = base.substring(0, base.length() - "_wall_head".length());
            else if (base.endsWith("_skull")) base = base.substring(0, base.length() - "_skull".length());
            else if (base.endsWith("_head")) base = base.substring(0, base.length() - "_head".length());
            TextureAtlasSprite sprite;
            if ("skeleton".equals(base)) {
                sprite = horizon$sprite("entity/skeleton/skeleton", "block/bone_block_side", "block/stone");
            } else if ("wither_skeleton".equals(base)) {
                sprite = horizon$sprite("entity/skeleton/wither_skeleton", "entity/skeleton/skeleton", "block/bone_block_side");
            } else if ("player".equals(base)) {
                sprite = horizon$sprite("entity/player/wide/steve", "entity/steve", "block/bone_block_side");
            } else if ("zombie".equals(base)) {
                sprite = horizon$sprite("entity/zombie/zombie", "block/bone_block_side");
            } else if ("creeper".equals(base)) {
                sprite = horizon$sprite("entity/creeper/creeper", "block/bone_block_side");
            } else if ("dragon".equals(base)) {
                sprite = horizon$sprite("entity/enderdragon/dragon", "block/obsidian");
            } else if ("piglin".equals(base)) {
                sprite = horizon$sprite("entity/piglin/piglin", "block/bone_block_side");
            } else {
                sprite = horizon$sprite("block/bone_block_side", "block/stone");
            }
            pose.pushPose();
            if (wall) {
                Direction facing = horizon$propDirection(state, "facing", Direction.NORTH);
                horizon$rotateAroundCenter(pose, -horizon$yRot(facing), false);
            } else {
                String rotation = horizon$prop(state, "rotation");
                int step = 0;
                try {
                    step = Integer.parseInt(rotation);
                } catch (Throwable ignored) {
                    step = 0;
                }
                horizon$rotateAroundCenter(pose, -step * 22.5F, false);
            }
            horizon$drawBox(pose, consumer, 1.0F / 4.0F, 0.0F, 1.0F / 4.0F,
                3.0F / 4.0F, 1.0F / 2.0F, 3.0F / 4.0F, sprite, packedLight, packedOverlay);
            horizon$drawBox(pose, consumer, 5.0F / 16.0F, 8.0F / 16.0F, 5.0F / 16.0F,
                11.0F / 16.0F, 9.0F / 16.0F, 11.0F / 16.0F, sprite, packedLight, packedOverlay);
            pose.popPose();
        }
    }

    private static void horizon$drawChest(PoseStack pose, VertexConsumer consumer,
                                          TextureAtlasSprite sprite, TextureAtlasSprite latchSprite,
                                          BlockState state, int packedLight, int packedOverlay) {
        Direction facing = horizon$propDirection(state, "facing", Direction.NORTH);
        String type = horizon$prop(state, "type");
        float x0 = 1.0F / 16.0F;
        float x1 = 15.0F / 16.0F;
        if ("left".equals(type)) x0 = 0.0F;
        else if ("right".equals(type)) x1 = 1.0F;
        pose.pushPose();
        horizon$rotateAroundCenter(pose, -horizon$yRot(facing), false);
        horizon$drawBox(pose, consumer, x0, 0.0F, 1.0F / 16.0F,
            x1, 10.0F / 16.0F, 15.0F / 16.0F, sprite, packedLight, packedOverlay);
        horizon$drawBox(pose, consumer, x0, 10.0F / 16.0F, 1.0F / 16.0F,
            x1, 15.0F / 16.0F, 15.0F / 16.0F, sprite, packedLight, packedOverlay);
        horizon$drawBox(pose, consumer, 7.0F / 16.0F, 7.0F / 16.0F, 15.0F / 16.0F,
            9.0F / 16.0F, 11.0F / 16.0F, 1.0F, latchSprite, packedLight, packedOverlay);
        pose.popPose();
    }

    private static void horizon$rotateAroundCenter(PoseStack pose, float yawDegrees, boolean flipX) {
        try {
            pose.translate(0.5F, 0.5F, 0.5F);
            if (flipX) pose.mulPose(new Quaternionf().rotateX((float) Math.PI));
            if (yawDegrees != 0.0F) pose.mulPose(new Quaternionf().rotateY((float) Math.toRadians(yawDegrees)));
            pose.translate(-0.5F, -0.5F, -0.5F);
        } catch (Throwable ignored) {}
    }

    private static float horizon$yRot(Direction direction) {
        if (direction == null) return 0.0F;
        if (direction == Direction.SOUTH) return 0.0F;
        if (direction == Direction.WEST) return 90.0F;
        if (direction == Direction.NORTH) return 180.0F;
        if (direction == Direction.EAST) return 270.0F;
        return 0.0F;
    }

    private static String horizon$prop(BlockState state, String name) {
        if (state == null || name == null) return "";
        try {
            Map<net.minecraft.world.level.block.state.properties.Property<?>, Comparable<?>> values = state.getValues();
            if (values == null) return "";
            for (Map.Entry<net.minecraft.world.level.block.state.properties.Property<?>, Comparable<?>> entry : values.entrySet()) {
                if (entry == null || entry.getKey() == null) continue;
                if (name.equals(entry.getKey().getName())) {
                    return String.valueOf(entry.getValue()).toLowerCase(Locale.ROOT);
                }
            }
        } catch (Throwable ignored) {}
        return "";
    }

    private static Direction horizon$propDirection(BlockState state, String name, Direction fallback) {
        String value = horizon$prop(state, name);
        if (value.contains("down")) return Direction.DOWN;
        if (value.contains("up")) return Direction.UP;
        if (value.contains("north")) return Direction.NORTH;
        if (value.contains("south")) return Direction.SOUTH;
        if (value.contains("west")) return Direction.WEST;
        if (value.contains("east")) return Direction.EAST;
        return fallback;
    }

    /** Horizon: render a block's default-state model quads into an existing consumer. */
    public void horizon$renderDefaultInto(Block block, PoseStack pose, VertexConsumer consumer, int packedLight, int packedOverlay) {
        if (block == null || pose == null || consumer == null) return;
        try {
            BlockState state = block.defaultBlockState();
            if (state == null) return;
            Minecraft minecraft = Minecraft.getInstance();
            if (minecraft == null) return;
            BlockRenderDispatcher dispatcher = minecraft.getBlockRenderer();
            if (dispatcher == null) return;
            BlockStateModel model = dispatcher.getBlockModel(state);
            if (model == null) return;
            List<BlockModelPart> parts = model.collectParts(RandomSource.create(42L));
            if (parts == null) return;
            horizon$drawModelParts(parts, pose, consumer, packedLight, packedOverlay);
        } catch (Throwable ignored) {}
    }

    private static void horizon$renderDefaultModel(Block block, PoseStack pose, MultiBufferSource bufferSource,
                                                   int packedLight, int packedOverlay) {
        try {
            Minecraft minecraft = Minecraft.getInstance();
            if (minecraft == null) return;
            BlockRenderDispatcher dispatcher = minecraft.getBlockRenderer();
            if (dispatcher == null) return;
            BlockState state = block.defaultBlockState();
            if (state == null) return;
            BlockStateModel model = dispatcher.getBlockModel(state);
            if (model == null) return;
            List<BlockModelPart> parts = model.collectParts(RandomSource.create(42L));
            if (parts == null || parts.isEmpty()) return;
            VertexConsumer consumer = bufferSource.getBuffer(ItemBlockRenderTypes.getRenderType(state));
            if (consumer == null) return;
            horizon$drawModelParts(parts, pose, consumer, packedLight, packedOverlay);
        } catch (Throwable ignored) {}
    }

    private static void horizon$drawModelParts(List<BlockModelPart> parts, PoseStack pose, VertexConsumer consumer,
                                               int packedLight, int packedOverlay) {
        if (parts == null || pose == null || consumer == null) return;
        for (BlockModelPart part : parts) {
            if (part == null) continue;
            for (Direction direction : Direction.values()) {
                List<BakedQuad> quads = part.getQuads(direction);
                if (quads == null) continue;
                for (BakedQuad quad : quads) {
                    if (quad == null) continue;
                    horizon$drawModelQuad(pose, consumer, quad, packedLight, packedOverlay);
                }
            }
            List<BakedQuad> unculled = part.getQuads(null);
            if (unculled == null) continue;
            for (BakedQuad quad : unculled) {
                if (quad == null) continue;
                horizon$drawModelQuad(pose, consumer, quad, packedLight, packedOverlay);
            }
        }
    }

    private static void horizon$drawModelQuad(PoseStack pose, VertexConsumer consumer, BakedQuad quad,
                                              int packedLight, int packedOverlay) {
        try {
            float[] brightness = {1.0F, 1.0F, 1.0F, 1.0F};
            int light = HorizonBlockModel.horizon$light(quad, packedLight);
            int[] lightmap = {light, light, light, light};
            consumer.putBulkData(pose.last(), quad, brightness, 1.0F, 1.0F, 1.0F, 1.0F, lightmap, packedOverlay, true);
        } catch (Throwable ignored) {}
    }

    private static TextureAtlasSprite horizon$sprite(String... candidates) {
        if (candidates != null) {
            for (String candidate : candidates) {
                if (candidate == null || candidate.isEmpty()) continue;
                String full = candidate.indexOf(':') >= 0 ? candidate : "minecraft:" + candidate;
                if (HorizonSprites.lookup(full) != null) {
                    ResourceLocation location = ResourceLocation.tryParse(full);
                    if (location != null) return TextureAtlasSprite.horizon$of(location);
                }
            }
            for (String candidate : candidates) {
                if (candidate == null || candidate.isEmpty()) continue;
                String full = candidate.indexOf(':') >= 0 ? candidate : "minecraft:" + candidate;
                ResourceLocation location = ResourceLocation.tryParse(full);
                if (location != null) return TextureAtlasSprite.horizon$of(location);
            }
        }
        return TextureAtlasSprite.horizon$of(ResourceLocation.withDefaultNamespace("block/stone"));
    }

    private static void horizon$drawBox(PoseStack pose, VertexConsumer consumer,
                                        float x0, float y0, float z0, float x1, float y1, float z1,
                                        TextureAtlasSprite sprite, int packedLight, int packedOverlay) {
        if (pose == null || consumer == null) return;
        TextureAtlasSprite sp = sprite != null
            ? sprite : TextureAtlasSprite.horizon$of(ResourceLocation.withDefaultNamespace("block/stone"));
        for (Direction direction : Direction.values()) {
            try {
                int[] vertices = HorizonBlockModel.horizon$quadVertices(direction, x0, y0, z0, x1, y1, z1, sp);
                BakedQuad quad = new BakedQuad(vertices, -1, direction, sp, true, 0);
                float shade = ModelBlockRenderer.horizon$faceShade(direction);
                float[] brightness = {shade, shade, shade, shade};
                int[] lightmap = {packedLight, packedLight, packedLight, packedLight};
                consumer.putBulkData(pose.last(), quad, brightness, 1.0F, 1.0F, 1.0F, 1.0F, lightmap, packedOverlay, true);
            } catch (Throwable ignored) {}
        }
    }
}
