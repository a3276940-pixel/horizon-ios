package net.minecraft.client.renderer.entity;

import net.minecraft.client.model.EntityModel;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import net.minecraft.world.entity.Mob;

/** FACADE MobRenderer: mob renderer base over LivingEntityRenderer. */
public class MobRenderer<T extends Mob, S extends LivingEntityRenderState, M extends EntityModel<? super S>>
        extends LivingEntityRenderer<T, S, M> {
    public MobRenderer(EntityRendererProvider.Context context, M model, float shadowRadius) {
        super(context, model, shadowRadius);
    }

    @Override
    protected boolean shouldShowName(S state) {
        return super.shouldShowName(state);
    }

    @Override
    public float getShadowRadius(S state) {
        if (state != null && state.isBaby) return super.getShadowRadius(state) * 0.5F;
        return super.getShadowRadius(state);
    }
}
