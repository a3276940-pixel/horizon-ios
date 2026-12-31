package dev.horizonlab.parity;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonElement;
import com.google.gson.JsonParser;
import com.mojang.datafixers.DataFixer;
import com.mojang.serialization.Dynamic;
import com.mojang.serialization.JsonOps;
import com.mojang.serialization.MapCodec;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.stream.Stream;
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.*;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.Bootstrap;
import net.minecraft.util.datafix.DataFixTypes;
import net.minecraft.util.datafix.DataFixers;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.storage.ChunkStorage;
import net.minecraft.world.level.chunk.storage.RegionFile;
import net.minecraft.world.level.chunk.storage.RegionStorageInfo;

/**
 * 1.21.5 reduced world data-fix oracle.
 *
 * <p>1.21.5 has no {@code net.minecraft.util.filefix.FileFixerUpper}/{@code FileFix}
 * (those are 26.3 world-open file fixes) and no 26.3 {@code ChunkMap}
 * {@code getChunkDataFixContextTag} helper; its fixes are the real
 * {@code DataFixers.getDataFixer()} + {@code DataFixTypes} updates to the
 * 1.21.5 DataVersion ({@code SharedConstants.getCurrentVersion()}).
 *
 * <p>CLI (same as the 26.3 oracle): {@code VanillaDataFixOracle IN_WORLD
 * OUT_WORLD [TARGET]}.  OUT_WORLD is replaced by a copy of IN_WORLD whose
 * files are upgraded with real 1.21.5 calls:
 * <ul>
 *   <li>{@code level.dat}: {@code DataFixTypes.LEVEL.updateToCurrentVersion}
 *       on {@code Data}, then the nested {@code Player} and
 *       {@code WorldGenSettings} tags exactly as
 *       {@code LevelStorageSource.readLevelDataTagFixed} does (or
 *       {@code DataFixTypes.LEVEL.update(from, TARGET)} in band mode);
 *       DataVersion is stamped with the target;</li>
 *   <li>chunk regions: {@code ChunkStorage.injectDatafixingContext} (dimension
 *       and the generator type read from the original level.dat) +
 *       {@code DataFixTypes.CHUNK.update} + context removal + DataVersion stamp,
 *       matching 1.21.5 {@code ChunkStorage.upgradeChunkTag} for versions
 *       1493+ (legacy {@code LegacyStructureDataHandler} structures.dat
 *       migration for pre-1.16 chunks is not run);</li>
 *   <li>entities/poi regions: {@code DataFixTypes.ENTITY_CHUNK} (default -1) and
 *       {@code DataFixTypes.POI_CHUNK} (default 1945) via the same
 *       {@code DataFixTypes.update} call as 1.21.5
 *       {@code SimpleRegionStorage.upgradeChunkTag}, with DataVersion stamped
 *       as the game's later save does;</li>
 *   <li>{@code playerdata}, {@code advancements}, {@code stats}, and the
 *       1.21.5 saved-data files ({@code scoreboard}, {@code raids},
 *       {@code random_sequences}, {@code maps/*}, {@code maps/last_id},
 *       {@code command_storage_*}, forced chunks) with the 1.21.5
 *       {@code DataFixTypes} values that exist (the 26.3-only saved-data
 *       types do not).</li>
 * </ul>
 *
 * <p>The world layout is the real 1.21.5 one: overworld at the root,
 * {@code DIM-1}/{@code DIM1}, and custom dimensions under
 * {@code dimensions/<namespace>/<path>}; player files are under
 * {@code playerdata}, {@code advancements} and {@code stats}.  TARGET band
 * mode only accepts targets at or below the 1.21.5 DataVersion; fixtures must
 * use 1.21.5-representable versions (1.18+ for chunk context/legacy-free
 * upgrades).  The 26.3 FileFixerUpper folder fixes do not exist in 1.21.5, so
 * they are not emulated.
 */
public final class VanillaDataFixOracle {
    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
    private static final int LEGACY_CHUNK_VERSION = 1493;

    private record Dim(Path folder, ResourceKey<Level> key) {}

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Path in = Path.of(args[0]);
        Path out = Path.of(args[1]);
        delete(out);
        copy(in, out);
        int current = SharedConstants.getCurrentVersion().getDataVersion().getVersion();
        DataFixer fixer = DataFixers.getDataFixer();
        int target;
        boolean band;
        if (args.length > 2) {
            target = Integer.parseInt(args[2]);
            if (target > current) {
                throw new IllegalArgumentException("target DataVersion " + target
                    + " exceeds the 1.21.5 DataVersion " + current + "; this reduced oracle only targets 1.21.5-representable versions");
            }
            band = true;
        } else {
            target = current;
            band = false;
        }

