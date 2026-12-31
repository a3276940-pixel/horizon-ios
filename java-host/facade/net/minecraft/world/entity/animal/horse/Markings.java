package net.minecraft.world.entity.animal.horse;

import com.mojang.serialization.Codec;
import net.minecraft.util.StringRepresentable;

/** FACADE horse Markings: vanilla 1.21.5 horse markings enum (copied from vanilla at runtime). */
public enum Markings implements StringRepresentable {
    NONE(0, "none"),
    WHITE(1, "white"),
    WHITE_FIELD(2, "whitefield"),
    WHITE_DOTS(3, "whitedots"),
    BLACK_DOTS(4, "blackdots");

    public static final Markings DEFAULT = NONE;
    public static final Codec<Markings> CODEC = null;
    private final int id;
    private final String name;

    Markings(int id, String name) {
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

    public static Markings byId(int id) {
        Markings[] values = values();
        return id >= 0 && id < values.length ? values[id] : values[0];
    }
}
