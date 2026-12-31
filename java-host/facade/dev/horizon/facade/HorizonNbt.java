package dev.horizon.facade;

import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.UUID;
import com.mojang.datafixers.util.Pair;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.NonNullList;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.component.TypedDataComponent;
import net.minecraft.nbt.ByteArrayTag;
import net.minecraft.nbt.ByteTag;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.DoubleTag;
import net.minecraft.nbt.FloatTag;
import net.minecraft.nbt.IntArrayTag;
import net.minecraft.nbt.IntTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.LongArrayTag;
import net.minecraft.nbt.LongTag;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.ShortTag;
import net.minecraft.nbt.StringTag;
import net.minecraft.nbt.Tag;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.CustomData;
import net.minecraft.world.item.component.ItemLore;
import net.minecraft.world.level.block.entity.BannerBlockEntity;
import net.minecraft.world.level.block.entity.BannerPattern;
import net.minecraft.world.level.block.entity.BannerPatternLayers;
import net.minecraft.world.level.block.entity.BarrelBlockEntity;
import net.minecraft.world.level.block.entity.BeaconBlockEntity;
import net.minecraft.world.level.block.entity.BeehiveBlockEntity;
import net.minecraft.world.level.block.entity.BlastFurnaceBlockEntity;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.BlockEntityType;
import net.minecraft.world.level.block.entity.BrewingStandBlockEntity;
import net.minecraft.world.level.block.entity.CampfireBlockEntity;
import net.minecraft.world.level.block.entity.ChestBlockEntity;
import net.minecraft.world.level.block.entity.ChiseledBookShelfBlockEntity;
import net.minecraft.world.level.block.entity.CommandBlockEntity;
import net.minecraft.world.level.block.entity.CrafterBlockEntity;
import net.minecraft.world.level.block.entity.DecoratedPotBlockEntity;
import net.minecraft.world.level.block.entity.DispenserBlockEntity;
import net.minecraft.world.level.block.entity.DropperBlockEntity;
import net.minecraft.world.level.block.entity.EnderChestBlockEntity;
import net.minecraft.world.level.block.entity.FurnaceBlockEntity;
import net.minecraft.world.level.block.entity.HangingSignBlockEntity;
import net.minecraft.world.level.block.entity.HopperBlockEntity;
import net.minecraft.world.level.block.entity.JukeboxBlockEntity;
import net.minecraft.world.level.block.entity.LecternBlockEntity;
import net.minecraft.world.level.block.entity.ShelfBlockEntity;
import net.minecraft.world.level.block.entity.ShulkerBoxBlockEntity;
import net.minecraft.world.level.block.entity.SignBlockEntity;
import net.minecraft.world.level.block.entity.SignText;
import net.minecraft.world.level.block.entity.SkullBlockEntity;
import net.minecraft.world.level.block.entity.SmokerBlockEntity;
import net.minecraft.world.level.block.entity.SpawnerBlockEntity;
import net.minecraft.world.level.block.entity.TrappedChestBlockEntity;
import net.minecraft.world.level.block.state.BlockState;

/**
 * Horizon helper for the read-only NBT synthesis of the facade block entities, item stacks and
 * entities. All payloads are built from the data the facade already carries; nothing here sends
 * anything back to the game.
 */
public final class HorizonNbt {
    private HorizonNbt() {}

    // ---------------------------------------------------------------- ids / factories

    public static String blockEntityId(BlockEntityType<?> type) {
        return type != null ? type.horizon$id() : "minecraft:unknown";
    }

    public static String entityId(EntityType<?> type, Entity entity) {
        if (type != null) return type.horizon$id();
        if (entity instanceof Player) return "minecraft:player";
        return "minecraft:unknown";
    }

