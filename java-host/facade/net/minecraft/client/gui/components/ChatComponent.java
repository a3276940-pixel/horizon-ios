package net.minecraft.client.gui.components;

import dev.horizon.facade.HorizonChatEntry;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.CommandHistory;
import net.minecraft.client.GuiMessage;
import net.minecraft.client.GuiMessageTag;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MessageSignature;
import net.minecraft.network.chat.Style;
import net.minecraft.util.FormattedCharSequence;

/**
 * FACADE ChatComponent: Horizon draws its own chat HUD, so the facade keeps the vanilla fields and queue
 * methods the mods hook (TweakerMore's chat message limit shadows the two message lists in its constructor
 * injector, Tweakeroo's chat mixin hooks addMessage/render). The lists are always non-null and populated:
 * {@code allMessages} keeps the full GuiMessage records (newest first) and {@code trimmedMessages} their
 * wrapped display lines.
 *
 * <p>The facade also keeps its own lightweight message store ({@code horizon$messages}, one
 * {@link HorizonChatEntry} per message) so mod-added chat messages can be read back by probes and rendered
 * into the HUD draw list.
 */
public class ChatComponent {
    private static final int HORIZON_MAX_MESSAGES = 200;
    private static final int HORIZON_MAX_OVERLAY = 20;

    private final Minecraft minecraft;
    private List<GuiMessage> allMessages = new ArrayList<>();
    private List<GuiMessage.Line> trimmedMessages = new ArrayList<>();
    private int chatScrollbarPos;
    private boolean newMessageSinceScroll;
    private final List<String> recentChat = new ArrayList<>();
    private final List<HorizonChatEntry> horizon$messages = new ArrayList<>();
    private final List<HorizonChatEntry> horizon$overlayMessages = new ArrayList<>();
    private int horizon$addedCounter;

    public ChatComponent(Minecraft minecraft) {
        this.minecraft = minecraft;
    }

    public void render(GuiGraphics g, int ticks, int mouseX, int mouseY, boolean focused) {
        if (g == null) return;
        try {
            if (this.horizon$messages.isEmpty()) return;
            Font font = this.minecraft != null ? this.minecraft.font : null;
            int width = this.getWidth();
            int lineHeight = 9;
            int max = Math.min(10, this.horizon$messages.size());
            int guiHeight = 240;
            try { guiHeight = g.guiHeight(); } catch (Throwable ignored) { guiHeight = 240; }
            int baseY = Math.max(4, guiHeight - 48 - lineHeight);
            for (int i = 0; i < max; i++) {
                HorizonChatEntry message = this.horizon$messages.get(this.horizon$messages.size() - 1 - i);
                if (message == null || message.content == null) continue;
                int y = baseY - i * lineHeight;
                g.fill(0, y - 1, width + 4, y + 9, 0x80000000);
                if (font != null) g.drawString(font, message.content, 2, y, 0xFFFFFF);
            }
        } catch (Throwable ignored) {
            // never throw into a mod's HUD hook
        }
    }

    public void clearMessages(boolean clearHistory) {
        if (this.allMessages != null) this.allMessages.clear();
        if (this.trimmedMessages != null) this.trimmedMessages.clear();
        this.horizon$overlayMessages.clear();
        if (clearHistory) {
            this.horizon$messages.clear();
            this.recentChat.clear();
        }
        this.chatScrollbarPos = 0;
        this.newMessageSinceScroll = false;
    }

    public void addMessage(Component component) {
        GuiMessageTag tag = this.minecraft != null && this.minecraft.isSingleplayer()
            ? GuiMessageTag.systemSinglePlayer()
            : GuiMessageTag.system();
        this.addMessage(component, null, tag);
    }

    public void addMessage(Component component, MessageSignature signature, GuiMessageTag tag) {
        if (component == null) return;
        int addedTime = this.minecraft != null && this.minecraft.gui != null ? this.minecraft.gui.getGuiTicks() : 0;
        GuiMessage message = new GuiMessage(addedTime, component, signature, tag);
        this.addMessageToDisplayQueue(message);
        this.addMessageToQueue(message);
        HorizonChatEntry stored = new HorizonChatEntry(component, addedTime, signature, tag, false);
        this.horizon$messages.add(stored);
        while (this.horizon$messages.size() > HORIZON_MAX_MESSAGES) {
            this.horizon$messages.remove(0);
        }
        this.newMessageSinceScroll = true;
    }

    /** Adds an actionbar/overlay message when {@code overlay} is true, otherwise a normal chat message. */
    public void addMessage(Component component, boolean overlay) {
        if (component == null) return;
        if (!overlay) {
            this.addMessage(component, null, null);
            return;
        }
        HorizonChatEntry stored = new HorizonChatEntry(component, this.horizon$addedCounter++, null, null, true);
        this.horizon$overlayMessages.add(stored);
        while (this.horizon$overlayMessages.size() > HORIZON_MAX_OVERLAY) {
            this.horizon$overlayMessages.remove(0);
        }
    }

    private void addMessageToDisplayQueue(GuiMessage message) {
        if (message != null) this.horizon$insertTrimmedLines(message);
        while (this.trimmedMessages.size() > 100) {
            this.trimmedMessages.remove(this.trimmedMessages.size() - 1);
        }
    }

