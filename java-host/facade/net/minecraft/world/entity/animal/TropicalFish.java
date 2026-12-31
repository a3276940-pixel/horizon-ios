package net.minecraft.world.entity.animal;

import com.mojang.serialization.Codec;
import net.minecraft.util.StringRepresentable;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.level.Level;

/** FACADE TropicalFish: pattern/base/pattern-colour packed variant helpers. */
public class TropicalFish extends AbstractSchoolingFish {
    public TropicalFish(EntityType<? extends TropicalFish> type, Level level) {
        super(type, level);
    }

    public Pattern getPattern() {
        Pattern[] values = Pattern.values();
        int id = this.horizon$variant;
        return id >= 0 && id < values.length ? values[id] : Pattern.KOB;
    }

    public DyeColor getBaseColor() {
        return DyeColor.byId(this.horizon$variant2 & 15);
    }

    public DyeColor getPatternColor() {
        return DyeColor.byId(this.horizon$variant3 & 15);
    }

    public static DyeColor getBaseColor(int packedId) {
        return DyeColor.byId(packedId >> 16 & 255);
    }

    public static DyeColor getPatternColor(int packedId) {
        return DyeColor.byId(packedId >> 24 & 255);
    }

    public static Pattern getPattern(int packedId) {
        return Pattern.byId(packedId & 65535);
    }

    /** Vanilla pack layout: pattern packed id in the low 16 bits, base colour << 16, pattern colour << 24. */
    public static int packVariant(Pattern pattern, DyeColor baseColor, DyeColor patternColor) {
        int patternId = (pattern != null ? pattern.getPackedId() : 0) & 65535;
        int base = baseColor != null ? baseColor.getId() : 0;
        int color = patternColor != null ? patternColor.getId() : 0;
        return patternId | (base & 255) << 16 | (color & 255) << 24;
    }

    public enum Pattern implements StringRepresentable {
        KOB("kob", 0),
        SUNSTREAK("sunstreak", 1),
        SNOOPER("snooper", 2),
        DASHER("dasher", 3),
        BRINELY("brinely", 4),
        SPOTTY("spotty", 5),
        FLOPPER("flopper", 6),
        STRIPEY("stripey", 7),
        GLITTER("glitter", 8),
        BLOCKFISH("blockfish", 9),
        BETTY("betty", 10),
        CLAYFISH("clayfish", 11);

        public static final Pattern DEFAULT = KOB;
        public static final Codec<Pattern> CODEC = null;
        private final String name;
        private final int packedId;

        Pattern(String name, int packedId) {
            this.name = name;
            this.packedId = packedId;
        }

        @Override
        public String getSerializedName() {
            return this.name;
        }

        public int getPackedId() {
            return this.packedId;
        }

        public static Pattern byId(int id) {
            Pattern[] values = values();
            return id >= 0 && id < values.length ? values[id] : values[0];
        }
    }

    public enum Base implements StringRepresentable {
        SMALL("small"),
        LARGE("large");

        public static final Base DEFAULT = SMALL;
        public static final Codec<Base> CODEC = null;
        private final String name;

        Base(String name) {
            this.name = name;
        }

        @Override
        public String getSerializedName() {
            return this.name;
        }

        public static Base byId(int id) {
            return id == 1 ? LARGE : SMALL;
        }
    }
}
