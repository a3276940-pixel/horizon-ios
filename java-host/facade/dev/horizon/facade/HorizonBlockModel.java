package dev.horizon.facade;

import java.util.ArrayList;
import java.util.Collections;
import java.util.EnumMap;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import net.minecraft.client.renderer.LightTexture;
import net.minecraft.client.renderer.block.model.BakedQuad;
import net.minecraft.client.renderer.block.model.BlockModelPart;
import net.minecraft.client.renderer.block.model.BlockStateModel;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.core.Direction;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.block.RenderShape;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.shapes.VoxelShape;

/**
 * Horizon's facade model for one {@link BlockState}. States with a fed v2 state model (see
 * {@link HorizonModels}) render each referenced baked model as its own {@link HorizonBlockModelPart}:
 * a single variant choice selects one model, and a multipart state appends one part per part choice
 * (seeded identically per part). All other states fall back to turning the state's outline
 * {@link VoxelShape} boxes into outward-facing quads textured with the block's sprite(s) from
 * {@link HorizonSprites}.
 *
 * <p>Faces are grouped like vanilla's baked quad collection: boundary faces that face outward live in the
 * per-direction cull lists, while inset/internal faces live in the unculled list. {@code getQuads(dir)}
 * returns the cull list for that direction and {@code getQuads(null)} returns the unculled list.
 *
 * <p>Common blocks get per-face sprites from their state properties (log ends by {@code axis}, furnace
 * fronts by {@code facing}/{@code lit}, grass/podzol/mycelium/dirt-path tops, crafting table, etc.); the
 * rest fall back to the block's primary sprite resolved through {@link #resolveSprite}.
 */
public final class HorizonBlockModel implements BlockStateModel {
    private static final Direction[] DIRECTIONS = Direction.values();
    private static final String[] SHAPE_SUFFIXES = {
        "_slab", "_stairs", "_wall", "_fence_gate", "_fence", "_pressure_plate", "_button"
    };
    /**
     * Per-quad v3 light/AO metadata, keyed by BakedQuad identity. Cleared lazily whenever the model
     * feed version changes (and above a hard cap), so rebuilds do not retain old quads.
     */
    private static final IdentityHashMap<BakedQuad, QuadMeta> QUAD_META = new IdentityHashMap<>();
    private static final int QUAD_META_LIMIT = 100_000;
    private static long quadMetaVersion = -1L;

    private static final class QuadMeta {
        final int blockLight;
        final int skyLight;
        final boolean ambientOcclusion;
        final boolean hasLight;

        QuadMeta(int blockLight, int skyLight, boolean ambientOcclusion, boolean hasLight) {
            this.blockLight = blockLight;
            this.skyLight = skyLight;
            this.ambientOcclusion = ambientOcclusion;
            this.hasLight = hasLight;
        }
    }

    private static void registerQuadMeta(BakedQuad quad, QuadMeta meta) {
        if (quad == null) return;
        synchronized (QUAD_META) {
            long current = HorizonModels.version();
            if (current != quadMetaVersion || QUAD_META.size() >= QUAD_META_LIMIT) {
                QUAD_META.clear();
                quadMetaVersion = current;
            }
            QUAD_META.put(quad, meta);
        }
    }

    private static QuadMeta quadMeta(BakedQuad quad) {
        if (quad == null) return null;
        synchronized (QUAD_META) {
            return QUAD_META.get(quad);
        }
    }

    /** Horizon: the effective ambient-occlusion flag carried by a fed quad, or {@code defaultAo}. */
    public static boolean horizon$ambientOcclusion(BakedQuad quad, boolean defaultAo) {
        QuadMeta meta = quadMeta(quad);
        return meta != null ? meta.ambientOcclusion : defaultAo;
    }

    /** Horizon: whether a fed quad carried v3 block/sky light values. */
    public static boolean horizon$hasLight(BakedQuad quad) {
        QuadMeta meta = quadMeta(quad);
        return meta != null && meta.hasLight;
    }

    /** Horizon: the fed block light (0..15) of a quad, or 0 when none was fed. */
    public static int horizon$blockLight(BakedQuad quad) {
        QuadMeta meta = quadMeta(quad);
        return meta != null && meta.hasLight ? meta.blockLight : 0;
    }

    /** Horizon: the fed sky light (0..15) of a quad, or 0 when none was fed. */
    public static int horizon$skyLight(BakedQuad quad) {
        QuadMeta meta = quadMeta(quad);
        return meta != null && meta.hasLight ? meta.skyLight : 0;
    }

    /**
     * Horizon: the packed lightmap value for one quad, applying the quad's {@code lightEmission}
     * (fed as {@code max(blockLight, skyLight)} for v3 quads) like vanilla's vertex consumer.
     */
    public static int horizon$light(BakedQuad quad, int packedLight) {
        if (quad == null) return packedLight;
        try {
            int emission = quad.lightEmission();
            return emission != 0 ? LightTexture.lightCoordsWithEmission(packedLight, emission) : packedLight;
        } catch (Throwable ignored) {
            return packedLight;
        }
    }

    private final TextureAtlasSprite sprite;
    private final List<BakedQuad> allQuads;
    private final List<BakedQuad> unculledQuads;
    private final Map<Direction, List<BakedQuad>> cullQuads;
    private final HorizonBlockModelPart part;
    private final HorizonModels.StateModel fedState;
    private final Map<HorizonModels.BakedModel, HorizonBlockModelPart> fedParts;

