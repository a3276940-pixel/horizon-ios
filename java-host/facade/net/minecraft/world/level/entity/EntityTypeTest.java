package net.minecraft.world.level.entity;

/** FACADE EntityTypeTest: class and exact-class entity tests used by entity queries. */
public interface EntityTypeTest<B, T extends B> {
    static <B, T extends B> EntityTypeTest<B, T> forClass(Class<T> type) {
        return new EntityTypeTest<B, T>() {
            @SuppressWarnings("unchecked")
            @Override public T tryCast(B object) {
                return type.isInstance(object) ? (T) object : null;
            }
            @Override public Class<? extends B> getBaseClass() { return type; }
        };
    }

    static <B, T extends B> EntityTypeTest<B, T> forExactClass(Class<T> type) {
        return new EntityTypeTest<B, T>() {
            @SuppressWarnings("unchecked")
            @Override public T tryCast(B object) {
                return object != null && object.getClass() == type ? (T) object : null;
            }
            @Override public Class<? extends B> getBaseClass() { return type; }
        };
    }

    T tryCast(B object);
    Class<? extends B> getBaseClass();
}
