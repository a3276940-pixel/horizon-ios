package net.minecraft.world.entity;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.UUID;
import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.RegistryAccess;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.Tag;
import net.minecraft.network.chat.Component;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.util.Mth;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE Entity: a view over Horizon's entity. Horizon writes position/rotation/motion and the
 * snapshot facts (type, dimensions, box, flags, health) when the world snapshot is applied; the
 * getters keep vanilla semantics.
 */
public abstract class Entity {
    private static int horizonNextId = 1;
    private EntityType<?> type;
    private int id = horizonNextId++;
    protected UUID uuid = UUID.randomUUID();
    private Level level;
    private Vec3 position = Vec3.ZERO;
    private BlockPos blockPosition = BlockPos.ZERO;
    private ChunkPos chunkPosition = ChunkPos.ZERO;
    private Vec3 deltaMovement = Vec3.ZERO;
    private float yRot, xRot;
    public float yRotO, xRotO;
    public boolean horizontalCollision;
    public double xo, yo, zo, xOld, yOld, zOld;
    public double fallDistance;
    public boolean blocksBuilding;
    public int tickCount;
    private boolean onGround;
    private boolean horizonSprinting, horizonShiftDown;
    private boolean horizonRemoved, horizonAlive = true, horizonSpectator, horizonInvisible;
    private boolean horizonCrouching, horizonSwimming, horizonGlowing, horizonOnFire;
    private float horizonWidth = 0.6F, horizonHeight = 1.8F, horizonEyeHeight = 1.62F;
    private double[] horizonBox;
    private String horizonCustomName = "";
    private Component horizonCustomNameComponent;
    /** Raw NBT the entity was loaded from; unknown keys are preserved on save. */
    private CompoundTag horizonRawNbt;
    /** Keys owned by the facade's known entity payloads; never restored from raw NBT. */
    private static final Set<String> HORIZON_KNOWN_KEYS = Set.of(
        "id", "Pos", "Motion", "Rotation", "fall_distance", "FallDistance",
        "Fire", "Air", "OnGround", "Invulnerable", "PortalCooldown", "UUID",
        "CustomName", "CustomNameVisible", "Silent", "NoGravity", "Glowing",
        "TicksFrozen", "Tags", "Passenger", "RootVehicle",
        "Health", "Inventory", "SelectedItemSlot", "XpP", "XpLevel", "XpTotal",
        "attributes", "active_effects", "DeathTime", "HurtTime", "HurtByTimestamp",
        "AbsorptionAmount", "ForcedAge", "Age"
    );
    private Pose horizonPose = Pose.STANDING;
    private Entity horizonVehicle;
    private final List<Entity> horizonPassengers = new ArrayList<>();
    private float horizonHeadYaw;
    private int horizonAirSupply = 300;
    private final Set<String> horizonTags = new LinkedHashSet<>();
    private boolean horizonCustomNameVisible;
    private boolean horizonSilent;
    private boolean horizonNoGravity;
    private boolean horizonInvulnerable;
    private int horizonTicksFrozen;
    private int horizonRemainingFireTicks;
    private int horizonPortalCooldown;

    // ---- Horizon snapshot variant/ownership/leash facts (wired by HorizonWorld in wave 2) ----
    /** Generic per-entity variant id (e.g. panda main gene, horse variant, axolotl variant, tropical fish pattern, slime size). */
    public int horizon$variant;
    /** Secondary variant id (e.g. panda hidden gene, horse markings, llama strength, tropical fish base colour). */
    public int horizon$variant2;
    /** Tertiary variant id (e.g. villager level, tropical fish pattern colour). */
    public int horizon$variant3;
    /** Colour index 0..15 (sheep wool, cat/wolf collar). */
    public int horizon$color;
    /** Registry key for data-driven variants (cat/wolf/frog/pig/cow/chicken/painting). Empty = use numeric index. */
    public String horizon$variantId = "";
    /** Owner UUID for tamable animals and horses (null = unowned). */
    public java.util.UUID horizon$owner;
    /** Leash holder entity network id, or -1 when not leashed. */
    public int horizon$leashHolder = -1;
    /** Delayed leash point (used when the holder entity is not in the snapshot). */
    public double horizon$leashX, horizon$leashY, horizon$leashZ;
    public boolean horizon$hasDelayedLeash;
    /** Entity size for slimes/magma cubes (0 = unset). */
    public int horizon$size;
    public boolean horizon$tame, horizon$sitting, horizon$sheared, horizon$saddled;
    public boolean horizon$chested, horizon$playerCreated, horizon$charged, horizon$lying;

