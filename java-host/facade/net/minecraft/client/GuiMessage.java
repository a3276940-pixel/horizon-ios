package net.minecraft.client;

import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MessageSignature;
import net.minecraft.util.FormattedCharSequence;

/**
 * FACADE GuiMessage: one chat message as the mods see it. The record mirrors vanilla's fields; the facade
 * still keeps its own lightweight {@code horizon$messages} copy in ChatComponent for the HUD draw list.
 */
public record GuiMessage(int addedTime, Component content, MessageSignature signature, GuiMessageTag tag) {
    /** The tag's status icon, or null when this message has no tag (vanilla's icon()). */
    public GuiMessageTag.Icon icon() {
        return this.tag != null ? this.tag.icon() : null;
    }

    /** One wrapped display line of a message (vanilla's nested Line record). */
    public record Line(int addedTime, FormattedCharSequence content, GuiMessageTag tag, boolean endOfEntry) {
    }
}
