package dev.horizon.facade.gpu;

import com.mojang.blaze3d.buffers.GpuBuffer;
import com.mojang.blaze3d.pipeline.RenderPipeline;
import com.mojang.blaze3d.systems.RenderPass;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.blaze3d.systems.ScissorState;
import com.mojang.blaze3d.textures.GpuTexture;
import com.mojang.blaze3d.vertex.VertexFormat;
import com.mojang.blaze3d.vertex.VertexFormatElement;
import dev.horizon.facade.DrawList;
import dev.horizon.facade.Miss;
import dev.horizon.facade.WorldDrawList;
import dev.horizon.host.Bridge;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.Collection;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import org.joml.Matrix4f;
import org.joml.Vector3f;

/**
 * RenderPass recorder: on a draw it reads the bound vertex buffer with the pipeline's VertexFormat
 * (position, colour, UV0), resolves the index buffer or the sequential index buffer, applies the current
 * model-view matrix, model offset and shader colour, and appends one mesh to DrawList with the pipeline's id
 * (a TEXTURED_MESH when the format has UVs or a texture is bound), or to WorldDrawList while
 * {@link Bridge#worldRenderActive} (world overlays from MaLiLib's RenderContext / RenderObjectVbo and
 * Litematica's schematic renderer).
 *
 * <p>Both {@code draw} (non-indexed), {@code drawIndexed} and {@code drawMultipleIndexed} are supported.
 * Vanilla 1.21.5 buffer conventions are honoured: QUADS buffers built by BufferBuilder have 6 indices per quad
 * (the sequential index buffer), LINES/LINE_STRIP buffers duplicate vertices twice per endpoint, and
 * {@code drawMultipleIndexed} passes a per-draw uniform uploader (Litematica uploads "ModelOffset" per chunk).
 */
public final class RecPass implements RenderPass {
    private static final float[] QUAD_EXPAND = {0, 1, 2, 2, 3, 0};

    private RenderPipeline pipeline;
    private RecBuffer vertices;
    private RecBuffer indexBuffer;
    private VertexFormat.IndexType indexType = VertexFormat.IndexType.INT;
    private float lineWidth;
    private final Map<String, GpuTexture> samplers = new HashMap<>();
    private final Map<String, float[]> floatUniforms = new HashMap<>();
    private final Map<String, int[]> intUniforms = new HashMap<>();
    private final Map<String, Matrix4f> matrixUniforms = new HashMap<>();
    private final Vector3f tmp = new Vector3f();

    @Override public void setPipeline(RenderPipeline p) { this.pipeline = p; this.lineWidth = 0.0F; }
    @Override public void bindSampler(String name, GpuTexture t) { if (name != null) this.samplers.put(name, t); }
    @Override public void setUniform(String name, int... v) {
        if (name == null) return;
        this.intUniforms.put(name, v == null ? new int[0] : v.clone());
    }
    @Override public void setUniform(String name, float... v) {
        if (name == null) return;
        float[] copy = v == null ? new float[0] : v.clone();
        this.floatUniforms.put(name, copy);
        if ("LineWidth".equals(name) && copy.length > 0) this.lineWidth = copy[0];
    }
    @Override public void setUniform(String name, Matrix4f m) {
        if (name == null) return;
        this.matrixUniforms.put(name, m == null ? null : new Matrix4f(m));
    }
    @Override public void enableScissor(ScissorState s) {}
    @Override public void enableScissor(int x, int y, int w, int h) {}
    @Override public void disableScissor() {}

    @Override public void setVertexBuffer(int slot, GpuBuffer b) {
        if (slot == 0) {
            if (b instanceof RecBuffer r) this.vertices = r;
            else if (b == null) this.vertices = null;
            else Miss.hit("RenderPass.setVertexBuffer unsupported buffer");
        } else if (b != null) {
            Miss.hit("RenderPass.setVertexBuffer slot " + slot);
        }
    }

    @Override public void setIndexBuffer(GpuBuffer b, VertexFormat.IndexType t) {
        if (b == null) {
            this.indexBuffer = null;
        } else if (b instanceof RecBuffer r) {
            this.indexBuffer = r;
        } else {
            this.indexBuffer = null;
            Miss.hit("RenderPass.setIndexBuffer unsupported buffer");
        }
        this.indexType = t != null ? t : VertexFormat.IndexType.INT;
    }

