package net.minecraft.client.renderer.entity;

import net.minecraft.client.model.HumanoidModel;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.decoration.ArmorStand;

/** FACADE ArmorStandRenderer: minimal armor stand renderer. */
public class ArmorStandRenderer extends LivingEntityRenderer<ArmorStand, LivingEntityRenderState, HumanoidModel<LivingEntityRenderState>> {
    public static final ResourceLocation DEFAULT_SKIN_LOCATION =
        ResourceLocation.withDefaultNamespace("textures/entity/armorstand/wood.png");

    public ArmorStandRenderer(EntityRendererProvider.Context context) {
        super(context, new HumanoidModel<>(new ModelPart()), 0.0F);
    }

    @Override
    public LivingEntityRenderState createRenderState() {
        return new LivingEntityRenderState();
    }

    @Override
    protected ResourceLocation getTextureLocation(LivingEntityRenderState state) {
        return DEFAULT_SKIN_LOCATION;
    }
}
