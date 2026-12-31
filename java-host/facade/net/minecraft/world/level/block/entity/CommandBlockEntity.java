package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.level.BaseCommandBlock;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE CommandBlockEntity: command, automatic and powered flags from the snapshot payload. */
public class CommandBlockEntity extends BlockEntity {
    private final BaseCommandBlock commandBlock = new BaseCommandBlock();
    private boolean powered;
    private boolean automatic;
    private boolean conditionMet;

    public CommandBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected CommandBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected CommandBlockEntity() { super(); }

    public BaseCommandBlock getCommandBlock() { return this.commandBlock; }
    public boolean isPowered() { return this.powered; }
    public void setPowered(boolean powered) { this.powered = powered; }
    public boolean isAutomatic() { return this.automatic; }
    public void setAutomatic(boolean automatic) { this.automatic = automatic; }
    public boolean wasConditionMet() { return this.conditionMet; }
    public boolean markConditionMet() { return this.conditionMet = true; }

    public void horizon$configure(String command, boolean auto, boolean powered) {
        this.commandBlock.setCommand(command);
        this.automatic = auto;
        this.powered = powered;
    }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null) return;
        if (tag.contains("Command")) this.commandBlock.setCommand(tag.getStringOr("Command", ""));
        if (tag.contains("SuccessCount")) this.commandBlock.setSuccessCount(tag.getIntOr("SuccessCount", 0));
        if (tag.contains("CustomName")) this.commandBlock.setCustomName(HorizonNbt.parseCustomName(tag.get("CustomName")));
        if (tag.contains("TrackOutput")) this.commandBlock.setTrackOutput(tag.getBooleanOr("TrackOutput", true));
        if (tag.contains("LastOutput")) this.commandBlock.setLastOutput(HorizonNbt.parseCustomName(tag.get("LastOutput")));
        if (tag.contains("powered")) this.powered = tag.getBooleanOr("powered", false);
        if (tag.contains("conditionMet")) this.conditionMet = tag.getBooleanOr("conditionMet", false);
        if (tag.contains("auto")) this.automatic = tag.getBooleanOr("auto", false);
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        BaseCommandBlock command = this.commandBlock;
        tag.putString("Command", command.getCommand() != null ? command.getCommand() : "");
        tag.putInt("SuccessCount", command.getSuccessCount());
        if (command.getCustomName() != null) HorizonNbt.putComponent(tag, "CustomName", command.getCustomName());
        tag.putBoolean("TrackOutput", command.isTrackOutput());
        if (command.isTrackOutput() && command.getLastOutput() != null) {
            HorizonNbt.putComponent(tag, "LastOutput", command.getLastOutput());
        }
        tag.putBoolean("powered", this.powered);
        tag.putBoolean("conditionMet", this.conditionMet);
        tag.putBoolean("auto", this.automatic);
    }
}
