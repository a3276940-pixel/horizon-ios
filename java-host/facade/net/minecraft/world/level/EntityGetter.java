package net.minecraft.world.level;

import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.function.Predicate;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntitySelector;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.entity.EntityTypeTest;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.shapes.BooleanOp;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

/**
 * FACADE EntityGetter: vanilla's default entity query overloads on top of the abstract queries
 * implemented by {@code Level} from Horizon's entity snapshot.
 */
public interface EntityGetter {
    List<Entity> getEntities(Entity except, AABB area, Predicate<? super Entity> filter);

    <T extends Entity> List<T> getEntities(EntityTypeTest<Entity, T> test, AABB area, Predicate<? super T> filter);

    default <T extends Entity> List<T> getEntitiesOfClass(Class<T> type, AABB area, Predicate<? super T> filter) {
        return this.getEntities(EntityTypeTest.forClass(type), area, filter);
    }

    List<? extends Player> players();

    default List<Entity> getEntities(Entity except, AABB area) {
        return this.getEntities(except, area, EntitySelector.NO_SPECTATORS);
    }

    default boolean isUnobstructed(Entity entity, VoxelShape shape) {
        if (shape.isEmpty()) return true;
        for (Entity other : this.getEntities(entity, shape.bounds())) {
            if (other.isRemoved() || !other.blocksBuilding) continue;
            if (entity != null && other.isPassengerOfSameVehicle(entity)) continue;
            if (Shapes.joinIsNotEmpty(shape, Shapes.create(other.getBoundingBox()), BooleanOp.AND)) return false;
        }
        return true;
    }

    default <T extends Entity> List<T> getEntitiesOfClass(Class<T> type, AABB area) {
        return this.getEntitiesOfClass(type, area, EntitySelector.NO_SPECTATORS);
    }

    default List<VoxelShape> getEntityCollisions(Entity entity, AABB area) {
        if (area.getSize() < 1.0E-7) return List.of();
        Predicate<Entity> filter = entity == null
            ? EntitySelector.CAN_BE_COLLIDED_WITH
            : EntitySelector.NO_SPECTATORS.and(e -> e != entity);
        List<Entity> list = this.getEntities(entity, area.inflate(1.0E-7), filter);
        if (list.isEmpty()) return List.of();
        List<VoxelShape> shapes = new ArrayList<>(list.size());
        for (Entity e : list) shapes.add(Shapes.create(e.getBoundingBox()));
        return shapes;
    }

    default Player getNearestPlayer(double x, double y, double z, double distance, Predicate<Entity> filter) {
        double best = -1.0;
        Player found = null;
        for (Player player : this.players()) {
            if (filter != null && !filter.test(player)) continue;
            double dist = player.distanceToSqr(x, y, z);
            if ((distance < 0.0 || dist < distance * distance) && (best == -1.0 || dist < best)) {
                best = dist;
                found = player;
            }
        }
        return found;
    }

    default Player getNearestPlayer(Entity entity, double distance) {
        return this.getNearestPlayer(entity.getX(), entity.getY(), entity.getZ(), distance, false);
    }

    default Player getNearestPlayer(double x, double y, double z, double distance, boolean creative) {
        Predicate<Entity> filter = creative ? EntitySelector.NO_CREATIVE_OR_SPECTATOR : EntitySelector.NO_SPECTATORS;
        return this.getNearestPlayer(x, y, z, distance, filter);
    }

    default boolean hasNearbyAlivePlayer(double x, double y, double z, double distance) {
        double limit = distance * distance;
        for (Player player : this.players()) {
            if (player.isAlive() && !player.isSpectator() && player.distanceToSqr(x, y, z) <= limit) return true;
        }
        return false;
    }

    default Player getPlayerByUUID(UUID uuid) {
        if (uuid == null) return null;
        for (Player player : this.players()) {
            if (uuid.equals(player.getUUID())) return player;
        }
        return null;
    }
}
