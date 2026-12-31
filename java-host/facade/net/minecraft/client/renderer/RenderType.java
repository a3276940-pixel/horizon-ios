package net.minecraft.client.renderer;

import com.mojang.blaze3d.pipeline.RenderPipeline;
import com.mojang.blaze3d.pipeline.RenderTarget;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.blaze3d.textures.GpuTexture;
import com.mojang.blaze3d.textures.TextureFormat;
import com.mojang.blaze3d.vertex.DefaultVertexFormat;
import com.mojang.blaze3d.vertex.VertexFormat;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.resources.ResourceLocation;

/**
 * FACADE RenderType (Yarn: RenderLayer): stable cached layer objects. Litematica compares layers by identity
 * (solid/cutoutMipped/cutout/translucent/tripwire) and asks for draw mode, vertex format, target and
 * isTranslucent (vanilla's translucent/sortOnUpload flag); Horizon's recorder only needs the identity.
 */
public class RenderType extends RenderStateShard {
    public static final int BIG_BUFFER_SIZE = 2097152;
    public static final int SMALL_BUFFER_SIZE = 131072;
    public static final int TRANSIENT_BUFFER_SIZE = 262144;
    private static final RenderTarget DEFAULT_TARGET = new RenderTarget("horizon", true);

    private static final RenderType SOLID = new RenderType("solid", 2097152, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.BLOCK);
    private static final RenderType CUTOUT_MIPPED = new RenderType("cutout_mipped", 131072, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.BLOCK);
    private static final RenderType CUTOUT = new RenderType("cutout", 131072, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.BLOCK);
    private static final RenderType TRANSLUCENT = new RenderType("translucent", 262144, false, true,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.BLOCK);
    private static final RenderType TRANSLUCENT_MOVING_BLOCK = new RenderType("translucent_moving_block", 262144, false, true,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.BLOCK);
    private static final RenderType TRIPWIRE = new RenderType("tripwire", 1536, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.BLOCK);
    private static final RenderType WATER_MASK = new RenderType("water_mask", 1536, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.BLOCK);
    private static final RenderType LINES = new RenderType("lines", 1536, false, false,
        VertexFormat.Mode.LINES, DefaultVertexFormat.POSITION_COLOR_NORMAL, 2.0F, null);
    private static final RenderType LINE_STRIP = new RenderType("line_strip", 1536, false, false,
        VertexFormat.Mode.LINE_STRIP, DefaultVertexFormat.POSITION_COLOR_NORMAL, 2.0F, null);
    private static final RenderType SECONDARY_BLOCK_OUTLINE = new RenderType("secondary_block_outline", 1536, false, false,
        VertexFormat.Mode.LINES, DefaultVertexFormat.POSITION_COLOR_NORMAL, 2.0F, null);
    private static final RenderType DEBUG_FILLED_BOX = new RenderType("debug_filled_box", 1536, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.POSITION_COLOR);
    private static final RenderType DEBUG_QUADS = new RenderType("debug_quads", 1536, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.POSITION_COLOR);
    private static final RenderType DEBUG_TRIANGLE_FAN = new RenderType("debug_triangle_fan", 1536, false, false,
        VertexFormat.Mode.TRIANGLE_FAN, DefaultVertexFormat.POSITION_COLOR);
    private static final RenderType GUI = new RenderType("gui", 1536, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.POSITION_COLOR);
    private static final RenderType GUI_OVERLAY = new RenderType("gui_overlay", 1536, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.POSITION_COLOR);
    private static final RenderType GUI_NAUSEA_OVERLAY = new RenderType("gui_nausea_overlay", 1536, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.POSITION_COLOR);
    private static final RenderType GUI_TEXT_HIGHLIGHT = new RenderType("gui_text_highlight", 1536, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.POSITION_COLOR);
    private static final RenderType GUI_GHOST_RECIPE_OVERLAY = new RenderType("gui_ghost_recipe_overlay", 1536, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.POSITION_COLOR);
    private static final RenderType TEXT_BACKGROUND = new RenderType("text_background", 1536, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.POSITION_COLOR);
    private static final RenderType TEXT_BACKGROUND_SEE_THROUGH = new RenderType("text_background_see_through", 1536, false, false,
        VertexFormat.Mode.QUADS, DefaultVertexFormat.POSITION_COLOR);

