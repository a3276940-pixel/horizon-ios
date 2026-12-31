package net.minecraft.world.entity.monster;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.npc.Villager;
import net.minecraft.world.entity.npc.VillagerData;
import net.minecraft.world.level.Level;

/** FACADE ZombieVillager: carries the same snapshot villager data mapping as Villager. */
public class ZombieVillager extends Zombie {
    public ZombieVillager(EntityType<? extends ZombieVillager> type, Level level) {
        super(type, level);
    }

    public VillagerData getVillagerData() {
        return Villager.horizon$villagerData(this.horizon$variant, this.horizon$variant2, this.horizon$variant3);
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
}
