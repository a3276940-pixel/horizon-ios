package net.minecraft.client.multiplayer.chat;

import net.minecraft.client.GuiMessageTag;
import net.minecraft.client.Minecraft;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MessageSignature;

/**
 * FACADE ChatListener: receives system chat / player chat in the play phase. Litematica's play-listener mixin
 * injects into ClientPacketListener.handleSystemChat at the ChatListener.handleSystemMessage call, so the
 * listener keeps vanilla's name and method shape and forwards to the facade ChatComponent.
 */
public class ChatListener {
    private final Minecraft minecraft;

    public ChatListener(Minecraft minecraft) {
        this.minecraft = minecraft;
    }

    public void handleSystemMessage(Component component, boolean overlay) {
        if (component == null || this.minecraft == null || this.minecraft.gui == null) return;
        if (overlay) {
            this.minecraft.gui.setOverlayMessage(component, false);
        } else if (this.minecraft.gui.getChat() != null) {
            this.minecraft.gui.getChat().addMessage(component);
        }
    }

    /** Player chat line with its signature and optional chat-reporting tag. */
    public void handlePlayerChatMessage(Component content, MessageSignature signature, GuiMessageTag tag) {
        if (content == null || this.minecraft == null || this.minecraft.gui == null) return;
        if (this.minecraft.gui.getChat() != null) {
            this.minecraft.gui.getChat().addMessage(content, signature, tag);
        }
    }
}