    /**
     * Single wiring entry point for the world snapshot (wave 2). {@code entityFlags} bits:
     * 1 tame, 2 sitting, 4 sheared, 8 saddled, 16 chested, 32 playerCreated, 64 charged, 128 lying.
     */
    public void horizon$setVariantData(int variant, int variant2, int variant3, int color, String variantId,
                                      java.util.UUID owner, int leashHolderId, int entityFlags) {
        this.horizon$variant = variant;
        this.horizon$variant2 = variant2;
        this.horizon$variant3 = variant3;
        this.horizon$color = color;
        this.horizon$variantId = variantId == null ? "" : variantId;
        this.horizon$owner = owner;
        this.horizon$leashHolder = leashHolderId;
        this.horizon$tame = (entityFlags & 1) != 0;
        this.horizon$sitting = (entityFlags & 2) != 0;
        this.horizon$sheared = (entityFlags & 4) != 0;
        this.horizon$saddled = (entityFlags & 8) != 0;
        this.horizon$chested = (entityFlags & 16) != 0;
        this.horizon$playerCreated = (entityFlags & 32) != 0;
        this.horizon$charged = (entityFlags & 64) != 0;
        this.horizon$lying = (entityFlags & 128) != 0;
    }

    public Entity(EntityType<?> type, Level level) { this.type = type; this.level = level; }
    /** used by generated stub subclasses */
    public Entity() { this(null, null); }

