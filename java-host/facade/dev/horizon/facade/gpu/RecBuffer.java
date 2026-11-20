package dev.horizon.facade.gpu;

import com.mojang.blaze3d.buffers.BufferType;
import com.mojang.blaze3d.buffers.BufferUsage;
import com.mojang.blaze3d.buffers.GpuBuffer;

/** Heap-backed GpuBuffer. */
public final class RecBuffer extends GpuBuffer {
    public final byte[] data;
    private boolean closed;
    public RecBuffer(BufferType type, BufferUsage usage, int size) { super(type, usage, size); this.data = new byte[size]; }
    @Override public boolean isClosed() { return this.closed; }
    @Override public void close() { this.closed = true; }
}
