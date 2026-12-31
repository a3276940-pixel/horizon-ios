package net.minecraft.client;

/** FACADE OptionInstance: a value holder. */
public final class OptionInstance<T> {
    T value;
    public OptionInstance(T value) { this.value = value; }
    public T get() { return value; }
    public void set(T v) { value = v; }
}
