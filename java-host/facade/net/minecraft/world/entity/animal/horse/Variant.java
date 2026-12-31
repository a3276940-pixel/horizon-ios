package net.minecraft.world.entity.animal.horse;

import com.mojang.serialization.Codec;
import net.minecraft.util.StringRepresentable;

/** FACADE horse Variant: vanilla 1.21.5 horse coat colour enum (copied from vanilla at runtime). */
public enum Variant implements StringRepresentable {
    WHITE(0, "white"),
    CREAMY(1, "creamy"),
    CHESTNUT(2, "chestnut"),
    BROWN(3, "brown"),
    BLACK(4, "black"),
    GRAY(5, "gray"),
    DARK_BROWN(6, "dark_brown");

    public static final Variant DEFAULT = WHITE;
    public static final Codec<Variant> CODEC = null;
    private final int id;
    private final String name;

    Variant(int id, String name) {
        this.id = id;
        this.name = name;
    }

    public int getId() {
        return this.id;
    }

    @Override
    public String getSerializedName() {
        return this.name;
    }

    public static Variant byId(int id) {
        Variant[] values = values();
        return id >= 0 && id < values.length ? values[id] : values[0];
    }
}
