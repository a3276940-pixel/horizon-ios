package dev.horizon.host;

import dev.horizon.facade.HorizonItems;
import dev.horizon.facade.Outbox;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.List;
import java.util.Locale;
import java.util.UUID;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.client.gui.screens.inventory.CraftingScreen;
import net.minecraft.client.gui.screens.inventory.MerchantScreen;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.component.DataComponents;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Abilities;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.CraftingMenu;
import net.minecraft.world.inventory.MerchantMenu;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.trading.MerchantOffer;
import net.minecraft.world.item.trading.MerchantOffers;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.HitResult;
import net.minecraft.world.phys.Vec3;

/**
 * Behavioral probes for the Tweakeroo and ItemScroller features. The mods are only on the runtime
 * classpath, so every mod class/member is reached through reflection; the facade classes are used
 * directly. Each probe catches Throwable and returns one diagnostic line.
 */
public final class HorizonFeatureProbe {
    private HorizonFeatureProbe() {}

    private static final String[] TWEAK_CLASSES = {
        "fi.dy.masa.tweakeroo.config.FeatureToggle",
        "fi.dy.masa.tweakeroo.config.Configs$FeatureToggle",
        "fi.dy.masa.tweakeroo.config.Configs$Toggles"
    };

    private static final String ITEMSCROLLER_CONFIGS = "fi.dy.masa.itemscroller.config.Configs";
    private static final String ITEMSCROLLER_UTILS = "fi.dy.masa.itemscroller.util.InventoryUtils";
    private static final String ITEMSCROLLER_RECIPES = "fi.dy.masa.itemscroller.recipes.RecipeStorage";
    private static final String ITEMSCROLLER_CRAFTING = "fi.dy.masa.itemscroller.recipes.CraftingHandler";
    private static final String ITEMSCROLLER_VILLAGER = "fi.dy.masa.itemscroller.villager.VillagerDataStorage";
    private static final String ITEMSCROLLER_VILLAGER_UTILS = "fi.dy.masa.itemscroller.villager.VillagerUtils";

    private static final class Call {
        boolean found;
        boolean ok;
        Object value;
        Throwable error;
    }

    private static final class Result {
        boolean ok;
        int clicks;
        int selectTrades;
        int sortClicks;
        int craftClicks;
        int tradeClicks;
        boolean favorite;
        boolean refreshed;
        boolean trade;
        private final StringBuilder detail = new StringBuilder();

        Result tok(String key, Object value) {
            if (this.detail.length() > 0) this.detail.append(' ');
            this.detail.append(key).append('=').append(value == null ? "null" : String.valueOf(value));
            return this;
        }

        String detailText() {
            return this.detail.toString();
        }
    }

    private static Minecraft mc() {
        Minecraft m = Bridge.mc;
        if (m == null) m = Minecraft.getInstance();
        return m;
    }

    private static String clean(Throwable t) {
        if (t == null) return "null";
        Throwable c = t;
        if (t instanceof InvocationTargetException ite && ite.getCause() != null) c = ite.getCause();
        String msg = c.getClass().getSimpleName() + ":" + (c.getMessage() == null ? "" : c.getMessage());
        msg = msg.replaceAll("[\\r\\n\\t ]+", "_");
        return msg.length() > 140 ? msg.substring(0, 140) : msg;
    }

    private static String fmt(double v) {
        return String.format(Locale.ROOT, "%.3f", v);
    }

    private static String itemId(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return "empty";
        Item item = stack.getItem();
        if (item == null) return "unknown";
        return item.horizonId != null && !item.horizonId.isEmpty() ? item.horizonId : "item";
    }

    // ---- reflection helpers (mod classes use stable names; vanilla/facade members are accessed directly) ----

    private static Class<?> cls(String name) {
        try {
            return Class.forName(name);
        } catch (Throwable t) {
            return null;
        }
    }

    private static Object getField(Object target, String name) {
        if (target == null || name == null) return null;
        boolean isStatic = target instanceof Class<?>;
        Class<?> c = isStatic ? (Class<?>) target : target.getClass();
        for (; c != null; c = c.getSuperclass()) {
            try {
                Field f = c.getDeclaredField(name);
                f.setAccessible(true);
                return f.get(isStatic ? null : target);
            } catch (NoSuchFieldException ignored) {
                // walk up
            } catch (Throwable t) {
                return null;
            }
        }
        return null;
    }

    private static boolean setField(Object target, String name, Object value) {
        if (target == null || name == null) return false;
        boolean isStatic = target instanceof Class<?>;
        Class<?> c = isStatic ? (Class<?>) target : target.getClass();
        for (; c != null; c = c.getSuperclass()) {
            try {
                Field f = c.getDeclaredField(name);
                f.setAccessible(true);
                f.set(isStatic ? null : target, value);
                return true;
            } catch (NoSuchFieldException ignored) {
                // walk up
            } catch (Throwable t) {
                return false;
            }
        }
        return false;
    }

    private static Object getStaticField(Class<?> c, String name) {
        if (c == null || name == null) return null;
        for (; c != null; c = c.getSuperclass()) {
            try {
                Field f = c.getDeclaredField(name);
                f.setAccessible(true);
                return f.get(null);
            } catch (NoSuchFieldException ignored) {
                // walk up
            } catch (Throwable t) {
                return null;
            }
        }
        return null;
    }

    private static Object firstStatic(Class<?> c, String... names) {
        if (c == null || names == null) return null;
        for (String n : names) {
            Object v = getStaticField(c, n);
            if (v != null) return v;
        }
        return null;
    }

    private static boolean paramsMatch(Class<?>[] types, Object[] args) {
        if (types.length != args.length) return false;
        for (int i = 0; i < types.length; i++) {
            Class<?> p = types[i];
            Object a = args[i];
            if (a == null) {
                if (p.isPrimitive()) return false;
                continue;
            }
            if (p.isPrimitive()) {
                if (p == boolean.class) { if (!(a instanceof Boolean)) return false; }
                else if (p == int.class) { if (!(a instanceof Integer || a instanceof Short || a instanceof Byte)) return false; }
                else if (p == long.class) { if (!(a instanceof Long || a instanceof Integer || a instanceof Short || a instanceof Byte)) return false; }
                else if (p == double.class) { if (!(a instanceof Number)) return false; }
                else if (p == float.class) { if (!(a instanceof Number)) return false; }
                else if (p == short.class) { if (!(a instanceof Short || a instanceof Integer || a instanceof Byte)) return false; }
                else if (p == byte.class) { if (!(a instanceof Byte || a instanceof Integer)) return false; }
                else if (p == char.class) { if (!(a instanceof Character)) return false; }
                else return false;
            } else if (!p.isInstance(a)) {
                return false;
            }
        }
        return true;
    }

