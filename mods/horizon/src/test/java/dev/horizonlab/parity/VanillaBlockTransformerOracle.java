package dev.horizonlab.parity;

import java.io.PrintWriter;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Optional;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundSource;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.item.AxeItem;
import net.minecraft.world.item.HoeItem;
import net.minecraft.world.item.HoneycombItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.ShovelItem;
import net.minecraft.world.item.context.UseOnContext;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.level.gameevent.GameEvent;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.Vec3;

/**
 * 1.21.5 block-interaction (axe / hoe / shovel / honeycomb) oracle.
 *
 * <p>1.21.5 has no data-driven {@code Registries.BLOCK_TRANSFORMER} or
 * {@code BlockTransformer}: the transformations are static code in
 * {@link AxeItem} ({@code STRIPPABLES}, plus
 * {@code WeatheringCopper.getPrevious} and {@code HoneycombItem.WAX_OFF_BY_BLOCK}
 * wax-off), {@link HoeItem} ({@code TILLABLES}), {@link ShovelItem}
 * ({@code FLATTENABLES} and lit campfire dowsing) and
 * {@link HoneycombItem} ({@code WAXABLES} via {@code getWaxed}).
 *
 * <p>This oracle drives those real 1.21.5 paths on a stand-in level and
 * records what they actually do.  {@code dump} lists every block state
 * (identical format to the old oracle).  A case line is still
 * {@code transformer TAB face TAB clicked TAB above} with states as
 * {@code name|prop=value,...}; transformer is {@code axe}, {@code hoe},
 * {@code shovel} or {@code honeycomb}.  Output per case is either
 * {@code none}, or five tab-separated fields:
 *
 * <pre>channel TAB resulting-state TAB sound-event TAB level-event TAB set-block-flags</pre>
 *
 * where {@code channel} is the real interaction path ({@code strip},
 * {@code scrape}, {@code wax_off}, {@code wax}, {@code till}, {@code flatten},
 * {@code campfire_dowse}); {@code sound-event} is the resource location of the
 * {@code SoundEvent} the code played or {@code -}; {@code level-event} is the
 * numeric level event or {@code -}; {@code set-block-flags} is the flags the
 * code passed to {@code Level.setBlock} or {@code -} when no block was set
 * (axe's state evaluation, which the caller sets itself).  The 26.3
 * BlockTransformer metadata columns (particle, loot, drop strategy, transform
 * type, consume-on-use, item damage) do not exist in 1.21.5.
 */
