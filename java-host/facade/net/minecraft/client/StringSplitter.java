package net.minecraft.client;

import net.minecraft.network.chat.Style;

/**
 * FACADE StringSplitter: the object behind {@code Font.getSplitter()}. TweakerMore reads
 * {@code widthProvider} through its mixin accessor (targeting this vanilla class) and measures
 * glyph widths with it; {@code Font} builds one around its own glyph width provider.
 */
public class StringSplitter {
    final WidthProvider widthProvider;

    public StringSplitter(WidthProvider widthProvider) {
        this.widthProvider = widthProvider;
    }

    public interface WidthProvider {
        float getWidth(int codepoint, Style style);
    }
}