        Map<String, ResourceKey<MapCodec<? extends ChunkGenerator>>> generators = new HashMap<>();
        CompoundTag levelRoot = null;
        Path levelFile = out.resolve("level.dat");
        if (Files.exists(levelFile)) {
            levelRoot = NbtIo.readCompressed(levelFile, NbtAccounter.unlimitedHeap());
            generators.putAll(generators(levelRoot));
            fixLevel(levelRoot, fixer, target, band);
            NbtIo.writeCompressed(levelRoot, levelFile);
        }
        Files.deleteIfExists(out.resolve("level.dat_old"));

        for (Dim dim : dimensions(out, generators)) {
            if (!Files.isDirectory(dim.folder)) {
                continue;
            }
            upgradeChunkRegions(dim.folder.resolve("region"), dim.key,
                Optional.ofNullable(generators.get(dim.key.location().toString())), target);
            upgradeSimpleRegions(dim.folder.resolve("entities"), dim.key, "entities",
                DataFixTypes.ENTITY_CHUNK, -1, target);
            upgradeSimpleRegions(dim.folder.resolve("poi"), dim.key, "poi",
                DataFixTypes.POI_CHUNK, 1945, target);
            upgradeSavedData(dim.folder.resolve("data"), target);
        }
        upgradeSavedData(out.resolve("data"), target);

