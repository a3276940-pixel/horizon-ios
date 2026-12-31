package net.minecraft.client.gui.screens;

import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.Style;

/**
 * FACADE ChatScreen: Horizon draws its own chat screen, so the facade screen is the object mods inspect and
 * hook. It keeps a real EditBox input line plus the command history buffer so probes and mods can open it,
 * type, submit (Enter) or dismiss (Esc), and navigate the recent chat with Up/Down.
 */
public class ChatScreen extends Screen {
    /** Last initial text passed to a ChatScreen constructor (probe helper). */
    public static String horizon$lastInitial = "";
    /** Current input line (mirror of {@link #input}'s value; kept for older probes). */
    public String horizon$input;
    /** Last message submitted through {@link #handleChatInput(String, boolean)}. */
    public String horizon$lastSent;

    private String initial;
    private EditBox input;
    private String historyBuffer = "";
    private int historyPos = -1;

    public ChatScreen(String initial) {
        super(Component.translatable("chat_screen.title"));
        String text = initial == null ? "" : initial;
        this.initial = text;
        this.horizon$input = text;
        horizon$lastInitial = text;
    }

    @Override
    protected void init() {
        String text = this.initial != null ? this.initial : (this.horizon$input == null ? "" : this.horizon$input);
        this.input = new EditBox(this.font, 4, Math.max(0, this.height - 14), Math.max(40, this.width - 8), 12,
            Component.translatable("chat.editBox"));
        this.input.setMaxLength(256);
        this.input.setBordered(false);
        this.input.setValue(text);
        this.input.setCursorPosition(this.input.getValue().length());
        this.input.setFocused(true);
        this.input.setResponder(value -> { this.horizon$input = value; });
        this.horizon$input = this.input.getValue();
        this.historyBuffer = "";
        this.historyPos = -1;
    }

    /** Vanilla entry point for submitting the chat line; the facade records it and closes the screen. */
    public void sendMessage(String message, boolean addToHistory) {
        this.horizon$lastSent = message;
        this.handleChatInput(message, addToHistory);
        this.onClose();
    }

    /** Vanilla 1.21.5 name for submitting the chat line (MaLiLib/MiniHUD inject at HEAD). */
    public void handleChatInput(String message, boolean addToHistory) {
        String normalized = this.normalizeChatMessage(message);
        if (normalized.isEmpty()) return;
        this.horizon$lastSent = normalized;
        if (addToHistory) {
            ChatComponent chat = this.horizon$chat();
            if (chat != null) chat.addRecentChat(normalized);
        }
        ClientPacketListener connection = this.minecraft != null ? this.minecraft.getConnection() : null;
        if (connection == null) return;
        if (normalized.startsWith("/")) {
            connection.sendCommand(normalized.substring(1));
        } else {
            connection.sendChat(normalized);
        }
    }

    public String normalizeChatMessage(String message) {
        return message == null ? "" : message.trim();
    }

    private ChatComponent horizon$chat() {
        return this.minecraft != null && this.minecraft.gui != null ? this.minecraft.gui.getChat() : null;
    }

    private String horizon$currentInput() {
        if (this.input != null) return this.input.getValue() == null ? "" : this.input.getValue();
        return this.horizon$input == null ? "" : this.horizon$input;
    }

    private void setInputText(String text) {
        String value = text == null ? "" : text;
        this.horizon$input = value;
        if (this.input != null) {
            this.input.setValue(value);
            this.input.setCursorPosition(this.input.getValue().length());
            this.input.setFocused(true);
            this.horizon$input = this.input.getValue();
        }
    }

    private List<String> horizon$recentChat() {
        ChatComponent chat = this.horizon$chat();
        return chat != null ? chat.getRecentChat() : List.of();
    }

