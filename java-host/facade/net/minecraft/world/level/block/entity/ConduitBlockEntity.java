package net.minecraft.world.level.block.entity;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.state.BlockState;

/**
 * FACADE ConduitBlockEntity: block entity for the conduit snapshot entry. MiniHUD's conduit-range overlay
 * injects into clientTick after the updateHunting(ConduitBlockEntity, List) call.
 */
public class ConduitBlockEntity extends BlockEntity {
    private final List<BlockPos> effectBlocks = new ArrayList<>();

    public ConduitBlockEntity(BlockPos pos, BlockState state) {
        super(null, pos, state);
    }

    public ConduitBlockEntity() {
        super();
    }

    public static void clientTick(Level level, BlockPos pos, BlockState state, ConduitBlockEntity conduit) {
        if (conduit == null || conduit.effectBlocks == null) {
            return;
        }
        updateHunting(conduit, conduit.effectBlocks);
    }

    private static void updateHunting(ConduitBlockEntity conduit, List<BlockPos> effectBlocks) {
    }
}
