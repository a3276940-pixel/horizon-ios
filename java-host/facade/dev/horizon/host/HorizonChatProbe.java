package dev.horizon.host;

import dev.horizon.facade.Outbox;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.List;
import net.minecraft.client.CommandHistory;
import net.minecraft.client.GuiMessage;
import net.minecraft.client.GuiMessageTag;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.chat.ChatListener;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.game.ClientboundSystemChatPacket;

/**
 * Static chat / ChatScreen probes called through the host probe hook. Every method takes no arguments and
 * returns a single diagnostic string; failures become {@code ok=false ...} instead of throwing.
 */
public final class HorizonChatProbe {
    private HorizonChatProbe() {}

    private static Minecraft mc() {
        return Bridge.mc != null ? Bridge.mc : Minecraft.getInstance();
    }

    private static void resetOutbox() {
        Outbox.BUF.putInt(0, 4);
    }

    private static void resetOutboxQuietly() {
        try { resetOutbox(); } catch (Throwable ignored) {}
    }

    /** Reads the Outbox message ops (op 2, kind 0/1/2) plus skipping other ops, looking for kind + text. */
    private static boolean hasMessage(int expectedKind, String expectedText) {
        ByteBuffer b = Outbox.BUF.duplicate().order(ByteOrder.LITTLE_ENDIAN);
        int used = b.getInt(0);
        if (used < 4 || used > b.capacity()) return false;
        int pos = 4;
        while (pos < used) {
            int op = b.get(pos) & 0xff;
            if (op == Outbox.MESSAGE) {
                if (pos + 4 > used) break;
                int kind = b.get(pos + 1) & 0xff;
                int len = b.getShort(pos + 2) & 0xffff;
                if (len < 0 || pos + 4 + len > used) break;
                byte[] bytes = new byte[len];
                for (int i = 0; i < len; i++) bytes[i] = b.get(pos + 4 + i);
                String text = new String(bytes, StandardCharsets.UTF_8);
                if (kind == expectedKind && expectedText.equals(text)) return true;
                pos += 4 + len;
            } else if (op == Outbox.CONTAINER_CLICK) {
                pos += 13;
            } else if (op == Outbox.UNSUPPORTED) {
                if (pos + 3 > used) break;
                pos += 3 + (b.getShort(pos + 1) & 0xffff);
            } else if (op == Outbox.CUSTOM_PAYLOAD) {
                if (pos + 3 > used) break;
                int channelLen = b.getShort(pos + 1) & 0xffff;
                int dataPos = pos + 3 + channelLen;
                if (dataPos + 4 > used) break;
                int dataLen = b.getInt(dataPos);
                pos = dataPos + 4 + dataLen;
            } else if (op == Outbox.SELECT_TRADE) {
                pos += 5;
            } else if (op == Outbox.PLACE_RECIPE) {
                pos += 10;
            } else if (op == Outbox.RECIPE_BOOK_CHANGE_SETTINGS) {
                pos += 7;
            } else if (op == Outbox.RECIPE_BOOK_SEEN_RECIPE) {
                pos += 5;
            } else {
                break;
            }
        }
        return false;
    }

    private static void typeText(ChatScreen screen, String text) {
        if (screen == null || text == null) return;
        for (int i = 0; i < text.length(); i++) {
            screen.charTyped(text.charAt(i), 0);
        }
    }

    /**
     * Opens ChatScreen, types "hello" + Enter, then "/gamemode creative" + Enter, then checks Up/Down
     * history navigation, recent chat and CommandHistory. Outbox message ops: kind 1 = chat, kind 2 = command.
     */
    public static String probeChatScreen() {
        boolean chatOk = false, cmdOk = false, historyOk = false, recentOk = false, navOk = false, closed = false;
        Screen previous = null;
        try {
            Minecraft mc = mc();
            if (mc == null) return "ok=false no-minecraft";
            if (mc.gui == null || mc.gui.getChat() == null) return "ok=false no-chat";
            ClientPacketListener conn = mc.getConnection();
            if (conn == null) return "ok=false no-connection";
            ChatComponent chat = mc.gui.getChat();
            previous = mc.screen;
            resetOutbox();

            ChatScreen first = new ChatScreen("");
            mc.setScreen(first);
            typeText(first, "hello");
            boolean typed = "hello".equals(first.horizon$input);
            first.keyPressed(257, 0, 0);
            closed = mc.screen == null;
            chatOk = typed && hasMessage(1, "hello");
            resetOutbox();

            ChatScreen second = new ChatScreen("");
            mc.setScreen(second);
            typeText(second, "/gamemode creative");
            second.keyPressed(257, 0, 0);
            cmdOk = hasMessage(2, "gamemode creative");
            resetOutbox();

            List<String> recent = chat.getRecentChat();
            recentOk = recent != null && recent.contains("hello") && recent.contains("/gamemode creative");
            CommandHistory commandHistory = mc.commandHistory();
            List<String> commands = commandHistory != null ? commandHistory.history() : null;
            boolean commandHistoryOk = commands != null && commands.contains("gamemode creative");

            ChatScreen third = new ChatScreen("");
            mc.setScreen(third);
            third.keyPressed(265, 0, 0);
            String up1 = third.horizon$input;
            third.keyPressed(265, 0, 0);
            String up2 = third.horizon$input;
            third.keyPressed(264, 0, 0);
            String down1 = third.horizon$input;
            third.keyPressed(264, 0, 0);
            String down2 = third.horizon$input;
            navOk = "/gamemode creative".equals(up1) && "hello".equals(up2)
                && "/gamemode creative".equals(down1) && (down2 == null || down2.isEmpty());
            third.keyPressed(266, 0, 0);
            third.keyPressed(267, 0, 0);
            historyOk = commandHistoryOk && navOk;

            if (previous != null) mc.setScreen(previous);
            else mc.setScreen(null);
            resetOutbox();
            boolean ok = chatOk && cmdOk && historyOk && recentOk && closed;
            return (ok ? "ok=true" : "ok=false")
                + " chat=" + chatOk
                + " cmd=" + cmdOk
                + " history=" + historyOk
                + " recent=" + recentOk
                + " nav=" + navOk
                + " closed=" + closed;
        } catch (Throwable t) {
            resetOutboxQuietly();
            try {
                Minecraft mc = mc();
                if (mc != null) mc.setScreen(previous);
            } catch (Throwable ignored) {}
            return "ok=false chat=" + chatOk + " cmd=" + cmdOk + " history=" + historyOk + " error=" + t;
        }
    }

