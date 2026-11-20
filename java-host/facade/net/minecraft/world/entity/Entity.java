package net.minecraft.world.entity;

import java.util.UUID;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.network.chat.Component;
import net.minecraft.util.Mth;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE Entity: a view over Horizon's entity. Horizon writes position/rotation/motion once per tick
 * (setPosRaw/setYRot/... or straight into the snapshot); the getters keep vanilla semantics.
 */
public abstract class Entity {
    private static int horizonNextId = 1;
    private final EntityType<?> type;
    private int id = horizonNextId++;
    protected UUID uuid = UUID.randomUUID();
    private Level level;
    private Vec3 position = Vec3.ZERO;
    private BlockPos blockPosition = BlockPos.ZERO;
    private ChunkPos chunkPosition = ChunkPos.ZERO;
    private Vec3 deltaMovement = Vec3.ZERO;
    private float yRot, xRot;
    public double xo, yo, zo, xOld, yOld, zOld;
    public double fallDistance;
    private boolean onGround;
    private boolean horizonSprinting, horizonShiftDown;
    private float horizonWidth = 0.6F, horizonHeight = 1.8F, horizonEyeHeight = 1.62F;

    public Entity(EntityType<?> type, Level level) { this.type = type; this.level = level; }
    /** used by generated stub subclasses */
    public Entity() { this(null, null); }

    public EntityType<?> getType() { return this.type; }
    public int getId() { return this.id; }
    public void setId(int id) { this.id = id; }
    public UUID getUUID() { return this.uuid; }
    public void setUUID(UUID u) { this.uuid = u; }
    public String getStringUUID() { return this.uuid.toString(); }
    public Level level() { return this.level; }
    public Level getCommandSenderWorld() { return this.level; }
    public void horizon$setLevel(Level l) { this.level = l; }

    public final Vec3 position() { return this.position; }
    public final double getX() { return this.position.x; }
    public final double getY() { return this.position.y; }
    public final double getZ() { return this.position.z; }
    public BlockPos blockPosition() { return this.blockPosition; }
    public ChunkPos chunkPosition() { return this.chunkPosition; }
    public final void setPosRaw(double x, double y, double z) {
        if (this.position.x != x || this.position.y != y || this.position.z != z) {
            this.position = new Vec3(x, y, z);
            int bx = Mth.floor(x), by = Mth.floor(y), bz = Mth.floor(z);
            if (bx != this.blockPosition.getX() || by != this.blockPosition.getY() || bz != this.blockPosition.getZ()) {
                this.blockPosition = new BlockPos(bx, by, bz);
                if ((bx >> 4) != this.chunkPosition.x || (bz >> 4) != this.chunkPosition.z) this.chunkPosition = new ChunkPos(this.blockPosition);
            }
        }
    }
    public void setPos(double x, double y, double z) { this.setPosRaw(x, y, z); }
    public Vec3 getPosition(float partialTick) {
        double x = Mth.lerp(partialTick, this.xo, this.getX()), y = Mth.lerp(partialTick, this.yo, this.getY()), z = Mth.lerp(partialTick, this.zo, this.getZ());
        return new Vec3(x, y, z);
    }
    public Vec3 getDeltaMovement() { return this.deltaMovement; }
    public void setDeltaMovement(Vec3 v) { this.deltaMovement = v; }
    public float getYRot() { return this.yRot; }
    public void setYRot(float r) { this.yRot = r; }
    public float getXRot() { return this.xRot; }
    public void setXRot(float r) { this.xRot = r; }
    public Direction getDirection() { return Direction.fromYRot(this.getYRot()); }
    public boolean onGround() { return this.onGround; }
    public void setOnGround(boolean g) { this.onGround = g; }
    public boolean isSprinting() { return this.horizonSprinting; }
    public void setSprinting(boolean s) { this.horizonSprinting = s; }
    public boolean isShiftKeyDown() { return this.horizonShiftDown; }
    public void setShiftKeyDown(boolean s) { this.horizonShiftDown = s; }
    public float getBbWidth() { return this.horizonWidth; }
    public float getBbHeight() { return this.horizonHeight; }
    public final float getEyeHeight() { return this.horizonEyeHeight; }
    public final Vec3 getEyePosition() { return new Vec3(this.getX(), this.getY() + this.getEyeHeight(), this.getZ()); }
    public AABB getBoundingBox() {
        double w = this.horizonWidth / 2.0;
        return new AABB(this.getX() - w, this.getY(), this.getZ() - w, this.getX() + w, this.getY() + this.horizonHeight, this.getZ() + w);
    }
    public Vec3 getViewVector(float partialTick) { return this.calculateViewVector(this.getXRot(), this.getYRot()); }
    public final Vec3 calculateViewVector(float xRot, float yRot) {
        float f = xRot * (float) (Math.PI / 180.0), g = -yRot * (float) (Math.PI / 180.0);
        float h = Mth.cos(g), i = Mth.sin(g), j = Mth.cos(f), k = Mth.sin(f);
        return new Vec3(i * j, -k, h * j);
    }
    public double distanceToSqr(double x, double y, double z) { double dx = this.getX() - x, dy = this.getY() - y, dz = this.getZ() - z; return dx * dx + dy * dy + dz * dz; }
    public double distanceToSqr(Vec3 v) { return this.distanceToSqr(v.x, v.y, v.z); }
    public Entity getVehicle() { return null; }
    public Component getName() { return Component.literal(this.getClass().getSimpleName()); }
    public boolean isRemoved() { return false; }
    public boolean isSpectator() { return false; }

}
