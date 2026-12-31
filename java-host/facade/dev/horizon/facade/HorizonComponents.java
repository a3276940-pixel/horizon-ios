package dev.horizon.facade;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.JsonPrimitive;
import com.mojang.serialization.JsonOps;
import java.net.URI;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import java.util.UUID;
import net.minecraft.commands.arguments.selector.SelectorPattern;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.chat.ClickEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentContents;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.network.chat.HoverEvent;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.network.chat.Style;
import net.minecraft.network.chat.TextColor;
import net.minecraft.network.chat.contents.BlockDataSource;
import net.minecraft.network.chat.contents.DataSource;
import net.minecraft.network.chat.contents.EntityDataSource;
import net.minecraft.network.chat.contents.NbtContents;
import net.minecraft.network.chat.contents.PlainTextContents;
import net.minecraft.network.chat.contents.ScoreContents;
import net.minecraft.network.chat.contents.SelectorContents;
import net.minecraft.network.chat.contents.StorageDataSource;
import net.minecraft.network.chat.contents.TranslatableContents;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.item.ItemStack;

/**
 * Horizon helper turning Minecraft component JSON (the wire shape of chat/tab-list components) into
 * facade {@link Component} trees. It preserves translatable/score/selector/nbt contents and styles
 * (color, flags, click/hover events, insertion and font); both the legacy pre-1.21.5 JSON field
 * names ({@code clickEvent}/{@code hoverEvent}, {@code value}/{@code contents}) and the 1.21.5
 * {@code click_event}/{@code hover_event} shape are understood. Anything unparseable becomes a plain
 * literal of the input and no input ever throws.
 */
public final class HorizonComponents {
    private static final Gson GSON = new GsonBuilder().disableHtmlEscaping().create();

    private HorizonComponents() {}

    public static Component parseJson(String json) {
        if (json == null) return Component.literal("");
        if (json.isEmpty()) return Component.literal("");
        JsonElement element;
        try {
            element = JsonParser.parseString(json);
        } catch (Throwable ignored) {
            return literalSafe(json);
        }
        if (element == null || element.isJsonNull()) return literalSafe(json);
        MutableComponent manual = null;
        try {
            manual = parseElement(element, 0);
        } catch (Throwable ignored) {
            // fall through to the codec / literal fallback
        }
        // The 1.21.5 ComponentSerialization codec only knows click_event/hover_event, so legacy wire
        // JSON goes straight to the manual parser (which handles both shapes). The codec is used
        // directly with JsonOps because Component.Serializer needs a RegistryOps context the facade
        // does not provide.
        if (!hasLegacyFields(element, 0)) {
            try {
                Component parsed = ComponentSerialization.CODEC
                    .parse(JsonOps.INSTANCE, element).result().orElse(null);
                if (parsed != null && (manual == null || preservesShape(manual, parsed))) return parsed;
            } catch (Throwable ignored) {
                // fall back to the manual parser
            }
        }
        if (manual != null) return manual;
        return literalSafe(json);
    }

    /** Alias for {@link #parseJson(String)} returning the mutable component shape. */
    public static MutableComponent fromJson(String json) {
        Component parsed = parseJson(json);
        if (parsed instanceof MutableComponent mutable) return mutable;
        return Component.literal(parsed == null ? "" : parsed.getString());
    }

    /**
     * Serializes a component as JSON text. Uses the 1.21.5 {@link ComponentSerialization#CODEC} with
     * {@link JsonOps#INSTANCE} when it succeeds and falls back to a small hand-written JSON object
     * (text plus click/hover/insertion/font style) so the result always parses back through
     * {@link #parseJson(String)}. Never throws.
     */
    public static String toJson(Component component) {
        if (component == null) return "{\"text\":\"\"}";
        try {
            JsonElement encoded = ComponentSerialization.CODEC
                .encodeStart(JsonOps.INSTANCE, component).result().orElse(null);
            if (encoded != null) {
                String json = GSON.toJson(encoded);
                if (json != null && !json.isEmpty()) return json;
            }
        } catch (Throwable ignored) {
            // fall through to the manual writer
        }
        try {
            return fallbackElement(component, 0).toString();
        } catch (Throwable ignored) {
            try {
                JsonObject object = new JsonObject();
                object.addProperty("text", component.getString() == null ? "" : component.getString());
                return object.toString();
            } catch (Throwable ignoredAgain) {
                return "{\"text\":\"\"}";
            }
        }
    }

