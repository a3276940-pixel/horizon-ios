package net.minecraft.client.renderer;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.renderer.entity.EntityRenderDispatcher;
import net.minecraft.client.renderer.entity.ItemRenderer;
import net.minecraft.client.renderer.item.ItemModelResolver;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.item.ItemStack;

/**
 * FACADE ItemInHandRenderer: keeps the first-person hand item state so the vanilla hooks Tweakeroo's
 * MixinHeldItemRenderer injects into (tick / renderArmWithItem) exist and run. Horizon draws the real
 * held item in its own renderer; this class only maintains the height animation state.
 */
public class ItemInHandRenderer {
    private final Minecraft minecraft;
    private ItemStack mainHandItem = ItemStack.EMPTY;
    private ItemStack offHandItem = ItemStack.EMPTY;
    private float mainHandHeight;
    private float oMainHandHeight;
    private float offHandHeight;
    private float oOffHandHeight;

    public ItemInHandRenderer(Minecraft minecraft, EntityRenderDispatcher entityRenderDispatcher,
                              ItemRenderer itemRenderer, ItemModelResolver itemModelResolver) {
        this.minecraft = minecraft;
    }

    /**
     * Vanilla tick: updates the equip heights. Tweakeroo's MixinHeldItemRenderer redirects the
     * LocalPlayer.getAttackStrengthScale call at this site, so it is kept even in the minimal facade.
     */
    public void tick() {
        this.oMainHandHeight = this.mainHandHeight;
        this.oOffHandHeight = this.offHandHeight;
        LocalPlayer player = this.minecraft != null ? this.minecraft.player : null;
        if (player == null) return;
        ItemStack mainHand = player.getMainHandItem();
        ItemStack offHand = player.getOffhandItem();
        float attackStrength = player.getAttackStrengthScale(1.0F);
        float targetMain = this.mainHandItem == mainHand ? attackStrength * attackStrength * attackStrength : 0.0F;
        float targetOff = this.offHandItem == offHand ? 1.0F : 0.0F;
        this.mainHandHeight += clampHeight(targetMain - this.mainHandHeight);
        this.offHandHeight += clampHeight(targetOff - this.offHandHeight);
        if (this.mainHandHeight < 0.1F) this.mainHandItem = mainHand;
        if (this.offHandHeight < 0.1F) this.offHandItem = offHand;
    }

    private static float clampHeight(float delta) {
        if (delta > 0.4F) return 0.4F;
        if (delta < -0.4F) return -0.4F;
        return delta;
    }

    public void itemUsed(InteractionHand hand) {
        if (hand == InteractionHand.MAIN_HAND) {
            this.mainHandHeight = 0.0F;
        } else {
            this.offHandHeight = 0.0F;
        }
    }

    /** Hand render hook: Tweakeroo's MixinHeldItemRenderer injects at HEAD to skip the off hand. */
    private void renderArmWithItem(AbstractClientPlayer player, float partialTick, float equipProgress,
                                   InteractionHand hand, float swingProgress, ItemStack stack, float equippedProgress,
                                   PoseStack poseStack, MultiBufferSource bufferSource, int packedLight) {
        // Horizon renders the hand in its own pipeline; no facade draw work.
    }
}