    @Override public void draw(int first, int count) {
        if (this.pipeline == null || this.vertices == null) { Miss.hit("RenderPass draw without pipeline or vertices"); return; }
        if (count <= 0) return;
        int stride = this.pipeline.getVertexFormat().getVertexSize();
        if (stride <= 0) return;
        int cap = this.vertices.data.length / stride;
        int start = Math.max(0, first);
        int n = Math.min(count, cap - start);
        if (n <= 0) return;
        int[] seq = new int[n];
        for (int i = 0; i < n; i++) seq[i] = start + i;
        this.submit(this.vertices, seq, false, null);
    }

    @Override public void drawIndexed(int first, int count) {
        if (this.pipeline == null || this.vertices == null) { Miss.hit("RenderPass drawIndexed without pipeline or vertices"); return; }
        if (count <= 0) return;
        this.submitIndexed(this.vertices, this.indexBuffer, this.indexType, first, count, null);
    }

    @Override public void drawMultipleIndexed(Collection<RenderPass.Draw> draws, GpuBuffer sequentialIb, VertexFormat.IndexType sequentialType) {
        if (this.pipeline == null) { Miss.hit("RenderPass.drawMultipleIndexed without pipeline"); return; }
        if (draws == null) return;
        for (RenderPass.Draw draw : draws) {
            if (draw == null) continue;
            RecBuffer vb = draw.vertexBuffer() instanceof RecBuffer r ? r : null;
            if (vb == null) { Miss.hit("RenderPass.drawMultipleIndexed vertex buffer"); continue; }
            if (draw.slot() != 0) Miss.hit("RenderPass.drawMultipleIndexed slot " + draw.slot());
            RecBuffer ib;
            VertexFormat.IndexType it;
            GpuBuffer rawIb = draw.indexBuffer();
            if (rawIb != null) {
                if (!(rawIb instanceof RecBuffer r)) { Miss.hit("RenderPass.drawMultipleIndexed index buffer"); continue; }
                ib = r;
                it = draw.indexType() != null ? draw.indexType() : (sequentialType != null ? sequentialType : VertexFormat.IndexType.SHORT);
            } else if (sequentialIb != null) {
                if (!(sequentialIb instanceof RecBuffer r)) { Miss.hit("RenderPass.drawMultipleIndexed sequential buffer"); continue; }
                ib = r;
                it = draw.indexType() != null ? draw.indexType() : (sequentialType != null ? sequentialType : VertexFormat.IndexType.SHORT);
            } else {
                ib = this.indexBuffer;
                it = draw.indexType() != null ? draw.indexType()
                    : (sequentialType != null ? sequentialType
                    : (this.indexType != null ? this.indexType : VertexFormat.IndexType.SHORT));
            }
            Map<String, float[]> perDraw = null;
            java.util.function.Consumer<RenderPass.UniformUploader> consumer = draw.uniformUploaderConsumer();
            if (consumer != null) {
                Map<String, float[]> target = new HashMap<>();
                try {
                    consumer.accept((name, values) -> {
                        if (name != null) target.put(name, values == null ? new float[0] : values.clone());
                    });
                } catch (Throwable t) {
                    Miss.hit("RenderPass.UniformUploader threw " + t.getClass().getSimpleName());
                }
                perDraw = target;
            }
            this.submitIndexedWithVertex(vb, ib, it, draw.firstIndex(), draw.indexCount(), perDraw);
        }
    }

    @Override public void close() {}

    private void submitIndexed(RecBuffer vb, RecBuffer ib, VertexFormat.IndexType it, int first, int count, Map<String, float[]> drawUniforms) {
        this.submitIndexedWithVertex(this.vertices, ib, it, first, count, drawUniforms);
    }

