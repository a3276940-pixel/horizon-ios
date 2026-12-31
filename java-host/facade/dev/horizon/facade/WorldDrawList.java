package dev.horizon.facade;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;

/**
 * What the mods drew in world space this frame (MaLiLib/Litematica world render events), as one flat
 * little-endian buffer Horizon reads without crossing JNI (the Rust side decodes it; keep the two in step).
 *
 * <pre>
 * int  used bytes (this header included)
 * op 1 WORLD_MESH     short name_len, name_len bytes UTF-8 pipeline name, byte topology,
 *                     float line_width, int vertex_count,
 *                     vertex_count x (float x, float y, float z, int argb, float u, float v)
 * op 2 WORLD_MESH_UV  short name_len, name_len bytes UTF-8 pipeline name, byte topology,
 *                     float line_width, byte uv_space, short texture_len, texture_len bytes UTF-8 texture id,
 *                     int vertex_count,
 *                     vertex_count x (float x, float y, float z, int argb, float u, float v)
 * op 3 WORLD_TEXT     float x, float y, float z (view-space anchor: the transformed top-left of the line),
 *                     float unit (world units per font pixel), int argb, byte flags
 *                     (bit0 shadow, bit1 see-through/through walls, bit2 name-tag background),
 *                     short text_len, text_len bytes UTF-8 text
 * op 4 WORLD_TEXT_STYLED float x, y, z (view-space anchor as in WORLD_TEXT), float unit,
 *                     int argb (alpha in the top byte, default RGB in the low 24 bits), int bgArgb
 *                     (background colour when TEXT_BACKGROUND is set), byte flags (TEXT_*), short run_count,
 *                     then per run: byte style_flags (ST_*), int rgb (0xRRGGBB when ST_COLOR),
 *                     int shadowArgb (0xAARRGGBB when ST_SHADOW_COLOR), short text_len,
 *                     text_len bytes UTF-8 text                       (28-byte header, 11 + text_len per run)
 * </pre>
 *
 * <p>Filled by {@code Bridge.renderWorld()} through the recorders ({@code RecPass}, {@code RecVertexConsumer})
 * and exposed as {@code Bridge.worldDrawBuffer()} / {@code Bridge.WORLD_DRAW}. Topology: 0 = line list,
 * 1 = line strip, 2 = triangle list. Quads are emitted as two triangles by the
 * recorders, so every triangle-list vertex stream is ready for a triangle-list consumer. Coordinates are
 * the model-view transformed positions (the camera-relative world position with the camera view rotation,
 * model offset and pose matrices the mod drew with applied), as in {@link DrawList} meshes. {@code argb} is
 * 0xAARRGGBB.
 *
 * <p>WORLD_TEXT is emitted by {@code Font.drawInBatch} while {@code Bridge.worldRenderActive}. Its
 * position is the model/matrix/model-view/model-offset transformed {@code (x, y, 0)} (the top-left of
 * the text line, as in vanilla's font space), {@code unit} is the length of the transformed font
 * x-axis basis (one font pixel in world blocks: 0.025 at a name tag's scale) so the font's own pixel
 * geometry is preserved, and the flags pick shadow, through-walls and background.
 *
 * <p>WORLD_TEXT_STYLED is the styled counterpart of WORLD_TEXT (FormattedCharSequence draws and
 * background text): the op's argb carries the alpha and default RGB, each run its own style bits
 * and optional explicit RGB colour and shadow colour.
 *
 * <p>UV spaces of a WORLD_MESH_UV (WORLD_MESH is untextured, space 0):
 * <ul>
 *   <li>0: untextured, sample the white texel;</li>
 *   <li>1: global shared-atlas UVs already (use u, v directly);</li>
 *   <li>2: sprite-local 0..1 UVs of the texture id (mapped through Horizon's atlas sprite rect).</li>
 * </ul>
 */
