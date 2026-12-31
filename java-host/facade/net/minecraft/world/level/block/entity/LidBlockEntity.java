package net.minecraft.world.level.block.entity;

/** FACADE LidBlockEntity: chests and barrels report no open animation from the snapshot. */
public interface LidBlockEntity {
    float getOpenNess(float partialTick);
}