    public HorizonBlockModel(BlockState state) {
        String id = "minecraft:air";
        Map<String, Comparable<?>> props = Collections.emptyMap();
        try {
            if (state != null && state.getBlock() != null) {
                String raw = state.getBlock().horizon$id();
                if (raw != null && !raw.isEmpty()) id = raw;
                Map<Property<?>, Comparable<?>> values = state.getValues();
                if (values != null && !values.isEmpty()) {
                    Map<String, Comparable<?>> byName = new HashMap<>();
                    for (Map.Entry<Property<?>, Comparable<?>> entry : values.entrySet()) {
                        Property<?> property = entry.getKey();
                        if (property == null || entry.getValue() == null) continue;
                        byName.put(property.getName(), entry.getValue());
                    }
                    if (!byName.isEmpty()) props = byName;
                }
            }
        } catch (Throwable ignored) {}
        String namespace = "minecraft";
        String path = id;
        int colon = id.indexOf(':');
        if (colon >= 0) {
            if (colon > 0) namespace = id.substring(0, colon);
            path = colon + 1 < id.length() ? id.substring(colon + 1) : "";
        }
        this.sprite = resolveSprite(namespace, path);

        HorizonModels.StateModel fed = null;
        try {
            fed = HorizonModels.lookup(HorizonModels.key(state));
        } catch (Throwable ignored) {
            fed = null;
        }

        EnumMap<Direction, TextureAtlasSprite> faceSprites = new EnumMap<>(Direction.class);
        for (Direction direction : DIRECTIONS) faceSprites.put(direction, this.sprite);
        boolean[] tintedFaces = new boolean[DIRECTIONS.length];
        try {
            setupFaceSprites(namespace, path, props, this.sprite, faceSprites, tintedFaces);
        } catch (Throwable ignored) {
            for (Direction direction : DIRECTIONS) faceSprites.put(direction, this.sprite);
            for (int i = 0; i < tintedFaces.length; i++) tintedFaces[i] = false;
        }

        Map<Direction, List<BakedQuad>> cull = new EnumMap<>(Direction.class);
        for (Direction direction : DIRECTIONS) cull.put(direction, new ArrayList<>());
        List<BakedQuad> unculled = new ArrayList<>();
        List<BakedQuad> all = new ArrayList<>();
        HorizonModels.StateModel usedFed = null;
        Map<HorizonModels.BakedModel, HorizonBlockModelPart> fedPartMap = null;

        boolean renderable = false;
        try {
            renderable = state != null && !state.isAir() && state.getRenderShape() == RenderShape.MODEL
                && !isLiquidBlock(path);
        } catch (Throwable ignored) {}

        if (fed != null && renderable) {
            try {
                IdentityHashMap<HorizonModels.BakedModel, HorizonBlockModelPart> built = new IdentityHashMap<>();
                List<HorizonBlockModelPart> ordered = new ArrayList<>();
                if (fed.isMultipart()) {
                    HorizonModels.Choice[] multipart = fed.multipart;
                    if (multipart != null) {
                        for (HorizonModels.Choice choice : multipart) {
                            addChoiceModels(choice, built, ordered, this.sprite);
                        }
                    }
                } else {
                    addChoiceModels(fed.variant, built, ordered, this.sprite);
                }
                for (HorizonBlockModelPart part : ordered) {
                    all.addAll(part.allQuads());
                    for (Direction direction : DIRECTIONS) {
                        List<BakedQuad> list = part.getQuads(direction);
                        if (list != null && !list.isEmpty()) cull.get(direction).addAll(list);
                    }
                    List<BakedQuad> partUnculled = part.getQuads(null);
                    if (partUnculled != null && !partUnculled.isEmpty()) unculled.addAll(partUnculled);
                }
                usedFed = fed;
                fedPartMap = built;
            } catch (Throwable ignored) {
                usedFed = null;
                fedPartMap = null;
                for (Direction direction : DIRECTIONS) cull.get(direction).clear();
                unculled.clear();
                all.clear();
            }
        } else {
            try {
                if (renderable) {
                    VoxelShape shape = state.getShape(null, null);
                    if (shape != null) {
                        List<AABB> boxes = shape.toAabbs();
                        if (boxes != null) {
                            for (AABB box : boxes) {
                                if (box == null) continue;
                                addBox(box, faceSprites, tintedFaces, this.sprite, cull, unculled, all);
                            }
                        }
                    }
                }
            } catch (Throwable ignored) {
                for (Direction direction : DIRECTIONS) cull.get(direction).clear();
                unculled.clear();
                all.clear();
            }
        }
        Map<Direction, List<BakedQuad>> frozen = freezeDirections(cull);
        this.cullQuads = frozen;
        this.unculledQuads = freezeList(unculled);
        this.allQuads = freezeList(all);
        this.fedState = usedFed;
        this.fedParts = fedPartMap;
        this.part = new HorizonBlockModelPart(this.allQuads, this.unculledQuads, this.cullQuads,
            firstSprite(this.allQuads, this.sprite));
    }

    @Override public void collectParts(RandomSource random, List<BlockModelPart> parts) {
        if (parts == null) return;
        if (this.fedState == null) {
            parts.add(this.part);
            return;
        }
        RandomSource r = random != null ? random : RandomSource.create(0L);
        if (this.fedState.isMultipart()) {
            HorizonModels.Choice[] multipart = this.fedState.multipart;
            if (multipart == null || multipart.length == 0) return;
            long seed = r.nextLong();
            for (HorizonModels.Choice choice : multipart) {
                if (choice == null) continue;
                r.setSeed(seed);
                HorizonModels.BakedModel model = choice.pickModel(r);
                BlockModelPart part = this.partFor(model);
                if (part != null) parts.add(part);
            }
            return;
        }
        HorizonModels.Choice variant = this.fedState.variant;
        if (variant == null) return;
        HorizonModels.BakedModel model = variant.pickModel(r);
        BlockModelPart part = this.partFor(model);
        if (part != null) parts.add(part);
    }

    private BlockModelPart partFor(HorizonModels.BakedModel model) {
        if (model == null || this.fedParts == null) return null;
        return this.fedParts.get(model);
    }

    List<BakedQuad> quadsFor(Direction face) {
        if (face == null) return this.unculledQuads;
        List<BakedQuad> list = this.cullQuads.get(face);
        return list != null ? list : List.of();
    }

