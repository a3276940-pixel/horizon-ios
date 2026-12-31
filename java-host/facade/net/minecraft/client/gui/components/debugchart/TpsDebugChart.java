package net.minecraft.client.gui.components.debugchart;

import java.util.function.Supplier;
import net.minecraft.client.gui.Font;
import net.minecraft.util.debugchart.SampleStorage;

/** FACADE TpsDebugChart: minimal tick-time chart used by DebugScreenOverlay.render. */
public class TpsDebugChart extends AbstractDebugChart {
    private final Supplier<Float> msptSupplier;

    public TpsDebugChart(Font font, SampleStorage sampleStorage, Supplier<Float> msptSupplier) {
        super(font, sampleStorage);
        this.msptSupplier = msptSupplier;
    }

    @Override
    protected String toDisplayString(double value) {
        return Double.toString(value);
    }

    @Override
    protected int getSampleHeight(double value) {
        return 0;
    }

    @Override
    protected int getSampleColor(long value) {
        return 0;
    }
}
