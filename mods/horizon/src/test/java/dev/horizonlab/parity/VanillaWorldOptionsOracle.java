package dev.horizonlab.parity;

import io.netty.buffer.Unpooled;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HexFormat;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.protocol.game.ServerboundChangeDifficultyPacket;
import net.minecraft.network.protocol.game.ServerboundLockDifficultyPacket;
import net.minecraft.world.Difficulty;

/**
 * 1.21.5 world-options packet oracle.
 *
 * <p>1.21.5 only has {@link ServerboundChangeDifficultyPacket} (one unsigned
 * byte difficulty id) and {@link ServerboundLockDifficultyPacket} (one
 * boolean).  The 26.3 registry-based game-rule packets
 * ({@code ServerboundSetGameRulePacket} /
 * {@code ClientboundGameRuleValuesPacket}, {@code Registries.GAME_RULE}) do
 * not exist; game rules are legacy {@code GameRules} and have no packet here.
 *
 * <p>Input: one case per line, {@code difficulty TAB id} or {@code lock TAB
 * true|false}.  Each case is encoded with the real 1.21.5 StreamCodec, decoded
 * back with the same codec and checked, then the payload bytes (without the
 * packet id) are written as lowercase hex, one line per input, keeping the
 * line shape of the 26.3 oracle.  Any other case is rejected with
 * {@link IllegalArgumentException} so a stale 26.3 fixture fails loudly.
 */
public final class VanillaWorldOptionsOracle {
    private static byte[] drain(FriendlyByteBuf buffer) {
        byte[] bytes = new byte[buffer.readableBytes()];
        buffer.readBytes(bytes);
        return bytes;
    }

    public static void main(String[] args) throws Exception {
        var output = new ArrayList<String>();
        for (String line : Files.readAllLines(Path.of(args[0]))) {
            String[] fields = line.split("\t", -1);
            var buffer = new FriendlyByteBuf(Unpooled.buffer());
            byte[] bytes;
            try {
                switch (fields[0]) {
                    case "difficulty" -> {
                        if (fields.length != 2) {
                            throw new IllegalArgumentException("expected difficulty<TAB>id: " + line);
                        }
                        Difficulty difficulty = Difficulty.byId(Integer.parseInt(fields[1]));
                        if (difficulty == null) {
                            throw new IllegalArgumentException("unknown difficulty id: " + line);
                        }
                        ServerboundChangeDifficultyPacket packet = new ServerboundChangeDifficultyPacket(difficulty);
                        ServerboundChangeDifficultyPacket.STREAM_CODEC.encode(buffer, packet);
                        bytes = drain(buffer);
                        var decodeBuffer = new FriendlyByteBuf(Unpooled.wrappedBuffer(bytes));
                        try {
                            ServerboundChangeDifficultyPacket decoded = ServerboundChangeDifficultyPacket.STREAM_CODEC.decode(decodeBuffer);
                            if (decoded.getDifficulty() != difficulty) {
                                throw new AssertionError("difficulty round-trip mismatch: " + difficulty + " -> " + decoded.getDifficulty());
                            }
                        } finally {
                            decodeBuffer.release();
                        }
                    }
                    case "lock" -> {
                        if (fields.length != 2) {
                            throw new IllegalArgumentException("expected lock<TAB>true|false: " + line);
                        }
                        boolean locked = Boolean.parseBoolean(fields[1]);
                        ServerboundLockDifficultyPacket packet = new ServerboundLockDifficultyPacket(locked);
                        ServerboundLockDifficultyPacket.STREAM_CODEC.encode(buffer, packet);
                        bytes = drain(buffer);
                        var decodeBuffer = new FriendlyByteBuf(Unpooled.wrappedBuffer(bytes));
                        try {
                            ServerboundLockDifficultyPacket decoded = ServerboundLockDifficultyPacket.STREAM_CODEC.decode(decodeBuffer);
                            if (decoded.isLocked() != locked) {
                                throw new AssertionError("lock round-trip mismatch: " + locked + " -> " + decoded.isLocked());
                            }
                        } finally {
                            decodeBuffer.release();
                        }
                    }
                    // 26.3-only: ServerboundSetGameRulePacket / ClientboundGameRuleValuesPacket.
                    default -> throw new IllegalArgumentException("unsupported 1.21.5 world-options case: " + line);
                }
            } finally {
                buffer.release();
            }
            output.add(HexFormat.of().formatHex(bytes));
        }
        Files.write(Path.of(args[1]), output);
    }
}