    private static Component literalSafe(String text) {
        try {
            return Component.literal(text == null ? "" : text);
        } catch (Throwable ignored) {
            try {
                return Component.literal("");
            } catch (Throwable ignoredAgain) {
                return null;
            }
        }
    }

    /** True when the JSON tree uses the pre-1.21.5 camelCase/contents keys the vanilla codec rejects. */
    private static boolean hasLegacyFields(JsonElement element, int depth) {
        if (element == null || depth > 512) return false;
        if (element.isJsonObject()) {
            JsonObject object = element.getAsJsonObject();
            for (String key : object.keySet()) {
                if ("clickEvent".equals(key) || "hoverEvent".equals(key) || "contents".equals(key)) return true;
                if (hasLegacyFields(object.get(key), depth + 1)) return true;
            }
        } else if (element.isJsonArray()) {
            for (JsonElement child : element.getAsJsonArray()) {
                if (hasLegacyFields(child, depth + 1)) return true;
            }
        }
        return false;
    }

    /** True when the vanilla parse kept everything the manual parse produced (contents, styles, siblings). */
    private static boolean preservesShape(Component manual, Component vanilla) {
        if (manual == null || vanilla == null) return false;
        ComponentContents manualContents = manual.getContents();
        ComponentContents vanillaContents = vanilla.getContents();
        if (manualContents != null && vanillaContents != null
                && manualContents.getClass() != vanillaContents.getClass()) {
            // A manual fallback literal may be replaced by a richer vanilla parse.
            return manualContents instanceof PlainTextContents && !(vanillaContents instanceof PlainTextContents);
        }
        if (!manual.getString().equals(vanilla.getString())) return false;
        if (!stylePreserved(manual.getStyle(), vanilla.getStyle())) return false;
        List<Component> manualSiblings = manual.getSiblings();
        List<Component> vanillaSiblings = vanilla.getSiblings();
        int count = manualSiblings == null ? 0 : manualSiblings.size();
        if (count != (vanillaSiblings == null ? 0 : vanillaSiblings.size())) return false;
        for (int i = 0; i < count; i++) {
            if (!preservesShape(manualSiblings.get(i), vanillaSiblings.get(i))) return false;
        }
        return true;
    }

    private static boolean stylePreserved(Style manual, Style vanilla) {
        if (manual == null) return true;
        if (vanilla == null) return manual.isEmpty();
        if (manual.getColor() != null && (vanilla.getColor() == null
                || vanilla.getColor().getValue() != manual.getColor().getValue())) return false;
        if (manual.getClickEvent() != null && !manual.getClickEvent().equals(vanilla.getClickEvent())) return false;
        if (manual.getHoverEvent() != null && !manual.getHoverEvent().equals(vanilla.getHoverEvent())) return false;
        if (manual.getInsertion() != null && !manual.getInsertion().equals(vanilla.getInsertion())) return false;
        if (manual.getFont() != null && !manual.getFont().equals(vanilla.getFont())) return false;
        return true;
    }

    private static MutableComponent parseElement(JsonElement element, int depth) {
        if (depth > 512) throw new IllegalArgumentException("component nesting is too deep");
        if (element == null || element.isJsonNull()) return Component.literal("");
        if (element.isJsonPrimitive()) return Component.literal(element.getAsString());
        if (element.isJsonArray()) {
            JsonArray array = element.getAsJsonArray();
            if (array.size() == 0) return Component.literal("");
            MutableComponent root = parseElement(array.get(0), depth + 1);
            for (int i = 1; i < array.size(); i++) root.append(parseElement(array.get(i), depth + 1));
            return root;
        }
        if (element.isJsonObject()) return parseObject(element.getAsJsonObject(), depth);
        return Component.literal(element.toString());
    }