        for (Path file : list(out.resolve("playerdata"), ".dat")) {
            CompoundTag tag = NbtIo.readCompressed(file, NbtAccounter.unlimitedHeap());
            int from = NbtUtils.getDataVersion(tag, -1);
            tag = DataFixTypes.PLAYER.update(fixer, tag, from, target);
            NbtIo.writeCompressed(NbtUtils.addDataVersion(tag, target), file);
        }
        upgradeJson(out.resolve("advancements"), DataFixTypes.ADVANCEMENTS, true, target);
        upgradeJson(out.resolve("stats"), DataFixTypes.STATS, false, target);
        System.exit(0);
    }

    /** 1.21.5 LevelStorageSource.readLevelDataTagFixed (non-band) or LEVEL.update to TARGET (band). */
    private static void fixLevel(CompoundTag root, DataFixer fixer, int target, boolean band) {
        CompoundTag data = root.getCompoundOrEmpty("Data");
        int from = NbtUtils.getDataVersion(data, -1);
        if (band) {
            data = DataFixTypes.LEVEL.update(fixer, data, from, target);
        } else {
            Dynamic<Tag> fixed = DataFixTypes.LEVEL.updateToCurrentVersion(
                fixer, new Dynamic<>(NbtOps.INSTANCE, data), from);
            fixed = fixed.update("Player", d -> DataFixTypes.PLAYER.updateToCurrentVersion(fixer, d, from));
            fixed = fixed.update("WorldGenSettings", d -> DataFixTypes.WORLD_GEN_SETTINGS.updateToCurrentVersion(fixer, d, from));
            data = (CompoundTag) fixed.getValue();
        }
        root.put("Data", NbtUtils.addDataVersion(data, target));
    }

    /** Generator type per dimension, from the level.dat WorldGenSettings saved in 1.21.5 worlds. */
    private static Map<String, ResourceKey<MapCodec<? extends ChunkGenerator>>> generators(CompoundTag root) {
        Map<String, ResourceKey<MapCodec<? extends ChunkGenerator>>> out = new HashMap<>();
        CompoundTag data = root.getCompoundOrEmpty("Data");
        CompoundTag worldGen = data.getCompoundOrEmpty("WorldGenSettings");
        CompoundTag dims = worldGen.getCompoundOrEmpty("dimensions");
        for (String dim : dims.keySet()) {
            dims.getCompoundOrEmpty(dim).getCompoundOrEmpty("generator").getString("type").ifPresent(type -> {
                String key = dim.contains(":") ? dim : "minecraft:" + dim;
                out.put(key, ResourceKey.create(Registries.CHUNK_GENERATOR, ResourceLocation.parse(type)));
            });
        }
        return out;
    }

    private static List<Dim> dimensions(Path out, Map<String, ResourceKey<MapCodec<? extends ChunkGenerator>>> ignored) throws Exception {
        List<Dim> dims = new ArrayList<>();
        dims.add(new Dim(out, Level.OVERWORLD));
        if (Files.isDirectory(out.resolve("DIM-1"))) {
            dims.add(new Dim(out.resolve("DIM-1"), Level.NETHER));
        }
        if (Files.isDirectory(out.resolve("DIM1"))) {
            dims.add(new Dim(out.resolve("DIM1"), Level.END));
        }
        Path custom = out.resolve("dimensions");
        if (Files.isDirectory(custom)) {
            try (Stream<Path> s = Files.walk(custom, 2)) {
                for (Path p : s.filter(Files::isDirectory).sorted().toList()) {
                    Path rel = custom.relativize(p);
                    if (rel.getNameCount() == 2) {
                        ResourceLocation id = ResourceLocation.fromNamespaceAndPath(
                            rel.getName(0).toString(), rel.getName(1).toString());
                        dims.add(new Dim(p, ResourceKey.create(Registries.DIMENSION, id)));
                    }
                }
            }
        }
        return dims;
    }

    private static void upgradeChunkRegions(Path folder, ResourceKey<Level> dimension,
                                            Optional<ResourceKey<MapCodec<? extends ChunkGenerator>>> generator,
                                            int target) throws Exception {
        if (!Files.isDirectory(folder)) {
            return;
        }
        DataFixer fixer = DataFixers.getDataFixer();
        for (Path file : list(folder, ".mca")) {
            String[] parts = file.getFileName().toString().split("\\.");
            int rx = Integer.parseInt(parts[1]);
            int rz = Integer.parseInt(parts[2]);
            RegionStorageInfo info = new RegionStorageInfo("oracle", dimension, "chunk");
            Map<ChunkPos, CompoundTag> chunks = readRegion(info, file, folder, rx, rz);
            Files.delete(file);
            try (RegionFile region = new RegionFile(info, file, folder, false)) {
                for (var entry : chunks.entrySet()) {
                    CompoundTag tag = entry.getValue();
                    int version = NbtUtils.getDataVersion(tag, -1);
                    if (version < target) {
                        if (target <= LEGACY_CHUNK_VERSION) {
                            tag = DataFixTypes.CHUNK.update(fixer, tag, version, target);
                        } else {
                            int start = version;
                            if (start < LEGACY_CHUNK_VERSION) {
                                // 1.21.5 ChunkStorage.upgradeChunkTag first brings legacy chunks to 1493.
                                tag = DataFixTypes.CHUNK.update(fixer, tag, start, LEGACY_CHUNK_VERSION);
                                start = LEGACY_CHUNK_VERSION;
                            }
                            ChunkStorage.injectDatafixingContext(tag, dimension, generator);
                            tag = DataFixTypes.CHUNK.update(fixer, tag, Math.max(LEGACY_CHUNK_VERSION, start), target);
                            tag.remove("__context");
                        }
                        NbtUtils.addDataVersion(tag, target);
                    }
                    try (DataOutputStream o = region.getChunkDataOutputStream(entry.getKey())) {
                        NbtIo.write(tag, o);
                    }
                }
            }
        }
    }

    private static void upgradeSimpleRegions(Path folder, ResourceKey<Level> dimension, String type,
                                             DataFixTypes fixType, int defaultVersion, int target) throws Exception {
        if (!Files.isDirectory(folder)) {
            return;
        }
        DataFixer fixer = DataFixers.getDataFixer();
        for (Path file : list(folder, ".mca")) {
            String[] parts = file.getFileName().toString().split("\\.");
            int rx = Integer.parseInt(parts[1]);
            int rz = Integer.parseInt(parts[2]);
            RegionStorageInfo info = new RegionStorageInfo("oracle", dimension, type);
            Map<ChunkPos, CompoundTag> chunks = readRegion(info, file, folder, rx, rz);
            Files.delete(file);
            try (RegionFile region = new RegionFile(info, file, folder, false)) {
                for (var entry : chunks.entrySet()) {
                    CompoundTag tag = entry.getValue();
                    int version = NbtUtils.getDataVersion(tag, defaultVersion);
                    if (version < target) {
                        tag = fixType.update(fixer, tag, version, target);
                        NbtUtils.addDataVersion(tag, target);
                    }
                    try (DataOutputStream o = region.getChunkDataOutputStream(entry.getKey())) {
                        NbtIo.write(tag, o);
                    }
                }
            }
        }
    }

    private static Map<ChunkPos, CompoundTag> readRegion(RegionStorageInfo info, Path file, Path folder, int rx, int rz) throws Exception {
        Map<ChunkPos, CompoundTag> chunks = new LinkedHashMap<>();
        try (RegionFile region = new RegionFile(info, file, folder, false)) {
            for (int z = 0; z < 32; z++) {
                for (int x = 0; x < 32; x++) {
                    ChunkPos pos = new ChunkPos(rx * 32 + x, rz * 32 + z);
                    if (!region.hasChunk(pos)) {
                        continue;
                    }
                    try (DataInputStream in = region.getChunkDataInputStream(pos)) {
                        if (in != null) {
                            chunks.put(pos, NbtIo.read(in));
                        }
                    }
                }
            }
        }
        return chunks;
    }

    private static void upgradeJson(Path folder, DataFixTypes type, boolean removeVersion, int target) throws Exception {
        DataFixer fixer = DataFixers.getDataFixer();
        for (Path file : list(folder, ".json")) {
            JsonElement json = JsonParser.parseString(Files.readString(file, StandardCharsets.UTF_8));
            var dynamic = new Dynamic<>(JsonOps.INSTANCE, json);
            int from = NbtUtils.getDataVersion(dynamic, 1343);
            var input = removeVersion ? dynamic.remove("DataVersion") : dynamic;
            var fixed = type.update(fixer, input, from, target);
            fixed = fixed.set("DataVersion", fixed.createInt(target));
            Files.writeString(file, GSON.toJson(fixed.getValue()), StandardCharsets.UTF_8);
        }
    }

    /** DimensionDataStorage.readTagFromDisk for every 1.21.5 saved data file under a data folder. */
    private static void upgradeSavedData(Path data, int target) throws Exception {
        if (!Files.isDirectory(data)) {
            return;
        }
        List<Path> files;
        try (Stream<Path> s = Files.walk(data)) {
            files = s.filter(p -> p.toString().endsWith(".dat")).sorted().toList();
        }
        DataFixer fixer = DataFixers.getDataFixer();
        for (Path file : files) {
            String rel = data.relativize(file).toString().replace('\\', '/');
            DataFixTypes type = savedDataType(rel);
            if (type == null) {
                continue;
            }
            // A saved-data file that does not start with the gzip header is plain NBT.
            byte[] bytes = Files.readAllBytes(file);
            boolean gzip = bytes.length >= 2 && (bytes[0] & 255) == 0x1f && (bytes[1] & 255) == 0x8b;
            CompoundTag tag = gzip ? NbtIo.readCompressed(file, NbtAccounter.unlimitedHeap())
                : NbtIo.read(new DataInputStream(new java.io.ByteArrayInputStream(bytes)));
            int version = NbtUtils.getDataVersion(tag, 1343);
            tag = type.update(fixer, tag, version, target);
            NbtIo.writeCompressed(NbtUtils.addDataVersion(tag, target), file);
        }
    }

    /** The 1.21.5 DataFixTypes registered for a file below data/ (namespace/path.dat). */
    static DataFixTypes savedDataType(String rel) {
        String name = rel.endsWith(".dat") ? rel.substring(0, rel.length() - 4) : rel;
        if (name.startsWith("command_storage_") || name.endsWith("/command_storage")) {
            return DataFixTypes.SAVED_DATA_COMMAND_STORAGE;
        }
        if (name.matches("minecraft/maps/\\d+")) {
            return DataFixTypes.SAVED_DATA_MAP_DATA;
        }
        return switch (name) {
            case "minecraft/scoreboard" -> DataFixTypes.SAVED_DATA_SCOREBOARD;
            case "minecraft/raids" -> DataFixTypes.SAVED_DATA_RAIDS;
            case "minecraft/random_sequences" -> DataFixTypes.SAVED_DATA_RANDOM_SEQUENCES;
            case "minecraft/maps/last_id" -> DataFixTypes.SAVED_DATA_MAP_INDEX;
            case "minecraft/chunks", "minecraft/tickets", "minecraft/chunk_tickets" -> DataFixTypes.SAVED_DATA_FORCED_CHUNKS;
            default -> null;
        };
    }

    private static List<Path> list(Path folder, String suffix) throws Exception {
        if (!Files.isDirectory(folder)) {
            return List.of();
        }
        try (Stream<Path> s = Files.list(folder)) {
            return s.filter(p -> p.getFileName().toString().endsWith(suffix)).sorted().toList();
        }
    }

    private static void delete(Path path) throws Exception {
        if (!Files.exists(path)) {
            return;
        }
        try (Stream<Path> s = Files.walk(path)) {
            for (Path p : s.sorted(Comparator.reverseOrder()).toList()) {
                Files.delete(p);
            }
        }
    }

    private static void copy(Path from, Path to) throws Exception {
        try (Stream<Path> s = Files.walk(from)) {
            for (Path p : s.sorted().toList()) {
                Path target = to.resolve(from.relativize(p).toString());
                if (Files.isDirectory(p)) {
                    Files.createDirectories(target);
                } else if (!p.getFileName().toString().equals("session.lock")) {
                    Files.copy(p, target, StandardCopyOption.REPLACE_EXISTING);
                }
            }
        }
    }
}
