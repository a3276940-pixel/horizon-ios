package net.minecraft.client.gui;

import dev.horizon.facade.DrawList;
import java.util.function.Function;
import net.minecraft.client.gui.font.FontSet;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.network.chat.FormattedText;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.FormattedCharSequence;
import org.joml.Matrix4f;
import org.joml.Vector3f;

/** FACADE Font: metrics from Horizon's font, drawing recorded into DrawList. */
public class Font {
    public final int lineHeight = 9;

    public Font(Function<ResourceLocation, FontSet> fonts, boolean filterFishyGlyphs) {}

    public int width(String s) { return DrawList.width(s); }
    public int width(FormattedText t) { return DrawList.width(t.getString()); }
    public int width(FormattedCharSequence s) {
        StringBuilder sb = new StringBuilder();
        s.accept((i, style, cp) -> { sb.appendCodePoint(cp); return true; });
        return DrawList.width(sb.toString());
    }

    public int drawInBatch(String s, float x, float y, int color, boolean shadow, Matrix4f m, MultiBufferSource buffers, Font.DisplayMode mode, int bg, int light) {
        Vector3f v = m.transformPosition(new Vector3f(x, y, 0));
        DrawList.text(s, v.x, v.y, color, shadow);
        return (int) x + DrawList.width(s) + (shadow ? 1 : 0);
    }

    public enum DisplayMode { NORMAL, SEE_THROUGH, POLYGON_OFFSET }
}
