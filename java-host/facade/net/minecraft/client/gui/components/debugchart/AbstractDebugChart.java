package net.minecraft.client.gui.components.debugchart;

import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.util.debugchart.SampleStorage;

/** FACADE AbstractDebugChart: minimal debug-chart base; TweakerMore's accessor targets sampleStorage. */
public abstract class AbstractDebugChart {
    protected static final int COLOR_GREY = -2039584;
    protected static final int CHART_HEIGHT = 60;
    protected static final int LINE_WIDTH = 1;
    protected final Font font;
    protected SampleStorage sampleStorage;

    protected AbstractDebugChart(Font font, SampleStorage sampleStorage) {
        this.font = font;
        this.sampleStorage = sampleStorage;
    }

    public int getWidth(int centerX) {
        return 0;
    }

    public int getFullHeight() {
        return CHART_HEIGHT;
    }

    public void drawChart(GuiGraphics guiGraphics, int x, int width) {
        if (guiGraphics == null) return;
        int chartWidth = this.getWidth(x);
        if (chartWidth < 0) {
            return;
        }
    }

    protected abstract String toDisplayString(double value);

    protected abstract int getSampleHeight(double value);

    protected abstract int getSampleColor(long value);
}
