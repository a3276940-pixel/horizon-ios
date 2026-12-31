package net.minecraft.client.renderer;

import net.minecraft.core.SectionPos;

/**
 * FACADE ViewArea (Yarn: BuiltChunkStorage): owns the camera section bookkeeping. Tweakeroo's
 * MixinWorldRenderer injects into LevelRenderer.setupRender right after ViewArea.repositionCamera,
 * so the method exists and stores the camera section without touching chunk storage.
 */
public class ViewArea {
    private SectionPos cameraSectionPos;

    public ViewArea() {}

    public void repositionCamera(SectionPos sectionPos) {
        this.cameraSectionPos = sectionPos;
    }

    public SectionPos getCameraSectionPos() {
        return this.cameraSectionPos;
    }
}