    private static final List<RenderType> CHUNK_BUFFER_LAYERS = List.of(SOLID, CUTOUT_MIPPED, CUTOUT, TRANSLUCENT, TRIPWIRE);
    private static final Map<String, RenderType> LOCATION_CACHE = new ConcurrentHashMap<>();
    private static final Map<Double, RenderType> DEBUG_LINE_CACHE = new ConcurrentHashMap<>();
    private static final Map<Double, RenderType> DEBUG_LINE_STRIP_CACHE = new ConcurrentHashMap<>();

    private final int bufferSize;
    private final boolean affectsCrumbling;
    private final boolean sortOnUpload;
    private final VertexFormat format;
    private final VertexFormat.Mode mode;
    private final float lineWidth;
    private final ResourceLocation texture;

    protected RenderType(String name) {
        this(name, 1536, false, false, VertexFormat.Mode.QUADS, DefaultVertexFormat.BLOCK);
    }

    private RenderType(String name, int bufferSize, boolean affectsCrumbling, boolean sortOnUpload,
                       VertexFormat.Mode mode, VertexFormat format) {
        this(name, bufferSize, affectsCrumbling, sortOnUpload, mode, format, 1.0F, null);
    }

    private RenderType(String name, int bufferSize, boolean affectsCrumbling, boolean sortOnUpload,
                       VertexFormat.Mode mode, VertexFormat format, float lineWidth, ResourceLocation texture) {
        super(name, null, null);
        this.bufferSize = bufferSize;
        this.affectsCrumbling = affectsCrumbling;
        this.sortOnUpload = sortOnUpload;
        this.mode = mode;
        this.format = format;
        this.lineWidth = lineWidth;
        this.texture = texture;
    }

    private static RenderType of(String prefix, ResourceLocation location, boolean translucent) {
        String key = prefix + ":" + location;
        return LOCATION_CACHE.computeIfAbsent(key, k -> new RenderType(key, 1536, false, translucent,
            VertexFormat.Mode.QUADS, prefix.startsWith("gui_textured") ? DefaultVertexFormat.POSITION_TEX_COLOR : DefaultVertexFormat.BLOCK,
            1.0F, location));
    }

    public static RenderType solid() { return SOLID; }
    public static RenderType cutoutMipped() { return CUTOUT_MIPPED; }
    public static RenderType cutout() { return CUTOUT; }
    public static RenderType translucent() { return TRANSLUCENT; }
    public static RenderType translucentMovingBlock() { return TRANSLUCENT_MOVING_BLOCK; }
    public static RenderType armorCutoutNoCull(ResourceLocation l) { return of("armor_cutout_no_cull", l, false); }
    public static RenderType entitySolid(ResourceLocation l) { return of("entity_solid", l, false); }
    public static RenderType entityCutout(ResourceLocation l) { return of("entity_cutout", l, false); }
    public static RenderType entityCutoutNoCull(ResourceLocation l) { return of("entity_cutout_no_cull", l, false); }
    public static RenderType entityCutoutNoCull(ResourceLocation l, boolean outline) { return of("entity_cutout_no_cull", l, false); }
    public static RenderType entityTranslucent(ResourceLocation l) { return of("entity_translucent", l, true); }
    public static RenderType entityTranslucent(ResourceLocation l, boolean outline) { return of("entity_translucent", l, true); }
    public static RenderType itemEntityTranslucentCull(ResourceLocation l) { return of("item_entity_translucent_cull", l, true); }
    public static RenderType eyes(ResourceLocation l) { return of("eyes", l, false); }
    public static RenderType outline(ResourceLocation l) { return of("outline", l, false); }
    public static RenderType text(ResourceLocation l) { return of("text", l, false); }
    public static RenderType textBackground() { return TEXT_BACKGROUND; }
    public static RenderType textIntensity(ResourceLocation l) { return of("text_intensity", l, false); }
    public static RenderType textPolygonOffset(ResourceLocation l) { return of("text_polygon_offset", l, false); }
    public static RenderType textIntensityPolygonOffset(ResourceLocation l) { return of("text_intensity_polygon_offset", l, false); }
    public static RenderType textSeeThrough(ResourceLocation l) { return of("text_see_through", l, false); }
    public static RenderType textBackgroundSeeThrough() { return TEXT_BACKGROUND_SEE_THROUGH; }
    public static RenderType textIntensitySeeThrough(ResourceLocation l) { return of("text_intensity_see_through", l, false); }
    public static RenderType lines() { return LINES; }
    public static RenderType lineStrip() { return LINE_STRIP; }
    public static RenderType secondaryBlockOutline() { return SECONDARY_BLOCK_OUTLINE; }
    public static RenderType debugLine(double width) {
        return DEBUG_LINE_CACHE.computeIfAbsent(width, w -> new RenderType("debug_line", 1536, false, false,
            VertexFormat.Mode.LINES, DefaultVertexFormat.POSITION_COLOR_NORMAL, (float) width, null));
    }
    public static RenderType debugLineStrip(double width) {
        return DEBUG_LINE_STRIP_CACHE.computeIfAbsent(width, w -> new RenderType("debug_line_strip", 1536, false, false,
            VertexFormat.Mode.LINE_STRIP, DefaultVertexFormat.POSITION_COLOR_NORMAL, (float) width, null));
    }
    public static RenderType debugFilledBox() { return DEBUG_FILLED_BOX; }
    public static RenderType debugQuads() { return DEBUG_QUADS; }
    public static RenderType debugTriangleFan() { return DEBUG_TRIANGLE_FAN; }
    public static RenderType tripwire() { return TRIPWIRE; }
    public static RenderType waterMask() { return WATER_MASK; }
    public static RenderType gui() { return GUI; }
    public static RenderType guiOverlay() { return GUI_OVERLAY; }
    public static RenderType guiTextured(ResourceLocation l) { return of("gui_textured", l, false); }
    public static RenderType guiTexturedOverlay(ResourceLocation l) { return of("gui_textured_overlay", l, true); }
    public static RenderType guiOpaqueTexturedBackground(ResourceLocation l) { return of("gui_opaque_textured_background", l, false); }
    public static RenderType guiNauseaOverlay() { return GUI_NAUSEA_OVERLAY; }
    public static RenderType guiTextHighlight() { return GUI_TEXT_HIGHLIGHT; }
    public static RenderType guiGhostRecipeOverlay() { return GUI_GHOST_RECIPE_OVERLAY; }
    public static RenderType vignette(ResourceLocation l) { return of("vignette", l, true); }
    public static RenderType crosshair(ResourceLocation l) { return of("crosshair", l, false); }

