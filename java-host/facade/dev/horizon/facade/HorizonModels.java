package dev.horizon.facade;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CharsetDecoder;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.atomic.AtomicLong;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Property;

/**
 * Static table of baked block models fed from Horizon through {@code Bridge.setBlockModels} (the
 * Java side of {@code wire::encode_block_models} v2/v3).
 *
 * <p>The wire format is little-endian:
 * <ul>
 *   <li>{@code i32 format_version} (2 or 3; 3 adds per-model/per-quad light and ambient-occlusion
 *       metadata), {@code i32 state_count} (0..65535), {@code i32 model_count} (0..65535);</li>
 *   <li>{@code models[model_count]}:
 *       <ul>
 *         <li>v2: {@code u16 quad_count} (at most 4096); per quad a {@code u16}-length-prefixed
 *             nonempty UTF-8 sprite id, {@code i8 tint_index} (&gt;= -1), {@code i8 cull} (-1..5),
 *             {@code i8 facing} (0..5), {@code u8 shade} (0/1), {@code i32 color} (0 = none, else
 *             ARGB), then four vertices of {@code f32 x, y, z, u, v} (all finite); legacy defaults
 *             apply (ambient occlusion on, block/sky light unfed);</li>
 *         <li>v3: {@code u16 quad_count}, {@code u8 model_flags} (bit 0 = model ambient occlusion,
 *             bits 1..7 zero); per quad a {@code u16}-length-prefixed nonempty UTF-8 sprite id,
 *             {@code i8 tint_index} (&gt;= -1), {@code i8 cull} (-1..5), {@code i8 facing} (0..5),
 *             {@code u8 flags} (bit 0 = shade, bit 1 = effective ambient occlusion, bits 2..7 zero),
 *             {@code u8 block_light} (0..15), {@code u8 sky_light} (0..15), {@code i32 color}
 *             (0 = none, else ARGB), then four vertices of {@code f32 x, y, z, u, v} (all finite);</li>
 *       </ul></li>
 *   <li>{@code states[state_count]}: {@code u16}-length-prefixed nonempty unique UTF-8 state key,
 *       {@code u8 kind} (0 = variant choice, 1 = multipart):
 *       <ul>
 *         <li>kind 0: one {@code Choice};</li>
 *         <li>kind 1: {@code u16 part_count} (0..64), then {@code part_count} {@code Choice}s;</li>
 *       </ul></li>
 *   <li>{@code Choice}: {@code u8 kind}; kind 0 single: {@code i32 model}; kind 1 weighted:
 *       {@code i32 total} (&gt; 0), {@code u16 entry_count} (1..4096), entries
 *       {@code (i32 weight &gt; 0, i32 model)} whose weights sum to {@code total}.</li>
 * </ul>
 *
 * <p>Every model index must lie in {@code 0..model_count}. Parsing is strict and defensive: bad
 * input (bad ranges, non-finite floats, malformed UTF-8, oversized counts, trailing bytes) leaves the
 * previous table in place. Every successful replacement bumps {@link #version()} so shapers can drop
 * their per-state model caches.
 */
public final class HorizonModels {
    private static final AtomicLong VERSION = new AtomicLong();
    private static final Table EMPTY = new Table(Map.of(), new BakedModel[0], null);
    private static volatile Table TABLE = EMPTY;

    private HorizonModels() {}

    /**
     * The state model (variant or multipart choices) for a block-state key, or null when none has been
     * fed. When the exact state key misses, a bare block-id fallback key (the key before {@code [}) is
     * tried, so all-state feeds and default-key entries can answer states with properties.
     */
    public static StateModel lookup(String key) {
        if (key == null || key.isEmpty()) return null;
        StateModel model = TABLE.states.get(key);
        if (model != null) return model;
        int bracket = key.indexOf('[');
        if (bracket > 0) return TABLE.states.get(key.substring(0, bracket));
        return null;
    }

    /** The baked model at {@code index} of the current model table, or null when out of range. */
    public static BakedModel model(int index) {
        BakedModel[] models = TABLE.models;
        if (index < 0 || index >= models.length) return null;
        return models[index];
    }

    /** Bumped on every successful {@link #set(byte[])}; shapers compare it to clear their caches. */
    public static long version() {
        return VERSION.get();
    }

