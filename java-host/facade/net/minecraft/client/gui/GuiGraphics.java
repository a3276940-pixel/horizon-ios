package net.minecraft.client.gui;

import com.mojang.blaze3d.vertex.PoseStack;
import dev.horizon.facade.DrawList;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.function.Function;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipPositioner;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.RenderType;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FormattedText;
import net.minecraft.network.chat.HoverEvent;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.FormattedCharSequence;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;
import org.joml.Matrix4f;
import org.joml.Vector2i;
import org.joml.Vector2ic;
import org.joml.Vector3f;

/** FACADE GuiGraphics: a recorder. Every draw goes into DrawList with the current pose applied. */
public class GuiGraphics {
    private final Minecraft minecraft;
    private final PoseStack pose;
    private final MultiBufferSource.BufferSource bufferSource;

    public GuiGraphics(Minecraft mc, MultiBufferSource.BufferSource bs) {
        this.minecraft = mc;
        this.bufferSource = bs != null ? bs : MultiBufferSource.immediate(null);
        this.pose = new PoseStack();
    }

    public PoseStack pose() { return this.pose; }
    public int guiWidth() { return this.minecraft.getWindow().getGuiScaledWidth(); }
    public int guiHeight() { return this.minecraft.getWindow().getGuiScaledHeight(); }
    public void flush() { this.bufferSource.endBatch(); }

    /** Vanilla's special renderer hook (GUI overlays, item models with custom buffers): runs with this screen's buffer source. */
    public void drawSpecial(java.util.function.Consumer<MultiBufferSource> consumer) {
        if (consumer != null) consumer.accept(this.bufferSource);
        this.bufferSource.endBatch();
    }

    private float[] xf(float x, float y) {
        Matrix4f m = this.pose.last().pose();
        Vector3f v = m.transformPosition(new Vector3f(x, y, 0));
        return new float[]{v.x, v.y};
    }
    private int text(String s, int x, int y, int color, boolean shadow) {
        if (s == null) return x;
        float[] p = xf(x, y);
        DrawList.text(s, p[0], p[1], color, shadow);
        return x + DrawList.width(s) + (shadow ? 1 : 0);
    }
    /** Flattens a formatted line to its legacy-code string (the facade font draws section codes). */
    private static String sequenceToString(FormattedCharSequence sequence) {
        if (sequence == null) return null;
        StringBuilder sb = new StringBuilder();
        sequence.accept((index, style, codepoint) -> {
            if (codepoint >= 0 && codepoint <= Character.MAX_CODE_POINT) sb.appendCodePoint(codepoint);
            return true;
        });
        return sb.toString();
    }

    public int drawString(Font f, String s, int x, int y, int color) { return this.drawString(f, s, x, y, color, true); }
    public int drawString(Font f, String s, int x, int y, int color, boolean shadow) { return s == null ? 0 : text(s, x, y, color, shadow); }
    public int drawString(Font f, Component c, int x, int y, int color) { return this.drawString(f, c, x, y, color, true); }
    public int drawString(Font f, Component c, int x, int y, int color, boolean shadow) {
        if (c == null) return 0;
        FormattedCharSequence sequence = c.getVisualOrderText();
        if (sequence == null) {
            String s = c.getString();
            return s == null ? 0 : this.drawString(f, s, x, y, color, shadow);
        }
        return this.drawString(f, sequence, x, y, color, shadow);
    }
    public int drawString(Font f, FormattedCharSequence s, int x, int y, int color) { return this.drawString(f, s, x, y, color, true); }
    public int drawString(Font f, FormattedCharSequence s, int x, int y, int color, boolean shadow) {
        if (s == null) return 0;
        if (f == null) {
            String plain = sequenceToString(s);
            return plain == null ? 0 : text(plain, x, y, color, shadow);
        }
        float[] p = xf(x, y);
        f.drawInBatch(s, p[0], p[1], color, shadow, null, this.bufferSource, Font.DisplayMode.NORMAL, 0, 0xF000F0);
        return x + f.width(s) + (shadow ? 1 : 0);
    }
    /** Draws a component with a translucent backdrop behind it, returning the string advance like drawString. */
    public int drawStringWithBackdrop(Font f, Component c, int x, int y, int width, int color) {
        if (c == null) return 0;
        int actual = f != null ? f.width(c) : DrawList.width(c.getString());
        int boxWidth = width > 0 ? Math.max(width, actual) : actual;
        this.fill(x - 2, y - 2, x + boxWidth + 2, y + 10, 0x80000000);
        return this.drawString(f, c, x, y, color, true);
    }
    public void drawCenteredString(Font f, String s, int x, int y, int color) {
        if (s == null) return;
        this.drawString(f, s, x - DrawList.width(s) / 2, y, color);
    }
    public void drawCenteredString(Font f, Component c, int x, int y, int color) {
        if (c == null) return;
        int width = f != null ? f.width(c) : DrawList.width(c.getString());
        this.drawString(f, c, x - width / 2, y, color);
    }
    public void drawCenteredString(Font f, FormattedCharSequence s, int x, int y, int color) {
        if (s == null) return;
        int width = f != null ? f.width(s) : DrawList.width(sequenceToString(s));
        this.drawString(f, s, x - width / 2, y, color);
    }

