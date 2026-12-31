package net.minecraft.world.entity.npc;

import net.minecraft.core.Holder;

/** FACADE VillagerData: vanilla 1.21.5 villager type/profession/level record. */
public record VillagerData(Holder<VillagerType> type, Holder<VillagerProfession> profession, int level) {
    public static final int MIN_VILLAGER_LEVEL = 1;
    public static final int MAX_VILLAGER_LEVEL = 5;
    private static final int[] NEXT_LEVEL_XP_THRESHOLDS = new int[]{0, 10, 70, 150, 250};

    public VillagerData {
        if (level < MIN_VILLAGER_LEVEL) level = MIN_VILLAGER_LEVEL;
        else if (level > MAX_VILLAGER_LEVEL) level = MAX_VILLAGER_LEVEL;
    }

    public Holder<VillagerType> getType() {
        return this.type;
    }

    public Holder<VillagerProfession> getProfession() {
        return this.profession;
    }

    public int getLevel() {
        return this.level;
    }

    public VillagerData withType(Holder<VillagerType> type) {
        return new VillagerData(type, this.profession, this.level);
    }

    public VillagerData withProfession(Holder<VillagerProfession> profession) {
        return new VillagerData(this.type, profession, this.level);
    }

    public VillagerData withLevel(int level) {
        return new VillagerData(this.type, this.profession, level);
    }

    public static int getMinXpPerLevel(int level) {
        int index = level - 1;
        if (index < 0) index = 0;
        if (index >= NEXT_LEVEL_XP_THRESHOLDS.length) index = NEXT_LEVEL_XP_THRESHOLDS.length - 1;
        return NEXT_LEVEL_XP_THRESHOLDS[index];
    }

    public static int getMaxXpPerLevel(int level) {
        return getMinXpPerLevel(level) + 1000;
    }

    public static int getNextLevelXp(int level) {
        int index = level;
        if (index < 0) index = 0;
        if (index >= NEXT_LEVEL_XP_THRESHOLDS.length) index = NEXT_LEVEL_XP_THRESHOLDS.length - 1;
        return NEXT_LEVEL_XP_THRESHOLDS[index];
    }
}
