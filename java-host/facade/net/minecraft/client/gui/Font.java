package net.minecraft.client.gui;

import com.mojang.blaze3d.systems.RenderSystem;
import dev.horizon.facade.DrawList;
import dev.horizon.facade.HorizonTextSpan;
import dev.horizon.facade.WorldDrawList;
import dev.horizon.host.Bridge;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;
import net.minecraft.client.StringSplitter;
import net.minecraft.client.gui.font.FontSet;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FormattedText;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.FormattedCharSequence;
import org.joml.Matrix4f;
import org.joml.Vector3f;

/**
 * FACADE Font: metrics from Horizon's font, drawing recorded into DrawList (HUD) or, inside
 * {@code Bridge.renderWorld}, into {@link WorldDrawList} as WORLD_TEXT / WORLD_TEXT_STYLED ops so
 * world-space text (MaLiLib text plates, TweakerMore world text renderers) reaches Horizon's renderer,
 * with its styles (bold/italic/underline/strikethrough/obfuscated, colour and shadow colour). World text
 * transforms {@code (x, y, 0)} by the passed matrix, the model offset and the model-view matrix,
 * as the recorded vertex consumers do, and derives its font pixel size from the transformed
 * x-axis basis (one font pixel in world blocks).
 */
public class Font {
    public final int lineHeight = 9;
    private final Function<ResourceLocation, FontSet> fonts;
    private final boolean filterFishyGlyphs;
    private final StringSplitter splitter;

    public Font(Function<ResourceLocation, FontSet> fonts, boolean filterFishyGlyphs) {
        this.fonts = fonts;
        this.filterFishyGlyphs = filterFishyGlyphs;
        this.splitter = new StringSplitter(Font::glyphWidth);
    }

    private static float glyphWidth(int codepoint, Style style) {
        if (codepoint < 0 || codepoint > Character.MAX_CODE_POINT) return 0.0F;
        String s = codepoint <= Character.MAX_VALUE ? String.valueOf((char) codepoint) : new String(Character.toChars(codepoint));
        int width = DrawList.width(s);
        if (style != null && style.isBold()) width++;
        return width;
    }

    public int width(String s) { return DrawList.width(s); }
    public int width(FormattedText t) { return t == null ? 0 : DrawList.width(t.getString()); }
    public int width(Component component) { return component == null ? 0 : this.width(component.getVisualOrderText()); }
    public int width(FormattedCharSequence s) {
        if (s == null) return 0;
        return DrawList.width(sequenceToString(s));
    }

    private static String sequenceToString(FormattedCharSequence sequence) {
        StringBuilder sb = new StringBuilder();
        sequence.accept((index, style, codepoint) -> {
            if (codepoint >= 0 && codepoint <= Character.MAX_CODE_POINT) sb.appendCodePoint(codepoint);
            return true;
        });
        return sb.toString();
    }

    /** Vanilla's adjustColor: colours with no alpha bits in the top six bits become opaque. */
    private static int adjustColor(int color) {
        return (color & 0xFC000000) == 0 ? color | 0xFF000000 : color;
    }

    public int drawInBatch(String s, float x, float y, int color, boolean shadow, Matrix4f m, MultiBufferSource buffers, Font.DisplayMode mode, int bg, int light) {
        if (s == null) return 0;
        if (Bridge.worldRenderActive) {
            if (bg != 0) {
                List<WorldDrawList.Run> runs = new ArrayList<>(1);
                runs.add(new WorldDrawList.Run(s, (byte) 0, 0, 0));
                return this.drawInWorldRuns(runs, s, x, y, color, shadow, m, mode, bg);
            }
            return this.drawInWorld(s, x, y, color, shadow, m, mode, bg);
        }
        Vector3f v = m != null ? m.transformPosition(new Vector3f(x, y, 0)) : new Vector3f(x, y, 0);
        DrawList.text(s, v.x, v.y, color, shadow);
        return (int) x + DrawList.width(s) + (shadow ? 1 : 0);
    }