    public EntityType<?> getType() { return this.type; }
    public void horizon$setType(EntityType<?> type) { this.type = type; }
    public int getId() { return this.id; }
    public void setId(int id) { this.id = id; }
    public UUID getUUID() { return this.uuid; }
    public void setUUID(UUID u) { this.uuid = u; }
    public String getStringUUID() { return this.uuid != null ? this.uuid.toString() : ""; }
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
    public void setPos(Vec3 pos) { this.setPosRaw(pos.x, pos.y, pos.z); }
    public void horizon$setOldPos(double x, double y, double z) {
        this.xo = this.xOld = x;
        this.yo = this.yOld = y;
        this.zo = this.zOld = z;
    }
    public Vec3 getPosition(float partialTick) {
        double x = Mth.lerp(partialTick, this.xo, this.getX()), y = Mth.lerp(partialTick, this.yo, this.getY()), z = Mth.lerp(partialTick, this.zo, this.getZ());
        return new Vec3(x, y, z);
    }
    public Vec3 getDeltaMovement() { return this.deltaMovement; }
    public void setDeltaMovement(Vec3 v) { this.deltaMovement = v; }
    public boolean isDescending() { return this.deltaMovement.y < 0.0; }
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
    public boolean isCrouching() { return this.horizonCrouching || this.horizonShiftDown; }
    public void horizon$setCrouching(boolean s) { this.horizonCrouching = s; this.horizonShiftDown = s; }
    public boolean isSwimming() { return this.horizonSwimming; }
    public void horizon$setSwimming(boolean s) { this.horizonSwimming = s; }
    public boolean isCurrentlyGlowing() { return this.horizonGlowing; }
    public void horizon$setGlowing(boolean s) { this.horizonGlowing = s; }
    public boolean isOnFire() { return this.horizonOnFire; }
    public void horizon$setOnFire(boolean s) { this.horizonOnFire = s; }
    public boolean isInvisible() { return this.horizonInvisible; }
    public boolean isInvisibleTo(net.minecraft.world.entity.player.Player player) { return this.horizonInvisible; }
    public boolean shouldRender(double x, double y, double z) { return true; }
    public boolean isSuppressingBounce() { return false; }
    public boolean isAlwaysTicking() { return false; }
    public SynchedEntityData getEntityData() { return null; }
    public InterpolationHandler getInterpolation() { return null; }
    public void moveOrInterpolateTo(Vec3 pos, float yRot, float xRot) {
        if (this.getInterpolation() != null) {
            if (pos != null) this.setPos(pos);
        } else if (pos != null) {
            this.setPos(pos);
        }
        this.setYRot(yRot);
        this.setXRot(xRot);
    }
    public float getBlockJumpFactor() {
        if (this.level() != null) {
            Block block = this.level().getBlockState(this.blockPosition()).getBlock();
            if (block != null) return block.getJumpFactor();
        }
        return 1.0F;
    }
    public float getBlockSpeedFactor() {
        if (this.level() != null) {
            Block block = this.level().getBlockState(this.blockPosition()).getBlock();
            if (block != null) return block.getSpeedFactor();
        }
        return 1.0F;
    }
    public void moveRelative(float amount, Vec3 movement) {
        if (movement == null || amount == 0.0F) return;
        this.setDeltaMovement(movement.scale(amount));
    }
    public void turn(double yRotDelta, double xRotDelta) {
        this.setXRot((float) (this.getXRot() + xRotDelta * 0.15));
        this.setYRot((float) (this.getYRot() + yRotDelta * 0.15));
    }
    protected void checkFallDamage(double heightDifference, boolean onGround, BlockState state, BlockPos pos) {}
    public void horizon$setInvisible(boolean s) { this.horizonInvisible = s; }
    public boolean isSpectator() { return this.horizonSpectator; }
    public void horizon$setSpectator(boolean s) { this.horizonSpectator = s; }
    public boolean isAlive() { return this.horizonAlive && !this.horizonRemoved; }
    public void horizon$setAlive(boolean alive) { this.horizonAlive = alive; }
    public boolean isRemoved() { return this.horizonRemoved; }
    public void horizon$setRemoved(boolean removed) { this.horizonRemoved = removed; }
    public boolean isPickable() { return false; }
    public boolean isPushable() { return false; }
    public boolean isVehicle() { return !this.horizonPassengers.isEmpty(); }
    public boolean isPassenger() { return this.horizonVehicle != null; }
    public boolean isPassengerOfSameVehicle(Entity other) {
        return other != null && this.horizonVehicle != null && this.horizonVehicle == other.horizonVehicle;
    }
    public void horizon$setVehicle(Entity vehicle) { this.horizonVehicle = vehicle == this ? null : vehicle; }
    public void horizon$addPassenger(Entity passenger) {
        if (passenger != null && passenger != this && !this.horizonPassengers.contains(passenger)) {
            this.horizonPassengers.add(passenger);
        }
    }
    public boolean shouldRenderAtSqrDistance(double d) { return true; }
    public Pose getPose() { return this.horizonPose; }
    public void setPose(Pose pose) { this.horizonPose = pose != null ? pose : Pose.STANDING; }
    public boolean hasPose(Pose pose) { return this.horizonPose == pose; }
    public float getYHeadRot() { return this.horizonHeadYaw; }
    public void setYHeadRot(float r) { this.horizonHeadYaw = r; }
    public float getHorizontalHeadRot() { return this.horizonHeadYaw; }
    public void horizon$setHeadYaw(float r) { this.horizonHeadYaw = r; }

