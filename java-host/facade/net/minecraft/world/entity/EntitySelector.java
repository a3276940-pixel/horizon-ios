package net.minecraft.world.entity;

import java.util.function.Predicate;
import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Player;

/** FACADE EntitySelector: vanilla's entity predicates, evaluated on the facade entity objects. */
public final class EntitySelector {
    public static final Predicate<Entity> ENTITY_STILL_ALIVE = e -> e.isAlive();
    public static final Predicate<Entity> LIVING_ENTITY_STILL_ALIVE =
        e -> e instanceof LivingEntity && e.isAlive();
    public static final Predicate<Entity> ENTITY_NOT_BEING_RIDDEN =
        e -> e.isAlive() && !e.isVehicle() && !e.isPassenger();
    public static final Predicate<Entity> CONTAINER_ENTITY_SELECTOR =
        e -> e instanceof Container && e.isAlive();
    public static final Predicate<Entity> NO_CREATIVE_OR_SPECTATOR =
        e -> !(e instanceof Player p && (p.isCreative() || p.isSpectator())) && !(e instanceof Entity && e.isSpectator());
    public static final Predicate<Entity> NO_SPECTATORS = e -> !e.isSpectator();
    public static final Predicate<Entity> CAN_BE_COLLIDED_WITH = NO_SPECTATORS.and(e -> e.isPickable());
    public static final Predicate<Entity> CAN_BE_PICKED = NO_SPECTATORS.and(e -> e.isPickable());

    private EntitySelector() {}

    public static Predicate<Entity> withinDistance(double x, double y, double z, double distance) {
        double limit = distance * distance;
        return e -> e != null && e.distanceToSqr(x, y, z) <= limit;
    }

    public static Predicate<Entity> pushableBy(Entity pusher) {
        return NO_SPECTATORS.and(e -> e != pusher && e.isPushable()
            && (!(e instanceof Player p) || p.isLocalPlayer()));
    }

    public static Predicate<Entity> notRiding(Entity rider) {
        return e -> {
            Entity vehicle = e.getVehicle();
            while (vehicle != null) {
                if (vehicle == rider) return false;
                vehicle = vehicle.getVehicle();
            }
            return true;
        };
    }
}