    public void fill(int x1, int y1, int x2, int y2, int color) {
        float[] a = xf(x1, y1), b = xf(x2, y2);
        DrawList.fill(a[0], a[1], b[0], b[1], color);
    }
    public void fill(RenderType renderType, int x1, int y1, int x2, int y2, int color) {
        this.fill(x1, y1, x2, y2, color);
    }
    public void fill(int x1, int y1, int x2, int y2, int z, int color) {
        this.fill(x1, y1, x2, y2, color);
    }
    public void fill(RenderType renderType, int x1, int y1, int x2, int y2, int z, int color) {
        this.fill(x1, y1, x2, y2, color);
    }
    public void fillGradient(int x1, int y1, int x2, int y2, int top, int bottom) {
        float[] a = xf(x1, y1), b = xf(x2, y2);
        DrawList.gradient(a[0], a[1], b[0], b[1], top, bottom);
    }
    public void fillGradient(float x1, float y1, float x2, float y2, int top, int bottom) {
        float[] a = xf(x1, y1), b = xf(x2, y2);
        DrawList.gradient(a[0], a[1], b[0], b[1], top, bottom);
    }
    /** The facade draws in call order: the z-level and RenderType only pick a depth/layer in vanilla. */
    public void fillGradient(int x1, int y1, int x2, int y2, int z, int top, int bottom) {
        this.fillGradient(x1, y1, x2, y2, top, bottom);
    }
    public void fillGradient(float x1, float y1, float x2, float y2, int z, int top, int bottom) {
        this.fillGradient(x1, y1, x2, y2, top, bottom);
    }
    public void fillGradient(RenderType renderType, int x1, int y1, int x2, int y2, int top, int bottom, int z) {
        this.fillGradient(x1, y1, x2, y2, top, bottom);
    }
    public void fillGradient(RenderType renderType, float x1, float y1, float x2, float y2, int top, int bottom, int z) {
        this.fillGradient(x1, y1, x2, y2, top, bottom);
    }
    public void hLine(int x1, int x2, int y, int color) { this.fill(x1, y, x2 + 1, y + 1, color); }
    public void vLine(int x, int y1, int y2, int color) { this.fill(x, y1, x + 1, y2 + 1, color); }
    public void renderOutline(int x, int y, int w, int h, int color) {
        this.fill(x, y, x + w, y + 1, color);
        this.fill(x, y + h - 1, x + w, y + h, color);
        this.fill(x, y + 1, x + 1, y + h - 1, color);
        this.fill(x + w - 1, y + 1, x + w, y + h - 1, color);
    }
    public void renderItem(ItemStack stack, int x, int y) { if (stack == null || stack.isEmpty()) return; float[] p = xf(x, y); DrawList.item(p[0], p[1], stack.getItem().horizonIndex, stack.getCount()); }
    public void renderItem(ItemStack stack, int x, int y, int seed) {
        if (stack == null || stack.isEmpty()) return;
        this.pose.pushPose();
        this.renderItem(stack, x, y);
        this.pose.popPose();
    }
    public void renderItem(ItemStack stack, int x, int y, int seed, int guiOffset) {
        if (stack == null || stack.isEmpty()) return;
        this.pose.pushPose();
        this.renderItem(stack, x, y);
        this.pose.popPose();
    }
    public void renderItem(LivingEntity entity, ItemStack stack, int x, int y, int seed) {
        if (stack == null || stack.isEmpty()) return;
        this.pose.pushPose();
        this.renderItem(stack, x, y);
        this.pose.popPose();
    }
    public void renderItem(LivingEntity entity, Level level, ItemStack stack, int x, int y, int seed, int guiOffset) {
        if (stack == null || stack.isEmpty()) return;
        this.pose.pushPose();
        this.renderItem(stack, x, y);
        this.pose.popPose();
    }
    public void renderFakeItem(ItemStack stack, int x, int y) { this.renderItem(stack, x, y); }
    public void renderFakeItem(ItemStack stack, int x, int y, int seed) {
        if (stack == null || stack.isEmpty()) return;
        this.pose.pushPose();
        this.renderItem(stack, x, y);
        this.pose.popPose();
    }
    public void renderItemDecorations(Font f, ItemStack stack, int x, int y) { this.renderItemDecorations(f, stack, x, y, null); }
    public void renderItemDecorations(Font f, ItemStack stack, int x, int y, String text) {
        if (stack == null || stack.isEmpty()) return;
        this.pose.pushPose();
        this.renderItemBar(stack, x, y);
        this.renderItemCount(f, stack, x, y, text);
        this.renderItemCooldown(stack, x, y);
        this.pose.popPose();
    }
    /** Durability bar: dark backing bar and the coloured fill bar (vanilla renderItemBar). */
    private void renderItemBar(ItemStack stack, int x, int y) {
        if (stack == null || !stack.isBarVisible()) return;
        int left = x + 2;
        int top = y + 13;
        this.fill(RenderType.gui(), left, top, left + 13, top + 2, 200, 0xFF000000);
        this.fill(RenderType.gui(), left, top, left + stack.getBarWidth(), top + 1, 200, 0xFF000000 | (stack.getBarColor() & 0xFFFFFF));
    }
    /** Item cooldown sweep (vanilla renderItemCooldown): a translucent grey bar from the top down. */
    private void renderItemCooldown(ItemStack stack, int x, int y) {
        LocalPlayer p = this.minecraft != null ? this.minecraft.player : null;
        if (p == null) return;
        float partial = this.minecraft.getDeltaTracker() != null ? this.minecraft.getDeltaTracker().getGameTimeDeltaPartialTick(true) : 1.0F;
        float percent = p.getCooldowns() != null ? p.getCooldowns().getCooldownPercent(stack, partial) : 0.0F;
        if (!(percent > 0.0F)) return;
        int top = y + net.minecraft.util.Mth.floor(16.0F * (1.0F - percent));
        int bottom = top + net.minecraft.util.Mth.ceil(16.0F * percent);
        this.fill(RenderType.gui(), x, top, x + 16, bottom, 200, 0x7FFFFFFF);
    }
    private void renderItemCount(Font f, ItemStack stack, int x, int y, String text) {
        if (text == null && stack.getCount() == 1) return;
        String s = text != null ? text : String.valueOf(stack.getCount());
        int w = DrawList.width(s);
        this.drawString(f, s, x + 19 - 2 - w, y + 6 + 3, 0xFFFFFF, true);
    }

