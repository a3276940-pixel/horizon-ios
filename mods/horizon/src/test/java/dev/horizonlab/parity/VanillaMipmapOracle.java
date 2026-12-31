package dev.horizonlab.parity;

import com.mojang.blaze3d.platform.NativeImage;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Locale;
import net.minecraft.client.renderer.texture.MipmapGenerator;
import net.minecraft.resources.ResourceLocation;

/**
 * 1.21.5 vanilla's sprite mip levels for tools/test_mipmap_parity.py. The first
 * input line is the resources root; each further line is a sprite
 * (`minecraft:block/cactus_side`). The oracle reads its PNG and prints every
 * level 1.21.5 MipmapGenerator.generateMipLevels (alpha blend with the cutout
 * cutoff, gamma blend when the sprite has no transparent pixel) makes down to
 * 1x1 as RGBA hex rows. 1.21.5 has no per-sprite mipmap_strategy or
 * alpha_cutoff_bias metadata; those 26.3 .mcmeta fields are ignored.
 */
public final class VanillaMipmapOracle {
    public static void main(String[] args) throws Exception {
        List<String> lines = Files.readAllLines(Path.of(args[0]), StandardCharsets.UTF_8);
        Path root = Path.of(lines.get(0));
        try (PrintWriter out = new PrintWriter(Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8))) {
            for (String name : lines.subList(1, lines.size())) {
                ResourceLocation id = ResourceLocation.parse(name);
                Path png = root.resolve("assets/" + id.getNamespace() + "/textures/" + id.getPath() + ".png");
                NativeImage image;
                try (var in = Files.newInputStream(png)) {
                    image = NativeImage.read(in);
                }
                int levels = Integer.numberOfTrailingZeros(Math.min(image.getWidth(), image.getHeight()));
                NativeImage[] mips = MipmapGenerator.generateMipLevels(new NativeImage[] {image}, levels);
                out.println("== " + name);
                for (NativeImage mip : mips) {
                    StringBuilder line = new StringBuilder(mip.getWidth() + "x" + mip.getHeight());
                    for (int y = 0; y < mip.getHeight(); y++) {
                        line.append(' ');
                        for (int x = 0; x < mip.getWidth(); x++) {
                            int c = mip.getPixel(x, y);
                            line.append(String.format(Locale.ROOT, "%02x%02x%02x%02x", c >> 16 & 255, c >> 8 & 255, c & 255, c >>> 24));
                        }
                    }
                    out.println(line);
                }
            }
        }
    }
}
