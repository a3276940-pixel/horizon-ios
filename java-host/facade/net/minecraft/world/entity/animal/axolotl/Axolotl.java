package net.minecraft.world.entity.animal.axolotl;

import com.mojang.serialization.Codec;
import net.minecraft.util.StringRepresentable;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.level.Level;

/** FACADE Axolotl: vanilla package {@code animal.axolotl}; variant index from the snapshot. */
public class Axolotl extends Animal {
    public Axolotl(EntityType<? extends Axolotl> type, Level level) {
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

    public boolean isPlayingDead() {
        return this.horizon$lying;
    }

    public enum Variant implements StringRepresentable {
        LUCY(0, "lucy", true),
        WILD(1, "wild", true),
        GOLD(2, "gold", true),
        CYAN(3, "cyan", false),
        BLUE(4, "blue", false);

        public static final Variant DEFAULT = LUCY;
        public static final Codec<Variant> CODEC = null;
        private final int id;
        private final String name;
        private final boolean common;

        Variant(int id, String name, boolean common) {
            this.id = id;
            this.name = name;
            this.common = common;
        }

        public int getId() {
            return this.id;
        }

        @Override
        public String getSerializedName() {
            return this.name;
        }

        public boolean isCommon() {
            return this.common;
        }

        public static Variant byId(int id) {
            for (Variant variant : values()) {
                if (variant.id == id) return variant;
            }
            return LUCY;
        }
    }
}
