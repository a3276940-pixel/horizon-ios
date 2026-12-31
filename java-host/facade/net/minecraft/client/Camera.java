package net.minecraft.client;

import net.minecraft.core.BlockPos;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.material.Fluids;
import net.minecraft.world.level.material.FogType;
import net.minecraft.world.phys.Vec3;
import org.joml.Quaternionf;
import org.joml.Vector3f;

/**
 * FACADE Camera (Yarn: Camera): the entity-attached view position and basis. GameRenderer ticks it from
 * Minecraft.getCameraEntity(); mods read its position, rotation and look vectors in the world render hooks.
 */
public class Camera {
    private static final float FOG_DISTANCE_SCALE = 0.25F;
    private static final Vector3f FORWARDS = new Vector3f(0.0F, 0.0F, 1.0F);
    private static final Vector3f UP = new Vector3f(0.0F, 1.0F, 0.0F);
    private static final Vector3f LEFT = new Vector3f(1.0F, 0.0F, 0.0F);

    private boolean initialized;
    private BlockGetter level;
    private Entity entity;
    private Vec3 position = Vec3.ZERO;
    private final BlockPos.MutableBlockPos blockPosition = new BlockPos.MutableBlockPos();
    private final Vector3f forwards = new Vector3f(0.0F, 0.0F, 1.0F);
    private final Vector3f up = new Vector3f(0.0F, 1.0F, 0.0F);
    private final Vector3f left = new Vector3f(1.0F, 0.0F, 0.0F);
    private float xRot;
    private float yRot;
    private final Quaternionf rotation = new Quaternionf();
    private boolean detached;
    private float eyeHeight;
    private float eyeHeightOld;
    private float partialTickTime;

    public Camera() {}

    public void setup(BlockGetter level, Entity entity, boolean detached, boolean thirdPerson, float partialTickTime) {
        this.level = level;
        this.entity = entity;
        this.detached = detached;
        this.partialTickTime = partialTickTime;
        this.initialized = true;
        if (entity != null) {
            this.eyeHeightOld = this.eyeHeight;
            this.eyeHeight = entity.getEyeHeight();
            this.setRotation(entity.getYRot(), entity.getXRot());
            this.setPosition(entity.getEyePosition(partialTickTime));
        }
    }

    public void tick() {
        this.eyeHeightOld = this.eyeHeight;
    }

    public float getMaxZoom(float zoom) {
        return zoom;
    }

    public void move(float straight, float upAmount, float leftAmount) {
        float dx = this.forwards.x * straight + this.up.x * upAmount + this.left.x * leftAmount;
        float dy = this.forwards.y * straight + this.up.y * upAmount + this.left.y * leftAmount;
        float dz = this.forwards.z * straight + this.up.z * upAmount + this.left.z * leftAmount;
        this.setPosition(this.position.x + dx, this.position.y + dy, this.position.z + dz);
    }

    public void setRotation(float yRot, float xRot) {
        this.yRot = yRot;
        this.xRot = xRot;
        this.rotation.rotationYXZ((float) Math.PI - yRot * ((float) Math.PI / 180.0F), -xRot * ((float) Math.PI / 180.0F), 0.0F);
        this.forwards.set(FORWARDS).rotate(this.rotation);
        this.up.set(UP).rotate(this.rotation);
        this.left.set(LEFT).rotate(this.rotation);
    }

    public void setPosition(double x, double y, double z) {
        this.position = new Vec3(x, y, z);
        this.blockPosition.set(Mth.floor(x), Mth.floor(y), Mth.floor(z));
    }

    public void setPosition(Vec3 pos) {
        this.setPosition(pos.x, pos.y, pos.z);
    }

    public Vec3 getPosition() { return this.position; }
    public BlockPos getBlockPosition() { return this.blockPosition; }
    public float getXRot() { return this.xRot; }
    public float getYRot() { return this.yRot; }
    /** Tweakeroo's MixinCamera injects at HEAD (free camera disables fluid fog); never null. */
    public FogType getFluidInCamera() {
        if (this.initialized && this.level != null) {
            FluidState fluidState = this.level.getFluidState(this.blockPosition);
            if (fluidState != null && !fluidState.isEmpty()) {
                Fluid fluid = fluidState.getType();
                if (fluid != null) {
                    if (fluid.isSame(Fluids.WATER)
                        && this.position.y < (double) ((float) this.blockPosition.getY() + fluidState.getHeight(this.level, this.blockPosition))) {
                        return FogType.WATER;
                    }
                    if (fluid.isSame(Fluids.LAVA)) {
                        return FogType.LAVA;
                    }
                }
            }
        }
        return FogType.NONE;
    }
    public Quaternionf rotation() { return this.rotation; }
    public Entity getEntity() { return this.entity; }
    public void setEntity(Entity entity) { this.entity = entity; }
    public boolean isInitialized() { return this.initialized; }
    public boolean isDetached() { return this.detached; }
    public Vector3f getLookVector() { return this.forwards; }
    public Vector3f getUpVector() { return this.up; }
    public Vector3f getLeftVector() { return this.left; }

    public void reset() {
        this.initialized = false;
        this.entity = null;
        this.level = null;
        this.position = Vec3.ZERO;
        this.rotation.identity();
    }

    /** Horizon world render hook: positions/rotates the camera from the frame's interpolated view. */
    public void horizon$setView(double x, double y, double z, float yRot, float xRot, float partialTick) {
        this.initialized = true;
        this.detached = false;
        this.partialTickTime = partialTick;
        this.eyeHeightOld = this.eyeHeight;
        this.setRotation(yRot, xRot);
        this.setPosition(x, y, z);
    }

    /** Horizon world render hook: the entity the view belongs to (Minecraft.getCameraEntity()). */
    public void horizon$setEntity(Entity entity) {
        this.entity = entity;
    }

    public float getPartialTickTime() { return this.partialTickTime; }
}