    public void horizon$setDimensions(float width, float height, float eyeHeight) {
        this.horizonWidth = width;
        this.horizonHeight = height;
        this.horizonEyeHeight = eyeHeight;
    }
    public float getBbWidth() { return this.horizonWidth; }
    public float getBbHeight() { return this.horizonHeight; }
    public final float getEyeHeight() { return this.horizonEyeHeight; }
    public final float getEyeHeight(Pose pose) { return this.horizonEyeHeight; }
    public EntityDimensions getDimensions(Pose pose) {
        return new EntityDimensions(this.horizonWidth, this.horizonHeight, this.horizonEyeHeight, null, false);
    }
    public final Vec3 getEyePosition() { return new Vec3(this.getX(), this.getY() + this.getEyeHeight(), this.getZ()); }
    public Vec3 getEyePosition(float partialTick) {
        double y = Mth.lerp(partialTick, this.yo, this.getY());
        return new Vec3(Mth.lerp(partialTick, this.xo, this.getX()), y + this.getEyeHeight(), Mth.lerp(partialTick, this.zo, this.getZ()));
    }
    public double getEyeY() { return this.getY() + this.getEyeHeight(); }
    /** Stores an absolute box as offsets from the entity's position. */
    public void horizon$setBoundingBox(double minX, double minY, double minZ, double maxX, double maxY, double maxZ) {
        double x = this.getX(), y = this.getY(), z = this.getZ();
        this.horizonBox = new double[]{
            minX - x, minY - y, minZ - z, maxX - x, maxY - y, maxZ - z
        };
    }
    public void setBoundingBox(AABB box) {
        this.horizon$setBoundingBox(box.minX, box.minY, box.minZ, box.maxX, box.maxY, box.maxZ);
    }
    public AABB getBoundingBox() {
        double x = this.getX(), y = this.getY(), z = this.getZ();
        if (this.horizonBox != null) {
            return new AABB(x + this.horizonBox[0], y + this.horizonBox[1], z + this.horizonBox[2],
                x + this.horizonBox[3], y + this.horizonBox[4], z + this.horizonBox[5]);
        }
        double w = this.horizonWidth / 2.0;
        return new AABB(x - w, y, z - w, x + w, y + this.horizonHeight, z + w);
    }
    public Vec3 getViewVector(float partialTick) { return this.calculateViewVector(this.getXRot(), this.getYRot()); }
    public final Vec3 calculateViewVector(float xRot, float yRot) {
        float f = xRot * (float) (Math.PI / 180.0), g = -yRot * (float) (Math.PI / 180.0);
        float h = Mth.cos(g), i = Mth.sin(g), j = Mth.cos(f), k = Mth.sin(f);
        return new Vec3(i * j, -k, h * j);
    }
    public double distanceToSqr(double x, double y, double z) { double dx = this.getX() - x, dy = this.getY() - y, dz = this.getZ() - z; return dx * dx + dy * dy + dz * dz; }
    public double distanceToSqr(Vec3 v) { return this.distanceToSqr(v.x, v.y, v.z); }
    public double distanceToSqr(Entity e) { return this.distanceToSqr(e.getX(), e.getY(), e.getZ()); }
    public boolean closerThan(Entity e, double d) { return this.distanceToSqr(e) < d * d; }
    public boolean closerThan(Entity e, double d, double vertical) {
        double dx = e.getX() - this.getX(), dz = e.getZ() - this.getZ(), dy = e.getY() - this.getY();
        return dx * dx + dz * dz < d * d && Math.abs(dy) < vertical;
    }
    public Entity getVehicle() { return this.horizonVehicle; }
    public List<Entity> getPassengers() {
        return this.horizonPassengers.isEmpty() ? List.of() : List.copyOf(this.horizonPassengers);
    }
    public Entity getFirstPassenger() { return this.horizonPassengers.isEmpty() ? null : this.horizonPassengers.get(0); }
    public boolean hasPassenger(Entity passenger) { return passenger != null && this.horizonPassengers.contains(passenger); }
    public boolean hasPassenger(java.util.function.Predicate<Entity> predicate) {
        if (predicate == null) return false;
        for (Entity passenger : this.horizonPassengers) if (predicate.test(passenger)) return true;
        return false;
    }
    public Entity getRootVehicle() {
        Entity vehicle = this;
        for (int i = 0; i < 256 && vehicle.horizonVehicle != null; i++) vehicle = vehicle.horizonVehicle;
        return vehicle;
    }
    public Iterable<Entity> getIndirectPassengers() {
        List<Entity> out = new ArrayList<>();
        collectPassengers(out, this, 0);
        return out;
    }
    private static void collectPassengers(List<Entity> out, Entity root, int depth) {
        if (root == null || depth > 256) return;
        for (Entity passenger : root.horizonPassengers) {
            if (passenger == null || out.contains(passenger)) continue;
            out.add(passenger);
            collectPassengers(out, passenger, depth + 1);
        }
    }
    public boolean hasIndirectPassenger(Entity entity) {
        for (Entity passenger : getIndirectPassengers()) if (passenger == entity) return true;
        return false;
    }
    public Component getName() {
        Component customName = this.getCustomName();
        if (customName != null) return customName;
        if (this.type != null) return this.type.getDescription();
        return Component.literal(this.getClass().getSimpleName());
    }
    public Component getDisplayName() { return this.getName(); }
    public Component getCustomName() {
        if (this.horizonCustomNameComponent != null) return this.horizonCustomNameComponent;
        return this.horizonCustomName.isEmpty() ? null : Component.literal(this.horizonCustomName);
    }
    public void setCustomName(Component name) {
        if (name == null) {
            this.horizonCustomNameComponent = null;
            this.horizonCustomName = "";
        } else {
            this.horizonCustomNameComponent = name;
            String text = name.getString();
            this.horizonCustomName = text != null ? text : "";
        }
    }
    public boolean isCustomNameVisible() { return this.horizonCustomNameVisible; }
    public void setCustomNameVisible(boolean visible) { this.horizonCustomNameVisible = visible; }
    public String getScoreboardName() { return this.getName().getString(); }
    public void horizon$setCustomName(String name) {
        if (name != null && !name.isEmpty()) this.horizon$setCustomName(Component.literal(name));
    }
    public void horizon$setCustomName(Component name) {
        if (name == null) {
            this.horizonCustomName = "";
            this.horizonCustomNameComponent = null;
        } else {
            this.horizonCustomNameComponent = name;
            String text = name.getString();
            this.horizonCustomName = text != null ? text : "";
        }
    }
    public boolean isSilent() { return this.horizonSilent; }
    public void setSilent(boolean silent) { this.horizonSilent = silent; }
    public boolean isNoGravity() { return this.horizonNoGravity; }
    public void setNoGravity(boolean noGravity) { this.horizonNoGravity = noGravity; }
    public void setGlowingTag(boolean glowing) { this.horizonGlowing = glowing; }
    public boolean isInvulnerable() { return this.horizonInvulnerable; }
    public void setInvulnerable(boolean invulnerable) { this.horizonInvulnerable = invulnerable; }
    public int getMaxAirSupply() { return 300; }
    public int getAirSupply() { return this.horizonAirSupply; }
    public void setAirSupply(int air) { this.horizonAirSupply = air; }
    public int getTicksFrozen() { return this.horizonTicksFrozen; }
    public void setTicksFrozen(int ticks) { this.horizonTicksFrozen = ticks; }
    public int getRemainingFireTicks() { return this.horizonRemainingFireTicks; }
    public void setRemainingFireTicks(int ticks) { this.horizonRemainingFireTicks = ticks; }
    public int getPortalCooldown() { return this.horizonPortalCooldown; }
    public void setPortalCooldown(int cooldown) { this.horizonPortalCooldown = cooldown; }
    public RegistryAccess registryAccess() { return this.level != null ? this.level.registryAccess() : null; }
    public void discard() { this.horizonRemoved = true; }
    public Set<String> getTags() { return this.horizonTags; }
    public boolean addTag(String tag) { return tag != null && this.horizonTags.add(tag); }
    public boolean removeTag(String tag) { return tag != null && this.horizonTags.remove(tag); }

