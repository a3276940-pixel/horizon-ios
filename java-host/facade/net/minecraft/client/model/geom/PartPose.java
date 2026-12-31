package net.minecraft.client.model.geom;

/** FACADE PartPose: a model part's position and rotation. */
public class PartPose {
    public static final PartPose ZERO = new PartPose(0.0F, 0.0F, 0.0F, 0.0F, 0.0F, 0.0F);
    public final float x;
    public final float y;
    public final float z;
    public final float xRot;
    public final float yRot;
    public final float zRot;

    public PartPose(float x, float y, float z, float xRot, float yRot, float zRot) {
        this.x = x;
        this.y = y;
        this.z = z;
        this.xRot = xRot;
        this.yRot = yRot;
        this.zRot = zRot;
    }

    public static PartPose offset(float x, float y, float z) {
        return new PartPose(x, y, z, 0.0F, 0.0F, 0.0F);
    }

    public static PartPose rotation(float xRot, float yRot, float zRot) {
        return new PartPose(0.0F, 0.0F, 0.0F, xRot, yRot, zRot);
    }
}
