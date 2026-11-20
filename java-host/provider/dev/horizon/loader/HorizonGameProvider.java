package dev.horizon.loader;

import net.fabricmc.loader.impl.game.GameProvider;
import net.fabricmc.loader.impl.game.patch.GameTransformer;
import net.fabricmc.loader.impl.launch.FabricLauncher;
import net.fabricmc.loader.impl.metadata.BuiltinModMetadata;
import net.fabricmc.loader.impl.util.Arguments;
import org.spongepowered.asm.mixin.Mixins;
import org.spongepowered.asm.mixin.transformer.Config;

import java.io.File;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.*;
import java.util.*;

/**
 * Fabric GameProvider for Horizon: the "game" is the facade jar (intermediary names, already in the runtime
 * namespace, so no deobfuscation). Its id is "minecraft" 1.21.5 so mods' dependencies resolve.
 *
 * System properties: horizon.facade = facade jar, horizon.entrypoint = class with main(String[]) inside the facade.
 */
public class HorizonGameProvider implements GameProvider {
    private Path facade;
    private Arguments arguments;
    private final GameTransformer transformer = new GameTransformer();
    public static final long T0 = System.nanoTime();

    @Override public String getGameId() { return "minecraft"; }
    @Override public String getGameName() { return "Minecraft (Horizon facade)"; }
    @Override public String getRawGameVersion() { return "1.21.5"; }
    @Override public String getNormalizedGameVersion() { return "1.21.5"; }
    @Override public Collection<BuiltinMod> getBuiltinMods() {
        return List.of(new BuiltinMod(List.of(facade), new BuiltinModMetadata.Builder("minecraft", "1.21.5").setName("Minecraft (Horizon facade)").build()));
    }
    @Override public String getEntrypoint() { return System.getProperty("horizon.entrypoint", "dev.horizon.host.Bridge"); }
    @Override public Path getLaunchDirectory() {
        String d = arguments == null ? null : arguments.get("gameDir");
        return Paths.get(d != null ? d : ".").toAbsolutePath().normalize();
    }
    @Override public boolean requiresUrlClassLoader() { return false; }
    @Override public Set<BuiltinTransform> getBuiltinTransforms(String className) {
        boolean game = className.startsWith("net.minecraft.") || className.startsWith("com.mojang.blaze3d.") || className.startsWith("com.mojang.math.");
        return game ? EnumSet.of(BuiltinTransform.WIDEN_ALL_PACKAGE_ACCESS, BuiltinTransform.CLASS_TWEAKS) : EnumSet.of(BuiltinTransform.STRIP_ENVIRONMENT);
    }
    @Override public boolean isEnabled() { return true; }
    @Override public boolean locateGame(FabricLauncher launcher, String[] args) {
        arguments = new Arguments();
        arguments.parse(args);
        String f = System.getProperty("horizon.facade");
        if (f == null) return false;
        facade = Paths.get(f).toAbsolutePath().normalize();
        return Files.isRegularFile(facade);
    }
    @Override public void initialize(FabricLauncher launcher) {
        // everything on the JVM class path (loader, mixin, asm, libraries, this provider) may be loaded by the parent
        List<Path> parent = new ArrayList<>();
        for (Path p : launcher.getClassPath()) if (!p.equals(facade)) parent.add(p);
        launcher.setValidParentClassPath(parent);
        transformer.locateEntrypoints(launcher, List.of(facade));
    }
    @Override public GameTransformer getEntrypointTransformer() { return transformer; }
    @Override public void unlockClassPath(FabricLauncher launcher) {
        launcher.addToClassPath(facade);
        // Mixin configs are parsed by now (FabricMixinBootstrap.init ran): make every config optional
        // and every injector's default 'require' 0, so a missing facade target only disables that patch.
        Mixins.registerErrorHandlerClass(MixinReport.class.getName());
        int n = 0;
        for (Config c : Mixins.getConfigs()) {
            try {
                Object mc = c.getConfig();
                set(mc, "required", false);
                Field io = field(mc.getClass(), "injectorOptions");
                Object opts = io.get(mc);
                if (opts != null) set(opts, "defaultRequireValue", 0);
                n++;
            } catch (Throwable t) { System.err.println("[horizon] could not relax mixin config " + c.getName() + ": " + t); }
        }
        System.out.println("[horizon] relaxed " + n + " mixin configs (required=false, defaultRequire=0)");
    }
    static Field field(Class<?> c, String n) throws NoSuchFieldException {
        for (Class<?> k = c; k != null; k = k.getSuperclass()) { try { Field f = k.getDeclaredField(n); f.setAccessible(true); return f; } catch (NoSuchFieldException e) {} }
        throw new NoSuchFieldException(n);
    }
    static void set(Object o, String n, Object v) throws Exception { field(o.getClass(), n).set(o, v); }

    @Override public void launch(ClassLoader loader) {
        try {
            Class<?> c = loader.loadClass(getEntrypoint());
            Method m = c.getMethod("main", String[].class);
            m.invoke(null, (Object) arguments.toArray());
        } catch (java.lang.reflect.InvocationTargetException e) {
            throw new RuntimeException(e.getCause());
        } catch (Exception e) {
            throw new RuntimeException(e);
        }
    }
    @Override public Arguments getArguments() { return arguments; }
    @Override public String[] getLaunchArguments(boolean sanitize) { return arguments == null ? new String[0] : arguments.toArray(); }
    @Override public boolean canOpenErrorGui() { return false; }
    @Override public boolean hasAwtSupport() { return false; }
}
