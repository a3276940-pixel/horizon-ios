package net.minecraft.world.entity.npc;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.ai.Brain;
import net.minecraft.world.entity.ai.gossip.GossipContainer;
import net.minecraft.world.level.Level;

/** FACADE Villager: villager data (Rust type index, vanilla profession order, level 1..5), XP and gossip. */
public class Villager extends AbstractVillager {
    private int horizon$villagerXp;
    private GossipContainer horizon$gossips;
    private Brain<Villager> horizon$brain;

    public Villager(EntityType<? extends Villager> type, Level level) {
        super(type, level);
    }

    /**
     * Maps the snapshot indices to a VillagerData: {@code horizon$variant} indexes Rust's VILLAGER_TYPES
     * (plains, desert, jungle, savanna, snow, swamp, taiga), {@code horizon$variant2} indexes the vanilla
     * profession order (none=0 .. weaponsmith=14) and {@code horizon$variant3} is the level clamped 1..5.
     */
    public static VillagerData horizon$villagerData(int typeIndex, int professionIndex, int level) {
        String typeName = typeIndex >= 0 && typeIndex < HorizonVariants.VILLAGER_TYPES.length
            ? HorizonVariants.VILLAGER_TYPES[typeIndex] : HorizonVariants.VILLAGER_TYPES[0];
        String professionName = professionIndex >= 0 && professionIndex < HorizonVariants.VILLAGER_PROFESSIONS.length
            ? HorizonVariants.VILLAGER_PROFESSIONS[professionIndex] : HorizonVariants.VILLAGER_PROFESSIONS[0];
        int clampedLevel = level;
        if (clampedLevel < VillagerData.MIN_VILLAGER_LEVEL || clampedLevel > VillagerData.MAX_VILLAGER_LEVEL) {
            clampedLevel = VillagerData.MIN_VILLAGER_LEVEL;
        }
        return new VillagerData(HorizonVariants.villagerType(typeName),
            HorizonVariants.villagerProfession(professionName), clampedLevel);
    }

    public VillagerData getVillagerData() {
        return horizon$villagerData(this.horizon$variant, this.horizon$variant2, this.horizon$variant3);
    }

    public void setVillagerData(VillagerData data) {
        if (data == null) return;
        String typeName = data.getType() != null
            ? HorizonVariants.normalize(data.getType().getRegisteredName()) : "plains";
        String professionName = data.getProfession() != null
            ? HorizonVariants.normalize(data.getProfession().getRegisteredName()) : "none";
        this.horizon$variant = indexOf(HorizonVariants.VILLAGER_TYPES, typeName, 0);
        this.horizon$variant2 = indexOf(HorizonVariants.VILLAGER_PROFESSIONS, professionName, 0);
        int level = data.getLevel();
        if (level < VillagerData.MIN_VILLAGER_LEVEL || level > VillagerData.MAX_VILLAGER_LEVEL) {
            level = VillagerData.MIN_VILLAGER_LEVEL;
        }
        this.horizon$variant3 = level;
    }

    private static int indexOf(String[] values, String name, int fallback) {
        if (values == null || name == null) return fallback;
        for (int i = 0; i < values.length; i++) {
            if (values[i].equals(name)) return i;
        }
        return fallback;
    }

    public int getVillagerXp() {
        return this.horizon$villagerXp;
    }

    public void setVillagerXp(int xp) {
        this.horizon$villagerXp = xp;
    }

    public void horizon$setVillagerXp(int xp) {
        this.horizon$villagerXp = xp;
    }

    public GossipContainer getGossips() {
        if (this.horizon$gossips == null) this.horizon$gossips = new GossipContainer();
        return this.horizon$gossips;
    }

    @Override
    public Brain<Villager> getBrain() {
        if (this.horizon$brain == null) this.horizon$brain = new Brain<>();
        return this.horizon$brain;
    }
}
