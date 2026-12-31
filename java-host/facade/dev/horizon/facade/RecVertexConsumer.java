package dev.horizon.facade;

import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import com.mojang.blaze3d.vertex.VertexFormat;
import com.mojang.blaze3d.vertex.VertexFormatElement;
import dev.horizon.host.Bridge;
import java.util.Arrays;
import net.minecraft.client.renderer.RenderType;
import net.minecraft.resources.ResourceLocation;
import org.joml.Matrix4f;
import org.joml.Vector3f;

/**
 * Recording VertexConsumer for one RenderType / MultiBufferSource batch. Vertices are accumulated as the mod
 * issues them (positions are transformed by the matrix/pose passed to addVertex, colour and UV captured) and
 * emitted as one WORLD_MESH into {@link WorldDrawList} when the batch is flushed while
 * {@link Bridge#worldRenderActive}: the model-view matrix (camera view rotation), model offset and shader colour
 * are applied at flush, and quads/strips/fans are expanded to the triangle-list wire topology.
 *
 * <p>While {@link Bridge#hudRenderActive} (inside Bridge.renderHud) the buffered batch is emitted into
 * {@link DrawList} as a TEXTURED_MESH instead, with the RenderType's texture or UV space, so HUD drawing
 * through MultiBufferSource or RenderPass reaches Horizon's HUD. Outside both hooks this is a no-op sink:
 * getBuffer returns {@link #sink()} and nothing is recorded. 1.21.5's VertexConsumer has no endVertex(); a
 * vertex is finalised when the next addVertex() starts or on flush.
 */
public final class RecVertexConsumer implements VertexConsumer {
    private static final RecVertexConsumer SINK = new RecVertexConsumer(null);
    private final RenderType type;
    private float[] pos = new float[256 * 3];
    private int[] colors = new int[256];
    private float[] uvs = new float[256 * 2];
    private int count;
    private boolean hasVertex;
    private float px, py, pz;
    private int pcolor = 0xFFFFFFFF;
    private float pu, pv;
    private final Vector3f tmp = new Vector3f();
    private int transformedColor;

    public RecVertexConsumer(RenderType type) {
        this.type = type;
    }

    /** A consumer that drops everything (the HUD BufferSource path, matching the old stateless singleton). */
    public static RecVertexConsumer sink() { return SINK; }
    /** Kept for callers of the old singleton; returns the no-op sink. */
    public static VertexConsumer get() { return SINK; }

    private void finishVertex() {
        if (!this.hasVertex || this.type == null) return;
        this.hasVertex = false;
        if (this.count == this.colors.length) {
            int n = this.colors.length * 2;
            this.pos = Arrays.copyOf(this.pos, n * 3);
            this.colors = Arrays.copyOf(this.colors, n);
            this.uvs = Arrays.copyOf(this.uvs, n * 2);
        }
        int i = this.count++;
        this.pos[i * 3] = this.px;
        this.pos[i * 3 + 1] = this.py;
        this.pos[i * 3 + 2] = this.pz;
        this.colors[i] = this.pcolor;
        this.uvs[i * 2] = this.pu;
        this.uvs[i * 2 + 1] = this.pv;
    }

    @Override public VertexConsumer addVertex(float x, float y, float z) {
        if (this.type == null) return this;
        this.finishVertex();
        this.hasVertex = true;
        this.px = x;
        this.py = y;
        this.pz = z;
        this.pcolor = 0xFFFFFFFF;
        this.pu = 0.0F;
        this.pv = 0.0F;
        return this;
    }
    @Override public VertexConsumer addVertex(Matrix4f matrix, float x, float y, float z) {
        if (matrix == null) return this.addVertex(x, y, z);
        matrix.transformPosition(x, y, z, this.tmp);
        return this.addVertex(this.tmp.x, this.tmp.y, this.tmp.z);
    }
    @Override public VertexConsumer addVertex(PoseStack.Pose pose, float x, float y, float z) {
        if (pose == null || pose.pose() == null) return this.addVertex(x, y, z);
        return this.addVertex(pose.pose(), x, y, z);
    }
    @Override public VertexConsumer addVertex(Vector3f p) {
        return p == null ? this.addVertex(0.0F, 0.0F, 0.0F) : this.addVertex(p.x, p.y, p.z);
    }
    @Override public VertexConsumer addVertex(PoseStack.Pose pose, Vector3f p) {
        return p == null ? this.addVertex(0.0F, 0.0F, 0.0F) : this.addVertex(pose, p.x, p.y, p.z);
    }