    /**
     * Adds a system chat line and a tagged player chat line (through ClientPacketListener when joined),
     * verifies allMessages/trimmedMessages are populated and the GuiMessage tag/icon survived, then clears.
     */
    public static String probeChatHistory() {
        try {
            Minecraft mc = mc();
            if (mc == null) return "ok=false no-minecraft";
            if (mc.gui == null || mc.gui.getChat() == null) return "ok=false no-chat";
            ChatComponent chat = mc.gui.getChat();
            chat.clearMessages(true);
            ClientPacketListener conn = mc.getConnection();
            Component system = Component.literal("probe-system");
            if (conn != null) {
                conn.handleSystemChat(new ClientboundSystemChatPacket(system, false));
            } else {
                chat.addMessage(system);
            }
            Component player = Component.literal("probe-player");
            GuiMessageTag tag = GuiMessageTag.chatModified("probe");
            if (conn != null) {
                conn.handlePlayerChat(player, null, tag);
            } else {
                chat.addMessage(player, null, tag);
            }
            int all = chat.horizon$allCount();
            int trimmed = chat.horizon$trimmedCount();
            GuiMessage newest = chat.horizon$lastGuiMessage();
            boolean allOk = all >= 2;
            boolean trimmedOk = trimmed > 0;
            boolean tagOk = newest != null && newest.tag() != null && "probe".equals(newest.tag().logTag());
            boolean iconOk = newest != null && newest.tag() != null && newest.tag().icon() != null
                && newest.icon() != null && newest.icon().width > 0 && newest.icon().height > 0;
            boolean horizonOk = chat.horizon$messageCount() >= 2 && chat.horizon$lastTag() != null;
            boolean ok = allOk && trimmedOk && tagOk && iconOk && horizonOk;
            String logTag = newest != null && newest.tag() != null ? newest.tag().logTag() : "null";
            chat.clearMessages(true);
            return (ok ? "ok=true" : "ok=false")
                + " all=" + all
                + " trimmed=" + trimmed
                + " tag=" + tagOk
                + " icon=" + iconOk
                + " logTag=" + logTag
                + " horizon=" + horizonOk;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        }
    }

    /** Loads the chat classes and checks the mixin-facing fields and methods exist (by type/signature). */
    public static String probeChatScreenHooks() {
        try {
            int fields = 0, methods = 0;
            fields += hasFieldOfType(ChatScreen.class, EditBox.class) ? 1 : 0;
            fields += hasFieldOfType(ChatScreen.class, String.class) ? 1 : 0;
            fields += countFieldsOfType(ChatComponent.class, List.class) >= 2 ? 2 : 0;
            fields += hasFieldOfType(CommandHistory.class, Path.class) ? 1 : 0;
            methods += hasMethodSig(ChatScreen.class, void.class, String.class, boolean.class) ? 1 : 0;
            methods += hasMethodSig(ChatScreen.class, boolean.class, int.class, int.class, int.class) ? 1 : 0;
            methods += countMethodsSig(ChatScreen.class, void.class) >= 1 ? 1 : 0;
            methods += countMethodsSig(ChatComponent.class, void.class, GuiMessage.class) >= 2 ? 2 : 0;
            methods += hasMethodSig(ChatComponent.class, int.class, double.class) ? 1 : 0;
            methods += hasMethodSig(ChatComponent.class, double.class) ? 1 : 0;
            methods += hasMethodSig(CommandHistory.class, void.class, String.class) ? 1 : 0;
            methods += hasMethodSig(ChatListener.class, void.class, Component.class, boolean.class) ? 1 : 0;
            methods += hasMethodSig(Minecraft.class, CommandHistory.class) ? 1 : 0;
            methods += hasMethodSig(Minecraft.class, ChatListener.class) ? 1 : 0;
            boolean ok = fields == 5 && methods >= 11;
            return (ok ? "ok=true" : "ok=false") + " fields=" + fields + " methods=" + methods;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        }
    }

    private static boolean hasFieldOfType(Class<?> type, Class<?> fieldType) {
        for (Field f : type.getDeclaredFields()) {
            if (f.getType() == fieldType) return true;
        }
        return false;
    }

    private static int countFieldsOfType(Class<?> type, Class<?> fieldType) {
        int count = 0;
        for (Field f : type.getDeclaredFields()) {
            if (f.getType() == fieldType) count++;
        }
        return count;
    }

    private static boolean hasMethodSig(Class<?> type, Class<?> returnType, Class<?>... params) {
        for (Method m : type.getDeclaredMethods()) {
            if (m.getReturnType() == returnType && Arrays.equals(m.getParameterTypes(), params)) return true;
        }
        return false;
    }

    private static int countMethodsSig(Class<?> type, Class<?> returnType, Class<?>... params) {
        int count = 0;
        for (Method m : type.getDeclaredMethods()) {
            if (m.getReturnType() == returnType && Arrays.equals(m.getParameterTypes(), params)) count++;
        }
        return count;
    }
}
