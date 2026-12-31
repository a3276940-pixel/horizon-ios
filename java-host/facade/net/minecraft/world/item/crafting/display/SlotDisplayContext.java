package net.minecraft.world.item.crafting.display;

import java.util.Map;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.level.Level;

/** FACADE SlotDisplayContext: builds the context map recipe display resolution takes (nothing to resolve here). */
public final class SlotDisplayContext {
    private SlotDisplayContext() {
    }

    public static ContextMap fromLevel(Level level) {
        return new ContextMap(Map.of());
    }
}
