package net.minecraft.client.model;

import com.mojang.blaze3d.vertex.PoseStack;

/** FACADE ArmedModel: models that can translate an arm to an equipment slot. */
public interface ArmedModel {
    void translateToHand(net.minecraft.world.entity.EquipmentSlot slot, PoseStack poseStack);
}