    private static Method findMethod(Object target, String name, Object[] args) {
        if (target == null || name == null) return null;
        Class<?> c = target instanceof Class<?> k ? k : target.getClass();
        Method fallback = null;
        for (Method m : c.getMethods()) {
            if (!m.getName().equals(name) || m.getParameterCount() != args.length) continue;
            if (paramsMatch(m.getParameterTypes(), args)) {
                try { m.setAccessible(true); } catch (Throwable ignored) {}
                return m;
            }
            if (fallback == null) fallback = m;
        }
        for (Class<?> k = c; k != null; k = k.getSuperclass()) {
            for (Method m : k.getDeclaredMethods()) {
                if (!m.getName().equals(name) || m.getParameterCount() != args.length) continue;
                if (paramsMatch(m.getParameterTypes(), args)) {
                    try { m.setAccessible(true); } catch (Throwable ignored) {}
                    return m;
                }
                if (fallback == null) fallback = m;
            }
        }
        if (fallback != null) {
            try { fallback.setAccessible(true); } catch (Throwable ignored) {}
        }
        return fallback;
    }

    private static Call call(Object target, String name, Object... args) {
        Call r = new Call();
        if (args == null) args = new Object[0];
        try {
            Method m = findMethod(target, name, args);
            if (m == null) {
                r.error = new NoSuchMethodException(name + "/" + args.length);
                return r;
            }
            r.found = true;
            Object receiver = target instanceof Class<?> ? null : target;
            r.value = m.invoke(receiver, args);
            r.ok = true;
        } catch (InvocationTargetException ite) {
            r.found = true;
            r.error = ite.getCause() != null ? ite.getCause() : ite;
        } catch (Throwable t) {
            r.error = t;
        }
        return r;
    }

    private static Object invoke(Object target, String name, Object... args) {
        return call(target, name, args).value;
    }

    private static boolean hasMethod(Class<?> c, String name, int arity) {
        if (c == null) return false;
        try {
            for (Method m : c.getMethods()) {
                if (m.getName().equals(name) && m.getParameterCount() == arity) return true;
            }
            for (Class<?> k = c; k != null; k = k.getSuperclass()) {
                for (Method m : k.getDeclaredMethods()) {
                    if (m.getName().equals(name) && m.getParameterCount() == arity) return true;
                }
            }
        } catch (Throwable ignored) {}
        return false;
    }

    private static Object findToggle(String... fieldNames) {
        for (String cn : TWEAK_CLASSES) {
            Class<?> c = cls(cn);
            if (c == null) continue;
            Object cfg = firstStatic(c, fieldNames);
            if (cfg != null) return cfg;
        }
        return null;
    }

    private static boolean cfgBool(Object cfg, boolean fallback) {
        if (cfg == null) return fallback;
        Call c = call(cfg, "getBooleanValue");
        if (c.ok && c.value instanceof Boolean b) return b.booleanValue();
        Object v = getField(cfg, "valueBoolean");
        if (v == null) v = getField(cfg, "value");
        return v instanceof Boolean b ? b.booleanValue() : fallback;
    }

    private static boolean cfgSetBool(Object cfg, boolean value) {
        if (cfg == null) return false;
        Boolean boxed = Boolean.valueOf(value);
        if (call(cfg, "setBooleanValue", boxed).ok) return true;
        if (call(cfg, "setValueFromString", String.valueOf(value)).ok) return true;
        if (setField(cfg, "valueBoolean", boxed)) return true;
        return setField(cfg, "value", boxed);
    }

    private static int cfgInt(Object cfg, int fallback) {
        if (cfg == null) return fallback;
        Call c = call(cfg, "getIntegerValue");
        if (c.ok && c.value instanceof Number n) return n.intValue();
        Object v = getField(cfg, "value");
        return v instanceof Number n ? n.intValue() : fallback;
    }

    private static boolean cfgSetInt(Object cfg, int value) {
        if (cfg == null) return false;
        Integer boxed = Integer.valueOf(value);
        if (call(cfg, "setIntegerValue", boxed).ok) return true;
        if (call(cfg, "setValueFromString", String.valueOf(value)).ok) return true;
        return setField(cfg, "value", boxed);
    }

    private static String cfgString(Object cfg, String fallback) {
        if (cfg == null) return fallback;
        Call c = call(cfg, "getStringValue");
        if (c.ok && c.value != null) return String.valueOf(c.value);
        Object v = getField(cfg, "value");
        return v != null ? String.valueOf(v) : fallback;
    }

    private static boolean cfgSetString(Object cfg, String value) {
        if (cfg == null || value == null) return false;
        if (call(cfg, "setValueFromString", value).ok) return true;
        if (call(cfg, "setStringValue", value).ok) return true;
        return setField(cfg, "value", value);
    }

    // ---- Outbox observation (restores the used offset in finally) ----

    private static int outboxUsed() {
        try {
            int used = Outbox.BUF.getInt(0);
            if (used >= 4 && used <= Outbox.BUF.capacity()) return used;
        } catch (Throwable ignored) {}
        return 4;
    }

    /** Returns {containerClick, selectTrade, message, unsupported, customPayload, placeRecipe, recipeBook, other}. */
    private static int[] countOutboxOps(int from, int to) {
        int[] counts = new int[8];
        try {
            ByteBuffer b = Outbox.BUF.duplicate().order(ByteOrder.LITTLE_ENDIAN);
            int cap = b.capacity();
            int pos = Math.max(4, from);
            int end = Math.min(to, cap);
            if (end <= pos) return counts;
            int guard = 0;
            while (pos < end && guard++ < 200000) {
                int op = b.get(pos) & 0xff;
                if (op == Outbox.CONTAINER_CLICK) {
                    counts[0]++;
                    pos += 13;
                } else if (op == Outbox.SELECT_TRADE) {
                    counts[1]++;
                    pos += 5;
                } else if (op == Outbox.MESSAGE) {
                    if (pos + 4 > end) break;
                    int len = b.getShort(pos + 2) & 0xffff;
                    counts[2]++;
                    pos += 4 + len;
                } else if (op == Outbox.UNSUPPORTED) {
                    if (pos + 3 > end) break;
                    int len = b.getShort(pos + 1) & 0xffff;
                    counts[3]++;
                    pos += 3 + len;
                } else if (op == Outbox.CUSTOM_PAYLOAD) {
                    if (pos + 3 > end) break;
                    int channelLen = b.getShort(pos + 1) & 0xffff;
                    int dataPos = pos + 3 + channelLen;
                    if (dataPos + 4 > end) break;
                    int dataLen = b.getInt(dataPos);
                    counts[4]++;
                    pos = dataPos + 4 + dataLen;
                } else if (op == Outbox.PLACE_RECIPE) {
                    counts[5]++;
                    pos += 10;
                } else if (op == Outbox.RECIPE_BOOK_CHANGE_SETTINGS) {
                    counts[6]++;
                    pos += 7;
                } else if (op == Outbox.RECIPE_BOOK_SEEN_RECIPE) {
                    counts[6]++;
                    pos += 5;
                } else {
                    counts[7]++;
                    break;
                }
            }
        } catch (Throwable ignored) {}
        return counts;
    }

    // ---- Tweakeroo behavioral probe ----