public final class WorldDrawList {
    public static final byte WORLD_MESH = 1;
    public static final byte WORLD_MESH_UV = 2;
    public static final byte WORLD_TEXT = 3;
    public static final byte WORLD_TEXT_STYLED = 4;
    /** Topology bytes on the wire. */
    public static final byte LINES = 0, LINE_STRIP = 1, TRIANGLES = 2;
    /** UV spaces. */
    public static final byte UV_NONE = 0, UV_ATLAS = 1, UV_SPRITE = 2;
    /** WORLD_TEXT flag bits. */
    public static final byte TEXT_SHADOW = 1, TEXT_SEE_THROUGH = 2, TEXT_BACKGROUND = 4;
    private static final byte TEXT_FLAGS = TEXT_SHADOW | TEXT_SEE_THROUGH | TEXT_BACKGROUND;
    /** WORLD_TEXT_STYLED run style bits. */
    public static final byte ST_BOLD = 1, ST_ITALIC = 2, ST_UNDERLINED = 4, ST_STRIKETHROUGH = 8,
        ST_OBFUSCATED = 16, ST_COLOR = 32, ST_SHADOW_COLOR = 64;
    private static final int ST_FLAGS = ST_BOLD | ST_ITALIC | ST_UNDERLINED | ST_STRIKETHROUGH
        | ST_OBFUSCATED | ST_COLOR | ST_SHADOW_COLOR;
    public static final ByteBuffer BUF = ByteBuffer.allocateDirect(4 << 20).order(ByteOrder.LITTLE_ENDIAN);
    /** Ops dropped this frame because the buffer was full or a mesh was incomplete. */
    public static int overflow;
    private static boolean active;
    private static int meshStart;
    private static int expected;
    private static int written;

    static { reset(); }

    /** Clears the buffer (the header stays 4 bytes) and starts a new world frame. */
    public static void reset() {
        BUF.clear();
        BUF.putInt(0, 4);
        BUF.position(4);
        overflow = 0;
        active = false;
        meshStart = expected = written = 0;
    }
    public static void clear() { reset(); }

    private static boolean room(int n) {
        if (BUF.remaining() >= n) return true;
        overflow++;
        return false;
    }
    private static void done() { BUF.putInt(0, BUF.position()); }

    private static void abortMesh() {
        if (!active) return;
        BUF.position(meshStart);
        overflow++;
        active = false;
        expected = written = 0;
        done();
    }

    /**
     * Starts an untextured world mesh of {@code vertexCount} vertices: the caller then calls
     * {@link #vertex} exactly that many times and finishes with {@link #endMesh}.
     */
    public static boolean beginMesh(String pipeline, byte topology, float lineWidth, int vertexCount) {
        return beginMesh(pipeline, topology, lineWidth, vertexCount, UV_NONE, null);
    }

    /**
     * Starts a world mesh of {@code vertexCount} vertices with a UV space: 0 untextured (op WORLD_MESH),
     * 1 global atlas UVs, 2 sprite-local 0..1 UVs of {@code texture} (both op WORLD_MESH_UV). Returns
     * false (and drops the op) when it does not fit in the buffer.
     */
    public static boolean beginMesh(String pipeline, byte topology, float lineWidth, int vertexCount, int uvSpace, String texture) {
        if (active) abortMesh();
        if (pipeline == null) pipeline = "unknown";
        if (uvSpace < UV_NONE || uvSpace > UV_SPRITE) uvSpace = UV_NONE;
        if (uvSpace == UV_NONE) texture = null;
        byte[] name = pipeline.getBytes(StandardCharsets.UTF_8);
        byte[] tex = texture != null ? texture.getBytes(StandardCharsets.UTF_8) : new byte[0];
        if (name.length > 32767 || tex.length > 32767 || vertexCount < 0) { overflow++; return false; }
        long header = uvSpace == UV_NONE ? 12L : 15L + tex.length;
        long need = header + name.length + 24L * vertexCount;
        if (need > BUF.remaining()) { overflow++; return false; }
        meshStart = BUF.position();
        if (uvSpace == UV_NONE) {
            BUF.put(WORLD_MESH).putShort((short) name.length).put(name).put(topology).putFloat(lineWidth).putInt(vertexCount);
        } else {
            BUF.put(WORLD_MESH_UV).putShort((short) name.length).put(name).put(topology).putFloat(lineWidth)
                .put((byte) uvSpace).putShort((short) tex.length).put(tex).putInt(vertexCount);
        }
        if (vertexCount == 0) {
            active = false;
            expected = written = 0;
            done();
            return true;
        }
        active = true;
        expected = vertexCount;
        written = 0;
        return true;
    }
    /** Shorthand for {@link #beginMesh}: starts a mesh of n vertices. */
    public static boolean mesh(String pipeline, byte topology, float lineWidth, int vertexCount) {
        return beginMesh(pipeline, topology, lineWidth, vertexCount);
    }

