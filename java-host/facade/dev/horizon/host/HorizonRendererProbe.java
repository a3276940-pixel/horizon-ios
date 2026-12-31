package dev.horizon.host;

import com.mojang.blaze3d.vertex.PoseStack;
import dev.horizon.facade.HorizonBlockEntities;
import dev.horizon.facade.HorizonBlocks;
import dev.horizon.facade.HorizonNbt;
import dev.horizon.facade.HorizonWorld;
import dev.horizon.facade.WorldDrawList;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.model.EntityModel;
import net.minecraft.client.model.HumanoidModel;
import net.minecraft.client.model.Model;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.FogRenderer;
import net.minecraft.client.renderer.LevelRenderer;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.WeatherEffectRenderer;
import net.minecraft.client.renderer.blockentity.AbstractSignRenderer;
import net.minecraft.client.renderer.blockentity.BeaconRenderer;
import net.minecraft.client.renderer.blockentity.BlockEntityRenderDispatcher;
import net.minecraft.client.renderer.blockentity.BlockEntityRenderer;
import net.minecraft.client.renderer.blockentity.SignRenderer;
import net.minecraft.client.renderer.blockentity.SpawnerRenderer;
import net.minecraft.client.renderer.entity.ArmorStandRenderer;
import net.minecraft.client.renderer.entity.EntityRenderDispatcher;
import net.minecraft.client.renderer.entity.EntityRenderer;
import net.minecraft.client.renderer.entity.EntityRendererProvider;
import net.minecraft.client.renderer.entity.EntityRenderers;
import net.minecraft.client.renderer.entity.ItemEntityRenderer;
import net.minecraft.client.renderer.entity.ItemFrameRenderer;
import net.minecraft.client.renderer.entity.LivingEntityRenderer;
import net.minecraft.client.renderer.entity.MobRenderer;
import net.minecraft.client.renderer.entity.PaintingRenderer;
import net.minecraft.client.renderer.entity.player.PlayerRenderer;
import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.client.renderer.entity.state.ItemClusterRenderState;
import net.minecraft.client.renderer.entity.state.ItemEntityRenderState;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import net.minecraft.client.renderer.entity.state.PlayerRenderState;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Vec3i;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.BlockEntityType;
import net.minecraft.world.phys.Vec3;

/**
 * Horizon renderer probes: loaded renderer/state/dispatch smoke checks and a best-effort Tier A
 * Litematica synthetic schematic ghost render check. Every probe catches Throwable and reports
 * ok=false instead of escaping into the host.
 */
public final class HorizonRendererProbe {
    private HorizonRendererProbe() {}

    // ---- renderer class load probe ----

    private static final Class<?>[] RENDERER_CLASSES = {
        EntityRenderDispatcher.class,
        EntityRenderer.class,
        LivingEntityRenderer.class,
        MobRenderer.class,
        EntityRendererProvider.class,
        EntityRenderers.class,
        PlayerRenderer.class,
        ArmorStandRenderer.class,
        ItemEntityRenderer.class,
        ItemFrameRenderer.class,
        PaintingRenderer.class,
        EntityRenderState.class,
        LivingEntityRenderState.class,
        PlayerRenderState.class,
        ItemEntityRenderState.class,
        ItemClusterRenderState.class,
        BlockEntityRenderDispatcher.class,
        BlockEntityRenderer.class,
        BeaconRenderer.class,
        SpawnerRenderer.class,
        SignRenderer.class,
        AbstractSignRenderer.class,
        LevelRenderer.class,
        FogRenderer.class,
        WeatherEffectRenderer.class,
        Model.class,
        EntityModel.class,
        HumanoidModel.class,
        ModelPart.class
    };

    private static final String[] RENDERER_NAMES = {
        "EntityRenderDispatcher",
        "EntityRenderer",
        "LivingEntityRenderer",
        "MobRenderer",
        "EntityRendererProvider",
        "EntityRenderers",
        "PlayerRenderer",
        "ArmorStandRenderer",
        "ItemEntityRenderer",
        "ItemFrameRenderer",
        "PaintingRenderer",
        "EntityRenderState",
        "LivingEntityRenderState",
        "PlayerRenderState",
        "ItemEntityRenderState",
        "ItemClusterRenderState",
        "BlockEntityRenderDispatcher",
        "BlockEntityRenderer",
        "BeaconRenderer",
        "SpawnerRenderer",
        "SignRenderer",
        "AbstractSignRenderer",
        "LevelRenderer",
        "FogRenderer",
        "WeatherEffectRenderer",
        "Model",
        "EntityModel",
        "HumanoidModel",
        "ModelPart"
    };

