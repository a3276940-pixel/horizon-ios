package dev.horizon.host;

import java.io.BufferedReader;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.components.CommandSuggestions;
import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.gui.screens.CreateFlatWorldScreen;
import net.minecraft.client.gui.screens.inventory.AbstractSignEditScreen;
import net.minecraft.client.gui.screens.inventory.StructureBlockEditScreen;
import net.minecraft.client.gui.screens.multiplayer.JoinMultiplayerScreen;
import net.minecraft.client.multiplayer.ServerList;
import net.minecraft.client.particle.ParticleEngine;
import net.minecraft.client.renderer.block.ModelBlockRenderer;
import net.minecraft.commands.arguments.selector.options.EntitySelectorOptions;
import net.minecraft.commands.synchronization.ArgumentTypeInfos;
import net.minecraft.network.protocol.game.ClientboundSectionBlocksUpdatePacket;
import net.minecraft.server.commands.HelpCommand;
import net.minecraft.server.level.ChunkMap;
import net.minecraft.server.network.ServerLoginPacketListenerImpl;
import net.minecraft.world.CompoundContainer;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.item.AxeItem;
import net.minecraft.world.item.ShovelItem;
import net.minecraft.world.item.component.ItemContainerContents;
import net.minecraft.world.item.crafting.RecipeManager;
import net.minecraft.world.level.BaseCommandBlock;
import net.minecraft.world.level.block.AttachedStemBlock;
import net.minecraft.world.level.block.CoralFanBlock;
import net.minecraft.world.level.block.CoralPlantBlock;
import net.minecraft.world.level.block.CoralWallFanBlock;
import net.minecraft.world.level.block.CropBlock;
import net.minecraft.world.level.block.EnderChestBlock;
import net.minecraft.world.level.block.FaceAttachedHorizontalDirectionalBlock;
import net.minecraft.world.level.block.FenceGateBlock;
import net.minecraft.world.level.block.RedStoneWireBlock;
import net.minecraft.world.level.block.StairBlock;
import net.minecraft.world.level.block.TrapDoorBlock;
import net.minecraft.world.level.block.VineBlock;
import net.minecraft.world.level.block.piston.PistonBaseBlock;
import net.minecraft.world.level.lighting.LightEngine;
import net.minecraft.world.ticks.LevelTicks;

/**
 * Diagnostic/startup probe for the Java host: loads the Mixin target classes that MixinAudit reported as
 * bare {@code NOT LOADED} (38 unique classes covering 43 Accessor/Invoker rows) so their mixins apply.
 * Mixin transforms a target class when the class loads, so referencing each class with a class literal is
 * enough; the literal is remapped from Mojang names to intermediary by build.sh (unlike a string passed to
 * {@code Class.forName}, which tiny-remapper leaves untouched). Loading only, never initializing: static
 * initializers of the targets do not run.
 */
public final class HorizonMixinTargetsProbe {
    private HorizonMixinTargetsProbe() {}

    private static final int TOTAL_CLASSES = 38;
    private static final int TOTAL_ROWS = 43;
    private static final int MAX_FAILED_NAMES = 5;

    /**
     * Forces loading of the 38 bare mixin target classes and checks the two target fields that are not in
     * the hand-written facade source. Never throws; returns one line of tokens:
     * {@code ok=<bool> loaded=<n> failed=<n> total=38 rows=43 baseCommandBlockField=<bool>
     * modelBlockRendererCache=<bool> failedClasses=<first few>}.
     */
    public static String probeMixinTargets() {
        int loaded = 0;
        List<String> failed = new ArrayList<>();
        try {
            loaded = loadAllTargets(failed);
        } catch (Throwable t) {
            failed.add("probe(" + t.getClass().getSimpleName() + ")");
        }
        boolean baseCommandBlockField = false;
        boolean modelBlockRendererCache = false;
        try {
            baseCommandBlockField = hasNamedField(BaseCommandBlock.class, "updateLastExecution");
        } catch (Throwable ignored) {}
        try {
            modelBlockRendererCache = hasNamedField(ModelBlockRenderer.class, "CACHE");
        } catch (Throwable ignored) {}
        int failedCount = Math.max(TOTAL_CLASSES - loaded, failed.size());
        boolean ok = loaded == TOTAL_CLASSES && baseCommandBlockField && modelBlockRendererCache;
        StringBuilder sb = new StringBuilder();
        sb.append(ok ? "ok=true" : "ok=false")
            .append(" loaded=").append(loaded)
            .append(" failed=").append(failedCount)
            .append(" total=").append(TOTAL_CLASSES)
            .append(" rows=").append(TOTAL_ROWS)
            .append(" baseCommandBlockField=").append(baseCommandBlockField)
            .append(" modelBlockRendererCache=").append(modelBlockRendererCache)
            .append(" failedClasses=");
        if (failed.isEmpty()) {
            sb.append('-');
        } else {
            int shown = Math.min(failed.size(), MAX_FAILED_NAMES);
            for (int i = 0; i < shown; i++) {
                if (i > 0) sb.append(',');
                sb.append(failed.get(i));
            }
            if (failed.size() > shown) sb.append(",+").append(failed.size() - shown);
        }
        return sb.toString();
    }

