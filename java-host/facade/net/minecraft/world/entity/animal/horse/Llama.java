package net.minecraft.world.entity.animal.horse;

import com.mojang.serialization.Codec;
import net.minecraft.util.StringRepresentable;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Llama: variant, strength (1..5) and chest flag from the snapshot. */
public class Llama extends AbstractChestedHorse {
    public Llama(EntityType<? extends Llama> type, Level level) {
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

    public int getStrength() {
        int strength = this.horizon$variant2;
        if (strength < 1) return 1;
        if (strength > 5) return 5;
        return strength;
    }

    public boolean hasChest() {
        return this.horizon$chested;
    }

    public boolean isChested() {
        return this.horizon$chested;
    }

    public enum Variant implements StringRepresentable {
        CREAMY(0, "creamy"),
        WHITE(1, "white"),
        BROWN(2, "brown"),
        GRAY(3, "gray");

        public static final Variant DEFAULT = CREAMY;
        public static final Codec<Variant> CODEC = null;
        public static final Codec<Variant> LEGACY_CODEC = null;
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
}