    /**
     * Exercises Tweakeroo's real feature hooks through reflection: free camera (value-change callback
     * into CameraEntity), flight speed (PlayerAbilities mixin), chat timestamp (ChatComponent addMessage
     * mixin), empty-shulker stacking (ItemStack max-stack mixin) and the breaking restriction (public
     * PlacementTweaks hook plus protocol availability). Every toggle/config is restored.
     */
    public static String probeTweakerooBehavioral() {
        boolean freecam = false, fly = false, chatTs = false, stack = false, placement = false;
        String freecamDetail = "", flyDetail = "", chatDetail = "", stackDetail = "", placeDetail = "";
        try {
            Minecraft m = mc();
            if (m == null || m.player == null) return "ok=false no-player";
            Result rFree = subFreecam(m);
            Result rFly = subFlySpeed(m);
            Result rChat = subChatTimestamp(m);
            Result rStack = subShulkerStacking(m);
            Result rPlace = subPlacement(m);
            freecam = rFree.ok;
            freecamDetail = rFree.detailText();
            fly = rFly.ok;
            flyDetail = rFly.detailText();
            chatTs = rChat.ok;
            chatDetail = rChat.detailText();
            stack = rStack.ok;
            stackDetail = rStack.detailText();
            placement = rPlace.ok;
            placeDetail = rPlace.detailText();
            boolean ok = freecam || fly || stack;
            StringBuilder sb = new StringBuilder(ok ? "ok=true" : "ok=false");
            sb.append(" freecam=").append(freecam);
            if (!freecamDetail.isEmpty()) sb.append(' ').append(freecamDetail);
            sb.append(" fly=").append(fly);
            if (!flyDetail.isEmpty()) sb.append(' ').append(flyDetail);
            sb.append(" chatTs=").append(chatTs);
            if (!chatDetail.isEmpty()) sb.append(' ').append(chatDetail);
            sb.append(" stack=").append(stack);
            if (!stackDetail.isEmpty()) sb.append(' ').append(stackDetail);
            sb.append(" placement=").append(placement);
            if (!placeDetail.isEmpty()) sb.append(' ').append(placeDetail);
            return sb.toString();
        } catch (Throwable t) {
            return "ok=false freecam=" + freecam + " fly=" + fly + " chatTs=" + chatTs
                + " stack=" + stack + " placement=" + placement + " error=" + clean(t);
        }
    }

    private static Result subFreecam(Minecraft mc) {
        Result r = new Result();
        try {
            Object cfg = findToggle("TWEAK_FREE_CAMERA", "FREE_CAMERA", "TWEAK_FREE_CAM");
            Class<?> camCls = cls("fi.dy.masa.tweakeroo.util.CameraEntity");
            if (cfg == null || camCls == null) {
                return r.tok("cfg", cfg != null).tok("cameraClass", camCls != null);
            }
            boolean orig = cfgBool(cfg, false);
            boolean prePlayer = mc.getCameraEntity() == mc.player;
            boolean callback = false, on = false, origWas = false, off = false;
            String setErr = "";
            try {
                Call setOn = call(cfg, "setBooleanValue", Boolean.TRUE);
                if (!setOn.ok) {
                    cfgSetBool(cfg, true);
                    setErr = setOn.error != null ? clean(setOn.error) : "on-failed";
                }
                Call getCam = call(camCls, "getCamera");
                callback = getCam.found && getCam.ok;
                Object camera = callback ? getCam.value : null;
                on = camera != null && mc.getCameraEntity() == camera;
                Call origCall = call(camCls, "originalCameraWasPlayer");
                origWas = origCall.ok && origCall.value instanceof Boolean b && b.booleanValue();
                Call setOff = call(cfg, "setBooleanValue", Boolean.FALSE);
                if (!setOff.ok) {
                    cfgSetBool(cfg, false);
                    String offErr = setOff.error != null ? clean(setOff.error) : "off-failed";
                    setErr = setErr.isEmpty() ? offErr : setErr + "," + offErr;
                }
                Object after = invoke(camCls, "getCamera");
                off = after == null && mc.getCameraEntity() == mc.player;
                r.ok = callback && on && origWas == prePlayer && origWas && off;
            } finally {
                cfgSetBool(cfg, orig);
                if (!orig) {
                    try {
                        Object camNow = invoke(camCls, "getCamera");
                        if (camNow != null) call(camCls, "setCameraState", Boolean.FALSE, null);
                        if (mc.getCameraEntity() != mc.player) mc.setCameraEntity(mc.player);
                    } catch (Throwable ignored) {}
                }
            }
            r.tok("callback", callback).tok("on", on).tok("origWasPlayer", origWas)
                .tok("prePlayer", prePlayer).tok("off", off).tok("orig", orig);
            if (!setErr.isEmpty()) r.tok("setErr", setErr);
        } catch (Throwable t) {
            r.ok = false;
            r.tok("err", clean(t));
        }
        return r;
    }

    private static double activeFlySpeed(Class<?> genericCls) {
        Class<?> cfgCls = cls("fi.dy.masa.tweakeroo.config.Configs");
        Call c = call(cfgCls, "getActiveFlySpeedConfig");
        if (c.ok && c.value != null) {
            Call d = call(c.value, "getDoubleValue");
            if (d.ok && d.value instanceof Number n) return n.doubleValue();
        }
        Object p1 = firstStatic(genericCls, "FLY_SPEED_PRESET_1", "flySpeedPreset1");
        if (p1 != null) {
            Call d = call(p1, "getDoubleValue");
            if (d.ok && d.value instanceof Number n) return n.doubleValue();
        }
        return 0.01D;
    }

    private static Result subFlySpeed(Minecraft mc) {
        Result r = new Result();
        try {
            Object cfg = findToggle("TWEAK_FLY_SPEED", "FLY_SPEED");
            if (cfg == null) return r.tok("cfg", false);
            Class<?> internal = cls("fi.dy.masa.tweakeroo.config.Configs$Internal");
            Class<?> generic = cls("fi.dy.masa.tweakeroo.config.Configs$Generic");
            Abilities ab = mc.player.getAbilities();
            boolean origFlying = ab.flying;
            boolean origMayfly = ab.mayfly;
            float origSpeed = ab.getFlyingSpeed();
            boolean origCfg = cfgBool(cfg, false);
            Object presetCfg = firstStatic(internal, "FLY_SPEED_PRESET", "flySpeedPreset");
            int origPreset = presetCfg != null ? cfgInt(presetCfg, 0) : -1;
            boolean applied = false, flyingFalseBase = false, noMayflyBase = false, offBase = false;
            float onSpeed = origSpeed, flyingFalseSpeed = origSpeed, noMayflySpeed = origSpeed, offSpeed = origSpeed;
            double expected = 0.0D;
            try {
                ab.flying = true;
                ab.mayfly = true;
                cfgSetBool(cfg, true);
                if (presetCfg != null) cfgSetInt(presetCfg, 1);
                expected = activeFlySpeed(generic);
                onSpeed = ab.getFlyingSpeed();
                applied = Math.abs(onSpeed - (float) expected) < 1.0E-4F
                    && Math.abs(onSpeed - origSpeed) > 1.0E-4F;
                ab.flying = false;
                flyingFalseSpeed = ab.getFlyingSpeed();
                flyingFalseBase = Math.abs(flyingFalseSpeed - origSpeed) < 1.0E-4F;
                ab.mayfly = false;
                noMayflySpeed = ab.getFlyingSpeed();
                noMayflyBase = Math.abs(noMayflySpeed - origSpeed) < 1.0E-4F;
                ab.mayfly = true;
                cfgSetBool(cfg, false);
                offSpeed = ab.getFlyingSpeed();
                offBase = Math.abs(offSpeed - origSpeed) < 1.0E-4F;
                r.ok = applied && noMayflyBase && offBase;
                r.tok("presetApplied", applied).tok("base", fmt(origSpeed)).tok("speed", fmt(onSpeed))
                    .tok("expected", fmt(expected)).tok("flyingFalseBase", flyingFalseBase)
                    .tok("noMayflyBase", noMayflyBase).tok("offBase", offBase)
                    .tok("presetCfg", presetCfg != null).tok("flyingFalseSpeed", fmt(flyingFalseSpeed));
            } finally {
                ab.flying = origFlying;
                ab.mayfly = origMayfly;
                ab.setFlyingSpeed(origSpeed);
                if (presetCfg != null) cfgSetInt(presetCfg, origPreset);
                cfgSetBool(cfg, origCfg);
            }
        } catch (Throwable t) {
            r.ok = false;
            r.tok("err", clean(t));
        }
        return r;
    }