    private static int loadAllTargets(List<String> failed) {
        int loaded = 0;
        try { loaded += forceLoad(FenceGateBlock.class); } catch (Throwable t) { record(failed, "FenceGateBlock", t); }
        try { loaded += forceLoad(RedStoneWireBlock.class); } catch (Throwable t) { record(failed, "RedStoneWireBlock", t); }
        try { loaded += forceLoad(StairBlock.class); } catch (Throwable t) { record(failed, "StairBlock", t); }
        try { loaded += forceLoad(VineBlock.class); } catch (Throwable t) { record(failed, "VineBlock", t); }
        try { loaded += forceLoad(FaceAttachedHorizontalDirectionalBlock.class); } catch (Throwable t) { record(failed, "FaceAttachedHorizontalDirectionalBlock", t); }
        try { loaded += forceLoad(ClientboundSectionBlocksUpdatePacket.class); } catch (Throwable t) { record(failed, "ClientboundSectionBlocksUpdatePacket", t); }
        try { loaded += forceLoad(LevelTicks.class); } catch (Throwable t) { record(failed, "LevelTicks", t); }
        try { loaded += forceLoadNested(ChunkMap.class); } catch (Throwable t) { record(failed, "ChunkMap$TrackedEntity", t); }
        try { loaded += forceLoad(ServerLoginPacketListenerImpl.class); } catch (Throwable t) { record(failed, "ServerLoginPacketListenerImpl", t); }
        try { loaded += forceLoad(ChunkMap.class); } catch (Throwable t) { record(failed, "ChunkMap", t); }
        try { loaded += forceLoad(ConnectScreen.class); } catch (Throwable t) { record(failed, "ConnectScreen", t); }
        try { loaded += forceLoad(ItemContainerContents.class); } catch (Throwable t) { record(failed, "ItemContainerContents", t); }
        try { loaded += forceLoad(PathNavigation.class); } catch (Throwable t) { record(failed, "PathNavigation", t); }
        try { loaded += forceLoad(RecipeManager.class); } catch (Throwable t) { record(failed, "RecipeManager", t); }
        try { loaded += forceLoad(ArgumentTypeInfos.class); } catch (Throwable t) { record(failed, "ArgumentTypeInfos", t); }
        try { loaded += forceLoad(EntitySelectorOptions.class); } catch (Throwable t) { record(failed, "EntitySelectorOptions", t); }
        try { loaded += forceLoad(HelpCommand.class); } catch (Throwable t) { record(failed, "HelpCommand", t); }
        try { loaded += forceLoad(EnderChestBlock.class); } catch (Throwable t) { record(failed, "EnderChestBlock", t); }
        try { loaded += forceLoad(CommandSuggestions.class); } catch (Throwable t) { record(failed, "CommandSuggestions", t); }
        try { loaded += forceLoad(AttachedStemBlock.class); } catch (Throwable t) { record(failed, "AttachedStemBlock", t); }
        try { loaded += forceLoad(CropBlock.class); } catch (Throwable t) { record(failed, "CropBlock", t); }
        try { loaded += forceLoad(StructureBlockEditScreen.class); } catch (Throwable t) { record(failed, "StructureBlockEditScreen", t); }
        try { loaded += forceLoad(PistonBaseBlock.class); } catch (Throwable t) { record(failed, "PistonBaseBlock", t); }
        try { loaded += forceLoad(CoralPlantBlock.class); } catch (Throwable t) { record(failed, "CoralPlantBlock", t); }
        try { loaded += forceLoad(CoralFanBlock.class); } catch (Throwable t) { record(failed, "CoralFanBlock", t); }
        try { loaded += forceLoad(CoralWallFanBlock.class); } catch (Throwable t) { record(failed, "CoralWallFanBlock", t); }
        try { loaded += forceLoad(ServerList.class); } catch (Throwable t) { record(failed, "ServerList", t); }
        try { loaded += forceLoad(ParticleEngine.class); } catch (Throwable t) { record(failed, "ParticleEngine", t); }
        try { loaded += forceLoad(JoinMultiplayerScreen.class); } catch (Throwable t) { record(failed, "JoinMultiplayerScreen", t); }
        try { loaded += forceLoad(AbstractSignEditScreen.class); } catch (Throwable t) { record(failed, "AbstractSignEditScreen", t); }
        try { loaded += forceLoad(ModelBlockRenderer.class); } catch (Throwable t) { record(failed, "ModelBlockRenderer", t); }
        try { loaded += forceLoad(CompoundContainer.class); } catch (Throwable t) { record(failed, "CompoundContainer", t); }
        try { loaded += forceLoad(TrapDoorBlock.class); } catch (Throwable t) { record(failed, "TrapDoorBlock", t); }
        try { loaded += forceLoad(BaseCommandBlock.class); } catch (Throwable t) { record(failed, "BaseCommandBlock", t); }
        try { loaded += forceLoad(AxeItem.class); } catch (Throwable t) { record(failed, "AxeItem", t); }
        try { loaded += forceLoad(ShovelItem.class); } catch (Throwable t) { record(failed, "ShovelItem", t); }
        try { loaded += forceLoad(LightEngine.class); } catch (Throwable t) { record(failed, "LightEngine", t); }
        try { loaded += forceLoad(CreateFlatWorldScreen.class); } catch (Throwable t) { record(failed, "CreateFlatWorldScreen", t); }
        return loaded;
    }

