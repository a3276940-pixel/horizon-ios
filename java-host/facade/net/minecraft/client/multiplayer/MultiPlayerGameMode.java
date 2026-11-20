package net.minecraft.client.multiplayer;

import it.unimi.dsi.fastutil.ints.Int2ObjectMap;
import it.unimi.dsi.fastutil.ints.Int2ObjectOpenHashMap;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.core.NonNullList;
import net.minecraft.network.HashedStack;
import net.minecraft.network.protocol.game.ServerboundContainerClickPacket;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.ClickType;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;

/** FACADE MultiPlayerGameMode: the inventory click path keeps vanilla's shape (local simulation + one packet). */
public class MultiPlayerGameMode {
    private final Minecraft minecraft;
    private final ClientPacketListener connection;

    public MultiPlayerGameMode(Minecraft mc, ClientPacketListener connection) { this.minecraft = mc; this.connection = connection; }

    public void handleInventoryMouseClick(int containerId, int slotNum, int button, ClickType type, Player player) {
        AbstractContainerMenu menu = player.containerMenu;
        if (containerId != menu.containerId) {
            return;
        }
        NonNullList<Slot> slots = menu.slots;
        int n = slots.size();
        List<ItemStack> before = new ArrayList<>(n);
        for (Slot s : slots) before.add(s.getItem().copy());
        menu.clicked(slotNum, button, type, player);
        Int2ObjectMap<HashedStack> changed = new Int2ObjectOpenHashMap<>();
        for (int i = 0; i < n; i++) {
            ItemStack a = before.get(i), b = slots.get(i).getItem();
            if (!ItemStack.matches(a, b)) changed.put(i, null); // Horizon hashes the stack (HashedStack) when it encodes the packet
        }
        // itemscroller: @Redirect(INVOKE ClientPacketListener.send(Packet))
        this.connection.send(new ServerboundContainerClickPacket(containerId, menu.getStateId(), (short) slotNum, (byte) button, type, changed, null));
    }
}
