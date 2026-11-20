package dev.horizon.facade;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import net.minecraft.network.protocol.game.ServerboundContainerClickPacket;

/**
 * What the mods asked Horizon to do: serverbound packets and messages, as one flat little-endian buffer Horizon
 * drains after every hook call (crates/horizon-java-host/src/wire.rs decodes it; keep the two in step).
 *
 * <pre>
 * int  used bytes (this header included); Horizon sets it back to 4 when it has read the ops
 * op 1 CONTAINER_CLICK  int containerId, int stateId, short slot, byte button, byte clickType ordinal
 * op 2 MESSAGE          byte kind (0 action bar, 1 chat line), short n, n bytes UTF-8
 * op 3 UNSUPPORTED      short n, n bytes UTF-8: the packet class Horizon cannot send yet
 * </pre>
 */
public final class Outbox {
    public static final byte CONTAINER_CLICK = 1, MESSAGE = 2, UNSUPPORTED = 3;
    public static final ByteBuffer BUF = ByteBuffer.allocateDirect(1 << 16).order(ByteOrder.LITTLE_ENDIAN);
    public static int dropped;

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
        } else {
            string(UNSUPPORTED, null, packet == null ? "null" : packet.getClass().getName());
        }
    }
    public static void message(int kind, String text) { string(MESSAGE, (byte) kind, text); }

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