    public int drawInBatch(FormattedCharSequence s, float x, float y, int color, boolean shadow, Matrix4f m, MultiBufferSource buffers, Font.DisplayMode mode, int bg, int light) {
        if (s == null) return 0;
        if (Bridge.worldRenderActive) {
            String plain = sequenceToString(s);
            List<WorldDrawList.Run> runs = styledRuns(s);
            if (runs.isEmpty()) return (int) x + DrawList.width(plain) + (shadow ? 1 : 0);
            return this.drawInWorldRuns(runs, plain, x, y, color, shadow, m, mode, bg);
        }
        String plain = sequenceToString(s);
        if (Bridge.hudRenderActive) {
            List<DrawList.Run> runs = hudStyledRuns(s);
            boolean styled = false;
            for (DrawList.Run run : runs) {
                if (run.styleFlags != 0 || run.shadowArgb != 0) { styled = true; break; }
            }
            if (styled) {
                Vector3f v = m != null ? m.transformPosition(new Vector3f(x, y, 0)) : new Vector3f(x, y, 0);
                byte flags = (byte) ((shadow ? DrawList.TEXT_SHADOW : 0) | (bg != 0 ? DrawList.TEXT_BACKGROUND : 0));
                DrawList.textStyled(v.x, v.y, adjustColor(color), bg, flags, runs);
                return (int) x + DrawList.width(plain) + (shadow ? 1 : 0);
            }
        }
        return this.drawInBatch(plain, x, y, color, shadow, m, buffers, mode, bg, light);
    }

    public int drawInBatch(Component c, float x, float y, int color, boolean shadow, Matrix4f m, MultiBufferSource buffers, Font.DisplayMode mode, int bg, int light) {
        if (c == null) return 0;
        FormattedCharSequence sequence = c.getVisualOrderText();
        if (sequence == null) {
            String plain = c.getString();
            return plain == null ? 0 : this.drawInBatch(plain, x, y, color, shadow, m, buffers, mode, bg, light);
        }
        return this.drawInBatch(sequence, x, y, color, shadow, m, buffers, mode, bg, light);
    }

    public int drawInBatch(Component c, float x, float y, int color, boolean shadow, Matrix4f m, MultiBufferSource buffers, Font.DisplayMode mode, int bg, int light, boolean transparent) {
        return this.drawInBatch(c, x, y, color, shadow, m, buffers, mode, bg, light);
    }

    /** Collects the styled spans of a formatted line, merging adjacent equal styles and ignoring invalid codepoints. */
    private static List<HorizonTextSpan> gatherRuns(FormattedCharSequence sequence) {
        List<HorizonTextSpan> spans = new ArrayList<>();
        if (sequence == null) return spans;
        StringBuilder text = new StringBuilder();
        int[] current = new int[4]; // styleFlags, rgb, shadowArgb, 1 once a glyph was appended
        sequence.accept((index, style, codepoint) -> {
            if (codepoint < 0 || codepoint > Character.MAX_CODE_POINT) return true;
            int flags = 0;
            int rgb = 0;
            int shadow = 0;
            if (style != null) {
                if (style.isBold()) flags |= WorldDrawList.ST_BOLD;
                if (style.isItalic()) flags |= WorldDrawList.ST_ITALIC;
                if (style.isUnderlined()) flags |= WorldDrawList.ST_UNDERLINED;
                if (style.isStrikethrough()) flags |= WorldDrawList.ST_STRIKETHROUGH;
                if (style.isObfuscated()) flags |= WorldDrawList.ST_OBFUSCATED;
                if (style.getColor() != null) {
                    flags |= WorldDrawList.ST_COLOR;
                    rgb = style.getColor().getValue() & 0xFFFFFF;
                }
                Integer shadowColor = style.getShadowColor();
                if (shadowColor != null) {
                    flags |= WorldDrawList.ST_SHADOW_COLOR;
                    shadow = shadowColor;
                }
            }
            if (current[3] != 0 && (current[0] != flags || current[1] != rgb || current[2] != shadow)) {
                if (!text.isEmpty()) spans.add(new HorizonTextSpan(text.toString(), current[0], current[1], current[2]));
                text.setLength(0);
            }
            current[0] = flags;
            current[1] = rgb;
            current[2] = shadow;
            current[3] = 1;
            text.appendCodePoint(codepoint);
            return true;
        });
        if (!text.isEmpty()) spans.add(new HorizonTextSpan(text.toString(), current[0], current[1], current[2]));
        return spans;
    }

