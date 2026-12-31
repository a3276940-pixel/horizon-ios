package net.minecraft.world.entity.animal.wolf;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.core.Holder;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.TamableAnimal;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.level.Level;

/** FACADE Wolf: data-driven wolf variant holder, collar colour and tamable flags. */
public class Wolf extends TamableAnimal {
    public Wolf(EntityType<? extends Wolf> type, Level level) {
        super(type, level);
    }

    public Holder<WolfVariant> getVariant() {
        String id = this.horizon$variantId;
        if (id != null && !id.trim().isEmpty()) return HorizonVariants.wolfVariant(id, 0);
        return HorizonVariants.wolfVariantById(this.horizon$variant);
    }

    public DyeColor getCollarColor() {
        return DyeColor.byId(this.horizon$color & 15);
    }

    public void setCollarColor(DyeColor color) {
        this.horizon$color = color != null ? color.getId() : 0;
    }

    /** The active texture path for the current variant/tame state, or null when unavailable. */
    public ResourceLocation getTexture() {
        Holder<WolfVariant> holder = this.getVariant();
        WolfVariant variant = holder != null ? holder.value() : null;
        if (variant == null || variant.assets() == null) return null;
        WolfVariant.AssetInfo assets = variant.assets();
        return this.horizon$wolfAsset(assets);
    }

    private ResourceLocation horizon$wolfAsset(WolfVariant.AssetInfo assets) {
        net.minecraft.core.ClientAsset wild = assets.wild();
        net.minecraft.core.ClientAsset tame = assets.tame();
        net.minecraft.core.ClientAsset angry = assets.angry();
        net.minecraft.core.ClientAsset chosen = this.isTame() ? tame : wild;
        if (chosen == null) chosen = angry != null ? angry : wild;
        if (chosen == null) return null;
        return chosen.texturePath();
    }
}