    /**
     * Horizon: the raw bytes of the currently installed model table, or null when none is installed.
     * Used by probes to restore the previous feed after installing a synthetic blob.
     */
    public static byte[] horizon$rawBytes() {
        byte[] raw = TABLE.raw;
        return raw != null ? raw.clone() : null;
    }

    /** Horizon: installs the empty model table again (probe helper), bumping {@link #version()}. */
    public static void horizon$clear() {
        TABLE = EMPTY;
        VERSION.incrementAndGet();
    }

    /**
     * Replaces the whole model table from encoded bytes. Returns false (and keeps the previous table
     * and version) when the blob is malformed.
     */
    public static boolean set(byte[] data) {
        if (data == null) return false;
        try {
            Table parsed = parse(data);
            TABLE = parsed;
            VERSION.incrementAndGet();
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }

    private static Table parse(byte[] data) throws Exception {
        ByteBuffer buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);
        if (buf.remaining() < 12) throw new IllegalArgumentException("block models: truncated header");
        int formatVersion = buf.getInt();
        if (formatVersion != 2 && formatVersion != 3) {
            throw new IllegalArgumentException("block models: unsupported version " + formatVersion);
        }
        int stateCount = buf.getInt();
        if (stateCount < 0 || stateCount > 65535) throw new IllegalArgumentException("block models: bad state count " + stateCount);
        int modelCount = buf.getInt();
        if (modelCount < 0 || modelCount > 65535) throw new IllegalArgumentException("block models: bad model count " + modelCount);
        // Every model needs at least its u16 quad count: 3 bytes in v3 (plus model flags), 2 in v2.
        int minModelBytes = formatVersion == 3 ? 3 : 2;
        if (modelCount > buf.remaining() / minModelBytes) throw new IllegalArgumentException("block models: model count exceeds buffer");

        List<BakedModel> models = new ArrayList<>(modelCount);
        for (int i = 0; i < modelCount; i++) models.add(readModel(buf, formatVersion));

        // Every state needs at least key_len(2) + key(1) + kind(1) + empty multipart part_count(2) = 6 bytes.
        if (stateCount > buf.remaining() / 6) throw new IllegalArgumentException("block models: state count exceeds buffer");
        Map<String, StateModel> states = new HashMap<>(Math.max(16, Math.min(stateCount, 1024) * 2));
        for (int i = 0; i < stateCount; i++) readState(buf, models, states);

        if (buf.hasRemaining()) throw new IllegalArgumentException("block models: trailing bytes");
        return new Table(Collections.unmodifiableMap(states), models.toArray(new BakedModel[0]), data.clone());
    }

    private static BakedModel readModel(ByteBuffer buf, int formatVersion) throws CharacterCodingException {
        int minModelBytes = formatVersion == 3 ? 3 : 2;
        if (buf.remaining() < minModelBytes) throw new IllegalArgumentException("block models: truncated quad count");
        int quadCount = buf.getShort() & 0xffff;
        if (quadCount > 4096) throw new IllegalArgumentException("block models: quad count above 4096");
        boolean ambientOcclusion = true;
        int minQuadBytes;
        if (formatVersion == 3) {
            if (buf.remaining() < 1) throw new IllegalArgumentException("block models: truncated model flags");
            int modelFlags = buf.get() & 0xff;
            if ((modelFlags & ~1) != 0) throw new IllegalArgumentException("block models: bad model flags " + modelFlags);
            ambientOcclusion = (modelFlags & 1) != 0;
            // v3 minimum quad size: sprite len(2) + sprite(>=1) + tint/cull/facing(3) + flags(1)
            // + block/sky light(2) + color(4) + 4 vertices(80) = 93.
            minQuadBytes = 93;
        } else {
            // v2 minimum quad size: sprite len(2) + sprite(>=1) + tint/cull/facing/shade(4)
            // + color(4) + 4 vertices(80) = 91.
            minQuadBytes = 91;
        }
        if (quadCount > buf.remaining() / minQuadBytes) throw new IllegalArgumentException("block models: quad count exceeds buffer");
        List<Quad> quads = new ArrayList<>(quadCount);
        for (int q = 0; q < quadCount; q++) quads.add(readQuad(buf, formatVersion));
        return new BakedModel(quads, ambientOcclusion);
    }

