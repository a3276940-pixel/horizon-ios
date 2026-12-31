package net.minecraft.client.multiplayer;

import dev.horizon.facade.HorizonBiomes;
import dev.horizon.facade.HorizonWorld;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.function.Predicate;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.LevelRenderer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.Direction;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.Difficulty;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.ColorResolver;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.LightLayer;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.BlockEntityType;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.dimension.DimensionType;
import net.minecraft.world.level.entity.EntityTypeTest;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.storage.WritableLevelData;
import net.minecraft.world.phys.AABB;

/** FACADE ClientLevel: Horizon creates one per joined dimension and keeps time/spawn/entities current. */
public class ClientLevel extends Level {
    private final ClientPacketListener connection;
    private final ClientChunkCache chunkSource;
    private final int seaLevel;
    public BlockPos horizonSpawn = BlockPos.ZERO;
    public int horizonEntityCount;
    private final Map<ColorResolver, Map<Long, Integer>> horizon$tintCache = new IdentityHashMap<>();
    private int horizon$tintRadius = -1;

    public ClientLevel(ClientPacketListener connection, ClientLevel.ClientLevelData data, ResourceKey<Level> dimension, Holder<DimensionType> type,
                       int viewDistance, int simulationDistance, LevelRenderer renderer, boolean debug, long biomeZoomSeed, int seaLevel) {
        super(data != null ? data : new ClientLevelData(Difficulty.NORMAL, false, false),
              dimension != null ? dimension : Level.OVERWORLD,
              RegistryAccess.EMPTY,
              type != null ? type : new Holder.Reference<>(new DimensionType()),
              true, debug, biomeZoomSeed, seaLevel);
        this.connection = connection;
        this.seaLevel = seaLevel;
        this.chunkSource = new ClientChunkCache(this, viewDistance);
    }

    public ClientChunkCache getChunkSource() {
        return this.chunkSource;
    }

    @Override
    public ClientLevelData getLevelData() {
        return (ClientLevelData) super.getLevelData();
    }

    public BlockPos horizonSpawnPos() { return this.horizonSpawn; }

    @Override
    public int getSeaLevel() {
        return this.seaLevel;
    }

    // ---- snapshot world queries (exactly the values HorizonWorld carried before the Level refactor) ----

    @Override
    public boolean hasChunkAt(BlockPos pos) {
        return HorizonWorld.hasChunkAtBlock(pos.getX(), pos.getZ());
    }

    @Override
    public boolean hasChunkAt(int chunkX, int chunkZ) {
        return HorizonWorld.hasChunkAtChunk(chunkX, chunkZ);
    }

    @Override
    public boolean hasChunk(int chunkX, int chunkZ) {
        return HorizonWorld.hasChunkAtChunk(chunkX, chunkZ);
    }

    @Override
    public BlockState getBlockState(BlockPos pos) {
        return HorizonWorld.getBlockState(pos);
    }

    @Override
    public FluidState getFluidState(BlockPos pos) {
        return HorizonWorld.getFluidState(pos);
    }

    @Override
    public int getHeight(Heightmap.Types type, int x, int z) {
        return HorizonWorld.getHeight(type, x, z);
    }

    @Override
    public int getMinY() {
        return HorizonWorld.minYOr(-64);
    }

    @Override
    public int getHeight() {
        return HorizonWorld.heightOr(384);
    }

    @Override
    public int getMaxY() {
        return HorizonWorld.maxYOr(320);
    }

    @Override
    public int getBrightness(LightLayer layer, BlockPos pos) {
        return HorizonWorld.getBrightness(layer, pos);
    }

    @Override
    public int getRawBrightness(BlockPos pos, int skyDarken) {
        return HorizonWorld.getRawBrightness(pos, skyDarken);
    }

    @Override
    public boolean canSeeSky(BlockPos pos) {
        return HorizonWorld.canSeeSky(pos);
    }

    @Override
    public Holder<Biome> getBiome(BlockPos pos) {
        if (pos == null) return HorizonBiomes.empty();
        if (this.horizon$zoomFed() && this.biomeManager != null) {
            try {
                Holder<Biome> holder = this.biomeManager.getBiome(pos);
                if (holder != null) return holder;
            } catch (Throwable ignored) {
                // fall through to the snapshot lookup
            }
        }
        return HorizonWorld.getBiome(pos);
    }

