package dev.horizon.facade;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;

/**
 * What the mods drew this frame, as one flat little-endian buffer Horizon reads without crossing JNI
 * (crates/horizon-java-host/src/wire.rs decodes it; keep the two in step).
 *
 * <pre>
 * int  used bytes (this header included)
 * op 1 TEXT  float x, float y, int argb, byte shadow, short n, n bytes UTF-8 (legacy section codes kept)
 * op 2 FILL  float x1, y1, x2, y2, int argb            (GuiGraphics.fill, already transformed by the pose)
 * op 3 MESH  int pipeline, byte mode, int n, n x (float x, y, z, int argb)   (a recorded draw, model-view applied)
 * op 4 ITEM  float x, float y, int item, int count      (GuiGraphics.renderItem)
 * op 5 GRADIENT float x1, y1, x2, y2, int topArgb, int bottomArgb (GuiGraphics.fillGradient, pose applied)
 * op 6 SPRITE float x, y, w, h, int argb, short n, n bytes UTF-8 sprite id (GuiGraphics.blitSprite, pose applied)
 * op 7 TEXTURE float x, y, w, h, float u, v, srcW, srcH, texW, texH, int argb, short n, n bytes UTF-8 texture id
 *       (GuiGraphics.blit: source texel region u, v, srcW x srcH of a texW x texH texture, pose applied)
 * op 8 TEXTURED_MESH byte mode, byte uv_space (0 white texel, 1 shared-atlas UVs, 2 sprite-local 0..1 UVs of the
 *       texture id), short texture_len, texture_len bytes UTF-8 texture id (empty unless uv_space is 2), int n,
 *       n x (float x, y, z, int argb, float u, float v)                (a recorded draw, model-view applied)
 * op 9 SPRITE_REGION float x, y, w, h, float u, v, srcW, srcH, texW, texH, int argb, short n, n bytes UTF-8 sprite id
 *       (GuiGraphics.blitSprite with a source region: u, v, srcW x srcH of a texW x texH sprite, pose applied)
 * op 10 TEXT_STYLED float x, y, int argb, int bgArgb, byte flags (TEXT_SHADOW | TEXT_BACKGROUND), short run_count,
 *       then per run: byte style_flags (ST_*), int rgb (0xRRGGBB when ST_COLOR), int shadow_argb (0xAARRGGBB when
 *       ST_SHADOW_COLOR), short text_len, text_len bytes UTF-8 text        (20-byte header, 11 + text_len per run)
 * </pre>
 * Text and widths use Horizon's font: {@link #setAdvances} gets its glyph advances once at start.
 */
public final class DrawList {
    public static final byte TEXT = 1, FILL = 2, MESH = 3, ITEM = 4, GRADIENT = 5, SPRITE = 6, TEXTURE = 7, MESH_UV = 8, SPRITE_REGION = 9, TEXT_STYLED = 10;
    /** TEXT_STYLED flag bits. */
    public static final byte TEXT_SHADOW = 1, TEXT_BACKGROUND = 4, TEXT_FLAGS = TEXT_SHADOW | TEXT_BACKGROUND;
    /** TEXT_STYLED run style bits. */
    public static final byte ST_BOLD = 1, ST_ITALIC = 2, ST_UNDERLINED = 4, ST_STRIKETHROUGH = 8,
        ST_OBFUSCATED = 16, ST_COLOR = 32, ST_SHADOW_COLOR = 64;
    public static final int ST_FLAGS = ST_BOLD | ST_ITALIC | ST_UNDERLINED | ST_STRIKETHROUGH
        | ST_OBFUSCATED | ST_COLOR | ST_SHADOW_COLOR;
    /** Mesh modes on the wire. */
    public static final byte QUADS = 0, TRIANGLES = 1, TRIANGLE_STRIP = 2, TRIANGLE_FAN = 3, LINES = 4, DEBUG_LINES = 5, DEBUG_LINE_STRIP = 6;
    public static final ByteBuffer BUF = ByteBuffer.allocateDirect(1 << 20).order(ByteOrder.LITTLE_ENDIAN);
    /** Ops dropped this frame because the buffer was full. */
    public static int overflow;
    private static float[] advances = new float[0];
    private static final Map<Object, Integer> PIPELINE_IDS = new IdentityHashMap<>();
    private static final List<String> PIPELINE_NAMES = new ArrayList<>();

    static { clear(); }

