package net.minecraft.client.renderer.entity;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.model.geom.ModelLayerLocation;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.ItemInHandRenderer;
import net.minecraft.client.renderer.block.BlockRenderDispatcher;
import net.minecraft.client.renderer.blockentity.BlockEntityRenderDispatcher;
import net.minecraft.client.renderer.texture.TextureManager;
import net.minecraft.client.resources.model.ModelManager;
import net.minecraft.server.packs.resources.ResourceManager;
import net.minecraft.world.entity.Entity;

/** FACADE EntityRendererProvider: creates one entity renderer from the shared renderer Context. */
public interface EntityRendererProvider<T extends Entity> {
    EntityRenderer<T, ?> create(Context context);

    class Context {
        private final EntityRenderDispatcher entityRenderDispatcher;
        private final ItemRenderer itemRenderer;
        private final BlockRenderDispatcher blockRenderDispatcher;
        private final ItemInHandRenderer itemInHandRenderer;
        private final ResourceManager resourceManager;
        private final TextureManager textureManager;
        private final ModelManager modelManager;
        private final Font font;
        private final EntityRenderers entityRenderers;
        private final BlockEntityRenderDispatcher blockEntityRenderDispatcher;

        public Context(EntityRenderDispatcher entityRenderDispatcher, ItemRenderer itemRenderer,
                       BlockRenderDispatcher blockRenderDispatcher, ItemInHandRenderer itemInHandRenderer,
                       ResourceManager resourceManager, TextureManager textureManager, ModelManager modelManager,
                       Font font, EntityRenderers entityRenderers,
                       BlockEntityRenderDispatcher blockEntityRenderDispatcher) {
            this.entityRenderDispatcher = entityRenderDispatcher;
            this.itemRenderer = itemRenderer;
            this.blockRenderDispatcher = blockRenderDispatcher;
            this.itemInHandRenderer = itemInHandRenderer;
            this.resourceManager = resourceManager;
            this.textureManager = textureManager;
            this.modelManager = modelManager;
            this.font = font;
            this.entityRenderers = entityRenderers;
            this.blockEntityRenderDispatcher = blockEntityRenderDispatcher;
        }

        public EntityRenderDispatcher getEntityRenderDispatcher() {
            if (this.entityRenderDispatcher != null) return this.entityRenderDispatcher;
            Minecraft mc = Minecraft.getInstance();
            return mc != null ? mc.getEntityRenderDispatcher() : null;
        }

        public ItemRenderer getItemRenderer() {
            return this.itemRenderer;
        }

        public BlockRenderDispatcher getBlockRenderDispatcher() {
            if (this.blockRenderDispatcher != null) return this.blockRenderDispatcher;
            Minecraft mc = Minecraft.getInstance();
            return mc != null ? mc.getBlockRenderer() : null;
        }

        public ItemInHandRenderer getItemInHandRenderer() {
            if (this.itemInHandRenderer != null) return this.itemInHandRenderer;
            Minecraft mc = Minecraft.getInstance();
            return mc != null && mc.gameRenderer != null ? mc.gameRenderer.itemInHandRenderer : null;
        }

        public ResourceManager getResourceManager() { return this.resourceManager; }
        public TextureManager getTextureManager() {
            if (this.textureManager != null) return this.textureManager;
            Minecraft mc = Minecraft.getInstance();
            return mc != null ? mc.getTextureManager() : null;
        }
        public ModelManager getModelManager() {
            if (this.modelManager != null) return this.modelManager;
            Minecraft mc = Minecraft.getInstance();
            return mc != null ? mc.getModelManager() : null;
        }
        public Font getFont() {
            if (this.font != null) return this.font;
            Minecraft mc = Minecraft.getInstance();
            return mc != null ? mc.font : null;
        }
        public EntityRenderers getEntityRenderers() { return this.entityRenderers; }
        public BlockEntityRenderDispatcher getBlockEntityRenderDispatcher() {
            if (this.blockEntityRenderDispatcher != null) return this.blockEntityRenderDispatcher;
            Minecraft mc = Minecraft.getInstance();
            return mc != null ? mc.getBlockEntityRenderDispatcher() : null;
        }

        public ModelPart bakeLayer(ModelLayerLocation location) {
            return new ModelPart();
        }
    }
}
