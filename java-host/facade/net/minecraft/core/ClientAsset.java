package net.minecraft.core;

import net.minecraft.resources.ResourceLocation;

/**
 * FACADE ClientAsset: a data-driven asset id plus its resolved texture path.
 * The single-argument constructor derives {@code textures/<path>.png} from the asset id.
 */
public record ClientAsset(ResourceLocation id, ResourceLocation texturePath) {
    public ClientAsset(ResourceLocation id) {
        this(id, id == null ? null : id.withPath(ClientAsset::texturePathFor));
    }

    private static String texturePathFor(String path) {
        if (path == null) return null;
        if (path.startsWith("textures/")) {
            return path.endsWith(".png") ? path : path + ".png";
        }
        return "textures/" + path + ".png";
    }
}
