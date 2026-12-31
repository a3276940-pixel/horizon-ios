package net.minecraft.client.renderer;

import com.mojang.blaze3d.vertex.ByteBufferBuilder;
import com.mojang.blaze3d.vertex.VertexConsumer;
import dev.horizon.host.Bridge;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.SequencedMap;

/**
 * FACADE MultiBufferSource: an immediate BufferSource that hands out recording consumers instead of
 * building GPU vertex buffers. MaLiLib's GUI widgets and tooltips bind textures through the GuiGraphics
 * bufferSource; nothing reaches LWJGL here.
 *
 * <p>While {@link Bridge#worldRenderActive} (inside Bridge.renderWorld), getBuffer returns one recording
 * {@link dev.horizon.facade.RecVertexConsumer} per RenderType; endBatch/endLastBatch/endBatch(type) flush the
 * accumulated vertices into WorldDrawList as WORLD_MESH ops. While {@link Bridge#hudRenderActive} (inside
 * Bridge.renderHud) they are flushed into DrawList as TEXTURED_MESH ops instead. Outside both hooks getBuffer
 * returns the no-op sink, so other drawing stays dropped.
 */
public interface MultiBufferSource {
    VertexConsumer getBuffer(RenderType type);

    static BufferSource immediate(ByteBufferBuilder shared) {
        return new BufferSource(shared, new LinkedHashMap<>());
    }

    static BufferSource immediateWithBuffers(SequencedMap<RenderType, ByteBufferBuilder> fixedBuffers, ByteBufferBuilder shared) {
        return new BufferSource(shared, fixedBuffers == null ? new LinkedHashMap<>() : fixedBuffers);
    }

    class BufferSource implements MultiBufferSource {
        protected final ByteBufferBuilder sharedBuffer;
        protected final SequencedMap<RenderType, ByteBufferBuilder> fixedBuffers;
        private final Map<RenderType, dev.horizon.facade.RecVertexConsumer> started = new LinkedHashMap<>();
        private RenderType lastType;

        protected BufferSource(ByteBufferBuilder sharedBuffer, SequencedMap<RenderType, ByteBufferBuilder> fixedBuffers) {
            this.sharedBuffer = sharedBuffer;
            this.fixedBuffers = fixedBuffers;
        }

        @Override public VertexConsumer getBuffer(RenderType type) {
            RenderType key = type != null ? type : RenderType.lines();
            if (!Bridge.worldRenderActive && !Bridge.hudRenderActive) return dev.horizon.facade.RecVertexConsumer.sink();
            this.lastType = key;
            return this.started.computeIfAbsent(key, dev.horizon.facade.RecVertexConsumer::new);
        }

        public void endLastBatch() {
            RenderType last = this.lastType;
            this.lastType = null;
            if (last == null) return;
            dev.horizon.facade.RecVertexConsumer consumer = this.started.remove(last);
            if (consumer != null) consumer.flush();
        }
        public void endBatch() {
            if (this.started.isEmpty()) { this.lastType = null; return; }
            dev.horizon.facade.RecVertexConsumer[] all = this.started.values().toArray(new dev.horizon.facade.RecVertexConsumer[0]);
            this.started.clear();
            this.lastType = null;
            for (dev.horizon.facade.RecVertexConsumer consumer : all) consumer.flush();
        }
        public void endBatch(RenderType type) {
            if (type == null) return;
            if (type == this.lastType) this.lastType = null;
            dev.horizon.facade.RecVertexConsumer consumer = this.started.remove(type);
            if (consumer != null) consumer.flush();
        }
    }
}
