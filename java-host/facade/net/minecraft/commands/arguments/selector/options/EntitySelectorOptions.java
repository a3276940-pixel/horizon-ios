package net.minecraft.commands.arguments.selector.options;

import com.mojang.brigadier.StringReader;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.brigadier.exceptions.DynamicCommandExceptionType;
import com.mojang.brigadier.exceptions.SimpleCommandExceptionType;
import com.mojang.brigadier.suggestion.SuggestionsBuilder;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.function.BiConsumer;
import java.util.function.Predicate;
import net.minecraft.advancements.critereon.MinMaxBounds;
import net.minecraft.advancements.critereon.WrappedMinMaxBounds;
import net.minecraft.commands.arguments.selector.EntitySelector;
import net.minecraft.commands.arguments.selector.EntitySelectorParser;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.NbtUtils;
import net.minecraft.nbt.TagParser;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.GameType;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE EntitySelectorOptions: the selector option table ([name=...], [type=...], ...).
 * Fabric's command API widens/uses {@link #register} and {@link Modifier}; all vanilla
 * option names parse syntactically, with supported options filtering and the rest recorded
 * as harmless predicates.
 */
public class EntitySelectorOptions {
    private static final Map<String, Option> OPTIONS = new HashMap<>();

    public static final DynamicCommandExceptionType ERROR_UNKNOWN_OPTION =
        new DynamicCommandExceptionType(o -> Component.translatable("argument.entity.options.unknown", o));
    public static final DynamicCommandExceptionType ERROR_INAPPLICABLE_OPTION =
        new DynamicCommandExceptionType(o -> Component.translatable("argument.entity.options.inapplicable", o));
    public static final SimpleCommandExceptionType ERROR_RANGE_NEGATIVE =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.options.range.negative"));
    public static final SimpleCommandExceptionType ERROR_LEVEL_NEGATIVE =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.options.level.negative"));
    public static final SimpleCommandExceptionType ERROR_LIMIT_TOO_SMALL =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.options.limit.toosmall"));
    public static final DynamicCommandExceptionType ERROR_SORT_UNKNOWN =
        new DynamicCommandExceptionType(o -> Component.translatable("argument.entity.options.sort.unknown", o));
    public static final DynamicCommandExceptionType ERROR_GAME_MODE_INVALID =
        new DynamicCommandExceptionType(o -> Component.translatable("argument.entity.options.gamemode.invalid", o));
    public static final DynamicCommandExceptionType ERROR_ENTITY_TYPE_INVALID =
        new DynamicCommandExceptionType(o -> Component.translatable("argument.entity.options.type.invalid", o));

    private static final SimpleCommandExceptionType ERROR_INVALID_VALUE =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.options.invalid"));

    static {
        bootStrap();
    }

    public EntitySelectorOptions() {
    }

    public static void register(String name, Modifier modifier, Predicate<EntitySelectorParser> canUse, Component description) {
        if (name != null && modifier != null) {
            OPTIONS.put(name, new Option(modifier, canUse == null ? parser -> true : canUse,
                description == null ? Component.empty() : description));
        }
    }

    public static boolean hasOption(String name) {
        return name != null && OPTIONS.containsKey(name);
    }