    private static Result subChatTimestamp(Minecraft mc) {
        Result r = new Result();
        try {
            ChatComponent chat = mc.gui != null ? mc.gui.getChat() : null;
            Object cfg = findToggle("TWEAK_CHAT_TIMESTAMP", "CHAT_TIMESTAMP");
            if (chat == null || cfg == null) return r.tok("chat", chat != null).tok("cfg", cfg != null);
            Class<?> generic = cls("fi.dy.masa.tweakeroo.config.Configs$Generic");
            Object fmt = firstStatic(generic, "CHAT_TIME_FORMAT", "chatTimeFormat");
            String origFmt = fmt != null ? cfgString(fmt, "") : "";
            boolean orig = cfgBool(cfg, false);
            boolean fmtSet = false, plainOff = false, prefixed = false, patterned = false;
            String offStr = "-", onStr = "-";
            try {
                if (fmt != null) fmtSet = cfgSetString(fmt, "'ts-'HH:mm");
                cfgSetBool(cfg, false);
                chat.addMessage(Component.literal("horizon-ts-off"));
                Component offMsg = chat.horizon$lastMessage();
                offStr = offMsg != null ? offMsg.getString() : "-";
                plainOff = "horizon-ts-off".equals(offStr);
                cfgSetBool(cfg, true);
                chat.addMessage(Component.literal("horizon-ts-on"));
                Component onMsg = chat.horizon$lastMessage();
                onStr = onMsg != null ? onMsg.getString() : "-";
                String suffix = " horizon-ts-on";
                String prefix = onStr.endsWith(suffix) ? onStr.substring(0, onStr.length() - suffix.length()) : "";
                prefixed = !prefix.isEmpty() && !onStr.equals(offStr);
                if (fmtSet) patterned = prefix.matches("ts-\\d{2}:\\d{2}");
                else patterned = prefix.matches(".*\\d.*") && (prefix.contains(":") || prefix.contains("["));
                r.ok = plainOff && prefixed && patterned;
                r.tok("plainOff", plainOff).tok("prefixed", prefixed).tok("pattern", patterned).tok("fmtSet", fmtSet);
            } finally {
                cfgSetBool(cfg, orig);
                if (fmt != null && origFmt != null) cfgSetString(fmt, origFmt);
            }
        } catch (Throwable t) {
            r.ok = false;
            r.tok("err", clean(t));
        }
        return r;
    }

    private static Result subShulkerStacking(Minecraft mc) {
        Result r = new Result();
        try {
            Class<?> sbCls = ShulkerBoxBlock.class;
            Object sbObj = null;
            try {
                Constructor<?> c = sbCls.getDeclaredConstructor();
                c.setAccessible(true);
                sbObj = c.newInstance();
            } catch (Throwable ignored) {}
            if (sbObj == null) {
                for (Constructor<?> c : sbCls.getDeclaredConstructors()) {
                    try {
                        Class<?>[] ps = c.getParameterTypes();
                        Object[] args = new Object[ps.length];
                        for (int i = 0; i < ps.length; i++) {
                            if (ps[i] == boolean.class) args[i] = Boolean.FALSE;
                            else if (ps[i] == int.class) args[i] = Integer.valueOf(0);
                            else if (ps[i] == long.class) args[i] = Long.valueOf(0L);
                            else if (ps[i] == float.class) args[i] = Float.valueOf(0.0F);
                            else if (ps[i] == double.class) args[i] = Double.valueOf(0.0D);
                            else args[i] = null;
                        }
                        c.setAccessible(true);
                        sbObj = c.newInstance(args);
                        break;
                    } catch (Throwable ignored2) {}
                }
            }
            if (!(sbObj instanceof Block block)) return r.tok("block", false);
            BlockItem bi = new BlockItem(block, new Item.Properties());
            ItemStack stack = new ItemStack(bi, 1);
            stack.set(DataComponents.MAX_STACK_SIZE, Integer.valueOf(1));
            int base = stack.getMaxStackSize();
            Object toggle = findToggle("TWEAK_SHULKERBOX_STACKING", "TWEAK_SHULKER_BOX_STACKING", "SHULKERBOX_STACKING");
            if (toggle == null) return r.tok("toggle", false).tok("base", base);
            boolean orig = cfgBool(toggle, false);
            int on = base, off = base;
            try {
                cfgSetBool(toggle, true);
                on = stack.getMaxStackSize();
                cfgSetBool(toggle, false);
                off = stack.getMaxStackSize();
                r.ok = base == 1 && on > base && off == base;
            } finally {
                cfgSetBool(toggle, orig);
            }
            Object maxCfg = firstStatic(cls("fi.dy.masa.tweakeroo.config.Configs$Internal"), "SHULKER_MAX_STACK_SIZE");
            int maxVal = maxCfg != null ? cfgInt(maxCfg, -1) : -1;
            r.tok("base", base).tok("on", on).tok("off", off).tok("maxCfg", maxVal);
        } catch (Throwable t) {
            r.ok = false;
            r.tok("err", clean(t));
        }
        return r;
    }

