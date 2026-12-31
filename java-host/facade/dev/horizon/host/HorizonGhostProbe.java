package dev.horizon.host;

import dev.horizon.facade.HorizonBlocks;
import dev.horizon.facade.WorldDrawList;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.lang.reflect.Proxy;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.Blocks;

/**
 * End-to-end synthetic Litematica ghost-render probe. Litematica and MaLiLib are optional
 * mods that are not on the facade's compile classpath, so every interaction with their
 * classes is reflective; only facade classes ({@code Minecraft}, {@code BlockPos},
 * {@code Blocks}, {@code HorizonBlocks}, {@code Bridge}, {@code WorldDrawList}) are
 * referenced directly.
 *
 * <p>The probe builds a small 3x1x3 stone schematic in front of the player, places it,
 * enables the Litematica render toggles, processes the placement manager's queued chunks,
 * renders three world frames through {@link Bridge#renderWorld}, counts the ops recorded in
 * {@link WorldDrawList}, disables schematic rendering for one negative frame, and restores
 * every config and removes the placement in a {@code finally}. It never throws:
 *
 * <ul>
 *   <li>{@code skipped=no-litematica} when the Litematica classes are absent;</li>
 *   <li>{@code ok=false stage=... error=...} on any failure;</li>
 *   <li>{@code ok=true stage=render ops=... triangles=... lines=... overlayOps=...
 *       overflow=... disabledOps=... disabledTriangles=... blocksSet=... configs=...
 *       frames=3} on success.</li>
 * </ul>
 */
public final class HorizonGhostProbe {
    private HorizonGhostProbe() {}

    private static final String LITEMATICA_RENDERER = "fi.dy.masa.litematica.render.LitematicaRenderer";
    private static final String LITEMATICA_DATA_MANAGER = "fi.dy.masa.litematica.data.DataManager";
    private static final String LITEMATICA_CONFIGS = "fi.dy.masa.litematica.config.Configs";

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

    private static final class DrawStats {
        int ops;
        int triangles;
        int lines;
        int meshes;
        int overlayOps;
        int textOps;
    }

