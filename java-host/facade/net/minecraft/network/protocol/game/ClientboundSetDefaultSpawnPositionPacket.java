package net.minecraft.network.protocol.game;

import net.minecraft.core.BlockPos;

/** FACADE ClientboundSetDefaultSpawnPositionPacket: MiniHUD's spawn mixin reads getPos()/getAngle(). */
public class ClientboundSetDefaultSpawnPositionPacket {
    private final BlockPos pos;
    private final float angle;

    public ClientboundSetDefaultSpawnPositionPacket(BlockPos pos, float angle) {
        this.pos = pos;
        this.angle = angle;
    }

    public BlockPos getPos() { return this.pos; }
    public float getAngle() { return this.angle; }
}