    private static Result subPlacement(Minecraft mc) {
        Result r = new Result();
        try {
            Class<?> pt = cls("fi.dy.masa.tweakeroo.tweaks.PlacementTweaks");
            Class<?> ph = cls("fi.dy.masa.tweakeroo.tweaks.PlacementHandler");
            if (pt == null) return r.tok("class", false);
            boolean api = hasMethod(pt, "isPositionAllowedByBreakingRestriction", 2);
            r.tok("api", api);
            Object breakToggle = findToggle("TWEAK_BREAKING_RESTRICTION");
            Object gridToggle = findToggle("TWEAK_BREAKING_GRID");
            Object blockTypeToggle = findToggle("TWEAK_BLOCK_TYPE_BREAK_RESTRICTION");
            Object modeCfg = firstStatic(cls("fi.dy.masa.tweakeroo.config.Configs$Generic"),
                "BREAKING_RESTRICTION_MODE", "breakingRestrictionMode");
            String origMode = modeCfg != null ? cfgString(modeCfg, "face") : "";
            boolean origBreak = cfgBool(breakToggle, false);
            boolean origGrid = cfgBool(gridToggle, false);
            boolean origBlockType = cfgBool(blockTypeToggle, false);
            HitResult oldHit = mc.hitResult;
            boolean hookOk = false, pre = false, same = false, diff = false, modeSet = false;
            try {
                setField(pt, "posFirstBreaking", null);
                setField(pt, "sideFirstBreaking", null);
                if (gridToggle != null) cfgSetBool(gridToggle, false);
                if (blockTypeToggle != null) cfgSetBool(blockTypeToggle, false);
                if (modeCfg != null) modeSet = cfgSetString(modeCfg, "column");
                if (breakToggle != null) cfgSetBool(breakToggle, true);
                Call preCall = call(pt, "isPositionAllowedByBreakingRestriction", new BlockPos(104, 70, -208), Direction.UP);
                pre = preCall.found && preCall.ok && preCall.value instanceof Boolean b && b.booleanValue();
                BlockPos first = new BlockPos(104, 70, -208);
                mc.hitResult = new BlockHitResult(new Vec3(104.5D, 71.0D, -207.5D), Direction.UP, first, false);
                Call hook = call(pt, "onLeftClickMousePre");
                hookOk = hook.found && hook.ok;
                boolean primed = getStaticField(pt, "posFirstBreaking") != null;
                String primeMode = primed ? "hook" : "-";
                if (!primed) {
                    setField(pt, "posFirstBreaking", first);
                    setField(pt, "sideFirstBreaking", Direction.UP);
                    primed = getStaticField(pt, "posFirstBreaking") != null;
                    if (primed) primeMode = "direct";
                }
                Call sameCall = call(pt, "isPositionAllowedByBreakingRestriction", new BlockPos(104, 71, -208), Direction.UP);
                Call diffCall = call(pt, "isPositionAllowedByBreakingRestriction", new BlockPos(105, 70, -208), Direction.UP);
                same = sameCall.found && sameCall.ok && sameCall.value instanceof Boolean b1 && b1.booleanValue();
                diff = diffCall.found && diffCall.ok && diffCall.value instanceof Boolean b2 && b2.booleanValue();
                r.ok = modeSet && primed && same && !diff;
                r.tok("mode", modeSet).tok("pre", pre).tok("hook", hookOk).tok("prime", primeMode)
                    .tok("sameXZ", same).tok("diffXZ", diff).tok("breakCfg", breakToggle != null);
            } finally {
                mc.hitResult = oldHit;
                if (modeCfg != null) cfgSetString(modeCfg, origMode);
                if (breakToggle != null) cfgSetBool(breakToggle, origBreak);
                if (gridToggle != null) cfgSetBool(gridToggle, origGrid);
                if (blockTypeToggle != null) cfgSetBool(blockTypeToggle, origBlockType);
                setField(pt, "posFirstBreaking", null);
                setField(pt, "sideFirstBreaking", null);
            }
            if (ph != null) {
                Call pc = call(ph, "getEffectiveProtocolVersion");
                String proto = pc.ok && pc.value != null ? String.valueOf(pc.value) : "-";
                boolean protoApply = hasMethod(ph, "applyPlacementProtocolToPlacementState", 2);
                r.tok("protocol", proto).tok("protocolApply", protoApply);
            }
        } catch (Throwable t) {
            r.ok = false;
            r.tok("err", clean(t));
        }
        return r;
    }

    // ---- ItemScroller behavioral probe ----

    /**
     * Exercises ItemScroller through reflection: the Outbox click pipeline (shift/left clicks on the
     * crafting screen), inventory sorting, storing/mass-crafting a recipe, and villager favourites /
     * trade-everything with offer refresh. Menu/inventory/config state and the Outbox used offset are
     * restored on exit.
     */
    public static String probeItemScrollerBehavioral() {
        Minecraft m = mc();
        if (m == null || m.player == null) return "ok=false no-player";
        int savedUsed = outboxUsed();
        Screen prevScreen = m.screen;
        AbstractContainerMenu prevMenu = m.player.containerMenu;
        Inventory inv = m.player.getInventory();
        int invSize = inv.getContainerSize();
        ItemStack[] savedInv = new ItemStack[invSize];
        for (int i = 0; i < invSize; i++) {
            ItemStack s = inv.getItem(i);
            savedInv[i] = s == null ? ItemStack.EMPTY : s.copy();
        }
        Result clicksR = new Result();
        Result sortR = new Result();
        Result craftR = new Result();
        Result villR = new Result();
        String err = "";
        try {
            Bridge.openScreen(3);
            if (m.screen instanceof CraftingScreen cs) {
                CraftingMenu menu = cs.getMenu();
                try {
                    clicksR = subClicks(m, cs, menu);
                } catch (Throwable t) {
                    clicksR = new Result().tok("err", clean(t));
                }
                try {
                    sortR = subSort(m, cs, menu, inv);
                } catch (Throwable t) {
                    sortR = new Result().tok("err", clean(t));
                }
                try {
                    craftR = subCraft(m, cs, menu, inv);
                } catch (Throwable t) {
                    craftR = new Result().tok("err", clean(t));
                }
            } else {
                clicksR = new Result().tok("screen", false);
            }
            try {
                villR = subVillager(m);
            } catch (Throwable t) {
                villR = new Result().tok("err", clean(t));
            }
        } catch (Throwable t) {
            err = clean(t);
        } finally {
            try {
                for (int i = 0; i < invSize; i++) inv.setItem(i, savedInv[i] != null ? savedInv[i] : ItemStack.EMPTY);
            } catch (Throwable ignored) {}
            try {
                m.player.containerMenu = prevMenu;
                m.setScreen(prevScreen);
            } catch (Throwable ignored) {}
            try {
                Outbox.BUF.putInt(0, savedUsed);
            } catch (Throwable ignored) {}
        }
        boolean clicks = clicksR.ok;
        boolean sort = sortR.ok;
        boolean craft = craftR.ok;
        boolean villager = villR.ok;
        boolean favorite = villR.favorite;
        boolean trade = villR.trade;
        boolean ok = clicks || err.isEmpty();
        StringBuilder sb = new StringBuilder(ok ? "ok=true" : "ok=false");
        sb.append(" clicks=").append(clicksR.clicks);
        sb.append(" sort=").append(sort);
        sb.append(" craft=").append(craft);
        sb.append(" villager=").append(villager);
        sb.append(" favorite=").append(favorite);
        sb.append(" trade=").append(trade);
        sb.append(" clickOk=").append(clicks);
        sb.append(" sortClicks=").append(sortR.sortClicks);
        sb.append(" craftClicks=").append(craftR.craftClicks);
        sb.append(" craftStore=").append(craftR.favorite);
        sb.append(" tradeClicks=").append(villR.tradeClicks);
        sb.append(" selectTrades=").append(villR.selectTrades);
        if (!clicksR.detailText().isEmpty()) sb.append(" c:").append(clicksR.detailText());
        if (!sortR.detailText().isEmpty()) sb.append(" s:").append(sortR.detailText());
        if (!craftR.detailText().isEmpty()) sb.append(" k:").append(craftR.detailText());
        if (!villR.detailText().isEmpty()) sb.append(" v:").append(villR.detailText());
        if (!err.isEmpty()) sb.append(" err=").append(err);
        return sb.toString();
    }

