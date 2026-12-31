package net.minecraft.world.entity.animal;

import com.mojang.serialization.Codec;
import net.minecraft.util.StringRepresentable;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Rabbit: rabbit variant with id-based lookup (EVIL is id 99, not an ordinal). */
public class Rabbit extends Animal {
    public Rabbit(EntityType<? extends Rabbit> type, Level level) {
        super(type, level);
    }

    public Variant getVariant() {
        return Variant.byId(this.horizon$variant);
    }

    public void setVariant(Variant variant) {
        this.horizon$variant = variant != null ? variant.id() : 0;
    }

    public enum Variant implements StringRepresentable {
        BROWN(0, "brown"),
        WHITE(1, "white"),
        BLACK(2, "black"),
        WHITE_SPLOTCHED(3, "white_splotched"),
        GOLD(4, "gold"),
        SALT(5, "salt"),
        EVIL(99, "evil");

        public static final Variant DEFAULT = BROWN;
        public static final Codec<Variant> CODEC = null;
        public static final Codec<Variant> LEGACY_CODEC = null;
        private final int id;
        private final String name;

        Variant(int id, String name) {
            this.id = id;
            this.name = name;
        }

        public int id() {
            return this.id;
        }

        @Override
        public String getSerializedName() {
            return this.name;
        }

        public static Variant byId(int id) {
            for (Variant variant : values()) {
                if (variant.id == id) return variant;
            }
            return BROWN;
        }
    }
}
