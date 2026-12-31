package net.minecraft.client.model.geom;

import net.minecraft.resources.ResourceLocation;

/** FACADE ModelLayerLocation: identifies one entity model layer (model id + layer name). */
public class ModelLayerLocation {
    private final ResourceLocation model;
    private final String layer;

    public ModelLayerLocation(ResourceLocation model, String layer) {
        this.model = model != null ? model : ResourceLocation.withDefaultNamespace("empty");
        this.layer = layer != null ? layer : "main";
    }

    public ResourceLocation getModel() { return this.model; }
    public String getLayer() { return this.layer; }
}
