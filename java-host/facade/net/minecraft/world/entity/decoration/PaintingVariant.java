package net.minecraft.world.entity.decoration;

import java.util.Optional;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;

/** FACADE PaintingVariant: vanilla 1.21.5 data-driven painting variant record. */
public record PaintingVariant(int width, int height, ResourceLocation assetId,
                              Optional<Component> title, Optional<Component> author) {
    public PaintingVariant {
        title = title == null ? Optional.empty() : title;
        author = author == null ? Optional.empty() : author;
    }

    public int area() {
        return this.width * this.height;
    }
}