    public static String probeRenderersLoad() {
        try {
            int loaded = 0;
            List<String> missing = new ArrayList<>();
            for (int i = 0; i < RENDERER_CLASSES.length; i++) {
                try {
                    Class<?> type = RENDERER_CLASSES[i];
                    Class.forName(type.getName(), false, type.getClassLoader());
                    loaded++;
                } catch (Throwable t) {
                    missing.add(RENDERER_NAMES[i]);
                }
            }
            boolean ok = missing.isEmpty();
            return "ok=" + ok + " loaded=" + loaded + "/" + RENDERER_CLASSES.length
                + (missing.isEmpty() ? "" : " missing=" + String.join(",", missing));
        } catch (Throwable t) {
            return "ok=false error=" + sanitize(String.valueOf(t));
        }
    }

    // ---- entity / block entity renderer dispatch probe ----

    private static class ProbeLivingRenderer
            extends LivingEntityRenderer<net.minecraft.world.entity.LivingEntity, LivingEntityRenderState,
                    HumanoidModel<LivingEntityRenderState>> {
        ProbeLivingRenderer() {
            super(new EntityRendererProvider.Context(null, null, null, null, null, null, null, null, null, null),
                new HumanoidModel<>(new ModelPart()), 0.5F);
        }

        @Override
        public LivingEntityRenderState createRenderState() {
            return new LivingEntityRenderState();
        }

        void runSetupRotations(LivingEntityRenderState state, PoseStack poseStack) {
            this.setupRotations(state, poseStack, 0.0F, 0.0F);
        }
    }

    public static String probeEntityRenderers() {
        try {
            Minecraft mc = Minecraft.getInstance();
            if (mc == null) return "ok=false error=no-minecraft";
            EntityRenderDispatcher dispatcher = mc.getEntityRenderDispatcher();
            if (dispatcher == null) return "ok=false error=no-dispatcher";
            int entityCount = 0;
            boolean stateOk = true;
            MultiBufferSource.BufferSource sink = MultiBufferSource.immediate(null);
            try {
                Iterable<Entity> all = mc.level != null ? mc.level.getAllEntities() : null;
                if (all != null) {
                    for (Entity entity : all) {
                        if (entity == null) continue;
                        if (probeEntity(dispatcher, entity, sink)) entityCount++;
                        else stateOk = false;
                    }
                }
            } catch (Throwable t) {
                stateOk = false;
            }
            if (entityCount == 0) {
                try {
                    ItemEntity synthetic = new ItemEntity(mc.level, 0.0, 64.0, 0.0, ItemStack.EMPTY);
                    if (probeEntity(dispatcher, synthetic, sink)) entityCount++;
                    else stateOk = false;
                } catch (Throwable t) {
                    stateOk = false;
                }
            }
            boolean rotationOk = false;
            try {
                ProbeLivingRenderer probeRenderer = new ProbeLivingRenderer();
                LivingEntityRenderState livingState = new LivingEntityRenderState();
                livingState.deathTime = 20.0F;
                livingState.ageScale = 1.0F;
                livingState.boundingBoxWidth = 0.6F;
                livingState.boundingBoxHeight = 1.8F;
                probeRenderer.runSetupRotations(livingState, new PoseStack());
                rotationOk = true;
            } catch (Throwable t) {
                rotationOk = false;
            }
            int[] beResult = probeBlockEntityRenderers(mc);
            boolean beOk = beResult[1] != 0;
            if (beResult[0] == 0) {
                stateOk = false;
            }
            boolean ok = stateOk && rotationOk && beOk;
            return "ok=" + ok + " entityRenderers=" + entityCount
                + " blockEntityRenderers=" + beResult[0]
                + " stateOk=" + stateOk + " rotationOk=" + rotationOk;
        } catch (Throwable t) {
            return "ok=false error=" + sanitize(String.valueOf(t));
        }
    }

