package net.minecraft.world.entity.npc;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;

/** FACADE VillagerProfession: a vanilla-shaped record carrying the profession name plus registry keys. */
public record VillagerProfession(String id) {
    public static final ResourceKey<VillagerProfession> NONE = HorizonVariants.variantKey("villager_profession", "none");
    public static final ResourceKey<VillagerProfession> ARMORER = HorizonVariants.variantKey("villager_profession", "armorer");
    public static final ResourceKey<VillagerProfession> BUTCHER = HorizonVariants.variantKey("villager_profession", "butcher");
    public static final ResourceKey<VillagerProfession> CARTOGRAPHER = HorizonVariants.variantKey("villager_profession", "cartographer");
    public static final ResourceKey<VillagerProfession> CLERIC = HorizonVariants.variantKey("villager_profession", "cleric");
    public static final ResourceKey<VillagerProfession> FARMER = HorizonVariants.variantKey("villager_profession", "farmer");
    public static final ResourceKey<VillagerProfession> FISHERMAN = HorizonVariants.variantKey("villager_profession", "fisherman");
    public static final ResourceKey<VillagerProfession> FLETCHER = HorizonVariants.variantKey("villager_profession", "fletcher");
    public static final ResourceKey<VillagerProfession> LEATHERWORKER = HorizonVariants.variantKey("villager_profession", "leatherworker");
    public static final ResourceKey<VillagerProfession> LIBRARIAN = HorizonVariants.variantKey("villager_profession", "librarian");
    public static final ResourceKey<VillagerProfession> MASON = HorizonVariants.variantKey("villager_profession", "mason");
    public static final ResourceKey<VillagerProfession> NITWIT = HorizonVariants.variantKey("villager_profession", "nitwit");
    public static final ResourceKey<VillagerProfession> SHEPHERD = HorizonVariants.variantKey("villager_profession", "shepherd");
    public static final ResourceKey<VillagerProfession> TOOLSMITH = HorizonVariants.variantKey("villager_profession", "toolsmith");
    public static final ResourceKey<VillagerProfession> WEAPONSMITH = HorizonVariants.variantKey("villager_profession", "weaponsmith");

    public VillagerProfession {
        if (id == null || id.isEmpty()) id = "none";
    }

    public String getName() {
        return this.id;
    }

    public String getSerializedName() {
        return this.id;
    }

    public ResourceLocation getNameLocation() {
        return ResourceLocation.withDefaultNamespace(this.id);
    }
}
