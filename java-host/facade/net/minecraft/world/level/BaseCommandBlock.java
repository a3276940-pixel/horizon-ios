package net.minecraft.world.level;

import net.minecraft.network.chat.Component;

/** FACADE BaseCommandBlock: the command and flags of a command block from the snapshot payload. */
public class BaseCommandBlock {
    private String command = "";
    private int successCount;
    private boolean trackOutput = true;
    private boolean updateLastExecution = true;
    private Component lastOutput;
    private Component customName;

    public BaseCommandBlock() {}

    public int getSuccessCount() { return this.successCount; }
    public void setSuccessCount(int count) { this.successCount = count; }
    public Component getLastOutput() { return this.lastOutput; }
    public void setLastOutput(Component output) { this.lastOutput = output; }
    public void setCommand(String command) { this.command = command == null ? "" : command; }
    public String getCommand() { return this.command; }
    public boolean isTrackOutput() { return this.trackOutput; }
    public void setTrackOutput(boolean track) { this.trackOutput = track; }
    public Component getName() { return this.customName != null ? this.customName : Component.literal("@"); }
    public Component getCustomName() { return this.customName; }
    public void setCustomName(Component name) { this.customName = name; }
}