    public static void bootStrap() {
        if (!OPTIONS.isEmpty()) return;

        register("name", parser -> {
            boolean invert = parser.shouldInvertValue();
            StringReader reader = parser.getReader();
            String value = readStringValue(reader);
            if (invert) parser.setHasNameNotEquals(true);
            else parser.setHasNameEquals(true);
            parser.addPredicate(entity -> {
                String display = entity.getName() != null ? entity.getName().getString() : "";
                String scoreboard = entity.getScoreboardName();
                boolean matches = display.equals(value) || (scoreboard != null && scoreboard.equals(value));
                return invert != matches;
            });
        }, parser -> !parser.hasNameEquals() && !parser.hasNameNotEquals(),
            Component.translatable("argument.entity.options.name.description"));

        register("distance", parser -> {
            MinMaxBounds.Doubles bounds = MinMaxBounds.Doubles.fromReader(parser.getReader());
            if (isNegative(bounds)) throw ERROR_RANGE_NEGATIVE.createWithContext(parser.getReader());
            parser.setWorldLimited();
            parser.setDistance(bounds);
        }, parser -> parser.getDistance().isAny(),
            Component.translatable("argument.entity.options.distance.description"));

        register("level", parser -> {
            MinMaxBounds.Ints bounds = MinMaxBounds.Ints.fromReader(parser.getReader());
            if ((bounds.min().isPresent() && bounds.min().get() < 0)
                    || (bounds.max().isPresent() && bounds.max().get() < 0)) {
                throw ERROR_LEVEL_NEGATIVE.createWithContext(parser.getReader());
            }
            parser.setLevel(bounds);
            parser.addPredicate(entity -> bounds.isAny()
                || (entity instanceof Player player && bounds.matches(player.experienceLevel)));
        }, parser -> parser.getLevel().isAny(),
            Component.translatable("argument.entity.options.level.description"));

        register("x", parser -> {
            parser.setWorldLimited();
            parser.setX(parser.getReader().readDouble());
        }, parser -> parser.getX() == null, Component.translatable("argument.entity.options.x.description"));

        register("y", parser -> {
            parser.setWorldLimited();
            parser.setY(parser.getReader().readDouble());
        }, parser -> parser.getY() == null, Component.translatable("argument.entity.options.y.description"));

        register("z", parser -> {
            parser.setWorldLimited();
            parser.setZ(parser.getReader().readDouble());
        }, parser -> parser.getZ() == null, Component.translatable("argument.entity.options.z.description"));

        register("dx", parser -> {
            parser.setWorldLimited();
            parser.setDeltaX(parser.getReader().readDouble());
        }, parser -> parser.getDeltaX() == null, Component.translatable("argument.entity.options.dx.description"));

        register("dy", parser -> {
            parser.setWorldLimited();
            parser.setDeltaY(parser.getReader().readDouble());
        }, parser -> parser.getDeltaY() == null, Component.translatable("argument.entity.options.dy.description"));

        register("dz", parser -> {
            parser.setWorldLimited();
            parser.setDeltaZ(parser.getReader().readDouble());
        }, parser -> parser.getDeltaZ() == null, Component.translatable("argument.entity.options.dz.description"));

        register("x_rotation", parser -> parser.setRotX(WrappedMinMaxBounds.fromReader(parser.getReader(), false)),
            parser -> parser.getRotX() == null, Component.translatable("argument.entity.options.x_rotation.description"));

        register("y_rotation", parser -> parser.setRotY(WrappedMinMaxBounds.fromReader(parser.getReader(), false)),
            parser -> parser.getRotY() == null, Component.translatable("argument.entity.options.y_rotation.description"));

        register("limit", parser -> {
            int limit = parser.getReader().readInt();
            if (limit <= 0) throw ERROR_LIMIT_TOO_SMALL.createWithContext(parser.getReader());
            parser.setMaxResults(limit);
            parser.setLimited(true);
        }, parser -> !parser.isLimited(), Component.translatable("argument.entity.options.limit.description"));

        register("sort", parser -> {
            String sort = readUnquotedValue(parser.getReader());
            if (sort.isEmpty()) throw ERROR_SORT_UNKNOWN.createWithContext(parser.getReader(), sort);
            switch (sort) {
                case "nearest" -> parser.setOrder(EntitySelectorOptions::sortNearest);
                case "furthest" -> parser.setOrder(EntitySelectorOptions::sortFurthest);
                case "random" -> parser.setOrder(EntitySelectorOptions::sortRandom);
                case "arbitrary" -> parser.setOrder(EntitySelector.ORDER_ARBITRARY);
                default -> throw ERROR_SORT_UNKNOWN.createWithContext(parser.getReader(), sort);
            }
            parser.setSorted(true);
        }, parser -> !parser.isSorted(), Component.translatable("argument.entity.options.sort.description"));

        register("gamemode", parser -> {
            boolean invert = parser.shouldInvertValue();
            String mode = readUnquotedValue(parser.getReader());
            GameType gameType = null;
            for (GameType candidate : GameType.values()) {
                if (candidate.name().equalsIgnoreCase(mode)) {
                    gameType = candidate;
                    break;
                }
            }
            if (gameType == null) throw ERROR_GAME_MODE_INVALID.createWithContext(parser.getReader(), mode);
            if (invert) parser.setHasGamemodeNotEquals(true);
            else parser.setHasGamemodeEquals(true);
            GameType target = gameType;
            parser.addPredicate(entity -> entity instanceof Player player && (invert != (gamemodeOf(player) == target)));
        }, parser -> !parser.hasGamemodeEquals() && !parser.hasGamemodeNotEquals(),
            Component.translatable("argument.entity.options.gamemode.description"));

        register("team", parser -> {
            boolean invert = parser.shouldInvertValue();
            readUnquotedValue(parser.getReader());
            if (invert) parser.setHasTeamNotEquals(true);
            else parser.setHasTeamEquals(true);
            parser.addPredicate(entity -> true);
        }, parser -> !parser.hasTeamEquals() && !parser.hasTeamNotEquals(),
            Component.translatable("argument.entity.options.team.description"));

        register("type", parser -> {
            boolean invert = parser.shouldInvertValue();
            boolean tag = parser.isTag();
            String id = readUnquotedValue(parser.getReader());
            if (id.isEmpty()) throw ERROR_ENTITY_TYPE_INVALID.createWithContext(parser.getReader(), id);
            if (tag) {
                if (invert) parser.setTypeLimitedInversely();
                parser.addPredicate(entity -> invert);
            } else {
                net.minecraft.resources.ResourceLocation location = net.minecraft.resources.ResourceLocation.tryParse(id);
                if (location == null) throw ERROR_ENTITY_TYPE_INVALID.createWithContext(parser.getReader(), id);
                EntityType<?> type = EntityType.byString(id)
                    .orElseGet(() -> dev.horizon.facade.HorizonEntities.type(location.toString()));
                parser.limitToType(type);
                if (invert) parser.setTypeLimitedInversely();
                parser.addPredicate(entity -> invert != (entity.getType() == type));
            }
        }, parser -> !parser.isTypeLimited(), Component.translatable("argument.entity.options.type.description"));

        register("tag", parser -> {
            boolean invert = parser.shouldInvertValue();
            String tag = readUnquotedValue(parser.getReader());
            parser.addPredicate(entity -> invert != (entity.getTags() != null && entity.getTags().contains(tag)));
        }, parser -> true, Component.translatable("argument.entity.options.tag.description"));

        register("nbt", parser -> {
            boolean invert = parser.shouldInvertValue();
            String snbt = readBalanced(parser.getReader(), '{', '}');
            CompoundTag pattern;
            try {
                pattern = TagParser.parseCompoundFully(snbt);
            } catch (CommandSyntaxException e) {
                throw ERROR_INVALID_VALUE.createWithContext(parser.getReader());
            }
            parser.addPredicate(entity -> {
                boolean matches;
                try {
                    CompoundTag actual = entity.saveWithoutId(new CompoundTag());
                    matches = NbtUtils.compareNbt(pattern, actual, true);
                } catch (Throwable ignored) {
                    matches = false;
                }
                return invert != matches;
            });
        }, parser -> true, Component.translatable("argument.entity.options.nbt.description"));

        register("scores", parser -> {
            parser.shouldInvertValue();
            readBalanced(parser.getReader(), '{', '}');
            parser.setHasScores(true);
            parser.addPredicate(entity -> true);
        }, parser -> !parser.hasScores(), Component.translatable("argument.entity.options.scores.description"));

        register("advancements", parser -> {
            parser.shouldInvertValue();
            readBalanced(parser.getReader(), '{', '}');
            parser.setHasAdvancements(true);
            parser.addPredicate(entity -> true);
        }, parser -> !parser.hasAdvancements(),
            Component.translatable("argument.entity.options.advancements.description"));

        register("predicate", parser -> {
            parser.shouldInvertValue();
            readUnquotedValue(parser.getReader());
            parser.addPredicate(entity -> true);
        }, parser -> true, Component.translatable("argument.entity.options.predicate.description"));
    }

