package net.minecraft.commands.arguments.selector;

import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.brigadier.exceptions.DynamicCommandExceptionType;
import com.mojang.brigadier.exceptions.SimpleCommandExceptionType;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.function.BiConsumer;
import java.util.function.Function;
import java.util.function.Predicate;
import net.minecraft.advancements.critereon.MinMaxBounds;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.entity.EntityTypeTest;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE EntitySelector: a compiled target selector. Resolution filters the facade level's
 * entity snapshot (name, UUID, type, position box, distance, sort/limit, custom predicates).
 */
public class EntitySelector {
    public static final int INFINITE = Integer.MAX_VALUE;
    public static final BiConsumer<Vec3, List<? extends Entity>> ORDER_ARBITRARY = (pos, list) -> {
    };
    public static final EntityTypeTest<Entity, Entity> ANY_TYPE = new EntityTypeTest<Entity, Entity>() {
        @Override
        public Entity tryCast(Entity entity) {
            return entity;
        }

        @Override
        public Class<? extends Entity> getBaseClass() {
            return Entity.class;
        }
    };

    private static final SimpleCommandExceptionType ERROR_ENTITY_NOT_FOUND =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.notfound.entity"));
    private static final SimpleCommandExceptionType ERROR_PLAYER_NOT_FOUND =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.notfound.player"));
    private static final SimpleCommandExceptionType ERROR_NOT_SINGLE_ENTITY =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.toomany"));
    private static final SimpleCommandExceptionType ERROR_NOT_SINGLE_PLAYER =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.toomany"));
    private static final SimpleCommandExceptionType ERROR_SELECTORS_NOT_ALLOWED =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.selector.not_allowed"));
    private static final DynamicCommandExceptionType ERROR_NOT_SINGLE =
        new DynamicCommandExceptionType(o -> Component.translatable("argument.entity.toomany", o));

    private int maxResults;
    private boolean includesEntities;
    private boolean worldLimited;
    private List<Predicate<Entity>> contextFreePredicates;
    private MinMaxBounds.Doubles range;
    private Function<Vec3, Vec3> position;
    private AABB aabb;
    private BiConsumer<Vec3, List<? extends Entity>> order;
    private boolean currentEntity;
    private String playerName;
    private UUID entityUUID;
    private EntityTypeTest<Entity, ?> type;
    private boolean usesSelector;

    EntitySelector(int maxResults, boolean includesEntities, boolean worldLimited,
                   List<Predicate<Entity>> contextFreePredicates, MinMaxBounds.Doubles range,
                   Function<Vec3, Vec3> position, AABB aabb,
                   BiConsumer<Vec3, List<? extends Entity>> order, boolean currentEntity,
                   String playerName, UUID entityUUID, EntityType<?> type, boolean usesSelector) {
        this.maxResults = maxResults;
        this.includesEntities = includesEntities;
        this.worldLimited = worldLimited;
        this.contextFreePredicates = contextFreePredicates == null ? List.of() : contextFreePredicates;
        this.range = range == null ? MinMaxBounds.Doubles.ANY : range;
        this.position = position == null ? vec -> vec : position;
        this.aabb = aabb;
        this.order = order == null ? ORDER_ARBITRARY : order;
        this.currentEntity = currentEntity;
        this.playerName = playerName;
        this.entityUUID = entityUUID;
        this.type = type;
        this.usesSelector = usesSelector;
    }

    public int getMaxResults() {
        return this.maxResults;
    }

    public boolean includesEntities() {
        return this.includesEntities;
    }

    public boolean isSelfSelector() {
        return this.currentEntity;
    }

    public boolean isCurrentEntity() {
        return this.currentEntity;
    }

    public boolean isWorldLimited() {
        return this.worldLimited;
    }

    public boolean usesSelector() {
        return this.usesSelector;
    }

    public MinMaxBounds.Doubles getRange() {
        return this.range;
    }

    public Function<Vec3, Vec3> getPosition() {
        return this.position;
    }

    public AABB getAabb() {
        return this.aabb;
    }

    public BiConsumer<Vec3, List<? extends Entity>> getOrder() {
        return this.order;
    }

    public String getPlayerName() {
        return this.playerName;
    }

    public UUID getEntityUUID() {
        return this.entityUUID;
    }

    public EntityTypeTest<Entity, ?> getType() {
        return this.type;
    }

    public int getResultLimit() {
        return this.maxResults;
    }

    void checkPermissions(CommandSourceStack source) throws CommandSyntaxException {
        if (this.usesSelector && !source.hasPermission(2)) {
            throw ERROR_SELECTORS_NOT_ALLOWED.create();
        }
    }

    public Entity findSingleEntity(CommandSourceStack source) throws CommandSyntaxException {
        List<? extends Entity> found = this.findEntities(source);
        if (found.isEmpty()) throw ERROR_ENTITY_NOT_FOUND.create();
        if (found.size() > 1) throw ERROR_NOT_SINGLE_ENTITY.create();
        return found.get(0);
    }

