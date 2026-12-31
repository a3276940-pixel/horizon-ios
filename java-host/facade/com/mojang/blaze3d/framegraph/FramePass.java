package com.mojang.blaze3d.framegraph;

import com.mojang.blaze3d.resource.ResourceDescriptor;
import com.mojang.blaze3d.resource.ResourceHandle;

/**
 * FACADE FramePass (Yarn: FramePass): the frame graph builder's pass builder API. Mods (MaLiLib/Litematica
 * world-last hooks) add passes and register work through executes(); FrameGraphBuilder.execute runs them.
 */
public interface FramePass {
    <T> ResourceHandle<T> createsInternal(String name, ResourceDescriptor<T> descriptor);

    void reads(ResourceHandle<?> handle);

    <T> ResourceHandle<T> readsAndWrites(ResourceHandle<T> handle);

    void requires(FramePass pass);

    void disableCulling();

    void executes(Runnable task);
}
