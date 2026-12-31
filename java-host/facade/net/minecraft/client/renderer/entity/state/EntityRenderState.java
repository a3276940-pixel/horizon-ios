package net.minecraft.client.renderer.entity.state;

import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE EntityRenderState: the render-time snapshot of an entity (1.21.5 render-state split).
 * Hand-written so the fields the mods / dispatcher / renderers read keep their vanilla names
 * (remapped to their intermediary field ids by the facade build).
 */
public class EntityRenderState {
    public EntityType<?> entityType;
    public double x;
    public double y;
    public double z;
    public float ageInTicks;
    public float boundingBoxWidth;
    public float boundingBoxHeight;
    public float eyeHeight;
    public double distanceToCameraSq;
    public boolean isInvisible;
    public boolean isDiscrete;
    public boolean displayFireAnimation;
    public Vec3 passengerOffset = Vec3.ZERO;
    public Component nameTag;
    public Vec3 nameTagAttachment;
    public LeashState leashState;
    public HitboxesRenderState hitboxesRenderState;
    public HitboxesRenderState serverHitboxesRenderState;
    /** Horizon: true when the entity belongs to a schematic/ghost level, not the client's main level. */
    public boolean horizon$schematic;

    public static class LeashState {
        public Vec3 offset = Vec3.ZERO;
        public Vec3 start = Vec3.ZERO;
        public Vec3 end = Vec3.ZERO;
        public int startBlockLight;
        public int endBlockLight;
        public int startSkyLight;
        public int endSkyLight;
    }
}
