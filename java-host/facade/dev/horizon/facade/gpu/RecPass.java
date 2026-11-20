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
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.Collection;
import org.joml.Matrix4f;
import org.joml.Vector3f;

/**
 * RenderPass recorder: on a draw it reads the bound vertex buffer with the pipeline's VertexFormat (position +
 * colour), applies the current model-view matrix, model offset and shader colour, and appends one mesh to
 * DrawList with the pipeline's id. Horizon maps the pipeline to its own drawing.
 */
public final class RecPass implements RenderPass {
    private RenderPipeline pipeline;
    private RecBuffer vertices;
    private final Vector3f tmp = new Vector3f();

    @Override public void setPipeline(RenderPipeline p) { this.pipeline = p; }
    @Override public void bindSampler(String name, GpuTexture t) {}
    @Override public void setUniform(String name, int... v) {}
    @Override public void setUniform(String name, float... v) {}
    @Override public void setUniform(String name, Matrix4f m) {}
    @Override public void enableScissor(ScissorState s) {}
    @Override public void enableScissor(int x, int y, int w, int h) {}
    @Override public void disableScissor() {}
    @Override public void setVertexBuffer(int slot, GpuBuffer b) { if (slot == 0 && b instanceof RecBuffer r) this.vertices = r; }
    @Override public void setIndexBuffer(GpuBuffer b, VertexFormat.IndexType t) {}
    @Override public void drawMultipleIndexed(Collection<RenderPass.Draw> draws, GpuBuffer ib, VertexFormat.IndexType t) { Miss.hit("RenderPass.drawMultipleIndexed"); }
    @Override public void draw(int first, int count) { this.record(first, count); }
    @Override public void drawIndexed(int first, int indexCount) {
        VertexFormat.Mode mode = this.pipeline.getVertexFormatMode();
        // the sequential index buffers: six indices per four vertices for QUADS and LINES
        int verts = mode == VertexFormat.Mode.QUADS || mode == VertexFormat.Mode.LINES ? indexCount / 6 * 4 : indexCount;
        this.record(0, verts);
    }
    @Override public void close() {}

    private static byte wireMode(VertexFormat.Mode m) {
        if (m == VertexFormat.Mode.QUADS) return DrawList.QUADS;
        if (m == VertexFormat.Mode.TRIANGLES) return DrawList.TRIANGLES;
        if (m == VertexFormat.Mode.TRIANGLE_STRIP) return DrawList.TRIANGLE_STRIP;
        if (m == VertexFormat.Mode.TRIANGLE_FAN) return DrawList.TRIANGLE_FAN;
        if (m == VertexFormat.Mode.LINES) return DrawList.LINES;
        if (m == VertexFormat.Mode.DEBUG_LINES) return DrawList.DEBUG_LINES;
        return DrawList.DEBUG_LINE_STRIP;
    }

    private void record(int first, int vertexCount) {
        if (this.pipeline == null || this.vertices == null) { Miss.hit("RenderPass draw without pipeline or vertices"); return; }
        VertexFormat fmt = this.pipeline.getVertexFormat();
        int stride = fmt.getVertexSize();
        int posOff = -1, colOff = -1;
        for (VertexFormatElement e : fmt.getElements()) {
            if (e.usage() == VertexFormatElement.Usage.POSITION) posOff = fmt.getOffset(e);
            if (e.usage() == VertexFormatElement.Usage.COLOR) colOff = fmt.getOffset(e);
        }
        if (posOff < 0) return;
        byte[] data = this.vertices.data;
        int n = Math.max(0, Math.min(vertexCount, data.length / stride - first));
        if (n == 0 || !DrawList.mesh(this.pipeline, String.valueOf(this.pipeline.getLocation()), wireMode(this.pipeline.getVertexFormatMode()), n)) return;
        ByteBuffer bb = ByteBuffer.wrap(data).order(ByteOrder.nativeOrder());
        Matrix4f mv = RenderSystem.getModelViewMatrix();
        Vector3f off = RenderSystem.getModelOffset();
        float[] sc = RenderSystem.getShaderColor();
        for (int v = 0; v < n; v++) {
            int base = (first + v) * stride;
            mv.transformPosition(bb.getFloat(base + posOff) + off.x, bb.getFloat(base + posOff + 4) + off.y, bb.getFloat(base + posOff + 8) + off.z, this.tmp);
            float r = 1, g = 1, b = 1, a = 1;
            if (colOff >= 0) {
                r = (bb.get(base + colOff) & 255) / 255F; g = (bb.get(base + colOff + 1) & 255) / 255F;
                b = (bb.get(base + colOff + 2) & 255) / 255F; a = (bb.get(base + colOff + 3) & 255) / 255F;
            }
            int argb = Math.round(a * sc[3] * 255) << 24 | Math.round(r * sc[0] * 255) << 16 | Math.round(g * sc[1] * 255) << 8 | Math.round(b * sc[2] * 255);
            DrawList.vertex(this.tmp.x, this.tmp.y, this.tmp.z, argb);
        }
        DrawList.meshDone();
    }
}
