package dev.horizonlab.parity;

import com.google.gson.*;
import com.mojang.blaze3d.font.GlyphInfo;
import com.mojang.blaze3d.font.GlyphProvider;
import com.mojang.blaze3d.font.SheetGlyphInfo;
import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import com.mojang.serialization.JsonOps;
import io.netty.buffer.Unpooled;
import java.io.InputStreamReader;
import java.lang.reflect.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.OptionInstance;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.font.FontSet;
import net.minecraft.client.gui.font.GlyphRenderTypes;
import net.minecraft.client.gui.font.glyphs.BakedGlyph;
import net.minecraft.client.gui.font.glyphs.SpecialGlyphs;
import net.minecraft.client.gui.font.providers.GlyphProviderDefinition;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.entity.DisplayRenderer;
import net.minecraft.client.renderer.entity.state.TextDisplayEntityRenderState;
import net.minecraft.nbt.TagParser;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.chat.*;
import net.minecraft.network.protocol.game.ClientboundSetEntityDataPacket;
import net.minecraft.network.syncher.EntityDataAccessor;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.packs.resources.ResourceManager;
import net.minecraft.world.entity.Display;
import org.joml.Matrix4f;

/**
 * A text display's text as 1.21.5 draws it: the real
 * TextDisplayRenderer.renderInner is called with an identity PoseStack and a
 * recording MultiBufferSource/VertexConsumer. 1.21.5 draws the background and
 * each line directly through Font.drawInBatch (there is no SubmitNodeCollector
 * / TextFeatureRenderer split): the oracle records the local text-unit vertex
 * positions and colours, and captures the pose matrix that renderInner builds
 * in place (rotateY(pi), scale(-0.025), translate(1-width/2, -height, 0)).
 * Glyphs come from the real `space` and `default` providers via a FontSet that
 * stitches bounds only (no GPU texture). Out: wire entity data, pose and every
 * quad in text units [x, y, z, ARGB].
 */
public final class VanillaTextDisplayRenderOracle {
    static final class Level extends net.minecraft.server.level.ServerLevel {
        Level() { super(null,null,null,null,null,null,null,false,0L,List.of(),false,null); }
        @Override public net.minecraft.core.RegistryAccess registryAccess() { return ParityData.access; }
    }

    static Object unsafe;
    static Method allocate;

    @SuppressWarnings("unchecked")
    static <T> T allocate(Class<T> type) throws Exception {
        return (T) allocate.invoke(unsafe, type);
    }

    static void set(Object target, Class<?> owner, String name, Object value) throws Exception {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        boolean isStatic = Modifier.isStatic(field.getModifiers());
        long offset = isStatic
            ? (long) unsafe.getClass().getMethod("staticFieldOffset", Field.class).invoke(unsafe, field)
            : (long) unsafe.getClass().getMethod("objectFieldOffset", Field.class).invoke(unsafe, field);
        Object base = isStatic ? unsafe.getClass().getMethod("staticFieldBase", Field.class).invoke(unsafe, field) : target;
        Class<?> t = field.getType();
        String setter = t == int.class ? "putInt" : t == boolean.class ? "putBoolean" : t == float.class ? "putFloat" : t == long.class ? "putLong" : "putObject";
        Class<?> param = t.isPrimitive() ? t : Object.class;
        unsafe.getClass().getMethod(setter, Object.class, long.class, param).invoke(unsafe, base, offset, value);
    }

    /** Stitches glyph bounds without a GPU texture, as TextFeatureRenderer's atlas is absent headless. */
    static BakedGlyph stitch(SheetGlyphInfo glyph) {
        return new BakedGlyph(GlyphRenderTypes.createForIntensityTexture(ResourceLocation.withDefaultNamespace("font/oracle")),
            0.0F, 0.0F, 0.0F, 0.0F, glyph.getLeft(), glyph.getRight(), glyph.getTop(), glyph.getBottom());
    }

    /** Real provider metrics/glyph outlines, baked without a GPU. */
    static final class OracleFontSet extends FontSet {
        final List<GlyphProvider> providers;
        final BakedGlyph white;
        OracleFontSet(List<GlyphProvider> providers) {
            super(null, ResourceLocation.withDefaultNamespace("default"));
            this.providers = providers;
            this.white = SpecialGlyphs.WHITE.bake(VanillaTextDisplayRenderOracle::stitch);
        }
        @Override public GlyphInfo getGlyphInfo(int codepoint, boolean filterFishy) {
            for (GlyphProvider provider : providers) {
                GlyphInfo glyph = provider.getGlyph(codepoint);
                if (glyph != null) return glyph;
            }
            return SpecialGlyphs.MISSING;
        }
        @Override public BakedGlyph getGlyph(int codepoint) {
            return getGlyphInfo(codepoint, false).bake(VanillaTextDisplayRenderOracle::stitch);
        }
        @Override public BakedGlyph getRandomGlyph(GlyphInfo info) {
            return info.bake(VanillaTextDisplayRenderOracle::stitch);
        }
        @Override public BakedGlyph whiteGlyph() { return white; }
    }