    public static void vertex(float x, float y, float z, int argb, float u, float v) {
        if (!active || written >= expected) return;
        BUF.putFloat(x).putFloat(y).putFloat(z).putInt(argb).putFloat(u).putFloat(v);
        written++;
    }
    public static void vertex(float x, float y, float z, int argb) {
        vertex(x, y, z, argb, 0.0F, 0.0F);
    }

    /** Finishes the mesh started by {@link #beginMesh}; an incomplete mesh is dropped. */
    public static void endMesh() {
        if (!active) return;
        int got = written;
        boolean complete = got == expected;
        active = false;
        expected = written = 0;
        if (!complete) {
            BUF.position(meshStart);
            overflow++;
        }
        done();
    }
    public static void meshDone() { endMesh(); }

    /**
     * Records a WORLD_TEXT op: {@code text} drawn in the world at the view-space anchor
     * {@code (x, y, z)} (the transformed top-left of the line), one font pixel being {@code unit}
     * world units, in 0xAARRGGBB {@code argb}. {@code flags} is any of {@link #TEXT_SHADOW},
     * {@link #TEXT_SEE_THROUGH} and {@link #TEXT_BACKGROUND}. Returns false (and counts an
     * overflow) when the text does not fit in the buffer; the text is truncated on a UTF-8
     * codepoint boundary beyond 32767 bytes.
     */
    public static boolean text(String text, float x, float y, float z, float unit, int argb, byte flags) {
        if (text == null) text = "";
        byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
        int n = bytes.length;
        if (n > 32767) {
            n = 32767;
            while (n > 0 && (bytes[n] & 0xC0) == 0x80) n--;
        }
        flags &= TEXT_FLAGS;
        if (active) abortMesh();
        if (!room(24 + n)) return false;
        BUF.put(WORLD_TEXT).putFloat(x).putFloat(y).putFloat(z).putFloat(unit).putInt(argb).put(flags)
            .putShort((short) n).put(bytes, 0, n);
        done();
        return true;
    }

    /** One styled span of a {@link #WORLD_TEXT_STYLED} op. */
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
     * Records a WORLD_TEXT_STYLED op: styled runs drawn in the world at the same view-space anchor and font
     * pixel size as {@link #text}, with the background colour {@code bgArgb} when {@code flags} has
     * {@link #TEXT_BACKGROUND}, and each run's style bits ({@link #ST_BOLD} ... {@link #ST_SHADOW_COLOR}),
     * explicit RGB colour and shadow ARGB colour. An active mesh is aborted first. Strings are truncated on a
     * UTF-8 codepoint boundary beyond 32767 bytes; returns false (and counts an overflow) when the op does not
     * fit in the buffer or has too many runs.
     */
    public static boolean textStyled(float x, float y, float z, float unit, int argb, int bgArgb, byte flags, java.util.List<Run> runs) {
        if (active) abortMesh();
        int count = runs != null ? runs.size() : 0;
        if (count > 32767) { overflow++; return false; }
        byte[][] texts = new byte[count][];
        int kept = 0;
        long need = 28L;
        for (int i = 0; i < count; i++) {
            Run run = runs.get(i);
            if (run == null) continue;
            byte[] bytes = utf8(run.text);
            texts[kept++] = bytes;
            need += 11L + bytes.length;
        }
        if (kept > 32767 || need > BUF.remaining()) { overflow++; return false; }
        flags &= TEXT_FLAGS;
        BUF.put(WORLD_TEXT_STYLED).putFloat(x).putFloat(y).putFloat(z).putFloat(unit).putInt(argb).putInt(bgArgb).put(flags)
            .putShort((short) kept);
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
}