    /** Every quad of this model (all fed models' quads or the fallback quads), e.g. for item/icon rendering. */
    public List<BakedQuad> allQuads() {
        return this.allQuads;
    }

    public boolean aoEnabled() {
        if (this.fedState != null && this.fedParts != null) {
            for (HorizonBlockModelPart part : this.fedParts.values()) {
                if (part != null && part.useAmbientOcclusion()) return true;
            }
            return false;
        }
        return this.part != null && this.part.useAmbientOcclusion();
    }

    @Override public TextureAtlasSprite particleIcon() {
        return firstSprite(this.allQuads, this.sprite);
    }

    /**
     * Horizon: the per-position model seed matching {@code horizon_core::random::position_seed}
     * ({@code Mth.getSeed}).
     */
    public static long horizon$positionSeed(int x, int y, int z) {
        long mixed = (long) (x * 3129871) ^ ((long) z * 116129781L) ^ (long) y;
        mixed = mixed * mixed * 42317861L + mixed * 11L;
        return mixed >> 16;
    }

    private static void addChoiceModels(HorizonModels.Choice choice,
                                        Map<HorizonModels.BakedModel, HorizonBlockModelPart> built,
                                        List<HorizonBlockModelPart> ordered,
                                        TextureAtlasSprite fallbackSprite) {
        if (choice == null) return;
        int count = choice.entryCount();
        for (int i = 0; i < count; i++) {
            HorizonModels.BakedModel model = choice.modelAt(i);
            if (model == null || built.containsKey(model)) continue;
            HorizonBlockModelPart part = buildFedPart(model, fallbackSprite);
            built.put(model, part);
            ordered.add(part);
        }
    }

    private static HorizonBlockModelPart buildFedPart(HorizonModels.BakedModel model,
                                                      TextureAtlasSprite fallbackSprite) {
        Map<Direction, List<BakedQuad>> cull = new EnumMap<>(Direction.class);
        for (Direction direction : DIRECTIONS) cull.put(direction, new ArrayList<>());
        List<BakedQuad> unculled = new ArrayList<>();
        List<BakedQuad> all = new ArrayList<>();
        try {
            addFedQuads(model, fallbackSprite, cull, unculled, all);
        } catch (Throwable ignored) {
            for (Direction direction : DIRECTIONS) cull.get(direction).clear();
            unculled.clear();
            all.clear();
        }
        Map<Direction, List<BakedQuad>> frozen = freezeDirections(cull);
        List<BakedQuad> frozenUnculled = freezeList(unculled);
        List<BakedQuad> frozenAll = freezeList(all);
        return new HorizonBlockModelPart(frozenAll, frozenUnculled, frozen,
            firstSprite(frozenAll, fallbackSprite), model.ambientOcclusion);
    }

    private static Map<Direction, List<BakedQuad>> freezeDirections(Map<Direction, List<BakedQuad>> cull) {
        EnumMap<Direction, List<BakedQuad>> frozen = new EnumMap<>(Direction.class);
        for (Direction direction : DIRECTIONS) {
            List<BakedQuad> list = cull != null ? cull.get(direction) : null;
            frozen.put(direction, list == null || list.isEmpty() ? List.of() : List.copyOf(list));
        }
        return Collections.unmodifiableMap(frozen);
    }

    private static List<BakedQuad> freezeList(List<BakedQuad> list) {
        return list == null || list.isEmpty() ? List.of() : List.copyOf(list);
    }

    private static TextureAtlasSprite firstSprite(List<BakedQuad> quads, TextureAtlasSprite fallback) {
        if (quads != null) {
            for (BakedQuad quad : quads) {
                if (quad != null && quad.sprite() != null) return quad.sprite();
            }
        }
        return fallback;
    }

    /** Turns a fed baked model (Rust-baked quads) into BakedQuads, grouping culled faces by cull direction. */
    private static void addFedQuads(HorizonModels.BakedModel model, TextureAtlasSprite fallbackSprite,
                                    Map<Direction, List<BakedQuad>> cull, List<BakedQuad> unculled,
                                    List<BakedQuad> all) {
        if (model == null || model.quads == null) return;
        for (HorizonModels.Quad q : model.quads) {
            if (q == null) continue;
            String spriteId = q.sprite;
            TextureAtlasSprite sp = null;
            try {
                if (spriteId != null && !spriteId.isEmpty()) {
                    if (spriteId.indexOf(':') < 0) spriteId = "minecraft:" + spriteId;
                    ResourceLocation rl = ResourceLocation.tryParse(spriteId);
                    if (rl != null) sp = TextureAtlasSprite.horizon$of(rl);
                }
            } catch (Throwable ignored) {
                sp = null;
            }
            if (sp == null) sp = fallbackSprite;
            int vertexColor = q.color != 0 ? q.color : -1;
            int lightEmission = Math.max(q.blockLight, q.skyLight);
            int[] vertices = new int[32];
            for (int i = 0; i < 4; i++) {
                int o = i * 8;
                float x = q.positions != null && i < q.positions.length && q.positions[i] != null && q.positions[i].length >= 3
                    ? q.positions[i][0] : 0.0F;
                float y = q.positions != null && i < q.positions.length && q.positions[i] != null && q.positions[i].length >= 3
                    ? q.positions[i][1] : 0.0F;
                float z = q.positions != null && i < q.positions.length && q.positions[i] != null && q.positions[i].length >= 3
                    ? q.positions[i][2] : 0.0F;
                float u = q.uv != null && i < q.uv.length && q.uv[i] != null && q.uv[i].length >= 2
                    ? q.uv[i][0] : 0.0F;
                float v = q.uv != null && i < q.uv.length && q.uv[i] != null && q.uv[i].length >= 2
                    ? q.uv[i][1] : 0.0F;
                vertices[o] = Float.floatToRawIntBits(x);
                vertices[o + 1] = Float.floatToRawIntBits(y);
                vertices[o + 2] = Float.floatToRawIntBits(z);
                vertices[o + 3] = vertexColor;
                vertices[o + 4] = Float.floatToRawIntBits(sp != null ? sp.getU(u) : 0.0F);
                vertices[o + 5] = Float.floatToRawIntBits(sp != null ? sp.getV(v) : 0.0F);
                vertices[o + 6] = 0;
                vertices[o + 7] = 0;
            }
            Direction facing = DIRECTIONS[Math.max(0, Math.min(DIRECTIONS.length - 1, q.facing))];
            BakedQuad quad = new BakedQuad(vertices, q.tintIndex, facing, sp, q.shade, lightEmission);
            registerQuadMeta(quad, new QuadMeta(q.blockLight, q.skyLight, q.ambientOcclusion, q.hasLight));
            if (q.cull >= 0 && q.cull <= 5) {
                List<BakedQuad> list = cull != null ? cull.get(DIRECTIONS[q.cull]) : null;
                if (list != null) list.add(quad);
            } else if (unculled != null) {
                unculled.add(quad);
            }
            if (all != null) all.add(quad);
        }
    }

