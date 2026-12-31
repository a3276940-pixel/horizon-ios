package net.minecraft.client.model;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.RenderType;
import net.minecraft.resources.ResourceLocation;

/** FACADE Model: the base model wrapper used by the entity renderer skeleton. */
public class Model {
    private final ModelPart root;
    private final Function<ResourceLocation, RenderType> renderType;

    public Model(ModelPart root) {
        this(root, RenderType::entityCutoutNoCull);
    }

    public Model(ModelPart root, Function<ResourceLocation, RenderType> renderType) {
        this.root = root != null ? root : new ModelPart();
        this.renderType = renderType != null ? renderType : RenderType::entityCutoutNoCull;
    }

    public ModelPart root() {
        return this.root;
    }

    public List<ModelPart> allParts() {
        List<ModelPart> parts = new ArrayList<>();
        parts.add(this.root);
        return parts;
    }

    public void resetPose() {
        if (this.root != null) this.root.resetPose();
    }

    public RenderType renderType(ResourceLocation location) {
        return this.renderType.apply(location);
    }

    public void renderToBuffer(PoseStack poseStack, VertexConsumer consumer, int packedLight, int packedOverlay) {
        this.renderToBuffer(poseStack, consumer, packedLight, packedOverlay, -1);
    }

    public void renderToBuffer(PoseStack poseStack, VertexConsumer consumer, int packedLight, int packedOverlay, int color) {
        if (this.root != null && consumer != null) {
            this.root.render(poseStack, consumer, packedLight, packedOverlay, color);
        }
    }
}