    /**
     * Vanilla {@code ClientLevel.calculateBlockTint}: at radius 0 the single biome's colour, otherwise
     * the average of the {@code (2r+1)^2} biome colours around {@code pos} at its Y, with integer
     * channel sums and truncation. Results are cached per resolver and position/radius until tint
     * caches are cleared (zoom seed change, level change or an explicit {@link #clearTintCaches()}).
     */
    @Override
    public int getBlockTint(BlockPos pos, ColorResolver colorResolver) {
        if (pos == null || colorResolver == null) return 0xFFFFFF;
        int radius = 0;
        try {
            Minecraft minecraft = Minecraft.getInstance();
            if (minecraft != null && minecraft.options != null && minecraft.options.biomeBlendRadius() != null) {
                Integer value = minecraft.options.biomeBlendRadius().get();
                if (value != null) radius = Math.max(0, Math.min(7, value));
            }
        } catch (Throwable ignored) {
            radius = 0;
        }
        synchronized (this.horizon$tintCache) {
            if (radius != this.horizon$tintRadius) {
                this.horizon$tintCache.clear();
                this.horizon$tintRadius = radius;
            }
            Map<Long, Integer> cache = this.horizon$tintCache.get(colorResolver);
            if (cache == null) {
                cache = new HashMap<>();
                this.horizon$tintCache.put(colorResolver, cache);
            }
            long key = pos.asLong();
            Integer cached = cache.get(key);
            if (cached != null) return cached;
            int color = this.calculateBlockTint(pos, colorResolver, radius);
            if (cache.size() >= 4096) cache.clear();
            cache.put(key, color);
            return color;
        }
    }

    private int calculateBlockTint(BlockPos pos, ColorResolver resolver, int radius) {
        if (radius <= 0) {
            try {
                Holder<Biome> holder = this.getBiome(pos);
                Biome biome = holder != null ? holder.value() : null;
                if (biome == null) return 0xFFFFFF;
                return resolver.getColor(biome, pos.getX(), pos.getZ()) & 0xFFFFFF;
            } catch (Throwable ignored) {
                return 0xFFFFFF;
            }
        }
        int area = (radius * 2 + 1) * (radius * 2 + 1);
        int red = 0;
        int green = 0;
        int blue = 0;
        int y = pos.getY();
        for (int dx = -radius; dx <= radius; dx++) {
            for (int dz = -radius; dz <= radius; dz++) {
                BlockPos sample = new BlockPos(pos.getX() + dx, y, pos.getZ() + dz);
                int color = 0xFFFFFF;
                try {
                    Holder<Biome> holder = this.getBiome(sample);
                    Biome biome = holder != null ? holder.value() : null;
                    if (biome != null) color = resolver.getColor(biome, sample.getX(), sample.getZ());
                } catch (Throwable ignored) {
                    color = 0xFFFFFF;
                }
                red += (color >> 16) & 0xFF;
                green += (color >> 8) & 0xFF;
                blue += color & 0xFF;
            }
        }
        return ((red / area) & 0xFF) << 16 | ((green / area) & 0xFF) << 8 | (blue / area) & 0xFF;
    }

    /** Horizon: drops all cached block-tint results. */
    public void clearTintCaches() {
        synchronized (this.horizon$tintCache) {
            this.horizon$tintCache.clear();
            this.horizon$tintRadius = -1;
        }
    }

    @Override
    public void horizon$setBiomeZoomSeed(long seed) {
        super.horizon$setBiomeZoomSeed(seed);
        this.clearTintCaches();
    }

    @Override
    public float getShade(Direction direction, boolean shade) {
        if (!shade) return 1.0F;
        boolean constantAmbientLight = Level.NETHER.equals(this.dimension());
        if (direction == null) return 1.0F;
        return switch (direction) {
            case DOWN -> constantAmbientLight ? 0.9F : 0.5F;
            case UP -> constantAmbientLight ? 0.9F : 1.0F;
            case NORTH, SOUTH -> 0.8F;
            case WEST, EAST -> 0.6F;
        };
    }

    @Override
    public Holder<Biome> getNoiseBiome(int quartX, int quartY, int quartZ) {
        return HorizonWorld.getNoiseBiome(quartX, quartY, quartZ);
    }

    @Override
    public Holder<Biome> getUncachedNoiseBiome(int quartX, int quartY, int quartZ) {
        return HorizonWorld.getNoiseBiome(quartX, quartY, quartZ);
    }

    @Override
    public List<Entity> getEntities(Entity except, AABB area, Predicate<? super Entity> filter) {
        return HorizonWorld.getEntities(except, area, filter);
    }

    @Override
    public <T extends Entity> List<T> getEntities(EntityTypeTest<Entity, T> test, AABB area, Predicate<? super T> filter) {
        return HorizonWorld.getEntities(test, area, filter);
    }

    @Override
    public List<? extends Player> players() {
        return HorizonWorld.players();
    }

    @Override
    public Iterable<Entity> getAllEntities() {
        return HorizonWorld.allEntities();
    }

    @Override
    public Iterable<Entity> entitiesForRendering() {
        return HorizonWorld.hasSnapshot() ? HorizonWorld.allEntities() : List.of();
    }

    @Override
    public Entity getEntity(int id) {
        return HorizonWorld.getEntity(id);
    }

    @Override
    public Entity getEntity(UUID uuid) {
        return HorizonWorld.getEntity(uuid);
    }

