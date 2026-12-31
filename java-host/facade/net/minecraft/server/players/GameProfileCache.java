package net.minecraft.server.players;

import java.io.File;

/** FACADE GameProfileCache: Minecraft.doWorldLoad toggles authentication lookups through it. */
public class GameProfileCache {
    private static boolean usesAuthentication;

    public GameProfileCache(com.mojang.authlib.GameProfileRepository profileRepository, File cacheFile) {
    }

    public static void setUsesAuthentication(boolean value) {
        usesAuthentication = value;
    }

    private static boolean usesAuthentication() {
        return usesAuthentication;
    }
}