    /** The `space` and `include/default` providers, loaded by vanilla's provider definitions. */
    static Font font(ResourceManager resources) throws Exception {
        List<GlyphProvider> providers = new ArrayList<>();
        for (String include : new String[] {"space", "default"}) {
            var id = ResourceLocation.withDefaultNamespace("font/include/" + include + ".json");
            try (var reader = new InputStreamReader(resources.open(id), StandardCharsets.UTF_8)) {
                for (var element : JsonParser.parseReader(reader).getAsJsonObject().getAsJsonArray("providers")) {
                    var conditional = GlyphProviderDefinition.Conditional.CODEC.parse(JsonOps.INSTANCE, element).getOrThrow();
                    providers.add(conditional.definition().unpack().left().orElseThrow().load(resources));
                }
            }
        }
        OracleFontSet set = new OracleFontSet(providers);
        return new Font(font -> set, false);
    }

    static void setOption(OptionInstance<?> option, Object value) throws Exception {
        Field f = OptionInstance.class.getDeclaredField("value");
        f.setAccessible(true);
        f.set(option, value);
    }

    /** Recording vertex consumer: keeps local text-unit positions and ARGB colors. */
    static final class Recorder {
        final List<float[]> vertices = new ArrayList<>();
        final List<String> modes = new ArrayList<>();
        final VertexConsumer consumer;
        Recorder() {
            InvocationHandler handler = (proxy, method, args) -> {
                switch (method.getName()) {
                    case "addVertex" -> {
                        float x, y, z;
                        if (args.length == 3) {
                            x = (float) args[0]; y = (float) args[1]; z = (float) args[2];
                        } else if (args.length == 4) {
                            // Matrix4f/PoseStack.Pose overload: keep the local text-unit coordinates.
                            x = (float) args[1]; y = (float) args[2]; z = (float) args[3];
                        } else {
                            return proxy;
                        }
                        vertices.add(new float[] {x, y, z, 0});
                        return proxy;
                    }
                    case "setColor" -> {
                        int argb = 0;
                        if (args.length == 1) {
                            if (args[0] instanceof Integer i) argb = i;
                            else if (args[0] instanceof Float f) argb = Float.floatToRawIntBits(f);
                        } else if (args.length == 4) {
                            if (args[0] instanceof Integer) {
                                argb = ((int) args[3] << 24) | ((int) args[0] << 16) | ((int) args[1] << 8) | (int) args[2];
                            } else if (args[0] instanceof Float) {
                                int r = (int) ((float) args[0] * 255.0F);
                                int g = (int) ((float) args[1] * 255.0F);
                                int b = (int) ((float) args[2] * 255.0F);
                                int a = (int) ((float) args[3] * 255.0F);
                                argb = (a << 24) | (r << 16) | (g << 8) | b;
                            }
                        }
                        if (!vertices.isEmpty()) vertices.get(vertices.size() - 1)[3] = Float.intBitsToFloat(argb);
                        return proxy;
                    }
                    case "setWhiteAlpha" -> {
                        if (!vertices.isEmpty() && args.length == 1) {
                            int alpha = (int) args[0];
                            int rgb = Float.floatToRawIntBits(vertices.get(vertices.size() - 1)[3]) & 0xFFFFFF;
                            vertices.get(vertices.size() - 1)[3] = Float.intBitsToFloat((alpha << 24) | rgb);
                        }
                        return proxy;
                    }
                    default -> { return proxy; }
                }
            };
            consumer = (VertexConsumer) Proxy.newProxyInstance(VertexConsumer.class.getClassLoader(),
                new Class<?>[] {VertexConsumer.class}, handler);
        }
        MultiBufferSource buffers() {
            return renderType -> { modes.add(String.valueOf(renderType)); return consumer; };
        }
    }