    private static MutableComponent parseObject(JsonObject object, int depth) {
        if (depth > 512) throw new IllegalArgumentException("component nesting is too deep");
        MutableComponent root;
        if (hasValue(object, "text")) {
            root = Component.literal(primitiveString(object.get("text")));
        } else if (hasValue(object, "translate")) {
            String key = primitiveString(object.get("translate"));
            String fallback = hasValue(object, "fallback") ? primitiveString(object.get("fallback")) : null;
            Object[] args = new Object[0];
            if (object.has("with") && object.get("with").isJsonArray()) {
                JsonArray with = object.getAsJsonArray("with");
                args = new Object[with.size()];
                for (int i = 0; i < with.size(); i++) {
                    args[i] = parseElement(with.get(i), depth + 1);
                }
            }
            if (fallback != null) {
                root = Component.translatableWithFallback(key, fallback, args);
            } else {
                root = Component.translatable(key, args);
            }
        } else if (hasValue(object, "score") && object.get("score").isJsonObject()) {
            JsonObject score = object.getAsJsonObject("score");
            String name = memberString(score, "name");
            String objective = memberString(score, "objective");
            MutableComponent scored = null;
            try {
                scored = Component.score(name, objective);
            } catch (Throwable ignored) {
                // fall through to a literal
            }
            root = scored != null ? scored : Component.literal(name.isEmpty() && objective.isEmpty() ? "" : name + ": " + objective);
        } else if (hasValue(object, "selector")) {
            String selector = primitiveString(object.get("selector"));
            MutableComponent selected = null;
            try {
                Optional<Component> separator = Optional.empty();
                if (hasValue(object, "separator")) {
                    separator = Optional.of(parseElement(object.get("separator"), depth + 1));
                } else if (hasValue(object, "fallback")) {
                    separator = Optional.of(parseElement(object.get("fallback"), depth + 1));
                }
                selected = Component.selector(new SelectorPattern(selector, null), separator);
            } catch (Throwable ignored) {
                // fall through to a literal
            }
            root = selected != null ? selected : Component.literal(selector);
        } else if (hasValue(object, "keybind")) {
            String keybind = primitiveString(object.get("keybind"));
            MutableComponent bound = null;
            try {
                bound = Component.keybind(keybind);
            } catch (Throwable ignored) {
                // fall through to a literal
            }
            root = bound != null ? bound : Component.literal(keybind);
        } else if (hasValue(object, "nbt")) {
            root = parseNbtComponent(object, depth);
        } else {
            root = Component.empty();
        }

        Style style = Style.EMPTY;
        if (hasValue(object, "color")) {
            Integer color = parseColor(object.get("color"));
            if (color != null) style = style.withColor(TextColor.fromRgb(color.intValue()));
        }
        Boolean value;
        if ((value = flagValue(object, "bold")) != null) style = style.withBold(value);
        if ((value = flagValue(object, "italic")) != null) style = style.withItalic(value);
        if ((value = flagValue(object, "underlined")) != null) style = style.withUnderlined(value);
        if ((value = flagValue(object, "strikethrough")) != null) style = style.withStrikethrough(value);
        if ((value = flagValue(object, "obfuscated")) != null) style = style.withObfuscated(value);
        if (hasValue(object, "insertion")) {
            style = style.withInsertion(primitiveString(object.get("insertion")));
        }
        if (hasValue(object, "font")) {
            ResourceLocation font = ResourceLocation.tryParse(primitiveString(object.get("font")));
            if (font != null) style = style.withFont(font);
        }
        JsonElement clickElement = hasValue(object, "clickEvent") ? object.get("clickEvent")
            : (hasValue(object, "click_event") ? object.get("click_event") : null);
        if (clickElement != null) {
            ClickEvent click = parseClickEvent(clickElement);
            if (click != null) style = style.withClickEvent(click);
        }
        JsonElement hoverElement = hasValue(object, "hoverEvent") ? object.get("hoverEvent")
            : (hasValue(object, "hover_event") ? object.get("hover_event") : null);
        if (hoverElement != null) {
            HoverEvent hover = parseHoverEvent(hoverElement, depth + 1);
            if (hover != null) style = style.withHoverEvent(hover);
        }
        if (!style.isEmpty()) root.setStyle(style);

        if (object.has("extra") && object.get("extra").isJsonArray()) {
            JsonArray extra = object.getAsJsonArray("extra");
            for (int i = 0; i < extra.size(); i++) {
                root.append(parseElement(extra.get(i), depth + 1));
            }
        }
        return root;
    }

