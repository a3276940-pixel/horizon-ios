package net.minecraft.client;

import java.io.File;

/** FACADE Options: Horizon owns the real settings; mods read a few of them. */
public class Options {
    public boolean hideGui;
    public boolean advancedItemTooltips;
    public final KeyMapping keyAttack = new KeyMapping("key.attack", com.mojang.blaze3d.platform.InputConstants.Type.MOUSE, 0, "key.categories.gameplay");
    public final KeyMapping keyUse = new KeyMapping("key.use", com.mojang.blaze3d.platform.InputConstants.Type.MOUSE, 1, "key.categories.gameplay");
    public final KeyMapping keyPickItem = new KeyMapping("key.pickItem", com.mojang.blaze3d.platform.InputConstants.Type.MOUSE, 2, "key.categories.gameplay");
    public final KeyMapping keyDrop = new KeyMapping("key.drop", 81, "key.categories.inventory");
    private final OptionInstance<Boolean> discreteMouseScroll = new OptionInstance<>(false);
    private final OptionInstance<Double> mouseWheelSensitivity = new OptionInstance<>(1.0);
    private final OptionInstance<Integer> guiScale = new OptionInstance<>(2);
    private final OptionInstance<Integer> renderDistance = new OptionInstance<>(12);

    public Options(Minecraft mc, File dir) {}
    public void load() {}
    public OptionInstance<Boolean> discreteMouseScroll() { return discreteMouseScroll; }
    public OptionInstance<Double> mouseWheelSensitivity() { return mouseWheelSensitivity; }
    public OptionInstance<Integer> guiScale() { return guiScale; }
    public OptionInstance<Integer> renderDistance() { return renderDistance; }
    public int getEffectiveRenderDistance() { return renderDistance.get(); }
}
