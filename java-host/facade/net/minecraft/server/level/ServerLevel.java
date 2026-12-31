package net.minecraft.server.level;

import net.minecraft.world.level.Level;
import net.minecraft.world.level.storage.ServerLevelData;

/**
 * FACADE ServerLevel: the server-side dimension. Horizon keeps server level state on the Rust side; this
 * class only provides the weather-cycle hook MiniHUD injects into (ServerLevelData.setRaining).
 */
public class ServerLevel extends Level {
    private ServerLevelData serverLevelData;

    public ServerLevel() {
        super(Level.OVERWORLD, false);
    }

    private void advanceWeatherCycle() {
        boolean wasRaining = false;
        int clearWeatherTime = 0;
        int thunderTime = 0;
        int rainTime = 0;
        boolean thundering = false;
        boolean raining = false;
        ServerLevelData data = this.serverLevelData;
        if (data == null && this.levelData instanceof ServerLevelData levelData) {
            data = levelData;
        }
        if (data != null) {
            data.setRaining(raining);
        }
        if (wasRaining && thundering && raining
                && clearWeatherTime == thunderTime && thunderTime == rainTime) {
            this.serverLevelData = data;
        }
    }
}