    @Override public VertexConsumer setColor(int r, int g, int b, int a) {
        if (this.hasVertex) this.pcolor = (a & 255) << 24 | (r & 255) << 16 | (g & 255) << 8 | (b & 255);
        return this;
    }
    @Override public VertexConsumer setColor(int argb) {
        if (this.hasVertex) this.pcolor = argb;
        return this;
    }
    @Override public VertexConsumer setUv(float u, float v) {
        if (this.hasVertex) { this.pu = u; this.pv = v; }
        return this;
    }
    @Override public VertexConsumer setUv1(int u, int v) { return this; }
    @Override public VertexConsumer setUv2(int u, int v) { return this; }
    @Override public VertexConsumer setNormal(float x, float y, float z) { return this; }
    @Override public VertexConsumer setLight(int packedLight) { return this; }
    @Override public VertexConsumer setOverlay(int packedOverlay) { return this; }

    /** Drops the pending and buffered vertices without emitting anything. */
    public void reset() {
        this.hasVertex = false;
        this.count = 0;
    }

    /** Emits the buffered batch into WorldDrawList / DrawList when a render hook is active, then clears it. */
    public void flush() {
        this.finishVertex();
        int n = this.count;
        this.count = 0;
        try {
            if (this.type == null || n == 0) return;
            if (Bridge.worldRenderActive) {
                this.emitWorld(n);
            } else if (Bridge.hudRenderActive) {
                this.emitHud(n);
            }
        } finally {
            this.count = 0;
            this.hasVertex = false;
        }
    }

    private void emitWorld(int n) {
        VertexFormat.Mode mode = this.type.mode();
        byte topology;
        int outCount;
        if (mode == VertexFormat.Mode.LINES || mode == VertexFormat.Mode.DEBUG_LINES) {
            topology = WorldDrawList.LINES;
            outCount = n / 2 * 2;
        } else if (mode == VertexFormat.Mode.LINE_STRIP || mode == VertexFormat.Mode.DEBUG_LINE_STRIP) {
            topology = WorldDrawList.LINE_STRIP;
            outCount = n;
        } else if (mode == VertexFormat.Mode.TRIANGLES) {
            topology = WorldDrawList.TRIANGLES;
            outCount = n / 3 * 3;
        } else if (mode == VertexFormat.Mode.QUADS) {
            topology = WorldDrawList.TRIANGLES;
            outCount = n / 4 * 6;
        } else if (mode == VertexFormat.Mode.TRIANGLE_STRIP || mode == VertexFormat.Mode.TRIANGLE_FAN) {
            topology = WorldDrawList.TRIANGLES;
            outCount = n >= 3 ? (n - 2) * 3 : 0;
        } else {
            return;
        }
        if (outCount <= 0) return;
        String name = this.type.horizon$name();
        float lw = this.type.horizon$lineWidth();
        if (!(lw > 0.0F) || !Float.isFinite(lw)) lw = RenderSystem.getShaderLineWidth();
        ResourceLocation texture = this.type.horizon$texture();
        int uvSpace;
        String textureId = null;
        if (texture != null) {
            uvSpace = WorldDrawList.UV_SPRITE;
            textureId = texture.toString();
        } else if (hasUv(this.type.format())) {
            uvSpace = WorldDrawList.UV_ATLAS;
        } else {
            uvSpace = WorldDrawList.UV_NONE;
        }
        if (!WorldDrawList.beginMesh(name, topology, lw, outCount, uvSpace, textureId)) return;
        Matrix4f mv = RenderSystem.getModelViewMatrix();
        Vector3f off = RenderSystem.getModelOffset();
        float[] sc = RenderSystem.getShaderColor();
        if (mode == VertexFormat.Mode.QUADS) {
            int quads = n / 4;
            for (int q = 0; q < quads; q++) {
                int base = q * 4;
                this.emitVertex(base, mv, off, sc);
                this.emitVertex(base + 1, mv, off, sc);
                this.emitVertex(base + 2, mv, off, sc);
                this.emitVertex(base + 2, mv, off, sc);
                this.emitVertex(base + 3, mv, off, sc);
                this.emitVertex(base, mv, off, sc);
            }
        } else if (mode == VertexFormat.Mode.TRIANGLE_STRIP) {
            for (int i = 0; i + 2 < n; i++) {
                if ((i & 1) == 0) {
                    this.emitVertex(i, mv, off, sc);
                    this.emitVertex(i + 1, mv, off, sc);
                    this.emitVertex(i + 2, mv, off, sc);
                } else {
                    this.emitVertex(i + 1, mv, off, sc);
                    this.emitVertex(i, mv, off, sc);
                    this.emitVertex(i + 2, mv, off, sc);
                }
            }
        } else if (mode == VertexFormat.Mode.TRIANGLE_FAN) {
            for (int i = 1; i + 1 < n; i++) {
                this.emitVertex(0, mv, off, sc);
                this.emitVertex(i, mv, off, sc);
                this.emitVertex(i + 1, mv, off, sc);
            }
        } else {
            for (int i = 0; i < outCount; i++) this.emitVertex(i, mv, off, sc);
        }
        WorldDrawList.endMesh();
    }

