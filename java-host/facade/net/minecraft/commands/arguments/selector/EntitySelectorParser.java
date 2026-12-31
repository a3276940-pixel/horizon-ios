package net.minecraft.commands.arguments.selector;

import com.mojang.brigadier.StringReader;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.brigadier.exceptions.DynamicCommandExceptionType;
import com.mojang.brigadier.exceptions.SimpleCommandExceptionType;
import com.mojang.brigadier.suggestion.Suggestions;
import com.mojang.brigadier.suggestion.SuggestionsBuilder;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.function.BiConsumer;
import java.util.function.BiFunction;
import java.util.function.Consumer;
import java.util.function.Predicate;
import java.util.function.ToDoubleFunction;
import net.minecraft.advancements.critereon.MinMaxBounds;
import net.minecraft.advancements.critereon.WrappedMinMaxBounds;
import net.minecraft.commands.arguments.selector.options.EntitySelectorOptions;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE EntitySelectorParser: vanilla-shaped target selector parser (@p/@a/@r/@s/@e/@n,
 * plain player name / UUID, and [key=value,...] options with ! and # value prefixes).
 */
public class EntitySelectorParser {
    private static final char SYNTAX_SELECTOR_START = '@';
    private static final char SYNTAX_OPTIONS_START = '[';
    private static final char SYNTAX_OPTIONS_END = ']';
    private static final char SYNTAX_OPTIONS_KEY_VALUE_SEPARATOR = '=';
    private static final char SYNTAX_OPTIONS_SEPARATOR = ',';
    private static final char SYNTAX_NOT = '!';
    private static final char SYNTAX_TAG = '#';
    private static final char SELECTOR_NEAREST_PLAYER = 'p';
    private static final char SELECTOR_ALL_PLAYERS = 'a';
    private static final char SELECTOR_RANDOM_PLAYERS = 'r';
    private static final char SELECTOR_CURRENT_ENTITY = 's';
    private static final char SELECTOR_ALL_ENTITIES = 'e';
    private static final char SELECTOR_NEAREST_ENTITY = 'n';

    private static final SimpleCommandExceptionType ERROR_INVALID_NAME_OR_UUID =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.invalid"));
    private static final DynamicCommandExceptionType ERROR_UNKNOWN_SELECTOR_TYPE =
        new DynamicCommandExceptionType(o -> Component.translatable("argument.entity.selector.unknown", o));
    private static final SimpleCommandExceptionType ERROR_SELECTORS_NOT_ALLOWED =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.selector.not_allowed"));
    private static final SimpleCommandExceptionType ERROR_MISSING_SELECTOR_TYPE =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.selector.missing"));
    private static final SimpleCommandExceptionType ERROR_EXPECTED_END_OF_OPTIONS =
        new SimpleCommandExceptionType(Component.translatable("argument.entity.options.unterminated"));
    private static final DynamicCommandExceptionType ERROR_EXPECTED_OPTION_VALUE =
        new DynamicCommandExceptionType(o -> Component.translatable("argument.entity.options.valueless", o));

    private static final BiConsumer<Vec3, List<? extends Entity>> ORDER_NEAREST =
        (pos, list) -> sortByDistance(pos, list, true);
    private static final BiConsumer<Vec3, List<? extends Entity>> ORDER_FURTHEST =
        (pos, list) -> sortByDistance(pos, list, false);
    private static final BiConsumer<Vec3, List<? extends Entity>> ORDER_RANDOM =
        (pos, list) -> shuffleEntities(list);
    private static final BiFunction<SuggestionsBuilder, Consumer<SuggestionsBuilder>, CompletableFuture<Suggestions>> SUGGEST_NOTHING =
        (builder, consumer) -> CompletableFuture.completedFuture(builder.build());

    private final StringReader reader;
    private final boolean allowSelectors;
    private int maxResults = EntitySelector.INFINITE;
    private boolean includesEntities;
    private boolean worldLimited;
    private MinMaxBounds.Doubles distance = MinMaxBounds.Doubles.ANY;
    private MinMaxBounds.Ints level = MinMaxBounds.Ints.ANY;
    private Double x;
    private Double y;
    private Double z;
    private Double deltaX;
    private Double deltaY;
    private Double deltaZ;
    private WrappedMinMaxBounds rotX;
    private WrappedMinMaxBounds rotY;
    private final List<Predicate<Entity>> predicates = new ArrayList<>();
    private BiConsumer<Vec3, List<? extends Entity>> order = EntitySelector.ORDER_ARBITRARY;
    private boolean currentEntity;
    private String playerName;
    private int startPosition;
    private UUID entityUUID;
    private BiFunction<SuggestionsBuilder, Consumer<SuggestionsBuilder>, CompletableFuture<Suggestions>> suggestions = SUGGEST_NOTHING;
    private boolean hasNameEquals;
    private boolean hasNameNotEquals;
    private boolean isLimited;
    private boolean isSorted;
    private boolean hasGamemodeEquals;
    private boolean hasGamemodeNotEquals;
    private boolean hasTeamEquals;
    private boolean hasTeamNotEquals;
    private EntityType<?> type;
    private boolean typeInverse;
    private boolean hasScores;
    private boolean hasAdvancements;
    private boolean usesSelectors;
    private boolean predicatesFinalized;
    private final Map<ResourceLocation, Boolean> customFlags = new HashMap<>();

    public EntitySelectorParser(StringReader reader, boolean allowSelectors) {
        this.reader = reader;
        this.allowSelectors = allowSelectors;
    }

    public EntitySelectorParser(StringReader reader) {
        this(reader, true);
    }

    public boolean getCustomFlag(ResourceLocation id) {
        return id != null && Boolean.TRUE.equals(this.customFlags.get(id));
    }

    public void setCustomFlag(ResourceLocation id, boolean value) {
        if (id != null) this.customFlags.put(id, value);
    }

    public EntitySelector getSelector() {
        this.finalizePredicates();
        java.util.function.Function<Vec3, Vec3> positionFunction;
        if (this.x != null || this.y != null || this.z != null) {
            Double fx = this.x;
            Double fy = this.y;
            Double fz = this.z;
            positionFunction = vec -> new Vec3(
                fx != null ? fx : vec.x,
                fy != null ? fy : vec.y,
                fz != null ? fz : vec.z);
        } else {
            positionFunction = vec -> vec;
        }
        AABB box = null;
        if (this.deltaX != null || this.deltaY != null || this.deltaZ != null) {
            box = this.createAabb(
                this.deltaX == null ? 0.0 : this.deltaX,
                this.deltaY == null ? 0.0 : this.deltaY,
                this.deltaZ == null ? 0.0 : this.deltaZ);
        }
        EntityType<?> effectiveType = this.typeInverse ? null : this.type;
        return new EntitySelector(
            this.maxResults,
            this.includesEntities,
            this.worldLimited,
            this.predicates,
            this.distance == null ? MinMaxBounds.Doubles.ANY : this.distance,
            positionFunction,
            box,
            this.order == null ? EntitySelector.ORDER_ARBITRARY : this.order,
            this.currentEntity,
            this.playerName,
            this.entityUUID,
            effectiveType,
            this.usesSelectors);
    }

    private AABB createAabb(double dx, double dy, double dz) {
        return new AABB(
            dx < 0.0 ? dx : 0.0,
            dy < 0.0 ? dy : 0.0,
            dz < 0.0 ? dz : 0.0,
            dx < 0.0 ? 1.0 : dx + 1.0,
            dy < 0.0 ? 1.0 : dy + 1.0,
            dz < 0.0 ? 1.0 : dz + 1.0);
    }

    private void finalizePredicates() {
        if (this.predicatesFinalized) return;
        this.predicatesFinalized = true;
        if (this.rotX != null) {
            this.addPredicate(this.createRotationPredicate(this.rotX, entity -> entity.getXRot()));
        }
        if (this.rotY != null) {
            this.addPredicate(this.createRotationPredicate(this.rotY, entity -> entity.getYRot()));
        }
    }

    private Predicate<Entity> createRotationPredicate(WrappedMinMaxBounds bounds, ToDoubleFunction<Entity> getter) {
        return entity -> bounds.matches((float) getter.applyAsDouble(entity));
    }

    public void parseSelector() throws CommandSyntaxException {
        this.usesSelectors = true;
        if (!this.reader.canRead()) throw ERROR_MISSING_SELECTOR_TYPE.createWithContext(this.reader);
        char kind = this.reader.peek();
        if (kind == SELECTOR_NEAREST_PLAYER) {
            this.reader.skip();
            this.maxResults = 1;
            this.includesEntities = false;
            this.order = ORDER_NEAREST;
        } else if (kind == SELECTOR_ALL_PLAYERS) {
            this.reader.skip();
            this.maxResults = EntitySelector.INFINITE;
            this.includesEntities = false;
            this.order = EntitySelector.ORDER_ARBITRARY;
        } else if (kind == SELECTOR_RANDOM_PLAYERS) {
            this.reader.skip();
            this.maxResults = 1;
            this.includesEntities = false;
            this.order = ORDER_RANDOM;
        } else if (kind == SELECTOR_CURRENT_ENTITY) {
            this.reader.skip();
            this.maxResults = 1;
            this.includesEntities = true;
            this.currentEntity = true;
        } else if (kind == SELECTOR_ALL_ENTITIES) {
            this.reader.skip();
            this.maxResults = EntitySelector.INFINITE;
            this.includesEntities = true;
            this.order = EntitySelector.ORDER_ARBITRARY;
        } else if (kind == SELECTOR_NEAREST_ENTITY) {
            this.reader.skip();
            this.maxResults = 1;
            this.includesEntities = true;
            this.order = ORDER_NEAREST;
        } else {
            throw ERROR_UNKNOWN_SELECTOR_TYPE.createWithContext(this.reader, "@" + kind);
        }
        if (this.reader.canRead() && this.reader.peek() == SYNTAX_OPTIONS_START) {
            this.parseOptions();
        }
    }

    public void parseNameOrUUID() throws CommandSyntaxException {
        if (this.reader.canRead()) {
            String text;
            char c = this.reader.peek();
            if (c == '"' || c == '\'') text = this.reader.readQuotedString();
            else text = this.reader.readUnquotedString();
            if (!text.isEmpty()) {
                if (text.length() == 36) {
                    try {
                        this.entityUUID = UUID.fromString(text);
                        this.includesEntities = false;
                        this.usesSelectors = false;
                        return;
                    } catch (IllegalArgumentException ignored) {
                        // not a UUID: treat as a player name
                    }
                }
                this.playerName = text;
                this.includesEntities = false;
                this.usesSelectors = false;
                return;
            }
        }
        throw ERROR_INVALID_NAME_OR_UUID.createWithContext(this.reader);
    }

    public void parseOptions() throws CommandSyntaxException {
        this.reader.skipWhitespace();
        if (!this.reader.canRead() || this.reader.peek() != SYNTAX_OPTIONS_START) return;
        this.reader.skip();
        this.reader.skipWhitespace();
        if (this.reader.canRead() && this.reader.peek() == SYNTAX_OPTIONS_END) {
            this.reader.skip();
            return;
        }
        while (true) {
            if (!this.reader.canRead()) throw ERROR_EXPECTED_END_OF_OPTIONS.createWithContext(this.reader);
            int optionStart = this.reader.getCursor();
            String key = this.reader.readUnquotedString();
            if (key.isEmpty()) throw ERROR_EXPECTED_OPTION_VALUE.createWithContext(this.reader, key);
            EntitySelectorOptions.Modifier modifier = EntitySelectorOptions.get(this, key, optionStart);
            this.reader.skipWhitespace();
            if (!this.reader.canRead() || this.reader.peek() != SYNTAX_OPTIONS_KEY_VALUE_SEPARATOR) {
                throw ERROR_EXPECTED_OPTION_VALUE.createWithContext(this.reader, key);
            }
            this.reader.skip();
            this.reader.skipWhitespace();
            modifier.handle(this);
            this.reader.skipWhitespace();
            if (!this.reader.canRead()) throw ERROR_EXPECTED_END_OF_OPTIONS.createWithContext(this.reader);
            char c = this.reader.peek();
            if (c == SYNTAX_OPTIONS_SEPARATOR) {
                this.reader.skip();
                this.reader.skipWhitespace();
                continue;
            }
            if (c == SYNTAX_OPTIONS_END) {
                this.reader.skip();
                return;
            }
            throw ERROR_EXPECTED_END_OF_OPTIONS.createWithContext(this.reader);
        }
    }

    public boolean shouldInvertValue() {
        if (this.reader == null) return false;
        this.reader.skipWhitespace();
        if (this.reader.canRead() && this.reader.peek() == SYNTAX_NOT) {
            this.reader.skip();
            return true;
        }
        return false;
    }

    public boolean isTag() {
        if (this.reader == null) return false;
        this.reader.skipWhitespace();
        if (this.reader.canRead() && this.reader.peek() == SYNTAX_TAG) {
            this.reader.skip();
            return true;
        }
        return false;
    }

    public StringReader getReader() {
        return this.reader;
    }

    public void addPredicate(Predicate<Entity> predicate) {
        if (predicate != null) this.predicates.add(predicate);
    }

    public void setWorldLimited() {
        this.worldLimited = true;
    }

    public MinMaxBounds.Doubles getDistance() {
        return this.distance;
    }

    public void setDistance(MinMaxBounds.Doubles distance) {
        this.distance = distance == null ? MinMaxBounds.Doubles.ANY : distance;
    }

    public MinMaxBounds.Ints getLevel() {
        return this.level;
    }

    public void setLevel(MinMaxBounds.Ints level) {
        this.level = level == null ? MinMaxBounds.Ints.ANY : level;
    }

    public WrappedMinMaxBounds getRotX() {
        return this.rotX;
    }

    public void setRotX(WrappedMinMaxBounds rotX) {
        this.rotX = rotX;
    }

    public WrappedMinMaxBounds getRotY() {
        return this.rotY;
    }

    public void setRotY(WrappedMinMaxBounds rotY) {
        this.rotY = rotY;
    }

    public Double getX() {
        return this.x;
    }

    public Double getY() {
        return this.y;
    }

    public Double getZ() {
        return this.z;
    }

    public void setX(double x) {
        this.x = x;
    }

    public void setY(double y) {
        this.y = y;
    }

    public void setZ(double z) {
        this.z = z;
    }

    public void setDeltaX(double deltaX) {
        this.deltaX = deltaX;
    }

    public void setDeltaY(double deltaY) {
        this.deltaY = deltaY;
    }

    public void setDeltaZ(double deltaZ) {
        this.deltaZ = deltaZ;
    }

    public Double getDeltaX() {
        return this.deltaX;
    }

    public Double getDeltaY() {
        return this.deltaY;
    }

    public Double getDeltaZ() {
        return this.deltaZ;
    }

    public Double getDx() {
        return this.deltaX;
    }

    public Double getDy() {
        return this.deltaY;
    }

    public Double getDz() {
        return this.deltaZ;
    }

    public void setDx(double value) {
        this.deltaX = value;
    }

    public void setDy(double value) {
        this.deltaY = value;
    }

    public void setDz(double value) {
        this.deltaZ = value;
    }

    public void setMaxResults(int maxResults) {
        this.maxResults = maxResults;
    }

    public void setIncludesEntities(boolean includesEntities) {
        this.includesEntities = includesEntities;
    }

    public BiConsumer<Vec3, List<? extends Entity>> getOrder() {
        return this.order;
    }

    public void setOrder(BiConsumer<Vec3, List<? extends Entity>> order) {
        this.order = order;
    }

    public void setCurrentEntity(boolean currentEntity) {
        this.currentEntity = currentEntity;
    }

    public void setPlayerName(String playerName) {
        this.playerName = playerName;
    }

    public void setEntityUUID(UUID entityUUID) {
        this.entityUUID = entityUUID;
    }

    public EntitySelector parse() throws CommandSyntaxException {
        if (this.reader == null) return this.getSelector();
        this.startPosition = this.reader.getCursor();
        this.suggestions = this::suggestNameOrSelector;
        if (this.reader.canRead() && this.reader.peek() == SYNTAX_SELECTOR_START) {
            if (!this.allowSelectors) {
                throw ERROR_SELECTORS_NOT_ALLOWED.createWithContext(this.reader);
            }
            this.reader.skip();
            this.parseSelector();
        } else {
            this.parseNameOrUUID();
            if (this.reader.canRead() && this.reader.peek() == SYNTAX_OPTIONS_START) {
                this.parseOptions();
            }
        }
        return this.getSelector();
    }

    public void fillSelectorSuggestions(SuggestionsBuilder builder) {
        if (builder == null) return;
        builder.suggest("@p");
        builder.suggest("@a");
        builder.suggest("@r");
        builder.suggest("@s");
        builder.suggest("@e");
        builder.suggest("@n");
    }

    public CompletableFuture<Suggestions> suggestNameOrSelector(SuggestionsBuilder builder, Consumer<SuggestionsBuilder> consumer) {
        return this.suggestWith(consumer, builder);
    }

    public CompletableFuture<Suggestions> suggestName(SuggestionsBuilder builder, Consumer<SuggestionsBuilder> consumer) {
        return this.suggestWith(consumer, builder);
    }

    public CompletableFuture<Suggestions> suggestSelector(SuggestionsBuilder builder, Consumer<SuggestionsBuilder> consumer) {
        return this.suggestWith(consumer, builder);
    }

    public CompletableFuture<Suggestions> suggestOpenOptions(SuggestionsBuilder builder, Consumer<SuggestionsBuilder> consumer) {
        return this.suggestWith(consumer, builder);
    }

    public CompletableFuture<Suggestions> suggestOptionsKeyOrClose(SuggestionsBuilder builder, Consumer<SuggestionsBuilder> consumer) {
        return this.suggestWith(consumer, builder);
    }

    public CompletableFuture<Suggestions> suggestOptionsKey(SuggestionsBuilder builder, Consumer<SuggestionsBuilder> consumer) {
        return this.suggestWith(consumer, builder);
    }

    public CompletableFuture<Suggestions> suggestOptionsNextOrClose(SuggestionsBuilder builder, Consumer<SuggestionsBuilder> consumer) {
        return this.suggestWith(consumer, builder);
    }

    public CompletableFuture<Suggestions> suggestEquals(SuggestionsBuilder builder, Consumer<SuggestionsBuilder> consumer) {
        return this.suggestWith(consumer, builder);
    }

    private CompletableFuture<Suggestions> suggestWith(Consumer<SuggestionsBuilder> consumer, SuggestionsBuilder builder) {
        if (consumer != null) {
            try {
                consumer.accept(builder);
            } catch (Throwable ignored) {
                // suggestions are best-effort
            }
        }
        return CompletableFuture.completedFuture(builder.build());
    }

    public boolean isCurrentEntity() {
        return this.currentEntity;
    }

    public void setSuggestions(BiFunction<SuggestionsBuilder, Consumer<SuggestionsBuilder>, CompletableFuture<Suggestions>> suggestions) {
        this.suggestions = suggestions == null ? SUGGEST_NOTHING : suggestions;
    }

    public CompletableFuture<Suggestions> fillSuggestions(SuggestionsBuilder builder, Consumer<SuggestionsBuilder> consumer) {
        return this.suggestions.apply(builder, consumer);
    }

    public boolean hasNameEquals() {
        return this.hasNameEquals;
    }

    public void setHasNameEquals(boolean hasNameEquals) {
        this.hasNameEquals = hasNameEquals;
    }

    public boolean hasNameNotEquals() {
        return this.hasNameNotEquals;
    }

    public void setHasNameNotEquals(boolean hasNameNotEquals) {
        this.hasNameNotEquals = hasNameNotEquals;
    }

    public boolean isLimited() {
        return this.isLimited;
    }

    public void setLimited(boolean limited) {
        this.isLimited = limited;
    }

    public boolean isSorted() {
        return this.isSorted;
    }

    public void setSorted(boolean sorted) {
        this.isSorted = sorted;
    }

    public boolean hasGamemodeEquals() {
        return this.hasGamemodeEquals;
    }

    public void setHasGamemodeEquals(boolean hasGamemodeEquals) {
        this.hasGamemodeEquals = hasGamemodeEquals;
    }

    public boolean hasGamemodeNotEquals() {
        return this.hasGamemodeNotEquals;
    }

    public void setHasGamemodeNotEquals(boolean hasGamemodeNotEquals) {
        this.hasGamemodeNotEquals = hasGamemodeNotEquals;
    }

    public boolean hasTeamEquals() {
        return this.hasTeamEquals;
    }

    public void setHasTeamEquals(boolean hasTeamEquals) {
        this.hasTeamEquals = hasTeamEquals;
    }

    public boolean hasTeamNotEquals() {
        return this.hasTeamNotEquals;
    }

    public void setHasTeamNotEquals(boolean hasTeamNotEquals) {
        this.hasTeamNotEquals = hasTeamNotEquals;
    }

    public void limitToType(EntityType<?> type) {
        this.type = type;
    }

    public void setTypeLimitedInversely() {
        this.typeInverse = true;
    }

    public boolean isTypeLimited() {
        return this.type != null || this.typeInverse;
    }

    public boolean isTypeLimitedInversely() {
        return this.typeInverse;
    }

    public boolean hasScores() {
        return this.hasScores;
    }

    public void setHasScores(boolean hasScores) {
        this.hasScores = hasScores;
    }

    public boolean hasAdvancements() {
        return this.hasAdvancements;
    }

    public void setHasAdvancements(boolean hasAdvancements) {
        this.hasAdvancements = hasAdvancements;
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static void sortByDistance(Vec3 pos, List<? extends Entity> list, boolean nearest) {
        if (pos == null || list == null || list.size() < 2) return;
        List<Entity> mutable = (List) list;
        Comparator<Entity> comparator = Comparator.comparingDouble(entity -> entity.distanceToSqr(pos));
        if (!nearest) comparator = comparator.reversed();
        mutable.sort(comparator);
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static void shuffleEntities(List<? extends Entity> list) {
        if (list == null || list.size() < 2) return;
        List<Entity> mutable = (List) list;
        Collections.shuffle(mutable);
    }
}