    /** A sprite id after the pose: rotated poses are approximated by their axis-aligned bounds, like fill. */
    private void sprite(String id, int x, int y, int w, int h, int color) {
        if (id == null || id.isEmpty() || w == 0 || h == 0) return;
        float[] a = xf(x, y), b = xf(x + w, y + h);
        DrawList.sprite(Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.abs(b[0] - a[0]), Math.abs(b[1] - a[1]), color, id);
    }
    private void texture(ResourceLocation texture, int x, int y, int w, int h, float u, float v, int srcW, int srcH, int texW, int texH, int color) {
        if (texture == null || w == 0 || h == 0 || srcW == 0 || srcH == 0 || texW == 0 || texH == 0) return;
        float[] a = xf(x, y), b = xf(x + w, y + h);
        DrawList.texture(Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.abs(b[0] - a[0]), Math.abs(b[1] - a[1]), u, v, srcW, srcH, texW, texH, color, texture.toString());
    }
    /** A TextureAtlasSprite's resource id; facade sprites carry no contents yet, so none is drawn. */
    private static String spriteId(TextureAtlasSprite sprite) {
        if (sprite == null) return null;
        try {
            var contents = sprite.contents();
            if (contents == null) return null;
            ResourceLocation id = contents.name();
            return id == null ? null : id.toString();
        } catch (RuntimeException e) {
            return null;
        }
    }

