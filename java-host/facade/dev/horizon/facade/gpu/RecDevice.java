package dev.horizon.facade.gpu;

import com.mojang.blaze3d.buffers.BufferType;
import com.mojang.blaze3d.buffers.BufferUsage;
import com.mojang.blaze3d.buffers.GpuBuffer;
import com.mojang.blaze3d.pipeline.CompiledRenderPipeline;
import com.mojang.blaze3d.pipeline.RenderPipeline;
import com.mojang.blaze3d.shaders.ShaderType;
import com.mojang.blaze3d.systems.CommandEncoder;
import com.mojang.blaze3d.systems.GpuDevice;
import com.mojang.blaze3d.textures.GpuTexture;
import com.mojang.blaze3d.textures.TextureFormat;
import java.nio.ByteBuffer;
import java.util.List;
import java.util.function.BiFunction;
import java.util.function.Supplier;
import net.minecraft.resources.ResourceLocation;

/** The seam: a GpuDevice that records instead of drawing. Buffers are heap copies; render passes decode draws into DrawList. */
public final class RecDevice implements GpuDevice {
    @Override public CommandEncoder createCommandEncoder() { return new RecEncoder(); }
    @Override public GpuTexture createTexture(Supplier<String> label, TextureFormat f, int w, int h, int mips) {
        return new RecTexture(label == null ? null : label.get(), f, w, h, mips);
    }
    @Override public GpuTexture createTexture(String label, TextureFormat f, int w, int h, int mips) { return new RecTexture(label, f, w, h, mips); }
    @Override public GpuBuffer createBuffer(Supplier<String> label, BufferType type, BufferUsage usage, int size) { return new RecBuffer(type, usage, size); }
    @Override public GpuBuffer createBuffer(Supplier<String> label, BufferType type, BufferUsage usage, ByteBuffer data) {
        RecBuffer b = new RecBuffer(type, usage, data.remaining());
        data.duplicate().get(b.data);
        return b;
    }
    @Override public String getImplementationInformation() { return "Horizon recorder"; }
    @Override public List<String> getLastDebugMessages() { return List.of(); }
    @Override public boolean isDebuggingEnabled() { return false; }
    @Override public String getVendor() { return "Horizon"; }
    @Override public String getBackendName() { return "Recorder"; }
    @Override public String getVersion() { return "1"; }
    @Override public String getRenderer() { return "Horizon"; }
    @Override public int getMaxTextureSize() { return 16384; }
    @Override public CompiledRenderPipeline precompilePipeline(RenderPipeline p, BiFunction<ResourceLocation, ShaderType, String> src) { return null; }
    @Override public void clearPipelineCache() {}
    @Override public List<String> getEnabledExtensions() { return List.of(); }
    @Override public void close() {}
}