    private static MutableComponent parseNbtComponent(JsonObject object, int depth) {
        String path = primitiveString(object.get("nbt"));
        boolean interpret = false;
        if (hasValue(object, "interpret")) {
            JsonElement interpretElement = object.get("interpret");
            if (interpretElement.isJsonPrimitive()) {
                JsonPrimitive primitive = interpretElement.getAsJsonPrimitive();
                if (primitive.isBoolean()) interpret = primitive.getAsBoolean();
                else if (primitive.isString()) interpret = "true".equalsIgnoreCase(primitive.getAsString());
            }
        }
        Optional<Component> separator = Optional.empty();
        if (hasValue(object, "separator")) {
            try {
                separator = Optional.of(parseElement(object.get("separator"), depth + 1));
            } catch (Throwable ignored) {
                separator = Optional.empty();
            }
        }
        DataSource source = parseDataSource(object);
        if (source != null && !path.isEmpty()) {
            try {
                return Component.nbt(path, interpret, separator, source);
            } catch (Throwable ignored) {
                // fall through to the literal path
            }
        }
        return Component.literal(path);
    }

    private static DataSource parseDataSource(JsonObject object) {
        String requested = hasValue(object, "source") ? primitiveString(object.get("source")).trim().toLowerCase(Locale.ROOT) : "";
        String block = hasValue(object, "block") ? primitiveString(object.get("block")) : "";
        String entity = hasValue(object, "entity") ? primitiveString(object.get("entity")) : "";
        String storage = hasValue(object, "storage") ? primitiveString(object.get("storage")) : "";
        if (!block.isEmpty() && (requested.isEmpty() || requested.equals("block"))) {
            try {
                return new BlockDataSource(block);
            } catch (Throwable ignored) {
                // try the other sources
            }
        }
        if (!entity.isEmpty() && (requested.isEmpty() || requested.equals("entity"))) {
            try {
                return new EntityDataSource(entity);
            } catch (Throwable ignored) {
                // try the other sources
            }
        }
        if (!storage.isEmpty() && (requested.isEmpty() || requested.equals("storage"))) {
            try {
                ResourceLocation id = ResourceLocation.tryParse(storage);
                if (id != null) return new StorageDataSource(id);
            } catch (Throwable ignored) {
                // fall back to a literal
            }
        }
        if (!requested.isEmpty()) {
            // A mismatched explicit source: fall back to any present source field.
            if (!entity.isEmpty()) {
                try { return new EntityDataSource(entity); } catch (Throwable ignored) {}
            }
            if (!block.isEmpty()) {
                try { return new BlockDataSource(block); } catch (Throwable ignored) {}
            }
            if (!storage.isEmpty()) {
                try {
                    ResourceLocation id = ResourceLocation.tryParse(storage);
                    if (id != null) return new StorageDataSource(id);
                } catch (Throwable ignored) {}
            }
        }
        return null;
    }

    private static String firstString(JsonObject object, String... keys) {
        if (keys == null) return "";
        for (String key : keys) {
            if (key != null && hasValue(object, key)) return primitiveString(object.get(key));
        }
        return "";
    }

    private static JsonElement firstValue(JsonObject object, String... keys) {
        if (keys == null) return null;
        for (String key : keys) {
            if (key != null && hasValue(object, key)) return object.get(key);
        }
        return null;
    }

