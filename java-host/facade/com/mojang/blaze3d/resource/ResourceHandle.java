package com.mojang.blaze3d.resource;

/**
 * FACADE ResourceHandle (Yarn: Handle): a plain value handle used by the frame graph and LevelTargetBundle.
 * The render targets themselves are placeholder objects until the world draw hook is wired.
 */
@FunctionalInterface
public interface ResourceHandle<T> {
    ResourceHandle<Object> INVALID_HANDLE = () -> null;

    static <T> ResourceHandle<T> invalid() {
        @SuppressWarnings("unchecked")
        ResourceHandle<T> h = (ResourceHandle<T>) INVALID_HANDLE;
        return h;
    }

    T get();
}