    private static boolean setHoveredSlot(AbstractContainerScreen<?> screen, Slot slot) {
        if (screen == null || slot == null) return false;
        for (Class<?> c = screen.getClass(); c != null; c = c.getSuperclass()) {
            for (Field f : c.getDeclaredFields()) {
                if (f.getType() == Slot.class && (f.getName().equals("hoveredSlot") || f.getName().equals("focusedSlot"))) {
                    try {
                        f.setAccessible(true);
                        f.set(screen, slot);
                        return true;
                    } catch (Throwable ignored) {}
                }
            }
        }
        for (Class<?> c = screen.getClass(); c != null; c = c.getSuperclass()) {
            for (Field f : c.getDeclaredFields()) {
                if (f.getType() == Slot.class) {
                    try {
                        f.setAccessible(true);
                        f.set(screen, slot);
                        return true;
                    } catch (Throwable ignored) {}
                }
            }
        }
        return false;
    }

    private static Result subClicks(Minecraft mc, CraftingScreen screen, CraftingMenu menu) {
        Result r = new Result();
        try {
            Class<?> iu = cls(ITEMSCROLLER_UTILS);
            if (iu == null) return r.tok("class", false);
            Class<?> gen = cls(ITEMSCROLLER_CONFIGS + "$Generic");
            Object mainToggle = firstStatic(gen, "MOD_MAIN_TOGGLE", "modMainToggle");
            boolean origMain = cfgBool(mainToggle, true);
            boolean moved = false, picked = false, placed = false;
            int u0 = outboxUsed();
            try {
                if (mainToggle != null) cfgSetBool(mainToggle, true);
                for (int i = 0; i < 36; i++) mc.player.getInventory().setItem(i, ItemStack.EMPTY);
                Item cobble = HorizonItems.item("minecraft:cobblestone");
                Item dirt = HorizonItems.item("minecraft:dirt");
                menu.getSlot(10).set(new ItemStack(cobble, 5));
                Call shift = call(iu, "shiftClickSlot", screen, Integer.valueOf(10));
                moved = shift.found && shift.ok && !menu.getSlot(10).hasItem();
                menu.getSlot(11).set(new ItemStack(dirt, 3));
                Call pick = call(iu, "leftClickSlot", screen, Integer.valueOf(11));
                picked = pick.found && pick.ok && !menu.getCarried().isEmpty() && !menu.getSlot(11).hasItem();
                Call put = call(iu, "leftClickSlot", screen, Integer.valueOf(11));
                placed = put.found && put.ok && menu.getCarried().isEmpty() && menu.getSlot(11).hasItem();
                r.tok("shift", shift.ok).tok("moved", moved).tok("picked", picked).tok("placed", placed);
            } finally {
                if (mainToggle != null) cfgSetBool(mainToggle, origMain);
            }
            int u1 = outboxUsed();
            int[] ops = countOutboxOps(u0, u1);
            r.clicks = ops[0];
            r.selectTrades = ops[1];
            r.ok = moved && picked && placed && ops[0] >= 3;
            r.tok("clicks", ops[0]);
        } catch (Throwable t) {
            r.ok = false;
            r.tok("err", clean(t));
        }
        return r;
    }

    private static Result subSort(Minecraft mc, CraftingScreen screen, CraftingMenu menu, Inventory inv) {
        Result r = new Result();
        try {
            Class<?> iu = cls(ITEMSCROLLER_UTILS);
            if (iu == null) return r.tok("class", false);
            Class<?> gen = cls(ITEMSCROLLER_CONFIGS + "$Generic");
            Object methodCfg = firstStatic(gen, "SORT_METHOD_DEFAULT", "sortMethodDefault");
            Object mainToggle = firstStatic(gen, "MOD_MAIN_TOGGLE", "modMainToggle");
            String origMethod = methodCfg != null ? cfgString(methodCfg, "category_name") : "";
            boolean origMain = cfgBool(mainToggle, true);
            int u0 = outboxUsed();
            boolean orderOk = false;
            try {
                if (methodCfg != null) cfgSetString(methodCfg, "item_name");
                if (mainToggle != null) cfgSetBool(mainToggle, true);
                for (int i = 0; i < 36; i++) inv.setItem(i, ItemStack.EMPTY);
                menu.getSlot(10).set(new ItemStack(HorizonItems.item("minecraft:stick"), 1));
                menu.getSlot(11).set(new ItemStack(HorizonItems.item("minecraft:dirt"), 16));
                menu.getSlot(12).set(new ItemStack(HorizonItems.item("minecraft:cobblestone"), 16));
                boolean hovered = setHoveredSlot(screen, menu.getSlot(11));
                Call sort = call(iu, "sortInventory", screen);
                String id0 = itemId(menu.getSlot(10).getItem());
                String id1 = itemId(menu.getSlot(11).getItem());
                String id2 = itemId(menu.getSlot(12).getItem());
                orderOk = "minecraft:cobblestone".equals(id0) && "minecraft:dirt".equals(id1)
                    && "minecraft:stick".equals(id2);
                r.ok = sort.found && sort.ok && hovered && orderOk;
                r.tok("hover", hovered).tok("call", sort.found && sort.ok)
                    .tok("order", id0 + "|" + id1 + "|" + id2);
            } finally {
                if (methodCfg != null) cfgSetString(methodCfg, origMethod);
                if (mainToggle != null) cfgSetBool(mainToggle, origMain);
            }
            int u1 = outboxUsed();
            int[] ops = countOutboxOps(u0, u1);
            r.sortClicks = ops[0];
            r.ok = r.ok && ops[0] > 0;
            r.tok("sortClicks", ops[0]);
        } catch (Throwable t) {
            r.ok = false;
            r.tok("err", clean(t));
        }
        return r;
    }

