package dev.horizonlab.parity;

import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.stream.Collectors;
import net.minecraft.SharedConstants;
import net.minecraft.core.*;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.sounds.Music;
import net.minecraft.sounds.Musics;
import net.minecraft.tags.TagLoader;
import net.minecraft.world.level.biome.AmbientAdditionsSettings;
import net.minecraft.world.level.biome.AmbientMoodSettings;
import net.minecraft.world.level.biome.Biome;

/**
 * 1.21.5 audio data from the vanilla data pack's worldgen registries.
 * 1.21.5 has no EnvironmentAttributeSystem, BACKGROUND_MUSIC,
 * MUSIC_VOLUME or AMBIENT_SOUNDS attribute: these values are the biome's
 * BiomeSpecialEffects fields (Optional<WeightedList<Music>> background music
 * with its volume, ambient loop, mood and additions), which
 * Minecraft.getSituationalMusic and BiomeAmbientSoundsHandler read directly.
 * Dimension timelines and weather layers do not affect these fields in
 * 1.21.5, so the fixture's dimension and ticks are validated/kept only as the
 * line prefix. Lines "dimension biome ticks"; background entries are printed
 * as sound,minDelay,maxDelay,replaceCurrentMusic,weight separated by ';'.
 */
public final class VanillaAudioAttributesOracle {
    static String music(Music m) {
        return m == null ? "-" : m.getEvent().value().location() + "," + m.getMinDelay() + "," + m.getMaxDelay() + "," + m.replaceCurrentMusic();
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        var repo = ServerPacksSource.createVanillaTrustedRepository();
        repo.reload();
        repo.setSelected(List.of("vanilla"));
        try (var resources = new MultiPackResourceManager(PackType.SERVER_DATA, repo.openAllSelected())) {
            var layers = RegistryLayer.createRegistryAccess();
            var staticTags = TagLoader.loadTagsForExistingRegistries(resources, layers.getLayer(RegistryLayer.STATIC));
            var lookups = TagLoader.buildUpdatedLookups(layers.getAccessForLoading(RegistryLayer.WORLDGEN), staticTags);
            RegistryAccess.Frozen world = RegistryDataLoader.load(resources, lookups, RegistryDataLoader.WORLDGEN_REGISTRIES);
            staticTags.forEach(Registry.PendingTags::apply);
            var dimensions = world.lookupOrThrow(Registries.DIMENSION_TYPE);
            var biomes = world.lookupOrThrow(Registries.BIOME);
            try (var w = new PrintWriter(Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8))) {
                w.println("MENU " + music(Musics.MENU));
                w.println("CREDITS " + music(Musics.CREDITS));
                w.println("END_BOSS " + music(Musics.END_BOSS));
                w.println("CREATIVE " + music(Musics.CREATIVE));
                w.println("END " + music(Musics.END));
                w.println("UNDER_WATER " + music(Musics.UNDER_WATER));
                w.println("GAME " + music(Musics.GAME));
                for (String line : Files.readAllLines(Path.of(args[0]), StandardCharsets.UTF_8)) {
                    String[] f = line.split(" ");
                    // Validate both fixture keys against the real registries; 1.21.5
                    // audio itself reads only the biome.
                    dimensions.getOrThrow(ResourceKey.create(Registries.DIMENSION_TYPE, ResourceLocation.parse(f[0])));
                    Biome biome = biomes.getOrThrow(ResourceKey.create(Registries.BIOME, ResourceLocation.parse(f[1]))).value();
                    Long.parseLong(f[2]);
                    StringBuilder sb = new StringBuilder(line);
                    var background = biome.getBackgroundMusic();
                    sb.append(" background=").append(background.map(list -> list.unwrap().stream()
                        .map(entry -> music(entry.value()) + "," + entry.weight())
                        .collect(Collectors.joining(";"))).orElse("-"));
                    sb.append(String.format(" volume=%08x", Float.floatToRawIntBits(biome.getBackgroundMusicVolume())));
                    sb.append(" loop=").append(biome.getAmbientLoop().map(s -> s.value().location().toString()).orElse("-"));
                    Optional<AmbientMoodSettings> mood = biome.getAmbientMood();
                    sb.append(" mood=").append(mood.map(m -> m.getSoundEvent().value().location() + "," + m.getTickDelay() + ","
                        + m.getBlockSearchExtent() + "," + String.format("%016x", Double.doubleToRawLongBits(m.getSoundPositionOffset()))).orElse("-"));
                    Optional<AmbientAdditionsSettings> addition = biome.getAmbientAdditions();
                    sb.append(" addition=").append(addition.map(a -> a.getSoundEvent().value().location() + ","
                        + String.format("%016x", Double.doubleToRawLongBits(a.getTickChance()))).orElse("-"));
                    w.println(sb);
                }
            }
        }
        System.exit(0);
    }
}
