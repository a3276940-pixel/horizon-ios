package dev.horizon.facade;

import com.mojang.authlib.GameProfile;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.function.Predicate;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.player.RemotePlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.Registry;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.npc.Villager;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.LightLayer;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.entity.BannerBlockEntity;
import net.minecraft.world.level.block.entity.BannerPattern;
import net.minecraft.world.level.block.entity.BannerPatternLayers;
import net.minecraft.world.level.block.entity.BaseContainerBlockEntity;
import net.minecraft.world.level.block.entity.BeaconBlockEntity;
import net.minecraft.world.level.block.entity.BeehiveBlockEntity;
import net.minecraft.world.level.block.entity.BlastFurnaceBlockEntity;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.BlockEntityType;
import net.minecraft.world.level.block.entity.BrewingStandBlockEntity;
import net.minecraft.world.level.block.entity.BarrelBlockEntity;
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
import net.minecraft.world.level.entity.EntityTypeTest;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;

/**
 * The facade's world data: an immutable snapshot parsed from Horizon's {@code Bridge.WORLD} buffer
 * (crates/horizon-java-host/src/wire.rs). It covers a 5×5 chunk region (80×80 blocks) around the
 * player and the entities within 64 blocks; blocks, light and biomes outside the region or in
 * unloaded chunks read as air, zero light and the empty biome placeholder. Parsing builds a fresh
 * immutable {@link Snapshot} and publishes it through a volatile field, so hooks and any mod worker
 * threads always see a complete snapshot. Snapshot format version 8 appends each entity's variant,
 * ownership, leash and villager-XP fields after its equipment ({@code variant}, {@code variant2},
 * {@code variant3}, {@code color}, {@code size}, {@code variant_id}, optional owner UUID,
 * {@code leash_holder}, optional delayed leash position, {@code entity_flags} and
 * {@code villager_xp}); version 7 added the display-name component JSON and block-entity payload
 * kind 9 (raw NBT plus a nested modelled payload).
 */
public final class HorizonWorld {
    // Header offsets (wire.rs `world::*`).
    private static final int TOTAL_LEN = 0, FORMAT_VERSION = 4, SEQUENCE = 8, ORIGIN_X = 16, MIN_Y = 20,
        ORIGIN_Z = 24, SIZE_X = 28, SIZE_Z = 32, HEIGHT = 36, LOGICAL_HEIGHT = 40, AMBIENT_LIGHT = 44,
        CHUNKS_X = 48, CHUNKS_Z = 50, SECTION_COUNT_Y = 54, PALETTE_COUNT = 56,
        SECTION_COUNT = 60, HEIGHTMAP_COLUMNS = 64, DIM_FLAGS = 68, ENTITY_COUNT = 72,
        ENTITY_TYPE_COUNT = 76, BIOME_PALETTE_COUNT = 80, CHUNK_MASK = 84, BLOCK_ENTITY_TYPE_COUNT = 88,
        BLOCK_ENTITY_COUNT = 92, HEADER = 96, VERSION = 8;
    private static final int SECTION_CELLS = 4096;
    private static final int BIOME_SECTION_CELLS = 64;
    private static final int BE_PAYLOAD_VERSION = 2;
    private static final int MAX_ITEM_NBT = 32_768;
    private static final int MAX_ENTITY_PASSENGERS = 64;
    private static final int MAX_ENTITY_EFFECTS = 64;

    // `WorldEntity.flags` (wire.rs `world::ENT_*`).
    public static final int F_PLAYER = 1;
    public static final int F_LIVING = 2;
    public static final int F_SELF = 4;
    public static final int F_SPECTATOR = 8;
    public static final int F_CREATIVE = 16;
    public static final int F_ALIVE = 32;
    public static final int F_INVISIBLE = 64;
    public static final int F_ON_GROUND = 128;
    public static final int F_CROUCHING = 256;
    public static final int F_SPRINTING = 512;
    public static final int F_GLOWING = 1024;
    public static final int F_BABY = 2048;
    public static final int F_HAS_UUID = 4096;
    public static final int F_REMOVED = 8192;

    private static volatile Snapshot DATA;
    private static volatile long lastSequence;

    private HorizonWorld() {}

    static final class Section {
        final BlockState uniform;
        final short[] cells;

        Section(BlockState uniform, short[] cells) {
            this.uniform = uniform;
            this.cells = cells;
        }
    }

    static final class LightSection {
        /** Packed sky<<4|block when uniform, else -1 and `cells` is used. */
        final int uniform;
        final byte[] cells;

        LightSection(int uniform, byte[] cells) {
            this.uniform = uniform;
            this.cells = cells;
        }
    }

    static final class BiomeSection {
        final Holder<Biome> uniform;
        final short[] cells;

        BiomeSection(Holder<Biome> uniform, short[] cells) {
            this.uniform = uniform;
            this.cells = cells;
        }
    }

    static final class Snapshot {
        final int originX, originZ, sizeX, sizeZ, minY, height, logicalHeight;
        final float ambientLight;
        final boolean skylight, ceiling;
        final int chunkMask, chunksX, chunksZ, sectionCountY;
        final BlockState[] palette;
        final Section[] sections;
        final LightSection[] lightSections;
        final Holder<Biome>[] biomePalette;
        final BiomeSection[] biomeSections;
        final int[] surfaceHeights, motionHeights;
        final Entity[] entities;
        final List<Entity> entityList;
        final Map<Integer, Entity> entitiesById;
        final List<Player> players;
        final BlockEntityType<?>[] blockEntityTypes;
        final BlockEntity[] blockEntities;
        final List<BlockEntity> blockEntityList;
        final Map<BlockPos, BlockEntity> blockEntitiesByPos;

        Snapshot(int originX, int originZ, int sizeX, int sizeZ, int minY, int height,
                 int logicalHeight, float ambientLight, boolean skylight, boolean ceiling,
                 int chunkMask, int chunksX, int chunksZ, int sectionCountY,
                 BlockState[] palette, Section[] sections, LightSection[] lightSections,
                 Holder<Biome>[] biomePalette, BiomeSection[] biomeSections,
                 int[] surfaceHeights, int[] motionHeights, Entity[] entities,
                 BlockEntityType<?>[] blockEntityTypes, BlockEntity[] blockEntities) {
            this.originX = originX;
            this.originZ = originZ;
            this.sizeX = sizeX;
            this.sizeZ = sizeZ;
            this.minY = minY;
            this.height = height;
            this.logicalHeight = logicalHeight;
            this.ambientLight = ambientLight;
            this.skylight = skylight;
            this.ceiling = ceiling;
            this.chunkMask = chunkMask;
            this.chunksX = chunksX;
            this.chunksZ = chunksZ;
            this.sectionCountY = sectionCountY;
            this.palette = palette;
            this.sections = sections;
            this.lightSections = lightSections;
            this.biomePalette = biomePalette;
            this.biomeSections = biomeSections;
            this.surfaceHeights = surfaceHeights;
            this.motionHeights = motionHeights;
            this.entities = entities;
            this.entityList = Collections.unmodifiableList(java.util.Arrays.asList(entities.clone()));
            Map<Integer, Entity> byId = new HashMap<>();
            List<Player> players = new ArrayList<>();
            for (Entity e : entities) {
                byId.put(e.getId(), e);
                if (e instanceof Player p) players.add(p);
            }
            this.entitiesById = Collections.unmodifiableMap(byId);
            this.players = Collections.unmodifiableList(players);
            this.blockEntityTypes = blockEntityTypes;
            this.blockEntities = blockEntities;
            this.blockEntityList = Collections.unmodifiableList(java.util.Arrays.asList(blockEntities.clone()));
            Map<BlockPos, BlockEntity> byPos = new HashMap<>();
            for (BlockEntity e : blockEntities) byPos.put(e.getBlockPos(), e);
            this.blockEntitiesByPos = Collections.unmodifiableMap(byPos);
        }
    }

