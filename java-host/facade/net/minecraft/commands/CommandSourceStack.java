package net.minecraft.commands;

import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.brigadier.exceptions.SimpleCommandExceptionType;
import net.minecraft.core.RegistryAccess;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.Vec2;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE CommandSourceStack: the execution context command/component code passes around.
 * Horizon's client facade has no server command dispatcher, so this is the minimal context
 * selector resolution and chat-component resolution need: level, position, rotation, entity,
 * registry access and permission level.
 */
public class CommandSourceStack {
    private static final SimpleCommandExceptionType ERROR_NOT_ENTITY =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.notfound.entity"));
    private static final SimpleCommandExceptionType ERROR_NOT_PLAYER =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.notfound.player"));

    private final Level level;
    private final Vec3 worldPosition;
    private final Vec2 rotation;
    private final Entity entity;
    private final int permissionLevel;
    private final String textName;
    private final boolean silent;

    public CommandSourceStack(Level level, Vec3 position, Vec2 rotation, Entity entity, int permissionLevel) {
        this.level = level;
        this.worldPosition = position == null ? Vec3.ZERO : position;
        this.rotation = rotation == null ? Vec2.ZERO : rotation;
        this.entity = entity;
        this.permissionLevel = permissionLevel;
        this.textName = null;
        this.silent = false;
    }

    public CommandSourceStack(Level level, Vec3 position, Vec2 rotation, Entity entity) {
        this(level, position, rotation, entity, 4);
    }

    public CommandSourceStack(Level level, Vec3 position, Entity entity) {
        this(level, position, Vec2.ZERO, entity, 4);
    }

    public CommandSourceStack(Level level, Vec3 position) {
        this(level, position, Vec2.ZERO, null, 4);
    }

    private CommandSourceStack(Level level, Vec3 worldPosition, Vec2 rotation, Entity entity, int permissionLevel,
                               String textName, boolean silent) {
        this.level = level;
        this.worldPosition = worldPosition;
        this.rotation = rotation;
        this.entity = entity;
        this.permissionLevel = permissionLevel;
        this.textName = textName;
        this.silent = silent;
    }

    public Level getLevel() {
        return this.level;
    }

    public Vec3 getPosition() {
        return this.worldPosition;
    }

    public Vec2 getRotation() {
        return this.rotation;
    }

    public Entity getEntity() {
        return this.entity;
    }

    public Entity getEntityOrException() throws CommandSyntaxException {
        if (this.entity == null) throw ERROR_NOT_ENTITY.create();
        return this.entity;
    }

    public Player getPlayer() {
        return this.entity instanceof Player player ? player : null;
    }

    public Player getPlayerOrException() throws CommandSyntaxException {
        if (this.entity instanceof Player player) return player;
        throw ERROR_NOT_PLAYER.create();
    }

    public boolean isPlayer() {
        return this.entity instanceof Player;
    }

    public RegistryAccess registryAccess() {
        if (this.level != null) {
            try {
                RegistryAccess access = this.level.registryAccess();
                if (access != null) return access;
            } catch (Throwable ignored) {
                // fall through to the empty registry view
            }
        }
        return RegistryAccess.EMPTY;
    }

    public boolean hasPermission(int level) {
        return this.permissionLevel >= level;
    }

    public FeatureFlagSet enabledFeatures() {
        return FeatureFlagSet.of();
    }

    public String getTextName() {
        if (this.textName != null) return this.textName;
        if (this.entity != null) return this.entity.getScoreboardName();
        return "Server";
    }

    public Component getDisplayName() {
        if (this.entity != null) return this.entity.getDisplayName();
        return Component.literal(this.getTextName());
    }

    public boolean isSilent() {
        return this.silent;
    }

    public CommandSourceStack withLevel(Level level) {
        return new CommandSourceStack(level, this.worldPosition, this.rotation, this.entity, this.permissionLevel,
            this.textName, this.silent);
    }

    public CommandSourceStack withPosition(Vec3 position) {
        return new CommandSourceStack(this.level, position == null ? Vec3.ZERO : position, this.rotation, this.entity,
            this.permissionLevel, this.textName, this.silent);
    }

    public CommandSourceStack withPosition(double x, double y, double z) {
        return this.withPosition(new Vec3(x, y, z));
    }

    public CommandSourceStack withRotation(Vec2 rotation) {
        return new CommandSourceStack(this.level, this.worldPosition, rotation == null ? Vec2.ZERO : rotation,
            this.entity, this.permissionLevel, this.textName, this.silent);
    }

    public CommandSourceStack withEntity(Entity entity) {
        return new CommandSourceStack(this.level, this.worldPosition, this.rotation, entity,
            this.permissionLevel, this.textName, this.silent);
    }

    public CommandSourceStack withPermission(int permissionLevel) {
        return new CommandSourceStack(this.level, this.worldPosition, this.rotation, this.entity,
            permissionLevel, this.textName, this.silent);
    }

    public CommandSourceStack withMaximumPermission(int permissionLevel) {
        return this.withPermission(Math.max(this.permissionLevel, permissionLevel));
    }

    public CommandSourceStack withSuppressedOutput() {
        return new CommandSourceStack(this.level, this.worldPosition, this.rotation, this.entity,
            this.permissionLevel, this.textName, true);
    }
}