public final class VanillaBlockTransformerOracle {
    static String describe(BlockState state) {
        StringBuilder out = new StringBuilder(BuiltInRegistries.BLOCK.getKey(state.getBlock()).toString()).append('|');
        List<Property<?>> props = new ArrayList<>(state.getProperties());
        props.sort(Comparator.comparing(Property::getName));
        boolean first = true;
        for (Property<?> p : props) {
            out.append(first ? "" : ",").append(p.getName()).append('=').append(name(state, p));
            first = false;
        }
        return out.toString();
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    static String name(BlockState state, Property p) {
        return p.getName(state.getValue(p));
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    static BlockState parse(String text) {
        String[] parts = text.split("\\|", -1);
        Block block = BuiltInRegistries.BLOCK.getValue(net.minecraft.resources.ResourceLocation.parse(parts[0]));
        BlockState state = block.defaultBlockState();
        if (!parts[1].isEmpty()) {
            for (String kv : parts[1].split(",")) {
                String[] pair = kv.split("=");
                Property p = block.getStateDefinition().getProperty(pair[0]);
                state = state.setValue(p, (Comparable) p.getValue(pair[1]).orElseThrow());
            }
        }
        return state;
    }

    /** Real 1.21.5 use paths over a controlled two-block column (clicked at Y=0, above at (0,1,0)). */
    static final class StubLevel extends ServerLevel {
        BlockState clicked;
        BlockState above;
        BlockState set;
        int setFlags = -1;
        SoundEvent sound;
        int event = -1;

        StubLevel() {
            super(null, null, null, null, null, null, null, false, 0L, List.of(), false, null);
        }

        @Override
        public BlockState getBlockState(BlockPos pos) {
            if (pos.getY() == 0) {
                return clicked;
            }
            if (pos.getY() == 1 && pos.getX() == 0 && pos.getZ() == 0) {
                return above;
            }
            return Blocks.STONE.defaultBlockState();
        }

        @Override
        public boolean setBlock(BlockPos pos, BlockState state, int flags) {
            set = state;
            setFlags = flags;
            return true;
        }

        @Override
        public void playSound(Entity entity, BlockPos pos, SoundEvent sound, SoundSource source, float volume, float pitch) {
            this.sound = sound;
        }

        @Override
        public void levelEvent(Entity entity, int eventId, BlockPos pos, int data) {
            event = eventId;
        }

        @Override
        public void gameEvent(Holder<GameEvent> event, Vec3 pos, GameEvent.Context context) {
        }

        @Override
        public void gameEvent(Holder<GameEvent> event, BlockPos pos, GameEvent.Context context) {
        }

        @Override
        public void gameEvent(ResourceKey<GameEvent> event, BlockPos pos, GameEvent.Context context) {
        }

        @Override
        public void gameEvent(Entity entity, Holder<GameEvent> event, Vec3 pos) {
        }

        @Override
        public void gameEvent(Entity entity, Holder<GameEvent> event, BlockPos pos) {
        }
    }

    static final class Ctx extends UseOnContext {
        Ctx(StubLevel level, BlockHitResult hit, ItemStack stack) {
            super(level, null, InteractionHand.MAIN_HAND, stack, hit);
        }
    }

    static String sound(StubLevel level) {
        return level.sound == null ? "-" : level.sound.location().toString();
    }

    static String event(StubLevel level) {
        return level.event < 0 ? "-" : Integer.toString(level.event);
    }

    static String flags(StubLevel level) {
        return level.setFlags < 0 ? "-" : Integer.toString(level.setFlags);
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        if (args[0].equals("dump")) {
            try (var out = new PrintWriter(Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8))) {
                for (Block block : BuiltInRegistries.BLOCK) {
                    for (BlockState state : block.getStateDefinition().getPossibleStates()) {
                        out.println(describe(state));
                    }
                }
            }
            return;
        }

        Class<?> unsafeClass = Class.forName("sun.misc.Unsafe");
        Field theUnsafe = unsafeClass.getDeclaredField("theUnsafe");
        theUnsafe.setAccessible(true);
        Object unsafe = theUnsafe.get(null);
        Method allocate = unsafeClass.getMethod("allocateInstance", Class.class);
        Method evaluateNewBlockState = AxeItem.class.getDeclaredMethod(
            "evaluateNewBlockState", net.minecraft.world.level.Level.class, BlockPos.class,
            net.minecraft.world.entity.player.Player.class, BlockState.class);
        evaluateNewBlockState.setAccessible(true);
        AxeItem axe = (AxeItem) allocate.invoke(unsafe, AxeItem.class);
        HoeItem hoe = (HoeItem) allocate.invoke(unsafe, HoeItem.class);
        ShovelItem shovel = (ShovelItem) allocate.invoke(unsafe, ShovelItem.class);
        HoneycombItem honeycomb = (HoneycombItem) allocate.invoke(unsafe, HoneycombItem.class);

        try (var out = new PrintWriter(Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8));
             var lines = Files.lines(Path.of(args[0]))) {
            for (String line : (Iterable<String>) lines::iterator) {
                String[] f = line.split("\t", -1);
                try {
                    String transformer = f[0];
                    Direction face = Direction.byName(f[1]);
                    if (face == null) {
                        throw new IllegalArgumentException("bad face: " + f[1]);
                    }
                    BlockState clicked = parse(f[2]);
                    BlockState above = parse(f[3]);
                    StubLevel level = (StubLevel) allocate.invoke(unsafe, StubLevel.class);
                    level.clicked = clicked;
                    level.above = above;
                    // Unsafe allocation skips constructor field initializers.
                    level.event = -1;
                    level.setFlags = -1;
                    BlockHitResult hit = new BlockHitResult(new Vec3(0.5, 0.5, 0.5), face, BlockPos.ZERO, false);
                    String result = "none";
                    switch (transformer) {
                        case "axe" -> {
                            @SuppressWarnings("unchecked")
                            Optional<BlockState> state = (Optional<BlockState>) evaluateNewBlockState.invoke(
                                axe, level, BlockPos.ZERO, null, clicked);
                            if (state.isPresent()) {
                                String channel = switch (sound(level)) {
                                    case "minecraft:item.axe.strip" -> "strip";
                                    case "minecraft:item.axe.scrape" -> "scrape";
                                    case "minecraft:item.axe.wax_off" -> "wax_off";
                                    default -> level.event == 3005 ? "scrape" : level.event == 3004 ? "wax_off" : "axe";
                                };
                                // evaluateNewBlockState only picks the state and plays the sound/event;
                                // AxeItem.useOn performs the actual setBlock(pos, state, 11) caller-side.
                                result = channel + "\t" + describe(state.get()) + "\t" + sound(level) + "\t" + event(level) + "\t-";
                            }
                        }
                        case "honeycomb" -> {
                            Ctx ctx = new Ctx(level, hit, new ItemStack(Items.HONEYCOMB));
                            InteractionResult res = honeycomb.useOn(ctx);
                            if (level.set != null) {
                                result = "wax\t" + describe(level.set) + "\t" + sound(level) + "\t" + event(level) + "\t" + flags(level);
                            }
                        }
                        case "hoe" -> {
                            Ctx ctx = new Ctx(level, hit, new ItemStack(Items.IRON_HOE));
                            InteractionResult res = hoe.useOn(ctx);
                            if (level.set != null) {
                                result = "till\t" + describe(level.set) + "\t" + sound(level) + "\t" + event(level) + "\t" + flags(level);
                            }
                        }
                        case "shovel" -> {
                            Ctx ctx = new Ctx(level, hit, new ItemStack(Items.IRON_SHOVEL));
                            InteractionResult res = shovel.useOn(ctx);
                            if (level.set != null) {
                                String channel = level.event == 1009 ? "campfire_dowse" : "flatten";
                                result = channel + "\t" + describe(level.set) + "\t" + sound(level) + "\t" + event(level) + "\t" + flags(level);
                            }
                        }
                        default -> throw new IllegalArgumentException("unknown transformer: " + transformer);
                    }
                    out.println(result);
                } catch (Throwable e) {
                    Throwable cause = e.getCause() != null ? e.getCause() : e;
                    out.println("error " + cause.getClass().getSimpleName() + " " + cause.getMessage());
                }
            }
        }
    }
}