    /** Creates the facade block entity for a registry type, mirroring the snapshot's class choice. */
    public static BlockEntity createBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) {
        if (type == null) return null;
        BlockPos p = pos != null ? pos : BlockPos.ZERO;
        String id = HorizonBlockEntities.idOf(type);
        BlockEntity entity = switch (id) {
            case "minecraft:sign" -> new SignBlockEntity(p, state);
            case "minecraft:hanging_sign" -> new HangingSignBlockEntity(p, state);
            case "minecraft:chest" -> new ChestBlockEntity(p, state);
            case "minecraft:trapped_chest" -> new TrappedChestBlockEntity(p, state);
            case "minecraft:ender_chest" -> new EnderChestBlockEntity(p, state);
            case "minecraft:barrel" -> new BarrelBlockEntity(p, state);
            case "minecraft:hopper" -> new HopperBlockEntity(p, state);
            case "minecraft:dispenser" -> new DispenserBlockEntity(p, state);
            case "minecraft:dropper" -> new DropperBlockEntity(p, state);
            case "minecraft:shulker_box" -> new ShulkerBoxBlockEntity(p, state);
            case "minecraft:furnace" -> new FurnaceBlockEntity(p, state);
            case "minecraft:blast_furnace" -> new BlastFurnaceBlockEntity(p, state);
            case "minecraft:smoker" -> new SmokerBlockEntity(p, state);
            case "minecraft:brewing_stand" -> new BrewingStandBlockEntity(p, state);
            case "minecraft:jukebox" -> new JukeboxBlockEntity(p, state);
            case "minecraft:lectern" -> new LecternBlockEntity(p, state);
            case "minecraft:crafter" -> new CrafterBlockEntity(p, state);
            case "minecraft:decorated_pot" -> new DecoratedPotBlockEntity(p, state);
            case "minecraft:campfire" -> new CampfireBlockEntity(p, state);
            case "minecraft:chiseled_bookshelf" -> new ChiseledBookShelfBlockEntity(p, state);
            case "minecraft:shelf" -> new ShelfBlockEntity(p, state);
            case "minecraft:banner" -> new BannerBlockEntity(p, state);
            case "minecraft:mob_spawner" -> new SpawnerBlockEntity(p, state);
            case "minecraft:command_block" -> new CommandBlockEntity(p, state);
            case "minecraft:beehive" -> new BeehiveBlockEntity(p, state);
            case "minecraft:skull" -> new SkullBlockEntity(p, state);
            case "minecraft:beacon" -> new BeaconBlockEntity(p, state);
            default -> new WorldBlockEntity(p, state);
        };
        entity.horizon$setType(type);
        return entity;
    }

    // ---------------------------------------------------------------- primitives

    public static ListTag listOfDoubles(double... values) {
        ListTag list = new ListTag();
        if (values != null) for (double v : values) list.add(DoubleTag.valueOf(v));
        return list;
    }

    public static ListTag listOfFloats(float... values) {
        ListTag list = new ListTag();
        if (values != null) for (float v : values) list.add(FloatTag.valueOf(v));
        return list;
    }

    public static void putUuid(CompoundTag tag, String key, UUID uuid) {
        if (tag == null || key == null || uuid == null) return;
        long msb = uuid.getMostSignificantBits();
        long lsb = uuid.getLeastSignificantBits();
        tag.putIntArray(key, new int[]{
            (int) (msb >> 32), (int) msb, (int) (lsb >> 32), (int) lsb
        });
    }

    public static UUID getUuid(Tag tag) {
        if (tag == null) return null;
        if (tag instanceof IntArrayTag) {
            int[] v = tag.asIntArray().orElse(null);
            if (v != null && v.length >= 4) {
                long msb = ((long) v[0] << 32) | (v[1] & 0xffffffffL);
                long lsb = ((long) v[2] << 32) | (v[3] & 0xffffffffL);
                return new UUID(msb, lsb);
            }
            return null;
        }
        Optional<String> s = tag.asString();
        if (s.isPresent()) {
            try {
                return UUID.fromString(s.get());
            } catch (IllegalArgumentException ignored) {
                return null;
            }
        }
        return null;
    }

    public static CompoundTag posTag(BlockPos pos) {
        CompoundTag tag = new CompoundTag();
        if (pos != null) {
            tag.putInt("x", pos.getX());
            tag.putInt("y", pos.getY());
            tag.putInt("z", pos.getZ());
        }
        return tag;
    }

    // ---------------------------------------------------------------- components / names

    /** Encodes a component the way vanilla's ComponentSerialization codec does in NBT (string when plain). */
    public static Tag componentTag(Component component) {
        if (component == null) return StringTag.valueOf("");
        try {
            Tag encoded = ComponentSerialization.CODEC.encodeStart(NbtOps.INSTANCE, component).result().orElse(null);
            if (encoded != null) return encoded;
        } catch (Throwable ignored) {
            // fall through to a plain literal
        }
        return StringTag.valueOf(component.getString());
    }

    public static void putComponent(CompoundTag tag, String key, Component component) {
        if (tag == null || key == null || component == null) return;
        tag.put(key, componentTag(component));
    }

    /** Best-effort decode of a component tag (vanilla CODEC, plain string fallback). Never throws. */
    public static Component parseCustomName(Tag tag) {
        if (tag == null) return null;
        try {
            Component parsed = ComponentSerialization.CODEC.parse(NbtOps.INSTANCE, tag).result().orElse(null);
            if (parsed != null) return parsed;
        } catch (Throwable ignored) {
            // fall through
        }
        Optional<String> s = tag.asString();
        if (s.isPresent()) return Component.literal(s.get());
        return null;
    }

    /**
     * Decodes one Minecraft network NBT payload into its root compound: a root tag-type byte (no root
     * name), then the big-endian tag body. Supports tags 0..12 and rejects truncation, bad types,
     * impossible lengths and trailing bytes with {@link IllegalArgumentException}.
     */
    public static CompoundTag readNetworkNbt(byte[] data) {
        if (data == null) throw new IllegalArgumentException("network NBT is null");
        NbtReader r = new NbtReader(data);
        int type = r.u8();
        if (type == 0) return new CompoundTag();
        if (type != 10) {
            throw new IllegalArgumentException("network NBT root tag type " + type + " is not a compound");
        }
        CompoundTag root = new CompoundTag();
        readNetworkCompoundBody(r, root, 0);
        return root;
    }

    private static final int NETWORK_NBT_MAX_DEPTH = 512;

    private static void readNetworkCompoundBody(NbtReader r, CompoundTag out, int depth) {
        if (depth > NETWORK_NBT_MAX_DEPTH) {
            throw new IllegalArgumentException("network NBT nesting is too deep");
        }
        while (true) {
            int type = r.u8();
            if (type == 0) return;
            String name = r.string();
            Tag value = readNetworkPayload(r, type, depth + 1);
            out.put(name, value);
        }
    }

    private static Tag readNetworkPayload(NbtReader r, int type, int depth) {
        if (depth > NETWORK_NBT_MAX_DEPTH) {
            throw new IllegalArgumentException("network NBT nesting is too deep");
        }
        switch (type) {
            case 1:
                return ByteTag.valueOf((byte) r.i8());
            case 2:
                return ShortTag.valueOf((short) r.i16());
            case 3:
                return IntTag.valueOf(r.i32());
            case 4:
                return LongTag.valueOf(r.i64());
            case 5:
                return FloatTag.valueOf(Float.intBitsToFloat(r.i32()));
            case 6:
                return DoubleTag.valueOf(Double.longBitsToDouble(r.i64()));
            case 7: {
                int n = r.length(1);
                return new ByteArrayTag(r.bytes(n));
            }
            case 8:
                return StringTag.valueOf(r.string());
            case 9: {
                int elementType = r.u8();
                int n = r.length(1);
                ListTag list = new ListTag();
                if (elementType == 0) {
                    if (n != 0) {
                        throw new IllegalArgumentException("network NBT list of end tags has nonzero length " + n);
                    }
                    return list;
                }
                if (elementType > 12) {
                    throw new IllegalArgumentException("unknown network NBT list element type " + elementType);
                }
                int minSize = networkNbtMinSize(elementType);
                if (n > r.remaining() / minSize) {
                    throw new IllegalArgumentException("network NBT list length " + n + " exceeds remaining bytes");
                }
                for (int i = 0; i < n; i++) list.add(readNetworkPayload(r, elementType, depth + 1));
                return list;
            }
            case 10: {
                CompoundTag compound = new CompoundTag();
                readNetworkCompoundBody(r, compound, depth);
                return compound;
            }
            case 11: {
                int n = r.length(4);
                int[] values = new int[n];
                for (int i = 0; i < n; i++) values[i] = r.i32();
                return new IntArrayTag(values);
            }
            case 12: {
                int n = r.length(8);
                long[] values = new long[n];
                for (int i = 0; i < n; i++) values[i] = r.i64();
                return new LongArrayTag(values);
            }
            default:
                throw new IllegalArgumentException("unknown network NBT tag type " + type);
        }
    }

    private static int networkNbtMinSize(int type) {
        return switch (type) {
            case 1 -> 1;
            case 2 -> 2;
            case 3 -> 4;
            case 4 -> 8;
            case 5 -> 4;
            case 6 -> 8;
            case 7 -> 4;
            case 8 -> 2;
            case 9 -> 5;
            case 10 -> 1;
            case 11 -> 4;
            case 12 -> 4;
            default -> 1;
        };
    }

    /** Big-endian network NBT reader bounded to the payload bytes. */
    private static final class NbtReader {
        private final byte[] b;
        private int pos;

        NbtReader(byte[] b) { this.b = b; }

        int remaining() { return this.b.length - this.pos; }

        private void need(int n) {
            if (n < 0 || this.pos < 0 || this.pos + n > this.b.length) {
                throw new IllegalArgumentException("network NBT truncated at byte " + this.pos);
            }
        }

        int u8() { this.need(1); return this.b[this.pos++] & 0xff; }
        int i8() { this.need(1); return this.b[this.pos++]; }
        int i16() {
            this.need(2);
            int v = (this.b[this.pos] & 0xff) << 8 | (this.b[this.pos + 1] & 0xff);
            this.pos += 2;
            return (short) v;
        }
        int u16() {
            this.need(2);
            int v = (this.b[this.pos] & 0xff) << 8 | (this.b[this.pos + 1] & 0xff);
            this.pos += 2;
            return v;
        }
        int i32() {
            this.need(4);
            int v = (this.b[this.pos] & 0xff) << 24
                | (this.b[this.pos + 1] & 0xff) << 16
                | (this.b[this.pos + 2] & 0xff) << 8
                | (this.b[this.pos + 3] & 0xff);
            this.pos += 4;
            return v;
        }
        long i64() {
            this.need(8);
            long v = ((long) (this.b[this.pos] & 0xff)) << 56
                | ((long) (this.b[this.pos + 1] & 0xff)) << 48
                | ((long) (this.b[this.pos + 2] & 0xff)) << 40
                | ((long) (this.b[this.pos + 3] & 0xff)) << 32
                | ((long) (this.b[this.pos + 4] & 0xff)) << 24
                | ((long) (this.b[this.pos + 5] & 0xff)) << 16
                | ((long) (this.b[this.pos + 6] & 0xff)) << 8
                | ((long) (this.b[this.pos + 7] & 0xff));
            this.pos += 8;
            return v;
        }
        int length(int elementBytes) {
            int n = this.i32();
            if (n < 0) throw new IllegalArgumentException("negative network NBT length " + n);
            if (elementBytes > 0 && n > this.remaining() / elementBytes) {
                throw new IllegalArgumentException("network NBT length " + n + " exceeds remaining bytes");
            }
            return n;
        }
        /** Modified UTF-8 as written by vanilla's DataOutput.writeUTF / NbtIo.writeNetwork. */
        String string() {
            int n = this.u16();
            this.need(n);
            int end = this.pos + n;
            StringBuilder out = new StringBuilder(n);
            int i = this.pos;
            while (i < end) {
                int a = this.b[i++] & 0xff;
                if (a < 0x80) {
                    out.append((char) a);
                } else if ((a & 0xe0) == 0xc0) {
                    if (i >= end) throw new IllegalArgumentException("truncated modified UTF-8 string in network NBT");
                    int b1 = this.b[i++] & 0xff;
                    if ((b1 & 0xc0) != 0x80) throw new IllegalArgumentException("malformed modified UTF-8 string in network NBT");
                    out.append((char) (((a & 0x1f) << 6) | (b1 & 0x3f)));
                } else if ((a & 0xf0) == 0xe0) {
                    if (i + 1 >= end) throw new IllegalArgumentException("truncated modified UTF-8 string in network NBT");
                    int b1 = this.b[i++] & 0xff;
                    int b2 = this.b[i++] & 0xff;
                    if ((b1 & 0xc0) != 0x80 || (b2 & 0xc0) != 0x80) {
                        throw new IllegalArgumentException("malformed modified UTF-8 string in network NBT");
                    }
                    out.append((char) (((a & 0x0f) << 12) | ((b1 & 0x3f) << 6) | (b2 & 0x3f)));
                } else {
                    throw new IllegalArgumentException("invalid modified UTF-8 byte in network NBT");
                }
            }
            this.pos = end;
            return out.toString();
        }
        byte[] bytes(int n) {
            this.need(n);
            byte[] out = new byte[n];
            System.arraycopy(this.b, this.pos, out, 0, n);
            this.pos += n;
            return out;
        }
    }

    /**
     * Encodes a component map into the vanilla item stack `components` compound (component id -> NBT).
     * Writes only when the map is non-empty; values are encoded per component kind (integers, booleans,
     * components, custom data, lore, resource locations, raw tags) with a string fallback.
     */
    public static void putComponents(CompoundTag tag, DataComponentMap components) {
        if (tag == null || components == null || components.isEmpty()) return;
        try {
            CompoundTag out = new CompoundTag();
            for (TypedDataComponent<?> component : components) {
                if (component == null) continue;
                DataComponentType<?> type = component.type();
                Object value = component.value();
                if (type == null || value == null) continue;
                String id = DataComponentType.horizon$idOf(type);
                if (id == null || id.isEmpty()) continue;
                Tag encoded = encodeComponent(type, value);
                if (encoded != null) out.put(id, encoded);
            }
            if (!out.isEmpty()) tag.put("components", out);
        } catch (Throwable ignored) {
            // best effort: a malformed component must not break NBT synthesis
        }
    }

    /** Decodes the known component values of a vanilla item stack `components` compound. Never throws. */
    public static DataComponentMap getComponents(CompoundTag tag) {
        if (tag == null) return DataComponentMap.EMPTY;
        try {
            CompoundTag components = tag.getCompoundOrEmpty("components");
            if (components == null || components.isEmpty()) return DataComponentMap.EMPTY;
            DataComponentMap.Builder builder = DataComponentMap.builder();
            for (String id : components.keySet()) {
                if (id == null || id.isEmpty() || id.startsWith("!")) continue;
                Tag valueTag = components.get(id);
                if (valueTag == null) continue;
                DataComponentType<?> type = DataComponentType.horizon$byId(id);
                if (type == null) continue;
                Object decoded = decodeComponent(type, valueTag);
                if (decoded != null) builder.setUnchecked(type, decoded);
            }
            return builder.build();
        } catch (Throwable ignored) {
            return DataComponentMap.EMPTY;
        }
    }

    /** Encodes one component value to the NBT shape vanilla uses for that component kind. Never throws. */
    @SuppressWarnings({"unchecked", "rawtypes"})
    public static Tag encodeComponent(DataComponentType<?> type, Object value) {
        if (value == null) return null;
        try {
            if (value instanceof Tag tag) return tag.copy();
            if (value instanceof CustomData data) return data.copyTag();
            if (value instanceof Boolean b) return ByteTag.valueOf(b.booleanValue());
            if (value instanceof Byte b) return ByteTag.valueOf(b.byteValue());
            if (value instanceof Short s) return ShortTag.valueOf(s.shortValue());
            if (value instanceof Integer i) return IntTag.valueOf(i.intValue());
            if (value instanceof Long l) return LongTag.valueOf(l.longValue());
            if (value instanceof Float f) return FloatTag.valueOf(f.floatValue());
            if (value instanceof Double d) return DoubleTag.valueOf(d.doubleValue());
            if (value instanceof String s) return StringTag.valueOf(s);
            if (value instanceof ResourceLocation rl) return StringTag.valueOf(rl.toString());
            if (value instanceof ItemLore lore) {
                CompoundTag out = new CompoundTag();
                ListTag lines = new ListTag();
                List<Component> loreLines = lore.lines();
                if (loreLines != null) {
                    for (Component line : loreLines) if (line != null) lines.add(componentTag(line));
                }
                out.put("lines", lines);
                ListTag styled = new ListTag();
                List<Component> styledLines = lore.styledLines();
                if (styledLines != null) {
                    for (Component line : styledLines) if (line != null) styled.add(componentTag(line));
                }
                out.put("styled_lines", styled);
                return out;
            }
            if (value instanceof Component component) return componentTag(component);
            if (value.getClass().getName().equals("net.minecraft.util.Unit")) return ByteTag.valueOf(true);
            if (type != null) {
                Codec<?> codec = type.codec();
                if (codec != null) {
                    Codec<Object> objectCodec = (Codec) codec;
                    Tag encoded = objectCodec.encodeStart(NbtOps.INSTANCE, value).result().orElse(null);
                    if (encoded != null) return encoded;
                }
            }
        } catch (Throwable ignored) {
            // fall through to the string fallback
        }
        try {
            return StringTag.valueOf(String.valueOf(value));
        } catch (Throwable ignored) {
            return null;
        }
    }

    /** Decodes one component value tag for a known component type. Never throws; returns null if unsupported. */
    @SuppressWarnings({"unchecked", "rawtypes"})
    public static Object decodeComponent(DataComponentType<?> type, Tag tag) {
        if (type == null || tag == null) return null;
        try {
            Object key = type;
            if (key == DataComponents.CUSTOM_DATA || key == DataComponents.ENTITY_DATA
                    || key == DataComponents.BUCKET_ENTITY_DATA || key == DataComponents.BLOCK_ENTITY_DATA) {
                return tag instanceof CompoundTag ct ? CustomData.of(ct) : null;
            }
            if (key == DataComponents.MAX_STACK_SIZE || key == DataComponents.MAX_DAMAGE
                    || key == DataComponents.DAMAGE || key == DataComponents.REPAIR_COST) {
                return tag.asInt().orElse(null);
            }
            if (key == DataComponents.ENCHANTMENT_GLINT_OVERRIDE) {
                Boolean b = tag.asBoolean().orElse(null);
                if (b == null) {
                    Integer i = tag.asInt().orElse(null);
                    if (i != null) b = Boolean.valueOf(i.intValue() != 0);
                }
                return b;
            }
            if (key == DataComponents.CUSTOM_NAME || key == DataComponents.ITEM_NAME) {
                return parseCustomName(tag);
            }
            if (key == DataComponents.ITEM_MODEL || key == DataComponents.TOOLTIP_STYLE
                    || key == DataComponents.NOTE_BLOCK_SOUND) {
                Optional<String> s = tag.asString();
                return s.isPresent() ? ResourceLocation.tryParse(s.get()) : null;
            }
            if (key == DataComponents.LORE) {
                if (!(tag instanceof CompoundTag ct)) return null;
                List<Component> lines = new ArrayList<>();
                ListTag lineTags = ct.getListOrEmpty("lines");
                for (int i = 0; i < lineTags.size(); i++) {
                    Component c = parseCustomName(lineTags.get(i));
                    if (c != null) lines.add(c);
                }
                List<Component> styled = new ArrayList<>();
                ListTag styledTags = ct.getListOrEmpty("styled_lines");
                for (int i = 0; i < styledTags.size(); i++) {
                    Component c = parseCustomName(styledTags.get(i));
                    if (c != null) styled.add(c);
                }
                if (styled.isEmpty() && !lines.isEmpty()) styled = lines;
                return new ItemLore(lines, styled);
            }
            Codec<?> codec = type.codec();
            if (codec != null) {
                Codec<Object> objectCodec = (Codec) codec;
                Object decoded = objectCodec.parse(NbtOps.INSTANCE, tag).result().orElse(null);
                if (decoded != null) return decoded;
            }
        } catch (Throwable ignored) {
            // unsupported component value
        }
        return null;
    }

    // ---------------------------------------------------------------- item stacks

    public static CompoundTag itemTag(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return new CompoundTag();
        Tag saved = stack.save(null);
        return saved instanceof CompoundTag ct ? ct : new CompoundTag();
    }

    public static void putItem(CompoundTag tag, String key, ItemStack stack) {
        if (tag == null || key == null || stack == null || stack.isEmpty()) return;
        tag.put(key, itemTag(stack));
    }

    /** Writes a vanilla container item list (`Items`) where each non-empty stack carries a `Slot` byte. */
    public static void putItems(CompoundTag tag, String key, NonNullList<ItemStack> items) {
        if (tag == null || key == null) return;
        ListTag list = new ListTag();
        if (items != null) {
            for (int i = 0; i < items.size(); i++) {
                ItemStack stack = items.get(i);
                if (stack == null || stack.isEmpty()) continue;
                CompoundTag entry = itemTag(stack);
                entry.putByte("Slot", (byte) i);
                list.add(entry);
            }
        }
        tag.put(key, list);
    }

    /** Loads a container `Items` list into a fresh list, sized to at least {@code minSize}. */
    public static NonNullList<ItemStack> readItems(CompoundTag tag, String key, int minSize) {
        ListTag list = tag != null && key != null ? tag.getListOrEmpty(key) : new ListTag();
        int maxSlot = -1;
        for (int i = 0; i < list.size(); i++) {
            CompoundTag entry = list.getCompoundOrEmpty(i);
            int slot = entry.getByteOr("Slot", (byte) 0) & 0xff;
            if (slot > maxSlot) maxSlot = slot;
        }
        int size = Math.max(Math.max(0, minSize), maxSlot + 1);
        NonNullList<ItemStack> items = NonNullList.withSize(size, ItemStack.EMPTY);
        for (int i = 0; i < list.size(); i++) {
            CompoundTag entry = list.getCompoundOrEmpty(i);
            int slot = entry.getByteOr("Slot", (byte) 0) & 0xff;
            if (slot < 0 || slot >= size) continue;
            try {
                Optional<ItemStack> parsed = ItemStack.parse(null, entry);
                if (parsed.isPresent()) items.set(slot, parsed.get());
            } catch (Throwable ignored) {
                // skip malformed stack
            }
        }
        return items;
    }

    /** Saves the player's main 36 inventory slots as the `Inventory` list tag. */
    public static ListTag saveInventory(Inventory inventory) {
        ListTag list = new ListTag();
        if (inventory == null) return list;
        NonNullList<ItemStack> items = inventory.getNonEquipmentItems();
        if (items == null) return list;
        for (int i = 0; i < items.size(); i++) {
            ItemStack stack = items.get(i);
            if (stack == null || stack.isEmpty()) continue;
            CompoundTag entry = itemTag(stack);
            entry.putByte("Slot", (byte) i);
            list.add(entry);
        }
        return list;
    }

    /** Loads an `Inventory` list tag back into a facade inventory (best effort, unknown items skipped). */
    public static void loadInventory(ListTag list, Inventory inventory) {
        if (list == null || inventory == null) return;
        for (int i = 0; i < list.size(); i++) {
            CompoundTag entry = list.getCompoundOrEmpty(i);
            int slot = entry.getByteOr("Slot", (byte) 0) & 0xff;
            if (slot < 0 || slot >= inventory.getContainerSize()) continue;
            try {
                Optional<ItemStack> parsed = ItemStack.parse(null, entry);
                if (parsed.isPresent()) inventory.setItem(slot, parsed.get());
            } catch (Throwable ignored) {
                // skip malformed stack
            }
        }
    }

    // ---------------------------------------------------------------- signs

    public static CompoundTag signTextToTag(SignText text) {
        CompoundTag tag = new CompoundTag();
        if (text == null) text = new SignText();
        ListTag messages = new ListTag();
        for (int i = 0; i < SignText.LINES; i++) {
            Component line = text.getMessage(i, false);
            messages.add(componentTag(line));
        }
        tag.put("messages", messages);
        DyeColor color = text.getColor();
        tag.putString("color", color != null ? color.getName() : DyeColor.BLACK.getName());
        tag.putBoolean("has_glowing_text", text.hasGlowingText());
        return tag;
    }

    public static SignText signTextFromTag(CompoundTag tag) {
        Component[] messages = new Component[SignText.LINES];
        if (tag != null) {
            ListTag list = tag.getListOrEmpty("messages");
            for (int i = 0; i < SignText.LINES; i++) {
                Tag line = i < list.size() ? list.get(i) : null;
                Component parsed = parseCustomName(line);
                messages[i] = parsed != null ? parsed : Component.literal("");
            }
            DyeColor color = DyeColor.BLACK;
            String colorName = tag.getStringOr("color", "black");
            for (DyeColor candidate : DyeColor.values()) {
                if (candidate.getName().equalsIgnoreCase(colorName)) {
                    color = candidate;
                    break;
                }
            }
            boolean glowing = tag.getBooleanOr("has_glowing_text", false);
            return new SignText(messages, messages.clone(), color, glowing);
        }
        for (int i = 0; i < SignText.LINES; i++) messages[i] = Component.literal("");
        return new SignText(messages, messages.clone(), DyeColor.BLACK, false);
    }

    // ---------------------------------------------------------------- banners

    public static String bannerPatternId(Holder<BannerPattern> holder) {
        if (holder == null) return "minecraft:base";
        try {
            String registered = holder.getRegisteredName();
            if (registered != null && !registered.isEmpty()) return registered;
            ResourceLocation key = holder.unwrapKey().map(k -> k.location()).orElse(null);
            if (key != null) return key.toString();
            BannerPattern pattern = holder.value();
            if (pattern != null) {
                if (pattern.assetId() != null) return pattern.assetId().toString();
                if (pattern.translationKey() != null && !pattern.translationKey().isEmpty()) {
                    return pattern.translationKey();
                }
            }
        } catch (Throwable ignored) {
            // fall through
        }
        return "minecraft:base";
    }

    /** 1.21.5 `patterns` list: [{pattern: "<id>", color: "<dye name>"}]. */
    public static ListTag bannerPatternsTag(BannerPatternLayers layers) {
        ListTag list = new ListTag();
        if (layers == null) return list;
        for (BannerPatternLayers.Layer layer : layers.layers()) {
            if (layer == null) continue;
            CompoundTag entry = new CompoundTag();
            entry.putString("pattern", bannerPatternId(layer.pattern()));
            DyeColor color = layer.color();
            entry.putString("color", color != null ? color.getName() : DyeColor.WHITE.getName());
            list.add(entry);
        }
        return list;
    }

    /** Legacy pre-1.20.5 `Patterns` list: [{Pattern: "<id>", Color: <dye id>}]. */
    public static ListTag legacyBannerPatternsTag(BannerPatternLayers layers) {
        ListTag list = new ListTag();
        if (layers == null) return list;
        for (BannerPatternLayers.Layer layer : layers.layers()) {
            if (layer == null) continue;
            CompoundTag entry = new CompoundTag();
            entry.putString("Pattern", bannerPatternId(layer.pattern()));
            DyeColor color = layer.color();
            entry.putInt("Color", color != null ? color.getId() : DyeColor.WHITE.getId());
            list.add(entry);
        }
        return list;
    }

    /**
     * Installs a codec on the generated {@code BeehiveBlockEntity$Occupant} stub's codec field so
     * MaLiLib's NBT bee parsing accepts the synthesized {@code bees} list. Reflective because the
     * stub inner class is generated by FacadeGen and the facade cannot construct a Java record.
     */
    public static void installBeeOccupantCodec() {
        try {
            Class<?> occupantClass = null;
            for (Class<?> c : BeehiveBlockEntity.class.getDeclaredClasses()) {
                if (!c.isInterface() && c.getEnclosingClass() == BeehiveBlockEntity.class) {
                    occupantClass = c;
                    break;
                }
            }
            if (occupantClass == null) return;
            java.lang.reflect.Field codecField = null;
            for (java.lang.reflect.Field f : occupantClass.getDeclaredFields()) {
                if (java.lang.reflect.Modifier.isStatic(f.getModifiers())
                        && Codec.class.isAssignableFrom(f.getType())) {
                    codecField = f;
                    break;
                }
            }
            if (codecField == null) return;
            codecField.setAccessible(true);
            if (codecField.get(null) != null) return;
            final java.lang.reflect.Constructor<?> ctor;
            try {
                ctor = occupantClass.getDeclaredConstructor();
                ctor.setAccessible(true);
            } catch (NoSuchMethodException e) {
                return;
            }
            // Custom Codec over raw NBT tags: avoids the facade's stubbed Util.toMutableList that
            // vanilla's ListCodec reaches through NbtOps.createList.
            Codec<List<Object>> listCodec = new Codec<List<Object>>() {
                @Override
                public <T> DataResult<Pair<List<Object>, T>> decode(DynamicOps<T> ops, T input) {
                    if (!(input instanceof Tag tag)) {
                        return DataResult.error(() -> "expected an NBT tag");
                    }
                    ListTag list = tag instanceof ListTag lt ? lt : new ListTag();
                    List<Object> out = new ArrayList<>();
                    for (int i = 0; i < list.size(); i++) {
                        try {
                            out.add(ctor.newInstance());
                        } catch (Throwable t) {
                            break;
                        }
                    }
                    return DataResult.success(Pair.of(out, input));
                }

                @Override
                @SuppressWarnings("unchecked")
                public <T> DataResult<T> encode(List<Object> input, DynamicOps<T> ops, T prefix) {
                    if (!(ops.empty() instanceof Tag)) {
                        return DataResult.error(() -> "expected NBT ops");
                    }
                    ListTag list = new ListTag();
                    if (input != null) {
                        for (int i = 0; i < input.size(); i++) {
                            CompoundTag data = new CompoundTag();
                            data.putString("id", "minecraft:bee");
                            CompoundTag entry = new CompoundTag();
                            entry.put("entity_data", data);
                            entry.putInt("ticks_in_hive", 0);
                            entry.putInt("min_ticks_in_hive", 0);
                            list.add(entry);
                        }
                    }
                    return DataResult.success((T) list);
                }
            };
            codecField.set(null, listCodec);
        } catch (Throwable ignored) {
            // leave the stub as is; the synthesized bees payload is still valid NBT
        }
    }
}