    /** Clears the world (left world or changed dimension), marking the buffer's sequence consumed. */
    public static void clear(ByteBuffer buf) {
        if (buf != null && buf.capacity() >= SEQUENCE + 8) {
            try {
                if (buf.getInt(0) > 0 && buf.getInt(FORMAT_VERSION) == VERSION) {
                    lastSequence = buf.getLong(SEQUENCE);
                }
            } catch (Throwable ignored) {}
        }
        DATA = null;
    }

    public static void clear() {
        DATA = null;
    }

    /** Parses one world snapshot from the shared buffer and publishes it. Same sequence: no-op. */
    public static void apply(ByteBuffer buf) {
        apply(buf, null, null);
    }

    /**
     * Parses one world snapshot from the shared buffer and publishes it, building facade entities
     * against {@code level} and reusing {@code self} for the local player. Same sequence: no-op.
     */
    public static void apply(ByteBuffer buf, ClientLevel level, LocalPlayer self) {
        if (buf == null || buf.capacity() < HEADER) return;
        int total = buf.getInt(TOTAL_LEN);
        if (total <= 0) return;
        if (total > buf.capacity()) throw new IllegalArgumentException("world snapshot length " + total + " exceeds buffer");
        int version = buf.getInt(FORMAT_VERSION);
        if (version != VERSION) throw new IllegalArgumentException("unknown world snapshot version " + version);
        long sequence = buf.getLong(SEQUENCE);
        if (sequence != 0 && sequence == lastSequence) return;

        byte[] bytes = new byte[total];
        ByteBuffer view = buf.duplicate();
        view.position(0);
        view.get(bytes, 0, total);
        Cursor c = new Cursor(bytes);
        c.pos = HEADER;
        int originX = c.i32At(ORIGIN_X);
        int minY = c.i32At(MIN_Y);
        int originZ = c.i32At(ORIGIN_Z);
        int sizeX = c.i32At(SIZE_X);
        int sizeZ = c.i32At(SIZE_Z);
        int height = c.i32At(HEIGHT);
        int logicalHeight = c.i32At(LOGICAL_HEIGHT);
        float ambient = Float.intBitsToFloat(c.i32At(AMBIENT_LIGHT));
        int chunksX = c.u16At(CHUNKS_X);
        int chunksZ = c.u16At(CHUNKS_Z);
        int chunkMask = c.i32At(CHUNK_MASK);
        int sectionCountY = c.u16At(SECTION_COUNT_Y);
        int paletteCount = c.i32At(PALETTE_COUNT);
        int sectionCount = c.i32At(SECTION_COUNT);
        int columns = c.i32At(HEIGHTMAP_COLUMNS);
        int dimFlags = bytes[DIM_FLAGS] & 0xff;
        int entityCount = c.i32At(ENTITY_COUNT);
        int entityTypeCount = c.i32At(ENTITY_TYPE_COUNT);
        int biomePaletteCount = c.i32At(BIOME_PALETTE_COUNT);
        int blockEntityTypeCount = c.i32At(BLOCK_ENTITY_TYPE_COUNT);
        int blockEntityCount = c.i32At(BLOCK_ENTITY_COUNT);
        if (sizeX <= 0 || sizeZ <= 0 || height <= 0 || sizeX % 16 != 0 || sizeZ % 16 != 0
            || height % 16 != 0 || chunksX * 16 != sizeX || chunksZ * 16 != sizeZ
            || sectionCountY * 16 != height || paletteCount <= 0 || paletteCount > 65535
            || biomePaletteCount <= 0 || biomePaletteCount > 65535
            || sectionCount != chunksX * chunksZ * sectionCountY || columns != sizeX * sizeZ
            || entityCount < 0 || entityTypeCount < 0
            || entityCount > total / 64 || entityTypeCount > total / 12
            || blockEntityTypeCount < 0 || blockEntityCount < 0
            || blockEntityTypeCount > 65535 || blockEntityTypeCount > total / 2
            || blockEntityCount > total / 16) {
            throw new IllegalArgumentException("inconsistent world snapshot header");
        }
        BlockState[] palette = new BlockState[paletteCount];
        for (int i = 0; i < paletteCount; i++) {
            String id = c.string();
            int flags = c.u8();
            int emission = c.u8();
            int lightBlock = c.u8();
            int renderShape = c.u8();
            int propCount = c.u16();
            List<String[]> props = new ArrayList<>(propCount);
            for (int j = 0; j < propCount; j++) {
                props.add(new String[]{c.string(), c.string()});
            }
            String fluidId = c.string();
            int amount = c.u8();
            int fflags = c.u8();
            FluidState fluid = fluidId.isEmpty() ? FluidState.HORIZON_EMPTY
                : HorizonBlocks.fluidState(fluidId, amount, (fflags & 1) != 0, (fflags & 2) != 0);
            int outlineCount = c.u8();
            List<float[]> boxes = new ArrayList<>(outlineCount);
            for (int j = 0; j < outlineCount; j++) {
                boxes.add(new float[]{c.f32(), c.f32(), c.f32(), c.f32(), c.f32(), c.f32()});
            }
            palette[i] = HorizonBlocks.state(id, props, fluid, flags, emission, lightBlock, renderShape, boxes);
        }
        Section[] sections = new Section[sectionCount];
        for (int i = 0; i < sectionCount; i++) {
            int kind = c.u8();
            switch (kind) {
                case 0 -> {
                    int idx = c.u16();
                    if (idx >= paletteCount) throw new IllegalArgumentException("palette index out of range");
                    sections[i] = new Section(palette[idx], null);
                }
                case 1 -> {
                    short[] cells = new short[SECTION_CELLS];
                    for (int j = 0; j < SECTION_CELLS; j++) {
                        int idx = c.u16();
                        if (idx >= paletteCount) throw new IllegalArgumentException("palette index out of range");
                        cells[j] = (short) idx;
                    }
                    sections[i] = new Section(null, cells);
                }
                case 2 -> {
                    int runs = c.u16();
                    short[] cells = new short[SECTION_CELLS];
                    int at = 0;
                    for (int r = 0; r < runs; r++) {
                        int count = c.u16();
                        int idx = c.u16();
                        if (idx >= paletteCount || at + count > SECTION_CELLS) {
                            throw new IllegalArgumentException("bad RLE run");
                        }
                        for (int k = 0; k < count; k++) cells[at++] = (short) idx;
                    }
                    if (at != SECTION_CELLS) throw new IllegalArgumentException("RLE runs do not fill section");
                    sections[i] = new Section(null, cells);
                }
                default -> throw new IllegalArgumentException("unknown section kind " + kind);
            }
        }
        LightSection[] lightSections = new LightSection[sectionCount];
        for (int i = 0; i < sectionCount; i++) {
            int kind = c.u8();
            switch (kind) {
                case 0 -> lightSections[i] = new LightSection(c.u8(), null);
                case 1 -> {
                    byte[] cells = new byte[SECTION_CELLS];
                    for (int j = 0; j < SECTION_CELLS; j++) cells[j] = (byte) c.u8();
                    lightSections[i] = new LightSection(-1, cells);
                }
                case 2 -> {
                    int runs = c.u16();
                    byte[] cells = new byte[SECTION_CELLS];
                    int at = 0;
                    for (int r = 0; r < runs; r++) {
                        int count = c.u16();
                        int value = c.u8();
                        if (at + count > SECTION_CELLS) throw new IllegalArgumentException("bad light RLE run");
                        for (int k = 0; k < count; k++) cells[at++] = (byte) value;
                    }
                    if (at != SECTION_CELLS) throw new IllegalArgumentException("light RLE runs do not fill section");
                    lightSections[i] = new LightSection(-1, cells);
                }
                default -> throw new IllegalArgumentException("unknown light section kind " + kind);
            }
        }
        @SuppressWarnings("unchecked")
        Holder<Biome>[] biomePalette = new Holder[biomePaletteCount];
        for (int i = 0; i < biomePaletteCount; i++) {
            String id = c.string();
            biomePalette[i] = id.isEmpty() ? HorizonBiomes.empty() : HorizonBiomes.holder(id);
        }
        BiomeSection[] biomeSections = new BiomeSection[sectionCount];
        for (int i = 0; i < sectionCount; i++) {
            int kind = c.u8();
            switch (kind) {
                case 0 -> {
                    int idx = c.u16();
                    if (idx >= biomePaletteCount) throw new IllegalArgumentException("biome palette index out of range");
                    biomeSections[i] = new BiomeSection(biomePalette[idx], null);
                }
                case 1 -> {
                    short[] cells = new short[BIOME_SECTION_CELLS];
                    for (int j = 0; j < BIOME_SECTION_CELLS; j++) {
                        int idx = c.u16();
                        if (idx >= biomePaletteCount) throw new IllegalArgumentException("biome palette index out of range");
                        cells[j] = (short) idx;
                    }
                    biomeSections[i] = new BiomeSection(null, cells);
                }
                case 2 -> {
                    int runs = c.u16();
                    short[] cells = new short[BIOME_SECTION_CELLS];
                    int at = 0;
                    for (int r = 0; r < runs; r++) {
                        int count = c.u16();
                        int idx = c.u16();
                        if (idx >= biomePaletteCount || at + count > BIOME_SECTION_CELLS) {
                            throw new IllegalArgumentException("bad biome RLE run");
                        }
                        for (int k = 0; k < count; k++) cells[at++] = (short) idx;
                    }
                    if (at != BIOME_SECTION_CELLS) throw new IllegalArgumentException("biome RLE runs do not fill section");
                    biomeSections[i] = new BiomeSection(null, cells);
                }
                default -> throw new IllegalArgumentException("unknown biome section kind " + kind);
            }
        }
        int[] surface = new int[columns];
        for (int i = 0; i < columns; i++) surface[i] = c.i32();
        int[] motion = new int[columns];
        for (int i = 0; i < columns; i++) motion[i] = c.i32();

        EntityType<?>[] types = new EntityType<?>[entityTypeCount];
        for (int i = 0; i < entityTypeCount; i++) {
            String id = c.string();
            float width = c.f32();
            float heightType = c.f32();
            float eyeHeight = c.f32();
            int category = c.u8();
            int typeFlags = c.u8();
            types[i] = HorizonEntities.configure(id, width, heightType, eyeHeight, category,
                (typeFlags & 1) != 0);
        }
        if (entityCount > (total - c.pos) / 197) {
            throw new IllegalArgumentException("entity count exceeds the remaining snapshot bytes");
        }
        Entity[] entities = new Entity[entityCount];
        int[] entityIds = new int[entityCount];
        int[] vehicleIds = new int[entityCount];
        int[][] passengerIds = new int[entityCount][];
        for (int i = 0; i < entityCount; i++) {
            int id = c.i32();
            int typeIndex = c.i32();
            if (typeIndex < 0 || typeIndex >= types.length) {
                throw new IllegalArgumentException("entity type index out of range");
            }
            EntityType<?> type = types[typeIndex];
            double x = c.f64(), y = c.f64(), z = c.f64();
            double[] box = new double[6];
            for (int j = 0; j < 6; j++) box[j] = c.f64();
            float bbWidth = c.f32(), bbHeight = c.f32(), eyeHeight = c.f32();
            float yaw = c.f32(), pitch = c.f32(), bodyYaw = c.f32(), headYaw = c.f32();
            float health = c.f32(), maxHealth = c.f32();
            long uuidHi = c.i64(), uuidLo = c.i64();
            int flags = c.i32();
            String name = c.string();
            String nameJson = c.string();
            UUID uuid = (flags & F_HAS_UUID) != 0 || uuidHi != 0 || uuidLo != 0
                ? new UUID(uuidHi, uuidLo) : null;
            Entity entity = buildEntity(id, type, level, self, x, y, z, box, bbWidth, bbHeight,
                eyeHeight, yaw, pitch, bodyYaw, headYaw, health, maxHealth, uuid, flags, name, nameJson);

            double vx = c.f64(), vy = c.f64(), vz = c.f64();
            int poseCode = c.u8();
            if (poseCode > 17) throw new IllegalArgumentException("entity pose code out of range");
            float absorption = c.f32();
            int vehicle = c.i32();
            if (vehicle < -1) throw new IllegalArgumentException("entity vehicle id out of range");
            int passengerCount = c.u16();
            if (passengerCount > MAX_ENTITY_PASSENGERS) {
                throw new IllegalArgumentException("entity passenger count out of range");
            }
            if (passengerCount > (total - c.pos) / 4) {
                throw new IllegalArgumentException("entity passenger list exceeds the snapshot bytes");
            }
            int[] passengers = new int[passengerCount];
            Set<Integer> seenPassengers = new HashSet<>();
            for (int j = 0; j < passengerCount; j++) {
                int passenger = c.i32();
                if (passenger < 0) throw new IllegalArgumentException("entity passenger id is negative");
                if (!seenPassengers.add(passenger)) {
                    throw new IllegalArgumentException("entity has a duplicate passenger");
                }
                passengers[j] = passenger;
            }
            int effectCount = c.u16();
            if (effectCount > MAX_ENTITY_EFFECTS) {
                throw new IllegalArgumentException("entity effect count out of range");
            }
            if (effectCount > (total - c.pos) / 8) {
                throw new IllegalArgumentException("entity effect list exceeds the snapshot bytes");
            }
            List<EntityEffect> effects = new ArrayList<>(effectCount);
            for (int j = 0; j < effectCount; j++) {
                String effectId = c.string();
                if (effectId.isEmpty()) throw new IllegalArgumentException("entity effect id is empty");
                int amplifier = c.u8();
                int duration = c.i32();
                int effectFlags = c.u8();
                if ((effectFlags & ~7) != 0) {
                    throw new IllegalArgumentException("entity effect flags have unknown bits");
                }
                effects.add(new EntityEffect(effectId, amplifier, duration, effectFlags));
            }
            int equipmentMask = c.u8();
            if ((equipmentMask & ~0x3f) != 0) {
                throw new IllegalArgumentException("entity equipment mask has unknown bits");
            }
            if (Integer.bitCount(equipmentMask) > (total - c.pos) / 20) {
                throw new IllegalArgumentException("entity equipment exceeds the snapshot bytes");
            }
            ItemStack[] equipment = new ItemStack[6];
            Arrays.fill(equipment, ItemStack.EMPTY);
            for (int bit = 0; bit < 6; bit++) {
                if ((equipmentMask & (1 << bit)) != 0) equipment[bit] = readPayloadItem(c);
            }

            // Format version 8 entity variant/ownership/leash fields (wire.rs world v8 record).
            int variant = c.u8();
            int variant2 = c.u8();
            int variant3 = c.u8();
            int color = c.u8();
            int size = c.i16();
            String variantId = c.string();
            int ownerPresent = c.u8();
            if (ownerPresent != 0 && ownerPresent != 1) {
                throw new IllegalArgumentException("entity owner_present flag is not 0 or 1");
            }
            UUID ownerUuid = null;
            if (ownerPresent == 1) {
                long ownerHi = c.i64();
                long ownerLo = c.i64();
                ownerUuid = new UUID(ownerHi, ownerLo);
            }
            int leashHolder = c.i32();
            if (leashHolder < -1) throw new IllegalArgumentException("entity leash holder id out of range");
            int leashPosPresent = c.u8();
            if (leashPosPresent != 0 && leashPosPresent != 1) {
                throw new IllegalArgumentException("entity leash_pos_present flag is not 0 or 1");
            }
            boolean hasDelayedLeash = leashPosPresent == 1;
            int leashX = 0, leashY = 0, leashZ = 0;
            if (hasDelayedLeash) {
                leashX = c.i32();
                leashY = c.i32();
                leashZ = c.i32();
            }
            int entityFlags = c.u8();
            int villagerXp = c.i32();

            entity.setDeltaMovement(new Vec3(vx, vy, vz));
            if (!(poseCode == 0 && (flags & F_CROUCHING) != 0)) {
                entity.setPose(poseFromCode(poseCode));
            }
            if (entity instanceof LivingEntity living) {
                living.setAbsorptionAmount(absorption);
                living.horizon$setEquipment(equipment[0], equipment[1], equipment[2],
                    equipment[3], equipment[4], equipment[5]);
                for (EntityEffect effect : effects) {
                    try {
                        MobEffectInstance instance = buildEffect(effect);
                        if (instance != null) living.horizon$addEffect(instance);
                    } catch (Throwable ignored) {
                        // a bad effect entry must not reject the whole snapshot
                    }
                }
            }
            entity.horizon$setVariantData(variant, variant2, variant3, color, variantId, ownerUuid,
                leashHolder, entityFlags);
            entity.horizon$size = size;
            if (hasDelayedLeash) {
                entity.horizon$hasDelayedLeash = true;
                entity.horizon$leashX = leashX;
                entity.horizon$leashY = leashY;
                entity.horizon$leashZ = leashZ;
            }
            if (entity instanceof Villager villager) {
                villager.horizon$setVillagerXp(villagerXp);
            }
            entities[i] = entity;
            entityIds[i] = id;
            vehicleIds[i] = vehicle;
            passengerIds[i] = passengers;
        }
        linkEntityVehicles(entities, entityIds, vehicleIds, passengerIds, self);

        BlockEntityType<?>[] blockEntityTypes = new BlockEntityType<?>[blockEntityTypeCount];
        Set<String> seenBlockEntityTypes = new HashSet<>();
        for (int i = 0; i < blockEntityTypeCount; i++) {
            String id = c.string();
            if (id.isEmpty() || !seenBlockEntityTypes.add(id)) {
                throw new IllegalArgumentException("block entity type palette ids are empty or duplicated");
            }
            blockEntityTypes[i] = HorizonBlockEntities.type(id);
        }
        BlockEntity[] blockEntities = new BlockEntity[blockEntityCount];
        Set<BlockPos> seenBlockEntityPositions = new HashSet<>();
        for (int i = 0; i < blockEntityCount; i++) {
            int bx = c.i32(), by = c.i32(), bz = c.i32();
            int typeIndex = c.u16();
            if (typeIndex < 0 || typeIndex >= blockEntityTypes.length) {
                throw new IllegalArgumentException("block entity type index out of range");
            }
            int payloadLength = c.u16();
            byte[] payload = c.bytes(payloadLength);
            BlockPos pos = new BlockPos(bx, by, bz);
            if (!seenBlockEntityPositions.add(pos)) {
                throw new IllegalArgumentException("duplicate block entity position");
            }
            BlockState state = blockStateAt(bx, by, bz, originX, originZ, sizeX, sizeZ, minY,
                height, chunkMask, chunksX, sectionCountY, palette, sections);
            BlockEntityType<?> type = blockEntityTypes[typeIndex];
            BlockEntity entity = createBlockEntity(type, pos, state);
            entity.horizon$configure(type, pos, state, level);
            applyBlockEntityPayload(entity, type, payload);
            blockEntities[i] = entity;
        }
        if (c.pos != total) throw new IllegalArgumentException("world snapshot has trailing bytes");
        DATA = new Snapshot(originX, originZ, sizeX, sizeZ, minY, height, logicalHeight, ambient,
            (dimFlags & 1) != 0, (dimFlags & 2) != 0, chunkMask, chunksX, chunksZ, sectionCountY,
            palette, sections, lightSections, biomePalette, biomeSections, surface, motion, entities,
            blockEntityTypes, blockEntities);
        lastSequence = sequence;
    }

