package net.minecraft.client.renderer.entity.state;

import net.minecraft.client.renderer.item.ItemStackRenderState;

/** FACADE ArmedEntityRenderState: armed entity base state. */
public class ArmedEntityRenderState extends LivingEntityRenderState {
    public ItemStackRenderState mainHandItem;
    public ItemStackRenderState offHandItem;
    public float attackTime;
    public float ageInTicks;
}
