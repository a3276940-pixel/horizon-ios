package net.minecraft.world.level.block.entity;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE BeaconBlockEntity: the block entity exists; its beam/effect data is not carried yet. */
public class BeaconBlockEntity extends BlockEntity {
    /**
     * Vanilla's effect-tier table. The snapshot carries no beacon effects, so an empty table keeps
     * MaLiLib's NBT effect lookup safe (it returns no effects instead of NPEing on a null list).
     */
    public static final List<List<Holder<MobEffect>>> BEACON_EFFECTS = List.of();
    private List<BeaconBeamOwner.Section> checkingBeamSections = new ArrayList<>();
    int levels;
    Holder<MobEffect> primaryPower;
    Holder<MobEffect> secondaryPower;

    public BeaconBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected BeaconBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected BeaconBlockEntity() { super(); }

    /** MiniHUD's beacon-range overlay injects at updateBase and after the levels field store. */
    public static void tick(Level level, BlockPos pos, BlockState state, BeaconBlockEntity beacon) {
        int x = pos.getX();
        int y = pos.getY();
        int z = pos.getZ();
        if (level == null || beacon == null) {
            return;
        }
        int previousLevel = beacon.levels;
        beacon.levels = updateBase(level, x, y, z);
        if (previousLevel < 0) {
            beacon.levels = Math.max(beacon.levels, 0);
        }
    }

    private static int updateBase(Level level, int x, int y, int z) {
        return 0;
    }
}
