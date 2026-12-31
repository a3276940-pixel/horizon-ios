package net.minecraft.world.entity.npc;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;

/** FACADE VillagerType: a registry type (static ResourceKey constants in vanilla) plus a display name for facade values. */
public final class VillagerType {
    public static final ResourceKey<VillagerType> DESERT = HorizonVariants.variantKey("villager_type", "desert");
    public static final ResourceKey<VillagerType> JUNGLE = HorizonVariants.variantKey("villager_type", "jungle");
    public static final ResourceKey<VillagerType> PLAINS = HorizonVariants.variantKey("villager_type", "plains");
    public static final ResourceKey<VillagerType> SAVANNA = HorizonVariants.variantKey("villager_type", "savanna");
    public static final ResourceKey<VillagerType> SNOW = HorizonVariants.variantKey("villager_type", "snow");
    public static final ResourceKey<VillagerType> SWAMP = HorizonVariants.variantKey("villager_type", "swamp");
    public static final ResourceKey<VillagerType> TAIGA = HorizonVariants.variantKey("villager_type", "taiga");

    private final String name;

    public VillagerType() {
        this("plains");
    }

    public VillagerType(String name) {
        this.name = name == null ? "plains" : name;
    }

    public String getName() {
        return this.name;
    }

    public String getSerializedName() {
        return this.name;
    }

    public ResourceLocation getNameLocation() {
        return ResourceLocation.withDefaultNamespace(this.name);
    }

    @Override
    public String toString() {
        return this.name;
    }
}
