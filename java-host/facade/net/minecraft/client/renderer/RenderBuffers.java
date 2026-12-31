package net.minecraft.client.renderer;

import java.util.LinkedHashMap;

/** FACADE RenderBuffers (Yarn: BufferBuilderStorage): immediate buffer sources for entities/block entities and the outline source. */
public class RenderBuffers {
    private final MultiBufferSource.BufferSource bufferSource;
    private final MultiBufferSource.BufferSource crumblingBufferSource;
    private final OutlineBufferSource outlineBufferSource;

    public RenderBuffers(int sectionBufferCount) {
        this.bufferSource = new MultiBufferSource.BufferSource(null, new LinkedHashMap<>());
        this.crumblingBufferSource = new MultiBufferSource.BufferSource(null, new LinkedHashMap<>());
        this.outlineBufferSource = new OutlineBufferSource(this.bufferSource);
    }

    public MultiBufferSource.BufferSource bufferSource() { return this.bufferSource; }
    public MultiBufferSource.BufferSource crumblingBufferSource() { return this.crumblingBufferSource; }
    public OutlineBufferSource outlineBufferSource() { return this.outlineBufferSource; }
}
