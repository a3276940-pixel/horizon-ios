package dev.horizonlab.parity;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Optional;
import net.minecraft.SharedConstants;
import net.minecraft.client.renderer.DimensionSpecialEffects;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.TagLoader;
import net.minecraft.world.level.biome.AmbientParticleSettings;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeSpecialEffects;
import net.minecraft.world.level.dimension.DimensionType;
import net.minecraft.world.phys.Vec3;

/**
 * 1.21.5 environment data oracle.
 *
 * <p>1.21.5 has no {@code net.minecraft.world.attribute} package,
 * {@code EnvironmentAttributeSystem}, {@code EnvironmentAttribute},
 * {@code ClockManager} or 26.3 dimension timelines/weather layers.  Its
 * visual/weather data is split across the vanilla data pack's
 * {@link DimensionType} constants, the client
 * {@link DimensionSpecialEffects} table, and each biome's
 * {@link BiomeSpecialEffects} (plus biome temperature/precipitation).
 * The audio subset of {@code BiomeSpecialEffects} is already covered by
 * {@code VanillaAudioAttributesOracle} and is not repeated here.
 *
 * <p>Input lines keep the old shape {@code dimension ticks rain thunder biome}
 * (dimension and biome are unqualified ids in {@code minecraft:}, ticks is a
 * long, rain/thunder floats are parsed/validated but do not change the 1.21.5
 * static/data values).  Output is one JSON object per line with flat scalar
 * keys: {@code case}, {@code dimension.*}, {@code effects.*} (from
 * {@code DimensionSpecialEffects.forType}, with sunrise/sunset sampled at the
 * dimension's {@code timeOfDay(ticks)}), and {@code biome.*} (including the
 * visual {@code BiomeSpecialEffects} fields and ambient particle).  Optional
 * fields are JSON {@code null} when absent.  The old 26.3 attribute-key JSON
 * schema is gone; the Rust environment fixture and harness must target these
 * keys.
 */
public final class VanillaEnvironmentOracle {
    private static final Gson GSON = new GsonBuilder().serializeNulls().create();

    private static void optionalInt(JsonObject o, String key, Optional<Integer> value) {
        if (value.isPresent()) {
            o.addProperty(key, value.get());
        } else {
            o.add(key, JsonNull.INSTANCE);
        }
    }

