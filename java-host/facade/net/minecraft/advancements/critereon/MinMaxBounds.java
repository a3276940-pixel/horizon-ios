package net.minecraft.advancements.critereon;

import com.mojang.brigadier.StringReader;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.brigadier.exceptions.SimpleCommandExceptionType;
import java.util.Optional;
import java.util.function.Function;
import net.minecraft.network.chat.Component;

/**
 * FACADE MinMaxBounds: vanilla's JSON/command range value shape (an optional min and max).
 * The nested {@link Ints} and {@link Doubles} types are records so callers that name the
 * vanilla nested classes (EntitySelector.range, selector options, loot predicates) link up.
 */
public interface MinMaxBounds<T extends Number> {
    SimpleCommandExceptionType ERROR_EMPTY = new SimpleCommandExceptionType(Component.translatable("argument.range.empty"));
    SimpleCommandExceptionType ERROR_SWAPPED = new SimpleCommandExceptionType(Component.translatable("argument.range.swapped"));
    SimpleCommandExceptionType ERROR_EXPECTED = new SimpleCommandExceptionType(Component.translatable("argument.range.expected"));

    Optional<T> min();

    Optional<T> max();

    default boolean isAny() {
        return this.min().isEmpty() && this.max().isEmpty();
    }

    default Optional<T> unwrapPoint() {
        Optional<T> min = this.min();
        Optional<T> max = this.max();
        if (min.isPresent() && max.isPresent() && min.get().equals(max.get())) return min;
        return Optional.empty();
    }

    /** Reads a range token (stops at a selector option delimiter or whitespace). */
    static String readRangeToken(StringReader reader) {
        int start = reader.getCursor();
        while (reader.canRead()) {
            char c = reader.peek();
            if (c == ',' || c == ']' || Character.isWhitespace(c)) break;
            reader.skip();
        }
        return reader.getString().substring(start, reader.getCursor());
    }

    static int findSeparator(String token) {
        return token.indexOf("..");
    }

    @FunctionalInterface
    interface BoundsFactory<T extends Number, R extends MinMaxBounds<T>> {
        R create(Optional<T> min, Optional<T> max);
    }

    @FunctionalInterface
    interface BoundsFromReaderFactory<T extends Number, R extends MinMaxBounds<T>> {
        R create(StringReader reader, Optional<T> min, Optional<T> max);
    }

    /** Double range, with squared bounds precomputed for {@link #matchesSqr(double)}. */
    record Doubles(Optional<Double> min, Optional<Double> max, Optional<Double> minSq, Optional<Double> maxSq)
        implements MinMaxBounds<Double>, BoundsFromReaderFactory<Double, MinMaxBounds.Doubles> {
        public static final MinMaxBounds.Doubles ANY =
            new MinMaxBounds.Doubles(Optional.empty(), Optional.empty(), Optional.empty(), Optional.empty());

        public Doubles(Optional<Double> min, Optional<Double> max) {
            this(min, max, squareOpt(min), squareOpt(max));
        }

        private static Optional<Double> squareOpt(Optional<Double> value) {
            return value.map(d -> d * d);
        }

        @Override
        public MinMaxBounds.Doubles create(StringReader reader, Optional<Double> min, Optional<Double> max) {
            return new MinMaxBounds.Doubles(min, max);
        }

        public static MinMaxBounds.Doubles exactly(double d) {
            return new MinMaxBounds.Doubles(Optional.of(d), Optional.of(d));
        }

        public static MinMaxBounds.Doubles between(double min, double max) {
            return new MinMaxBounds.Doubles(Optional.of(min), Optional.of(max));
        }

        public static MinMaxBounds.Doubles atLeast(double min) {
            return new MinMaxBounds.Doubles(Optional.of(min), Optional.empty());
        }

        public static MinMaxBounds.Doubles atMost(double max) {
            return new MinMaxBounds.Doubles(Optional.empty(), Optional.of(max));
        }

        public boolean matches(double value) {
            if (this.min.isPresent() && this.min.get() > value) return false;
            return this.max.isEmpty() || this.max.get() >= value;
        }

        public boolean matchesSqr(double valueSqr) {
            if (this.minSq.isPresent() && this.minSq.get() > valueSqr) return false;
            return this.maxSq.isEmpty() || this.maxSq.get() >= valueSqr;
        }

        public static MinMaxBounds.Doubles fromReader(StringReader reader) throws CommandSyntaxException {
            return fromReader(reader, d -> d);
        }

        public static MinMaxBounds.Doubles fromReader(StringReader reader, Function<Double, Double> converter) throws CommandSyntaxException {
            String token = MinMaxBounds.readRangeToken(reader);
            if (token.isEmpty()) throw ERROR_EMPTY.createWithContext(reader);
            int separator = MinMaxBounds.findSeparator(token);
            Optional<Double> min = Optional.empty();
            Optional<Double> max = Optional.empty();
            try {
                if (separator < 0) {
                    double value = Double.parseDouble(token);
                    min = Optional.of(converter.apply(value));
                    max = min;
                } else {
                    String left = token.substring(0, separator);
                    String right = token.substring(separator + 2);
                    if (left.isEmpty() && right.isEmpty()) throw ERROR_EMPTY.createWithContext(reader);
                    if (!left.isEmpty()) min = Optional.of(converter.apply(Double.parseDouble(left)));
                    if (!right.isEmpty()) max = Optional.of(converter.apply(Double.parseDouble(right)));
                }
            } catch (NumberFormatException e) {
                throw ERROR_EXPECTED.createWithContext(reader);
            }
            if (min.isPresent() && max.isPresent() && min.get() > max.get()) {
                throw ERROR_SWAPPED.createWithContext(reader);
            }
            return new MinMaxBounds.Doubles(min, max);
        }
    }

