package com.mojang.blaze3d.systems;

import com.mojang.blaze3d.buffers.GpuBuffer;
import com.mojang.blaze3d.pipeline.RenderPipeline;
import com.mojang.blaze3d.textures.GpuTexture;
import com.mojang.blaze3d.vertex.VertexFormat;
import java.util.Collection;
import java.util.function.Consumer;
import org.joml.Matrix4f;

/**
 * FACADE RenderPass: matches vanilla 1.21.5's interface (including the nested {@link Draw} record and
 * {@link UniformUploader}) so mods compiled against it link. The recorder implementation is
 * {@link dev.horizon.facade.gpu.RecPass}.
 */
public interface RenderPass extends AutoCloseable {
    void setPipeline(RenderPipeline pipeline);

    void bindSampler(String name, GpuTexture texture);

    void setUniform(String name, int... values);

    void setUniform(String name, float... values);

    void setUniform(String name, Matrix4f matrix);

    void enableScissor(ScissorState scissor);

    void enableScissor(int x, int y, int width, int height);

    void disableScissor();

    void setVertexBuffer(int slot, GpuBuffer buffer);

    void setIndexBuffer(GpuBuffer buffer, VertexFormat.IndexType indexType);

    void drawIndexed(int firstIndex, int indexCount);

    void drawMultipleIndexed(Collection<Draw> draws, GpuBuffer sequentialIndexBuffer, VertexFormat.IndexType sequentialIndexType);

    void draw(int first, int count);

    @Override
    void close();

    /** One draw of a multi-draw call: a vertex buffer, an index range and an optional uniform uploader. */
    record Draw(int slot, GpuBuffer vertexBuffer, GpuBuffer indexBuffer, VertexFormat.IndexType indexType,
                int firstIndex, int indexCount, Consumer<UniformUploader> uniformUploaderConsumer) {
        public Draw(int slot, GpuBuffer vertexBuffer, GpuBuffer indexBuffer, VertexFormat.IndexType indexType,
                    int firstIndex, int indexCount) {
            this(slot, vertexBuffer, indexBuffer, indexType, firstIndex, indexCount, null);
        }
    }

    /** Callback used by {@link Draw#uniformUploaderConsumer()} to upload per-draw float uniforms. */
    interface UniformUploader {
        void upload(String name, float... values);
    }
}