    public void blitSprite(Function<ResourceLocation, RenderType> layers, ResourceLocation sprite, int x, int y, int w, int h) {
        this.blitSprite(layers, sprite, x, y, w, h, -1);
    }
    public void blitSprite(Function<ResourceLocation, RenderType> layers, ResourceLocation sprite, int x, int y, int w, int h, int color) {
        if (sprite != null) this.sprite(sprite.toString(), x, y, w, h, color);
    }
    /** Source-region overload: draws the textureX, textureY, w x h texel region of a textureWidth x textureHeight sprite. */
    public void blitSprite(Function<ResourceLocation, RenderType> layers, ResourceLocation sprite, int textureWidth, int textureHeight, int textureX, int textureY, int x, int y, int w, int h) {
        if (sprite == null || textureWidth <= 0 || textureHeight <= 0 || w <= 0 || h <= 0) return;
        float[] a = xf(x, y), b = xf(x + w, y + h);
        DrawList.spriteRegion(Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.abs(b[0] - a[0]), Math.abs(b[1] - a[1]),
            textureX, textureY, w, h, textureWidth, textureHeight, -1, sprite.toString());
    }
    public void blitSprite(Function<ResourceLocation, RenderType> layers, TextureAtlasSprite sprite, int x, int y, int w, int h) {
        this.blitSprite(layers, sprite, x, y, w, h, -1);
    }
    public void blitSprite(Function<ResourceLocation, RenderType> layers, TextureAtlasSprite sprite, int x, int y, int w, int h, int color) {
        String id = spriteId(sprite);
        if (id != null) this.sprite(id, x, y, w, h, color);
    }

    public void blit(Function<ResourceLocation, RenderType> layers, ResourceLocation texture, int x, int y, float u, float v, int uWidth, int vHeight, int textureWidth, int textureHeight) {
        this.blit(layers, texture, x, y, u, v, uWidth, vHeight, textureWidth, textureHeight, -1);
    }
    public void blit(Function<ResourceLocation, RenderType> layers, ResourceLocation texture, int x, int y, float u, float v, int uWidth, int vHeight, int textureWidth, int textureHeight, int color) {
        this.texture(texture, x, y, uWidth, vHeight, u, v, uWidth, vHeight, textureWidth, textureHeight, color);
    }
    public void blit(Function<ResourceLocation, RenderType> layers, ResourceLocation texture, int x, int y, float u, float v, int uWidth, int vHeight, int width, int height, int textureWidth, int textureHeight) {
        this.blit(layers, texture, x, y, u, v, uWidth, vHeight, width, height, textureWidth, textureHeight, -1);
    }
    public void blit(Function<ResourceLocation, RenderType> layers, ResourceLocation texture, int x, int y, float u, float v, int uWidth, int vHeight, int width, int height, int textureWidth, int textureHeight, int color) {
        this.texture(texture, x, y, width, height, u, v, uWidth, vHeight, textureWidth, textureHeight, color);
    }

