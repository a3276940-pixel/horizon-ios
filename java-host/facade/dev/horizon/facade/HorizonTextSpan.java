package dev.horizon.facade;

/** One styled span gathered from a formatted line (shared by the world and HUD styled run builders). */
public final class HorizonTextSpan {
    public final String text;
    public final int styleFlags;
    public final int rgb;
    public final int shadowArgb;

    public HorizonTextSpan(String text, int styleFlags, int rgb, int shadowArgb) {
        this.text = text;
        this.styleFlags = styleFlags;
        this.rgb = rgb;
        this.shadowArgb = shadowArgb;
    }
}
