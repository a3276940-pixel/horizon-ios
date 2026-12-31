package net.minecraft.network.protocol.game;

import net.minecraft.network.chat.Component;

/** FACADE ClientboundSystemChatPacket: MiniHUD's chat mixin reads content()/overlay(). */
public record ClientboundSystemChatPacket(Component content, boolean overlay) {}
