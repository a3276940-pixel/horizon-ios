package net.minecraft.client.model.geom;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * FACADE ModelPart: the model-part skeleton fields/methods mods and the facade renderers use.
 * Horizon draws the real entity models natively, so rendering here is geometry-free.
 */
public class ModelPart {
    public float x;
    public float y;
    public float z;
    public float xRot;
    public float yRot;
    public float zRot;
    public float xScale = 1.0F;
    public float yScale = 1.0F;
    public float zScale = 1.0F;
    public boolean visible = true;
    public boolean skipDraw;
    private final List<ModelPart> children = new ArrayList<>();
    private final Map<String, ModelPart> childByName = new HashMap<>();

    public ModelPart() {}

    public ModelPart(List<?> cubes, Map<String, ModelPart> children) {
        if (children != null) {
            for (Map.Entry<String, ModelPart> entry : children.entrySet()) {
                ModelPart child = entry.getValue();
                if (child == null) continue;
                this.children.add(child);
                if (entry.getKey() != null) this.childByName.put(entry.getKey(), child);
            }
        }
    }

    public ModelPart getChild(String name) {
        ModelPart child = this.childByName.get(name);
        if (child != null) return child;
        child = new ModelPart();
        this.children.add(child);
        this.childByName.put(name, child);
        return child;
    }

    public void setPos(float x, float y, float z) {
        this.x = x;
        this.y = y;
        this.z = z;
    }

    public void setRotation(float xRot, float yRot, float zRot) {
        this.xRot = xRot;
        this.yRot = yRot;
        this.zRot = zRot;
    }

    public void resetPose() {
        this.x = 0.0F;
        this.y = 0.0F;
        this.z = 0.0F;
        this.xRot = 0.0F;
        this.yRot = 0.0F;
        this.zRot = 0.0F;
        this.xScale = 1.0F;
        this.yScale = 1.0F;
        this.zScale = 1.0F;
        for (ModelPart child : this.children) child.resetPose();
    }

    public void copyFrom(ModelPart other) {
        if (other == null) return;
        this.x = other.x;
        this.y = other.y;
        this.z = other.z;
        this.xRot = other.xRot;
        this.yRot = other.yRot;
        this.zRot = other.zRot;
        this.xScale = other.xScale;
        this.yScale = other.yScale;
        this.zScale = other.zScale;
        this.visible = other.visible;
        this.skipDraw = other.skipDraw;
    }

    public void translateAndRotate(PoseStack poseStack) {
        if (poseStack == null) return;
        poseStack.translate(this.x / 16.0F, this.y / 16.0F, this.z / 16.0F);
        if (this.zRot != 0.0F) poseStack.mulPose(com.mojang.math.Axis.ZP.rotation(this.zRot));
        if (this.yRot != 0.0F) poseStack.mulPose(com.mojang.math.Axis.YP.rotation(this.yRot));
        if (this.xRot != 0.0F) poseStack.mulPose(com.mojang.math.Axis.XP.rotation(this.xRot));
        if (this.xScale != 1.0F || this.yScale != 1.0F || this.zScale != 1.0F) {
            poseStack.scale(this.xScale, this.yScale, this.zScale);
        }
    }

    public void render(PoseStack poseStack, VertexConsumer consumer, int packedLight, int packedOverlay) {
        this.render(poseStack, consumer, packedLight, packedOverlay, -1);
    }

    public void render(PoseStack poseStack, VertexConsumer consumer, int packedLight, int packedOverlay, int color) {
        // Horizon draws the real entity model natively; facade model parts carry no geometry.
    }
}