    /** Collects the styled spans of a formatted line into WORLD_TEXT_STYLED runs, merging equal styles. */
    private static List<WorldDrawList.Run> styledRuns(FormattedCharSequence sequence) {
        List<HorizonTextSpan> spans = gatherRuns(sequence);
        List<WorldDrawList.Run> runs = new ArrayList<>(spans.size());
        for (HorizonTextSpan span : spans) runs.add(new WorldDrawList.Run(span.text, (byte) span.styleFlags, span.rgb, span.shadowArgb));
        return runs;
    }

    /** Collects the styled spans of a formatted line into HUD TEXT_STYLED runs, merging equal styles. */
    public static List<DrawList.Run> hudStyledRuns(FormattedCharSequence sequence) {
        List<HorizonTextSpan> spans = gatherRuns(sequence);
        List<DrawList.Run> runs = new ArrayList<>(spans.size());
        for (HorizonTextSpan span : spans) runs.add(new DrawList.Run(span.text, (byte) span.styleFlags, span.rgb, span.shadowArgb));
        return runs;
    }

    /**
     * Transforms the world-text anchor {@code (x, y, 0)} by the passed matrix, the model offset and the
     * model-view matrix, returning {@code {x, y, z, unit}} where unit is the transformed font x-axis basis
     * length, or null when the anchor is not finite or the unit is not positive.
     */
    private static float[] worldAnchor(float x, float y, Matrix4f m) {
        Vector3f p = new Vector3f(x, y, 0.0F);
        if (m != null) m.transformPosition(p);
        Vector3f offset = RenderSystem.getModelOffset();
        if (offset != null) p.add(offset);
        Vector3f basis = new Vector3f(1.0F, 0.0F, 0.0F);
        if (m != null) m.transformDirection(basis);
        Matrix4f mv = RenderSystem.getModelViewMatrix();
        if (mv != null) {
            mv.transformDirection(basis);
            mv.transformPosition(p);
        }
        float unit = basis.length();
        if (!(unit > 0.0F) || !Float.isFinite(unit) || !Float.isFinite(p.x) || !Float.isFinite(p.y) || !Float.isFinite(p.z)) {
            return null;
        }
        return new float[]{p.x, p.y, p.z, unit};
    }

    /** World-space text: emits a WORLD_TEXT op instead of HUD text while the world hook is active. */
    private int drawInWorld(String s, float x, float y, int color, boolean shadow, Matrix4f m, Font.DisplayMode mode, int bg) {
        int adjusted = adjustColor(color);
        int advance = (int) x + DrawList.width(s) + (shadow ? 1 : 0);
        float[] anchor = worldAnchor(x, y, m);
        if (anchor == null) return advance;
        byte flags = 0;
        if (shadow) flags |= WorldDrawList.TEXT_SHADOW;
        if (mode == DisplayMode.SEE_THROUGH) flags |= WorldDrawList.TEXT_SEE_THROUGH;
        if (bg != 0) flags |= WorldDrawList.TEXT_BACKGROUND;
        WorldDrawList.text(s, anchor[0], anchor[1], anchor[2], anchor[3], adjusted, flags);
        return advance;
    }