    private static ClickEvent parseClickEvent(JsonElement element) {
        if (element == null || !element.isJsonObject()) return null;
        JsonObject object = element.getAsJsonObject();
        String action = memberString(object, "action").trim().toLowerCase(Locale.ROOT);
        if (action.startsWith("minecraft:")) action = action.substring("minecraft:".length());
        try {
            return switch (action) {
                case "open_url" -> {
                    String value = firstString(object, "url", "value");
                    yield value.isEmpty() ? null : new ClickEvent.OpenUrl(URI.create(value));
                }
                case "open_file" -> {
                    String value = firstString(object, "path", "value");
                    yield value.isEmpty() ? null : new ClickEvent.OpenFile(value);
                }
                case "run_command" -> {
                    String value = firstString(object, "command", "value");
                    yield value.isEmpty() ? null : new ClickEvent.RunCommand(value);
                }
                case "suggest_command" -> {
                    String value = firstString(object, "command", "value");
                    yield value.isEmpty() ? null : new ClickEvent.SuggestCommand(value);
                }
                case "change_page" -> {
                    String raw = firstString(object, "page", "value").trim();
                    if (raw.isEmpty()) yield null;
                    int page;
                    try {
                        page = Integer.parseInt(raw);
                    } catch (NumberFormatException ignored) {
                        yield null;
                    }
                    yield new ClickEvent.ChangePage(page);
                }
                case "copy_to_clipboard" -> {
                    String value = firstString(object, "value", "text");
                    yield value.isEmpty() ? null : new ClickEvent.CopyToClipboard(value);
                }
                default -> null;
            };
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static HoverEvent parseHoverEvent(JsonElement element, int depth) {
        if (element == null || !element.isJsonObject()) return null;
        JsonObject object = element.getAsJsonObject();
        String action = memberString(object, "action").trim().toLowerCase(Locale.ROOT);
        if (action.startsWith("minecraft:")) action = action.substring("minecraft:".length());
        try {
            return switch (action) {
                case "show_text" -> {
                    JsonElement content = firstValue(object, "contents", "value", "text");
                    MutableComponent text = content == null ? Component.empty() : parseElement(content, depth + 1);
                    yield new HoverEvent.ShowText(text);
                }
                case "show_item" -> {
                    JsonElement contentsElement = hasValue(object, "contents") ? object.get("contents") : null;
                    String id = "";
                    int count = 1;
                    JsonElement components = null;
                    if (contentsElement != null && contentsElement.isJsonPrimitive()) {
                        id = primitiveString(contentsElement);
                    } else {
                        JsonObject itemObject = contentsElement != null && contentsElement.isJsonObject()
                            ? contentsElement.getAsJsonObject() : object;
                        id = memberString(itemObject, "id");
                        if (hasValue(itemObject, "count")) {
                            JsonElement countElement = itemObject.get("count");
                            if (countElement.isJsonPrimitive()) {
                                JsonPrimitive primitive = countElement.getAsJsonPrimitive();
                                try {
                                    count = primitive.isNumber() ? primitive.getAsInt()
                                        : Integer.parseInt(primitive.getAsString().trim());
                                } catch (Throwable ignored) {
                                    count = 1;
                                }
                            }
                        }
                        if (hasValue(itemObject, "components") && itemObject.get("components").isJsonObject()) {
                            components = itemObject.get("components");
                        }
                    }
                    if (id.isEmpty()) yield null;
                    count = Math.max(1, Math.min(99, count));
                    ItemStack stack = null;
                    if (components != null) {
                        try {
                            CompoundTag componentTag = CompoundTag.CODEC
                                .parse(JsonOps.INSTANCE, components).result().orElse(null);
                            if (componentTag != null) {
                                CompoundTag stackTag = new CompoundTag();
                                stackTag.putString("id", id);
                                stackTag.putInt("count", count);
                                stackTag.put("components", componentTag);
                                stack = ItemStack.parse(null, stackTag).orElse(null);
                            }
                        } catch (Throwable ignored) {
                            stack = null;
                        }
                    }
                    if (stack == null || stack.isEmpty()) {
                        stack = new ItemStack(HorizonItems.item(id), count);
                    }
                    yield new HoverEvent.ShowItem(stack);
                }
                case "show_entity" -> {
                    JsonElement contentsElement = hasValue(object, "contents") ? object.get("contents") : null;
                    boolean legacy = contentsElement != null && contentsElement.isJsonObject();
                    JsonObject entityObject = legacy ? contentsElement.getAsJsonObject() : object;
                    String typeId;
                    String uuidText;
                    if (legacy) {
                        typeId = memberString(entityObject, "type");
                        uuidText = memberString(entityObject, "uuid");
                        if (uuidText.isEmpty()) uuidText = memberString(entityObject, "id");
                        if (typeId.isEmpty()) {
                            String maybeType = memberString(entityObject, "id");
                            if (maybeType.contains(":") && !maybeType.contains("-")) typeId = maybeType;
                        }
                    } else {
                        typeId = memberString(entityObject, "id");
                        if (typeId.isEmpty()) typeId = memberString(entityObject, "type");
                        uuidText = memberString(entityObject, "uuid");
                    }
                    if (typeId.isEmpty() || uuidText.isEmpty()) yield null;
                    ResourceLocation typeRl = ResourceLocation.tryParse(typeId);
                    if (typeRl == null) yield null;
                    UUID uuid;
                    try {
                        uuid = UUID.fromString(uuidText);
                    } catch (Throwable ignored) {
                        yield null;
                    }
                    EntityType<?> entityType = EntityType.byString(typeId).orElse(null);
                    if (entityType == null) entityType = HorizonEntities.type(typeId);
                    if (entityType == null) yield null;
                    Component name = hasValue(entityObject, "name")
                        ? parseElement(entityObject.get("name"), depth + 1) : null;
                    yield new HoverEvent.ShowEntity(new HoverEvent.EntityTooltipInfo(entityType, uuid, name));
                }
                default -> null;
            };
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static boolean hasValue(JsonObject object, String key) {
        return object.has(key) && !object.get(key).isJsonNull();
    }

    private static String memberString(JsonObject object, String key) {
        return hasValue(object, key) ? primitiveString(object.get(key)) : "";
    }

    private static String primitiveString(JsonElement element) {
        if (element == null || element.isJsonNull()) return "";
        if (element.isJsonPrimitive()) return element.getAsString();
        return element.toString();
    }

    private static Boolean flagValue(JsonObject object, String key) {
        if (!hasValue(object, key)) return null;
        JsonElement element = object.get(key);
        if (!element.isJsonPrimitive()) return null;
        JsonPrimitive primitive = element.getAsJsonPrimitive();
        if (primitive.isBoolean()) return Boolean.valueOf(primitive.getAsBoolean());
        if (primitive.isString()) {
            String s = primitive.getAsString();
            if ("true".equalsIgnoreCase(s)) return Boolean.TRUE;
            if ("false".equalsIgnoreCase(s)) return Boolean.FALSE;
        }
        return null;
    }

    /** Vanilla named text colours, `#RRGGBB`/`#AARRGGBB` and `0xRRGGBB`; null when unsupported. */
    private static Integer parseColor(JsonElement element) {
        if (element == null || element.isJsonNull() || !element.isJsonPrimitive()) return null;
        JsonPrimitive primitive = element.getAsJsonPrimitive();
        if (primitive.isNumber()) {
            try {
                return Integer.valueOf(primitive.getAsInt() & 0xFFFFFF);
            } catch (Throwable ignored) {
                return null;
            }
        }
        if (!primitive.isString()) return null;
        String s = primitive.getAsString().trim();
        if (s.isEmpty()) return null;
        String hex = null;
        if (s.charAt(0) == '#') {
            hex = s.substring(1);
        } else if (s.length() > 2 && (s.startsWith("0x") || s.startsWith("0X"))) {
            hex = s.substring(2);
        }
        if (hex != null) {
            if (hex.length() != 6 && hex.length() != 8) return null;
            try {
                return Integer.valueOf((int) (Long.parseLong(hex, 16) & 0xFFFFFFL));
            } catch (NumberFormatException ignored) {
                return null;
            }
        }
        return switch (s.toLowerCase(Locale.ROOT)) {
            case "black" -> Integer.valueOf(0x000000);
            case "dark_blue" -> Integer.valueOf(0x0000AA);
            case "dark_green" -> Integer.valueOf(0x00AA00);
            case "dark_aqua" -> Integer.valueOf(0x00AAAA);
            case "dark_red" -> Integer.valueOf(0xAA0000);
            case "dark_purple" -> Integer.valueOf(0xAA00AA);
            case "gold" -> Integer.valueOf(0xFFAA00);
            case "gray" -> Integer.valueOf(0xAAAAAA);
            case "dark_gray" -> Integer.valueOf(0x555555);
            case "blue" -> Integer.valueOf(0x5555FF);
            case "green" -> Integer.valueOf(0x55FF55);
            case "aqua" -> Integer.valueOf(0x55FFFF);
            case "red" -> Integer.valueOf(0xFF5555);
            case "light_purple" -> Integer.valueOf(0xFF55FF);
            case "yellow" -> Integer.valueOf(0xFFFF55);
            case "white" -> Integer.valueOf(0xFFFFFF);
            default -> null;
        };
    }

    /** Hand-written JSON writer used only when the component codec fails. Round-trips through parseJson. */
    private static JsonElement fallbackElement(Component component, int depth) {
        if (component == null || depth > 512) return new JsonPrimitive("");
        JsonObject object = new JsonObject();
        ComponentContents contents = component.getContents();
        if (contents instanceof PlainTextContents plain) {
            object.addProperty("text", plain.text() == null ? "" : plain.text());
        } else if (contents instanceof TranslatableContents translatable) {
            object.addProperty("translate", translatable.getKey() == null ? "" : translatable.getKey());
            if (translatable.getFallback() != null) object.addProperty("fallback", translatable.getFallback());
            Object[] args = translatable.getArgs();
            if (args != null && args.length > 0) {
                JsonArray with = new JsonArray();
                for (Object arg : args) {
                    if (arg instanceof Component argComponent) with.add(fallbackElement(argComponent, depth + 1));
                    else with.add(new JsonPrimitive(String.valueOf(arg)));
                }
                object.add("with", with);
            }
        } else if (contents instanceof ScoreContents score) {
            JsonObject scoreObject = new JsonObject();
            if (score.name() != null) {
                if (score.name().left().isPresent()) {
                    SelectorPattern pattern = score.name().left().get();
                    if (pattern != null && pattern.pattern() != null) scoreObject.addProperty("name", pattern.pattern());
                } else if (score.name().right().isPresent() && score.name().right().get() != null) {
                    scoreObject.addProperty("name", score.name().right().get());
                }
            }
            if (score.objective() != null) scoreObject.addProperty("objective", score.objective());
            object.add("score", scoreObject);
        } else if (contents instanceof SelectorContents selector) {
            if (selector.selector() != null) object.addProperty("selector", selector.selector().pattern());
            if (selector.separator() != null && selector.separator().isPresent()) {
                object.add("separator", fallbackElement(selector.separator().get(), depth + 1));
            }
        } else if (contents instanceof NbtContents nbt) {
            object.addProperty("nbt", nbt.getNbtPath() == null ? "" : nbt.getNbtPath());
            if (nbt.isInterpreting()) object.addProperty("interpret", true);
            if (nbt.getSeparator() != null && nbt.getSeparator().isPresent()) {
                object.add("separator", fallbackElement(nbt.getSeparator().get(), depth + 1));
            }
            DataSource source = nbt.getDataSource();
            if (source instanceof EntityDataSource entity) {
                if (entity.selectorPattern() != null) object.addProperty("entity", entity.selectorPattern());
            } else if (source instanceof BlockDataSource block) {
                if (block.posPattern() != null) object.addProperty("block", block.posPattern());
            } else if (source instanceof StorageDataSource storage) {
                if (storage.id() != null) object.addProperty("storage", storage.id().toString());
            }
        } else {
            object.addProperty("text", component.getString() == null ? "" : component.getString());
        }

        Style style = component.getStyle();
        if (style != null && !style.isEmpty()) {
            if (style.getColor() != null) {
                object.addProperty("color", String.format(Locale.ROOT, "#%06X", style.getColor().getValue() & 0xFFFFFF));
            }
            if (style.isBold()) object.addProperty("bold", true);
            if (style.isItalic()) object.addProperty("italic", true);
            if (style.isUnderlined()) object.addProperty("underlined", true);
            if (style.isStrikethrough()) object.addProperty("strikethrough", true);
            if (style.isObfuscated()) object.addProperty("obfuscated", true);
            if (style.getInsertion() != null) object.addProperty("insertion", style.getInsertion());
            if (style.getFont() != null) object.addProperty("font", style.getFont().toString());
            ClickEvent click = style.getClickEvent();
            if (click != null) {
                JsonObject clickObject = new JsonObject();
                if (click instanceof ClickEvent.OpenUrl openUrl) {
                    clickObject.addProperty("action", "open_url");
                    clickObject.addProperty("url", openUrl.uri().toString());
                } else if (click instanceof ClickEvent.OpenFile openFile) {
                    clickObject.addProperty("action", "open_file");
                    clickObject.addProperty("path", openFile.path());
                } else if (click instanceof ClickEvent.RunCommand runCommand) {
                    clickObject.addProperty("action", "run_command");
                    clickObject.addProperty("command", runCommand.command());
                } else if (click instanceof ClickEvent.SuggestCommand suggestCommand) {
                    clickObject.addProperty("action", "suggest_command");
                    clickObject.addProperty("command", suggestCommand.command());
                } else if (click instanceof ClickEvent.ChangePage changePage) {
                    clickObject.addProperty("action", "change_page");
                    clickObject.addProperty("page", changePage.page());
                } else if (click instanceof ClickEvent.CopyToClipboard copy) {
                    clickObject.addProperty("action", "copy_to_clipboard");
                    clickObject.addProperty("value", copy.value());
                }
                if (clickObject.has("action")) object.add("click_event", clickObject);
            }
            HoverEvent hover = style.getHoverEvent();
            if (hover != null) {
                JsonObject hoverObject = new JsonObject();
                if (hover instanceof HoverEvent.ShowText showText) {
                    hoverObject.addProperty("action", "show_text");
                    hoverObject.add("value", fallbackElement(showText.value(), depth + 1));
                } else if (hover instanceof HoverEvent.ShowItem showItem) {
                    hoverObject.addProperty("action", "show_item");
                    ItemStack item = showItem.item();
                    if (item != null && !item.isEmpty()) {
                        String id = item.getItem() != null && item.getItem().horizonId != null
                            ? item.getItem().horizonId : "minecraft:air";
                        hoverObject.addProperty("id", id);
                        hoverObject.addProperty("count", item.getCount());
                    }
                } else if (hover instanceof HoverEvent.ShowEntity showEntity) {
                    HoverEvent.EntityTooltipInfo info = showEntity.entity();
                    if (info != null) {
                        hoverObject.addProperty("action", "show_entity");
                        hoverObject.addProperty("id", info.type != null ? info.type.horizon$id() : "minecraft:pig");
                        if (info.uuid != null) hoverObject.addProperty("uuid", info.uuid.toString());
                        Object nameValue = info.name instanceof Optional<?> nameOptional ? nameOptional.orElse(null) : null;
                        if (nameValue instanceof Component nameComponent) {
                            hoverObject.add("name", fallbackElement(nameComponent, depth + 1));
                        }
                    }
                }
                if (hoverObject.has("action")) object.add("hover_event", hoverObject);
            }
        }
        List<Component> siblings = component.getSiblings();
        if (siblings != null && !siblings.isEmpty()) {
            JsonArray extra = new JsonArray();
            for (Component sibling : siblings) extra.add(fallbackElement(sibling, depth + 1));
            object.add("extra", extra);
        }
        return object;
    }
}
