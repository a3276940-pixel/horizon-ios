package net.minecraft.world.level;

import dev.horizon.facade.HorizonBiomes;
import dev.horizon.facade.HorizonBlocks;
import dev.horizon.facade.HorizonWorld;
import java.util.List;
import java.util.Optional;
import java.util.UUID;
import java.util.function.Predicate;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.Holder;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.Mth;
import net.minecraft.world.Difficulty;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeManager;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.BlockEntityType;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkSource;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.dimension.DimensionType;
import net.minecraft.world.level.entity.EntityTypeTest;
import net.minecraft.world.level.entity.LevelEntityGetter;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.lighting.LayerLightEventListener;
import net.minecraft.world.level.lighting.LevelLightEngine;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.storage.LevelData;
import net.minecraft.world.level.storage.WritableLevelData;
import net.minecraft.world.phys.AABB;

/**
 * FACADE Level: dimension, time and generic chunk/block/light/biome/entity queries. The defaults work
 * for schematic worlds (WorldSchematic / Tweakeroo FakeWorld) whose chunk source supplies their own
 * data; ClientLevel overrides the world queries with HorizonWorld's client snapshot.
 */
public abstract class Level implements EntityGetter, LevelHeightAccessor, net.minecraft.world.level.BlockAndTintGetter {
    public static final ResourceKey<Level> OVERWORLD = ResourceKey.create(Registries.DIMENSION, ResourceLocation.withDefaultNamespace("overworld"));
    public static final ResourceKey<Level> NETHER = ResourceKey.create(Registries.DIMENSION, ResourceLocation.withDefaultNamespace("the_nether"));
    public static final ResourceKey<Level> END = ResourceKey.create(Registries.DIMENSION, ResourceLocation.withDefaultNamespace("the_end"));
    public final boolean isClientSide;
    private final ResourceKey<Level> dimension;
    private RegistryAccess horizonRegistryAccess = RegistryAccess.EMPTY;
    private Holder<DimensionType> horizonDimensionType = new Holder.Reference<>(new DimensionType());
    private static final BiomeManager HORIZON_BIOME_MANAGER = new BiomeManager(null, 0L);
    protected BiomeManager biomeManager;
    private long horizonBiomeZoomSeed;
    private boolean horizonZoomFed;
    public long horizonGameTime, horizonDayTime;
    protected WritableLevelData levelData;

    protected Level(ResourceKey<Level> dimension, boolean clientSide) {
        this.dimension = dimension != null ? dimension : OVERWORLD;
        this.isClientSide = clientSide;
        this.levelData = new ClientLevel.ClientLevelData(Difficulty.NORMAL, false, false);
        this.horizonBiomeZoomSeed = 0L;
        this.biomeManager = this.horizon$newBiomeManager(0L);
        this.horizonZoomFed = false;
    }

    protected Level(WritableLevelData data, ResourceKey<Level> dimension, RegistryAccess registryAccess, Holder<DimensionType> dimensionType,
                    boolean clientSide, boolean isDebug, long seed, int maxBuildHeight) {
        this.dimension = dimension != null ? dimension : OVERWORLD;
        this.isClientSide = clientSide;
        this.levelData = data != null ? data : new ClientLevel.ClientLevelData(Difficulty.NORMAL, false, false);
        this.horizonRegistryAccess = registryAccess != null ? registryAccess : RegistryAccess.EMPTY;
        this.horizonDimensionType = dimensionType != null ? dimensionType : new Holder.Reference<>(new DimensionType());
        this.horizonBiomeZoomSeed = seed;
        this.biomeManager = this.horizon$newBiomeManager(seed);
        this.horizonZoomFed = seed != 0L;
    }

    private BiomeManager horizon$newBiomeManager(long seed) {
        return new BiomeManager((quartX, quartY, quartZ) -> this.getNoiseBiome(quartX, quartY, quartZ), seed);
    }

    /** Horizon: installs the vanilla biome zoom seed (already obfuscated) and enables zoomed lookups. */
    public void horizon$setBiomeZoomSeed(long seed) {
        this.horizonBiomeZoomSeed = seed;
        this.biomeManager = this.horizon$newBiomeManager(seed);
        this.horizonZoomFed = true;
    }

    /** Horizon: whether {@link #horizon$setBiomeZoomSeed(long)} (or a non-zero constructor seed) was fed. */
    public boolean horizon$zoomFed() {
        return this.horizonZoomFed;
    }

    /** Horizon: the biome zoom seed currently installed (0 until fed). */
    public long horizon$zoomSeed() {
        return this.horizonBiomeZoomSeed;
    }

    public Level() {
        this(OVERWORLD, true);
    }

