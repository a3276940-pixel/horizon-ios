package net.minecraft.network.protocol.game;

/** FACADE ClientboundSetTimePacket: MiniHUD's time mixin reads gameTime(). */
public record ClientboundSetTimePacket(long gameTime, long dayTime, boolean tickDayTime) {}