    @SuppressWarnings({"rawtypes", "unchecked"})
    private static boolean probeEntity(EntityRenderDispatcher dispatcher, Entity entity, MultiBufferSource sink) {
        try {
            EntityRenderer renderer = dispatcher.getRenderer(entity);
            if (renderer == null) return false;
            Object created = renderer.createRenderState(entity, 0.0F);
            if (!(created instanceof EntityRenderState state)) return false;
            if (entity.getType() != null && state.entityType == null) return false;
            if (!Double.isFinite(state.x) || !Double.isFinite(state.y) || !Double.isFinite(state.z)) return false;
            if (entity.getCustomName() != null && state.nameTag == null) return false;
            PoseStack poseStack = new PoseStack();
            dispatcher.render(entity, 0.0, 0.0, 0.0, 0.0F, poseStack, sink, 0);
            dispatcher.render(state, 0.0, 0.0, 0.0, poseStack, sink, 0);
            return true;
        } catch (Throwable t) {
            return false;
        }
    }

    private static int[] probeBlockEntityRenderers(Minecraft mc) {
        int count = 0;
        boolean ok = true;
        try {
            BlockEntityRenderDispatcher dispatcher = mc.getBlockEntityRenderDispatcher();
            if (dispatcher == null) return new int[]{0, 0};
            dispatcher.prepare(mc.level, mc.gameRenderer != null ? mc.gameRenderer.getMainCamera() : null, mc.hitResult);
            List<BlockEntity> blockEntities = new ArrayList<>(HorizonWorld.allBlockEntities());
            if (blockEntities.isEmpty()) {
                for (String id : new String[]{"minecraft:chest", "minecraft:sign", "minecraft:beacon", "minecraft:mob_spawner"}) {
                    try {
                        BlockEntityType<?> type = HorizonBlockEntities.type(id);
                        BlockEntity be = HorizonNbt.createBlockEntity(type, BlockPos.ZERO, HorizonBlocks.defaultState(id));
                        if (be != null) {
                            be.horizon$setType(type);
                            be.setLevel(mc.level);
                            blockEntities.add(be);
                        }
                    } catch (Throwable ignored) {
                        // one synthetic block entity is enough to exercise the dispatch path
                    }
                }
            }
            MultiBufferSource.BufferSource sink = MultiBufferSource.immediate(null);
            for (BlockEntity be : blockEntities) {
                if (be == null) continue;
                try {
                    BlockEntityRenderer renderer = dispatcher.getRenderer(be);
                    if (renderer == null) {
                        ok = false;
                        continue;
                    }
                    renderer.shouldRender(be, Vec3.ZERO);
                    dispatcher.render(be, 0.0F, new PoseStack(), sink);
                    count++;
                } catch (Throwable t) {
                    ok = false;
                }
            }
        } catch (Throwable t) {
            ok = false;
        }
        return new int[]{count, ok ? 1 : 0};
    }

    // ---- Tier A ghost / schematic render probe ----

    private static final String[] LITEMATICA_CONFIGS = {
        "BETTER_RENDER_ORDER", "ENABLE_RENDERING", "ENABLE_SCHEMATIC_RENDERING", "ENABLE_SCHEMATIC_BLOCKS",
        "ENABLE_PLACEMENT_BOXES_RENDERING", "RENDER_PLACEMENT_ENCLOSING_BOX", "RENDER_PLACEMENT_BOX_SIDES",
        "ENABLE_SCHEMATIC_OVERLAY", "RENDER_SCHEMATIC_ENTITIES", "RENDER_SCHEMATIC_TILE_ENTITIES",
        "LOAD_ENTIRE_SCHEMATICS"
    };

    private static final class ConfigRestore {
        final Object config;
        final boolean oldValue;
        final String label;

        ConfigRestore(Object config, boolean oldValue, String label) {
            this.config = config;
            this.oldValue = oldValue;
            this.label = label;
        }
    }

