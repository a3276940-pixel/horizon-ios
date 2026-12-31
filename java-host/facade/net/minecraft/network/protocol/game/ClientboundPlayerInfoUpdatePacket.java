package net.minecraft.network.protocol.game;

import com.mojang.authlib.GameProfile;
import java.util.ArrayList;
import java.util.EnumSet;
import java.util.List;
import java.util.UUID;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.RemoteChatSession;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.level.GameType;

/**
 * FACADE ClientboundPlayerInfoUpdatePacket: vanilla's player-list update packet. The actions/entries
 * fields and the Entry record keep vanilla's shape so mods can inspect player list updates.
 */
public class ClientboundPlayerInfoUpdatePacket implements Packet<PacketListener> {
    private final EnumSet<Action> actions;
    private final List<Entry> entries;

    public ClientboundPlayerInfoUpdatePacket(EnumSet<Action> actions, List<Entry> entries) {
        this.actions = actions == null ? EnumSet.noneOf(Action.class) : EnumSet.copyOf(actions);
        this.entries = entries == null ? List.of() : new ArrayList<>(entries);
    }

    public EnumSet<Action> actions() {
        return this.actions;
    }

    public List<Entry> entries() {
        return this.entries;
    }

    public List<Entry> newEntries() {
        return this.entries;
    }

    @Override public PacketType<ClientboundPlayerInfoUpdatePacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handlePlayerInfoUpdate(this);
    }

    public enum Action {
        ADD_PLAYER,
        INITIALIZE_CHAT,
        UPDATE_GAME_MODE,
        UPDATE_LISTED,
        UPDATE_LATENCY,
        UPDATE_DISPLAY_NAME,
        UPDATE_LIST_ORDER,
        UPDATE_HAT
    }

    public record Entry(UUID profileId, GameProfile profile, boolean listed, int latency, GameType gameMode,
                        Component displayName, boolean showHat, int listOrder, RemoteChatSession.Data chatSession) {
        /** Vanilla component order (chatSession before listOrder/showHat). */
        public Entry(UUID profileId, GameProfile profile, boolean listed, int latency, GameType gameMode,
                     Component displayName, RemoteChatSession.Data chatSession, int listOrder, boolean showHat) {
            this(profileId, profile, listed, latency, gameMode, displayName, showHat, listOrder, chatSession);
        }
    }
}
