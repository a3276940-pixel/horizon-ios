package dev.horizonlab.parity;

import com.google.common.hash.HashCode;
import io.netty.buffer.Unpooled;
import java.io.PrintWriter;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashSet;
import java.util.HexFormat;
import java.util.Set;
import net.minecraft.core.Registry;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.core.component.TypedDataComponent;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.resources.RegistryOps;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.HashOps;

/**
 * The hash a vanilla 1.21.5 client sends for a data component (HashedPatchMap: the
 * component's codec form through HashOps, {@code ClientPacketListener}'s
 * decoratedHashOpsGenerator).
 *
 * <ul>
 * <li>{@code hash <in> <out>}: input lines {@code <component name>\t<hex of its
 *     STREAM_CODEC bytes>}; output {@code <name>\t<hex>\t<hash>} ("none": no persistent
 *     codec; "error ..."; " unread=n" when bytes were left over).</li>
 * <li>{@code corpus <fixtures> <out>}: every component of every item's default
 *     components, then of each fixture stack (one {@code ItemStack.CODEC} SNBT per line);
 *     output {@code <protocol id>\t<name>\t<hex>\t<hash>}, each line once.</li>
 * <li>{@code registries <out>}: {@code <registry>\t<id>\t<name>} of every registry.</li>
 * </ul>
 */
public final class VanillaItemHashOracle {
    public static void main(String[] args) throws Exception {
        ParityData.init();
        RegistryOps<HashCode> ops = ParityData.access.createSerializationContext(HashOps.CRC32C_INSTANCE);
        switch (args[0]) {
            case "hash" -> hashLines(Path.of(args[1]), Path.of(args[2]), ops);
            case "corpus" -> corpus(Path.of(args[1]), Path.of(args[2]), ops);
            case "registries" -> registries(Path.of(args[1]));
            default -> throw new IllegalArgumentException(args[0]);
        }
    }

    private static void hashLines(Path in, Path outPath, RegistryOps<HashCode> ops) throws Exception {
        try (PrintWriter out = new PrintWriter(Files.newBufferedWriter(outPath))) {
            for (String line : Files.readAllLines(in)) {
                if (line.isBlank() || line.startsWith("#")) continue;
                String[] f = line.split("\t", 2);
                String hex = f.length > 1 ? f[1].trim() : "";
                out.print(f[0] + "\t" + hex + "\t");
                try {
                    out.println(hash(f[0], hex, ops));
                } catch (Throwable e) {
                    out.println("error " + e.getClass().getSimpleName() + ": " + String.valueOf(e.getMessage()).replace('\n', ' '));
                }
            }
        }
    }

    @SuppressWarnings("unchecked")
    private static <T> String hash(String name, String hex, RegistryOps<HashCode> ops) {
        var id = ResourceLocation.parse(name.contains(":") ? name : "minecraft:" + name);
        DataComponentType<T> type = (DataComponentType<T>) BuiltInRegistries.DATA_COMPONENT_TYPE.getValue(id);
        if (type == null) return "error no such component";
        var buf = new RegistryFriendlyByteBuf(Unpooled.wrappedBuffer(HexFormat.of().parseHex(hex)), ParityData.access);
        T value = type.streamCodec().decode(buf);
        String rest = buf.readableBytes() > 0 ? " unread=" + buf.readableBytes() : "";
        if (type.codec() == null) return "none" + rest;
        return type.codec().encodeStart(ops, value).getOrThrow().asInt() + rest;
    }

    private static void corpus(Path fixtures, Path outPath, RegistryOps<HashCode> ops) throws Exception {
        Set<String> seen = new HashSet<>();
        try (PrintWriter out = new PrintWriter(Files.newBufferedWriter(outPath))) {
            for (var item : BuiltInRegistries.ITEM) {
                for (var c : item.components()) emit(c, ops, seen, out);
            }
            for (String line : Files.readAllLines(fixtures)) {
                if (line.isBlank() || line.startsWith("#")) continue;
                try {
                    var stack = ParityData.stack(line.trim());
                    for (var e : stack.getComponentsPatch().entrySet()) {
                        if (e.getValue().isEmpty()) continue;
                        emit(typed(e.getKey(), e.getValue().get()), ops, seen, out);
                    }
                } catch (Throwable e) {
                    out.println("#error\t" + line + "\t" + String.valueOf(e.getMessage()).replace('\n', ' '));
                }
            }
        }
    }

    @SuppressWarnings("unchecked")
    private static <T> TypedDataComponent<T> typed(DataComponentType<T> type, Object value) {
        return new TypedDataComponent<>(type, (T) value);
    }

    private static <T> void emit(TypedDataComponent<T> c, RegistryOps<HashCode> ops, Set<String> seen, PrintWriter out) {
        var type = c.type();
        var buf = new RegistryFriendlyByteBuf(Unpooled.buffer(), ParityData.access);
        type.streamCodec().encode(buf, c.value());
        byte[] bytes = new byte[buf.readableBytes()];
        buf.readBytes(bytes);
        String name = BuiltInRegistries.DATA_COMPONENT_TYPE.getKey(type).toString();
        String hex = HexFormat.of().formatHex(bytes);
        if (!seen.add(name + "\t" + hex)) return;
        String hash;
        if (type.codec() == null) {
            hash = "none";
        } else {
            try {
                hash = String.valueOf(type.codec().encodeStart(ops, c.value()).getOrThrow().asInt());
            } catch (Throwable e) {
                hash = "error";
            }
        }
        out.println(BuiltInRegistries.DATA_COMPONENT_TYPE.getId(type) + "\t" + name + "\t" + hex + "\t" + hash);
    }

    private static void registries(Path outPath) throws Exception {
        try (PrintWriter out = new PrintWriter(Files.newBufferedWriter(outPath))) {
            ParityData.access.registries().forEach(entry -> dump(entry.key().location().toString(), entry.value(), out));
        }
    }

    private static <T> void dump(String registry, Registry<T> r, PrintWriter out) {
        for (T value : r) {
            out.println(registry + "\t" + r.getId(value) + "\t" + r.getKey(value));
        }
    }
}
