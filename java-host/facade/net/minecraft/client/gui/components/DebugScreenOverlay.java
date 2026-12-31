package net.minecraft.client.gui.components;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.debugchart.TpsDebugChart;
import net.minecraft.util.debugchart.LocalSampleLogger;

/**
 * FACADE DebugScreenOverlay: Horizon draws its own debug screen (F3), so the facade reports it closed for now.
 * MiniHUD and MaLiLib query {@link #showDebugScreen()} to decide whether to skip their HUD / enable F3 overlays.
 */
public class DebugScreenOverlay {
    private final LocalSampleLogger tickTimeLogger;
    private final TpsDebugChart tpsChart;
    private long updateInfoLeftTimeMs;
    private long updateInfoRightTimeMs;

    public DebugScreenOverlay(Minecraft mc) {
        this.tickTimeLogger = new LocalSampleLogger(240);
        this.tpsChart = new TpsDebugChart(mc != null ? mc.font : null, this.tickTimeLogger, () -> 1.0F);
    }

    /** Tweakeroo/TweakerMore inject into render (at the TpsDebugChart.drawChart call and at RETURN). */
    public void render(GuiGraphics guiGraphics) {
        if (guiGraphics == null) return;
        if (this.tpsChart != null) {
            this.tpsChart.drawChart(guiGraphics, 0, 0);
        }
    }

    /** TweakerMore's f3TextScale mixin targets this method and its GuiGraphics.guiWidth() call. */
    private void renderLines(GuiGraphics guiGraphics, List<String> lines, boolean rightAligned) {
        if (guiGraphics == null) return;
        int width = guiGraphics.guiWidth();
        if (lines == null || lines.isEmpty()) return;
        int y = 2;
        for (String line : lines) {
            if (line != null && width > 0) {
                y += 9;
            }
        }
    }

    /** Litematica's MixinDebugHud injects at RETURN to append its debug lines. */
    protected List<String> getGameInformation() {
        return new ArrayList<>();
    }

    public boolean showDebugScreen() { return false; }
}