    private static Quad readQuad(ByteBuffer buf, int formatVersion) throws CharacterCodingException {
        String sprite = readString(buf);
        if (sprite.isEmpty()) throw new IllegalArgumentException("block models: empty sprite");
        boolean v3 = formatVersion == 3;
        if (buf.remaining() < (v3 ? 10 : 8)) throw new IllegalArgumentException("block models: truncated quad header");
        int tintIndex = buf.get();
        if (tintIndex < -1) throw new IllegalArgumentException("block models: tint index below -1");
        int cull = buf.get();
        if (cull < -1 || cull > 5) throw new IllegalArgumentException("block models: bad cull " + cull);
        int facing = buf.get();
        if (facing < 0 || facing > 5) throw new IllegalArgumentException("block models: bad facing " + facing);
        boolean shade;
        boolean ambientOcclusion = true;
        int blockLight = 0;
        int skyLight = 0;
        boolean hasLight = false;
        if (v3) {
            int flags = buf.get() & 0xff;
            if ((flags & ~3) != 0) throw new IllegalArgumentException("block models: bad quad flags " + flags);
            shade = (flags & 1) != 0;
            ambientOcclusion = (flags & 2) != 0;
            blockLight = buf.get() & 0xff;
            if (blockLight > 15) throw new IllegalArgumentException("block models: block light above 15: " + blockLight);
            skyLight = buf.get() & 0xff;
            if (skyLight > 15) throw new IllegalArgumentException("block models: sky light above 15: " + skyLight);
            hasLight = true;
        } else {
            int shadeByte = buf.get() & 0xff;
            if (shadeByte != 0 && shadeByte != 1) throw new IllegalArgumentException("block models: bad shade");
            shade = shadeByte == 1;
        }
        int color = buf.getInt();
        if (buf.remaining() < 80) throw new IllegalArgumentException("block models: truncated vertices");
        float[][] positions = new float[4][3];
        float[][] uv = new float[4][2];
        for (int v = 0; v < 4; v++) {
            for (int c = 0; c < 3; c++) {
                float f = buf.getFloat();
                if (!Float.isFinite(f)) throw new IllegalArgumentException("block models: non-finite position");
                positions[v][c] = f;
            }
            for (int c = 0; c < 2; c++) {
                float f = buf.getFloat();
                if (!Float.isFinite(f)) throw new IllegalArgumentException("block models: non-finite uv");
                uv[v][c] = f;
            }
        }
        return new Quad(sprite, tintIndex, cull, facing, shade, color, positions, uv,
            blockLight, skyLight, ambientOcclusion, hasLight);
    }

    private static void readState(ByteBuffer buf, List<BakedModel> models, Map<String, StateModel> states)
            throws CharacterCodingException {
        String key = readString(buf);
        if (key.isEmpty()) throw new IllegalArgumentException("block models: empty state key");
        if (states.containsKey(key)) throw new IllegalArgumentException("block models: duplicate state key " + key);
        if (buf.remaining() < 1) throw new IllegalArgumentException("block models: truncated state kind");
        int kind = buf.get() & 0xff;
        if (kind == 0) {
            Choice variant = readChoice(buf, models);
            states.put(key, new StateModel(variant, new Choice[0]));
        } else if (kind == 1) {
            if (buf.remaining() < 2) throw new IllegalArgumentException("block models: truncated part count");
            int partCount = buf.getShort() & 0xffff;
            if (partCount > 64) throw new IllegalArgumentException("block models: part count above 64");
            // A choice is at least kind(1) + single model index(4) = 5 bytes.
            if (partCount > buf.remaining() / 5) throw new IllegalArgumentException("block models: part count exceeds buffer");
            Choice[] parts = new Choice[partCount];
            for (int i = 0; i < partCount; i++) parts[i] = readChoice(buf, models);
            states.put(key, new StateModel(null, parts));
        } else {
            throw new IllegalArgumentException("block models: bad state kind " + kind);
        }
    }