    /** 1.21.5 AmbientParticleSettings has no public probability accessor; read its private field. */
    private static float probability(AmbientParticleSettings settings) {
        try {
            var field = AmbientParticleSettings.class.getDeclaredField("probability");
            field.setAccessible(true);
            return field.getFloat(settings);
        } catch (ReflectiveOperationException error) {
            throw new RuntimeException(error);
        }
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Path in = Path.of(args[0]), out = Path.of(args[1]);
        var repo = ServerPacksSource.createVanillaTrustedRepository();
        repo.reload();
        repo.setSelected(List.of("vanilla"));
        try (var resources = new MultiPackResourceManager(PackType.SERVER_DATA, repo.openAllSelected());
             var w = new PrintWriter(Files.newBufferedWriter(out, StandardCharsets.UTF_8))) {
            var layers = RegistryLayer.createRegistryAccess();
            var staticTags = TagLoader.loadTagsForExistingRegistries(resources, layers.getLayer(RegistryLayer.STATIC));
            var lookups = TagLoader.buildUpdatedLookups(layers.getAccessForLoading(RegistryLayer.WORLDGEN), staticTags);
            RegistryAccess.Frozen world = RegistryDataLoader.load(resources, lookups, RegistryDataLoader.WORLDGEN_REGISTRIES);
            staticTags.forEach(Registry.PendingTags::apply);
            var dimensions = world.lookupOrThrow(Registries.DIMENSION_TYPE);
            var biomes = world.lookupOrThrow(Registries.BIOME);
            for (String line : Files.readAllLines(in, StandardCharsets.UTF_8)) {
                String[] f = line.split(" ");
                DimensionType dim = dimensions.getOrThrow(
                    ResourceKey.create(Registries.DIMENSION_TYPE, ResourceLocation.withDefaultNamespace(f[0]))).value();
                long ticks = Long.parseLong(f[1]);
                Float.parseFloat(f[2]);
                Float.parseFloat(f[3]);
                Biome biome = biomes.getOrThrow(
                    ResourceKey.create(Registries.BIOME, ResourceLocation.withDefaultNamespace(f[4]))).value();

                JsonObject o = new JsonObject();
                o.addProperty("case", line);
                o.addProperty("dimension.min_y", dim.minY());
                o.addProperty("dimension.height", dim.height());
                o.addProperty("dimension.logical_height", dim.logicalHeight());
                o.addProperty("dimension.has_sky_light", dim.hasSkyLight());
                o.addProperty("dimension.has_ceiling", dim.hasCeiling());
                o.addProperty("dimension.ultra_warm", dim.ultraWarm());
                o.addProperty("dimension.natural", dim.natural());
                o.addProperty("dimension.coordinate_scale", dim.coordinateScale());
                o.addProperty("dimension.bed_works", dim.bedWorks());
                o.addProperty("dimension.respawn_anchor_works", dim.respawnAnchorWorks());
                o.addProperty("dimension.ambient_light", dim.ambientLight());
                if (dim.fixedTime().isPresent()) {
                    o.addProperty("dimension.fixed_time", dim.fixedTime().getAsLong());
                } else {
                    o.add("dimension.fixed_time", JsonNull.INSTANCE);
                }
                o.addProperty("dimension.effects", dim.effectsLocation().toString());
                o.addProperty("dimension.infiniburn", dim.infiniburn().location().toString());
                o.addProperty("dimension.piglin_safe", dim.piglinSafe());
                o.addProperty("dimension.has_raids", dim.hasRaids());
                o.addProperty("dimension.monster_spawn_light_min", dim.monsterSpawnLightTest().getMinValue());
                o.addProperty("dimension.monster_spawn_light_max", dim.monsterSpawnLightTest().getMaxValue());
                o.addProperty("dimension.monster_spawn_block_light_limit", dim.monsterSpawnBlockLightLimit());
                o.addProperty("dimension.time_of_day", dim.timeOfDay(ticks));
                o.addProperty("dimension.moon_phase", dim.moonPhase(ticks));

                float dayTime = dim.timeOfDay(ticks);
                DimensionSpecialEffects special = DimensionSpecialEffects.forType(dim);
                if (special != null) {
                    o.addProperty("effects.sky_type", special.skyType().name());
                    o.addProperty("effects.cloud_level", special.getCloudHeight());
                    o.addProperty("effects.has_ground", special.hasGround());
                    o.addProperty("effects.force_bright_lightmap", special.forceBrightLightmap());
                    o.addProperty("effects.constant_ambient_light", special.constantAmbientLight());
                    o.addProperty("effects.sunrise_or_sunset", special.isSunriseOrSunset(dayTime));
                    o.addProperty("effects.sunrise_or_sunset_color", special.getSunriseOrSunsetColor(dayTime));
                    o.addProperty("effects.foggy_at", special.isFoggyAt(0, 0));
                    Vec3 fog = special.getBrightnessDependentFogColor(new Vec3(1.0, 1.0, 1.0), 1.0F);
                    o.addProperty("effects.fog_r", fog.x);
                    o.addProperty("effects.fog_g", fog.y);
                    o.addProperty("effects.fog_b", fog.z);
                }

                o.addProperty("biome.temperature", biome.getBaseTemperature());
                o.addProperty("biome.precipitation", biome.getPrecipitationAt(BlockPos.ZERO, 64).getSerializedName());
                o.addProperty("biome.fog_color", biome.getFogColor());
                o.addProperty("biome.water_color", biome.getWaterColor());
                o.addProperty("biome.water_fog_color", biome.getWaterFogColor());
                o.addProperty("biome.sky_color", biome.getSkyColor());
                o.addProperty("biome.foliage_color", biome.getFoliageColor());
                o.addProperty("biome.dry_foliage_color", biome.getDryFoliageColor());
                o.addProperty("biome.grass_color", biome.getGrassColor(0.0, 0.0));
                BiomeSpecialEffects effects = biome.getSpecialEffects();
                optionalInt(o, "biome.foliage_color_override", effects.getFoliageColorOverride());
                optionalInt(o, "biome.dry_foliage_color_override", effects.getDryFoliageColorOverride());
                optionalInt(o, "biome.grass_color_override", effects.getGrassColorOverride());
                o.addProperty("biome.grass_color_modifier", effects.getGrassColorModifier().getSerializedName());
                Optional<AmbientParticleSettings> particle = effects.getAmbientParticleSettings();
                if (particle.isPresent()) {
                    var type = particle.get().getOptions().getType();
                    ResourceLocation key = BuiltInRegistries.PARTICLE_TYPE.getKey(type);
                    o.addProperty("biome.ambient_particle", key == null ? type.toString() : key.toString());
                    o.addProperty("biome.ambient_particle_probability", probability(particle.get()));
                } else {
                    o.add("biome.ambient_particle", JsonNull.INSTANCE);
                    o.add("biome.ambient_particle_probability", JsonNull.INSTANCE);
                }
                w.println(GSON.toJson(o));
            }
        }
        System.exit(0);
    }
}