    private static int forceLoad(Class<?> c) throws Exception {
        if (c == null) throw new IllegalStateException("null class");
        // Resolving the class literal already loaded the class (and applied its mixins). Repeat through
        // the class's own loader with initialize=false so no static initializer runs.
        Class<?> resolved = Class.forName(c.getName(), false, c.getClassLoader());
        return resolved != null ? 1 : 0;
    }

    /**
     * Forces loading of the declared nested classes of {@code outer} without referencing them by name
     * (a nested target such as {@code ChunkMap$TrackedEntity} is private in vanilla). Counts as one
     * target class when at least one nested class exists.
     */
    private static int forceLoadNested(Class<?> outer) throws Exception {
        if (outer == null) throw new IllegalStateException("null class");
        Class<?>[] declared = outer.getDeclaredClasses();
        if (declared.length == 0) throw new IllegalStateException("no declared nested classes");
        for (Class<?> nested : declared) {
            Class.forName(nested.getName(), false, nested.getClassLoader());
        }
        return 1;
    }

    private static void record(List<String> failed, String name, Throwable t) {
        failed.add(name + "(" + t.getClass().getSimpleName() + ")");
    }

    /**
     * Checks for a declared field by its Mojang name. At runtime facade classes use intermediary names, so
     * when the direct lookup fails the field is resolved through the facade's intermediary -> named table
     * (dev/horizon/facade/field-names.tsv, written by FacadeGen).
     */
    private static boolean hasNamedField(Class<?> c, String namedField) {
        if (c == null || namedField == null) return false;
        try {
            c.getDeclaredField(namedField);
            return true;
        } catch (Throwable ignored) {}
        try (InputStream in = openFieldNames()) {
            if (in == null) return false;
            try (BufferedReader reader = new BufferedReader(new InputStreamReader(in, StandardCharsets.UTF_8))) {
                String line;
                while ((line = reader.readLine()) != null) {
                    line = line.trim();
                    int tab = line.indexOf('\t');
                    if (tab <= 0) continue;
                    if (!line.substring(tab + 1).trim().equals(namedField)) continue;
                    try {
                        c.getDeclaredField(line.substring(0, tab).trim());
                        return true;
                    } catch (Throwable ignored) {}
                }
            }
        } catch (Throwable ignored) {}
        return false;
    }

    private static InputStream openFieldNames() {
        InputStream in = HorizonMixinTargetsProbe.class.getResourceAsStream("/dev/horizon/facade/field-names.tsv");
        if (in != null) return in;
        ClassLoader loader = Thread.currentThread().getContextClassLoader();
        return loader != null ? loader.getResourceAsStream("dev/horizon/facade/field-names.tsv") : null;
    }
}
