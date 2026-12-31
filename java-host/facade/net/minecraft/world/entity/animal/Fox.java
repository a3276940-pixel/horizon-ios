package net.minecraft.world.entity.animal;

import com.mojang.serialization.Codec;
import net.minecraft.util.StringRepresentable;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Fox: red/snow variant. */
public class Fox extends Animal {
    public Fox(EntityType<? extends Fox> type, Level level) {
        super(type, level);
    }

    public Variant getVariant() {
        Variant[] values = Variant.values();
        int id = this.horizon$variant;
        if (id < 0 || id >= values.length) id = 0;
        return values[id];
    }

    public void setVariant(Variant variant) {
        this.horizon$variant = variant != null ? variant.ordinal() : 0;
    }

    public boolean isDefending() {
        return this.horizon$charged;
    }

    public boolean isTrusted() {
        return this.horizon$tame;
    }

    public static enum Variant implements StringRepresentable {
        RED(0, "red"),
        SNOW(1, "snow");

        public static final Variant DEFAULT = RED;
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
            return id >= 0 && id < values.length ? values[id] : RED;
        }
    }
}