    @Override
    public int getEntityCount() {
        return HorizonWorld.hasSnapshot() ? HorizonWorld.entityCount() : this.horizonEntityCount;
    }

    @Override
    public BlockEntity getBlockEntity(BlockPos pos) {
        return HorizonWorld.getBlockEntity(pos);
    }

    @Override
    @SuppressWarnings("unchecked")
    public <T extends BlockEntity> Optional<T> getBlockEntity(BlockPos pos, BlockEntityType<T> type) {
        BlockEntity entity = this.getBlockEntity(pos);
        return entity != null && (type == null || entity.getType() == type)
            ? Optional.of((T) entity) : Optional.empty();
    }

    @Override
    public int blockEntityCount() {
        return HorizonWorld.blockEntityCount();
    }

    @Override
    public List<BlockEntityType<?>> getBlockEntityTypes() {
        return HorizonWorld.blockEntityTypes();
    }

    /** TweakerMore's barrierParticleAlwaysVisible wraps the ItemStack.getItem call to treat the held item as a barrier. */
    public Block getMarkerParticleTarget() {
        Minecraft mc = Minecraft.getInstance();
        if (mc == null || mc.player == null) return null;
        ItemStack stack = mc.player.getMainHandItem();
        if (stack == null) return null;
        Item item = stack.getItem();
        if (item instanceof BlockItem blockItem) {
            return blockItem.getBlock();
        }
        return null;
    }

    public void setTimeFromServer(long gameTime, long dayTime, boolean tickDayTime) {
        this.horizonGameTime = gameTime;
        this.horizonDayTime = dayTime;
        try {
            ClientLevelData data = this.getLevelData();
            if (data != null) {
                data.setGameTime(gameTime);
                data.setDayTime(dayTime);
            }
        } catch (Throwable ignored) {
        }
    }

    public void tickNonPassenger(Entity entity) {
        if (entity == null) return;
    }

    public void setSectionDirtyWithNeighbors(int sectionX, int sectionY, int sectionZ) {
    }

    public void setBlocksDirty(BlockPos pos, BlockState oldState, BlockState newState) {
    }

    public void sendBlockUpdated(BlockPos pos, BlockState oldState, BlockState newState, int flags) {
    }

    /** Litematica's MixinClientWorld injects at HEAD (vanilla handleBlockUpdate path). */
    public void setServerVerifiedBlockState(BlockPos pos, BlockState state, int flags) {
        if (pos == null) return;
    }

    @Override
    public String gatherChunkSourceStats() {
        return "Client Chunk Cache: (Horizon)";
    }

    public static class ClientLevelData implements WritableLevelData {
        private final boolean hardcore;
        private final boolean isFlat;
        private BlockPos spawnPos = BlockPos.ZERO;
        private float spawnAngle;
        private long gameTime;
        private long dayTime;
        private boolean raining;
        private Difficulty difficulty;
        private boolean difficultyLocked;

        public ClientLevelData() {
            this(Difficulty.NORMAL, false, false);
        }

        public ClientLevelData(Difficulty difficulty, boolean hardcore, boolean isFlat) {
            this.difficulty = difficulty != null ? difficulty : Difficulty.NORMAL;
            this.hardcore = hardcore;
            this.isFlat = isFlat;
        }

        @Override
        public BlockPos getSpawnPos() {
            return this.spawnPos;
        }

        @Override
        public float getSpawnAngle() {
            return this.spawnAngle;
        }

        @Override
        public long getGameTime() {
            return this.gameTime;
        }

        @Override
        public long getDayTime() {
            return this.dayTime;
        }

        public void setGameTime(long gameTime) {
            this.gameTime = gameTime;
        }

        public void setDayTime(long dayTime) {
            this.dayTime = dayTime;
        }

        @Override
        public void setSpawn(BlockPos pos, float angle) {
            this.spawnPos = pos != null ? pos.immutable() : BlockPos.ZERO;
            this.spawnAngle = angle;
        }

        @Override
        public boolean isThundering() {
            return false;
        }

        @Override
        public boolean isRaining() {
            return this.raining;
        }

        @Override
        public void setRaining(boolean raining) {
            this.raining = raining;
        }

        @Override
        public boolean isHardcore() {
            return this.hardcore;
        }

        @Override
        public Difficulty getDifficulty() {
            return this.difficulty;
        }

        @Override
        public boolean isDifficultyLocked() {
            return this.difficultyLocked;
        }

        public void setDifficulty(Difficulty difficulty) {
            this.difficulty = difficulty;
        }

        public void setDifficultyLocked(boolean locked) {
            this.difficultyLocked = locked;
        }

        public double getHorizonHeight(net.minecraft.world.level.LevelHeightAccessor accessor) {
            return this.isFlat && accessor != null ? accessor.getMinY() : 63.0;
        }

        public float getClearColorScale() {
            return this.isFlat ? 1.0F : 0.03125F;
        }
    }
}