    private void emitHud(int n) {
        VertexFormat.Mode mode = this.type.mode();
        byte wire;
        int outCount;
        if (mode == VertexFormat.Mode.QUADS) {
            wire = DrawList.QUADS;
            outCount = n;
        } else if (mode == VertexFormat.Mode.TRIANGLES) {
            wire = DrawList.TRIANGLES;
            outCount = n / 3 * 3;
        } else if (mode == VertexFormat.Mode.TRIANGLE_STRIP || mode == VertexFormat.Mode.TRIANGLE_FAN) {
            wire = DrawList.TRIANGLES;
            outCount = n >= 3 ? (n - 2) * 3 : 0;
        } else if (mode == VertexFormat.Mode.LINES || mode == VertexFormat.Mode.DEBUG_LINES) {
            wire = DrawList.LINES;
            outCount = n / 2 * 2;
        } else if (mode == VertexFormat.Mode.LINE_STRIP || mode == VertexFormat.Mode.DEBUG_LINE_STRIP) {
            wire = DrawList.DEBUG_LINE_STRIP;
            outCount = n >= 2 ? n : 0;
        } else {
            return;
        }
        if (outCount <= 0) return;
        ResourceLocation texture = this.type.horizon$texture();
        int uvSpace;
        String textureId = null;
        if (texture != null) {
            uvSpace = WorldDrawList.UV_SPRITE;
            textureId = texture.toString();
        } else if (hasUv(this.type.format())) {
            uvSpace = WorldDrawList.UV_ATLAS;
        } else {
            uvSpace = WorldDrawList.UV_NONE;
        }
        if (!DrawList.meshUv(textureId, (byte) uvSpace, wire, outCount)) return;
        Matrix4f mv = RenderSystem.getModelViewMatrix();
        Vector3f off = RenderSystem.getModelOffset();
        float[] sc = RenderSystem.getShaderColor();
        if (mode == VertexFormat.Mode.TRIANGLE_STRIP) {
            for (int i = 0; i + 2 < n; i++) {
                if ((i & 1) == 0) {
                    this.emitHudVertex(i, mv, off, sc);
                    this.emitHudVertex(i + 1, mv, off, sc);
                    this.emitHudVertex(i + 2, mv, off, sc);
                } else {
                    this.emitHudVertex(i + 1, mv, off, sc);
                    this.emitHudVertex(i, mv, off, sc);
                    this.emitHudVertex(i + 2, mv, off, sc);
                }
            }
        } else if (mode == VertexFormat.Mode.TRIANGLE_FAN) {
            for (int i = 1; i + 1 < n; i++) {
                this.emitHudVertex(0, mv, off, sc);
                this.emitHudVertex(i, mv, off, sc);
                this.emitHudVertex(i + 1, mv, off, sc);
            }
        } else {
            for (int i = 0; i < outCount; i++) this.emitHudVertex(i, mv, off, sc);
        }
        DrawList.meshUvDone();
    }

    private static boolean hasUv(VertexFormat format) {
        if (format == null) return false;
        for (VertexFormatElement e : format.getElements()) {
            if (e.usage() == VertexFormatElement.Usage.UV && e.index() == 0) return true;
        }
        return false;
    }

    private void transformVertex(int i, Matrix4f mv, Vector3f off, float[] sc) {
        float x = this.pos[i * 3] + off.x;
        float y = this.pos[i * 3 + 1] + off.y;
        float z = this.pos[i * 3 + 2] + off.z;
        mv.transformPosition(x, y, z, this.tmp);
        int c = this.colors[i];
        float r = ((c >> 16) & 255) / 255.0F;
        float g = ((c >> 8) & 255) / 255.0F;
        float b = (c & 255) / 255.0F;
        float a = ((c >>> 24) & 255) / 255.0F;
        this.transformedColor = Math.round(a * sc[3] * 255.0F) << 24 | Math.round(r * sc[0] * 255.0F) << 16
            | Math.round(g * sc[1] * 255.0F) << 8 | Math.round(b * sc[2] * 255.0F);
    }

    private void emitVertex(int i, Matrix4f mv, Vector3f off, float[] sc) {
        this.transformVertex(i, mv, off, sc);
        WorldDrawList.vertex(this.tmp.x, this.tmp.y, this.tmp.z, this.transformedColor, this.uvs[i * 2], this.uvs[i * 2 + 1]);
    }

    private void emitHudVertex(int i, Matrix4f mv, Vector3f off, float[] sc) {
        this.transformVertex(i, mv, off, sc);
        DrawList.vertexUv(this.tmp.x, this.tmp.y, this.tmp.z, this.transformedColor, this.uvs[i * 2], this.uvs[i * 2 + 1]);
    }
}
