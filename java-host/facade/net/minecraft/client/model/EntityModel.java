package net.minecraft.client.model;

import java.util.function.Function;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.RenderType;
import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.resources.ResourceLocation;

/** FACADE EntityModel: a Model that can be posed from an EntityRenderState. */
public class EntityModel<T extends EntityRenderState> extends Model {
    public EntityModel(ModelPart root) {
        super(root);
    }

    public EntityModel(ModelPart root, Function<ResourceLocation, RenderType> renderType) {
        super(root, renderType);
    }

    public void prepareMobModel(T state, float limbSwing, float limbSwingAmount, float partialTick) {}

    public void setupAnim(T state) {}
}
