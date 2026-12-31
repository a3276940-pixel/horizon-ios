package net.minecraft.network.protocol.game;

import net.minecraft.network.chat.Component;

/** FACADE ClientboundTabListPacket: MiniHUD's tab list mixin reads header()/footer(). */
public record ClientboundTabListPacket(Component header, Component footer) {}
