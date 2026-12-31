package dev.horizonlab.parity;

import java.io.PrintWriter;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.stream.Stream;
import net.minecraft.SharedConstants;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Gui;
import net.minecraft.client.gui.components.BossHealthOverlay;
import net.minecraft.client.gui.components.LerpingBossEvent;
import net.minecraft.client.gui.screens.WinScreen;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.sounds.MusicManager;
import net.minecraft.client.sounds.MusicInfo;
import net.minecraft.core.*;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.sounds.Music;
import net.minecraft.sounds.Musics;
import net.minecraft.tags.TagLoader;
import net.minecraft.util.RandomSource;
import net.minecraft.world.BossEvent;
import net.minecraft.world.entity.player.Abilities;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.biome.Biome;

/**
 * Calls the real 1.21.5 Minecraft.getSituationalMusic, which returns both the
 * track and volume as MusicInfo. 1.21.5 has no EnvironmentAttributeSystem or
 * getMusicVolume method: it reads the biome's BackgroundMusic/volume directly
 * from the loaded worldgen registries, checks the dimension, screen, boss
 * overlay, creative abilities, underwater state and PLAYS_UNDERWATER_MUSIC
 * biome tag, and picks a weighted track using level.random. The level's random
 * source is freshly seeded with 0 for each line so weighted lists are
 * deterministic.
 *
 * Lines: "screen player dimension biome boss instabuild mayfly underwater".
 */
public final class VanillaSituationalMusicOracle {
    static String music(Music m) {
        return m == null ? "-" : m.getEvent().value().location() + "," + m.getMinDelay() + "," + m.getMaxDelay() + "," + m.replaceCurrentMusic();
    }

    static Object unsafe;
    static void put(Object target, Class<?> owner, String name, Object value) throws Exception {
        Field f = owner.getDeclaredField(name);
        long offset = (long) unsafe.getClass().getMethod("objectFieldOffset", Field.class).invoke(unsafe, f);
        Class<?> t = f.getType();
        String setter = t == int.class ? "putInt" : t == boolean.class ? "putBoolean" : t == float.class ? "putFloat" : t == long.class ? "putLong" : "putObject";
        Class<?> param = t.isPrimitive() ? t : Object.class;
        unsafe.getClass().getMethod(setter, Object.class, long.class, param).invoke(unsafe, target, offset, value);
    }

    /** A level shell whose dimension and biome are supplied by the fixture. */
    static final class StubLevel extends ServerLevel {
        ResourceKey<Level> dimensionKey;
        Holder<Biome> biome;
        StubLevel() { super(null, null, null, null, null, null, null, false, 0L, List.of(), false, null); }
        @Override public ResourceKey<Level> dimension() { return dimensionKey; }
        @Override public Holder<Biome> getBiome(BlockPos pos) { return biome; }
    }

    static final class StubPlayer extends LocalPlayer {
        boolean underwater;
        Abilities abilities;
        StubLevel level;
        StubPlayer() { super(null, null, null, null, null, false, false); }
        @Override public boolean isUnderWater() { return underwater; }
        @Override public Abilities getAbilities() { return abilities; }
        @Override public Level level() { return level; }
        @Override public BlockPos blockPosition() { return BlockPos.ZERO; }
    }

    static LerpingBossEvent bar(boolean darken, boolean music) {
        return new LerpingBossEvent(UUID.randomUUID(), Component.empty(), 1.0F, BossEvent.BossBarColor.PINK, BossEvent.BossBarOverlay.PROGRESS,
            darken, music, false);
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        var u = Class.forName("sun.misc.Unsafe");
        var uf = u.getDeclaredField("theUnsafe");
        uf.setAccessible(true);
        unsafe = uf.get(null);
        var repo = ServerPacksSource.createVanillaTrustedRepository();
        repo.reload();
        repo.setSelected(List.of("vanilla"));
        try (var resources = new MultiPackResourceManager(PackType.SERVER_DATA, repo.openAllSelected())) {
            var layers = RegistryLayer.createRegistryAccess();
            var staticTags = TagLoader.loadTagsForExistingRegistries(resources, layers.getLayer(RegistryLayer.STATIC));
            var worldgenLookups = TagLoader.buildUpdatedLookups(layers.getAccessForLoading(RegistryLayer.WORLDGEN), staticTags);
            RegistryAccess.Frozen worldgen = RegistryDataLoader.load(resources, worldgenLookups, RegistryDataLoader.WORLDGEN_REGISTRIES);
            staticTags.forEach(Registry.PendingTags::apply);
            var biomes = worldgen.lookupOrThrow(Registries.BIOME);

            Minecraft mc = VanillaSoundRig.make(Minecraft.class);
            Gui gui = VanillaSoundRig.make(Gui.class);
            BossHealthOverlay overlay = VanillaSoundRig.make(BossHealthOverlay.class);
            Map<UUID, LerpingBossEvent> events = new LinkedHashMap<>();
            put(overlay, BossHealthOverlay.class, "events", events);
            put(gui, Gui.class, "bossOverlay", overlay);
            put(mc, Minecraft.class, "gui", gui);
            MusicManager musicManager = VanillaSoundRig.make(MusicManager.class);
            put(mc, Minecraft.class, "musicManager", musicManager);
            WinScreen credits = VanillaSoundRig.make(WinScreen.class);
            StubLevel level = (StubLevel) u.getMethod("allocateInstance", Class.class).invoke(unsafe, StubLevel.class);
            StubPlayer player = (StubPlayer) u.getMethod("allocateInstance", Class.class).invoke(unsafe, StubPlayer.class);
            player.level = level;
            var randomField = Level.class.getDeclaredField("random");
            randomField.setAccessible(true);
            long randomOffset = (long) unsafe.getClass().getMethod("objectFieldOffset", Field.class).invoke(unsafe, randomField);
            try (var w = new PrintWriter(Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8))) {
                for (String line : Files.readAllLines(Path.of(args[0]), StandardCharsets.UTF_8)) {
                    String[] f = line.split(" ");
                    put(mc, Minecraft.class, "screen", f[0].equals("win") ? credits : null);
                    events.clear();
                    if (f[4].contains("dark")) events.put(UUID.randomUUID(), bar(true, false));
                    if (f[4].contains("music")) events.put(UUID.randomUUID(), bar(false, true));
                    if (f[1].equals("1")) {
                        Holder<Biome> biome = biomes.getOrThrow(ResourceKey.create(Registries.BIOME, ResourceLocation.parse(f[3])));
                        level.biome = biome;
                        level.dimensionKey = f[2].equals("minecraft:the_end") ? Level.END
                            : f[2].equals("minecraft:the_nether") ? Level.NETHER : Level.OVERWORLD;
                        // StubLevel is an Unsafe shell whose super constructor did not run;
                        // install the real RandomSource field with a deterministic seed.
                        unsafe.getClass().getMethod("putObject", Object.class, long.class, Object.class)
                            .invoke(unsafe, level, randomOffset, RandomSource.create(0L));
                        player.underwater = f[7].equals("1");
                        var abilities = new Abilities();
                        abilities.instabuild = f[5].equals("1");
                        abilities.mayfly = f[6].equals("1");
                        player.abilities = abilities;
                        mc.player = player;
                    } else {
                        mc.player = null;
                    }
                    MusicInfo info = mc.getSituationalMusic();
                    w.printf("%s music=%s volume=%08x%n", line, music(info.music()), Float.floatToRawIntBits(info.volume()));
                }
            }
        }
        System.exit(0);
    }
}
