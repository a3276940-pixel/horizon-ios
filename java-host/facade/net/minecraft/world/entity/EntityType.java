package net.minecraft.world.entity;

import java.util.Optional;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderSet;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.tags.TagKey;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.entity.EntityTypeTest;
import net.minecraft.world.level.storage.loot.LootTable;
import net.minecraft.world.phys.AABB;

/**
 * FACADE EntityType: a canonical registry type backed by Horizon's entity-type facts (dimensions,
 * category, fire immunity). Static {@code EntityType.*} constants are filled by {@code
 * HorizonEntities}; the world snapshot configures every type from {@code entity-types.json}.
 */
public class EntityType<T extends Entity> implements EntityTypeTest<Entity, T> {
    private String horizonId = "minecraft:unknown";
    private float horizonWidth = 0.6F;
    private float horizonHeight = 1.8F;
    private float horizonEyeHeight = 1.62F;
    private MobCategory horizonCategory = MobCategory.MISC;
    private boolean horizonFireImmune;
    private Class<? extends Entity> horizonBaseClass = Entity.class;

    public EntityType() {}
    public EntityType(String id, float width, float height, float eyeHeight, MobCategory category, boolean fireImmune) {
        this.horizon$configure(id, width, height, eyeHeight, category, fireImmune);
    }

    public void horizon$configure(String id, float width, float height, float eyeHeight,
                                  MobCategory category, boolean fireImmune) {
        this.horizonId = id == null ? "minecraft:unknown" : id;
        this.horizonWidth = width > 0.0F ? width : 0.6F;
        this.horizonHeight = height > 0.0F ? height : 1.8F;
        this.horizonEyeHeight = eyeHeight >= 0.0F ? eyeHeight : this.horizonHeight * 0.85F;
        this.horizonCategory = category != null ? category : MobCategory.MISC;
        this.horizonFireImmune = fireImmune;
        Class<? extends Entity> mappedBase = dev.horizon.facade.HorizonEntityFactory.entityClass(this.horizonId);
        this.horizonBaseClass = mappedBase != null ? mappedBase
            : ("minecraft:player".equals(this.horizonId) ? Player.class : Entity.class);
    }

    public String horizon$id() { return this.horizonId; }

    public static ResourceLocation getKey(EntityType<?> type) {
        return type == null ? null : ResourceLocation.tryParse(type.horizonId);
    }

    public static Optional<EntityType<?>> byString(String id) {
        return dev.horizon.facade.HorizonEntities.byString(id);
    }

    public float getWidth() { return this.horizonWidth; }
    public float getHeight() { return this.horizonHeight; }
    public EntityDimensions getDimensions() {
        return new EntityDimensions(this.horizonWidth, this.horizonHeight, this.horizonEyeHeight, null, false);
    }
    public EntityDimensions getDimensions(Pose pose) { return this.getDimensions(); }
    public MobCategory getCategory() { return this.horizonCategory; }
    public boolean fireImmune() { return this.horizonFireImmune; }
    public boolean canSummon() { return true; }
    public boolean canSerialize() { return true; }
    public boolean canSpawnFarFromPlayer() { return false; }
    public int clientTrackingRange() { return 10; }
    public int updateInterval() { return 3; }
    public boolean trackDeltas() { return true; }
    public boolean onlyOpCanSetNbt() { return false; }
    public String getDescriptionId() { return "entity." + this.horizonId.replace(':', '.'); }
    public Component getDescription() { return Component.translatable(this.getDescriptionId()); }
    @Override public String toString() { return this.getDescriptionId(); }
    public String toShortString() {
        String id = this.getDescriptionId();
        int dot = id.lastIndexOf('.');
        return dot == -1 ? id : id.substring(dot + 1);
    }
    public Optional<ResourceKey<LootTable>> getDefaultLootTable() { return Optional.empty(); }
    public AABB getSpawnAABB(double x, double y, double z) {
        return this.getDimensions().makeBoundingBox(x, y, z);
    }
    public boolean is(TagKey<EntityType<?>> tag) { return false; }
    @SuppressWarnings("rawtypes")
    public boolean is(HolderSet holderSet) { return false; }
    @SuppressWarnings("unchecked")
    @Override public T tryCast(Entity entity) {
        return entity != null && entity.getType() == this ? (T) entity : null;
    }
    @Override public Class<? extends Entity> getBaseClass() { return this.horizonBaseClass; }
    @SuppressWarnings({"unchecked", "rawtypes"})
    public Holder.Reference<EntityType<?>> builtInRegistryHolder() {
        Object h = BuiltInRegistries.ENTITY_TYPE.wrapAsHolder(this);
        return (Holder.Reference<EntityType<?>>) h;
    }
    public T create(Level level, EntitySpawnReason reason) { return null; }
}