    public List<? extends Entity> findEntities(CommandSourceStack source) throws CommandSyntaxException {
        this.checkPermissions(source);
        if (this.maxResults == 0) return List.of();
        Vec3 origin = this.position.apply(source.getPosition());
        AABB area = this.getAbsoluteAabb(origin);
        Predicate<Entity> predicate = this.getPredicate(origin, area, source.enabledFeatures());
        List<Entity> result = new ArrayList<>();
        if (this.currentEntity) {
            Entity entity = source.getEntity();
            if (entity == null) return List.of();
            if (this.includesEntities) {
                if (predicate.test(entity)) result.add(entity);
            } else if (entity instanceof Player && predicate.test(entity)) {
                result.add(entity);
            }
            if (result.isEmpty()) return result;
            return this.sortAndLimit(origin, result);
        }
        Level level = source.getLevel();
        if (level == null) return List.of();
        if (!this.includesEntities) {
            if (this.entityUUID != null) {
                Entity entity = level.getEntity(this.entityUUID);
                if (entity instanceof Player player && !player.isRemoved() && predicate.test(player)) result.add(player);
            } else if (this.playerName != null) {
                for (Player player : level.players()) {
                    if (!player.isRemoved() && matchesName(player, this.playerName) && predicate.test(player)) result.add(player);
                }
            } else {
                for (Player player : level.players()) {
                    if (!player.isRemoved() && predicate.test(player)) result.add(player);
                }
            }
            return this.sortAndLimit(origin, result);
        }
        if (this.entityUUID != null) {
            Entity entity = level.getEntity(this.entityUUID);
            if (entity != null && !entity.isRemoved() && predicate.test(entity)) result.add(entity);
        } else if (this.playerName != null) {
            for (Entity entity : level.getAllEntities()) {
                if (!entity.isRemoved() && matchesName(entity, this.playerName) && predicate.test(entity)) {
                    result.add(entity);
                }
            }
        } else {
            for (Entity entity : level.getAllEntities()) {
                if (!entity.isRemoved() && predicate.test(entity)) result.add(entity);
            }
        }
        return this.sortAndLimit(origin, result);
    }

    public Player findSinglePlayer(CommandSourceStack source) throws CommandSyntaxException {
        List<? extends Player> players = this.findPlayers(source);
        if (players.isEmpty()) throw ERROR_PLAYER_NOT_FOUND.create();
        if (players.size() > 1) throw ERROR_NOT_SINGLE_PLAYER.create();
        return players.get(0);
    }

    public List<? extends Player> findPlayers(CommandSourceStack source) throws CommandSyntaxException {
        this.checkPermissions(source);
        if (this.maxResults == 0) return List.of();
        Vec3 origin = this.position.apply(source.getPosition());
        AABB area = this.getAbsoluteAabb(origin);
        Predicate<Entity> predicate = this.getPredicate(origin, area, source.enabledFeatures());
        List<Player> players = new ArrayList<>();
        if (this.currentEntity) {
            Entity entity = source.getEntity();
            if (entity instanceof Player player && predicate.test(player)) players.add(player);
            return this.limitPlayers(players);
        }
        Level level = source.getLevel();
        if (level == null) return List.of();
        if (this.entityUUID != null) {
            Entity entity = level.getEntity(this.entityUUID);
            if (entity instanceof Player player && !player.isRemoved() && predicate.test(player)) players.add(player);
        } else if (this.playerName != null) {
            for (Player player : level.players()) {
                if (!player.isRemoved() && matchesName(player, this.playerName) && predicate.test(player)) players.add(player);
            }
        } else {
            for (Player player : level.players()) {
                if (!player.isRemoved() && predicate.test(player)) players.add(player);
            }
        }
        List<? extends Entity> sorted = this.sortAndLimit(origin, players);
        List<Player> out = new ArrayList<>();
        for (Entity entity : sorted) {
            if (entity instanceof Player player) out.add(player);
        }
        return out;
    }

    private List<? extends Player> limitPlayers(List<Player> players) {
        if (players.size() > this.maxResults) {
            return new ArrayList<>(players.subList(0, Math.max(0, this.maxResults)));
        }
        return players;
    }

    private static boolean matchesName(Entity entity, String name) {
        if (name == null) return false;
        String scoreboard = entity.getScoreboardName();
        if (scoreboard != null && scoreboard.equalsIgnoreCase(name)) return true;
        String display = entity.getName() != null ? entity.getName().getString() : null;
        return display != null && display.equalsIgnoreCase(name);
    }

    public AABB getAbsoluteAabb(Vec3 pos) {
        return this.aabb == null ? null : this.aabb.move(pos);
    }

    public Predicate<Entity> getPredicate(Vec3 pos, AABB area, FeatureFlagSet featureFlags) {
        Predicate<Entity> predicate = entity -> true;
        if (this.contextFreePredicates != null) {
            for (Predicate<Entity> part : this.contextFreePredicates) {
                if (part != null) predicate = predicate.and(part);
            }
        }
        if (this.type != null) {
            EntityTypeTest<Entity, ?> test = this.type;
            predicate = predicate.and(entity -> test.tryCast(entity) != null);
        }
        if (area != null) {
            predicate = predicate.and(entity -> area.intersects(entity.getBoundingBox()));
        }
        if (this.range != null && !this.range.isAny()) {
            predicate = predicate.and(entity -> this.range.matchesSqr(entity.distanceToSqr(pos)));
        }
        return predicate;
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private List<? extends Entity> sortAndLimit(Vec3 pos, List<? extends Entity> list) {
        if (list.isEmpty()) return list;
        BiConsumer order = this.order;
        if (order != null) {
            try {
                order.accept(pos, list);
            } catch (Throwable ignored) {
                // a caller-supplied order must not crash selector resolution
            }
        }
        if (list.size() > this.maxResults) {
            return new ArrayList<>(list.subList(0, Math.max(0, this.maxResults)));
        }
        return list;
    }

    private Component joinNames(List<? extends Entity> entities) {
        StringBuilder builder = new StringBuilder();
        for (int i = 0; i < entities.size(); i++) {
            if (i > 0) builder.append(", ");
            Entity entity = entities.get(i);
            builder.append(entity.getName().getString());
        }
        return Component.literal(builder.toString());
    }
}