    private static Choice readChoice(ByteBuffer buf, List<BakedModel> models) {
        if (buf.remaining() < 1) throw new IllegalArgumentException("block models: truncated choice kind");
        int kind = buf.get() & 0xff;
        if (kind == 0) {
            if (buf.remaining() < 4) throw new IllegalArgumentException("block models: truncated single model");
            int model = buf.getInt();
            if (model < 0 || model >= models.size()) throw new IllegalArgumentException("block models: bad model index " + model);
            BakedModel ref = models.get(model);
            return new Choice(false, model, 0, new int[0], new int[]{model}, new BakedModel[]{ref});
        } else if (kind == 1) {
            if (buf.remaining() < 6) throw new IllegalArgumentException("block models: truncated weighted choice");
            int total = buf.getInt();
            if (total <= 0) throw new IllegalArgumentException("block models: bad weighted total " + total);
            int entryCount = buf.getShort() & 0xffff;
            if (entryCount < 1 || entryCount > 4096) throw new IllegalArgumentException("block models: bad weighted entry count " + entryCount);
            // Each entry is weight(4) + model(4).
            if (entryCount > buf.remaining() / 8) throw new IllegalArgumentException("block models: weighted entry count exceeds buffer");
            int[] weights = new int[entryCount];
            int[] ids = new int[entryCount];
            BakedModel[] refs = new BakedModel[entryCount];
            long sum = 0L;
            for (int i = 0; i < entryCount; i++) {
                int weight = buf.getInt();
                int model = buf.getInt();
                if (weight <= 0) throw new IllegalArgumentException("block models: bad weight " + weight);
                if (model < 0 || model >= models.size()) throw new IllegalArgumentException("block models: bad model index " + model);
                sum += weight;
                if (sum > (long) total) throw new IllegalArgumentException("block models: weight sum exceeds total");
                weights[i] = weight;
                ids[i] = model;
                refs[i] = models.get(model);
            }
            if (sum != (long) total) throw new IllegalArgumentException("block models: weight sum mismatch");
            return new Choice(true, -1, total, weights, ids, refs);
        } else {
            throw new IllegalArgumentException("block models: bad choice kind " + kind);
        }
    }

    private static String readString(ByteBuffer buf) throws CharacterCodingException {
        if (buf.remaining() < 2) throw new IllegalArgumentException("block models: truncated string length");
        int len = buf.getShort() & 0xffff;
        if (len > buf.remaining()) throw new IllegalArgumentException("block models: truncated string");
        byte[] bytes = new byte[len];
        buf.get(bytes);
        if (len == 0) return "";
        CharsetDecoder decoder = StandardCharsets.UTF_8.newDecoder()
            .onMalformedInput(CodingErrorAction.REPORT)
            .onUnmappableCharacter(CodingErrorAction.REPORT);
        return decoder.decode(ByteBuffer.wrap(bytes)).toString();
    }

    /**
     * The state key matching {@code wire::block_model_key}: the block id when the state has no
     * properties, else {@code id[key=value,key=value...]} with properties sorted by name and values
     * serialized through {@link Property#getName(Comparable)}. Null or broken states give {@code ""}.
     */
    @SuppressWarnings({"rawtypes", "unchecked"})
    public static String key(BlockState state) {
        try {
            if (state == null || state.getBlock() == null) return "";
            String id = state.getBlock().horizon$id();
            if (id == null || id.isEmpty()) return "";
            Map<Property<?>, Comparable<?>> values = state.getValues();
            if (values == null || values.isEmpty()) return id;
            List<Map.Entry<Property<?>, Comparable<?>>> entries = new ArrayList<>(values.entrySet());
            entries.sort(Comparator.comparing(e -> {
                Property<?> p = e.getKey();
                if (p == null || p.getName() == null) return "";
                return p.getName();
            }));
            StringBuilder sb = new StringBuilder(id).append('[');
            boolean first = true;
            for (Map.Entry<Property<?>, Comparable<?>> entry : entries) {
                Property property = entry.getKey();
                Comparable value = entry.getValue();
                if (property == null || value == null) return "";
                String name = property.getName();
                if (name == null) return "";
                String valueName = property.getName(value);
                if (valueName == null) return "";
                if (!first) sb.append(',');
                first = false;
                sb.append(name).append('=').append(valueName);
            }
            sb.append(']');
            return sb.toString();
        } catch (Throwable t) {
            return "";
        }
    }

    private static final class Table {
        final Map<String, StateModel> states;
        final BakedModel[] models;
        final byte[] raw;

        Table(Map<String, StateModel> states, BakedModel[] models, byte[] raw) {
            this.states = states != null ? states : Map.of();
            this.models = models != null ? models : new BakedModel[0];
            this.raw = raw;
        }
    }

    /** One baked model: its quads in wire order and its model-level ambient-occlusion flag. */
    public static final class BakedModel {
        public final List<Quad> quads;
        public final boolean ambientOcclusion;