    public static void clear() { BUF.clear(); BUF.putInt(0, 4); BUF.position(4); overflow = 0; }
    private static boolean room(int n) {
        if (BUF.remaining() >= n) return true;
        overflow++;
        return false;
    }
    private static void done() { BUF.putInt(0, BUF.position()); }

    public static void text(String s, float x, float y, int color, boolean shadow) {
        byte[] b = s.getBytes(StandardCharsets.UTF_8);
        int n = Math.min(b.length, 32767);
        if (!room(16 + n)) return;
        BUF.put(TEXT).putFloat(x).putFloat(y).putInt(color).put((byte) (shadow ? 1 : 0)).putShort((short) n).put(b, 0, n);
        done();
    }

    /** One styled span of a {@link #TEXT_STYLED} op. */
    public static final class Run {
        public final String text;
        public final byte styleFlags;
        public final int rgb;
        public final int shadowArgb;

        public Run(String text, byte styleFlags, int rgb, int shadowArgb) {
            this.text = text == null ? "" : text;
            this.styleFlags = (byte) (styleFlags & ST_FLAGS);
            this.rgb = rgb;
            this.shadowArgb = shadowArgb;
        }
    }

    private static byte[] utf8(String text) {
        if (text == null) text = "";
        byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
        int n = bytes.length;
        if (n > 32767) {
            n = 32767;
            while (n > 0 && (bytes[n] & 0xC0) == 0x80) n--;
            byte[] cut = new byte[n];
            System.arraycopy(bytes, 0, cut, 0, n);
            return cut;
        }
        return bytes;
    }

    /**
     * Records a TEXT_STYLED op: styled runs at {@code (x, y)} with default colour {@code argb}, background
     * colour {@code bgArgb} when {@code flags} has {@link #TEXT_BACKGROUND}, and per-run style bits
     * ({@link #ST_BOLD} ... {@link #ST_SHADOW_COLOR}), explicit RGB colour and shadow ARGB colour. Strings are
     * truncated on a UTF-8 codepoint boundary beyond 32767 bytes; returns false (and counts an overflow) when
     * the op does not fit in the buffer or has too many runs.
     */
    public static boolean textStyled(float x, float y, int argb, int bgArgb, byte flags, java.util.List<Run> runs) {
        int count = runs != null ? runs.size() : 0;
        if (count > 32767) { overflow++; return false; }
        byte[][] texts = new byte[count][];
        int kept = 0;
        long need = 20L;
        for (int i = 0; i < count; i++) {
            Run run = runs.get(i);
            if (run == null) continue;
            byte[] bytes = utf8(run.text);
            texts[kept++] = bytes;
            need += 11L + bytes.length;
        }
        if (kept > 32767 || need > BUF.remaining()) { overflow++; return false; }
        flags &= TEXT_FLAGS;
        BUF.put(TEXT_STYLED).putFloat(x).putFloat(y).putInt(argb).putInt(bgArgb).put(flags).putShort((short) kept);
        int k = 0;
        for (int i = 0; i < count; i++) {
            Run run = runs.get(i);
            if (run == null) continue;
            byte[] bytes = texts[k++];
            BUF.put((byte) (run.styleFlags & ST_FLAGS)).putInt(run.rgb).putInt(run.shadowArgb)
                .putShort((short) bytes.length).put(bytes, 0, bytes.length);
        }
        done();
        return true;
    }

