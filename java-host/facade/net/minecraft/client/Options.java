package net.minecraft.client;

import java.io.File;
import java.util.ArrayList;
import java.util.List;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/** FACADE Options: Horizon owns the real settings; mods read a few of them. */
public class Options {
    static final Logger LOGGER = LoggerFactory.getLogger("Options");

    public boolean hideGui;
    public boolean advancedItemTooltips;
    public String languageCode = "en_us";
    public List<String> resourcePacks = new ArrayList<>();
    public final KeyMapping keyAttack = new KeyMapping("key.attack", com.mojang.blaze3d.platform.InputConstants.Type.MOUSE, 0, "key.categories.gameplay");
    public final KeyMapping keyUse = new KeyMapping("key.use", com.mojang.blaze3d.platform.InputConstants.Type.MOUSE, 1, "key.categories.gameplay");
    public final KeyMapping keyPickItem = new KeyMapping("key.pickItem", com.mojang.blaze3d.platform.InputConstants.Type.MOUSE, 2, "key.categories.gameplay");
    public final KeyMapping keyDrop = new KeyMapping("key.drop", 81, "key.categories.inventory");
    public final KeyMapping keyScreenshot = new KeyMapping("key.screenshot", 291, "key.categories.misc");
    public final KeyMapping keyChat = new KeyMapping("key.chat", 84, "key.categories.multiplayer");
    public final KeyMapping keyInventory = new KeyMapping("key.inventory", 69, "key.categories.inventory");
    public final KeyMapping keyCommand = new KeyMapping("key.command", 47, "key.categories.multiplayer");
    public final KeyMapping keyPlayerList = new KeyMapping("key.playerlist", 258, "key.categories.multiplayer");
    public final KeyMapping keyFullscreen = new KeyMapping("key.fullscreen", 300, "key.categories.misc");
    public final KeyMapping keyTogglePerspective = new KeyMapping("key.togglePerspective", 294, "key.categories.misc");
    public final KeyMapping keySmoothCamera = new KeyMapping("key.smoothCamera", 296, "key.categories.misc");
    public final KeyMapping keyAdvancements = new KeyMapping("key.advancements", 76, "key.categories.misc");
    public final KeyMapping keySwapOffhand = new KeyMapping("key.swapOffhand", 70, "key.categories.gameplay");
    public final KeyMapping keyUp = new KeyMapping("key.forward", 87, "key.categories.movement");
    public final KeyMapping keyLeft = new KeyMapping("key.left", 65, "key.categories.movement");
    public final KeyMapping keyDown = new KeyMapping("key.back", 83, "key.categories.movement");
    public final KeyMapping keyRight = new KeyMapping("key.right", 68, "key.categories.movement");
    public final KeyMapping keyJump = new KeyMapping("key.jump", 32, "key.categories.movement");
    public final KeyMapping keyShift = new KeyMapping("key.sneak", 340, "key.categories.movement");
    public final KeyMapping keySprint = new KeyMapping("key.sprint", 341, "key.categories.movement");
    private final OptionInstance<Boolean> discreteMouseScroll = new OptionInstance<>(false);
    private final OptionInstance<Double> mouseWheelSensitivity = new OptionInstance<>(1.0);
    private final OptionInstance<Integer> guiScale = new OptionInstance<>(2);
    private final OptionInstance<Integer> renderDistance = new OptionInstance<>(12);
    private final OptionInstance<Double> gamma = new OptionInstance<>(0.5);
    private final OptionInstance<Double> fov = new OptionInstance<>(70.0);
    private final OptionInstance<Double> sensitivity = new OptionInstance<>(0.5);
    private final OptionInstance<CameraType> cameraType = new OptionInstance<>(CameraType.FIRST_PERSON);
    private final OptionInstance<Boolean> ambientOcclusion = new OptionInstance<>(Boolean.TRUE);
    private final OptionInstance<Integer> biomeBlendRadius = new OptionInstance<>(0);

    public Options(Minecraft mc, File dir) {}
    public void load() {}
    public OptionInstance<Boolean> discreteMouseScroll() { return discreteMouseScroll; }
    public OptionInstance<Double> mouseWheelSensitivity() { return mouseWheelSensitivity; }
    public OptionInstance<Integer> guiScale() { return guiScale; }
    public OptionInstance<Integer> renderDistance() { return renderDistance; }
    public OptionInstance<Double> gamma() { return gamma; }
    public OptionInstance<Double> fov() { return fov; }
    public OptionInstance<Double> sensitivity() { return sensitivity; }
    public OptionInstance<CameraType> cameraType() { return cameraType; }
    public OptionInstance<Boolean> ambientOcclusion() { return ambientOcclusion; }
    public OptionInstance<Integer> biomeBlendRadius() { return biomeBlendRadius; }
    /** Horizon: sets the biome blend radius clamp 0..7 (0 disables smoothing). */
    public void horizon$setBiomeBlendRadius(int radius) {
        int clamped = Math.max(0, Math.min(7, radius));
        biomeBlendRadius.set(clamped);
    }
    /** Horizon: sets the ambient occlusion option. */
    public void horizon$setAmbientOcclusion(boolean enabled) {
        ambientOcclusion.set(enabled);
    }
    public CameraType getCameraType() { return cameraType.get(); }
    public int getEffectiveRenderDistance() { return renderDistance.get(); }
    public int getBackgroundColor(float opacity) {
        int a = Math.max(0, Math.min(255, (int) (opacity * 255.0f)));
        return a << 24;
    }
}