    public static String probeGhostRender() {
        List<ConfigRestore> restores = new ArrayList<>();
        Object placementManager = null;
        Object placement = null;
        Object worldRenderer = null;
        Integer oldStartupCounter = null;
        Class<?> dataManagerClass = null;
        String stage = "litematica";
        try {
            Class<?> rendererClass = findClass(LITEMATICA_RENDERER);
            dataManagerClass = findClass(LITEMATICA_DATA_MANAGER);
            if (rendererClass == null || dataManagerClass == null) return "skipped=no-litematica";

            stage = "no-world";
            Minecraft mc = Minecraft.getInstance();
            if (mc == null || mc.level == null || mc.player == null) return fail(stage, "no-world");

            // A point 3 blocks in front of the player, so the camera's frustum contains the schematic.
            double playerX = mc.player.getX();
            double playerY = mc.player.getY();
            double playerZ = mc.player.getZ();
            double yawRad = Math.toRadians(mc.player.getYRot());
            double lookX = -Math.sin(yawRad);
            double lookZ = Math.cos(yawRad);
            double lookLen = Math.sqrt(lookX * lookX + lookZ * lookZ);
            if (!(lookLen > 0.25) || !Double.isFinite(lookLen)) {
                lookX = 0.0;
                lookZ = 1.0;
                lookLen = 1.0;
            }
            lookX /= lookLen;
            lookZ /= lookLen;
            int originX = (int) Math.floor(playerX + lookX * 3.0);
            int originY = (int) Math.floor(playerY);
            int originZ = (int) Math.floor(playerZ + lookZ * 3.0);
            BlockPos origin = new BlockPos(originX, originY, originZ);

            stage = "configs";
            applyConfigToggle(restores, "Generic", "BETTER_RENDER_ORDER", true);
            applyConfigToggle(restores, "Generic", "LOAD_ENTIRE_SCHEMATICS", true);
            applyConfigToggle(restores, "Generic", "RENDER_THREAD_NO_TIMEOUT", true);
            applyConfigToggle(restores, "Visuals", "ENABLE_RENDERING", true);
            applyConfigToggle(restores, "Visuals", "ENABLE_SCHEMATIC_RENDERING", true);
            applyConfigToggle(restores, "Visuals", "ENABLE_SCHEMATIC_BLOCKS", true);
            applyConfigToggle(restores, "Visuals", "ENABLE_PLACEMENT_BOXES_RENDERING", true);
            applyConfigToggle(restores, "Visuals", "RENDER_PLACEMENT_ENCLOSING_BOX", true);
            applyConfigToggle(restores, "Visuals", "RENDER_PLACEMENT_BOX_SIDES", true);
            applyConfigToggle(restores, "Visuals", "RENDER_PLACEMENT_ENCLOSING_BOX_SIDES", true);
            applyConfigToggle(restores, "Visuals", "ENABLE_SCHEMATIC_OVERLAY", true);
            applyConfigToggle(restores, "Visuals", "SCHEMATIC_OVERLAY_TYPE_EXTRA", true);
            applyConfigToggle(restores, "Visuals", "SCHEMATIC_OVERLAY_TYPE_MISSING", true);
            applyConfigToggle(restores, "Visuals", "RENDER_SCHEMATIC_ENTITIES", true);
            applyConfigToggle(restores, "Visuals", "RENDER_SCHEMATIC_TILE_ENTITIES", true);
            applyConfigToggle(restores, "Visuals", "RENDER_BLOCKS_AS_TRANSLUCENT", true);
            applyConfigToggle(restores, "Visuals", "RENDER_COLLIDING_SCHEMATIC_BLOCKS", true);
            applyConfigToggle(restores, "Visuals", "ENABLE_SCHEMATIC_FAKE_LIGHTING", true);
            applyConfigToggle(restores, "Visuals", "ENABLE_AREA_SELECTION_RENDERING", false);

            stage = "schematic-world";
            Object litematicaRenderer = tryCallStatic(rendererClass, "getInstance");
            if (litematicaRenderer == null) return fail(stage, "no-renderer-instance");
            worldRenderer = tryCall(litematicaRenderer, "getWorldRenderer");
            boolean worldAttached = worldRenderer != null
                && Boolean.TRUE.equals(tryCall(worldRenderer, "hasWorld"));
            if (!worldAttached) {
                try {
                    Class<?> swhClass = findClass("fi.dy.masa.litematica.world.SchematicWorldHandler");
                    Object handler = swhClass != null ? staticFieldValue(swhClass, "INSTANCE") : null;
                    if (handler != null) {
                        tryCall(handler, "recreateSchematicWorld", Boolean.FALSE);
                        litematicaRenderer = tryCallStatic(rendererClass, "getInstance");
                        if (litematicaRenderer != null) {
                            worldRenderer = tryCall(litematicaRenderer, "getWorldRenderer");
                        }
                        worldAttached = worldRenderer != null
                            && Boolean.TRUE.equals(tryCall(worldRenderer, "hasWorld"));
                        if (!worldAttached && litematicaRenderer != null) {
                            Object world = tryCall(handler, "getWorld");
                            if (world != null) {
                                tryCall(litematicaRenderer, "onSchematicWorldChanged", world);
                                worldRenderer = tryCall(litematicaRenderer, "getWorldRenderer");
                                worldAttached = worldRenderer != null
                                    && Boolean.TRUE.equals(tryCall(worldRenderer, "hasWorld"));
                            }
                        }
                    }
                } catch (Throwable ignored) {
                    // report the missing world below
                }
            }
            if (!worldAttached) return fail(stage, "no-schematic-world");
            oldStartupCounter = getIntField(worldRenderer, "renderEntitiesStartupCounter");
            if (oldStartupCounter != null) {
                setIntField(worldRenderer, "renderEntitiesStartupCounter", 0);
            }

            stage = "area-selection";
            Class<?> areaClass = findClass("fi.dy.masa.litematica.selection.AreaSelection");
            if (areaClass == null) return fail(stage, "no-area-selection-class");
            Object area = attemptConstruct(areaClass);
            if (area == null) return fail(stage, "no-area-selection");
            tryCall(area, "setName", "horizon_probe");
            tryCall(area, "setExplicitOrigin", origin);

            stage = "box";
            Class<?> boxClass = findClass("fi.dy.masa.litematica.selection.Box");
            if (boxClass == null) return fail(stage, "no-box-class");
            BlockPos maxPos = new BlockPos(origin.getX() + 2, origin.getY(), origin.getZ() + 2);
            Object box = attemptConstruct(boxClass, origin, maxPos, "Main");
            if (box == null) {
                box = attemptConstruct(boxClass);
                if (box != null) {
                    tryCall(box, "setPos1", origin);
                    tryCall(box, "setPos2", maxPos);
                    tryCall(box, "setName", "Main");
                }
            }
            if (box == null) return fail(stage, "no-box");
            tryCall(box, "updateSize");
            tryCall(box, "setName", "Main");
            Object addedBox = null;
            try {
                addedBox = call(area, "addSubRegionBox", box, Boolean.TRUE);
            } catch (Throwable ignored) {
                // addSubRegionBox returns boolean; a null result is tolerated below
            }
            if (addedBox instanceof Boolean b && !b.booleanValue()) {
                return fail(stage, "addSubRegionBox rejected");
            }

            stage = "create-schematic";
            Class<?> schematicClass = findClass("fi.dy.masa.litematica.schematic.LitematicaSchematic");
            if (schematicClass == null) return fail(stage, "no-schematic-class");
            Object schematic = tryCallStatic(schematicClass, "createEmptySchematic", area, "horizon_probe");
            if (schematic == null) return fail(stage, "createEmptySchematic returned null");

            stage = "fill-blocks";
            String regionName = firstRegionName(schematic);
            if (regionName == null) regionName = "Main";
            Object container = tryCall(schematic, "getSubRegionContainer", regionName);
            if (container == null && !"Main".equals(regionName)) {
                container = tryCall(schematic, "getSubRegionContainer", "Main");
            }
            if (container == null) container = firstBlockContainer(schematic);
            if (container == null) return fail(stage, "no-block-container");
            Object stoneState = stoneState();
            if (stoneState == null) return fail(stage, "no-stone-state");
            int blocksSet = 0;
            for (int x = 0; x < 3; x++) {
                for (int y = 0; y < 1; y++) {
                    for (int z = 0; z < 3; z++) {
                        try {
                            call(container, "set", Integer.valueOf(x), Integer.valueOf(y), Integer.valueOf(z), stoneState);
                            blocksSet++;
                        } catch (Throwable ignored) {
                            // count only successful fills
                        }
                    }
                }
            }
            if (blocksSet == 0) return fail(stage, "container.set failed");

            stage = "placement";
            Class<?> placementClass = findClass("fi.dy.masa.litematica.schematic.placement.SchematicPlacement");
            if (placementClass == null) return fail(stage, "no-placement-class");
            Object createdPlacement = null;
            try {
                createdPlacement = callStatic(placementClass, "createFor", schematic, origin,
                    "horizon_probe", Boolean.TRUE, Boolean.TRUE);
            } catch (Throwable ignored) {
                // fall back to the constructor below
            }
            if (createdPlacement == null) {
                createdPlacement = attemptConstruct(placementClass, schematic, origin,
                    "horizon_probe", Boolean.TRUE, Boolean.TRUE);
            }
            if (createdPlacement == null) return fail(stage, "could not create placement");
            placement = createdPlacement;
            Object subRegion = tryCall(placement, "getRelativeSubRegionPlacement", "Main");
            if (subRegion == null) {
                Object consumer = infoMessageConsumer();
                if (consumer != null) {
                    tryCall(placement, "resetAllSubRegionsToSchematicValues", consumer);
                    subRegion = tryCall(placement, "getRelativeSubRegionPlacement", "Main");
                    if (subRegion == null) {
                        tryCall(placement, "resetAllSubRegionsToSchematicValues", consumer, Boolean.TRUE);
                        subRegion = tryCall(placement, "getRelativeSubRegionPlacement", "Main");
                    }
                }
            }
            tryCall(placement, "setEnabled", Boolean.TRUE);
            tryCall(placement, "setShouldBeSaved", Boolean.FALSE);
            if (subRegion == null) {
                Object subs = tryCall(placement, "getAllSubRegionsPlacements");
                if (subs instanceof Collection<?> collection && collection.isEmpty()) {
                    return fail(stage, "no-subregion-placement");
                }
            }

            stage = "placement-add";
            placementManager = tryCallStatic(dataManagerClass, "getSchematicPlacementManager");
            if (placementManager == null) return fail(stage, "no-placement-manager");
            boolean added = false;
            try {
                Object result = call(placementManager, "addSchematicPlacement", placement, Boolean.FALSE);
                added = !(result instanceof Boolean b) || b.booleanValue();
            } catch (Throwable ignored) {
                // fall through to the other overloads and list fallback
            }
            if (!added) {
                try {
                    Object result = call(placementManager, "addSchematicPlacement", placement);
                    added = !(result instanceof Boolean b) || b.booleanValue();
                } catch (Throwable ignored) {
                    // fall through to the list fallback
                }
            }
            if (!added) {
                added = addToPlacementCollection(placementManager, placement);
                if (added) tryCall(placementManager, "addTouchedChunksFor", placement);
            }
            if (!added) return fail(stage, "addSchematicPlacement failed");
            tryCall(placementManager, "markChunksForRebuild", placement);

            stage = "process-chunks";
            drainQueuedChunks(dataManagerClass, placementManager);

            stage = "render";
            double eyeX = mc.player.getX();
            double eyeY = mc.player.getY() + (double) mc.player.getEyeHeight();
            double eyeZ = mc.player.getZ();
            double targetX = origin.getX() + 1.5;
            double targetY = origin.getY() + 0.5;
            double targetZ = origin.getZ() + 1.5;
            double dx = targetX - eyeX;
            double dy = targetY - eyeY;
            double dz = targetZ - eyeZ;
            double horizontal = Math.sqrt(dx * dx + dz * dz);
            float yRot = horizontal > 1.0E-4
                ? (float) Math.toDegrees(Math.atan2(-dx, dz)) : 0.0F;
            float xRot = (float) Math.toDegrees(Math.atan2(-dy, Math.max(horizontal, 1.0E-4)));

            int frameCount = 3;
            DrawStats last = new DrawStats();
            for (int frame = 0; frame < frameCount; frame++) {
                Bridge.renderWorld(0.0F, eyeX, eyeY, eyeZ, yRot, xRot, 70.0F, 1280, 720, 768.0F);
                last = parseWorldDraw();
            }
            boolean overflow = WorldDrawList.overflow != 0;

            Object enableRendering = findConfig(restores, "ENABLE_RENDERING");
            Object enableSchematic = findConfig(restores, "ENABLE_SCHEMATIC_RENDERING");
            Object enableBlocks = findConfig(restores, "ENABLE_SCHEMATIC_BLOCKS");
            if (enableRendering != null) setConfigBooleanValue(enableRendering, false);
            if (enableSchematic != null) setConfigBooleanValue(enableSchematic, false);
            if (enableBlocks != null) setConfigBooleanValue(enableBlocks, false);
            Bridge.renderWorld(0.0F, eyeX, eyeY, eyeZ, yRot, xRot, 70.0F, 1280, 720, 768.0F);
            DrawStats disabled = parseWorldDraw();

            boolean ok = last.triangles > 0 || last.ops > 0;
            StringBuilder sb = new StringBuilder();
            sb.append("ok=").append(ok)
                .append(" stage=render");
            if (!ok) sb.append(" error=no-ghost-draws");
            sb.append(" ops=").append(last.ops)
                .append(" triangles=").append(last.triangles)
                .append(" lines=").append(last.lines)
                .append(" overlayOps=").append(last.overlayOps)
                .append(" overflow=").append(overflow)
                .append(" disabledOps=").append(disabled.ops)
                .append(" disabledTriangles=").append(disabled.triangles)
                .append(" blocksSet=").append(blocksSet)
                .append(" configs=").append(restores.size())
                .append(" frames=").append(frameCount);
            return sb.toString();
        } catch (Throwable t) {
            return fail(stage, String.valueOf(t));
        } finally {
            try {
                if (placementManager != null && placement != null) {
                    boolean removed = false;
                    try {
                        Object result = call(placementManager, "removeSchematicPlacement", placement);
                        removed = !(result instanceof Boolean b) || b.booleanValue();
                    } catch (Throwable ignored) {
                        // try the two-argument overload below
                    }
                    if (!removed) {
                        tryCall(placementManager, "removeSchematicPlacement", placement, Boolean.TRUE);
                    }
                    removeFromPlacementCollection(placementManager, placement);
                }
            } catch (Throwable ignored) {
                // best-effort cleanup
            }
            try {
                if (placementManager != null) drainQueuedChunks(dataManagerClass, placementManager);
            } catch (Throwable ignored) {
                // best-effort queue cleanup
            }
            for (int i = restores.size() - 1; i >= 0; i--) {
                ConfigRestore restore = restores.get(i);
                try {
                    setConfigBooleanValue(restore.config, restore.oldValue);
                } catch (Throwable ignored) {
                    // best-effort config restore
                }
            }
            if (worldRenderer != null && oldStartupCounter != null) {
                try {
                    setIntField(worldRenderer, "renderEntitiesStartupCounter", oldStartupCounter.intValue());
                } catch (Throwable ignored) {
                    // best-effort field restore
                }
            }
        }
    }