    private void submitIndexedWithVertex(RecBuffer vb, RecBuffer ib, VertexFormat.IndexType rawIt, int first, int count, Map<String, float[]> drawUniforms) {
        if (this.pipeline == null || vb == null) { Miss.hit("RenderPass indexed draw without pipeline or vertices"); return; }
        if (count <= 0) return;
        VertexFormat.Mode mode = this.pipeline.getVertexFormatMode();
        RecBuffer buf = ib;
        VertexFormat.IndexType it = rawIt != null ? rawIt : VertexFormat.IndexType.INT;
        if (buf == null) {
            RenderSystem.AutoStorageIndexBuffer seq = RenderSystem.getSequentialBuffer(mode);
            if (seq != null) {
                GpuBuffer b = seq.getBuffer(count);
                if (b instanceof RecBuffer r) { buf = r; it = seq.type(); }
            }
        }
        if (buf == null) { Miss.hit("RenderPass indexed draw without index buffer"); return; }
        int stride = this.pipeline.getVertexFormat().getVertexSize();
        if (stride <= 0) return;
        int vertexCap = vb.data.length / stride;
        if (vertexCap <= 0) return;
        int indexSize = it == VertexFormat.IndexType.SHORT ? 2 : 4;
        int available = buf.data.length / indexSize;
        if (first < 0 || first >= available) return;
        int n = Math.min(count, available - first);
        if (n <= 0) return;
        ByteBuffer ibb = ByteBuffer.wrap(buf.data).order(ByteOrder.LITTLE_ENDIAN);
        int[] seq = new int[n];
        int got = 0;
        for (int i = 0; i < n; i++) {
            int pos = (first + i) * indexSize;
            int idx = it == VertexFormat.IndexType.SHORT
                ? ibb.getShort(pos) & 0xFFFF
                : ibb.getInt(pos);
            if (idx < 0 || idx >= vertexCap) continue;
            seq[got++] = idx;
        }
        if (got == 0) return;
        if (got != seq.length) seq = java.util.Arrays.copyOf(seq, got);
        this.submit(vb, seq, true, drawUniforms);
    }

    private void submit(RecBuffer vb, int[] seq, boolean indexed, Map<String, float[]> drawUniforms) {
        if (Bridge.worldRenderActive) {
            this.recordWorld(vb, seq, indexed, drawUniforms);
        } else {
            this.recordHud(vb, seq, indexed, drawUniforms);
        }
    }

    private static byte wireMode(VertexFormat.Mode m) {
        if (m == VertexFormat.Mode.QUADS) return DrawList.QUADS;
        if (m == VertexFormat.Mode.TRIANGLES) return DrawList.TRIANGLES;
        if (m == VertexFormat.Mode.TRIANGLE_STRIP) return DrawList.TRIANGLE_STRIP;
        if (m == VertexFormat.Mode.TRIANGLE_FAN) return DrawList.TRIANGLE_FAN;
        if (m == VertexFormat.Mode.LINES) return DrawList.LINES;
        if (m == VertexFormat.Mode.DEBUG_LINES) return DrawList.DEBUG_LINES;
        return DrawList.DEBUG_LINE_STRIP;
    }

    private float[] uniform(Map<String, float[]> perDraw, String name) {
        if (perDraw != null) {
            float[] v = perDraw.get(name);
            if (v != null) return v;
        }
        return this.floatUniforms.get(name);
    }

    private float effectiveLineWidth(Map<String, float[]> perDraw) {
        float[] lw = this.uniform(perDraw, "LineWidth");
        if (lw != null && lw.length > 0 && lw[0] > 0.0F && Float.isFinite(lw[0])) return lw[0];
        if (this.lineWidth > 0.0F && Float.isFinite(this.lineWidth)) return this.lineWidth;
        float w = RenderSystem.getShaderLineWidth();
        return w > 0.0F && Float.isFinite(w) ? w : 1.0F;
    }

    private void modelOffset(Map<String, float[]> perDraw, float[] out) {
        float[] mo = this.uniform(perDraw, "ModelOffset");
        if (mo != null && mo.length >= 3 && Float.isFinite(mo[0]) && Float.isFinite(mo[1]) && Float.isFinite(mo[2])) {
            out[0] = mo[0]; out[1] = mo[1]; out[2] = mo[2];
        } else {
            Vector3f off = RenderSystem.getModelOffset();
            out[0] = off.x; out[1] = off.y; out[2] = off.z;
        }
    }

    // ---- HUD path (DrawList) ----

