package net.minecraft.client.model.geom;

/** FACADE CubeDeformation: cube growth value used by the model skeleton. */
public class CubeDeformation {
    public static final CubeDeformation NONE = new CubeDeformation(0.0F);
    public final float grow;

    public CubeDeformation(float grow) {
        this.grow = grow;
    }

    public CubeDeformation extend(float amount) {
        return new CubeDeformation(this.grow + amount);
    }
}