    public static Modifier get(EntitySelectorParser parser, String name, int position) throws CommandSyntaxException {
        Option option = OPTIONS.get(name);
        if (option == null) {
            throw ERROR_UNKNOWN_OPTION.createWithContext(parser.getReader(), name);
        }
        if (!option.canUse().test(parser)) {
            throw ERROR_INAPPLICABLE_OPTION.createWithContext(parser.getReader(), name);
        }
        return option.modifier();
    }

    public static void suggestNames(EntitySelectorParser parser, SuggestionsBuilder builder) {
        if (builder == null) return;
        String prefix = builder.getRemaining() == null ? "" : builder.getRemaining().toLowerCase(Locale.ROOT);
        for (String name : OPTIONS.keySet()) {
            if (name.toLowerCase(Locale.ROOT).startsWith(prefix)) builder.suggest(name);
        }
    }

    private static boolean isNegative(MinMaxBounds.Doubles bounds) {
        return (bounds.min().isPresent() && bounds.min().get() < 0.0)
            || (bounds.max().isPresent() && bounds.max().get() < 0.0);
    }

    private static String readUnquotedValue(StringReader reader) {
        reader.skipWhitespace();
        int start = reader.getCursor();
        while (reader.canRead()) {
            char c = reader.peek();
            if (c == ',' || c == ']' || Character.isWhitespace(c)) break;
            reader.skip();
        }
        return reader.getString().substring(start, reader.getCursor());
    }

