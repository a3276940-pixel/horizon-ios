package net.minecraft.core;

import java.util.ArrayList;
import java.util.IdentityHashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Map;

/** FACADE IdMapper: the small identity-keyed map backing {@code Block.BLOCK_STATE_REGISTRY}. */
public class IdMapper<T> implements IdMap<T> {
    private final List<T> idToT = new ArrayList<>();
    private final Map<T, Integer> tToId = new IdentityHashMap<>();

    public IdMapper() { this(512); }
    public IdMapper(int expected) {}

    public void addMapping(T value, int id) {
        if (id < 0) return;
        while (this.idToT.size() <= id) this.idToT.add(null);
        this.idToT.set(id, value);
        this.tToId.put(value, id);
    }

    public void add(T value) {
        int id = 0;
        while (id < this.idToT.size() && this.idToT.get(id) != null) id++;
        this.addMapping(value, id);
    }

    @Override
    public int getId(T value) {
        Integer id = this.tToId.get(value);
        return id == null ? -1 : id;
    }

    @Override
    public final T byId(int id) {
        return id < 0 || id >= this.idToT.size() ? null : this.idToT.get(id);
    }

    @Override
    public Iterator<T> iterator() {
        List<T> values = new ArrayList<>();
        for (T value : this.idToT) if (value != null) values.add(value);
        return values.iterator();
    }

    public T byIdOrThrow(int id) {
        T value = this.byId(id);
        if (value == null) throw new IllegalArgumentException("No element with id " + id);
        return value;
    }

    public int getIdOrThrow(T value) {
        int id = this.getId(value);
        if (id == -1) throw new IllegalArgumentException("No id for element " + value);
        return id;
    }

    public boolean contains(int id) { return this.byId(id) != null; }
    @Override public int size() { return this.idToT.size(); }
}
