package net.minecraft.client.renderer;

/**
 * FACADE RenderStateShard (Yarn: RenderPhase): carries the layer name and the setup/clear runnables.
 * Yarn's startDrawing/endDrawing are setupRenderState/clearRenderState here; RenderType extends this.
 */
public abstract class RenderStateShard {
    public static final double MAX_ENCHANTMENT_GLINT_SPEED_MILLIS = 8.0;
    protected final String name;
    private final Runnable setupState;
    private final Runnable clearState;

    protected RenderStateShard(String name, Runnable setupState, Runnable clearState) {
        this.name = name;
        this.setupState = setupState;
        this.clearState = clearState;
    }

    public void setupRenderState() {
        if (this.setupState != null) this.setupState.run();
    }

    public void clearRenderState() {
        if (this.clearState != null) this.clearState.run();
    }

    public String getName() {
        return this.name;
    }

    @Override public String toString() {
        return this.name != null ? this.name : this.getClass().getSimpleName();
    }
}