    /** Yarn names kept as aliases alongside the vanilla Mojang names. */
    public static RenderType getTripwire() { return TRIPWIRE; }

    public static List<RenderType> chunkBufferLayers() { return CHUNK_BUFFER_LAYERS; }
    public int bufferSize() { return this.bufferSize; }
    public VertexFormat format() { return this.format; }
    public VertexFormat.Mode mode() { return this.mode; }
    public boolean affectsCrumbling() { return this.affectsCrumbling; }
    public boolean canConsolidateConsecutiveGeometry() { return false; }
    /** Vanilla's translucent flag (Yarn: isTranslucent). */
    public boolean sortOnUpload() { return this.sortOnUpload; }
    public Optional<RenderType> outline() { return Optional.empty(); }
    public boolean isOutline() { return false; }
    public RenderTarget getRenderTarget() { return DEFAULT_TARGET; }
    public RenderPipeline getRenderPipeline() { return null; }

    public boolean isTranslucent() { return this.sortOnUpload; }
    public RenderTarget getTarget() { return DEFAULT_TARGET; }
    public VertexFormat getVertexFormat() { return this.format; }
    public VertexFormat.Mode getDrawMode() { return this.mode; }

    public void startDrawing() { this.setupRenderState(); }
    public void endDrawing() { this.clearRenderState(); }

    /** Horizon: a handle for the shared block atlas, so RenderPass recorders know block-layer UVs are atlas UVs. */
    private static volatile GpuTexture horizon$blockAtlas;

    private static GpuTexture horizon$blockAtlas() {
        GpuTexture t = horizon$blockAtlas;
        if (t == null || t.isClosed()) {
            t = RenderSystem.getDevice().createTexture(() -> "minecraft:textures/atlas/blocks.png", TextureFormat.RGBA8, 16, 16, 1);
            horizon$blockAtlas = t;
        }
        return t;
    }

    @Override public void setupRenderState() {
        super.setupRenderState();
        if (this.texture == null && this.format == DefaultVertexFormat.BLOCK) {
            GpuTexture atlas = horizon$blockAtlas();
            if (atlas != null) RenderSystem.setShaderTexture(0, atlas);
        }
    }

    /** Horizon: layer name used as the WORLD_MESH pipeline name for vertex-consumer draws. */
    public String horizon$name() { return this.name != null ? this.name : "unknown"; }
    /** Horizon: texture bound by this layer, or null for untextured layers. */
    public ResourceLocation horizon$texture() { return this.texture; }
    /** Horizon: default line width for line layers (vanilla lines 2, debugLine's width, otherwise 1). */
    public float horizon$lineWidth() { return this.lineWidth; }
}
