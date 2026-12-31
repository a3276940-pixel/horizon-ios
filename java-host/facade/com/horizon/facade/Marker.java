package com.horizon.facade;

import java.util.concurrent.atomic.AtomicInteger;

/** Small helper for facade placeholder identity ids. */
public final class Marker {
    private static final AtomicInteger NEXT = new AtomicInteger(1);
    private Marker() {}
    public static int nextId() { return NEXT.getAndIncrement(); }
}