    public static void fill(float x1, float y1, float x2, float y2, int color) {
        if (!room(21)) return;
        BUF.put(FILL).putFloat(x1).putFloat(y1).putFloat(x2).putFloat(y2).putInt(color);
        done();
    }
    public static void gradient(float x1, float y1, float x2, float y2, int topArgb, int bottomArgb) {
        if (!room(25)) return;
        BUF.put(GRADIENT).putFloat(x1).putFloat(y1).putFloat(x2).putFloat(y2).putInt(topArgb).putInt(bottomArgb);
        done();
    }
    public static void sprite(float x, float y, float w, float h, int argb, String sprite) {
        if (sprite == null) return;
        byte[] b = sprite.getBytes(StandardCharsets.UTF_8);
        if (b.length > 32767) return;
        if (!room(23 + b.length)) return;
        BUF.put(SPRITE).putFloat(x).putFloat(y).putFloat(w).putFloat(h).putInt(argb).putShort((short) b.length).put(b, 0, b.length);
        done();
    }
    public static void texture(float x, float y, float w, float h, float u, float v, float srcW, float srcH, float texW, float texH, int argb, String texture) {
        if (texture == null) return;
        byte[] b = texture.getBytes(StandardCharsets.UTF_8);
        if (b.length > 32767) return;
        if (!room(47 + b.length)) return;
        BUF.put(TEXTURE).putFloat(x).putFloat(y).putFloat(w).putFloat(h).putFloat(u).putFloat(v).putFloat(srcW).putFloat(srcH).putFloat(texW).putFloat(texH).putInt(argb).putShort((short) b.length).put(b, 0, b.length);
        done();
    }
    public static void item(float x, float y, int item, int count) {
        if (!room(17)) return;
        BUF.put(ITEM).putFloat(x).putFloat(y).putInt(item).putInt(count);
        done();
    }
    /** Starts a mesh of n vertices; the caller then calls {@link #vertex} n times and {@link #meshDone}. False when it does not fit. */
    public static boolean mesh(Object pipeline, String name, byte mode, int n) {
        if (!room(10 + n * 16)) return false;
        Integer id = PIPELINE_IDS.get(pipeline);
        if (id == null) { id = PIPELINE_NAMES.size(); PIPELINE_IDS.put(pipeline, id); PIPELINE_NAMES.add(name); }
        BUF.put(MESH).putInt(id).put(mode).putInt(n);
        return true;
    }
    public static void vertex(float x, float y, float z, int argb) { BUF.putFloat(x).putFloat(y).putFloat(z).putInt(argb); }
    public static void meshDone() { done(); }

    /**
     * Starts a textured mesh of n vertices (op TEXTURED_MESH); the caller then calls {@link #vertexUv} n times and
     * {@link #meshUvDone}. {@code uvSpace} is 0 (white texel), 1 (shared-atlas UVs) or 2 (sprite-local 0..1 UVs of
     * {@code texture}); the texture id is only encoded for uvSpace 2. False when the op does not fit.
     */
    public static boolean meshUv(String texture, byte uvSpace, byte mode, int n) {
        if (mode < QUADS || mode > DEBUG_LINE_STRIP || n < 0) { overflow++; return false; }
        if (uvSpace < 0 || uvSpace > 2) uvSpace = 0;
        byte[] tex = uvSpace == 2 && texture != null ? texture.getBytes(StandardCharsets.UTF_8) : new byte[0];
        if (tex.length > 32767) { overflow++; return false; }
        long need = 9L + tex.length + 24L * n;
        if (need > BUF.remaining()) { overflow++; return false; }
        BUF.put(MESH_UV).put(mode).put(uvSpace).putShort((short) tex.length).put(tex).putInt(n);
        return true;
    }
    public static void vertexUv(float x, float y, float z, int argb, float u, float v) {
        BUF.putFloat(x).putFloat(y).putFloat(z).putInt(argb).putFloat(u).putFloat(v);
    }
    public static void meshUvDone() { done(); }
    public static String pipelineName(int id) { return id >= 0 && id < PIPELINE_NAMES.size() ? PIPELINE_NAMES.get(id) : "?"; }

    /** Source-region sprite draw (op SPRITE_REGION): u, v, srcW x srcH texels of a texW x texH sprite. */
    public static void spriteRegion(float x, float y, float w, float h, float u, float v, float srcW, float srcH, float texW, float texH, int argb, String sprite) {
        if (sprite == null) return;
        byte[] b = sprite.getBytes(StandardCharsets.UTF_8);
        if (b.length > 32767) return;
        if (!room(47 + b.length)) return;
        BUF.put(SPRITE_REGION).putFloat(x).putFloat(y).putFloat(w).putFloat(h).putFloat(u).putFloat(v).putFloat(srcW).putFloat(srcH).putFloat(texW).putFloat(texH).putInt(argb).putShort((short) b.length).put(b, 0, b.length);
        done();
    }

    /** Horizon's glyph advances for the first chars (index = char); beyond them 6, vanilla's default width. */
    public static void setAdvances(float[] a) { advances = a; }

    /** Font.width of plain text: section codes are formatting (bold adds one per glyph, as vanilla). */
    public static int width(String s) {
        if (s == null) return 0;
        float w = 0; boolean fmt = false, bold = false;
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (fmt) {
                fmt = false;
                char k = Character.toLowerCase(c);
                if (k == 'l') bold = true;
                else if (k == 'r' || (k >= '0' && k <= '9') || (k >= 'a' && k <= 'f')) bold = false;
                continue;
            }
            if (c == '§') { fmt = true; continue; }
            w += (c < advances.length ? advances[c] : 6.0F) + (bold ? 1 : 0);
        }
        return (int) Math.ceil(w);
    }
}