    @Override public boolean keyPressed(int keyCode, int scanCode, int modifiers) {
        if (keyCode == 256) {
            if (this.minecraft != null) this.minecraft.setScreen(null);
            return true;
        }
        if (keyCode == 257 || keyCode == 335) {
            String message = this.horizon$currentInput();
            if (message.isEmpty() && this.horizon$input != null && !this.horizon$input.isEmpty()) {
                message = this.horizon$input;
            }
            if (!message.isEmpty()) {
                this.handleChatInput(message, true);
                if (this.minecraft != null) this.minecraft.setScreen(null);
            }
            return true;
        }
        if (keyCode == 265) {
            List<String> recent = this.horizon$recentChat();
            if (!recent.isEmpty()) {
                if (this.historyPos < 0) this.historyBuffer = this.horizon$currentInput();
                int next = Math.min(this.historyPos + 1, recent.size() - 1);
                if (next >= 0) {
                    this.historyPos = next;
                    this.setInputText(recent.get(recent.size() - 1 - this.historyPos));
                }
            }
            return true;
        }
        if (keyCode == 264) {
            List<String> recent = this.horizon$recentChat();
            if (!recent.isEmpty() && this.historyPos >= 0) {
                if (this.historyPos > 0) {
                    this.historyPos--;
                    this.setInputText(recent.get(recent.size() - 1 - this.historyPos));
                } else {
                    this.historyPos = -1;
                    this.setInputText(this.historyBuffer == null ? "" : this.historyBuffer);
                }
            }
            return true;
        }
        if (keyCode == 266 || keyCode == 267) {
            ChatComponent chat = this.horizon$chat();
            if (chat != null) {
                int step = Math.max(1, chat.getLinesPerPage() - 1);
                chat.scrollChat(keyCode == 266 ? step : -step);
            }
            return true;
        }
        if (keyCode == 259) {
            if (this.input != null && this.input.isFocused()) {
                this.input.keyPressed(keyCode, scanCode, modifiers);
                this.horizon$input = this.input.getValue();
                return true;
            }
            if (this.horizon$input != null && !this.horizon$input.isEmpty()) {
                this.setInputText(this.horizon$input.substring(0, this.horizon$input.length() - 1));
            }
            return true;
        }
        if (this.input != null) {
            if (!this.input.isFocused()) this.input.setFocused(true);
            if (this.input.keyPressed(keyCode, scanCode, modifiers)) {
                this.horizon$input = this.input.getValue();
                return true;
            }
        }
        return super.keyPressed(keyCode, scanCode, modifiers);
    }

    @Override public boolean charTyped(char c, int modifiers) {
        if (this.input != null) {
            if (!this.input.isFocused()) this.input.setFocused(true);
            if (this.input.charTyped(c, modifiers)) {
                this.horizon$input = this.input.getValue();
                return true;
            }
        }
        if (c >= 32 && c != 127) {
            this.setInputText((this.horizon$input == null ? "" : this.horizon$input) + c);
            return true;
        }
        return super.charTyped(c, modifiers);
    }

    /** Style for the hovered chat line (last message's style when the mouse is over the chat area). */
    private Style horizon$hoveredChatStyle(int mouseX, int mouseY) {
        ChatComponent chat = this.horizon$chat();
        if (chat == null) return Style.EMPTY;
        int screenHeight = this.height > 0 ? this.height : 240;
        if (mouseX < 0 || mouseX > chat.getWidth() || mouseY < screenHeight - 70 || mouseY > screenHeight - 14) {
            return Style.EMPTY;
        }
        List<Component> contents = chat.horizon$messageContents();
        if (contents == null || contents.isEmpty()) return Style.EMPTY;
        Component last = contents.get(contents.size() - 1);
        if (last == null) return Style.EMPTY;
        Style style = last.getStyle();
        return style != null ? style : Style.EMPTY;
    }

    @Override public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        if (g == null) return;
        try {
            ChatComponent chat = this.horizon$chat();
            if (chat != null) {
                int ticks = this.minecraft != null && this.minecraft.gui != null ? this.minecraft.gui.getGuiTicks() : 0;
                chat.render(g, ticks, mouseX, mouseY, true);
            }
            int screenWidth = this.width > 0 ? this.width : 320;
            int screenHeight = this.height > 0 ? this.height : 240;
            int boxBottom = screenHeight - 2;
            int boxTop = boxBottom - 12;
            g.fill(2, boxTop, screenWidth - 2, boxBottom, 0xC0000000);
            Font textFont = this.font != null ? this.font : (this.minecraft != null ? this.minecraft.font : null);
            String input = this.input != null ? this.input.getValue() : (this.horizon$input == null ? "" : this.horizon$input);
            g.drawString(textFont, input, 4, boxTop + 2, 0xFFFFFF);
            Style chatHoverStyle = this.horizon$hoveredChatStyle(mouseX, mouseY);
            g.renderComponentHoverEffect(textFont, chatHoverStyle, mouseX, mouseY);
            g.renderComponentHoverEffect(textFont, Style.EMPTY, 4, boxTop + 2);
        } catch (Throwable ignored) {
            // never throw into a mod's screen render hook
        }
    }

    @Override public void removed() {
        ChatComponent chat = this.horizon$chat();
        if (chat != null) chat.resetChatScroll();
    }

    @Override public void onClose() {
        if (this.minecraft != null) this.minecraft.setScreen(null);
    }

    @Override public boolean isPauseScreen() {
        return false;
    }
}