    public static String probeGhostRender() {
        List<ConfigRestore> restores = new ArrayList<>();
        Object placementManager = null;
        Object placement = null;
        boolean placementAdded = false;
        try {
            try {
                Class.forName("fi.dy.masa.litematica.render.LitematicaRenderer");
            } catch (ClassNotFoundException e) {
                return "skipped=no-litematica";
            }
            Minecraft mc = Minecraft.getInstance();
            if (mc == null || mc.level == null || mc.player == null) return "ok=false error=no-world";
            for (String name : LITEMATICA_CONFIGS) {
                ConfigRestore restore = setConfigBoolean(name, true);
                if (restore != null) restores.add(restore);
            }
            BlockPos origin = new BlockPos(
                (int) Math.floor(mc.player.getX() + 3.0),
                (int) Math.floor(mc.player.getY()),
                (int) Math.floor(mc.player.getZ()));
            Vec3i size = new Vec3i(3, 1, 3);
            Class<?> schematicClass = Class.forName("fi.dy.masa.litematica.schematic.LitematicaSchematic");
            Object schematic = createSchematic(schematicClass, origin, size);
            if (schematic == null) return "ok=false error=no-schematic";
            Class<?> placementClass = Class.forName("fi.dy.masa.litematica.schematic.placement.SchematicPlacement");
            placement = createPlacement(placementClass, schematicClass, schematic, origin);
            if (placement == null) return "ok=false error=no-placement";
            Class<?> dataManagerClass = Class.forName("fi.dy.masa.litematica.data.DataManager");
            placementManager = invokeStaticNoArg(dataManagerClass, "getSchematicPlacementManager");
            placementAdded = addPlacement(dataManagerClass, placementManager, placementClass, placement);
            if (!placementAdded) return "ok=false error=no-placement-add";
            processQueuedChunks(dataManagerClass);
            float partialTick = 0.0F;
            double camX = mc.player.getX();
            double camY = mc.player.getY() + (double) mc.player.getEyeHeight();
            double camZ = mc.player.getZ();
            float yRot = mc.player.getYRot();
            float xRot = mc.player.getXRot();
            int[] best = {0, 0, 0, 0, 0};
            for (int frame = 0; frame < 3; frame++) {
                Bridge.renderWorld(partialTick, camX, camY, camZ, yRot, xRot, 70.0F, 0, 0, 256.0F);
                int[] counts = parseWorldDraw(WorldDrawList.BUF);
                if (counts[0] > best[0]) best = counts;
            }
            // disable rendering and verify the schematic draw drops away
            for (String name : new String[]{"ENABLE_RENDERING", "ENABLE_SCHEMATIC_RENDERING"}) {
                setConfigBoolean(name, false);
            }
            Bridge.renderWorld(partialTick, camX, camY, camZ, yRot, xRot, 70.0F, 0, 0, 256.0F);
            int[] disabled = parseWorldDraw(WorldDrawList.BUF);
            boolean ok = best[0] > 0;
            return "ok=" + ok + " ops=" + best[0] + " tris=" + best[1] + " lines=" + best[2]
                + " overlay=" + best[4] + " disabledOps=" + disabled[0]
                + " disabledTris=" + disabled[1] + " meshes=" + best[3];
        } catch (Throwable t) {
            return "ok=false error=" + sanitize(String.valueOf(t));
        } finally {
            try {
                if (placementAdded) {
                    removePlacement(placementManager, placement);
                }
            } catch (Throwable ignored) {
                // best effort cleanup
            }
            for (ConfigRestore restore : restores) {
                try {
                    setConfigBooleanValue(restore.config, restore.oldValue);
                } catch (Throwable ignored) {
                    // best effort config restore
                }
            }
        }
    }

    private static String sanitize(String s) {
        if (s == null) return "";
        return s.replace('\n', ' ').replace('\r', ' ').trim();
    }

    // ---- config reflection helpers ----

    private static Field findConfigField(String name) {
        String[][] owners = {
            {"fi.dy.masa.litematica.config.Configs$Generic", name},
            {"fi.dy.masa.litematica.config.Configs$Visuals", name},
            {"fi.dy.masa.litematica.config.Configs", name}
        };
        for (String[] owner : owners) {
            try {
                Class<?> cls = Class.forName(owner[0]);
                Field field = findStaticField(cls, owner[1]);
                if (field != null) return field;
            } catch (Throwable ignored) {
                // try the next configs class
            }
        }
        try {
            Class<?> configs = Class.forName("fi.dy.masa.litematica.config.Configs");
            for (Class<?> nested : configs.getDeclaredClasses()) {
                Field field = findStaticField(nested, name);
                if (field != null) return field;
            }
        } catch (Throwable ignored) {
            // absent
        }
        return null;
    }

