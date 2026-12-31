package net.minecraft.client.model;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.model.geom.CubeDeformation;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import net.minecraft.world.entity.EquipmentSlot;

/** FACADE HumanoidModel: the head/body/arms/legs model skeleton. */
public class HumanoidModel<T extends LivingEntityRenderState> extends EntityModel<T> implements ArmedModel, HeadedModel {
    public final ModelPart head;
    public final ModelPart hat;
    public final ModelPart body;
    public final ModelPart rightArm;
    public final ModelPart leftArm;
    public final ModelPart rightLeg;
    public final ModelPart leftLeg;

    public HumanoidModel(ModelPart root) {
        this(root, CubeDeformation.NONE);
    }

    public HumanoidModel(ModelPart root, CubeDeformation deformation) {
        super(root);
        ModelPart r = root != null ? root : new ModelPart();
        this.head = r.getChild("head");
        this.hat = r.getChild("hat");
        this.body = r.getChild("body");
        this.rightArm = r.getChild("right_arm");
        this.leftArm = r.getChild("left_arm");
        this.rightLeg = r.getChild("right_leg");
        this.leftLeg = r.getChild("left_leg");
    }

    @Override
    public void setupAnim(T state) {
        // Horizon poses and draws the real entity models natively; keep the model skeleton untouched.
    }

    public void setAllVisible(boolean visible) {
        this.head.visible = visible;
        this.hat.visible = visible;
        this.body.visible = visible;
        this.rightArm.visible = visible;
        this.leftArm.visible = visible;
        this.rightLeg.visible = visible;
        this.leftLeg.visible = visible;
    }

    @Override
    public void translateToHand(EquipmentSlot slot, PoseStack poseStack) {
        if (poseStack == null || slot == null) return;
        boolean left = slot == EquipmentSlot.OFFHAND;
        ModelPart arm = left ? this.leftArm : this.rightArm;
        if (arm != null) arm.translateAndRotate(poseStack);
    }

    @Override
    public ModelPart getHead() {
        return this.head;
    }
}