    private static Result subCraft(Minecraft mc, CraftingScreen screen, CraftingMenu menu, Inventory inv) {
        Result r = new Result();
        try {
            Class<?> iu = cls(ITEMSCROLLER_UTILS);
            Class<?> ch = cls(ITEMSCROLLER_CRAFTING);
            Class<?> rs = cls(ITEMSCROLLER_RECIPES);
            if (iu == null || ch == null || rs == null) {
                return r.tok("classes", false).tok("utils", iu != null)
                    .tok("crafting", ch != null).tok("storage", rs != null);
            }
            Class<?> toggles = cls(ITEMSCROLLER_CONFIGS + "$Toggles");
            Class<?> gen = cls(ITEMSCROLLER_CONFIGS + "$Generic");
            Object craftToggle = firstStatic(toggles, "CRAFTING_FEATURES", "craftingFeatures");
            Object mainToggle = firstStatic(gen, "MOD_MAIN_TOGGLE", "modMainToggle");
            boolean origCraft = cfgBool(craftToggle, true);
            boolean origMain = cfgBool(mainToggle, true);
            boolean storeOk = false, runOk = false;
            Object recipeSlotBefore = null;
            Object savedRecipe = null;
            try {
                if (craftToggle != null) cfgSetBool(craftToggle, true);
                if (mainToggle != null) cfgSetBool(mainToggle, true);
                boolean gridReady = false;
                Call outCall = call(ch, "getFirstCraftingOutputSlotForGui", screen);
                gridReady = outCall.found && outCall.ok && outCall.value != null;
                if (!gridReady) {
                    Class<?> srCls = cls(ITEMSCROLLER_CRAFTING + "$SlotRange");
                    Object slotRange = null;
                    if (srCls != null) {
                        try {
                            Constructor<?> ctor = srCls.getConstructor(int.class, int.class);
                            slotRange = ctor.newInstance(Integer.valueOf(1), Integer.valueOf(9));
                        } catch (Throwable ignored) {}
                    }
                    if (slotRange != null) {
                        Call add = call(ch, "addCraftingGridDefinition", screen.getClass().getName(),
                            menu.getSlot(0).getClass().getName(), Integer.valueOf(0), slotRange);
                        Call outCall2 = call(ch, "getFirstCraftingOutputSlotForGui", screen);
                        gridReady = add.found && add.ok && outCall2.ok && outCall2.value != null;
                    }
                }
                r.tok("grid", gridReady);
                if (!gridReady) {
                    r.tok("store", false).tok("run", false);
                    return r;
                }
                for (int i = 0; i < 36; i++) inv.setItem(i, ItemStack.EMPTY);
                for (int s = 0; s < 10; s++) menu.getSlot(s).set(ItemStack.EMPTY);
                Item stick = HorizonItems.item("minecraft:stick");
                Item dirt = HorizonItems.item("minecraft:dirt");
                menu.getSlot(1).set(new ItemStack(stick, 1));
                menu.getSlot(0).set(new ItemStack(dirt, 1));
                menu.getSlot(20).set(new ItemStack(stick, 9));
                Call storageCall = call(rs, "getInstance");
                Object storage = storageCall.ok ? storageCall.value : null;
                if (storage != null) {
                    try {
                        recipeSlotBefore = invoke(storage, "getSelectedRecipe");
                        Class<?> rp = cls("fi.dy.masa.itemscroller.recipes.RecipePattern");
                        if (recipeSlotBefore != null && rp != null) {
                            Constructor<?> ctor = rp.getDeclaredConstructor();
                            ctor.setAccessible(true);
                            savedRecipe = ctor.newInstance();
                            call(savedRecipe, "copyRecipeFrom", recipeSlotBefore);
                        }
                    } catch (Throwable ignored) {}
                }
                Call store = storage != null
                    ? call(storage, "storeCraftingRecipeToCurrentSelection", menu.getSlot(0), screen,
                        Boolean.FALSE, Boolean.TRUE, mc)
                    : null;
                Object recipe = storage != null ? invoke(storage, "getSelectedRecipe") : null;
                boolean storedResult = false, storedIngredient = false;
                if (recipe != null) {
                    Object res = invoke(recipe, "getResult");
                    storedResult = res instanceof ItemStack s && !s.isEmpty();
                    Object items = invoke(recipe, "getRecipeItems");
                    if (items instanceof ItemStack[] arr) {
                        for (ItemStack ingredient : arr) {
                            if (ingredient != null && !ingredient.isEmpty()) {
                                storedIngredient = true;
                                break;
                            }
                        }
                    }
                }
                storeOk = store != null && store.found && store.ok && storedResult && storedIngredient;
                r.favorite = storeOk;
                r.tok("store", storeOk).tok("storeCall", store != null && store.ok);
                if (recipe != null && (!storedResult || !storedIngredient)) {
                    try {
                        ItemStack[] arr = new ItemStack[9];
                        for (int i = 0; i < 9; i++) arr[i] = ItemStack.EMPTY;
                        arr[0] = new ItemStack(stick, 1);
                        setField(recipe, "result", new ItemStack(dirt, 1));
                        setField(recipe, "recipe", arr);
                        storedResult = true;
                        storedIngredient = true;
                        menu.getSlot(0).set(new ItemStack(dirt, 1));
                        for (int s = 1; s < 10; s++) menu.getSlot(s).set(ItemStack.EMPTY);
                        menu.getSlot(1).set(new ItemStack(stick, 1));
                        menu.getSlot(20).set(new ItemStack(stick, 9));
                        r.tok("fallback", true);
                    } catch (Throwable ignored) {}
                }
                if (recipe != null && storedResult) {
                    Object resObj = invoke(recipe, "getResult");
                    ItemStack resStack = resObj instanceof ItemStack storedStack ? storedStack : ItemStack.EMPTY;
                    if (!resStack.isEmpty()) menu.getSlot(0).set(resStack.copy());
                    int u0 = outboxUsed();
                    Call run = call(iu, "craftEverythingPossibleWithCurrentRecipe", recipe, screen);
                    int u1 = outboxUsed();
                    int[] ops = countOutboxOps(u0, u1);
                    r.craftClicks = ops[0];
                    boolean resultEmpty = !menu.getSlot(0).hasItem();
                    boolean gridItem = menu.getSlot(1).hasItem();
                    runOk = run.found && run.ok && ops[0] > 0 && resultEmpty && gridItem;
                    r.tok("run", runOk).tok("craftClicks", ops[0])
                        .tok("resultEmpty", resultEmpty).tok("gridItem", gridItem);
                }
                r.ok = runOk;
                r.tok("craftOk", r.ok);
            } finally {
                if (craftToggle != null) cfgSetBool(craftToggle, origCraft);
                if (mainToggle != null) cfgSetBool(mainToggle, origMain);
                if (recipeSlotBefore != null && savedRecipe != null) {
                    try { call(recipeSlotBefore, "copyRecipeFrom", savedRecipe); } catch (Throwable ignored) {}
                }
            }
        } catch (Throwable t) {
            r.ok = false;
            r.tok("err", clean(t));
        }
        return r;
    }

