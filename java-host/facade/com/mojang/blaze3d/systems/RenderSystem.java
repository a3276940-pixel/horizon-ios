package com.mojang.blaze3d.systems;

import com.mojang.blaze3d.buffers.BufferType;
import com.mojang.blaze3d.buffers.BufferUsage;
import com.mojang.blaze3d.buffers.GpuBuffer;
import com.mojang.blaze3d.textures.GpuTexture;
import com.mojang.blaze3d.vertex.VertexFormat;
import dev.horizon.facade.gpu.RecDevice;
import it.unimi.dsi.fastutil.ints.IntConsumer;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import net.minecraft.client.renderer.FogParameters;
import org.joml.Matrix4f;
import org.joml.Matrix4fStack;
import org.joml.Vector3f;

/**
 * FACADE RenderSystem: no GL. The device is a recorder (dev.horizon.facade.gpu.RecDevice); the global render
 * state the mods set (shader colour, model offset, line width, matrices) is kept here and stamped on each recorded draw.
 */
public final class RenderSystem {
    private static final RecDevice DEVICE = new RecDevice();
    private static final float[] shaderColor = {1, 1, 1, 1};
    private static float shaderLineWidth = 1.0F;
    private static final Vector3f modelOffset = new Vector3f();
    private static final Matrix4fStack modelViewStack = new Matrix4fStack(16);
    private static Matrix4f projectionMatrix = new Matrix4f();
    private static FogParameters shaderFog = FogParameters.NO_FOG;
    private static final GpuTexture[] shaderTextures = new GpuTexture[12];

    private static final AutoStorageIndexBuffer sharedSequential = new AutoStorageIndexBuffer(1, 1, IntConsumer::accept);
    private static final AutoStorageIndexBuffer sharedSequentialQuad = new AutoStorageIndexBuffer(4, 6, (c, i) -> { c.accept(i); c.accept(i + 1); c.accept(i + 2); c.accept(i + 2); c.accept(i + 3); c.accept(i); });
    private static final AutoStorageIndexBuffer sharedSequentialLines = new AutoStorageIndexBuffer(4, 6, (c, i) -> { c.accept(i); c.accept(i + 1); c.accept(i + 2); c.accept(i + 3); c.accept(i + 2); c.accept(i + 1); });

    public static GpuDevice getDevice() { return DEVICE; }
    public static boolean isOnRenderThread() { return true; }
    public static void assertOnRenderThread() {}
    public static void setShaderColor(float r, float g, float b, float a) { shaderColor[0] = r; shaderColor[1] = g; shaderColor[2] = b; shaderColor[3] = a; }
    public static float[] getShaderColor() { return shaderColor; }
    public static void setModelOffset(float x, float y, float z) { modelOffset.set(x, y, z); }
    public static void resetModelOffset() { modelOffset.set(0, 0, 0); }
    public static Vector3f getModelOffset() { return modelOffset; }
    public static void lineWidth(float w) { shaderLineWidth = w; }
    public static float getShaderLineWidth() { return shaderLineWidth; }
    public static Matrix4fStack getModelViewStack() { return modelViewStack; }
    public static Matrix4f getModelViewMatrix() { return modelViewStack; }
    /** Sets the current model-view (top of the stack) to m (identity when null); used by Bridge.renderWorld. */
    public static void horizon$setModelView(Matrix4f m) {
        modelViewStack.identity();
        if (m != null) modelViewStack.set(m);
    }
    public static void horizon$resetModelView() { modelViewStack.identity(); }
    public static Matrix4f getProjectionMatrix() { return projectionMatrix; }
    public static void setProjectionMatrix(Matrix4f m) { projectionMatrix = m; }
    public static FogParameters getShaderFog() { return shaderFog != null ? shaderFog : FogParameters.NO_FOG; }
    public static void setShaderFog(FogParameters f) { shaderFog = f != null ? f : FogParameters.NO_FOG; }
    public static void setShaderTexture(int i, GpuTexture t) { if (i >= 0 && i < shaderTextures.length) shaderTextures[i] = t; }
    public static GpuTexture getShaderTexture(int i) { return i >= 0 && i < shaderTextures.length ? shaderTextures[i] : null; }

    public static AutoStorageIndexBuffer getSequentialBuffer(VertexFormat.Mode mode) {
        return switch (mode) { case QUADS -> sharedSequentialQuad; case LINES -> sharedSequentialLines; default -> sharedSequential; };
    }

    /**
     * Same contract as vanilla: an index buffer of the requested size for QUADS/LINES/sequential draws,
     * growing geometrically, SHORT indices until the vertex count needs INT.
     */
    public static final class AutoStorageIndexBuffer {
        private final int vertexStride, indexStride;
        private final IndexGenerator generator;
        private GpuBuffer buffer;
        private VertexFormat.IndexType type = VertexFormat.IndexType.SHORT;
        private int indexCount;

        AutoStorageIndexBuffer(int vertexStride, int indexStride, IndexGenerator generator) { this.vertexStride = vertexStride; this.indexStride = indexStride; this.generator = generator; }
        public boolean hasStorage(int n) { return n <= this.indexCount; }
        private static int roundToward(int value, int factor) { return ((value + factor - 1) / factor) * factor; }
        public GpuBuffer getBuffer(int n) {
            if (!this.hasStorage(n)) {
                int wanted = roundToward(n * 2, this.indexStride);
                int vertexCount = wanted / this.indexStride * this.vertexStride;
                VertexFormat.IndexType newType = VertexFormat.IndexType.least(vertexCount);
                int bytes = roundToward(wanted * newType.bytes, 4);
                ByteBuffer bb = ByteBuffer.allocate(bytes).order(ByteOrder.LITTLE_ENDIAN);
                IntConsumer out = newType == VertexFormat.IndexType.SHORT ? v -> bb.putShort((short) v) : bb::putInt;
                for (int i = 0; i < wanted; i += this.indexStride) {
                    this.generator.accept(out, i * this.vertexStride / this.indexStride);
                }
                bb.flip();
                this.type = newType;
                this.buffer = getDevice().createBuffer(() -> "Auto Storage index buffer", BufferType.INDICES, BufferUsage.DYNAMIC_WRITE, bb);
                this.indexCount = wanted;
            }
            return this.buffer;
        }
        public VertexFormat.IndexType type() { return this.type; }

        interface IndexGenerator { void accept(IntConsumer c, int i); }
    }
}
