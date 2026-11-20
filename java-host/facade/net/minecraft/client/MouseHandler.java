package net.minecraft.client;

import com.mojang.blaze3d.platform.Window;

/** FACADE MouseHandler: Horizon forwards its mouse events here; bodies keep the vanilla shape around the mods' @At points. */
public class MouseHandler {
    private final Minecraft minecraft;
    private double xpos, ypos;
    private boolean ignoreFirstMove = true;
    private final ScrollWheelHandler scrollWheelHandler;
    /** Set once the body runs past the mods' cancellable injection point: false after a call = a mod consumed the event. */
    public boolean horizonReached;

    public MouseHandler(Minecraft mc) { this.minecraft = mc; this.scrollWheelHandler = new ScrollWheelHandler(); }

    public void onPress(long window, int button, int action, int mods) {
        Window w = this.minecraft.getWindow();
        if (window == w.getWindow()) {
            boolean down = action == 1;
            if (Minecraft.ON_OSX && button == 0) { button = 1; }      // malilib: @At(FIELD Minecraft.ON_OSX, ordinal 0)
            this.horizonReached = true;
            if (this.minecraft.screen != null) {
                double x = this.getScaledXPos(w), y = this.getScaledYPos(w);
                if (down) this.minecraft.screen.mouseClicked(x, y, button); else this.minecraft.screen.mouseReleased(x, y, button);
            }
        }
    }

    public void onScroll(long window, double xOffset, double yOffset) {
        if (window == Minecraft.getInstance().getWindow().getWindow()) {
            boolean discrete = this.minecraft.options.discreteMouseScroll().get();
            double sens = this.minecraft.options.mouseWheelSensitivity().get();
            double dx = (discrete ? Math.signum(xOffset) : xOffset) * sens;
            double dy = (discrete ? Math.signum(yOffset) : yOffset) * sens;
            if (this.minecraft.getOverlay() == null) {               // malilib: @At(INVOKE getOverlay, ordinal 0, shift AFTER)
                this.horizonReached = true;
                if (this.minecraft.screen != null) {
                    double x = this.getScaledXPos(this.minecraft.getWindow());
                    double y = this.getScaledYPos(this.minecraft.getWindow());
                    this.minecraft.screen.mouseScrolled(x, y, dx, dy);
                    this.minecraft.screen.afterMouseAction();
                }
                // (hotbar scrolling stays Horizon's own)
            }
        }
    }

    public void onMove(long window, double x, double y) {
        if (window == Minecraft.getInstance().getWindow().getWindow()) {
            if (this.ignoreFirstMove) {                              // malilib: @At(FIELD ignoreFirstMove, ordinal 0)
                this.ignoreFirstMove = false;
            }
            this.xpos = x; this.ypos = y;
        }
    }

    public double xpos() { return this.xpos; }
    public double ypos() { return this.ypos; }
    public double getScaledXPos(Window w) { return this.xpos * w.getGuiScaledWidth() / w.getScreenWidth(); }
    public double getScaledYPos(Window w) { return this.ypos * w.getGuiScaledHeight() / w.getScreenHeight(); }
}
