package net.minecraft.world.entity;

import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;

/** FACADE EntityDimensions: the type/instance dimensions mods read from entities and entity types. */
public record EntityDimensions(float width, float height, float eyeHeight,
                               EntityAttachments attachments, boolean fixed) {
    public static EntityDimensions scalable(float width, float height) {
        return new EntityDimensions(width, height, defaultEyeHeight(height), null, false);
    }
    public static EntityDimensions fixed(float width, float height) {
        return new EntityDimensions(width, height, defaultEyeHeight(height), null, true);
    }
    private static float defaultEyeHeight(float height) { return height * 0.85F; }

    public AABB makeBoundingBox(Vec3 pos) {
        return this.makeBoundingBox(pos.x, pos.y, pos.z);
    }
    public AABB makeBoundingBox(double x, double y, double z) {
        float half = this.width / 2.0F;
        return new AABB(x - half, y, z - half, x + half, y + this.height, z + half);
    }
    public EntityDimensions scale(float factor) {
        return new EntityDimensions(this.width * factor, this.height * factor,
            this.eyeHeight * factor, this.attachments, this.fixed);
    }
    public EntityDimensions scale(float widthScale, float heightScale) {
        return new EntityDimensions(this.width * widthScale, this.height * heightScale,
            this.eyeHeight * heightScale, this.attachments, this.fixed);
    }
    public EntityDimensions withEyeHeight(float eyeHeight) {
        return new EntityDimensions(this.width, this.height, eyeHeight, this.attachments, this.fixed);
    }
    public EntityDimensions withAttachments(EntityAttachments.Builder builder) {
        return new EntityDimensions(this.width, this.height, this.eyeHeight,
            builder != null ? builder.build(this.width, this.height) : null, this.fixed);
    }
}