    /** Integer range, with squared bounds precomputed as longs for {@link #matchesSqr(long)}. */
    record Ints(Optional<Integer> min, Optional<Integer> max, Optional<Long> minSq, Optional<Long> maxSq)
        implements MinMaxBounds<Integer>, BoundsFromReaderFactory<Integer, MinMaxBounds.Ints> {
        public static final MinMaxBounds.Ints ANY =
            new MinMaxBounds.Ints(Optional.empty(), Optional.empty(), Optional.empty(), Optional.empty());

        public Ints(Optional<Integer> min, Optional<Integer> max) {
            this(min, max, squareOpt(min), squareOpt(max));
        }

        private static Optional<Long> squareOpt(Optional<Integer> value) {
            return value.map(v -> (long) v * (long) v);
        }

        @Override
        public MinMaxBounds.Ints create(StringReader reader, Optional<Integer> min, Optional<Integer> max) {
            return new MinMaxBounds.Ints(min, max);
        }

        public static MinMaxBounds.Ints exactly(int value) {
            return new MinMaxBounds.Ints(Optional.of(value), Optional.of(value));
        }

        public static MinMaxBounds.Ints between(int min, int max) {
            return new MinMaxBounds.Ints(Optional.of(min), Optional.of(max));
        }

        public static MinMaxBounds.Ints atLeast(int min) {
            return new MinMaxBounds.Ints(Optional.of(min), Optional.empty());
        }

        public static MinMaxBounds.Ints atMost(int max) {
            return new MinMaxBounds.Ints(Optional.empty(), Optional.of(max));
        }

        public boolean matches(int value) {
            if (this.min.isPresent() && this.min.get() > value) return false;
            return this.max.isEmpty() || this.max.get() >= value;
        }

        public boolean matchesSqr(long valueSqr) {
            if (this.minSq.isPresent() && this.minSq.get() > valueSqr) return false;
            return this.maxSq.isEmpty() || this.maxSq.get() >= valueSqr;
        }

        public static MinMaxBounds.Ints fromReader(StringReader reader) throws CommandSyntaxException {
            return fromReader(reader, i -> i);
        }

        public static MinMaxBounds.Ints fromReader(StringReader reader, Function<Integer, Integer> converter) throws CommandSyntaxException {
            String token = MinMaxBounds.readRangeToken(reader);
            if (token.isEmpty()) throw ERROR_EMPTY.createWithContext(reader);
            int separator = MinMaxBounds.findSeparator(token);
            Optional<Integer> min = Optional.empty();
            Optional<Integer> max = Optional.empty();
            try {
                if (separator < 0) {
                    int value = Integer.parseInt(token);
                    min = Optional.of(converter.apply(value));
                    max = min;
                } else {
                    String left = token.substring(0, separator);
                    String right = token.substring(separator + 2);
                    if (left.isEmpty() && right.isEmpty()) throw ERROR_EMPTY.createWithContext(reader);
                    if (!left.isEmpty()) min = Optional.of(converter.apply(Integer.parseInt(left)));
                    if (!right.isEmpty()) max = Optional.of(converter.apply(Integer.parseInt(right)));
                }
            } catch (NumberFormatException e) {
                throw ERROR_EXPECTED.createWithContext(reader);
            }
            if (min.isPresent() && max.isPresent() && min.get() > max.get()) {
                throw ERROR_SWAPPED.createWithContext(reader);
            }
            return new MinMaxBounds.Ints(min, max);
        }
    }
}
