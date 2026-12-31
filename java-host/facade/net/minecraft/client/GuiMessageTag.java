package net.minecraft.client;

import net.minecraft.network.chat.Component;

/**
 * FACADE GuiMessageTag: the status marker vanilla attaches to a chat message (system, modified, not secure,
 * error). Kept compatible with the mods that inspect GuiMessage.tag() / icon().
 * Mirrors vanilla 1.21.5: a record (int indicatorColor, Icon icon, Component text, String logTag) whose
 * nested Icon is an enum with the single constant CHAT_MODIFIED and public final width/height fields.
 */
public record GuiMessageTag(int indicatorColor, Icon icon, Component text, String logTag) {
    private static final GuiMessageTag SYSTEM = new GuiMessageTag(0xD0D0D0, null,
        Component.translatable("chat.tag.system"), "System");
    private static final GuiMessageTag SYSTEM_SINGLEPLAYER = new GuiMessageTag(0xD0D0D0, null,
        Component.translatable("chat.tag.system_single_player"), "System Singleplayer");
    private static final GuiMessageTag CHAT_NOT_SECURE = new GuiMessageTag(0xD0D0D0, null,
        Component.translatable("chat.tag.not_secure"), "Not Secure");
    private static final GuiMessageTag CHAT_ERROR = new GuiMessageTag(0xFF5555, null,
        Component.translatable("chat.tag.error"), "Error");

    public static GuiMessageTag system() {
        return SYSTEM;
    }

    public static GuiMessageTag systemSinglePlayer() {
        return SYSTEM_SINGLEPLAYER;
    }

    public static GuiMessageTag chatNotSecure() {
        return CHAT_NOT_SECURE;
    }

    public static GuiMessageTag chatModified(String logTag) {
        return new GuiMessageTag(0x606060, Icon.CHAT_MODIFIED, Component.translatable("chat.tag.modified"), logTag);
    }

    public static GuiMessageTag chatError() {
        return CHAT_ERROR;
    }

    /** A status icon drawn beside a tagged chat line (vanilla enum; fields are read directly). */
    public enum Icon {
        CHAT_MODIFIED(9, 9);

        public final int width;
        public final int height;

        Icon(int width, int height) {
            this.width = width;
            this.height = height;
        }
    }
}