    public void renderTooltip(Font f, ItemStack stack, int x, int y) {
        if (stack != null && !stack.isEmpty()) this.renderTooltip(f, List.of(stack.getHoverName()), Optional.empty(), x, y, null);
    }
    public void renderTooltip(Font f, Component text, int x, int y) {
        if (text != null) this.renderTooltip(f, List.of(text), Optional.empty(), x, y, null);
    }
    public void renderTooltip(Font f, Component text, int x, int y, ResourceLocation style) {
        if (text != null) this.renderTooltip(f, List.of(text), Optional.empty(), x, y, style);
    }
    public void renderTooltip(Font f, List<?> lines, Optional<?> icon, int x, int y) {
        this.renderTooltip(f, lines, icon, x, y, null);
    }
    public void renderTooltip(Font f, List<?> lines, int x, int y) {
        this.renderTooltip(f, lines, Optional.empty(), x, y, null);
    }
    public void renderTooltip(Font f, List<?> lines, int x, int y, ResourceLocation style) {
        this.renderTooltip(f, lines, Optional.empty(), x, y, style);
    }
    public void renderTooltip(Font f, List<?> lines, ClientTooltipPositioner positioner, int x, int y) {
        if (lines == null || lines.isEmpty()) return;
        this.renderTooltipInternal(f, lines, x, y, positioner, null);
    }
    public void renderComponentTooltip(Font f, List<?> lines, int x, int y) {
        this.renderComponentTooltip(f, lines, x, y, null);
    }
    public void renderComponentTooltip(Font f, List<?> lines, int x, int y, ResourceLocation style) {
        if (lines == null || lines.isEmpty()) return;
        this.renderTooltipInternal(f, lines, x, y, null, style);
    }
    /**
     * Mixin hook target for MaLiLib's tooltip colour fix (it injects around ClientTooltipPositioner.positionTooltip
     * and PoseStack.popPose) and Tweakeroo/TweakerMore tooltip mixins (TweakerMore modifies a variable at HEAD).
     * The lines may hold FormattedCharSequence, Component/FormattedText or String; each becomes one text line.
     * Background and border use fill (0xF0100010 background, 0x505000FF border) since the sprite background
     * (TooltipRenderUtil) is not available in the facade; the style parameter is kept for the vanilla signature.
     */
    private void renderTooltipInternal(Font f, List<?> lines, int x, int y, ClientTooltipPositioner positioner, ResourceLocation style) {
        this.pose.pushPose();
        String[] texts = tooltipLines(lines);
        if (texts.length > 0) {
            int lineH = f != null && f.lineHeight > 0 ? f.lineHeight : 9;
            int w = 0;
            for (String s : texts) w = Math.max(w, DrawList.width(s));
            int h = texts.length * lineH + (texts.length > 1 ? 2 : 0);
            int px, py;
            boolean cancelled = false;
            ClientTooltipPositioner pos = positioner != null ? positioner : HORIZON_DEFAULT_POSITIONER;
            Vector2ic at = pos.positionTooltip(this.guiWidth(), this.guiHeight(), x, y, w, h);
            if (at == null) {
                px = x + 12;
                py = y - 12;
                int screenW = this.guiWidth(), screenH = this.guiHeight();
                if (px + w + 8 > screenW) px = Math.max(4, screenW - w - 8);
                if (px < 4) px = 4;
                if (py < 4) py = 4;
                if (py + h + 8 > screenH) py = Math.max(4, screenH - h - 8);
            } else if (at.x() == Integer.MIN_VALUE && at.y() == Integer.MIN_VALUE) {
                px = x;
                py = y;
                cancelled = true;
            } else {
                px = at.x();
                py = at.y();
            }
            if (!cancelled) {
                int left = px - 4, top = py - 4, right = px + w + 4, bottom = py + h + 4;
                this.fill(left, top, right, bottom, 0x505000FF);
                this.fill(left + 1, top + 1, right - 1, bottom - 1, 0xF0100010);
                int ty = py;
                for (int i = 0; i < texts.length; i++) {
                    String s = texts[i];
                    if (!s.isEmpty()) this.drawString(f, s, px, ty, 0xFFFFFF, true);
                    ty += lineH;
                    if (i == 0 && texts.length > 1) ty += 2;
                }
            }
        }
        this.pose.popPose();
    }
    private static String[] tooltipLines(List<?> lines) {
        if (lines == null || lines.isEmpty()) return new String[0];
        ArrayList<String> out = new ArrayList<>(lines.size());
        for (Object line : lines) {
            String s = tooltipText(line);
            if (s != null) out.add(s);
        }
        return out.toArray(new String[0]);
    }
    private static String tooltipText(Object line) {
        if (line == null) return null;
        if (line instanceof FormattedCharSequence seq) return sequenceToString(seq);
        if (line instanceof FormattedText text) return text.getString();
        if (line instanceof String s) return s;
        return null;
    }
    public void renderComponentHoverEffect(Font f, Style style, int x, int y) {
        HoverEvent hover = style != null ? style.getHoverEvent() : null;
        int tx = Math.max(x, 0);
        if (hover instanceof HoverEvent.ShowText showText) {
            Component text = showText.value();
            if (text != null) this.renderTooltip(f, text, tx, y);
        } else if (hover instanceof HoverEvent.ShowItem showItem) {
            ItemStack stack = showItem.item();
            if (stack != null && !stack.isEmpty()) this.renderTooltip(f, stack, tx, y);
        }
    }
    public void renderTooltip(Font f, List<?> lines, Optional<?> icon, int x, int y, ResourceLocation style) {
        if (lines == null || lines.isEmpty()) return;
        this.renderTooltipInternal(f, lines, x, y, null, style);
    }

    private static final ClientTooltipPositioner HORIZON_DEFAULT_POSITIONER = new HorizonDefaultTooltipPositioner();

    /** Default tooltip positioner (vanilla's DefaultTooltipPositioner): public nested helper so the remapped
     * GuiGraphics class can instantiate it across packages. */
    public static final class HorizonDefaultTooltipPositioner implements ClientTooltipPositioner {
        public HorizonDefaultTooltipPositioner() {}
        @Override public Vector2ic positionTooltip(int screenWidth, int screenHeight, int mouseX, int mouseY, int tooltipWidth, int tooltipHeight) {
            int x = mouseX + 12;
            int y = mouseY - 12;
            if (x + tooltipWidth + 8 > screenWidth) x = Math.max(4, screenWidth - tooltipWidth - 8);
            if (x < 4) x = 4;
            if (y < 4) y = 4;
            if (y + tooltipHeight + 8 > screenHeight) y = Math.max(4, screenHeight - tooltipHeight - 8);
            return new Vector2i(x, y);
        }
    }
}
