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
 * </pre>
 * Text and widths use Horizon's font: {@link #setAdvances} gets its glyph advances once at start.
 */
public final class DrawList {
    public static final byte TEXT = 1, FILL = 2, MESH = 3, ITEM = 4;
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
    public static void fill(float x1, float y1, float x2, float y2, int color) {
        if (!room(21)) return;
        BUF.put(FILL).putFloat(x1).putFloat(y1).putFloat(x2).putFloat(y2).putInt(color);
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
    public static String pipelineName(int id) { return id >= 0 && id < PIPELINE_NAMES.size() ? PIPELINE_NAMES.get(id) : "?"; }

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
