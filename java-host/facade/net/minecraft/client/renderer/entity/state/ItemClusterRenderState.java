package net.minecraft.client.renderer.entity.state;

import net.minecraft.client.renderer.item.ItemStackRenderState;

/**
 * FACADE ItemClusterRenderState: keeps the vanilla {@code count} field (TweakerMore's
 * preciseItemEntityModel maps it to field_55311).
 */
public class ItemClusterRenderState extends EntityRenderState {
    public ItemStackRenderState item;
    public int count;
    public int seed;
}
