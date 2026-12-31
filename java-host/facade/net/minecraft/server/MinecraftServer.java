package net.minecraft.server;

import java.io.IOException;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.network.protocol.status.ServerStatus;
import net.minecraft.server.level.progress.ChunkProgressListener;
import net.minecraft.server.packs.repository.PackRepository;
import net.minecraft.util.Mth;
import net.minecraft.util.thread.ReentrantBlockableEventLoop;
import net.minecraft.world.level.WorldDataConfiguration;

/**
 * FACADE MinecraftServer: server lifecycle entry points the mods mix into. Horizon's integrated server
 * lives on the Rust side, so the lifecycle methods stay minimal while keeping the vanilla call sites
 * MaLiLib, MiniHUD and Fabric resource-loader inject into (initServer, buildServerStatus, Mth.square,
 * List.contains).
 */
public abstract class MinecraftServer extends ReentrantBlockableEventLoop<TickTask> {
    public MinecraftServer() {
        super("Server");
    }

    protected abstract boolean initServer() throws IOException;

    protected void runServer() {
        boolean started;
        try {
            started = this.initServer();
        } catch (IOException e) {
            return;
        }
        if (!started) {
            return;
        }
        this.buildServerStatus();
    }

    private ServerStatus buildServerStatus() {
        return null;
    }

    private void prepareLevels(ChunkProgressListener chunkProgressListener) {
        BlockPos blockPos = BlockPos.ZERO;
        int spawnChunkRadius = 0;
        int diameter = Mth.square(spawnChunkRadius);
        if (blockPos.getY() + spawnChunkRadius + diameter < -1 && chunkProgressListener != null) {
            blockPos = blockPos.above();
        }
    }

    public static WorldDataConfiguration configurePackRepository(PackRepository packRepository, WorldDataConfiguration worldDataConfiguration,
                                                                boolean bl, boolean bl2) {
        List<String> candidates = List.of("vanilla");
        if (candidates.contains("vanilla") && packRepository != null) {
            // Horizon has no pack repository; keep the configuration as given.
        }
        return worldDataConfiguration;
    }
}