    public ResourceKey<Level> dimension() { return this.dimension; }
    public boolean isClientSide() { return this.isClientSide; }
    public RegistryAccess registryAccess() { return this.horizonRegistryAccess; }
    public Holder<DimensionType> dimensionTypeRegistration() { return this.horizonDimensionType; }
    public DimensionType dimensionType() { return this.horizonDimensionType != null ? this.horizonDimensionType.value() : null; }
    public LevelData getLevelData() {
        if (this.levelData == null) {
            this.levelData = new ClientLevel.ClientLevelData(Difficulty.NORMAL, false, false);
        }
        return this.levelData;
    }
    public long getGameTime() { return this.horizonGameTime; }
    public long getDayTime() { return this.horizonDayTime; }
    public int getSeaLevel() { return 63; }

    // ---- chunk source ----

    public ChunkSource getChunkSource() { return null; }

    public LevelChunk getChunk(int chunkX, int chunkZ) {
        ChunkAccess chunk = this.getChunk(chunkX, chunkZ, ChunkStatus.FULL, true);
        return chunk instanceof LevelChunk levelChunk ? levelChunk : null;
    }

    public ChunkAccess getChunk(int chunkX, int chunkZ, ChunkStatus status, boolean load) {
        ChunkSource source = this.getChunkSource();
        return source != null ? source.getChunk(chunkX, chunkZ, status, load) : null;
    }

    public LevelChunk getChunkAt(BlockPos pos) {
        return this.getChunk(pos.getX() >> 4, pos.getZ() >> 4);
    }

    public ChunkAccess getChunk(BlockPos pos) {
        return this.getChunk(pos.getX() >> 4, pos.getZ() >> 4, ChunkStatus.FULL, true);
    }

    public boolean hasChunk(int chunkX, int chunkZ) {
        ChunkSource source = this.getChunkSource();
        if (source != null && source.hasChunk(chunkX, chunkZ)) return true;
        return this.getChunk(chunkX, chunkZ, ChunkStatus.FULL, false) != null;
    }

    public boolean hasChunkAt(BlockPos pos) {
        return this.hasChunk(pos.getX() >> 4, pos.getZ() >> 4);
    }

    public boolean hasChunkAt(int chunkX, int chunkZ) {
        return this.hasChunk(chunkX, chunkZ);
    }

    // ---- blocks / fluids / heights ----

    public BlockState getBlockState(BlockPos pos) {
        if (pos == null || this.isOutsideBuildHeight(pos)) return HorizonBlocks.airState();
        ChunkAccess chunk = this.getChunk(pos.getX() >> 4, pos.getZ() >> 4, ChunkStatus.FULL, false);
        if (chunk == null) return HorizonBlocks.airState();
        BlockState state = chunk.getBlockState(pos);
        return state != null ? state : HorizonBlocks.airState();
    }

    public FluidState getFluidState(BlockPos pos) {
        if (pos == null || this.isOutsideBuildHeight(pos)) return HorizonBlocks.airState().getFluidState();
        ChunkAccess chunk = this.getChunk(pos.getX() >> 4, pos.getZ() >> 4, ChunkStatus.FULL, false);
        if (chunk != null) {
            FluidState state = chunk.getFluidState(pos);
            if (state != null) return state;
        }
        return this.getBlockState(pos).getFluidState();
    }

    public int getHeight(Heightmap.Types type, int x, int z) {
        ChunkAccess chunk = this.getChunk(x >> 4, z >> 4, ChunkStatus.FULL, false);
        return chunk != null ? chunk.getHeight(type, x & 15, z & 15) : this.getMinY();
    }

    public int getHeight(Heightmap.Types type, BlockPos pos) {
        return this.getHeight(type, pos.getX(), pos.getZ());
    }

    @Override
    public int getMinY() { return HorizonWorld.minYOr(-64); }
    @Override
    public int getHeight() { return HorizonWorld.heightOr(384); }
    @Override
    public int getMaxY() { return HorizonWorld.maxYOr(320); }

    // ---- light ----

    public LevelLightEngine getLightEngine() {
        ChunkSource source = this.getChunkSource();
        if (source == null) return LevelLightEngine.EMPTY;
        LevelLightEngine engine = source.getLightEngine();
        return engine != null ? engine : LevelLightEngine.EMPTY;
    }

    public int getBrightness(LightLayer layer, BlockPos pos) {
        if (layer == null || pos == null) return 0;
        LevelLightEngine engine = this.getLightEngine();
        if (engine == null) return 0;
        LayerLightEventListener listener = engine.getLayerListener(layer);
        return listener != null ? listener.getLightValue(pos) : 0;
    }

    public int getRawBrightness(BlockPos pos, int skyDarken) {
        if (pos == null) return 0;
        LevelLightEngine engine = this.getLightEngine();
        if (engine == null) return 0;
        return engine.getRawBrightness(pos, skyDarken);
    }

    public boolean canSeeSky(BlockPos pos) {
        return this.getBrightness(LightLayer.SKY, pos) >= 15;
    }

    public int getSkyDarken() {
        DimensionType type = this.dimensionType();
        if (type != null && !type.hasSkyLight()) return 0;
        double d = Mth.frac((double) this.getDayTime() / 24000.0 - 0.25);
        double e = 0.5 - Math.cos(d * Math.PI) / 2.0;
        float timeOfDay = (float) ((d * 2.0 + e) / 3.0);
        float cosine = Mth.cos(timeOfDay * 6.2831855F);
        double brightness = 0.5 + 2.0 * Mth.clamp((double) cosine, -0.25, 0.25);
        return (int) ((1.0 - brightness) * 11.0);
    }

