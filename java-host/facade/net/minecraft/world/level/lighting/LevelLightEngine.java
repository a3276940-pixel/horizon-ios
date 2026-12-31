package net.minecraft.world.level.lighting;

import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.LightLayer;
import net.minecraft.world.level.chunk.DataLayer;
import net.minecraft.world.level.chunk.LightChunkGetter;

/**
 * FACADE LevelLightEngine: a read-only light engine facade. The base engine answers zero light so
 * Litematica's WorldSchematic can construct its own LevelLightEngine/FakeLightingProvider; the client
 * level uses a subclass answering Horizon's snapshot light, and Litematica's FakeLightingView overrides
 * getLayerListener() for its flat fake-light mode.
 */
public class LevelLightEngine implements LightEventListener {
    public static final int LIGHT_SECTION_PADDING = 1;
    public static final LevelLightEngine EMPTY = new LevelLightEngine(null, true, true);

    protected final LevelHeightAccessor levelHeightAccessor;
    public LightEngine blockEngine;
    public LightEngine skyEngine;

    private final LightChunkGetter horizonGetter;
    private final boolean horizonHasSkyLight;
    private final boolean horizonHasBlockLight;
    private final LayerLightEventListener horizonBlockListener;
    private final LayerLightEventListener horizonSkyListener;

    public LevelLightEngine(LightChunkGetter getter, boolean hasSkyLight, boolean hasBlockLight) {
        this.horizonGetter = getter;
        this.horizonHasSkyLight = hasSkyLight;
        this.horizonHasBlockLight = hasBlockLight;
        BlockGetter level = getter != null ? getter.getLevel() : null;
        this.levelHeightAccessor = level != null ? level : LevelHeightAccessor.create(0, 0);
        this.horizonBlockListener = new HorizonLayerListener();
        this.horizonSkyListener = new HorizonLayerListener();
    }

    @Override
    public void checkBlock(BlockPos pos) {
    }

    @Override
    public boolean hasLightWork() {
        return false;
    }

    @Override
    public int runLightUpdates() {
        return 0;
    }

    @Override
    public void updateSectionStatus(SectionPos pos, boolean notEmitted) {
    }

    @Override
    public void setLightEnabled(ChunkPos pos, boolean enable) {
    }

    @Override
    public void propagateLightSources(ChunkPos pos) {
    }

    public LayerLightEventListener getLayerListener(LightLayer layer) {
        return layer == LightLayer.SKY ? this.horizonSkyListener : this.horizonBlockListener;
    }

    public String getDebugData(LightLayer layer, SectionPos pos) {
        return "";
    }

    public LayerLightSectionStorage.SectionType getDebugSectionType(LightLayer layer, SectionPos pos) {
        return LayerLightSectionStorage.SectionType.LIGHT_ONLY;
    }

    public void queueSectionData(LightLayer layer, SectionPos pos, DataLayer data) {
    }

    public void retainData(ChunkPos pos, boolean retain) {
    }

    public int getRawBrightness(BlockPos pos, int skyDarken) {
        if (pos == null) return 0;
        int sky = this.getLayerListener(LightLayer.SKY).getLightValue(pos) - skyDarken;
        int block = this.getLayerListener(LightLayer.BLOCK).getLightValue(pos);
        return Math.max(block, sky);
    }

    public boolean lightOnInColumn(long sectionPos) {
        return true;
    }

    public int getLightSectionCount() {
        return 0;
    }

    public int getMinLightSection() {
        return 0;
    }

    public int getMaxLightSection() {
        return 0;
    }

    public static final class HorizonLayerListener implements LayerLightEventListener {
        public HorizonLayerListener() {
        }

        @Override
        public DataLayer getDataLayerData(SectionPos pos) {
            return null;
        }

        @Override
        public int getLightValue(BlockPos pos) {
            return 0;
        }

        @Override
        public void checkBlock(BlockPos pos) {
        }

        @Override
        public boolean hasLightWork() {
            return false;
        }

        @Override
        public int runLightUpdates() {
            return 0;
        }

        @Override
        public void updateSectionStatus(SectionPos pos, boolean notEmitted) {
        }

        @Override
        public void setLightEnabled(ChunkPos pos, boolean enable) {
        }

        @Override
        public void propagateLightSources(ChunkPos pos) {
        }
    }
}