    // ---- config reflection ----

    private static ConfigRestore applyConfigToggle(List<ConfigRestore> restores, String owner, String name,
                                                   boolean value) {
        try {
            Field field = findConfigField(owner, name);
            if (field == null) return null;
            field.setAccessible(true);
            Object config = field.get(null);
            if (config == null) return null;
            Boolean old = getConfigBoolean(config);
            if (old == null) return null;
            if (!setConfigBooleanValue(config, value)) return null;
            for (ConfigRestore restore : restores) {
                if (restore.config == config) return restore;
            }
            ConfigRestore restore = new ConfigRestore(config, old.booleanValue(), name);
            restores.add(restore);
            return restore;
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static Field findConfigField(String owner, String name) {
        List<Class<?>> candidates = new ArrayList<>();
        if (owner != null) {
            Class<?> c = findClass(LITEMATICA_CONFIGS + "$" + owner);
            if (c != null) candidates.add(c);
        }
        for (String nested : new String[]{"Generic", "Visuals"}) {
            Class<?> c = findClass(LITEMATICA_CONFIGS + "$" + nested);
            if (c != null && !candidates.contains(c)) candidates.add(c);
        }
        Class<?> configs = findClass(LITEMATICA_CONFIGS);
        if (configs != null) {
            if (!candidates.contains(configs)) candidates.add(configs);
            try {
                for (Class<?> nested : configs.getDeclaredClasses()) {
                    if (nested != null && !candidates.contains(nested)) candidates.add(nested);
                }
            } catch (Throwable ignored) {
                // scan what is available
            }
        }
        for (Class<?> candidate : candidates) {
            Field field = findStaticField(candidate, name);
            if (field != null) return field;
        }
        return null;
    }

    private static Object findConfig(List<ConfigRestore> restores, String label) {
        for (ConfigRestore restore : restores) {
            if (restore.label.equals(label)) return restore.config;
        }
        return null;
    }

    private static Boolean getConfigBoolean(Object config) {
        if (config instanceof Boolean b) return b;
        for (String methodName : new String[]{"getBooleanValue", "getValue"}) {
            try {
                Object value = call(config, methodName);
                if (value instanceof Boolean b) return b;
            } catch (Throwable ignored) {
                // try the next shape
            }
        }
        for (String fieldName : new String[]{"value", "booleanValue"}) {
            Object value = fieldValue(config, fieldName);
            if (value instanceof Boolean b) return b;
        }
        return null;
    }

    private static boolean setConfigBooleanValue(Object config, boolean value) {
        if (config == null) return false;
        for (String methodName : new String[]{"setBooleanValue", "setValue"}) {
            try {
                Method method = findMethod(config.getClass(), methodName, false, new Object[]{Boolean.valueOf(value)});
                if (method != null) {
                    method.setAccessible(true);
                    method.invoke(config, Boolean.valueOf(value));
                    return true;
                }
            } catch (Throwable ignored) {
                // try the next shape
            }
        }
        Field field = findField(config.getClass(), "value");
        if (field != null && (field.getType() == boolean.class || field.getType() == Boolean.class)) {
            try {
                field.setAccessible(true);
                field.set(config, Boolean.valueOf(value));
                return true;
            } catch (Throwable ignored) {
                // no usable setter
            }
        }
        return false;
    }

    // ---- Litematica reflection helpers ----

    private static Object stoneState() {
        try {
            Object state = HorizonBlocks.defaultState("minecraft:stone");
            if (state != null) return state;
        } catch (Throwable ignored) {
            // fall back to Blocks.STONE below
        }
        try {
            return Blocks.STONE.defaultBlockState();
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static String firstRegionName(Object schematic) {
        for (String methodName : new String[]{"getAreas", "getAreaPositions", "getAreaSizes"}) {
            Object result = tryCall(schematic, methodName);
            if (result instanceof Map<?, ?> map && !map.isEmpty()) {
                for (Object key : map.keySet()) {
                    if (key instanceof String s && !s.isEmpty()) return s;
                }
            }
        }
        Object map = fieldValue(schematic, "blockContainers");
        if (map instanceof Map<?, ?> m && !m.isEmpty()) {
            for (Object key : m.keySet()) {
                if (key instanceof String s && !s.isEmpty()) return s;
            }
        }
        return null;
    }

    private static Object firstBlockContainer(Object schematic) {
        Object map = fieldValue(schematic, "blockContainers");
        if (map instanceof Map<?, ?> m) {
            for (Object value : m.values()) {
                if (value != null) return value;
            }
        }
        return null;
    }

    private static Object infoMessageConsumer() {
        try {
            Class<?> infoUtils = findClass("fi.dy.masa.malilib.util.InfoUtils");
            if (infoUtils != null) {
                Object consumer = staticFieldValue(infoUtils, "INFO_MESSAGE_CONSUMER");
                if (consumer != null) return consumer;
            }
        } catch (Throwable ignored) {
            // fall back to a no-op proxy below
        }
        try {
            Class<?> consumerInterface = findClass("fi.dy.masa.malilib.interfaces.IStringConsumer");
            if (consumerInterface != null && consumerInterface.isInterface()) {
                InvocationHandler handler = (proxy, method, args) -> defaultReturn(method.getReturnType());
                return Proxy.newProxyInstance(consumerInterface.getClassLoader(),
                    new Class<?>[]{consumerInterface}, handler);
            }
        } catch (Throwable ignored) {
            // no consumer available
        }
        return null;
    }

    private static Object defaultReturn(Class<?> type) {
        if (type == null || type == void.class) return null;
        if (type == boolean.class) return Boolean.FALSE;
        if (type == int.class) return Integer.valueOf(0);
        if (type == long.class) return Long.valueOf(0L);
        if (type == float.class) return Float.valueOf(0.0F);
        if (type == double.class) return Double.valueOf(0.0D);
        if (type == short.class) return Short.valueOf((short) 0);
        if (type == byte.class) return Byte.valueOf((byte) 0);
        if (type == char.class) return Character.valueOf('\0');
        return null;
    }

    private static int drainQueuedChunks(Class<?> dataManagerClass, Object manager) {
        if (manager == null) return 0;
        int processed = 0;
        for (int i = 0; i < 400; i++) {
            if (dataManagerClass != null) tryCallStatic(dataManagerClass, "onClientTickStart");
            boolean queued;
            try {
                Object value = call(manager, "hasQueuedChunks");
                if (value instanceof Boolean b) queued = b.booleanValue();
                else break;
            } catch (Throwable ignored) {
                break;
            }
            if (!queued) break;
            try {
                call(manager, "processQueuedChunks");
                processed++;
            } catch (Throwable ignored) {
                break;
            }
        }
        return processed;
    }

    @SuppressWarnings("unchecked")
    private static boolean addToPlacementCollection(Object manager, Object placement) {
        if (manager == null || placement == null) return false;
        for (Class<?> c = manager.getClass(); c != null; c = c.getSuperclass()) {
            for (Field field : c.getDeclaredFields()) {
                if (!Collection.class.isAssignableFrom(field.getType())) continue;
                try {
                    field.setAccessible(true);
                    Object value = field.get(manager);
                    if (value instanceof Collection<?> col) {
                        Collection<Object> collection = (Collection<Object>) col;
                        if (collection.contains(placement)) return true;
                        try {
                            if (collection.add(placement)) return true;
                        } catch (Throwable ignored) {
                            // try another collection field
                        }
                    }
                } catch (Throwable ignored) {
                    // try another field
                }
            }
        }
        return false;
    }

    private static boolean removeFromPlacementCollection(Object manager, Object placement) {
        if (manager == null || placement == null) return false;
        for (Class<?> c = manager.getClass(); c != null; c = c.getSuperclass()) {
            for (Field field : c.getDeclaredFields()) {
                if (!Collection.class.isAssignableFrom(field.getType())) continue;
                try {
                    field.setAccessible(true);
                    Object value = field.get(manager);
                    if (value instanceof Collection<?> col) {
                        if (col.remove(placement)) return true;
                    }
                } catch (Throwable ignored) {
                    // try another field
                }
            }
        }
        return false;
    }

    private static Integer getIntField(Object target, String name) {
        if (target == null) return null;
        Field field = findField(target.getClass(), name);
        if (field == null || (field.getType() != int.class && field.getType() != Integer.class)) return null;
        try {
            field.setAccessible(true);
            Object value = field.get(target);
            return value instanceof Number n ? Integer.valueOf(n.intValue()) : null;
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static boolean setIntField(Object target, String name, int value) {
        if (target == null) return false;
        Field field = findField(target.getClass(), name);
        if (field == null || (field.getType() != int.class && field.getType() != Integer.class)) return false;
        try {
            field.setAccessible(true);
            field.set(target, Integer.valueOf(value));
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }

    // ---- WorldDrawList parsing (mirrors WorldDrawList's documented wire layout) ----

    private static DrawStats parseWorldDraw() {
        DrawStats stats = new DrawStats();
        try {
            ByteBuffer source = WorldDrawList.BUF.duplicate().order(ByteOrder.LITTLE_ENDIAN);
            int used = source.getInt(0);
            int limit = Math.min(Math.max(0, used), source.capacity());
            if (limit < 5) return stats;
            source.position(4);
            source.limit(limit);
            while (source.remaining() > 0) {
                byte op = source.get();
                if (op == WorldDrawList.WORLD_MESH || op == WorldDrawList.WORLD_MESH_UV) {
                    if (source.remaining() < 2) break;
                    int nameLen = source.getShort() & 0xffff;
                    if (source.remaining() < nameLen) break;
                    byte[] nameBytes = new byte[nameLen];
                    source.get(nameBytes);
                    String name = new String(nameBytes, StandardCharsets.UTF_8);
                    if (source.remaining() < 5) break;
                    byte topology = source.get();
                    source.getFloat(); // line width
                    String texture = "";
                    if (op == WorldDrawList.WORLD_MESH_UV) {
                        if (source.remaining() < 3) break;
                        source.get(); // uv space
                        int texLen = source.getShort() & 0xffff;
                        if (source.remaining() < texLen) break;
                        byte[] texBytes = new byte[texLen];
                        source.get(texBytes);
                        texture = new String(texBytes, StandardCharsets.UTF_8);
                    }
                    if (source.remaining() < 4) break;
                    int vertexCount = source.getInt();
                    if (vertexCount < 0 || (long) vertexCount * 24L > (long) source.remaining()) break;
                    source.position(source.position() + vertexCount * 24);
                    stats.ops++;
                    stats.meshes++;
                    if (topology == WorldDrawList.TRIANGLES) {
                        stats.triangles += vertexCount / 3;
                    } else if (topology == WorldDrawList.LINES) {
                        stats.lines += vertexCount / 2;
                    } else if (topology == WorldDrawList.LINE_STRIP) {
                        stats.lines += Math.max(0, vertexCount - 1);
                    }
                    String lower = (name + " " + texture).toLowerCase(Locale.ROOT);
                    if (lower.contains("overlay") || lower.contains("outline")
                            || lower.contains("placement") || lower.contains("debug")
                            || lower.contains("position_color") || lower.contains("line")) {
                        stats.overlayOps++;
                    }
                } else if (op == WorldDrawList.WORLD_TEXT) {
                    if (source.remaining() < 23) break;
                    source.position(source.position() + 21);
                    int textLen = source.getShort() & 0xffff;
                    if (source.remaining() < textLen) break;
                    source.position(source.position() + textLen);
                    stats.ops++;
                    stats.textOps++;
                } else if (op == WorldDrawList.WORLD_TEXT_STYLED) {
                    if (source.remaining() < 27) break;
                    source.position(source.position() + 25);
                    int runCount = source.getShort() & 0xffff;
                    boolean fits = true;
                    for (int run = 0; run < runCount; run++) {
                        if (source.remaining() < 11) {
                            fits = false;
                            break;
                        }
                        source.get(); // style flags
                        source.getInt(); // rgb
                        source.getInt(); // shadow argb
                        int len = source.getShort() & 0xffff;
                        if (source.remaining() < len) {
                            fits = false;
                            break;
                        }
                        source.position(source.position() + len);
                    }
                    if (!fits) break;
                    stats.ops++;
                    stats.textOps++;
                } else {
                    break;
                }
            }
        } catch (Throwable ignored) {
            // malformed partial buffer: keep the counts parsed so far
        }
        return stats;
    }

    // ---- generic reflection plumbing ----

    private static Class<?> findClass(String name) {
        try {
            return Class.forName(name);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static Object tryCall(Object target, String name, Object... args) {
        try {
            return call(target, name, args);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static Object tryCallStatic(Class<?> cls, String name, Object... args) {
        if (cls == null) return null;
        try {
            return call(cls, name, args);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static Object call(Object target, String name, Object... args) throws Throwable {
        if (target == null || name == null) throw new NullPointerException("null target/method " + name);
        boolean isStatic = target instanceof Class<?>;
        Class<?> cls = isStatic ? (Class<?>) target : target.getClass();
        Method method = findMethod(cls, name, isStatic, args);
        if (method == null) {
            throw new NoSuchMethodException((isStatic ? cls.getName() : cls.getName() + "#")
                + "." + name + "/" + (args == null ? 0 : args.length));
        }
        method.setAccessible(true);
        try {
            return method.invoke(isStatic ? null : target, args);
        } catch (java.lang.reflect.InvocationTargetException e) {
            Throwable cause = e.getCause();
            throw cause != null ? cause : e;
        }
    }

    private static Object callStatic(Class<?> cls, String name, Object... args) throws Throwable {
        return call(cls, name, args);
    }

    private static Object attemptConstruct(Class<?> cls, Object... args) {
        try {
            return construct(cls, args);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static Object construct(Class<?> cls, Object... args) throws Throwable {
        if (cls == null) throw new NullPointerException("null class");
        Constructor<?> best = null;
        int bestScore = -1;
        for (Constructor<?> ctor : cls.getDeclaredConstructors()) {
            Class<?>[] params = ctor.getParameterTypes();
            if (params.length != args.length) continue;
            if (!compatible(params, args)) continue;
            int score = score(params, args);
            if (score > bestScore) {
                best = ctor;
                bestScore = score;
            }
        }
        if (best == null) throw new NoSuchMethodException(cls.getName() + "/" + args.length);
        best.setAccessible(true);
        try {
            return best.newInstance(args);
        } catch (java.lang.reflect.InvocationTargetException e) {
            Throwable cause = e.getCause();
            throw cause != null ? cause : e;
        }
    }

    private static Method findMethod(Class<?> cls, String name, boolean wantStatic, Object[] args) {
        if (cls == null || name == null) return null;
        Object[] safeArgs = args == null ? new Object[0] : args;
        Method best = null;
        int bestScore = -1;
        for (Method method : allMethods(cls)) {
            if (!method.getName().equals(name)) continue;
            if (Modifier.isStatic(method.getModifiers()) != wantStatic) continue;
            Class<?>[] params = method.getParameterTypes();
            if (params.length != safeArgs.length) continue;
            if (!compatible(params, safeArgs)) continue;
            int score = score(params, safeArgs);
            if (score > bestScore) {
                best = method;
                bestScore = score;
            }
        }
        return best;
    }

    private static List<Method> allMethods(Class<?> cls) {
        List<Method> result = new ArrayList<>();
        for (Class<?> c = cls; c != null; c = c.getSuperclass()) {
            try {
                for (Method method : c.getDeclaredMethods()) result.add(method);
            } catch (Throwable ignored) {
                // skip inaccessible class metadata
            }
        }
        try {
            for (Method method : cls.getMethods()) result.add(method);
        } catch (Throwable ignored) {
            // skip inaccessible class metadata
        }
        return result;
    }

    private static boolean compatible(Class<?>[] params, Object[] args) {
        for (int i = 0; i < params.length; i++) {
            if (!compatible(params[i], args[i])) return false;
        }
        return true;
    }

    private static boolean compatible(Class<?> param, Object arg) {
        if (arg == null) return !param.isPrimitive();
        if (param.isInstance(arg)) return true;
        if (!param.isPrimitive()) return false;
        if (param == boolean.class) return arg instanceof Boolean;
        if (param == int.class) return arg instanceof Integer || arg instanceof Short || arg instanceof Byte;
        if (param == long.class) {
            return arg instanceof Long || arg instanceof Integer || arg instanceof Short || arg instanceof Byte;
        }
        if (param == float.class) return arg instanceof Float;
        if (param == double.class) {
            return arg instanceof Double || arg instanceof Float || arg instanceof Integer
                || arg instanceof Long || arg instanceof Short || arg instanceof Byte;
        }
        if (param == short.class) return arg instanceof Short || arg instanceof Byte;
        if (param == byte.class) return arg instanceof Byte;
        if (param == char.class) return arg instanceof Character;
        return false;
    }

    private static int score(Class<?>[] params, Object[] args) {
        int score = 0;
        for (int i = 0; i < params.length; i++) {
            Class<?> param = params[i];
            Object arg = args[i];
            if (arg == null) continue;
            if (param == arg.getClass()) score += 2;
            else if (param.isPrimitive() && param == primitiveFor(arg.getClass())) score += 2;
            else if (!param.isPrimitive() && param.isAssignableFrom(arg.getClass())) score += 1;
        }
        return score;
    }

    private static Class<?> primitiveFor(Class<?> wrapper) {
        if (wrapper == Boolean.class) return boolean.class;
        if (wrapper == Integer.class) return int.class;
        if (wrapper == Long.class) return long.class;
        if (wrapper == Float.class) return float.class;
        if (wrapper == Double.class) return double.class;
        if (wrapper == Short.class) return short.class;
        if (wrapper == Byte.class) return byte.class;
        if (wrapper == Character.class) return char.class;
        return null;
    }

    private static Field findStaticField(Class<?> cls, String name) {
        for (Class<?> c = cls; c != null; c = c.getSuperclass()) {
            try {
                Field field = c.getDeclaredField(name);
                if (!Modifier.isStatic(field.getModifiers())) continue;
                field.setAccessible(true);
                return field;
            } catch (NoSuchFieldException ignored) {
                // try the superclass
            } catch (Throwable ignored) {
                return null;
            }
        }
        try {
            Field field = cls.getField(name);
            if (Modifier.isStatic(field.getModifiers())) {
                field.setAccessible(true);
                return field;
            }
        } catch (Throwable ignored) {
            // absent
        }
        return null;
    }

    private static Field findField(Class<?> cls, String name) {
        if (cls == null || name == null) return null;
        for (Class<?> c = cls; c != null; c = c.getSuperclass()) {
            try {
                Field field = c.getDeclaredField(name);
                field.setAccessible(true);
                return field;
            } catch (NoSuchFieldException ignored) {
                // try the superclass
            } catch (Throwable ignored) {
                return null;
            }
        }
        try {
            Field field = cls.getField(name);
            field.setAccessible(true);
            return field;
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static Object staticFieldValue(Class<?> cls, String name) {
        Field field = findStaticField(cls, name);
        if (field == null) return null;
        try {
            return field.get(null);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static Object fieldValue(Object target, String name) {
        if (target == null) return null;
        Field field = findField(target.getClass(), name);
        if (field == null) return null;
        try {
            return field.get(target);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static String fail(String stage, String error) {
        return "ok=false stage=" + stage + " error=" + sanitize(error == null ? "unknown" : error);
    }

    private static String sanitize(String value) {
        if (value == null) return "";
        return value.replace('\n', ' ').replace('\r', ' ').trim();
    }
}
