package dev.horizonlab.parity;

import java.lang.reflect.*;
import java.nio.file.*;
import java.io.PrintWriter;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.game.ServerboundPlayerActionPacket;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.player.*;
import net.minecraft.world.item.*;
import net.minecraft.world.level.GameType;

/**
 * Runs the 1.21.5 selected-slot drop path: LocalPlayer.drop(boolean) (the call
 * Minecraft.handleKeybinds makes with Screen.hasControlDown()) and the
 * conditional LocalPlayer.swing(InteractionHand), through real Inventory and
 * ClientPacketListener packet dispatch. 1.21.5's handler reads the Control key
 * through Screen.hasControlDown -> GLFW.glfwGetKey directly, which cannot be
 * scripted headlessly, so the oracle invokes the handler's two-line drop branch
 * (skip spectators, drop(all), swing main hand when a stack was removed) for
 * both all=false and all=true. Prints count/dropped/swings/packets snapshots.
 */
public final class VanillaHeldDropOracle {
    static Object unsafe;
    static Method allocate;
    static Field field(Class<?> type, String name) throws Exception {
        var f = type.getDeclaredField(name);
        f.setAccessible(true);
        return f;
    }
    static void put(Object target, Class<?> owner, String name, Object value) throws Exception {
        var f = owner.getDeclaredField(name);
        long offset = (long) unsafe.getClass().getMethod("objectFieldOffset", Field.class).invoke(unsafe, f);
        unsafe.getClass().getMethod("putObject", Object.class, long.class, Object.class).invoke(unsafe, target, offset, value);
    }
    static <T> T make(Class<T> type) throws Exception {
        return type.cast(allocate.invoke(unsafe, type));
    }
    static final class Actor extends LocalPlayer {
        GameType mode;
        int swings, dropped;
        Actor() { super(null, null, null, null, null, false, false); }
        @Override public GameType gameMode() { return mode; }
        @Override public boolean drop(boolean all) {
            int before = getInventory().getSelectedItem().getCount();
            boolean result = super.drop(all);
            dropped += before - getInventory().getSelectedItem().getCount();
            return result;
        }
        @Override public void swing(InteractionHand hand) {
            if (hand != InteractionHand.MAIN_HAND) throw new AssertionError("unexpected drop swing");
            swings++;
            super.swing(hand);
        }
    }
    static final class Connection extends ClientPacketListener {
        int drops;
        ServerboundPlayerActionPacket.Action expected;
        Connection() { super(null, null, null); }
        @Override public void send(Packet<?> packet) {
            if (packet instanceof ServerboundPlayerActionPacket action) {
                if (action.getAction() != expected) throw new AssertionError("unexpected drop action");
                drops++;
            }
        }
    }
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        Compat1215.setItemComponents(Items.AIR, net.minecraft.core.component.DataComponentMap.EMPTY);
        Compat1215.setItemComponents(Items.STONE, net.minecraft.core.component.DataComponentMap.EMPTY);
        var u = Class.forName("sun.misc.Unsafe");
        unsafe = field(u, "theUnsafe").get(null);
        allocate = u.getMethod("allocateInstance", Class.class);
        var actor = make(Actor.class);
        put(actor, net.minecraft.world.entity.LivingEntity.class, "activeEffects", new java.util.HashMap<>());
        var inventory = new Inventory(actor, new PlayerEquipment(actor));
        put(actor, Player.class, "inventory", inventory);
        var connection = make(Connection.class);
        put(actor, LocalPlayer.class, "connection", connection);
        try (var out = new PrintWriter(Files.newBufferedWriter(Path.of(args[0])))) {
            for (var mode : GameType.values()) for (boolean all : new boolean[]{false, true}) {
                for (int selected : new int[]{0, 8}) for (int count : new int[]{0, 1, 4, 64}) {
                    actor.mode = mode;
                    inventory.clearContent();
                    inventory.setSelectedSlot(selected);
                    inventory.setItem(selected, new ItemStack(Items.STONE, count));
                    actor.dropped = 0;
                    actor.swings = 0;
                    connection.drops = 0;
                    connection.expected = all ? ServerboundPlayerActionPacket.Action.DROP_ALL_ITEMS
                        : ServerboundPlayerActionPacket.Action.DROP_ITEM;
                    // Two consecutive key presses also cover an emptied stack and repeated spectator drops.
                    for (int press = 0; press < 2; press++) {
                        if (!actor.isSpectator() && actor.drop(all)) {
                            actor.swing(InteractionHand.MAIN_HAND);
                        }
                        out.println(inventory.getSelectedItem().getCount() + " " + actor.dropped
                            + " " + actor.swings + " " + connection.drops);
                    }
                }
            }
        }
    }
}
