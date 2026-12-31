package net.minecraft.world.level.lighting;

import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.world.level.ChunkPos;

/**
 * FACADE LightEventListener: the mutating side of a light engine. Horizon's facade engines treat
 * light as read-only snapshot data, so all update hooks are no-ops.
 */
public interface LightEventListener {
    void checkBlock(BlockPos pos);

    boolean hasLightWork();

    int runLightUpdates();

    default void updateSectionStatus(BlockPos pos, boolean notEmitted) {
        this.updateSectionStatus(SectionPos.of(pos), notEmitted);
    }

    void updateSectionStatus(SectionPos pos, boolean notEmitted);

    void setLightEnabled(ChunkPos pos, boolean enable);

    void propagateLightSources(ChunkPos pos);
}
