package net.minecraft.world.level.lighting;

/**
 * FACADE LayerLightSectionStorage: only the nested SectionType enum is referenced by mods
 * (Litematica's fake lighting provider returns LIGHT_ONLY from getDebugSectionType). The enum class
 * itself is copied from vanilla by the facade generator.
 */
public abstract class LayerLightSectionStorage {
    public enum SectionType {
        EMPTY("2"),
        LIGHT_ONLY("1"),
        LIGHT_AND_DATA("0");

        private final String display;

        SectionType(String display) {
            this.display = display;
        }

        public String display() {
            return this.display;
        }
    }
}