    public int getMaxLocalRawBrightness(BlockPos pos) {
        return this.getMaxLocalRawBrightness(pos, this.getSkyDarken());
    }

    public int getMaxLocalRawBrightness(BlockPos pos, int skyDarken) {
        if (pos == null) return 0;
        if (pos.getX() < -30000000 || pos.getZ() < -30000000 || pos.getX() >= 30000000 || pos.getZ() >= 30000000) {
            return 15;
        }
        return this.getRawBrightness(pos, skyDarken);
    }

    // ---- biomes ----

    public Holder<Biome> getBiome(BlockPos pos) {
        if (pos == null) return HorizonBiomes.empty();
        if (this.horizonZoomFed && this.biomeManager != null) {
            try {
                Holder<Biome> holder = this.biomeManager.getBiome(pos);
                if (holder != null) return holder;
            } catch (Throwable ignored) {
                // fall back to the direct lookup
            }
        }
        return this.getNoiseBiome(pos.getX() >> 2, pos.getY() >> 2, pos.getZ() >> 2);
    }

    public Holder<Biome> getNoiseBiome(int quartX, int quartY, int quartZ) {
        return this.getUncachedNoiseBiome(quartX, quartY, quartZ);
    }

    public Holder<Biome> getUncachedNoiseBiome(int quartX, int quartY, int quartZ) {
        return HorizonBiomes.empty();
    }

    public BiomeManager getBiomeManager() {
        return this.biomeManager != null ? this.biomeManager : HORIZON_BIOME_MANAGER;
    }

    /** Vanilla default block tint: the biome at {@code pos} resolved through {@code colorResolver}. */
    public int getBlockTint(BlockPos pos, ColorResolver colorResolver) {
        if (pos == null || colorResolver == null) return 0xFFFFFF;
        try {
            Holder<Biome> holder = this.getBiome(pos);
            Biome biome = holder != null ? holder.value() : null;
            if (biome == null) return 0xFFFFFF;
            return colorResolver.getColor(biome, pos.getX(), pos.getZ()) & 0xFFFFFF;
        } catch (Throwable ignored) {
            return 0xFFFFFF;
        }
    }

    // ---- entities ----

    @Override
    public List<Entity> getEntities(Entity except, AABB area, Predicate<? super Entity> filter) {
        return List.of();
    }

    @Override
    public <T extends Entity> List<T> getEntities(EntityTypeTest<Entity, T> test, AABB area, Predicate<? super T> filter) {
        return List.of();
    }

    @Override
    public List<? extends Player> players() {
        return List.of();
    }

    public Iterable<Entity> getAllEntities() {
        return List.of();
    }

    public Iterable<Entity> entitiesForRendering() {
        return List.of();
    }

    public Entity getEntity(int id) {
        return null;
    }

    public Entity getEntity(UUID uuid) {
        return null;
    }

    public int getEntityCount() {
        return 0;
    }

    @SuppressWarnings("rawtypes")
    protected LevelEntityGetter getEntities() {
        return null;
    }

    // ---- block entities ----

    public BlockEntity getBlockEntity(BlockPos pos) {
        if (pos == null || this.isOutsideBuildHeight(pos)) return null;
        LevelChunk chunk = this.getChunkAt(pos);
        return chunk != null ? chunk.getBlockEntity(pos) : null;
    }

    @SuppressWarnings("unchecked")
    public <T extends BlockEntity> Optional<T> getBlockEntity(BlockPos pos, BlockEntityType<T> type) {
        BlockEntity entity = this.getBlockEntity(pos);
        return entity != null && (type == null || entity.getType() == type)
            ? Optional.of((T) entity) : Optional.empty();
    }

    public void setBlockEntity(BlockEntity blockEntity) {
        if (blockEntity == null) return;
        BlockPos pos = blockEntity.getBlockPos();
        if (pos == null || this.isOutsideBuildHeight(pos)) return;
        LevelChunk chunk = this.getChunkAt(pos);
        if (chunk != null) chunk.setBlockEntity(blockEntity);
    }

    public void removeBlockEntity(BlockPos pos) {
        if (pos == null || this.isOutsideBuildHeight(pos)) return;
        LevelChunk chunk = this.getChunkAt(pos);
        if (chunk != null) chunk.removeBlockEntity(pos);
    }

    public int blockEntityCount() {
        return 0;
    }

    public List<BlockEntityType<?>> getBlockEntityTypes() {
        return List.of();
    }

    public float getShade(Direction direction, boolean shade) {
        return 1.0F;
    }

    public String gatherChunkSourceStats() {
        ChunkSource source = this.getChunkSource();
        String stats = source != null ? source.gatherStats() : null;
        return stats != null ? stats : "Horizon";
    }
}