        BakedModel(List<Quad> quads, boolean ambientOcclusion) {
            this.quads = quads == null || quads.isEmpty() ? List.of() : List.copyOf(quads);
            this.ambientOcclusion = ambientOcclusion;
        }

        BakedModel(List<Quad> quads) {
            this(quads, true);
        }
    }

    /** One baked quad: sprite id, tint/cull/facing/shade flags, ARGB color, positions, UVs and v3 light/AO metadata. */
    public static final class Quad {
        public final String sprite;
        public final int tintIndex;
        public final int cull;
        public final int facing;
        public final boolean shade;
        public final int color;
        public final float[][] positions;
        public final float[][] uv;
        public final int blockLight;
        public final int skyLight;
        public final boolean ambientOcclusion;
        public final boolean hasLight;

        Quad(String sprite, int tintIndex, int cull, int facing, boolean shade, int color,
             float[][] positions, float[][] uv, int blockLight, int skyLight,
             boolean ambientOcclusion, boolean hasLight) {
            this.sprite = sprite;
            this.tintIndex = tintIndex;
            this.cull = cull;
            this.facing = facing;
            this.shade = shade;
            this.color = color;
            this.positions = positions;
            this.uv = uv;
            this.blockLight = blockLight;
            this.skyLight = skyLight;
            this.ambientOcclusion = ambientOcclusion;
            this.hasLight = hasLight;
        }

        Quad(String sprite, int tintIndex, int cull, int facing, boolean shade, int color,
             float[][] positions, float[][] uv) {
            this(sprite, tintIndex, cull, facing, shade, color, positions, uv, 0, 0, true, false);
        }
    }

    /**
     * One model choice: kind 0 single (consumes no random draw) or kind 1 weighted (draws
     * {@code random.nextInt(total)} and walks the entry weights).
     */
    public static final class Choice {
        public final boolean weighted;
        public final int model;
        public final int total;
        public final int[] weights;
        public final int[] models;
        private final BakedModel[] refs;

        Choice(boolean weighted, int model, int total, int[] weights, int[] models, BakedModel[] refs) {
            this.weighted = weighted;
            this.model = model;
            this.total = total;
            this.weights = weights != null ? weights : new int[0];
            this.models = models != null ? models : new int[0];
            this.refs = refs != null ? refs : new BakedModel[0];
        }

        /** Number of model entries (1 for a single choice, entry_count for a weighted one). */
        public int entryCount() {
            return this.refs.length;
        }

        /** The baked model of entry {@code entryIndex}, or null when out of range. */
        public BakedModel modelAt(int entryIndex) {
            if (entryIndex < 0 || entryIndex >= this.refs.length) return null;
            return this.refs[entryIndex];
        }

        /** The baked model for a model-table index (or entry index), or null when not in this choice. */
        public BakedModel modelFor(int index) {
            for (int i = 0; i < this.models.length && i < this.refs.length; i++) {
                if (this.models[i] == index) return this.refs[i];
            }
            if (index >= 0 && index < this.refs.length) return this.refs[index];
            return null;
        }

        private int pickIndex(RandomSource random) {
            if (!this.weighted) return 0;
            RandomSource r = random != null ? random : RandomSource.create(0L);
            int pick = r.nextInt(this.total);
            int acc = 0;
            for (int i = 0; i < this.weights.length; i++) {
                acc += this.weights[i];
                if (pick < acc) return i;
            }
            return this.weights.length > 0 ? this.weights.length - 1 : 0;
        }

        /** The model-table index selected for this draw (single consumes no random draw). */
        public int select(RandomSource random) {
            if (!this.weighted) return this.model;
            int i = this.pickIndex(random);
            if (i >= 0 && i < this.models.length) return this.models[i];
            return this.models.length > 0 ? this.models[this.models.length - 1] : -1;
        }

        /** The baked model selected for this draw (single consumes no random draw). */
        public BakedModel pickModel(RandomSource random) {
            int i = this.pickIndex(random);
            return i >= 0 && i < this.refs.length ? this.refs[i] : null;
        }
    }

    /** One state's choices: a single variant choice, or a list of multipart choices. */
    public static final class StateModel {
        public final Choice variant;
        public final Choice[] multipart;

        StateModel(Choice variant, Choice[] multipart) {
            this.variant = variant;
            this.multipart = multipart != null ? multipart : new Choice[0];
        }

        public boolean isMultipart() {
            return this.variant == null;
        }
    }
}