    /** World-space styled text: emits a WORLD_TEXT_STYLED op with the same anchor and advance as {@link #drawInWorld}. */
    private int drawInWorldRuns(List<WorldDrawList.Run> runs, String plainForWidth, float x, float y, int color, boolean shadow, Matrix4f m, Font.DisplayMode mode, int bg) {
        int adjusted = adjustColor(color);
        int advance = (int) x + (plainForWidth != null ? DrawList.width(plainForWidth) : 0) + (shadow ? 1 : 0);
        float[] anchor = worldAnchor(x, y, m);
        if (anchor == null) return advance;
        byte flags = 0;
        if (shadow) flags |= WorldDrawList.TEXT_SHADOW;
        if (mode == DisplayMode.SEE_THROUGH) flags |= WorldDrawList.TEXT_SEE_THROUGH;
        if (bg != 0) flags |= WorldDrawList.TEXT_BACKGROUND;
        WorldDrawList.textStyled(anchor[0], anchor[1], anchor[2], anchor[3], adjusted, bg, flags, runs);
        return advance;
    }

    public String plainSubstrByWidth(String s, int width, boolean tail) {
        if (s == null) return "";
        if (!tail) return this.plainSubstrByWidth(s, width);
        int n = s.length();
        if (n == 0 || width < 0) return "";
        for (int i = 0; i < n; i++) {
            if (i > 0 && s.charAt(i - 1) == '§') continue;
            if (i + 1 < n && s.charAt(i) == '§') continue;
            if (DrawList.width(s.substring(i)) <= width) return s.substring(i);
        }
        return "";
    }

    public String plainSubstrByWidth(String s, int width) {
        if (s == null) return "";
        int n = s.length();
        if (n == 0 || width <= 0) return "";
        if (DrawList.width(s) <= width) return s;
        int best = 0;
        for (int i = 1; i <= n; i++) {
            char c = s.charAt(i - 1);
            if (c == '§') {
                if (i >= n) break;
                i++;
                best = i;
                continue;
            }
            if (Character.isHighSurrogate(c) && i < n && Character.isLowSurrogate(s.charAt(i))) continue;
            if (DrawList.width(s.substring(0, i)) <= width) {
                best = i;
            } else {
                break;
            }
        }
        while (best > 0 && s.charAt(best - 1) == '§') best--;
        return s.substring(0, best);
    }

    public List<FormattedCharSequence> split(FormattedText text, int width) {
        List<FormattedCharSequence> out = new ArrayList<>();
        if (text == null) return out;
        String s = text.getString();
        if (s == null) s = "";
        for (String paragraph : s.split("\n", -1)) {
            for (String line : wrap(paragraph, width)) {
                out.add(FormattedCharSequence.forward(line, Style.EMPTY));
            }
        }
        return out;
    }

    /** Greedy width wrapping of one paragraph (no newlines), keeping '§' formatting pairs whole. */
    private static List<String> wrap(String s, int width) {
        List<String> lines = new ArrayList<>();
        int n = s.length();
        if (n == 0) {
            lines.add("");
            return lines;
        }
        if (width <= 0) {
            lines.add(s);
            return lines;
        }
        int start = 0;
        while (start < n) {
            int end = start;
            int lastSpace = -1;
            while (end < n) {
                char c = s.charAt(end);
                int next = end + 1;
                if (c == '§') {
                    next = Math.min(n, end + 2);
                } else if (Character.isHighSurrogate(c) && end + 1 < n && Character.isLowSurrogate(s.charAt(end + 1))) {
                    next = end + 2;
                }
                if (DrawList.width(s.substring(start, next)) > width) break;
                end = next;
                if (s.charAt(end - 1) == ' ') lastSpace = end;
            }
            if (end == start) {
                char c = s.charAt(start);
                int next = start + 1;
                if (c == '§') next = Math.min(n, start + 2);
                else if (Character.isHighSurrogate(c) && start + 1 < n && Character.isLowSurrogate(s.charAt(start + 1))) next = start + 2;
                end = next;
            } else if (end < n && lastSpace > start) {
                if (s.charAt(end - 1) != ' ' && s.charAt(end) != ' ') end = lastSpace;
            }
            lines.add(s.substring(start, end));
            start = end;
            while (start < n && s.charAt(start) == ' ') start++;
        }
        if (lines.isEmpty()) lines.add("");
        return lines;
    }

    public StringSplitter getSplitter() { return this.splitter; }

    public enum DisplayMode { NORMAL, SEE_THROUGH, POLYGON_OFFSET }
}
