package net.minecraft.world.level;

import net.minecraft.core.BlockPos;

/**
 * FACADE LevelHeightAccessor: vanilla's default build-height helpers. {@code WorldSchematic} and
 * {@code ChunkAccess} use these to map block Y to section indices and to bound their sections arrays.
 */
public interface LevelHeightAccessor {
    int getHeight();

    int getMinY();

    default int getMaxY() {
        return this.getMinY() + this.getHeight() - 1;
    }

    default int getSectionsCount() {
        return (this.getHeight() + 15) / 16;
    }

    default int getMinSectionY() {
        return this.getMinY() >> 4;
    }

    default int getMaxSectionY() {
        return (this.getMinY() >> 4) + this.getSectionsCount() - 1;
    }

    default boolean isInsideBuildHeight(int y) {
        return y >= this.getMinY() && y <= this.getMaxY();
    }

    default boolean isOutsideBuildHeight(BlockPos pos) {
        return pos == null || this.isOutsideBuildHeight(pos.getY());
    }

    default boolean isOutsideBuildHeight(int y) {
        return y < this.getMinY() || y > this.getMaxY();
    }

    default int getSectionIndex(int y) {
        return (y >> 4) - this.getMinSectionY();
    }

    default int getSectionIndexFromSectionY(int sectionY) {
        return sectionY - this.getMinSectionY();
    }

    default int getSectionYFromSectionIndex(int index) {
        return index + this.getMinSectionY();
    }

    static LevelHeightAccessor create(int minY, int height) {
        return new LevelHeightAccessor() {
            @Override public int getHeight() { return height; }
            @Override public int getMinY() { return minY; }
        };
    }
}