    /** Splits one message into styled display lines and inserts them at the front (newest line at index 0). */
    private void horizon$insertTrimmedLines(GuiMessage message) {
        List<FormattedCharSequence> lines = null;
        try {
            if (this.minecraft != null && this.minecraft.font != null && message.content() != null) {
                lines = this.minecraft.font.split(message.content(), Math.max(1, this.getWidth() - 8));
            }
        } catch (Throwable ignored) {
            lines = null;
        }
        if (lines == null || lines.isEmpty()) {
            String text = message.content() != null ? message.content().getString() : "";
            lines = List.of(FormattedCharSequence.forward(text == null ? "" : text, Style.EMPTY));
        }
        for (int i = lines.size() - 1; i >= 0; i--) {
            FormattedCharSequence sequence = lines.get(i);
            if (sequence == null) continue;
            boolean endOfEntry = i == lines.size() - 1;
            this.trimmedMessages.add(0, new GuiMessage.Line(message.addedTime(), sequence, message.tag(), endOfEntry));
        }
    }

    private void addMessageToQueue(GuiMessage message) {
        if (message != null) this.allMessages.add(0, message);
        while (this.allMessages.size() > 100) {
            this.allMessages.remove(this.allMessages.size() - 1);
        }
    }

    public void tick() {
        int max = this.getMaxScroll();
        if (this.chatScrollbarPos > max) this.chatScrollbarPos = max;
        if (this.chatScrollbarPos < 0) this.chatScrollbarPos = 0;
    }

    public void rescaleChat() {
        this.trimmedMessages.clear();
        List<GuiMessage> messages = new ArrayList<>(this.allMessages);
        for (int i = messages.size() - 1; i >= 0; i--) {
            GuiMessage message = messages.get(i);
            if (message != null) this.horizon$insertTrimmedLines(message);
        }
        while (this.trimmedMessages.size() > 100) {
            this.trimmedMessages.remove(this.trimmedMessages.size() - 1);
        }
        this.scrollChat(0);
    }

    private int getMaxScroll() {
        return Math.max(0, this.trimmedMessages.size() - this.getLinesPerPage());
    }

    public void scrollChat(int amount) {
        this.chatScrollbarPos += amount;
        int max = this.getMaxScroll();
        if (this.chatScrollbarPos > max) this.chatScrollbarPos = max;
        if (this.chatScrollbarPos <= 0) {
            this.chatScrollbarPos = 0;
            this.newMessageSinceScroll = false;
        }
    }

    public void resetChatScroll() {
        this.chatScrollbarPos = 0;
        this.newMessageSinceScroll = false;
    }

    public List<String> getRecentChat() {
        return this.recentChat;
    }

    public void addRecentChat(String message) {
        if (message == null || message.isEmpty()) return;
        if (this.minecraft != null && message.startsWith("/")) {
            CommandHistory history = this.minecraft.commandHistory();
            if (history != null) history.addCommand(message.substring(1));
        }
        if (this.recentChat.isEmpty() || !this.recentChat.get(this.recentChat.size() - 1).equals(message)) {
            this.recentChat.add(message);
            while (this.recentChat.size() > 100) {
                this.recentChat.remove(0);
            }
        }
    }

    public boolean isChatFocused() {
        return this.minecraft != null && this.minecraft.screen instanceof ChatScreen;
    }

    public int getWidth() {
        return 320;
    }

    public int getHeight() {
        return Math.min(10, this.horizon$messages.size()) * 9;
    }

    public int getLinesPerPage() {
        return this.getHeight() / 9;
    }

    public double getScale() {
        return 1.0D;
    }

    public static int getHeight(double maxHeight) {
        return (int) Math.floor(maxHeight * 160.0D + 20.0D);
    }

    /** Probe accessor: number of stored non-overlay chat messages. */
    public int horizon$messageCount() {
        return this.horizon$messages.size();
    }

    /** Probe accessor: newest stored chat message component, or null. */
    public Component horizon$lastMessage() {
        if (this.horizon$messages.isEmpty()) return null;
        HorizonChatEntry stored = this.horizon$messages.get(this.horizon$messages.size() - 1);
        return stored != null ? stored.content : null;
    }

    /** Probe accessor: stored chat message components, oldest first. */
    public List<Component> horizon$messageContents() {
        List<Component> out = new ArrayList<>(this.horizon$messages.size());
        for (HorizonChatEntry stored : this.horizon$messages) {
            if (stored != null && stored.content != null) out.add(stored.content);
        }
        return out;
    }

    /** Probe accessor: tag of the newest stored chat message, or null. */
    public GuiMessageTag horizon$lastTag() {
        if (this.horizon$messages.isEmpty()) return null;
        HorizonChatEntry stored = this.horizon$messages.get(this.horizon$messages.size() - 1);
        return stored != null && stored.tag instanceof GuiMessageTag tag ? tag : null;
    }

    /** Probe accessor: number of wrapped display lines currently in trimmedMessages. */
    public int horizon$trimmedCount() {
        return this.trimmedMessages.size();
    }

    /** Probe accessor: number of GuiMessage records currently in allMessages. */
    public int horizon$allCount() {
        return this.allMessages.size();
    }

    /** Probe accessor: newest GuiMessage record in allMessages (newest first), or null. */
    public GuiMessage horizon$lastGuiMessage() {
        return this.allMessages == null || this.allMessages.isEmpty() ? null : this.allMessages.get(0);
    }
}
