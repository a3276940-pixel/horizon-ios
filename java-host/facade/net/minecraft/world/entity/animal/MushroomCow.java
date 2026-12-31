package net.minecraft.world.entity.animal;

import com.mojang.serialization.Codec;
import net.minecraft.util.StringRepresentable;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE MushroomCow: red/brown mushroom cow variant. */
public class MushroomCow extends AbstractCow {
    public MushroomCow(EntityType<? extends MushroomCow> type, Level level) {
        super(type, level);
    }

    public Variant getVariant() {
        return this.horizon$variant == 1 ? Variant.BROWN : Variant.RED;
    }

    public void setVariant(Variant variant) {
        this.horizon$variant = variant == Variant.BROWN ? 1 : 0;
    }

    public enum Variant implements StringRepresentable {
        RED("red", 0),
        BROWN("brown", 1);

        public static final Variant DEFAULT = RED;
        public static final Codec<Variant> CODEC = null;
        private final String name;
        private final int id;

        Variant(String name, int id) {
            this.name = name;
            this.id = id;
        }

        @Override
        public String getSerializedName() {
            return this.name;
        }

        public int getId() {
            return this.id;
        }

        public static Variant byId(int id) {
            return id == 1 ? BROWN : RED;
        }
    }
}
