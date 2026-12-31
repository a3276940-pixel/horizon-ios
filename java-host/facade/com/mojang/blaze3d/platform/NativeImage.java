package com.mojang.blaze3d.platform;

import java.awt.image.BufferedImage;
import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.function.IntUnaryOperator;
import javax.imageio.ImageIO;

/**
 * FACADE NativeImage: a heap int[] of 0xAARRGGBB pixels instead of native memory. Mods read and write PNGs
 * through it (MaLiLib/MiniHUD/Litematica); the PNG codec is javax.imageio, no LWJGL.
 *
 * <p>Pixel conventions follow vanilla 1.21.5: {@code getPixel}/{@code setPixel}/{@code makePixelArray} are ARGB
 * (0xAARRGGBB), the {@code ...ABGR} variants swap red and blue, as the native little-endian layout does.
 */
public class NativeImage implements AutoCloseable {
    /** Kept for the shape of the vanilla API (RecEncoder names it); Horizon pixels are always ARGB. */
    public enum Format {
        RGBA, RGB, LUMINANCE_ALPHA, LUMINANCE
    }

    private int[] argbPixels;
    private int width;
    private int height;
    private Format format = Format.RGBA;

    public NativeImage(int width, int height, boolean clear) {
        this.width = Math.max(0, width);
        this.height = Math.max(0, height);
        this.argbPixels = new int[this.width * this.height];
        this.format = Format.RGBA;
    }

    public NativeImage(Format format, int width, int height, boolean clear) {
        this(width, height, clear);
        this.format = format != null ? format : Format.RGBA;
    }

    public int getWidth() { return this.width; }
    public int getHeight() { return this.height; }
    public Format format() { return this.format != null ? this.format : Format.RGBA; }

    /** No native memory: the pixels stay usable after close (mods close an image they still hold a reference to). */
    @Override public void close() {}

    private boolean isOutsideBounds(int x, int y) {
        return x < 0 || y < 0 || x >= this.width || y >= this.height;
    }

    /** The pixel at (x, y) as 0xAARRGGBB, or 0 outside the image. */
    public int getPixel(int x, int y) {
        if (this.isOutsideBounds(x, y)) return 0;
        return this.argbPixels[y * this.width + x];
    }

    /** The pixel at (x, y) as 0xAABBGGRR (red and blue swapped), or 0 outside the image. */
    public int getPixelABGR(int x, int y) {
        return swapRedBlue(this.getPixel(x, y));
    }

    public void setPixel(int x, int y, int argb) {
        if (this.isOutsideBounds(x, y)) return;
        this.argbPixels[y * this.width + x] = argb;
    }

    public void setPixelABGR(int x, int y, int abgr) {
        this.setPixel(x, y, swapRedBlue(abgr));
    }

    private static int swapRedBlue(int c) {
        return ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >>> 16) & 0xFF) | (c & 0xFF000000);
    }

    /** A copy of the pixels as 0xAARRGGBB. */
    public int[] getPixels() {
        return this.argbPixels.clone();
    }

    /** A copy of the pixels as 0xAABBGGRR. */
    public int[] getPixelsABGR() {
        int[] out = new int[this.argbPixels.length];
        for (int i = 0; i < out.length; i++) out[i] = swapRedBlue(this.argbPixels[i]);
        return out;
    }

    public int[] makePixelArray() {
        return this.argbPixels.clone();
    }

    public NativeImage mappedCopy(IntUnaryOperator op) {
        NativeImage out = new NativeImage(this.width, this.height, true);
        if (op != null) {
            for (int i = 0; i < out.argbPixels.length; i++) out.argbPixels[i] = op.applyAsInt(this.argbPixels[i]);
        }
        return out;
    }

    public void fillRect(int x, int y, int width, int height, int argb) {
        int x0 = Math.max(0, x), y0 = Math.max(0, y);
        int x1 = Math.min(this.width, x + width), y1 = Math.min(this.height, y + height);
        for (int py = y0; py < y1; py++) {
            int row = py * this.width;
            for (int px = x0; px < x1; px++) this.argbPixels[row + px] = argb;
        }
    }

    public void copyFrom(NativeImage other) {
        if (other == null) return;
        int w = Math.min(this.width, other.width), h = Math.min(this.height, other.height);
        for (int y = 0; y < h; y++) System.arraycopy(other.argbPixels, y * other.width, this.argbPixels, y * this.width, w);
    }

    /** Nearest-neighbour stretch of the sub-rectangle (x, y, width, height) onto the whole of {@code dest}. */
    public void resizeSubRectTo(int x, int y, int width, int height, NativeImage dest) {
        if (dest == null || width <= 0 || height <= 0 || dest.width <= 0 || dest.height <= 0) return;
        for (int dy = 0; dy < dest.height; dy++) {
            int sy = y + (int) ((float) dy * height / dest.height);
            for (int dx = 0; dx < dest.width; dx++) {
                int sx = x + (int) ((float) dx * width / dest.width);
                dest.setPixel(dx, dy, this.getPixel(sx, sy));
            }
        }
    }

    public void writeToFile(Path path) throws IOException {
        if (path == null) throw new IOException("null path");
        if (this.width <= 0 || this.height <= 0) return;
        BufferedImage out = new BufferedImage(this.width, this.height, BufferedImage.TYPE_INT_ARGB);
        out.setRGB(0, 0, this.width, this.height, this.argbPixels, 0, this.width);
        Path parent = path.getParent();
        if (parent != null) {
            try { Files.createDirectories(parent); } catch (Throwable ignored) {}
        }
        File file = path.toFile();
        if (!ImageIO.write(out, "png", file)) throw new IOException("no PNG writer for " + path);
    }

    public void writeToFile(File file) throws IOException {
        if (file == null) throw new IOException("null file");
        this.writeToFile(file.toPath());
    }

    public static NativeImage read(InputStream in) throws IOException {
        if (in == null) throw new IOException("null stream");
        BufferedImage img = ImageIO.read(in);
        if (img == null) throw new IOException("could not decode image");
        int w = img.getWidth(), h = img.getHeight();
        NativeImage out = new NativeImage(w, h, true);
        if (w > 0 && h > 0) {
            int[] row = new int[w];
            for (int y = 0; y < h; y++) {
                img.getRGB(0, y, w, 1, row, 0, w);
                System.arraycopy(row, 0, out.argbPixels, y * w, w);
            }
        }
        return out;
    }

    public static NativeImage read(byte[] bytes) throws IOException {
        if (bytes == null) throw new IOException("null bytes");
        return read(new ByteArrayInputStream(bytes));
    }
}
