package net.minecraft.world.level;

import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE Level: dimension, time and block queries answered by Horizon's world. */
public abstract class Level {
    public static final ResourceKey<Level> OVERWORLD = ResourceKey.create(Registries.DIMENSION, ResourceLocation.withDefaultNamespace("overworld"));
    public static final ResourceKey<Level> NETHER = ResourceKey.create(Registries.DIMENSION, ResourceLocation.withDefaultNamespace("the_nether"));
    public static final ResourceKey<Level> END = ResourceKey.create(Registries.DIMENSION, ResourceLocation.withDefaultNamespace("the_end"));
    public final boolean isClientSide;
    private final ResourceKey<Level> dimension;
    public long horizonGameTime, horizonDayTime;

    protected Level(ResourceKey<Level> dimension, boolean clientSide) { this.dimension = dimension; this.isClientSide = clientSide; }
    public Level() { this(OVERWORLD, true); }

    public ResourceKey<Level> dimension() { return this.dimension; }
    public boolean isClientSide() { return this.isClientSide; }
    public long getGameTime() { return this.horizonGameTime; }
    public long getDayTime() { return this.horizonDayTime; }
    /** Horizon world queries (JNI in the real host). */
    public boolean hasChunkAt(BlockPos pos) { return true; }
    public BlockState getBlockState(BlockPos pos) { return dev.horizon.facade.Miss.blockState(pos); }
}