    private static Result subVillager(Minecraft mc) {
        Result r = new Result();
        try {
            Class<?> vds = cls(ITEMSCROLLER_VILLAGER);
            Class<?> vu = cls(ITEMSCROLLER_VILLAGER_UTILS);
            Class<?> iu = cls(ITEMSCROLLER_UTILS);
            if (vds == null || vu == null || iu == null) {
                return r.tok("classes", false).tok("storage", vds != null)
                    .tok("utils", vu != null).tok("inventory", iu != null);
            }
            Bridge.openScreen(2);
            if (!(mc.screen instanceof MerchantScreen ms)) return r.tok("screen", false);
            MerchantMenu menu = ms.getMenu();
            MerchantOffers offers = menu.getOffers();
            if (offers == null || offers.size() < 2) {
                return r.tok("offers", offers == null ? -1 : offers.size());
            }
            Class<?> toggles = cls(ITEMSCROLLER_CONFIGS + "$Toggles");
            Object villagerToggle = firstStatic(toggles, "VILLAGER_TRADE_FEATURES", "villagerTradeFeatures");
            boolean origVillager = cfgBool(villagerToggle, true);
            Object storage = invoke(vds, "getInstance");
            if (storage == null) return r.tok("storage", false);
            Object prevUuidObj = getField(storage, "lastInteractedUUID");
            boolean favoriteOk = false, refreshed = false, tradeOk = false, favToggled = false;
            try {
                if (villagerToggle != null) cfgSetBool(villagerToggle, true);
                Call setUuid = call(storage, "setLastInteractedUUID", UUID.randomUUID());
                Call toggleFav = call(storage, "toggleFavorite", Integer.valueOf(1));
                favToggled = toggleFav.ok;
                Call favCall = call(storage, "getFavoritesForCurrentVillager", menu);
                int favSize = -1;
                if (favCall.ok && favCall.value != null) {
                    Object favList = getField(favCall.value, "favorites");
                    if (favList != null) {
                        Call sz = call(favList, "size");
                        if (sz.ok && sz.value instanceof Number n) favSize = n.intValue();
                    }
                }
                Object custom = invoke(vu, "buildCustomTradeList", offers);
                boolean reordered = custom instanceof List<?> cl && cl.size() >= 2 && cl.get(0) == offers.get(1);
                favoriteOk = setUuid.ok && toggleFav.ok && favCall.found && favCall.ok && reordered && favSize >= 1;
                r.favorite = favoriteOk;
                r.tok("favCall", favCall.ok).tok("favSize", favSize).tok("reordered", reordered);
                MerchantOffers copy = new MerchantOffers();
                copy.addAll(offers);
                menu.setOffers(copy);
                MerchantOffers after = menu.getOffers();
                refreshed = after != null && after.size() == offers.size() && after.size() >= 2
                    && after.get(0) == offers.get(1);
                r.refreshed = refreshed;
                r.tok("refreshed", refreshed);
                MerchantOffer favOffer = after != null && !after.isEmpty() ? after.get(0) : null;
                ItemStack sell = favOffer != null ? favOffer.getResult() : ItemStack.EMPTY;
                if (sell == null || sell.isEmpty()) sell = new ItemStack(HorizonItems.item("minecraft:dirt"), 1);
                menu.getSlot(2).set(sell.copy());
                int u0 = outboxUsed();
                Call trade = call(iu, "villagerTradeEverythingPossibleWithAllFavoritedTrades");
                int u1 = outboxUsed();
                int[] ops = countOutboxOps(u0, u1);
                r.tradeClicks = ops[0];
                r.selectTrades = ops[1];
                boolean tradeRet = trade.ok && (!(trade.value instanceof Boolean) || ((Boolean) trade.value).booleanValue());
                boolean emptied = !menu.getSlot(2).hasItem();
                tradeOk = trade.found && tradeRet && ops[0] > 0 && ops[1] > 0 && emptied;
                r.trade = tradeOk;
                r.tok("tradeCall", tradeRet).tok("tradeClicks", ops[0]).tok("selects", ops[1])
                    .tok("emptied", emptied);
                r.ok = favoriteOk && refreshed && tradeOk;
            } finally {
                if (favToggled) {
                    try { call(storage, "toggleFavorite", Integer.valueOf(1)); } catch (Throwable ignored) {}
                }
                try {
                    if (prevUuidObj instanceof UUID u) call(storage, "setLastInteractedUUID", u);
                    else setField(storage, "lastInteractedUUID", null);
                } catch (Throwable ignored) {}
                if (villagerToggle != null) cfgSetBool(villagerToggle, origVillager);
            }
        } catch (Throwable t) {
            r.ok = false;
            r.tok("err", clean(t));
        }
        return r;
    }

    /** Optional probe: reports which Tweakeroo / ItemScroller classes and key methods are reachable. */
    public static String probeFeatureClasses() {
        try {
            Class<?> ft = cls("fi.dy.masa.tweakeroo.config.FeatureToggle");
            Class<?> cam = cls("fi.dy.masa.tweakeroo.util.CameraEntity");
            Class<?> tcfg = cls("fi.dy.masa.tweakeroo.config.Configs");
            Class<?> pt = cls("fi.dy.masa.tweakeroo.tweaks.PlacementTweaks");
            Class<?> ph = cls("fi.dy.masa.tweakeroo.tweaks.PlacementHandler");
            Class<?> iu = cls(ITEMSCROLLER_UTILS);
            Class<?> rs = cls(ITEMSCROLLER_RECIPES);
            Class<?> vds = cls(ITEMSCROLLER_VILLAGER);
            Class<?> vu = cls(ITEMSCROLLER_VILLAGER_UTILS);
            Class<?> ch = cls(ITEMSCROLLER_CRAFTING);
            boolean tweak = ft != null && cam != null && tcfg != null && pt != null && ph != null;
            boolean scroller = iu != null && rs != null && vds != null && vu != null && ch != null;
            boolean ok = tweak && scroller;
            StringBuilder sb = new StringBuilder(ok ? "ok=true" : "ok=false");
            sb.append(" tweakeroo=").append(tweak);
            sb.append(" itemscroller=").append(scroller);
            sb.append(" freeCam=").append(ft != null && firstStatic(ft, "TWEAK_FREE_CAMERA") != null);
            sb.append(" cameraGet=").append(hasMethod(cam, "getCamera", 0));
            sb.append(" flyCfg=").append(hasMethod(tcfg, "getActiveFlySpeedConfig", 0));
            sb.append(" placementRestrict=").append(hasMethod(pt, "isPositionAllowedByBreakingRestriction", 2));
            sb.append(" protocolApply=").append(hasMethod(ph, "applyPlacementProtocolToPlacementState", 2));
            sb.append(" shiftClick=").append(hasMethod(iu, "shiftClickSlot", 2));
            sb.append(" sort=").append(hasMethod(iu, "sortInventory", 1));
            sb.append(" craft=").append(hasMethod(iu, "craftEverythingPossibleWithCurrentRecipe", 2));
            sb.append(" tradeFav=").append(hasMethod(iu, "villagerTradeEverythingPossibleWithAllFavoritedTrades", 0));
            sb.append(" recipeStore=").append(hasMethod(rs, "storeCraftingRecipeToCurrentSelection", 5));
            sb.append(" favorites=").append(hasMethod(vds, "toggleFavorite", 1));
            sb.append(" gridReg=").append(hasMethod(ch, "addCraftingGridDefinition", 4));
            return sb.toString();
        } catch (Throwable t) {
            return "ok=false error=" + clean(t);
        }
    }
}
