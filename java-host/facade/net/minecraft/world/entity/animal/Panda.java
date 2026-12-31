package net.minecraft.world.entity.animal;

import com.mojang.serialization.Codec;
import net.minecraft.util.StringRepresentable;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Panda: main/hidden gene variant data. */
public class Panda extends Animal {
    public Panda(EntityType<? extends Panda> type, Level level) {
        super(type, level);
    }

    public Gene getMainGene() {
        return geneById(this.horizon$variant);
    }

    public Gene getHiddenGene() {
        return geneById(this.horizon$variant2);
    }

    public Gene getVariant() {
        return getVariantFromGenes(this.getMainGene(), this.getHiddenGene());
    }

    public void setMainGene(Gene gene) {
        this.horizon$variant = gene != null ? gene.ordinal() : 0;
    }

    public void setHiddenGene(Gene gene) {
        this.horizon$variant2 = gene != null ? gene.ordinal() : 0;
    }

    public void setVariant(Gene gene) {
        this.setMainGene(gene);
    }

    private static Gene geneById(int id) {
        Gene[] values = Gene.values();
        if (id < 0 || id >= values.length) return Gene.NORMAL;
        return values[id];
    }

    /** Vanilla reconcile rule: a recessive main gene only shows when the hidden gene matches, else NORMAL. */
    public static Gene getVariantFromGenes(Gene mainGene, Gene hiddenGene) {
        if (mainGene == null) mainGene = Gene.NORMAL;
        if (hiddenGene == null) hiddenGene = Gene.NORMAL;
        if (mainGene.isRecessive()) {
            return mainGene == hiddenGene ? mainGene : Gene.NORMAL;
        }
        return mainGene;
    }

    public enum Gene implements StringRepresentable {
        NORMAL(0, "normal", false),
        LAZY(1, "lazy", false),
        WORRIED(2, "worried", false),
        PLAYFUL(3, "playful", false),
        BROWN(4, "brown", true),
        WEAK(5, "weak", true),
        AGGRESSIVE(6, "aggressive", false);

        public static final Gene DEFAULT = NORMAL;
        public static final Codec<Gene> CODEC = null;
        private final int id;
        private final String name;
        private final boolean recessive;

        Gene(int id, String name, boolean recessive) {
            this.id = id;
            this.name = name;
            this.recessive = recessive;
        }

        public int getId() {
            return this.id;
        }

        @Override
        public String getSerializedName() {
            return this.name;
        }

        public boolean isRecessive() {
            return this.recessive;
        }

        public static Gene byId(int id) {
            for (Gene gene : values()) {
                if (gene.id == id) return gene;
            }
            return NORMAL;
        }
    }
}
