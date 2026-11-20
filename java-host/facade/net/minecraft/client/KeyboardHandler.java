package net.minecraft.client;

/** FACADE KeyboardHandler: Horizon forwards key events here. */
public class KeyboardHandler {
    private final Minecraft minecraft;
    private long debugCrashKeyTime = -1L;
    /** Set once the body runs past the mods' cancellable injection point: false after a call = a mod consumed the key. */
    public boolean horizonReached;

    public KeyboardHandler(Minecraft mc) { this.minecraft = mc; }

    public void keyPress(long window, int key, int scancode, int action, int mods) {
        if (window == this.minecraft.getWindow().getWindow()) {
            if (this.debugCrashKeyTime > 0L) { this.debugCrashKeyTime = -1L; }   // malilib: @At(FIELD debugCrashKeyTime, ordinal 0)
            this.horizonReached = true;
            if (this.minecraft.screen != null) {
                if (action == 1 || action == 2) this.minecraft.screen.keyPressed(key, scancode, mods);
                else this.minecraft.screen.keyReleased(key, scancode, mods);
            }
        }
    }
    public void charTyped(long window, int codepoint, int mods) {
        if (this.minecraft.screen != null) this.minecraft.screen.charTyped((char) codepoint, mods);
    }
    public void tick() {}
}
