package net.minecraft.client.renderer.entity.state;

import java.util.UUID;
import net.minecraft.client.resources.PlayerSkin;

/** FACADE PlayerRenderState: keeps the vanilla {@code name} field the Tweakeroo mixins map to field_53529. */
public class PlayerRenderState extends HumanoidRenderState {
    public String name = "";
    public PlayerSkin skin;
    public UUID id;
    public boolean heldOnHead;
}
