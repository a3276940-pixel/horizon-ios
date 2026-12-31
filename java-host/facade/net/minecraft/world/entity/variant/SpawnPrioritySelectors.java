package net.minecraft.world.entity.variant;

import java.util.List;

/**
 * FACADE SpawnPrioritySelectors: minimal holder for a variant's spawn conditions. The facade does not
 * evaluate world spawn conditions; variants created from the snapshot carry EMPTY.
 */
public record SpawnPrioritySelectors(List<Object> selectors) {
    public static final SpawnPrioritySelectors EMPTY = new SpawnPrioritySelectors(List.of());

    public SpawnPrioritySelectors {
        selectors = selectors == null ? List.of() : List.copyOf(selectors);
    }

    public boolean isEmpty() {
        return this.selectors.isEmpty();
    }
}
