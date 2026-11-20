package dev.horizon.facade.gpu;

import com.mojang.blaze3d.buffers.GpuBuffer;
import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.CommandEncoder;
import com.mojang.blaze3d.systems.RenderPass;
import com.mojang.blaze3d.textures.GpuTexture;
import java.nio.ByteBuffer;
import java.nio.IntBuffer;
import java.util.OptionalDouble;
import java.util.OptionalInt;

/** CommandEncoder recorder: buffer writes land in RecBuffer; render passes record draws. Texture ops are ignored here. */
public final class RecEncoder implements CommandEncoder {
    @Override public RenderPass createRenderPass(GpuTexture color, OptionalInt clearColor) { return new RecPass(); }
    @Override public RenderPass createRenderPass(GpuTexture color, OptionalInt clearColor, GpuTexture depth, OptionalDouble clearDepth) { return new RecPass(); }
    @Override public void clearColorTexture(GpuTexture t, int c) {}
    @Override public void clearColorAndDepthTextures(GpuTexture t, int c, GpuTexture d, double v) {}
    @Override public void clearDepthTexture(GpuTexture t, double v) {}
    @Override public void writeToBuffer(GpuBuffer b, ByteBuffer src, int offset) {
        if (b instanceof RecBuffer r) { ByteBuffer s = src.duplicate(); s.get(r.data, offset, Math.min(s.remaining(), r.data.length - offset)); }
    }
    @Override public GpuBuffer.ReadView readBuffer(GpuBuffer b) { return null; }
    @Override public GpuBuffer.ReadView readBuffer(GpuBuffer b, int off, int len) { return null; }
    @Override public void writeToTexture(GpuTexture t, NativeImage img) {}
    @Override public void writeToTexture(GpuTexture t, NativeImage img, int a, int b, int c, int d, int e, int f, int g) {}
    @Override public void writeToTexture(GpuTexture t, IntBuffer buf, NativeImage.Format fmt, int a, int b, int c, int d, int e) {}
    @Override public void copyTextureToBuffer(GpuTexture t, GpuBuffer b, int off, Runnable done, int mip) {}
    @Override public void copyTextureToBuffer(GpuTexture t, GpuBuffer b, int off, Runnable done, int mip, int x, int y, int w, int h) {}
    @Override public void copyTextureToTexture(GpuTexture a, GpuTexture b, int mip, int x, int y, int sx, int sy, int w, int h) {}
    @Override public void presentTexture(GpuTexture t) {}
}