    private static boolean isLiquidBlock(String path) {
        return "water".equals(path) || "flowing_water".equals(path)
            || "lava".equals(path) || "flowing_lava".equals(path);
    }

    private static boolean isTinted(String path) {
        if (path == null || path.isEmpty()) return false;
        return path.contains("leaves") || path.contains("grass") || "fern".equals(path) || "large_fern".equals(path)
            || "vine".equals(path) || "lily_pad".equals(path) || "sugar_cane".equals(path)
            || "water".equals(path) || "flowing_water".equals(path) || "bubble_column".equals(path)
            || path.contains("double_plant") || path.contains("flower") || path.endsWith("_tulip")
            || "sunflower".equals(path) || "lilac".equals(path) || "rose_bush".equals(path) || "peony".equals(path);
    }

    private static TextureAtlasSprite resolveSprite(String namespace, String path) {
        String ns = namespace == null || namespace.isEmpty() ? "minecraft" : namespace;
        if (path == null) path = "air";
        Set<String> candidates = new LinkedHashSet<>();
        if ("water".equals(path) || "flowing_water".equals(path) || "bubble_column".equals(path)) {
            candidates.add(ns + ":block/water_still");
        } else if ("lava".equals(path) || "flowing_lava".equals(path)) {
            candidates.add(ns + ":block/lava_still");
        } else if ("grass_block".equals(path)) {
            candidates.add(ns + ":block/grass_block_top");
            candidates.add(ns + ":block/grass_block_side");
        } else if ("grass_path".equals(path) || "dirt_path".equals(path)) {
            candidates.add(ns + ":block/dirt_path_top");
            candidates.add(ns + ":block/dirt_path_side");
        }
        String primary = ns + ":block/" + path;
        candidates.add(primary);
        if ("chest".equals(path) || "trapped_chest".equals(path)) {
            candidates.add(ns + ":block/oak_planks");
        } else if ("ender_chest".equals(path)) {
            candidates.add(ns + ":block/obsidian");
        } else if ("decorated_pot".equals(path)) {
            candidates.add(ns + ":block/decorated_pot_side");
            candidates.add(ns + ":block/terracotta");
        } else if (path.endsWith("_skull") || path.endsWith("_head")) {
            candidates.add(ns + ":block/bone_block_side");
        } else if (path.endsWith("_sign") || path.endsWith("_bed") || path.endsWith("_banner")) {
            String signBase = path;
            for (String suffix : new String[]{"_wall_hanging_sign", "_wall_sign", "_hanging_sign", "_sign", "_wall_banner", "_banner", "_bed"}) {
                if (signBase.endsWith(suffix) && signBase.length() > suffix.length()) {
                    signBase = signBase.substring(0, signBase.length() - suffix.length());
                    break;
                }
            }
            if (!signBase.isEmpty() && !signBase.equals(path)) {
                candidates.add(ns + ":block/" + signBase + "_planks");
                candidates.add(ns + ":block/" + signBase + "_wool");
            }
        }
        if (candidates.size() == 1) {
            String[] generic = {"_side", "_top", "_front", "_planks", "_still"};
            for (String suffix : generic) candidates.add(ns + ":block/" + path + suffix);
        }
        String base = null;
        for (String suffix : SHAPE_SUFFIXES) {
            if (path.endsWith(suffix) && path.length() > suffix.length()) {
                base = path.substring(0, path.length() - suffix.length());
                break;
            }
        }
        if (base != null && !base.isEmpty()) {
            candidates.add(ns + ":block/" + base);
            candidates.add(ns + ":block/" + base + "_planks");
            candidates.add(ns + ":block/" + base + "s");
            candidates.add(ns + ":block/" + base + "_block");
        }
        if (path.endsWith("_carpet") && path.length() > "_carpet".length()) {
            candidates.add(ns + ":block/" + path.substring(0, path.length() - "_carpet".length()) + "_wool");
        }
        String chosen = primary;
        for (String candidate : candidates) {
            if (HorizonSprites.lookup(candidate) != null) {
                chosen = candidate;
                break;
            }
        }
        ResourceLocation location = ResourceLocation.tryParse(chosen);
        if (location == null) location = ResourceLocation.withDefaultNamespace("block/stone");
        return TextureAtlasSprite.horizon$of(location);
    }

    private static TextureAtlasSprite pick(String namespace, TextureAtlasSprite fallback, String... candidates) {
        String ns = namespace == null || namespace.isEmpty() ? "minecraft" : namespace;
        if (candidates != null) {
            for (String candidate : candidates) {
                if (candidate == null || candidate.isEmpty()) continue;
                String full = candidate.indexOf(':') >= 0 ? candidate : ns + ":" + candidate;
                if (HorizonSprites.lookup(full) != null) {
                    ResourceLocation location = ResourceLocation.tryParse(full);
                    if (location != null) return TextureAtlasSprite.horizon$of(location);
                }
            }
        }
        return fallback;
    }

