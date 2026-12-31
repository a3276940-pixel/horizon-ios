package com.mojang.blaze3d.framegraph;

import com.mojang.blaze3d.resource.GraphicsResourceAllocator;
import com.mojang.blaze3d.resource.ResourceDescriptor;
import com.mojang.blaze3d.resource.ResourceHandle;
import java.util.ArrayList;
import java.util.List;

/**
 * FACADE FrameGraphBuilder (Yarn: FrameGraphBuilder): stores passes in registration order and runs their
 * tasks once when execute() is called. Resource lifetimes, aliasing and culling are not modelled.
 */
public class FrameGraphBuilder {
    private final List<Object> internalResources = new ArrayList<>();
    private final List<Object> externalResources = new ArrayList<>();
    private final List<FramePass> passes = new ArrayList<>();

    public FramePass addPass(String name) {
        Pass pass = new Pass(name);
        this.passes.add(pass);
        return pass;
    }

    public <T> ResourceHandle<T> importExternal(String name, T resource) {
        ResourceHandle<T> handle = () -> resource;
        this.externalResources.add(handle);
        return handle;
    }

    public <T> ResourceHandle<T> createInternal(String name, ResourceDescriptor<T> descriptor) {
        ResourceHandle<T> handle = () -> {
            try {
                return descriptor != null ? descriptor.allocate() : null;
            } catch (Throwable t) {
                return null;
            }
        };
        this.internalResources.add(handle);
        return handle;
    }

    public void execute(GraphicsResourceAllocator allocator) {
        List<FramePass> ordered = new ArrayList<>(this.passes);
        for (FramePass pass : ordered) {
            if (pass instanceof Pass p) p.run();
        }
    }

    final class Pass implements FramePass {
        final String name;
        final List<FramePass> requiredPasses = new ArrayList<>();
        final List<Runnable> tasks = new ArrayList<>();
        boolean cullingDisabled;

        Pass(String name) {
            this.name = name;
        }

        @Override public <T> ResourceHandle<T> createsInternal(String name, ResourceDescriptor<T> descriptor) {
            return FrameGraphBuilder.this.createInternal(name, descriptor);
        }

        @Override public void reads(ResourceHandle<?> handle) {
        }

        @Override public <T> ResourceHandle<T> readsAndWrites(ResourceHandle<T> handle) {
            return handle != null ? handle : ResourceHandle.invalid();
        }

        @Override public void requires(FramePass pass) {
            if (pass != null) this.requiredPasses.add(pass);
        }

        @Override public void disableCulling() {
            this.cullingDisabled = true;
        }

        @Override public void executes(Runnable task) {
            if (task != null) this.tasks.add(task);
        }

        void run() {
            for (Runnable task : this.tasks) task.run();
        }

        @Override public String toString() {
            return this.name;
        }
    }
}
