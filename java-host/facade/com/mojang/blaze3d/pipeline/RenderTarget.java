package com.mojang.blaze3d.pipeline;

import com.mojang.blaze3d.textures.GpuTexture;

/** FACADE RenderTarget: Horizon's frame; textures are opaque handles for the recorder. */
public class RenderTarget {
    public int width, height, viewWidth, viewHeight;
    protected final String label;
    public final boolean useDepth;
    protected GpuTexture colorTexture;
    protected GpuTexture depthTexture;

    public RenderTarget(String label, boolean useDepth) { this.label = label; this.useDepth = useDepth; }
    public GpuTexture getColorTexture() { return this.colorTexture; }
    public GpuTexture getDepthTexture() { return this.depthTexture; }
    public void resize(int w, int h) { this.width = this.viewWidth = w; this.height = this.viewHeight = h; }
}
