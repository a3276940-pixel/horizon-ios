package net.minecraft.client.renderer.entity.state;

import net.minecraft.client.renderer.item.ItemStackRenderState;
import net.minecraft.world.entity.EquipmentSlot;

/** FACADE HumanoidRenderState: humanoid equipment/crouch state between ArmedEntityRenderState and PlayerRenderState. */
public class HumanoidRenderState extends ArmedEntityRenderState {
    public boolean isCrouching;
    public boolean speaking;
    public boolean parrotOnLeftShoulder;
    public boolean parrotOnRightShoulder;
    public ItemStackRenderState headItem;
    public ItemStackRenderState mainHandItem;
    public ItemStackRenderState offHandItem;

    public boolean hasPose(net.minecraft.world.entity.Pose pose) {
        return super.hasPose(pose);
    }
}