    // ---- NBT synthesis (read-only view over the snapshot facts; load() only reads what is present) ----

    public boolean save(CompoundTag tag) {
        return !this.isPassenger() && this.saveAsPassenger(tag);
    }

    public boolean saveAsPassenger(CompoundTag tag) {
        if (tag == null) return false;
        String id = HorizonNbt.entityId(this.type, this);
        if (id == null || id.isEmpty()) return false;
        tag.putString("id", id);
        this.saveWithoutId(tag);
        return true;
    }

    public CompoundTag saveWithoutId(CompoundTag tag) {
        if (tag == null) tag = new CompoundTag();
        tag.put("Pos", HorizonNbt.listOfDoubles(this.getX(), this.getY(), this.getZ()));
        Vec3 motion = this.getDeltaMovement();
        tag.put("Motion", HorizonNbt.listOfDoubles(motion.x, motion.y, motion.z));
        tag.put("Rotation", HorizonNbt.listOfFloats(this.getYRot(), this.getXRot()));
        tag.putDouble("fall_distance", this.fallDistance);
        tag.putShort("Fire", (short) this.horizonRemainingFireTicks);
        tag.putShort("Air", (short) this.getAirSupply());
        tag.putBoolean("OnGround", this.onGround);
        tag.putBoolean("Invulnerable", this.horizonInvulnerable);
        tag.putInt("PortalCooldown", this.horizonPortalCooldown);
        if (this.uuid != null) HorizonNbt.putUuid(tag, "UUID", this.uuid);
        Component customName = this.getCustomName();
        if (customName != null) HorizonNbt.putComponent(tag, "CustomName", customName);
        if (this.horizonCustomNameVisible) tag.putBoolean("CustomNameVisible", true);
        if (this.horizonSilent) tag.putBoolean("Silent", true);
        if (this.horizonNoGravity) tag.putBoolean("NoGravity", true);
        if (this.horizonGlowing) tag.putBoolean("Glowing", true);
        if (this.horizonTicksFrozen > 0) tag.putInt("TicksFrozen", this.horizonTicksFrozen);
        if (!this.horizonTags.isEmpty()) {
            ListTag list = new ListTag();
            for (String t : this.horizonTags) if (t != null) list.add(net.minecraft.nbt.StringTag.valueOf(t));
            tag.put("Tags", list);
        }
        try {
            this.addAdditionalSaveData(tag);
        } catch (Throwable ignored) {
            // keep the common entity keys even if a subclass payload fails
        }
        this.horizon$overlayRawNbt(tag);
        return tag;
    }

