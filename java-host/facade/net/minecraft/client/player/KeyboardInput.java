package net.minecraft.client.player;

import net.minecraft.client.Options;
import net.minecraft.world.entity.player.Input;
import net.minecraft.world.phys.Vec2;

/** FACADE KeyboardInput: reads the facade Options key bindings into ClientInput.keyPresses. */
public class KeyboardInput extends ClientInput {
    private final Options options;

    public KeyboardInput(Options options) {
        this.options = options;
    }

    private static float calculateImpulse(boolean positive, boolean negative) {
        if (positive == negative) return 0.0F;
        return positive ? 1.0F : -1.0F;
    }

    @Override
    public void tick() {
        Options opts = this.options;
        if (opts == null) return;
        boolean forward = opts.keyUp != null && opts.keyUp.isDown();
        boolean backward = opts.keyDown != null && opts.keyDown.isDown();
        boolean left = opts.keyLeft != null && opts.keyLeft.isDown();
        boolean right = opts.keyRight != null && opts.keyRight.isDown();
        boolean jump = opts.keyJump != null && opts.keyJump.isDown();
        boolean shift = opts.keyShift != null && opts.keyShift.isDown();
        boolean sprint = opts.keySprint != null && opts.keySprint.isDown();
        this.moveVector = new Vec2(calculateImpulse(right, left), calculateImpulse(forward, backward));
        this.keyPresses = new Input(forward, backward, left, right, jump, shift, sprint);
    }
}