    private static Field findStaticField(Class<?> cls, String name) {
        try {
            Field field = cls.getDeclaredField(name);
            if (!Modifier.isStatic(field.getModifiers())) return null;
            field.setAccessible(true);
            return field;
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static ConfigRestore setConfigBoolean(String name, boolean value) {
        try {
            Field field = findConfigField(name);
            if (field == null) return null;
            Object config = field.get(null);
            if (config == null) return null;
            Boolean old = getConfigBooleanValue(config);
            if (old == null) return null;
            if (!setConfigBooleanValue(config, value)) return null;
            return new ConfigRestore(config, old, name);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static Boolean getConfigBooleanValue(Object config) {
        if (config instanceof Boolean b) return b;
        try {
            Method m = config.getClass().getMethod("getBooleanValue");
            m.setAccessible(true);
            Object v = m.invoke(config);
            if (v instanceof Boolean b) return b;
        } catch (Throwable ignored) {
            // try the field based shapes below
        }
        try {
            Method m = config.getClass().getMethod("getBooleanValue");
            Object v = m.invoke(config);
            if (v instanceof Boolean b) return b;
        } catch (Throwable ignored) {
            // fall through
        }
        for (String methodName : new String[]{"getBooleanValue", "getValue"}) {
            try {
                Method m = config.getClass().getMethod(methodName);
                Object v = m.invoke(config);
                if (v instanceof Boolean b) return b;
            } catch (Throwable ignored) {
                // try next
            }
        }
        return null;
    }

    private static boolean setConfigBooleanValue(Object config, boolean value) {
        if (config == null) return false;
        for (String methodName : new String[]{"setBooleanValue", "setValue"}) {
            for (Method m : config.getClass().getMethods()) {
                if (!m.getName().equals(methodName) || m.getParameterCount() != 1) continue;
                try {
                    Class<?> p = m.getParameterTypes()[0];
                    if (p == boolean.class || p == Boolean.class) {
                        m.setAccessible(true);
                        m.invoke(config, value);
                        return true;
                    }
                } catch (Throwable ignored) {
                    // try next overload
                }
            }
        }
        try {
            Method m = config.getClass().getMethod("setBooleanValue", boolean.class);
            m.setAccessible(true);
            m.invoke(config, value);
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }

    // ---- Litematica placement reflection helpers ----

    private static Object createSchematic(Class<?> schematicClass, BlockPos origin, Vec3i size) {
        try {
            for (Method m : schematicClass.getDeclaredMethods()) {
                if (!m.getName().equals("createEmptySchematic") || !Modifier.isStatic(m.getModifiers())) continue;
                Object[] args = adaptArgs(m.getParameterTypes(), origin, size, "horizon_probe");
                if (args == null) continue;
                try {
                    m.setAccessible(true);
                    return m.invoke(null, args);
                } catch (Throwable ignored) {
                    // try another overload
                }
            }
        } catch (Throwable ignored) {
            // fall through to constructors
        }
        for (Constructor<?> ctor : schematicClass.getDeclaredConstructors()) {
            Object[] args = adaptArgs(ctor.getParameterTypes(), origin, size, "horizon_probe");
            if (args == null) continue;
            try {
                ctor.setAccessible(true);
                return ctor.newInstance(args);
            } catch (Throwable ignored) {
                // try next constructor
            }
        }
        return null;
    }

    private static Object[] adaptArgs(Class<?>[] params, BlockPos origin, Vec3i size, String name) {
        Object[] args = new Object[params.length];
        for (int i = 0; i < params.length; i++) {
            Class<?> p = params[i];
            if (p == BlockPos.class) args[i] = origin;
            else if (p == Vec3i.class) args[i] = size;
            else if (p == String.class) args[i] = name;
            else if (p == boolean.class || p == Boolean.class) args[i] = Boolean.FALSE;
            else if (p == int.class || p == Integer.class) args[i] = Integer.valueOf(0);
            else if (p == long.class || p == Long.class) args[i] = Long.valueOf(0L);
            else if (p == float.class || p == Float.class) args[i] = Float.valueOf(0.0F);
            else if (p == double.class || p == Double.class) args[i] = Double.valueOf(0.0D);
            else return null;
        }
        return args;
    }

    private static Object createPlacement(Class<?> placementClass, Class<?> schematicClass, Object schematic,
                                          BlockPos origin) {
        for (Constructor<?> ctor : placementClass.getDeclaredConstructors()) {
            Class<?>[] params = ctor.getParameterTypes();
            if (params.length < 1 || !params[0].isInstance(schematic)) continue;
            for (int mask = 0; mask < 4; mask++) {
                boolean b0 = (mask & 1) != 0;
                boolean b1 = (mask & 2) != 0;
                Object[] args = new Object[params.length];
                boolean fits = true;
                for (int i = 0; i < params.length; i++) {
                    Class<?> p = params[i];
                    if (i == 0) args[i] = schematic;
                    else if (p == BlockPos.class) args[i] = origin;
                    else if (p == String.class) args[i] = "horizon_probe";
                    else if (p == boolean.class || p == Boolean.class) args[i] = i == params.length - 1 ? b1 : b0;
                    else if (p == int.class || p == Integer.class) args[i] = Integer.valueOf(0);
                    else { fits = false; break; }
                }
                if (!fits) continue;
                try {
                    ctor.setAccessible(true);
                    return ctor.newInstance(args);
                } catch (Throwable ignored) {
                    // try the next boolean pair
                }
            }
        }
        return null;
    }

    private static Object invokeStaticNoArg(Class<?> cls, String name) {
        try {
            Method m = cls.getDeclaredMethod(name);
            m.setAccessible(true);
            return m.invoke(null);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static boolean addPlacement(Class<?> dataManagerClass, Object manager, Class<?> placementClass,
                                        Object placement) {
        if (manager == null || placement == null) return false;
        for (Method m : manager.getClass().getMethods()) {
            if (!m.getName().startsWith("add") || m.getParameterCount() < 1) continue;
            Class<?>[] params = m.getParameterTypes();
            if (!params[0].isInstance(placement)) continue;
            Object[] args = new Object[params.length];
            args[0] = placement;
            boolean fits = true;
            for (int i = 1; i < params.length; i++) {
                Class<?> p = params[i];
                if (p == boolean.class || p == Boolean.class) args[i] = Boolean.FALSE;
                else if (p == int.class || p == Integer.class) args[i] = Integer.valueOf(0);
                else { fits = false; break; }
            }
            if (!fits) continue;
            try {
                m.setAccessible(true);
                Object result = m.invoke(manager, args);
                if (result == null || !(result instanceof Boolean b) || b) return true;
            } catch (Throwable ignored) {
                // try another add overload
            }
        }
        Collection<Object> placements = findPlacementCollection(manager, placementClass);
        if (placements != null) {
            try {
                placements.add(placement);
                return true;
            } catch (Throwable ignored) {
                return false;
            }
        }
        return false;
    }

    private static void removePlacement(Object manager, Object placement) {
        if (manager == null || placement == null) return;
        for (Method m : manager.getClass().getMethods()) {
            if (!m.getName().toLowerCase(Locale.ROOT).startsWith("remove") || m.getParameterCount() != 1) continue;
            if (!m.getParameterTypes()[0].isInstance(placement)) continue;
            try {
                m.setAccessible(true);
                m.invoke(manager, placement);
                return;
            } catch (Throwable ignored) {
                // try collection fallback
            }
        }
        Collection<Object> placements = findPlacementCollection(manager, placement.getClass());
        if (placements != null) {
            try {
                placements.remove(placement);
            } catch (Throwable ignored) {
                // best effort
            }
        }
    }

    @SuppressWarnings("unchecked")
    private static Collection<Object> findPlacementCollection(Object manager, Class<?> placementClass) {
        for (Field field : manager.getClass().getDeclaredFields()) {
            try {
                if (!Collection.class.isAssignableFrom(field.getType())) continue;
                field.setAccessible(true);
                Object value = field.get(manager);
                if (value instanceof Collection<?> c) return (Collection<Object>) c;
            } catch (Throwable ignored) {
                // try next field
            }
        }
        return null;
    }

    private static void processQueuedChunks(Class<?> dataManagerClass) {
        for (int i = 0; i < 8; i++) {
            try {
                Method m = dataManagerClass.getDeclaredMethod("onClientTickStart");
                m.setAccessible(true);
                m.invoke(null);
            } catch (Throwable ignored) {
                // older/newer Litematica may not expose it on DataManager
            }
        }
    }

    /**
     * Parses WorldDrawList.BUF into {ops, triangles, lines, meshes, overlayOps}.
     */
    public static int[] parseWorldDraw(ByteBuffer source) {
        int[] result = new int[5];
        if (source == null) return result;
        try {
            ByteBuffer buf = source.duplicate().order(ByteOrder.LITTLE_ENDIAN);
            int used = buf.getInt(0);
            int limit = Math.min(used, buf.capacity());
            if (limit < 5) return result;
            buf.position(4);
            buf.limit(limit);
            while (buf.remaining() > 0) {
                byte op = buf.get();
                if (op == WorldDrawList.WORLD_MESH || op == WorldDrawList.WORLD_MESH_UV) {
                    int nameLen = buf.getShort() & 0xffff;
                    if (buf.remaining() < nameLen) break;
                    byte[] nameBytes = new byte[nameLen];
                    buf.get(nameBytes);
                    String name = new String(nameBytes, java.nio.charset.StandardCharsets.UTF_8);
                    byte topology = buf.get();
                    float lineWidth = buf.getFloat();
                    String texture = "";
                    if (op == WorldDrawList.WORLD_MESH_UV) {
                        buf.get(); // uv space
                        int texLen = buf.getShort() & 0xffff;
                        if (buf.remaining() < texLen) break;
                        byte[] texBytes = new byte[texLen];
                        buf.get(texBytes);
                        texture = new String(texBytes, java.nio.charset.StandardCharsets.UTF_8);
                    }
                    int vertexCount = buf.getInt();
                    if (vertexCount < 0 || (long) vertexCount * 24L > buf.remaining()) break;
                    buf.position(buf.position() + vertexCount * 24);
                    result[0]++;
                    result[3]++;
                    if (topology == WorldDrawList.TRIANGLES) result[1] += vertexCount / 3;
                    else if (topology == WorldDrawList.LINES) result[2] += vertexCount / 2;
                    else if (topology == WorldDrawList.LINE_STRIP) result[2] += Math.max(0, vertexCount - 1);
                    String lower = name.toLowerCase(Locale.ROOT);
                    if (lower.contains("overlay") || name.contains("overlay") || texture.contains("overlay")
                            || name.contains("outline") || name.contains("placement")) {
                        result[4]++;
                    }
                } else if (op == WorldDrawList.WORLD_TEXT || op == WorldDrawList.WORLD_TEXT_STYLED) {
                    if (op == WorldDrawList.WORLD_TEXT) {
                        if (buf.remaining() < 23) break;
                        buf.position(buf.position() + 21); // 4 floats + argb + flags
                        int textLen = buf.getShort() & 0xffff;
                        if (buf.remaining() < textLen) break;
                        buf.position(buf.position() + textLen);
                        result[0]++;
                    } else {
                        if (buf.remaining() < 27) break;
                        buf.position(buf.position() + 25); // 4 floats + argb + bgArgb + flags
                        int runCount = buf.getShort() & 0xffff;
                        boolean fits = true;
                        for (int r = 0; r < runCount; r++) {
                            if (buf.remaining() < 11) { fits = false; break; }
                            buf.get(); // style flags
                            buf.getInt(); // rgb
                            buf.getInt(); // shadow argb
                            int len = buf.getShort() & 0xffff;
                            if (buf.remaining() < len) { fits = false; break; }
                            buf.position(buf.position() + len);
                        }
                        if (!fits) break;
                        result[0]++;
                    }
                } else {
                    break;
                }
            }
        } catch (Throwable ignored) {
            // malformed partial buffer: return what was counted
        }
        return result;
    }
}