    private static String readStringValue(StringReader reader) throws CommandSyntaxException {
        reader.skipWhitespace();
        if (reader.canRead()) {
            char c = reader.peek();
            if (c == '"' || c == '\'') return reader.readQuotedString();
        }
        return readUnquotedValue(reader);
    }

    private static String readBalanced(StringReader reader, char open, char close) throws CommandSyntaxException {
        reader.skipWhitespace();
        if (!reader.canRead() || reader.peek() != open) throw ERROR_INVALID_VALUE.createWithContext(reader);
        int start = reader.getCursor();
        int depth = 0;
        char quote = 0;
        boolean escaped = false;
        while (reader.canRead()) {
            char c = reader.read();
            if (quote != 0) {
                if (escaped) escaped = false;
                else if (c == '\\') escaped = true;
                else if (c == quote) quote = 0;
            } else if (c == '"' || c == '\'') {
                quote = c;
            } else if (c == open) {
                depth++;
            } else if (c == close) {
                depth--;
                if (depth == 0) return reader.getString().substring(start, reader.getCursor());
            }
        }
        throw ERROR_INVALID_VALUE.createWithContext(reader);
    }

    private static GameType gamemodeOf(Player player) {
        if (player instanceof net.minecraft.client.player.LocalPlayer local && local.horizonGameMode != null) {
            return local.horizonGameMode;
        }
        if (player.isSpectator()) return GameType.SPECTATOR;
        if (player.isCreative()) return GameType.CREATIVE;
        return GameType.SURVIVAL;
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static List<Entity> mutable(List<? extends Entity> list) {
        return (List) list;
    }

    private static void sortNearest(Vec3 pos, List<? extends Entity> list) {
        if (pos == null || list == null || list.size() < 2) return;
        List<Entity> entities = mutable(list);
        entities.sort(Comparator.comparingDouble(entity -> entity.distanceToSqr(pos)));
    }

    private static void sortFurthest(Vec3 pos, List<? extends Entity> list) {
        if (pos == null || list == null || list.size() < 2) return;
        List<Entity> entities = mutable(list);
        entities.sort(Comparator.comparingDouble((Entity entity) -> entity.distanceToSqr(pos)).reversed());
    }

    private static void sortRandom(Vec3 pos, List<? extends Entity> list) {
        if (list == null || list.size() < 2) return;
        Collections.shuffle(mutable(list));
    }

    @FunctionalInterface
    public interface Modifier {
        void handle(EntitySelectorParser parser) throws CommandSyntaxException;
    }

    public record Option(Modifier modifier, Predicate<EntitySelectorParser> canUse, Component description) {
    }
}
