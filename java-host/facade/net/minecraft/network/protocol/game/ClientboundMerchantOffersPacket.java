package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.item.trading.MerchantOffers;

/** FACADE ClientboundMerchantOffersPacket: vanilla's merchant offer update packet. */
public class ClientboundMerchantOffersPacket implements Packet<PacketListener> {
    private final int containerId;
    private final MerchantOffers offers;
    private final int villagerLevel;
    private final int villagerXp;
    private final boolean showProgress;
    private final boolean canRestock;

    public ClientboundMerchantOffersPacket(int containerId, MerchantOffers offers, int villagerLevel, int villagerXp,
                                           boolean showProgress, boolean canRestock) {
        this.containerId = containerId;
        this.offers = offers != null ? offers : new MerchantOffers();
        this.villagerLevel = villagerLevel;
        this.villagerXp = villagerXp;
        this.showProgress = showProgress;
        this.canRestock = canRestock;
    }

    public int getContainerId() { return this.containerId; }
    public MerchantOffers getOffers() { return this.offers; }
    public int getVillagerLevel() { return this.villagerLevel; }
    public int getVillagerXp() { return this.villagerXp; }
    public boolean showProgress() { return this.showProgress; }
    public boolean canRestock() { return this.canRestock; }

    @Override public PacketType<ClientboundMerchantOffersPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleMerchantOffers(this);
    }
}
