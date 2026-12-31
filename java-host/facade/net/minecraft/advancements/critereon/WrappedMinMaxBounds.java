package net.minecraft.advancements.critereon;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import com.mojang.brigadier.StringReader;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.brigadier.exceptions.SimpleCommandExceptionType;
import java.util.function.Function;
import net.minecraft.network.chat.Component;

/**
 * FACADE WrappedMinMaxBounds: vanilla's float range whose min may be greater than its max
 * (a wrapped angle range such as 350..10 for selector rotations).
 */
public record WrappedMinMaxBounds(Float min, Float max) {
    public static final WrappedMinMaxBounds ANY = new WrappedMinMaxBounds(null, null);
    public static final SimpleCommandExceptionType ERROR_INTS_ONLY =
        new SimpleCommandExceptionType(Component.translatable("argument.range.ints"));
    private static final SimpleCommandExceptionType ERROR_EXPECTED =
        new SimpleCommandExceptionType(Component.translatable("argument.range.expected"));

    public static WrappedMinMaxBounds exactly(float value) {
        return new WrappedMinMaxBounds(value, value);
    }

    public static WrappedMinMaxBounds between(float min, float max) {
        return new WrappedMinMaxBounds(min, max);
    }

    public static WrappedMinMaxBounds atLeast(float min) {
        return new WrappedMinMaxBounds(min, null);
    }

    public static WrappedMinMaxBounds atMost(float max) {
        return new WrappedMinMaxBounds(null, max);
    }

    public boolean matches(float value) {
        if (this.min != null && this.max != null && this.min > this.max) {
            return value >= this.min || value <= this.max;
        }
        if (this.min != null && value < this.min) return false;
        return this.max == null || value <= this.max;
    }

    public boolean matchesSqr(double valueSqr) {
        if (this.min != null) {
            double minSq = (double) this.min * (double) this.min;
            if (minSq > valueSqr) return false;
        }
        if (this.max != null) {
            double maxSq = (double) this.max * (double) this.max;
            return maxSq >= valueSqr;
        }
        return true;
    }

    public JsonElement serializeToJson() {
        if (this.min == null && this.max == null) return null;
        JsonObject object = new JsonObject();
        if (this.min != null) object.add("min", new JsonPrimitive(this.min));
        if (this.max != null) object.add("max", new JsonPrimitive(this.max));
        return object;
    }

    public static WrappedMinMaxBounds fromJson(JsonElement element) {
        if (element == null || element.isJsonNull()) return ANY;
        if (element.isJsonPrimitive()) {
            float value = element.getAsFloat();
            return exactly(value);
        }
        if (!element.isJsonObject()) return ANY;
        JsonObject object = element.getAsJsonObject();
        Float min = object.has("min") ? object.get("min").getAsFloat() : null;
        Float max = object.has("max") ? object.get("max").getAsFloat() : null;
        return new WrappedMinMaxBounds(min, max);
    }

    public static WrappedMinMaxBounds fromReader(StringReader reader, boolean intsOnly) throws CommandSyntaxException {
        return fromReader(reader, intsOnly, f -> f);
    }

    public static WrappedMinMaxBounds fromReader(StringReader reader, boolean intsOnly, Function<Float, Float> converter) throws CommandSyntaxException {
        String token = MinMaxBounds.readRangeToken(reader);
        if (token.isEmpty()) throw MinMaxBounds.ERROR_EMPTY.createWithContext(reader);
        int separator = token.indexOf("..");
        Float min = null;
        Float max = null;
        try {
            if (separator < 0) {
                min = parseFloat(token, reader, intsOnly);
                max = min;
            } else {
                String left = token.substring(0, separator);
                String right = token.substring(separator + 2);
                if (left.isEmpty() && right.isEmpty()) throw MinMaxBounds.ERROR_EMPTY.createWithContext(reader);
                if (!left.isEmpty()) min = parseFloat(left, reader, intsOnly);
                if (!right.isEmpty()) max = parseFloat(right, reader, intsOnly);
            }
        } catch (NumberFormatException e) {
            throw ERROR_EXPECTED.createWithContext(reader);
        }
        return new WrappedMinMaxBounds(optionallyFormat(min, converter), optionallyFormat(max, converter));
    }

    private static Float parseFloat(String text, StringReader reader, boolean intsOnly) throws CommandSyntaxException {
        if (intsOnly && text.indexOf('.') >= 0) throw ERROR_INTS_ONLY.createWithContext(reader);
        return Float.parseFloat(text);
    }

    private static Float readNumber(StringReader reader, boolean intsOnly) throws CommandSyntaxException {
        int start = reader.getCursor();
        while (reader.canRead() && isAllowedNumber(reader, intsOnly)) {
            reader.skip();
        }
        String text = reader.getString().substring(start, reader.getCursor());
        if (text.isEmpty()) throw ERROR_EXPECTED.createWithContext(reader);
        try {
            return parseFloat(text, reader, intsOnly);
        } catch (NumberFormatException e) {
            throw ERROR_EXPECTED.createWithContext(reader);
        }
    }

    private static boolean isAllowedNumber(StringReader reader, boolean intsOnly) {
        if (!reader.canRead()) return false;
        char c = reader.peek();
        return c >= '0' && c <= '9' || c == '-' || c == '+' || c == 'e' || c == 'E' || (!intsOnly && c == '.');
    }

    private static Float optionallyFormat(Float value, Function<Float, Float> converter) {
        return value == null ? null : (converter == null ? value : converter.apply(value));
    }
}