    private static void setAll(Map<Direction, TextureAtlasSprite> faces, TextureAtlasSprite sprite) {
        if (faces == null || sprite == null) return;
        for (Direction direction : DIRECTIONS) faces.put(direction, sprite);
    }

    private static void setHorizontal(Map<Direction, TextureAtlasSprite> faces, TextureAtlasSprite sprite, Direction except) {
        if (faces == null || sprite == null) return;
        for (Direction direction : DIRECTIONS) {
            if (direction == Direction.UP || direction == Direction.DOWN || direction == except) continue;
            faces.put(direction, sprite);
        }
    }

    private static void setupFaceSprites(String namespace, String path, Map<String, Comparable<?>> props,
                                         TextureAtlasSprite primary,
                                         EnumMap<Direction, TextureAtlasSprite> faces, boolean[] tinted) {
        if (path == null || path.isEmpty() || primary == null || faces == null || tinted == null) return;
        boolean baseTint = isTinted(path)
            && !"grass_block".equals(path) && !"grass_path".equals(path) && !"dirt_path".equals(path);
        if (baseTint) {
            for (Direction direction : DIRECTIONS) tinted[direction.ordinal()] = true;
        }
        if (applyPillar(namespace, path, props, primary, faces)) return;

        Direction facing = propDirection(props, "facing", Direction.NORTH);
        boolean lit = propBool(props, "lit");

        if ("grass_block".equals(path)) {
            faces.put(Direction.UP, pick(namespace, primary, "block/grass_block_top"));
            faces.put(Direction.DOWN, pick(namespace, primary, "block/dirt"));
            boolean snowy = propBool(props, "snowy");
            TextureAtlasSprite side = snowy
                ? pick(namespace, primary, "block/grass_block_snow", "block/grass_block_side")
                : pick(namespace, primary, "block/grass_block_side");
            setHorizontal(faces, side, null);
            for (Direction direction : DIRECTIONS) tinted[direction.ordinal()] = false;
            tinted[Direction.UP.ordinal()] = true;
        } else if ("podzol".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/podzol_side");
            faces.put(Direction.UP, pick(namespace, side, "block/podzol_top"));
            faces.put(Direction.DOWN, pick(namespace, primary, "block/dirt"));
            setHorizontal(faces, side, null);
        } else if ("mycelium".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/mycelium_side");
            faces.put(Direction.UP, pick(namespace, side, "block/mycelium_top"));
            faces.put(Direction.DOWN, pick(namespace, primary, "block/dirt"));
            setHorizontal(faces, side, null);
        } else if ("dirt_path".equals(path) || "grass_path".equals(path)) {
            TextureAtlasSprite top = pick(namespace, primary, "block/dirt_path_top", "block/grass_path_top");
            TextureAtlasSprite side = pick(namespace, primary, "block/dirt_path_side", "block/grass_path_side", "block/dirt");
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, pick(namespace, primary, "block/dirt"));
            setHorizontal(faces, side, null);
        } else if ("crafting_table".equals(path)) {
            faces.put(Direction.UP, pick(namespace, primary, "block/crafting_table_top"));
            faces.put(Direction.DOWN, pick(namespace, primary, "block/oak_planks"));
            faces.put(Direction.NORTH, pick(namespace, primary, "block/crafting_table_front", "block/crafting_table_side"));
            TextureAtlasSprite side = pick(namespace, primary, "block/crafting_table_side", "block/crafting_table_front");
            faces.put(Direction.SOUTH, side);
            faces.put(Direction.WEST, side);
            faces.put(Direction.EAST, side);
        } else if ("furnace".equals(path) || "blast_furnace".equals(path) || "smoker".equals(path)) {
            String base = "block/" + path;
            String frontOff = base + "_front";
            String frontOn = base + "_front_on";
            String sideName = base + "_side";
            String topName = base + "_top";
            String bottomName = base + "_bottom";
            TextureAtlasSprite top = pick(namespace, primary, topName, sideName, frontOff);
            TextureAtlasSprite side = pick(namespace, top, sideName, topName, frontOff);
            TextureAtlasSprite bottom = pick(namespace, top, bottomName, topName, sideName);
            TextureAtlasSprite frontOffSprite = pick(namespace, side, frontOff, sideName);
            TextureAtlasSprite front = lit ? pick(namespace, frontOffSprite, frontOn, frontOff) : frontOffSprite;
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, bottom);
            faces.put(facing, front);
        } else if ("dispenser".equals(path) || "dropper".equals(path)) {
            String base = "block/" + path;
            TextureAtlasSprite side = pick(namespace, primary, base + "_side", base + "_top", base + "_front");
            TextureAtlasSprite top = pick(namespace, side, base + "_top", base + "_side");
            TextureAtlasSprite front = pick(namespace, side, base + "_front", base + "_front_vertical");
            if (facing == Direction.UP || facing == Direction.DOWN) {
                front = pick(namespace, front, base + "_front_vertical", base + "_front");
            }
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, top);
            faces.put(facing, front);
        } else if ("observer".equals(path)) {
            boolean powered = propBool(props, "powered");
            TextureAtlasSprite side = pick(namespace, primary, "block/observer_side", "block/observer_top", "block/observer_back");
            TextureAtlasSprite top = pick(namespace, side, "block/observer_top", "block/observer_side");
            TextureAtlasSprite front = pick(namespace, side, "block/observer_front", "block/observer_top");
            TextureAtlasSprite backOff = pick(namespace, side, "block/observer_back", "block/observer_top");
            TextureAtlasSprite back = powered ? pick(namespace, backOff, "block/observer_back_on", "block/observer_back") : backOff;
            setAll(faces, side);
            Direction backDir = facing.getOpposite();
            for (Direction direction : DIRECTIONS) {
                if (direction == facing) faces.put(direction, front);
                else if (direction == backDir) faces.put(direction, back);
                else if (direction.getAxis() == Direction.Axis.Y) faces.put(direction, top);
                else faces.put(direction, side);
            }
        } else if ("piston".equals(path) || "sticky_piston".equals(path)) {
            boolean sticky = "sticky_piston".equals(path);
            TextureAtlasSprite side = pick(namespace, primary, "block/piston_side", "block/piston_top");
            TextureAtlasSprite front = sticky
                ? pick(namespace, side, "block/sticky_piston", "block/piston_top")
                : pick(namespace, side, "block/piston_top", "block/sticky_piston");
            TextureAtlasSprite back = pick(namespace, side, "block/piston_bottom", "block/piston_side");
            setAll(faces, side);
            faces.put(facing, front);
            faces.put(facing.getOpposite(), back);
        } else if ("beehive".equals(path) || "bee_nest".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/" + path + "_side", "block/" + path + "_front");
            TextureAtlasSprite front = pick(namespace, side, "block/" + path + "_front");
            TextureAtlasSprite end = pick(namespace, side, "block/" + path + "_end", "block/" + path + "_top");
            setAll(faces, side);
            faces.put(Direction.UP, end);
            faces.put(Direction.DOWN, end);
            faces.put(facing, front);
        } else if ("barrel".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/barrel_side");
            TextureAtlasSprite top = pick(namespace, side, "block/barrel_top");
            TextureAtlasSprite bottom = pick(namespace, side, "block/barrel_bottom", "block/barrel_top");
            setAll(faces, side);
            faces.put(facing, top);
            faces.put(facing.getOpposite(), bottom);
        } else if ("loom".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/loom_side", "block/loom_top");
            TextureAtlasSprite top = pick(namespace, side, "block/loom_top", "block/loom_side");
            TextureAtlasSprite bottom = pick(namespace, side, "block/loom_bottom", "block/loom_side");
            TextureAtlasSprite front = pick(namespace, side, "block/loom_front", "block/loom_side");
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, bottom);
            if (facing != Direction.UP && facing != Direction.DOWN) faces.put(facing, front);
        } else if ("cartography_table".equals(path)) {
            TextureAtlasSprite side3 = pick(namespace, primary, "block/cartography_table_side3",
                "block/cartography_table_side2", "block/cartography_table_side1", "block/cartography_table_top");
            TextureAtlasSprite side2 = pick(namespace, side3, "block/cartography_table_side2", "block/cartography_table_side1");
            TextureAtlasSprite side1 = pick(namespace, side2, "block/cartography_table_side1");
            TextureAtlasSprite top = pick(namespace, side3, "block/cartography_table_top");
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, pick(namespace, top, "block/dark_oak_planks", "block/oak_planks"));
            faces.put(Direction.NORTH, side3);
            faces.put(Direction.EAST, side3);
            faces.put(Direction.SOUTH, side2);
            faces.put(Direction.WEST, side1);
        } else if ("fletching_table".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/fletching_table_side", "block/fletching_table_front");
            TextureAtlasSprite top = pick(namespace, side, "block/fletching_table_top");
            TextureAtlasSprite bottom = pick(namespace, side, "block/birch_planks");
            TextureAtlasSprite front = pick(namespace, side, "block/fletching_table_front");
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, bottom);
            faces.put(Direction.NORTH, front);
            faces.put(Direction.SOUTH, front);
        } else if ("smithing_table".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/smithing_table_side", "block/smithing_table_front");
            TextureAtlasSprite top = pick(namespace, side, "block/smithing_table_top");
            TextureAtlasSprite bottom = pick(namespace, side, "block/smithing_table_bottom", "block/dark_oak_planks");
            TextureAtlasSprite front = pick(namespace, side, "block/smithing_table_front");
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, bottom);
            faces.put(Direction.NORTH, front);
            faces.put(Direction.SOUTH, front);
        } else if ("composter".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/composter_side");
            TextureAtlasSprite top = pick(namespace, side, "block/composter_top");
            TextureAtlasSprite bottom = pick(namespace, side, "block/composter_bottom");
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, bottom);
        } else if ("bookshelf".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/bookshelf");
            TextureAtlasSprite planks = pick(namespace, side, "block/oak_planks");
            setAll(faces, side);
            faces.put(Direction.UP, planks);
            faces.put(Direction.DOWN, planks);
        } else if ("chiseled_bookshelf".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/chiseled_bookshelf_side",
                "block/chiseled_bookshelf_top", "block/oak_planks");
            TextureAtlasSprite top = pick(namespace, side, "block/chiseled_bookshelf_top", "block/oak_planks");
            TextureAtlasSprite front = pick(namespace, side, "block/chiseled_bookshelf_front",
                "block/chiseled_bookshelf_empty", "block/chiseled_bookshelf_side", "block/oak_planks");
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, top);
            if (facing != Direction.UP && facing != Direction.DOWN) faces.put(facing, front);
        } else if ("tnt".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/tnt_side");
            TextureAtlasSprite top = pick(namespace, side, "block/tnt_top");
            TextureAtlasSprite bottom = pick(namespace, side, "block/tnt_bottom");
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, bottom);
        } else if ("pumpkin".equals(path) || "carved_pumpkin".equals(path) || "jack_o_lantern".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/pumpkin_side");
            TextureAtlasSprite top = pick(namespace, side, "block/pumpkin_top");
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, top);
            if ("carved_pumpkin".equals(path)) {
                TextureAtlasSprite front = pick(namespace, side, "block/carved_pumpkin", "block/carved_pumpkin_front", "block/pumpkin_side");
                if (facing != Direction.UP && facing != Direction.DOWN) faces.put(facing, front);
            } else if ("jack_o_lantern".equals(path)) {
                TextureAtlasSprite front = pick(namespace, side, "block/jack_o_lantern", "block/jack_o_lantern_front", "block/pumpkin_side");
                if (facing != Direction.UP && facing != Direction.DOWN) faces.put(facing, front);
            }
        } else if ("melon".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/melon_side");
            TextureAtlasSprite top = pick(namespace, side, "block/melon_top");
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, top);
        } else if ("cactus".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/cactus_side");
            TextureAtlasSprite top = pick(namespace, side, "block/cactus_top");
            TextureAtlasSprite bottom = pick(namespace, side, "block/cactus_bottom");
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, bottom);
        } else if ("enchanting_table".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/enchanting_table_side");
            TextureAtlasSprite top = pick(namespace, side, "block/enchanting_table_top");
            TextureAtlasSprite bottom = pick(namespace, side, "block/enchanting_table_bottom");
            setAll(faces, side);
            faces.put(Direction.UP, top);
            faces.put(Direction.DOWN, bottom);
        } else if ("jukebox".equals(path)) {
            TextureAtlasSprite side = pick(namespace, primary, "block/jukebox_side");
            TextureAtlasSprite top = pick(namespace, side, "block/jukebox_top");
            setAll(faces, side);
            faces.put(Direction.UP, top);
        }
    }

    private static boolean applyPillar(String namespace, String path, Map<String, Comparable<?>> props,
                                       TextureAtlasSprite primary, Map<Direction, TextureAtlasSprite> faces) {
        if (path == null || path.isEmpty()) return false;
        if (path.endsWith("_wood")) {
            String logPath = path.substring(0, path.length() - "_wood".length()) + "_log";
            TextureAtlasSprite side = pick(namespace, primary, "block/" + logPath, "block/" + path);
            setAll(faces, side);
            return true;
        }
        if (path.endsWith("_hyphae")) {
            String stemPath = path.substring(0, path.length() - "_hyphae".length()) + "_stem";
            TextureAtlasSprite side = pick(namespace, primary, "block/" + stemPath, "block/" + path);
            setAll(faces, side);
            return true;
        }
        String sidePath = null;
        String endPath = null;
        if (path.endsWith("_log") || path.endsWith("_stem")) {
            sidePath = "block/" + path;
            endPath = "block/" + path + "_top";
        } else if ("hay_block".equals(path)) {
            sidePath = "block/hay_block_side"; endPath = "block/hay_block_top";
        } else if ("quartz_pillar".equals(path)) {
            sidePath = "block/quartz_pillar"; endPath = "block/quartz_pillar_top";
        } else if ("purpur_pillar".equals(path)) {
            sidePath = "block/purpur_pillar"; endPath = "block/purpur_pillar_top";
        } else if ("bone_block".equals(path)) {
            sidePath = "block/bone_block_side"; endPath = "block/bone_block_top";
        } else if ("basalt".equals(path)) {
            sidePath = "block/basalt_side"; endPath = "block/basalt_top";
        } else if ("polished_basalt".equals(path)) {
            sidePath = "block/polished_basalt_side"; endPath = "block/polished_basalt_top";
        } else if ("bamboo_block".equals(path)) {
            sidePath = "block/bamboo_block"; endPath = "block/bamboo_block_top";
        } else if ("stripped_bamboo_block".equals(path)) {
            sidePath = "block/stripped_bamboo_block"; endPath = "block/stripped_bamboo_block_top";
        } else if ("muddy_mangrove_roots".equals(path)) {
            sidePath = "block/muddy_mangrove_roots_side"; endPath = "block/muddy_mangrove_roots_top";
        } else if ("ochre_froglight".equals(path) || "verdant_froglight".equals(path) || "pearlescent_froglight".equals(path)) {
            sidePath = "block/" + path + "_side"; endPath = "block/" + path + "_top";
        }
        if (sidePath == null) return false;
        TextureAtlasSprite side = pick(namespace, primary, sidePath, "block/" + path);
        TextureAtlasSprite end = pick(namespace, side, endPath, sidePath);
        setAll(faces, side);
        Direction.Axis axis = propAxis(props);
        if (axis == Direction.Axis.X) {
            faces.put(Direction.WEST, end);
            faces.put(Direction.EAST, end);
        } else if (axis == Direction.Axis.Z) {
            faces.put(Direction.NORTH, end);
            faces.put(Direction.SOUTH, end);
        } else {
            faces.put(Direction.UP, end);
            faces.put(Direction.DOWN, end);
        }
        return true;
    }

    private static Direction.Axis propAxis(Map<String, Comparable<?>> props) {
        if (props != null) {
            Comparable<?> value = props.get("axis");
            if (value != null) {
                String s = String.valueOf(value).toLowerCase(Locale.ROOT);
                if (s.contains("x")) return Direction.Axis.X;
                if (s.contains("z")) return Direction.Axis.Z;
            }
        }
        return Direction.Axis.Y;
    }

    private static Direction propDirection(Map<String, Comparable<?>> props, String name, Direction fallback) {
        if (props == null || name == null) return fallback;
        Comparable<?> value = props.get(name);
        if (value == null) return fallback;
        String s = String.valueOf(value).toLowerCase(Locale.ROOT);
        if (s.contains("down")) return Direction.DOWN;
        if (s.contains("up")) return Direction.UP;
        if (s.contains("north")) return Direction.NORTH;
        if (s.contains("south")) return Direction.SOUTH;
        if (s.contains("west")) return Direction.WEST;
        if (s.contains("east")) return Direction.EAST;
        return fallback;
    }

    private static boolean propBool(Map<String, Comparable<?>> props, String name) {
        if (props == null || name == null) return false;
        Comparable<?> value = props.get(name);
        if (value == null) return false;
        if (value instanceof Boolean b) return b;
        String s = String.valueOf(value).toLowerCase(Locale.ROOT);
        return "true".equals(s) || "1".equals(s);
    }

    private static void addBox(AABB box, Map<Direction, TextureAtlasSprite> faceSprites, boolean[] tintedFaces,
                               TextureAtlasSprite fallbackSprite, Map<Direction, List<BakedQuad>> cull,
                               List<BakedQuad> unculled, List<BakedQuad> all) {
        float minX = (float) box.minX;
        float minY = (float) box.minY;
        float minZ = (float) box.minZ;
        float maxX = (float) box.maxX;
        float maxY = (float) box.maxY;
        float maxZ = (float) box.maxZ;
        boolean flatX = maxX - minX <= 1.0E-7F;
        boolean flatY = maxY - minY <= 1.0E-7F;
        boolean flatZ = maxZ - minZ <= 1.0E-7F;
        for (Direction direction : DIRECTIONS) {
            boolean degenerate = switch (direction) {
                case DOWN, UP -> flatX || flatZ;
                case NORTH, SOUTH -> flatX || flatY;
                case WEST, EAST -> flatZ || flatY;
            };
            if (degenerate) continue;
            TextureAtlasSprite sprite = faceSprites != null ? faceSprites.get(direction) : null;
            if (sprite == null) sprite = fallbackSprite;
            int[] vertices = buildVertices(direction, minX, minY, minZ, maxX, maxY, maxZ, sprite);
            int tint = tintedFaces != null && tintedFaces[direction.ordinal()] ? 0 : -1;
            BakedQuad quad = new BakedQuad(vertices, tint, direction, sprite, true, 0);
            if (isBoundaryFace(direction, minX, minY, minZ, maxX, maxY, maxZ)) {
                List<BakedQuad> list = cull != null ? cull.get(direction) : null;
                if (list != null) list.add(quad);
            } else if (unculled != null) {
                unculled.add(quad);
            }
            if (all != null) all.add(quad);
        }
    }

    private static boolean isBoundaryFace(Direction direction, float minX, float minY, float minZ,
                                          float maxX, float maxY, float maxZ) {
        final float eps = 1.0E-4F;
        return switch (direction) {
            case DOWN -> minY <= eps;
            case UP -> maxY >= 1.0F - eps;
            case NORTH -> minZ <= eps;
            case SOUTH -> maxZ >= 1.0F - eps;
            case WEST -> minX <= eps;
            case EAST -> maxX >= 1.0F - eps;
        };
    }

    /** Shared quad vertex layout builder for facade models and special block renderers. */
    public static int[] horizon$quadVertices(Direction direction, float minX, float minY, float minZ,
                                             float maxX, float maxY, float maxZ, TextureAtlasSprite sprite) {
        return buildVertices(direction, minX, minY, minZ, maxX, maxY, maxZ, sprite);
    }

    private static int[] buildVertices(Direction direction, float minX, float minY, float minZ,
                                       float maxX, float maxY, float maxZ, TextureAtlasSprite sprite) {
        int[][] selectors;
        float u0;
        float v0;
        float u1;
        float v1;
        switch (direction) {
            case DOWN -> {
                selectors = new int[][]{{0, 0, 1}, {0, 0, 0}, {1, 0, 0}, {1, 0, 1}};
                u0 = minX;
                v0 = 1.0F - maxZ;
                u1 = maxX;
                v1 = 1.0F - minZ;
            }
            case UP -> {
                selectors = new int[][]{{0, 1, 0}, {0, 1, 1}, {1, 1, 1}, {1, 1, 0}};
                u0 = minX;
                v0 = minZ;
                u1 = maxX;
                v1 = maxZ;
            }
            case NORTH -> {
                selectors = new int[][]{{1, 1, 0}, {1, 0, 0}, {0, 0, 0}, {0, 1, 0}};
                u0 = 1.0F - maxX;
                v0 = 1.0F - maxY;
                u1 = 1.0F - minX;
                v1 = 1.0F - minY;
            }
            case SOUTH -> {
                selectors = new int[][]{{0, 1, 1}, {0, 0, 1}, {1, 0, 1}, {1, 1, 1}};
                u0 = minX;
                v0 = 1.0F - maxY;
                u1 = maxX;
                v1 = 1.0F - minY;
            }
            case WEST -> {
                selectors = new int[][]{{0, 1, 0}, {0, 0, 0}, {0, 0, 1}, {0, 1, 1}};
                u0 = minZ;
                v0 = 1.0F - maxY;
                u1 = maxZ;
                v1 = 1.0F - minY;
            }
            case EAST -> {
                selectors = new int[][]{{1, 1, 1}, {1, 0, 1}, {1, 0, 0}, {1, 1, 0}};
                u0 = 1.0F - maxZ;
                v0 = 1.0F - maxY;
                u1 = 1.0F - minZ;
                v1 = 1.0F - minY;
            }
            default -> {
                selectors = new int[][]{{0, 0, 0}, {0, 0, 1}, {1, 0, 1}, {1, 0, 0}};
                u0 = minX;
                v0 = minZ;
                u1 = maxX;
                v1 = maxZ;
            }
        }
        int[] vertices = new int[32];
        for (int i = 0; i < 4; i++) {
            int[] selector = selectors[i];
            float x = selector[0] == 0 ? minX : maxX;
            float y = selector[1] == 0 ? minY : maxY;
            float z = selector[2] == 0 ? minZ : maxZ;
            float u = i < 2 ? u0 : u1;
            float v = i == 0 || i == 3 ? v0 : v1;
            int o = i * 8;
            vertices[o] = Float.floatToRawIntBits(x);
            vertices[o + 1] = Float.floatToRawIntBits(y);
            vertices[o + 2] = Float.floatToRawIntBits(z);
            vertices[o + 3] = -1;
            vertices[o + 4] = Float.floatToRawIntBits(sprite != null ? sprite.getU(u) : 0.0F);
            vertices[o + 5] = Float.floatToRawIntBits(sprite != null ? sprite.getV(v) : 0.0F);
            vertices[o + 6] = 0;
            vertices[o + 7] = 0;
        }
        return vertices;
    }
}
