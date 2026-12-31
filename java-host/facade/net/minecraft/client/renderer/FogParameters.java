package net.minecraft.client.renderer;

import com.mojang.blaze3d.shaders.FogShape;
import java.util.Objects;

/**
 * FACADE FogParameters (Yarn: Fog): a value record matching vanilla 1.21.5's component order.
 * RenderSystem keeps the current fog value; NO_FOG (Yarn: DUMMY) is the neutral fog mods save/restore around passes.
 */
public record FogParameters(float start, float end, FogShape shape, float red, float green, float blue, float alpha) {
    public static final FogParameters NO_FOG = new FogParameters(0.0F, 0.0F, FogShape.CYLINDER, 0.0F, 0.0F, 0.0F, 0.0F);

    @Override public String toString() {
        return "FogParameters[start=" + this.start + ", end=" + this.end + ", shape=" + this.shape
            + ", red=" + this.red + ", green=" + this.green + ", blue=" + this.blue + ", alpha=" + this.alpha + "]";
    }

    @Override public int hashCode() {
        return Objects.hash(this.start, this.end, this.shape, this.red, this.green, this.blue, this.alpha);
    }

    @Override public boolean equals(Object other) {
        if (this == other) return true;
        if (!(other instanceof FogParameters o)) return false;
        return Float.compare(this.start, o.start) == 0 && Float.compare(this.end, o.end) == 0
            && this.shape == o.shape && Float.compare(this.red, o.red) == 0 && Float.compare(this.green, o.green) == 0
            && Float.compare(this.blue, o.blue) == 0 && Float.compare(this.alpha, o.alpha) == 0;
    }
}