    private void recordHud(RecBuffer vb, int[] seq, boolean indexed, Map<String, float[]> drawUniforms) {
        VertexFormat fmt = this.pipeline.getVertexFormat();
        int stride = fmt.getVertexSize();
        if (stride <= 0) return;
        int posOff = -1, colOff = -1, uvOff = -1;
        VertexFormatElement.Type uvType = null;
        boolean hasUv = false;
        for (VertexFormatElement e : fmt.getElements()) {
            VertexFormatElement.Usage u = e.usage();
            if (u == VertexFormatElement.Usage.POSITION && posOff < 0) posOff = fmt.getOffset(e);
            else if (u == VertexFormatElement.Usage.COLOR && colOff < 0) colOff = fmt.getOffset(e);
            else if (u == VertexFormatElement.Usage.UV && e.index() == 0) {
                uvOff = fmt.getOffset(e);
                uvType = e.type();
                hasUv = true;
            }
        }
        if (posOff < 0) return;
        VertexFormat.Mode mode = this.pipeline.getVertexFormatMode();
        byte wire;
        int outN;
        int[] order = null;
        if (indexed && (mode == VertexFormat.Mode.QUADS || mode == VertexFormat.Mode.TRIANGLES)) {
            wire = DrawList.TRIANGLES;
            outN = seq.length / 3 * 3;
        } else if (mode == VertexFormat.Mode.LINES) {
            wire = DrawList.LINES;
            boolean thick = indexed ? (seq.length >= 6 && seq.length % 6 == 0)
                : (seq.length >= 4 && samePos(vb, seq[0], seq[1], stride, posOff) && samePos(vb, seq[2], seq[3], stride, posOff));
            if (thick) {
                int groups = indexed ? seq.length / 6 : seq.length / 4;
                order = new int[groups * 2];
                for (int g = 0; g < groups; g++) {
                    order[g * 2] = indexed ? seq[g * 6] : seq[g * 4];
                    order[g * 2 + 1] = indexed ? seq[g * 6 + 2] : seq[g * 4 + 2];
                }
                outN = order.length;
            } else {
                outN = seq.length / 2 * 2;
            }
        } else if (mode == VertexFormat.Mode.LINE_STRIP) {
            wire = DrawList.DEBUG_LINE_STRIP;
            boolean dup = seq.length >= 4 && samePos(vb, seq[0], seq[1], stride, posOff)
                && samePos(vb, seq[2], seq[3], stride, posOff);
            if (dup) {
                int points = seq.length / 2;
                order = new int[points];
                for (int k = 0; k < points; k++) order[k] = seq[k * 2];
                outN = points >= 2 ? points : 0;
            } else {
                outN = seq.length >= 2 ? seq.length : 0;
            }
        } else {
            wire = wireMode(mode);
            outN = seq.length;
            if (wire == DrawList.LINES || wire == DrawList.DEBUG_LINES) outN = outN / 2 * 2;
            if (wire == DrawList.TRIANGLES) outN = outN / 3 * 3;
            if (outN <= 0) return;
        }
        if (outN <= 0) return;
        ByteBuffer bb = ByteBuffer.wrap(vb.data).order(ByteOrder.LITTLE_ENDIAN);
        Matrix4f mv = RenderSystem.getModelViewMatrix();
        float[] off = new float[3];
        this.modelOffset(drawUniforms, off);
        float[] sc = RenderSystem.getShaderColor();
        GpuTexture bound = this.boundSampler();
        String boundId = textureId(bound);
        if (hasUv || boundId != null) {
            // Textured HUD mesh: 0 white texel, 1 shared-atlas UVs, 2 sprite-local 0..1 UVs of the bound texture.
            int uvSpace;
            String texture = null;
            if (boundId != null && !isBlockAtlas(boundId)) {
                uvSpace = WorldDrawList.UV_SPRITE;
                texture = boundId;
            } else if (hasUv) {
                uvSpace = WorldDrawList.UV_ATLAS;
            } else {
                uvSpace = WorldDrawList.UV_NONE;
            }
            if (!DrawList.meshUv(texture, (byte) uvSpace, wire, outN)) return;
            for (int k = 0; k < outN; k++) {
                int vertex = order != null ? order[k] : seq[k];
                this.hudVertex(bb, vertex, stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
            }
            DrawList.meshUvDone();
            return;
        }
        if (!DrawList.mesh(this.pipeline, String.valueOf(this.pipeline.getLocation()), wire, outN)) return;
        for (int k = 0; k < outN; k++) {
            int vertex = order != null ? order[k] : seq[k];
            int base = vertex * stride;
            if (base < 0 || base + posOff + 12 > bb.limit()) continue;
            mv.transformPosition(bb.getFloat(base + posOff) + off[0], bb.getFloat(base + posOff + 4) + off[1], bb.getFloat(base + posOff + 8) + off[2], this.tmp);
            float r = 1.0F, g = 1.0F, b = 1.0F, a = 1.0F;
            if (colOff >= 0 && base + colOff + 4 <= bb.limit()) {
                r = (bb.get(base + colOff) & 255) / 255.0F;
                g = (bb.get(base + colOff + 1) & 255) / 255.0F;
                b = (bb.get(base + colOff + 2) & 255) / 255.0F;
                a = (bb.get(base + colOff + 3) & 255) / 255.0F;
            }
            int argb = (clamp255(a * sc[3]) << 24) | (clamp255(r * sc[0]) << 16) | (clamp255(g * sc[1]) << 8) | clamp255(b * sc[2]);
            DrawList.vertex(this.tmp.x, this.tmp.y, this.tmp.z, argb);
        }
        DrawList.meshDone();
    }

    // ---- world path (WorldDrawList) ----

    private void recordWorld(RecBuffer vb, int[] seq, boolean indexed, Map<String, float[]> drawUniforms) {
        VertexFormat fmt = this.pipeline.getVertexFormat();
        int stride = fmt.getVertexSize();
        if (stride <= 0) return;
        int posOff = -1, colOff = -1, uvOff = -1;
        VertexFormatElement.Type uvType = null;
        boolean hasUv = false;
        for (VertexFormatElement e : fmt.getElements()) {
            VertexFormatElement.Usage u = e.usage();
            if (u == VertexFormatElement.Usage.POSITION && posOff < 0) posOff = fmt.getOffset(e);
            else if (u == VertexFormatElement.Usage.COLOR && colOff < 0) colOff = fmt.getOffset(e);
            else if (u == VertexFormatElement.Usage.UV && e.index() == 0) {
                uvOff = fmt.getOffset(e);
                uvType = e.type();
                hasUv = true;
            }
        }
        if (posOff < 0 || stride <= 0) return;

        VertexFormat.Mode mode = this.pipeline.getVertexFormatMode();
        byte topology;
        long outCount;
        if (mode == VertexFormat.Mode.LINES) {
            topology = WorldDrawList.LINES;
            boolean thick = indexed ? (seq.length >= 6 && seq.length % 6 == 0)
                : (seq.length >= 4 && samePos(vb, seq[0], seq[1], stride, posOff) && samePos(vb, seq[2], seq[3], stride, posOff));
            int groups = thick ? (indexed ? seq.length / 6 : seq.length / 4) : 0;
            outCount = thick ? (long) groups * 2L : (long) seq.length / 2L * 2L;
        } else if (mode == VertexFormat.Mode.LINE_STRIP) {
            topology = WorldDrawList.LINE_STRIP;
            boolean dup = seq.length >= 4 && samePos(vb, seq[0], seq[1], stride, posOff)
                && samePos(vb, seq[2], seq[3], stride, posOff);
            int points = dup ? seq.length / 2 : seq.length;
            outCount = points >= 2 ? points : 0;
        } else if (mode == VertexFormat.Mode.DEBUG_LINES) {
            topology = WorldDrawList.LINES;
            outCount = (long) seq.length / 2L * 2L;
        } else if (mode == VertexFormat.Mode.DEBUG_LINE_STRIP) {
            topology = WorldDrawList.LINE_STRIP;
            outCount = seq.length >= 2 ? seq.length : 0;
        } else if (mode == VertexFormat.Mode.TRIANGLES) {
            topology = WorldDrawList.TRIANGLES;
            outCount = (long) seq.length / 3L * 3L;
        } else if (mode == VertexFormat.Mode.QUADS) {
            topology = WorldDrawList.TRIANGLES;
            outCount = indexed ? (long) seq.length / 3L * 3L : (long) (seq.length / 4) * 6L;
        } else if (mode == VertexFormat.Mode.TRIANGLE_STRIP) {
            topology = WorldDrawList.TRIANGLES;
            outCount = seq.length >= 3 ? (long) (seq.length - 2) * 3L : 0;
        } else if (mode == VertexFormat.Mode.TRIANGLE_FAN) {
            topology = WorldDrawList.TRIANGLES;
            outCount = seq.length >= 3 ? (long) (seq.length - 2) * 3L : 0;
        } else {
            return;
        }
        if (outCount < 2 || outCount > Integer.MAX_VALUE) return;

        // Bound texture / UV space (see WorldDrawList): 0 untextured, 1 shared atlas UVs, 2 sprite-local UVs + texture id.
        GpuTexture bound = this.boundSampler();
        String boundId = textureId(bound);
        int uvSpace;
        String texture = null;
        if (boundId != null && !isBlockAtlas(boundId)) {
            uvSpace = WorldDrawList.UV_SPRITE;
            texture = boundId;
        } else if (hasUv) {
            uvSpace = WorldDrawList.UV_ATLAS;
        } else {
            uvSpace = WorldDrawList.UV_NONE;
        }
        String name = String.valueOf(this.pipeline.getLocation());
        float lw = this.effectiveLineWidth(drawUniforms);
        if (!WorldDrawList.beginMesh(name, topology, lw, (int) outCount, uvSpace, texture)) return;

        ByteBuffer bb = ByteBuffer.wrap(vb.data).order(ByteOrder.LITTLE_ENDIAN);
        Matrix4f mv = RenderSystem.getModelViewMatrix();
        float[] off = new float[3];
        this.modelOffset(drawUniforms, off);
        float[] sc = RenderSystem.getShaderColor();

        if (mode == VertexFormat.Mode.LINES) {
            boolean thick = indexed ? (seq.length >= 6 && seq.length % 6 == 0)
                : (seq.length >= 4 && samePos(vb, seq[0], seq[1], stride, posOff) && samePos(vb, seq[2], seq[3], stride, posOff));
            if (thick) {
                if (indexed) {
                    for (int g = 0; g * 6 + 2 < seq.length; g++) {
                        this.worldVertex(bb, seq[g * 6], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                        this.worldVertex(bb, seq[g * 6 + 2], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                    }
                } else {
                    for (int g = 0; g * 4 + 2 < seq.length; g++) {
                        this.worldVertex(bb, seq[g * 4], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                        this.worldVertex(bb, seq[g * 4 + 2], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                    }
                }
            } else {
                for (int i = 0; i + 1 < seq.length; i += 2) {
                    this.worldVertex(bb, seq[i], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                    this.worldVertex(bb, seq[i + 1], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                }
            }
        } else if (mode == VertexFormat.Mode.LINE_STRIP) {
            boolean dup = seq.length >= 4 && samePos(vb, seq[0], seq[1], stride, posOff)
                && samePos(vb, seq[2], seq[3], stride, posOff);
            if (dup) {
                int points = seq.length / 2;
                for (int k = 0; k < points; k++) {
                    this.worldVertex(bb, seq[k * 2], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                }
            } else {
                for (int i = 0; i < seq.length; i++) {
                    this.worldVertex(bb, seq[i], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                }
            }
        } else if (mode == VertexFormat.Mode.DEBUG_LINES || mode == VertexFormat.Mode.DEBUG_LINE_STRIP) {
            int n = mode == VertexFormat.Mode.DEBUG_LINES ? (seq.length / 2 * 2) : seq.length;
            for (int i = 0; i < n; i++) {
                this.worldVertex(bb, seq[i], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
            }
        } else if (mode == VertexFormat.Mode.TRIANGLES || (mode == VertexFormat.Mode.QUADS && indexed)) {
            int n = seq.length / 3 * 3;
            for (int i = 0; i < n; i++) {
                this.worldVertex(bb, seq[i], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
            }
        } else if (mode == VertexFormat.Mode.QUADS) {
            int quads = seq.length / 4;
            for (int q = 0; q < quads; q++) {
                int base = q * 4;
                this.worldVertex(bb, seq[base], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                this.worldVertex(bb, seq[base + 1], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                this.worldVertex(bb, seq[base + 2], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                this.worldVertex(bb, seq[base + 2], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                this.worldVertex(bb, seq[base + 3], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                this.worldVertex(bb, seq[base], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
            }
        } else if (mode == VertexFormat.Mode.TRIANGLE_STRIP) {
            for (int i = 0; i + 2 < seq.length; i++) {
                if ((i & 1) == 0) {
                    this.worldVertex(bb, seq[i], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                    this.worldVertex(bb, seq[i + 1], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                    this.worldVertex(bb, seq[i + 2], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                } else {
                    this.worldVertex(bb, seq[i + 1], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                    this.worldVertex(bb, seq[i], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                    this.worldVertex(bb, seq[i + 2], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                }
            }
        } else if (mode == VertexFormat.Mode.TRIANGLE_FAN) {
            for (int i = 1; i + 1 < seq.length; i++) {
                this.worldVertex(bb, seq[0], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                this.worldVertex(bb, seq[i], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
                this.worldVertex(bb, seq[i + 1], stride, posOff, colOff, uvOff, uvType, hasUv, off, mv, sc);
            }
        }
        WorldDrawList.endMesh();
    }

    private void hudVertex(ByteBuffer bb, int vertex, int stride, int posOff, int colOff, int uvOff,
                           VertexFormatElement.Type uvType, boolean hasUv,
                           float[] off, Matrix4f mv, float[] sc) {
        int base = vertex * stride;
        if (base < 0 || base + posOff + 12 > bb.limit()) return;
        mv.transformPosition(bb.getFloat(base + posOff) + off[0], bb.getFloat(base + posOff + 4) + off[1], bb.getFloat(base + posOff + 8) + off[2], this.tmp);
        float r = 1.0F, g = 1.0F, b = 1.0F, a = 1.0F;
        if (colOff >= 0 && base + colOff + 4 <= bb.limit()) {
            r = (bb.get(base + colOff) & 255) / 255.0F;
            g = (bb.get(base + colOff + 1) & 255) / 255.0F;
            b = (bb.get(base + colOff + 2) & 255) / 255.0F;
            a = (bb.get(base + colOff + 3) & 255) / 255.0F;
        }
        int argb = (clamp255(a * sc[3]) << 24) | (clamp255(r * sc[0]) << 16) | (clamp255(g * sc[1]) << 8) | clamp255(b * sc[2]);
        float u = 0.0F, v = 0.0F;
        if (hasUv && uvOff >= 0 && base + uvOff + 8 <= bb.limit()) {
            VertexFormatElement.Type t = uvType != null ? uvType : VertexFormatElement.Type.FLOAT;
            switch (t) {
                case USHORT -> {
                    u = (bb.getShort(base + uvOff) & 0xFFFF) / 65535.0F;
                    v = (bb.getShort(base + uvOff + 2) & 0xFFFF) / 65535.0F;
                }
                case SHORT -> {
                    u = bb.getShort(base + uvOff) / 32767.0F;
                    v = bb.getShort(base + uvOff + 2) / 32767.0F;
                }
                case UBYTE -> {
                    u = (bb.get(base + uvOff) & 255) / 255.0F;
                    v = (bb.get(base + uvOff + 1) & 255) / 255.0F;
                }
                case BYTE -> {
                    u = bb.get(base + uvOff) / 127.0F;
                    v = bb.get(base + uvOff + 1) / 127.0F;
                }
                default -> {
                    u = bb.getFloat(base + uvOff);
                    v = bb.getFloat(base + uvOff + 4);
                }
            }
        }
        DrawList.vertexUv(this.tmp.x, this.tmp.y, this.tmp.z, argb, u, v);
    }

    private void worldVertex(ByteBuffer bb, int vertex, int stride, int posOff, int colOff, int uvOff,
                             VertexFormatElement.Type uvType, boolean hasUv,
                             float[] off, Matrix4f mv, float[] sc) {
        int base = vertex * stride;
        if (base < 0 || base + posOff + 12 > bb.limit()) return;
        float x = bb.getFloat(base + posOff) + off[0];
        float y = bb.getFloat(base + posOff + 4) + off[1];
        float z = bb.getFloat(base + posOff + 8) + off[2];
        mv.transformPosition(x, y, z, this.tmp);
        float r = 1.0F, g = 1.0F, b = 1.0F, a = 1.0F;
        if (colOff >= 0 && base + colOff + 4 <= bb.limit()) {
            r = (bb.get(base + colOff) & 255) / 255.0F;
            g = (bb.get(base + colOff + 1) & 255) / 255.0F;
            b = (bb.get(base + colOff + 2) & 255) / 255.0F;
            a = (bb.get(base + colOff + 3) & 255) / 255.0F;
        }
        int argb = (clamp255(a * sc[3]) << 24) | (clamp255(r * sc[0]) << 16) | (clamp255(g * sc[1]) << 8) | clamp255(b * sc[2]);
        float u = 0.0F, v = 0.0F;
        if (hasUv && uvOff >= 0 && base + uvOff + 8 <= bb.limit()) {
            VertexFormatElement.Type t = uvType != null ? uvType : VertexFormatElement.Type.FLOAT;
            switch (t) {
                case USHORT -> {
                    u = (bb.getShort(base + uvOff) & 0xFFFF) / 65535.0F;
                    v = (bb.getShort(base + uvOff + 2) & 0xFFFF) / 65535.0F;
                }
                case SHORT -> {
                    u = bb.getShort(base + uvOff) / 32767.0F;
                    v = bb.getShort(base + uvOff + 2) / 32767.0F;
                }
                case UBYTE -> {
                    u = (bb.get(base + uvOff) & 255) / 255.0F;
                    v = (bb.get(base + uvOff + 1) & 255) / 255.0F;
                }
                case BYTE -> {
                    u = bb.get(base + uvOff) / 127.0F;
                    v = bb.get(base + uvOff + 1) / 127.0F;
                }
                default -> {
                    u = bb.getFloat(base + uvOff);
                    v = bb.getFloat(base + uvOff + 4);
                }
            }
        }
        WorldDrawList.vertex(this.tmp.x, this.tmp.y, this.tmp.z, argb, u, v);
    }

    // ---- helpers ----

    private GpuTexture boundSampler() {
        GpuTexture t = this.samplers.get("Sampler0");
        if (t != null) return t;
        for (Map.Entry<String, GpuTexture> e : this.samplers.entrySet()) {
            if (e.getValue() != null) return e.getValue();
        }
        return null;
    }

    private static String textureId(GpuTexture t) {
        if (t == null) return null;
        if (t instanceof RecTexture rt && rt.textureId != null && !rt.textureId.isEmpty()) return rt.textureId;
        String label = null;
        try { label = t.getLabel(); } catch (Throwable ignored) {}
        if (label != null && label.indexOf(':') > 0 && label.indexOf(' ') < 0) return label;
        return null;
    }

    private static boolean isBlockAtlas(String id) {
        String s = id.toLowerCase(Locale.ROOT);
        return s.contains("atlas/blocks") || s.equals("blocks") || s.equals("block_atlas") || s.equals("terrain");
    }

    private static boolean samePos(RecBuffer vb, int a, int b, int stride, int posOff) {
        if (vb == null || posOff < 0) return false;
        int ba = a * stride + posOff, bb = b * stride + posOff;
        if (ba < 0 || bb < 0 || ba + 12 > vb.data.length || bb + 12 > vb.data.length) return false;
        ByteBuffer buf = ByteBuffer.wrap(vb.data).order(ByteOrder.LITTLE_ENDIAN);
        float ax = buf.getFloat(ba), ay = buf.getFloat(ba + 4), az = buf.getFloat(ba + 8);
        float bx = buf.getFloat(bb), by = buf.getFloat(bb + 4), bz = buf.getFloat(bb + 8);
        return Math.abs(ax - bx) < 1e-4F && Math.abs(ay - by) < 1e-4F && Math.abs(az - bz) < 1e-4F;
    }

    private static int clamp255(float v) {
        int i = Math.round(v * 255.0F);
        return i < 0 ? 0 : (i > 255 ? 255 : i);
    }
}
