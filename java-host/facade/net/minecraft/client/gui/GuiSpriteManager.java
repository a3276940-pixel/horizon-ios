package net.minecraft.client.gui;

import java.util.Set;
import net.minecraft.client.renderer.texture.TextureAtlas;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.client.resources.TextureAtlasHolder;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.packs.metadata.MetadataSectionType;

/**
 * FACADE GuiSpriteManager: resolves GUI sprite ids (such as {@code minecraft:widget/button}) through the
 * facade GUI atlas into Horizon's shared sprite table. Missing ids fall back to the white placeholder.
 */
public class GuiSpriteManager extends TextureAtlasHolder {
    public static final ResourceLocation GUI_ATLAS = ResourceLocation.withDefaultNamespace("textures/atlas/gui.png");
    private final TextureAtlas atlas = new TextureAtlas(GUI_ATLAS);

    public GuiSpriteManager() {
        super(null, GUI_ATLAS, ResourceLocation.withDefaultNamespace("atlases/gui.json"), Set.<MetadataSectionType<?>>of());
    }

    public TextureAtlasSprite getSprite(ResourceLocation id) {
        return this.atlas.getSprite(id);
    }
}
