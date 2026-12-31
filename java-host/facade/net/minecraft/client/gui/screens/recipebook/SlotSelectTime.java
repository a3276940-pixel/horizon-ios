package net.minecraft.client.gui.screens.recipebook;

/**
 * FACADE SlotSelectTime: the cycle index used by ghost slots to rotate through a multi-alternative ingredient.
 * Vanilla advances the index every 30 ticks.
 */
@FunctionalInterface
public interface SlotSelectTime {
    int currentIndex();
}