    /** Block state at a position from the snapshot arrays being parsed (not yet published in DATA). */
    private static BlockState blockStateAt(int x, int y, int z, int originX, int originZ, int sizeX,
                                           int sizeZ, int minY, int height, int chunkMask, int chunksX,
                                           int sectionCountY, BlockState[] palette, Section[] sections) {
        int dx = x - originX, dz = z - originZ;
        if (dx < 0 || dz < 0 || dx >= sizeX || dz >= sizeZ || y < minY || y >= minY + height) {
            return air();
        }
        int cx = dx >> 4, cz = dz >> 4;
        if ((chunkMask & (1 << (cz * chunksX + cx))) == 0) return air();
        int sy = (y - minY) >> 4;
        Section sec = sections[(cz * chunksX + cx) * sectionCountY + sy];
        if (sec.uniform != null) return sec.uniform;
        int cell = ((y - minY) & 15) << 8 | (dz & 15) << 4 | (dx & 15);
        return palette[sec.cells[cell] & 0xffff];
    }

    /** Creates the facade block entity subclass for a snapshot type id. */
    private static BlockEntity createBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) {
        String id = HorizonBlockEntities.idOf(type);
        return switch (id) {
            case "minecraft:sign" -> new SignBlockEntity(pos, state);
            case "minecraft:hanging_sign" -> new HangingSignBlockEntity(pos, state);
            case "minecraft:chest" -> new ChestBlockEntity(pos, state);
            case "minecraft:trapped_chest" -> new TrappedChestBlockEntity(pos, state);
            case "minecraft:ender_chest" -> new EnderChestBlockEntity(pos, state);
            case "minecraft:barrel" -> new BarrelBlockEntity(pos, state);
            case "minecraft:hopper" -> new HopperBlockEntity(pos, state);
            case "minecraft:dispenser" -> new DispenserBlockEntity(pos, state);
            case "minecraft:dropper" -> new DropperBlockEntity(pos, state);
            case "minecraft:shulker_box" -> new ShulkerBoxBlockEntity(pos, state);
            case "minecraft:furnace" -> new FurnaceBlockEntity(pos, state);
            case "minecraft:blast_furnace" -> new BlastFurnaceBlockEntity(pos, state);
            case "minecraft:smoker" -> new SmokerBlockEntity(pos, state);
            case "minecraft:brewing_stand" -> new BrewingStandBlockEntity(pos, state);
            case "minecraft:jukebox" -> new JukeboxBlockEntity(pos, state);
            case "minecraft:lectern" -> new LecternBlockEntity(pos, state);
            case "minecraft:crafter" -> new CrafterBlockEntity(pos, state);
            case "minecraft:decorated_pot" -> new DecoratedPotBlockEntity(pos, state);
            case "minecraft:campfire" -> new CampfireBlockEntity(pos, state);
            case "minecraft:chiseled_bookshelf" -> new ChiseledBookShelfBlockEntity(pos, state);
            case "minecraft:shelf" -> new ShelfBlockEntity(pos, state);
            case "minecraft:banner" -> new BannerBlockEntity(pos, state);
            case "minecraft:mob_spawner" -> new SpawnerBlockEntity(pos, state);
            case "minecraft:command_block" -> new CommandBlockEntity(pos, state);
            case "minecraft:beehive" -> new BeehiveBlockEntity(pos, state);
            case "minecraft:skull" -> new SkullBlockEntity(pos, state);
            case "minecraft:beacon" -> new BeaconBlockEntity(pos, state);
            default -> new dev.horizon.facade.WorldBlockEntity(pos, state);
        };
    }

    private static ItemStack readPayloadItem(Cursor p) {
        String item = p.string();
        if (item.isEmpty()) throw new IllegalArgumentException("block entity item id is empty");
        int count = p.i32();
        if (count <= 0) throw new IllegalArgumentException("block entity item count is zero or negative");
        int components = p.i32();
        int damage = p.i32();
        if (damage < 0) throw new IllegalArgumentException("item damage is negative");
        int maxDamage = p.i32();
        if (maxDamage < 0) throw new IllegalArgumentException("item max damage is negative");
        int nbtLen = p.u16();
        if (nbtLen > MAX_ITEM_NBT) {
            throw new IllegalArgumentException("item NBT length out of range");
        }
        if (nbtLen == 0) return HorizonItems.stack(item, count, components, damage, maxDamage);
        byte[] nbt = p.bytes(nbtLen);
        try {
            CompoundTag tag = HorizonNbt.readNetworkNbt(nbt);
            ItemStack parsed = ItemStack.parse(null, tag).orElse(ItemStack.EMPTY);
            if (!parsed.isEmpty()) {
                if (damage > 0 && parsed.getDamageValue() == 0) parsed.setDamageValue(damage);
                if (maxDamage > 0 && parsed.getMaxDamage() == 0) parsed.horizonMaxDamage = maxDamage;
                if (components != 0 && parsed.horizonComponents == 0) parsed.horizonComponents = components;
                return parsed;
            }
        } catch (RuntimeException ignored) {
            // malformed item NBT falls back to the wire fields
        }
        return HorizonItems.stack(item, count, components, damage, maxDamage);
    }

    private static SignText readSignSide(Cursor p) {
        int color = p.u8();
        if (color >= 16) throw new IllegalArgumentException("sign colour out of range");
        int flags = p.u8();
        if ((flags & ~1) != 0) throw new IllegalArgumentException("sign flags have unknown bits");
        String[] lines = new String[]{p.string(), p.string(), p.string(), p.string()};
        return SignBlockEntity.horizon$text(lines, color, (flags & 1) != 0);
    }

    /** Applies one block entity payload (`[kind, version, fields...]`, wire.rs `WorldBlockEntityData`). */
    private static void applyBlockEntityPayload(BlockEntity entity, BlockEntityType<?> type, byte[] payload) {
        applyBlockEntityPayload(entity, type, payload, true);
    }

    /**
     * Applies one payload record to {@code entity}. When {@code allowRaw} is false the payload is a
     * kind-9 inner payload, so nested kind 8/9 wrappers are rejected.
     */
    private static void applyBlockEntityPayload(BlockEntity entity, BlockEntityType<?> type, byte[] payload,
                                                boolean allowRaw) {
        if (payload == null || payload.length < 2) {
            throw new IllegalArgumentException("block entity payload is truncated");
        }
        int kind = payload[0] & 0xff;
        int version = payload[1] & 0xff;
        if (version != BE_PAYLOAD_VERSION) {
            throw new IllegalArgumentException("unknown block entity payload version " + version);
        }
        if (!allowRaw && (kind == 8 || kind == 9)) {
            throw new IllegalArgumentException("nested raw block entity payload kind " + kind);
        }
        Cursor p = new Cursor(payload);
        p.pos = 2;
        switch (kind) {
            case 0 -> {}
            case 1 -> {
                if (!(entity instanceof SignBlockEntity sign)) {
                    throw new IllegalArgumentException("sign payload on " + HorizonBlockEntities.idOf(type));
                }
                int flags = p.u8();
                if ((flags & ~1) != 0) throw new IllegalArgumentException("sign flags have unknown bits");
                SignText front = readSignSide(p);
                SignText back = readSignSide(p);
                sign.horizon$configure(front, back, (flags & 1) != 0);
            }
            case 2 -> {
                if (!(entity instanceof HorizonContainerData container)) {
                    throw new IllegalArgumentException("container payload on " + HorizonBlockEntities.idOf(type));
                }
                int size = p.u16();
                if (size <= 0 || size > 4096) throw new IllegalArgumentException("container size out of range");
                int count = p.u16();
                if (count > size) throw new IllegalArgumentException("container item count exceeds its size");
                ItemStack[] items = new ItemStack[size];
                Arrays.fill(items, ItemStack.EMPTY);
                int last = -1;
                for (int i = 0; i < count; i++) {
                    int slot = p.u16();
                    if (slot >= size || slot <= last) {
                        throw new IllegalArgumentException("container slots are out of range or unsorted");
                    }
                    last = slot;
                    items[slot] = readPayloadItem(p);
                }
                container.horizon$setContainer(size, items);
            }
            case 3 -> {
                if (!(entity instanceof BannerBlockEntity banner)) {
                    throw new IllegalArgumentException("banner payload on " + HorizonBlockEntities.idOf(type));
                }
                int baseColor = p.u8();
                if (baseColor >= 16) throw new IllegalArgumentException("banner colour out of range");
                int layerCount = p.u16();
                if (layerCount > 64) throw new IllegalArgumentException("banner has too many layers");
                List<BannerPatternLayers.Layer> layers = new ArrayList<>(layerCount);
                for (int i = 0; i < layerCount; i++) {
                    String pattern = p.string();
                    if (pattern.isEmpty()) throw new IllegalArgumentException("banner pattern is empty");
                    int color = p.u8();
                    if (color >= 16) throw new IllegalArgumentException("banner layer colour out of range");
                    ResourceLocation rl = ResourceLocation.tryParse(pattern);
                    String path = rl != null ? rl.getPath() : pattern;
                    BannerPattern bp = new BannerPattern(rl, "block.minecraft.banner." + path);
                    layers.add(new BannerPatternLayers.Layer(Holder.direct(bp), DyeColor.byId(color)));
                }
                int hasName = p.u8();
                String name = switch (hasName) {
                    case 0 -> null;
                    case 1 -> p.string();
                    default -> throw new IllegalArgumentException("banner has_name flag is not 0 or 1");
                };
                banner.horizon$configure(new BannerPatternLayers(layers), DyeColor.byId(baseColor), name);
            }
            case 4 -> {
                if (!(entity instanceof SpawnerBlockEntity spawner)) {
                    throw new IllegalArgumentException("spawner payload on " + HorizonBlockEntities.idOf(type));
                }
                spawner.horizon$configure(p.string());
            }
            case 5 -> {
                if (!(entity instanceof CommandBlockEntity command)) {
                    throw new IllegalArgumentException("command block payload on " + HorizonBlockEntities.idOf(type));
                }
                String text = p.string();
                int flags = p.u8();
                if ((flags & ~3) != 0) throw new IllegalArgumentException("command block flags have unknown bits");
                command.horizon$configure(text, (flags & 1) != 0, (flags & 2) != 0);
            }
            case 6 -> {
                if (!(entity instanceof BeehiveBlockEntity hive)) {
                    throw new IllegalArgumentException("beehive payload on " + HorizonBlockEntities.idOf(type));
                }
                int occupants = p.u8();
                if (occupants > 3) throw new IllegalArgumentException("beehive occupant count out of range");
                hive.horizon$configure(occupants);
            }
            case 7 -> {
                if (!(entity instanceof LecternBlockEntity lectern)) {
                    throw new IllegalArgumentException("lectern payload on " + HorizonBlockEntities.idOf(type));
                }
                int page = p.i32();
                int hasBook = p.u8();
                if (hasBook != 0 && hasBook != 1) throw new IllegalArgumentException("lectern has_book flag is not 0 or 1");
                ItemStack book = hasBook == 1 ? readPayloadItem(p) : ItemStack.EMPTY;
                lectern.horizon$configure(page, book);
            }
            case 8 -> {
                int nbtLen = p.u16();
                if (nbtLen <= 0 || nbtLen > MAX_ITEM_NBT) {
                    throw new IllegalArgumentException("raw block entity NBT length out of range");
                }
                byte[] nbt = p.bytes(nbtLen);
                CompoundTag tag = HorizonNbt.readNetworkNbt(nbt);
                entity.loadWithComponents(tag, null);
            }
            case 9 -> {
                int nbtLen = p.u16();
                if (nbtLen <= 0 || nbtLen > MAX_ITEM_NBT) {
                    throw new IllegalArgumentException("raw block entity NBT length out of range");
                }
                byte[] nbt = p.bytes(nbtLen);
                CompoundTag tag = HorizonNbt.readNetworkNbt(nbt);
                entity.loadWithComponents(tag, null);
                byte[] inner = Arrays.copyOfRange(payload, p.pos, payload.length);
                applyBlockEntityPayload(entity, type, inner, false);
                p.pos = payload.length;
            }
            default -> throw new IllegalArgumentException("unknown block entity payload kind " + kind);
        }
        if (p.pos != payload.length) {
            throw new IllegalArgumentException("block entity payload has trailing bytes");
        }
    }

    private static Entity buildEntity(int id, EntityType<?> type, ClientLevel level, LocalPlayer self,
                                      double x, double y, double z, double[] box,
                                      float bbWidth, float bbHeight, float eyeHeight,
                                      float yaw, float pitch, float bodyYaw, float headYaw,
                                      float health, float maxHealth, UUID uuid, int flags,
                                      String name, String nameJson) {
        Entity entity;
        boolean isSelf = (flags & F_SELF) != 0;
        if (isSelf && self != null) {
            entity = self;
        } else if ((flags & F_PLAYER) != 0 && level != null) {
            UUID idUuid = uuid != null ? uuid : new UUID(0L, id);
            String playerName = name.isEmpty() ? "Player" : name;
            entity = new RemotePlayer(level, new GameProfile(idUuid, playerName));
        } else {
            Entity created = null;
            try {
                created = HorizonEntityFactory.create(type, level);
            } catch (Throwable ignored) {
                created = null;
            }
            if (created != null) {
                entity = created;
            } else if ((flags & F_LIVING) != 0) {
                entity = new WorldLivingEntity(type, level);
            } else {
                entity = new WorldEntity(type, level);
            }
        }
        entity.horizon$setType(type);
        entity.setId(id);
        if (uuid != null) entity.setUUID(uuid);
        entity.setPosRaw(x, y, z);
        if (!isSelf) entity.horizon$setOldPos(x, y, z);
        entity.horizon$setDimensions(bbWidth, bbHeight, eyeHeight);
        entity.horizon$setBoundingBox(box[0], box[1], box[2], box[3], box[4], box[5]);
        entity.setYRot(yaw);
        entity.setXRot(pitch);
        entity.horizon$setRemoved((flags & F_REMOVED) != 0);
        entity.horizon$setAlive((flags & F_ALIVE) != 0);
        entity.horizon$setSpectator((flags & F_SPECTATOR) != 0);
        entity.horizon$setInvisible((flags & F_INVISIBLE) != 0);
        entity.horizon$setGlowing((flags & F_GLOWING) != 0);
        entity.horizon$setCrouching((flags & F_CROUCHING) != 0);
        entity.setSprinting((flags & F_SPRINTING) != 0);
        entity.setOnGround((flags & F_ON_GROUND) != 0);
        entity.setPose((flags & F_CROUCHING) != 0 ? net.minecraft.world.entity.Pose.CROUCHING
            : net.minecraft.world.entity.Pose.STANDING);
        if (entity instanceof LivingEntity living) {
            living.yBodyRot = living.yBodyRotO = bodyYaw;
            living.yHeadRot = living.yHeadRotO = headYaw;
            living.horizon$setHealth(health, maxHealth);
            living.horizon$setBaby((flags & F_BABY) != 0);
        }
        if (entity instanceof Player player) player.horizon$setCreative((flags & F_CREATIVE) != 0);
        if (!name.isEmpty() && !isSelf) {
            Component custom = Component.literal(name);
            if (nameJson != null && !nameJson.isEmpty()) {
                try {
                    custom = HorizonComponents.parseJson(nameJson);
                } catch (Throwable ignored) {
                    // keep the plain name when the component JSON is unparseable
                }
            }
            entity.horizon$setCustomName(custom);
        }
        // Give a non-player entity without a snapshot UUID a stable id-derived one.
        if (uuid == null && !(entity instanceof Player)) {
            entity.setUUID(new UUID(0x486f72697a6f6eL, id));
        }
        return entity;
    }

    /** One active effect carried by an entity record before registry lookup. */
    private static final class EntityEffect {
        final String id;
        final int amplifier;
        final int duration;
        final int flags;

        EntityEffect(String id, int amplifier, int duration, int flags) {
            this.id = id;
            this.amplifier = amplifier;
            this.duration = duration;
            this.flags = flags;
        }
    }

    /** Wire pose code (world::WorldEntity::pose) to the facade's vanilla Pose constant. */
    private static Pose poseFromCode(int code) {
        return switch (code) {
            case 0 -> Pose.STANDING;
            case 1 -> Pose.CROUCHING;
            case 2 -> Pose.SWIMMING;
            case 3 -> Pose.FALL_FLYING;
            case 4 -> Pose.SLEEPING;
            case 5 -> Pose.SPIN_ATTACK;
            case 6 -> Pose.DYING;
            case 7 -> Pose.LONG_JUMPING;
            case 8 -> Pose.SITTING;
            case 9 -> Pose.ROARING;
            case 10 -> Pose.SNIFFING;
            case 11 -> Pose.EMERGING;
            case 12 -> Pose.DIGGING;
            case 13 -> Pose.SLIDING;
            case 14 -> Pose.SHOOTING;
            case 15 -> Pose.INHALING;
            case 16 -> Pose.CROAKING;
            case 17 -> Pose.USING_TONGUE;
            default -> Pose.STANDING;
        };
    }

    private static MobEffectInstance buildEffect(EntityEffect effect) {
        ResourceLocation rl = ResourceLocation.tryParse(effect.id);
        if (rl == null) return null;
        Holder<MobEffect> holder = null;
        try {
            @SuppressWarnings({"unchecked", "rawtypes"})
            Registry<MobEffect> registry = (Registry) BuiltInRegistries.MOB_EFFECT;
            MobEffect registered = registry.getOptional(rl).orElse(null);
            if (registered != null) {
                holder = new Holder.Reference<>(ResourceKey.create(Registries.MOB_EFFECT, rl), registered);
            }
        } catch (Throwable ignored) {
            // registry lookup is best effort: fall back to a synthetic held effect below
        }
        if (holder == null) {
            holder = new Holder.Reference<>(ResourceKey.create(Registries.MOB_EFFECT, rl), newSyntheticMobEffect());
        }
        boolean ambient = (effect.flags & 1) != 0;
        boolean visible = (effect.flags & 2) != 0;
        boolean showIcon = (effect.flags & 4) != 0;
        return new MobEffectInstance(holder, effect.duration, effect.amplifier, ambient, visible, showIcon);
    }

    /**
     * The facade's MobEffect is a generated stub with a public no-arg constructor; a real vanilla
     * class (should the facade ever copy it) has a protected (MobEffectCategory, int) constructor.
     */
    private static MobEffect newSyntheticMobEffect() {
        try {
            java.lang.reflect.Constructor<MobEffect> ctor = MobEffect.class.getDeclaredConstructor();
            ctor.setAccessible(true);
            return ctor.newInstance();
        } catch (Throwable ignored) {
            // try the real constructor shape
        }
        try {
            for (java.lang.reflect.Constructor<?> ctor : MobEffect.class.getDeclaredConstructors()) {
                Class<?>[] params = ctor.getParameterTypes();
                if (params.length != 2 || !params[0].isEnum() || !params[0].getName().endsWith("MobEffectCategory")
                        || (params[1] != int.class && params[1] != Integer.class)) {
                    continue;
                }
                Object category = null;
                Object[] constants = params[0].getEnumConstants();
                if (constants != null) {
                    for (Object constant : constants) {
                        if (constant != null && "NEUTRAL".equalsIgnoreCase(String.valueOf(constant))) {
                            category = constant;
                            break;
                        }
                    }
                    if (category == null && constants.length > 0) category = constants[0];
                }
                if (category == null) continue;
                ctor.setAccessible(true);
                Object value = ctor.newInstance(category, Integer.valueOf(0));
                if (value instanceof MobEffect effect) return effect;
            }
        } catch (Throwable ignored) {
            // no usable constructor
        }
        return null;
    }

    /** Links vehicles/passengers by entity id once every entity is built, rejecting cycles. */
    private static void linkEntityVehicles(Entity[] entities, int[] ids, int[] vehicleIds,
                                           int[][] passengerIds, Entity self) {
        Map<Integer, Entity> byId = new HashMap<>();
        for (int i = 0; i < entities.length; i++) {
            if (entities[i] != null) byId.put(ids[i], entities[i]);
        }
        if (self != null) byId.putIfAbsent(self.getId(), self);
        for (int i = 0; i < entities.length; i++) {
            Entity entity = entities[i];
            int vehicleId = vehicleIds[i];
            if (entity == null || vehicleId < 0) continue;
            Entity target = byId.get(vehicleId);
            if (target == null || target == entity || createsVehicleCycle(entity, target)) continue;
            entity.horizon$setVehicle(target);
            target.horizon$addPassenger(entity);
        }
        for (int i = 0; i < entities.length; i++) {
            Entity entity = entities[i];
            if (entity == null) continue;
            for (int passengerId : passengerIds[i]) {
                Entity passenger = byId.get(passengerId);
                if (passenger == null || passenger == entity || passenger.getVehicle() != null) continue;
                if (createsVehicleCycle(passenger, entity)) continue;
                passenger.horizon$setVehicle(entity);
                entity.horizon$addPassenger(passenger);
            }
        }
    }

    private static boolean createsVehicleCycle(Entity child, Entity parent) {
        Entity cursor = parent;
        for (int i = 0; i < 256 && cursor != null; i++) {
            if (cursor == child) return true;
            cursor = cursor.getVehicle();
        }
        return false;
    }

    private static final class Cursor {
        final byte[] b;
        int pos;

        Cursor(byte[] b) { this.b = b; }
        private void need(int n) {
            if (this.pos < 0 || n < 0 || this.pos + n > this.b.length) {
                throw new IllegalArgumentException("world snapshot truncated at " + this.pos);
            }
        }
        int u8() { this.need(1); return this.b[this.pos++] & 0xff; }
        int u16() {
            int v = this.u16At(this.pos);
            this.pos += 2;
            return v;
        }
        int i16() { return (short) this.u16(); }
        int i32() {
            int v = this.i32At(this.pos);
            this.pos += 4;
            return v;
        }
        long i64() {
            long lo = this.i32At(this.pos) & 0xffffffffL;
            long hi = this.i32At(this.pos + 4) & 0xffffffffL;
            this.need(8);
            this.pos += 8;
            return lo | hi << 32;
        }
        float f32() { return Float.intBitsToFloat(this.i32()); }
        double f64() {
            long lo = this.i32At(this.pos) & 0xffffffffL;
            long hi = this.i32At(this.pos + 4) & 0xffffffffL;
            this.need(8);
            this.pos += 8;
            return Double.longBitsToDouble(lo | hi << 32);
        }
        int u16At(int at) {
            if (at < 0 || at + 2 > this.b.length) throw new IllegalArgumentException("truncated u16");
            return (this.b[at] & 0xff) | (this.b[at + 1] & 0xff) << 8;
        }
        int i32At(int at) {
            if (at < 0 || at + 4 > this.b.length) throw new IllegalArgumentException("truncated i32");
            return (this.b[at] & 0xff) | (this.b[at + 1] & 0xff) << 8
                | (this.b[at + 2] & 0xff) << 16 | (this.b[at + 3] & 0xff) << 24;
        }
        String string() {
            int n = this.u16();
            this.need(n);
            String s = new String(this.b, this.pos, n, StandardCharsets.UTF_8);
            this.pos += n;
            return s;
        }
        byte[] bytes(int n) {
            this.need(n);
            byte[] out = new byte[n];
            System.arraycopy(this.b, this.pos, out, 0, n);
            this.pos += n;
            return out;
        }
    }

    private static BlockState air() {
        return HorizonBlocks.airState();
    }

    public static BlockState getBlockState(BlockPos pos) {
        if (pos == null) return air();
        Snapshot s = DATA;
        if (s == null) return air();
        int x = pos.getX(), y = pos.getY(), z = pos.getZ();
        int dx = x - s.originX, dz = z - s.originZ;
        if (dx < 0 || dz < 0 || dx >= s.sizeX || dz >= s.sizeZ || y < s.minY || y >= s.minY + s.height) {
            return air();
        }
        int cx = dx >> 4, cz = dz >> 4;
        if ((s.chunkMask & (1 << (cz * s.chunksX + cx))) == 0) return air();
        int sy = (y - s.minY) >> 4;
        Section sec = s.sections[(cz * s.chunksX + cx) * s.sectionCountY + sy];
        if (sec.uniform != null) return sec.uniform;
        int cell = ((y - s.minY) & 15) << 8 | (dz & 15) << 4 | (dx & 15);
        return s.palette[sec.cells[cell] & 0xffff];
    }

    public static FluidState getFluidState(BlockPos pos) {
        return getBlockState(pos).getFluidState();
    }

    /** Packed light (`sky << 4 | block`, vanilla DataLayer layout) at a block, or 0 outside the region/unloaded. */
    public static int getPackedLight(int x, int y, int z) {
        Snapshot s = DATA;
        if (s == null) return 0;
        int dx = x - s.originX, dz = z - s.originZ;
        if (dx < 0 || dz < 0 || dx >= s.sizeX || dz >= s.sizeZ || y < s.minY || y >= s.minY + s.height) {
            return 0;
        }
        int cx = dx >> 4, cz = dz >> 4;
        if ((s.chunkMask & (1 << (cz * s.chunksX + cx))) == 0) return 0;
        int sy = (y - s.minY) >> 4;
        LightSection sec = s.lightSections[(cz * s.chunksX + cx) * s.sectionCountY + sy];
        if (sec.uniform >= 0) return sec.uniform;
        int cell = ((y - s.minY) & 15) << 8 | (dz & 15) << 4 | (dx & 15);
        return sec.cells[cell] & 0xff;
    }

    /** `Level.getBrightness(LightLayer, BlockPos)`: 0..15 sky or block light; 0 outside/unloaded. */
    public static int getBrightness(LightLayer layer, BlockPos pos) {
        if (layer == null || pos == null) return 0;
        int packed = getPackedLight(pos.getX(), pos.getY(), pos.getZ());
        return layer == LightLayer.SKY ? (packed >> 4) & 15 : packed & 15;
    }

    /** `Level.getRawBrightness(BlockPos, skyDarken)`: `max(block, sky - darkening)`. */
    public static int getRawBrightness(BlockPos pos, int skyDarken) {
        if (pos == null) return 0;
        int packed = getPackedLight(pos.getX(), pos.getY(), pos.getZ());
        int sky = ((packed >> 4) & 15) - skyDarken;
        int block = packed & 15;
        return Math.max(block, sky);
    }

    public static boolean canSeeSky(BlockPos pos) {
        return pos != null && getBrightness(LightLayer.SKY, pos) >= 15;
    }

    /** `Level.getBiome(BlockPos)` from the snapshot's 4×4×4 biome grids; empty placeholder outside/unloaded. */
    public static Holder<Biome> getBiome(BlockPos pos) {
        if (pos == null) return HorizonBiomes.empty();
        Snapshot s = DATA;
        if (s == null) return HorizonBiomes.empty();
        int x = pos.getX(), y = pos.getY(), z = pos.getZ();
        int dx = x - s.originX, dz = z - s.originZ;
        if (dx < 0 || dz < 0 || dx >= s.sizeX || dz >= s.sizeZ || y < s.minY || y >= s.minY + s.height) {
            return HorizonBiomes.empty();
        }
        int cx = dx >> 4, cz = dz >> 4;
        if ((s.chunkMask & (1 << (cz * s.chunksX + cx))) == 0) return HorizonBiomes.empty();
        int sy = (y - s.minY) >> 4;
        BiomeSection sec = s.biomeSections[(cz * s.chunksX + cx) * s.sectionCountY + sy];
        if (sec.uniform != null) return sec.uniform;
        int qy = ((y - s.minY) & 15) >> 2;
        int cell = qy << 4 | ((dz & 15) >> 2) << 2 | ((dx & 15) >> 2);
        return s.biomePalette[sec.cells[cell] & 0xffff];
    }

    /** `LevelReader.getNoiseBiome`: quart coordinates map to the quart cell's block position. */
    public static Holder<Biome> getNoiseBiome(int quartX, int quartY, int quartZ) {
        return getBiome(new BlockPos(quartX << 2, quartY << 2, quartZ << 2));
    }

    public static boolean hasChunkAtBlock(int x, int z) {
        Snapshot s = DATA;
        if (s == null) return false;
        int dx = x - s.originX, dz = z - s.originZ;
        if (dx < 0 || dz < 0 || dx >= s.sizeX || dz >= s.sizeZ) return false;
        int cx = dx >> 4, cz = dz >> 4;
        return (s.chunkMask & (1 << (cz * s.chunksX + cx))) != 0;
    }

    public static boolean hasChunkAtChunk(int chunkX, int chunkZ) {
        Snapshot s = DATA;
        if (s == null) return false;
        int cx = chunkX - (s.originX >> 4), cz = chunkZ - (s.originZ >> 4);
        if (cx < 0 || cz < 0 || cx >= s.chunksX || cz >= s.chunksZ) return false;
        return (s.chunkMask & (1 << (cz * s.chunksX + cx))) != 0;
    }

    public static int getHeight(Heightmap.Types type, int x, int z) {
        Snapshot s = DATA;
        if (s == null) return -64;
        int dx = x - s.originX, dz = z - s.originZ;
        if (dx < 0 || dz < 0 || dx >= s.sizeX || dz >= s.sizeZ) return s.minY;
        int cx = dx >> 4, cz = dz >> 4;
        if ((s.chunkMask & (1 << (cz * s.chunksX + cx))) == 0) return s.minY;
        int column = dz * s.sizeX + dx;
        boolean surface = type == Heightmap.Types.WORLD_SURFACE || type == Heightmap.Types.WORLD_SURFACE_WG;
        // OCEAN_FLOOR/MOTION_BLOCKING* share the precomputed motion-blocking height (approximate for
        // the no-leaves variant, whose predicate we do not carry).
        return surface ? s.surfaceHeights[column] : s.motionHeights[column];
    }

    // ---- entity queries ----

    public static List<Entity> getEntities(Entity except, AABB area, Predicate<? super Entity> filter) {
        Snapshot s = DATA;
        if (s == null || area == null) return List.of();
        List<Entity> out = new ArrayList<>();
        for (Entity e : s.entityList) {
            if (e == except || e.isRemoved()) continue;
            if (filter != null && !filter.test(e)) continue;
            if (!area.intersects(e.getBoundingBox())) continue;
            out.add(e);
        }
        return out;
    }

    @SuppressWarnings("unchecked")
    public static <T extends Entity> List<T> getEntities(EntityTypeTest<Entity, T> test, AABB area,
                                                         Predicate<? super T> filter) {
        Snapshot s = DATA;
        if (s == null || area == null) return List.of();
        List<T> out = new ArrayList<>();
        for (Entity e : s.entityList) {
            if (e.isRemoved()) continue;
            T t = test == null ? (T) e : test.tryCast(e);
            if (t == null) continue;
            if (filter != null && !filter.test(t)) continue;
            if (!area.intersects(e.getBoundingBox())) continue;
            out.add(t);
        }
        return out;
    }

    public static List<Player> players() {
        Snapshot s = DATA;
        return s == null ? List.of() : s.players;
    }

    public static List<Entity> allEntities() {
        Snapshot s = DATA;
        return s == null ? List.of() : s.entityList;
    }

    public static Entity getEntity(int id) {
        Snapshot s = DATA;
        return s == null ? null : s.entitiesById.get(id);
    }

    public static Entity getEntity(UUID uuid) {
        Snapshot s = DATA;
        if (s == null || uuid == null) return null;
        for (Entity e : s.entityList) {
            if (uuid.equals(e.getUUID())) return e;
        }
        return null;
    }

    public static int entityCount() {
        Snapshot s = DATA;
        return s == null ? 0 : s.entityList.size();
    }

    // ---- block entities ----

    public static BlockEntity getBlockEntity(BlockPos pos) {
        if (pos == null) return null;
        Snapshot s = DATA;
        return s == null ? null : s.blockEntitiesByPos.get(pos);
    }

    public static int blockEntityCount() {
        Snapshot s = DATA;
        return s == null ? 0 : s.blockEntityList.size();
    }

    public static List<BlockEntity> allBlockEntities() {
        Snapshot s = DATA;
        return s == null ? List.of() : s.blockEntityList;
    }

    public static List<BlockEntityType<?>> blockEntityTypes() {
        Snapshot s = DATA;
        return s == null ? List.of()
            : Collections.unmodifiableList(Arrays.asList(s.blockEntityTypes));
    }

    public static int minYOr(int fallback) { Snapshot s = DATA; return s != null ? s.minY : fallback; }
    public static int heightOr(int fallback) { Snapshot s = DATA; return s != null ? s.height : fallback; }
    public static int maxYOr(int fallback) { Snapshot s = DATA; return s != null ? s.minY + s.height : fallback; }
    public static int logicalHeightOr(int fallback) { Snapshot s = DATA; return s != null ? s.logicalHeight : fallback; }
    public static boolean skylightOr(boolean fallback) { Snapshot s = DATA; return s != null ? s.skylight : fallback; }
    public static boolean ceilingOr(boolean fallback) { Snapshot s = DATA; return s != null ? s.ceiling : fallback; }
    public static float ambientLightOr(float fallback) { Snapshot s = DATA; return s != null ? s.ambientLight : fallback; }
    public static boolean hasSnapshot() { return DATA != null; }
}