package net.minecraft.client.gui;

import com.mojang.blaze3d.vertex.PoseStack;
import dev.horizon.facade.DrawList;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.network.chat.Component;
import net.minecraft.util.FormattedCharSequence;
import net.minecraft.world.item.ItemStack;
import org.joml.Matrix4f;
import org.joml.Vector3f;

/** FACADE GuiGraphics: a recorder. Every draw goes into DrawList with the current pose applied. */
public class GuiGraphics {
    private final Minecraft minecraft;
    private final PoseStack pose;
    private final MultiBufferSource.BufferSource bufferSource;

    public GuiGraphics(Minecraft mc, MultiBufferSource.BufferSource bs) {
        this.minecraft = mc; this.bufferSource = bs; this.pose = new PoseStack();
    }

    public PoseStack pose() { return this.pose; }
    public int guiWidth() { return this.minecraft.getWindow().getGuiScaledWidth(); }
    public int guiHeight() { return this.minecraft.getWindow().getGuiScaledHeight(); }
    public void flush() {}

    private float[] xf(float x, float y) {
        Matrix4f m = this.pose.last().pose();
        Vector3f v = m.transformPosition(new Vector3f(x, y, 0));
        return new float[]{v.x, v.y};
    }
    private int text(String s, int x, int y, int color, boolean shadow) {
        float[] p = xf(x, y);
        DrawList.text(s, p[0], p[1], color, shadow);
        return x + DrawList.width(s) + (shadow ? 1 : 0);
    }

    public int drawString(Font f, String s, int x, int y, int color) { return this.drawString(f, s, x, y, color, true); }
    public int drawString(Font f, String s, int x, int y, int color, boolean shadow) { return s == null ? 0 : text(s, x, y, color, shadow); }
    public int drawString(Font f, Component c, int x, int y, int color) { return this.drawString(f, c, x, y, color, true); }
    public int drawString(Font f, Component c, int x, int y, int color, boolean shadow) { return text(c.getString(), x, y, color, shadow); }
    public int drawString(Font f, FormattedCharSequence s, int x, int y, int color, boolean shadow) {
        StringBuilder sb = new StringBuilder();
        s.accept((i, style, cp) -> { sb.appendCodePoint(cp); return true; });
        return text(sb.toString(), x, y, color, shadow);
    }
    public void drawCenteredString(Font f, String s, int x, int y, int color) { this.drawString(f, s, x - DrawList.width(s) / 2, y, color); }
    public void drawCenteredString(Font f, Component c, int x, int y, int color) { String s = c.getString(); this.drawString(f, s, x - DrawList.width(s) / 2, y, color); }

    public void fill(int x1, int y1, int x2, int y2, int color) {
        float[] a = xf(x1, y1), b = xf(x2, y2);
        DrawList.fill(a[0], a[1], b[0], b[1], color);
    }
    public void renderItem(ItemStack stack, int x, int y) { if (stack.isEmpty()) return; float[] p = xf(x, y); DrawList.item(p[0], p[1], stack.getItem().horizonIndex, stack.getCount()); }
    public void renderItemDecorations(Font f, ItemStack stack, int x, int y) {}
}