    @SuppressWarnings({"rawtypes", "unchecked"})
    public static void main(String[] args) throws Exception {
        ParityData.init();
        var unsafeField = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
        unsafeField.setAccessible(true);
        unsafe = unsafeField.get(null);
        allocate = unsafe.getClass().getMethod("allocateInstance", Class.class);
        ResourceManager resources = ParityFont.resources();
        Font font = font(resources);
        // Font.split's Language.getVisualOrder is the client's (client language), not the server's default.
        net.minecraft.locale.Language.inject(
            net.minecraft.client.resources.language.ClientLanguage.loadFrom(resources, List.of("en_us"), false));
        var minecraft = allocate(Minecraft.class);
        // Options only needs the two fields renderInner's default background reads.
        var options = new Options(minecraft, Files.createTempDirectory("opts").toFile());
        set(minecraft, Minecraft.class, "options", options);
        set(null, Minecraft.class, "instance", minecraft);
        var renderer = allocate(DisplayRenderer.TextDisplayRenderer.class);
        set(renderer, DisplayRenderer.TextDisplayRenderer.class, "font", font);
        Method split = DisplayRenderer.TextDisplayRenderer.class.getDeclaredMethod("splitLines", Component.class, int.class);
        split.setAccessible(true);
        Method renderInner = DisplayRenderer.TextDisplayRenderer.class.getDeclaredMethod("renderInner",
            TextDisplayEntityRenderState.class, PoseStack.class, MultiBufferSource.class, int.class, float.class);
        renderInner.setAccessible(true);
        Method fresh = Display.TextDisplay.class.getDeclaredMethod("createFreshTextRenderState");
        fresh.setAccessible(true);
        var level = (Level) allocate(Level.class);
        var type = net.minecraft.core.registries.BuiltInRegistries.ENTITY_TYPE.getValue(ResourceLocation.parse("minecraft:text_display"));
        String[][] keys = {{"text", "DATA_TEXT_ID"}, {"line_width", "DATA_LINE_WIDTH_ID"},
            {"background", "DATA_BACKGROUND_COLOR_ID"}, {"opacity", "DATA_TEXT_OPACITY_ID"}, {"flags", "DATA_STYLE_FLAGS_ID"}};
        var out = new ArrayList<String>();
        for (String line : Files.readAllLines(Path.of(args[0]))) {
            JsonObject input = JsonParser.parseString(line).getAsJsonObject();
            var result = new JsonObject();
            try {
                var display = new Display.TextDisplay(type, level);
                for (String[] key : keys) {
                    if (!input.has(key[0])) continue;
                    Field field = Display.TextDisplay.class.getDeclaredField(key[1]);
                    field.setAccessible(true);
                    EntityDataAccessor accessor = (EntityDataAccessor) field.get(null);
                    JsonElement in = input.get(key[0]);
                    Object value = switch (key[0]) {
                        case "text" -> ComponentSerialization.CODEC.parse(ParityData.ops,
                            TagParser.parseCompoundFully("{v:" + in + "}").get("v")).getOrThrow();
                        case "opacity", "flags" -> in.getAsByte();
                        default -> in.getAsInt();
                    };
                    display.getEntityData().set(accessor, value);
                }
                var values = display.getEntityData().getNonDefaultValues();
                var buf = new RegistryFriendlyByteBuf(Unpooled.buffer(), ParityData.access);
                ClientboundSetEntityDataPacket.STREAM_CODEC.encode(buf, new ClientboundSetEntityDataPacket(7, values == null ? List.of() : values));
                byte[] bytes = new byte[buf.readableBytes()];
                buf.readBytes(bytes);
                buf.release();
                result.addProperty("wire", HexFormat.of().formatHex(bytes));

                setOption(options.backgroundForChatOnly(), input.get("chat_only").getAsBoolean());
                setOption(options.textBackgroundOpacity(), input.get("background_opacity").getAsDouble());
                var state = new TextDisplayEntityRenderState();
                state.textRenderState = (Display.TextDisplay.TextRenderState) fresh.invoke(display);
                state.cachedInfo = (Display.TextDisplay.CachedInfo) split.invoke(renderer,
                    state.textRenderState.text(), state.textRenderState.lineWidth());
                var recorder = new Recorder();
                var poseStack = new PoseStack();
                renderInner.invoke(renderer, state, poseStack, recorder.buffers(), 0xF000F0, 1.0F);
                float[] pose = new float[16];
                poseStack.last().pose().get(pose);
                var poses = new JsonArray();
                for (float v : pose) poses.add(v);
                var quads = new JsonArray();
                for (int i = 0; i + 3 < recorder.vertices.size(); i += 4) {
                    var quad = new JsonArray();
                    for (int j = 0; j < 4; j++) {
                        float[] v = recorder.vertices.get(i + j);
                        var vertex = new JsonArray();
                        vertex.add(v[0]);
                        vertex.add(v[1]);
                        vertex.add(v[2]);
                        vertex.add(Float.floatToRawIntBits(v[3]));
                        quad.add(vertex);
                    }
                    quads.add(quad);
                }
                result.add("pose", poses);
                result.add("quads", quads);
            } catch (Throwable e) {
                Throwable cause = e instanceof InvocationTargetException t ? t.getCause() : e;
                result.addProperty("error", String.valueOf(cause));
            }
            out.add(result.toString());
        }
        Files.write(Path.of(args[1]), out);
    }
}
