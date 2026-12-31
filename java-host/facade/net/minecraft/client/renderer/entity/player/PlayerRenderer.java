package net.minecraft.client.renderer.entity.player;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.model.PlayerModel;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.entity.EntityRendererProvider;
import net.minecraft.client.renderer.entity.LivingEntityRenderer;
import net.minecraft.client.renderer.entity.state.PlayerRenderState;
import net.minecraft.resources.ResourceLocation;

/** FACADE PlayerRenderer: render-state player renderer; keeps the hand render hooks present. */
public class PlayerRenderer extends LivingEntityRenderer<AbstractClientPlayer, PlayerRenderState, PlayerModel> {
    private static final ResourceLocation DEFAULT_SKIN =
        ResourceLocation.withDefaultNamespace("textures/entity/player/wide/steve.png");

    public PlayerRenderer(EntityRendererProvider.Context context, boolean slim) {
        super(context, new PlayerModel(new ModelPart(), slim), 0.5F);
    }

    @Override
    public PlayerRenderState createRenderState() {
        return new PlayerRenderState();
    }

    @Override
    public void extractRenderState(AbstractClientPlayer player, PlayerRenderState state, float partialTick) {
        super.extractRenderState(player, state, partialTick);
        if (player == null || state == null) return;
        try {
            state.name = player.getScoreboardName();
            state.id = player.getUUID();
        } catch (Throwable ignored) {
            // keep the common living state
        }
    }

    @Override
    public ResourceLocation getTextureLocation(PlayerRenderState state) {
        return DEFAULT_SKIN;
    }

    public void renderRightHand(PoseStack poseStack, MultiBufferSource bufferSource, int packedLight,
                                AbstractClientPlayer player) {
        // Horizon draws the first-person hand natively; the hook exists for mods.
    }

    public void renderLeftHand(PoseStack poseStack, MultiBufferSource bufferSource, int packedLight,
                               AbstractClientPlayer player) {
        // Horizon draws the first-person hand natively; the hook exists for mods.
    }
}
