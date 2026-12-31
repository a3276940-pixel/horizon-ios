package net.minecraft.client.model;

import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.entity.state.PlayerRenderState;

/** FACADE PlayerModel: minimal player model skeleton. */
public class PlayerModel extends HumanoidModel<PlayerRenderState> {
    public final boolean slim;

    public PlayerModel(ModelPart root, boolean slim) {
        super(root);
        this.slim = slim;
    }

    public PlayerModel(ModelPart root) {
        this(root, false);
    }
}
