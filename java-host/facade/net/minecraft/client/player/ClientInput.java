package net.minecraft.client.player;

import net.minecraft.world.entity.player.Input;
import net.minecraft.world.phys.Vec2;

/** FACADE ClientInput: the base input state KeyboardInput fills each tick. */
public class ClientInput {
    public Input keyPresses = Input.EMPTY;
    protected Vec2 moveVector = new Vec2(0.0F, 0.0F);

    public void tick() {}

    public Vec2 getMoveVector() {
        return this.moveVector;
    }

    public boolean hasForwardImpulse() {
        return this.moveVector.y > 1.0E-5F;
    }

    public void makeJump() {
        Input current = this.keyPresses != null ? this.keyPresses : Input.EMPTY;
        this.keyPresses = new Input(current.forward(), current.backward(), current.left(), current.right(),
            true, current.shift(), current.sprint());
    }
}
