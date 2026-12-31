package dev.horizon.facade;

import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import net.minecraft.core.RegistryAccess;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.protocol.common.ServerboundCustomPayloadPacket;
import net.minecraft.network.protocol.game.ServerboundContainerClickPacket;
import net.minecraft.network.protocol.game.ServerboundPlaceRecipePacket;
import net.minecraft.network.protocol.game.ServerboundRecipeBookChangeSettingsPacket;
import net.minecraft.network.protocol.game.ServerboundRecipeBookSeenRecipePacket;
import net.minecraft.network.protocol.game.ServerboundSelectTradePacket;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.inventory.RecipeBookType;
import net.minecraft.world.item.crafting.display.RecipeDisplayId;

/**
 * What the mods asked Horizon to do: serverbound packets and messages, as one flat little-endian buffer Horizon
 * drains after every hook call (crates/horizon-java-host/src/wire.rs decodes it; keep the two in step).
 *
 * <pre>
 * int  used bytes (this header included); Horizon sets it back to 4 when it has read the ops
 * op 1 CONTAINER_CLICK  int containerId, int stateId, short slot, byte button, byte clickType ordinal
 * op 2 MESSAGE          byte kind (0 action bar, 1 chat line), short n, n bytes UTF-8
 * op 3 UNSUPPORTED      short n, n bytes UTF-8: the packet class Horizon cannot send yet
 * op 4 CUSTOM_PAYLOAD   short n, n bytes UTF-8 channel id, int m, m bytes payload
 * op 5 SELECT_TRADE              int item (villager trade index)
 * op 6 PLACE_RECIPE             int containerId, int recipeDisplayId, byte useMax (0 or 1)
 * op 7 RECIPE_BOOK_CHANGE_SETTINGS  int book_type (RecipeBookType ordinal 0..3), byte open (0/1), byte filtering (0/1)
 * op 8 RECIPE_BOOK_SEEN_RECIPE   int recipeDisplayId
 * </pre>
 */
public final class Outbox {
    public static final byte CONTAINER_CLICK = 1, MESSAGE = 2, UNSUPPORTED = 3, CUSTOM_PAYLOAD = 4,
        SELECT_TRADE = 5, PLACE_RECIPE = 6, RECIPE_BOOK_CHANGE_SETTINGS = 7, RECIPE_BOOK_SEEN_RECIPE = 8;
    public static final ByteBuffer BUF = ByteBuffer.allocateDirect(1 << 16).order(ByteOrder.LITTLE_ENDIAN);
    public static int dropped;
    /** True during the configuration phase: Fabric selects the configuration custom-payload codec for a plain FriendlyByteBuf. */
    public static volatile boolean configuring;

    static { BUF.putInt(0, 4); }

    private static boolean room(int n) {
        int used = BUF.getInt(0);
        if (used + n <= BUF.capacity()) { BUF.position(used); return true; }
        dropped++;
        return false;
    }
    private static void done() { BUF.putInt(0, BUF.position()); }

    public static void send(Object packet) {
        if (packet instanceof ServerboundContainerClickPacket p) {
            if (!room(13)) return;
            BUF.put(CONTAINER_CLICK).putInt(p.containerId()).putInt(p.stateId()).putShort(p.slotNum()).put(p.buttonNum()).put((byte) p.clickType().ordinal());
            done();
        } else if (packet instanceof ServerboundCustomPayloadPacket p) {
            customPayload(p);
        } else if (packet instanceof ServerboundSelectTradePacket p) {
            if (!room(5)) return;
            BUF.put(SELECT_TRADE).putInt(p.item());
            done();
        } else if (packet instanceof ServerboundPlaceRecipePacket p) {
            if (!room(10)) return;
            RecipeDisplayId recipe = p.recipe();
            BUF.put(PLACE_RECIPE).putInt(p.containerId()).putInt(recipe != null ? recipe.index() : 0).put((byte) (p.useMaxItems() ? 1 : 0));
            done();
        } else if (packet instanceof ServerboundRecipeBookChangeSettingsPacket p) {
            if (!room(7)) return;
            RecipeBookType type = p.bookType() != null ? p.bookType() : p.getBookType();
            int ordinal = type == null ? 0 : Math.max(0, Math.min(3, type.ordinal()));
            BUF.put(RECIPE_BOOK_CHANGE_SETTINGS).putInt(ordinal)
                .put((byte) (p.isOpen() ? 1 : 0)).put((byte) (p.isFiltering() ? 1 : 0));
            done();
        } else if (packet instanceof ServerboundRecipeBookSeenRecipePacket p) {
            if (!room(5)) return;
            RecipeDisplayId recipe = p.recipe();
            BUF.put(RECIPE_BOOK_SEEN_RECIPE).putInt(recipe != null ? recipe.index() : 0);
            done();
        } else {
            string(UNSUPPORTED, null, packet == null ? "null" : packet.getClass().getName());
        }
    }
    public static void message(int kind, String text) { string(MESSAGE, (byte) kind, text); }

    private static void customPayload(ServerboundCustomPayloadPacket packet) {
        byte[] channel = null, data = null;
        ByteBuf raw = Unpooled.buffer();
        try {
            FriendlyByteBuf buf = configuring
                ? new FriendlyByteBuf(raw)
                : new RegistryFriendlyByteBuf(raw, RegistryAccess.EMPTY);
            ServerboundCustomPayloadPacket.STREAM_CODEC.encode(buf, packet);
            ResourceLocation id = buf.readResourceLocation();
            channel = id.toString().getBytes(StandardCharsets.UTF_8);
            data = new byte[buf.readableBytes()];
            buf.readBytes(data);
        } catch (Throwable t) {
            channel = null;
        } finally {
            raw.release();
        }
        if (channel == null || channel.length > 32767 || !room(1 + 2 + channel.length + 4 + data.length)) {
            string(UNSUPPORTED, null, packet.getClass().getName());
            return;
        }
        BUF.put(CUSTOM_PAYLOAD).putShort((short) channel.length).put(channel).putInt(data.length).put(data);
        done();
    }

    private static void string(byte op, Byte kind, String s) {
        byte[] b = s.getBytes(StandardCharsets.UTF_8);
        int n = Math.min(b.length, 32767);
        if (!room(4 + n)) return;
        BUF.put(op);
        if (kind != null) BUF.put(kind);
        BUF.putShort((short) n).put(b, 0, n);
        done();
    }
}