    private void horizon$overlayRawNbt(CompoundTag tag) {
        if (tag == null || this.horizonRawNbt == null) return;
        for (String key : this.horizonRawNbt.keySet()) {
            if (key == null || HORIZON_KNOWN_KEYS.contains(key) || tag.contains(key)) continue;
            Tag value = this.horizonRawNbt.get(key);
            if (value != null) tag.put(key, value.copy());
        }
    }

    public void load(CompoundTag tag) {
        if (tag == null) return;
        this.horizonRawNbt = tag.copy();
        try {
            ListTag pos = tag.getListOrEmpty("Pos");
            if (pos.size() >= 3) {
                this.setPosRaw(pos.getDoubleOr(0, this.getX()), pos.getDoubleOr(1, this.getY()), pos.getDoubleOr(2, this.getZ()));
            }
            ListTag motion = tag.getListOrEmpty("Motion");
            if (motion.size() >= 3) {
                this.setDeltaMovement(new Vec3(motion.getDoubleOr(0, 0.0), motion.getDoubleOr(1, 0.0), motion.getDoubleOr(2, 0.0)));
            }
            ListTag rotation = tag.getListOrEmpty("Rotation");
            if (rotation.size() >= 2) {
                this.setYRot(rotation.getFloatOr(0, this.getYRot()));
                this.setXRot(rotation.getFloatOr(1, this.getXRot()));
            }
            this.fallDistance = tag.getDoubleOr("fall_distance", tag.getFloatOr("FallDistance", (float) this.fallDistance));
            this.setRemainingFireTicks(tag.getShortOr("Fire", (short) 0));
            if (tag.contains("Air")) this.setAirSupply(tag.getShortOr("Air", (short) this.getAirSupply()));
            this.setOnGround(tag.getBooleanOr("OnGround", this.onGround));
            this.setInvulnerable(tag.getBooleanOr("Invulnerable", this.horizonInvulnerable));
            this.setPortalCooldown(tag.getIntOr("PortalCooldown", 0));
            Tag uuidTag = tag.get("UUID");
            if (uuidTag != null) {
                UUID parsed = HorizonNbt.getUuid(uuidTag);
                if (parsed != null) this.setUUID(parsed);
            }
            Tag customNameTag = tag.get("CustomName");
            if (customNameTag != null) {
                Component parsed = HorizonNbt.parseCustomName(customNameTag);
                if (parsed != null) this.setCustomName(parsed);
            }
            this.setCustomNameVisible(tag.getBooleanOr("CustomNameVisible", false));
            this.setSilent(tag.getBooleanOr("Silent", false));
            this.setNoGravity(tag.getBooleanOr("NoGravity", false));
            this.setGlowingTag(tag.getBooleanOr("Glowing", false));
            this.setTicksFrozen(tag.getIntOr("TicksFrozen", 0));
            if (tag.contains("Tags")) {
                this.horizonTags.clear();
                ListTag list = tag.getListOrEmpty("Tags");
                int max = Math.min(list.size(), 1024);
                for (int i = 0; i < max; i++) {
                    String t = list.getStringOr(i, "");
                    if (!t.isEmpty()) this.horizonTags.add(t);
                }
            }
            this.readAdditionalSaveData(tag);
        } catch (Throwable ignored) {
            // best-effort load: partial or malformed NBT must never crash a mod query
        }
    }

    protected void addAdditionalSaveData(CompoundTag tag) {}
    protected void readAdditionalSaveData(CompoundTag tag) {}

    @Override public boolean equals(Object o) { return o instanceof Entity e && e.id == this.id; }
    @Override public int hashCode() { return this.id; }
}
