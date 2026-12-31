package net.minecraft.world.entity.npc;

import net.minecraft.world.entity.AgeableMob;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.trading.Merchant;
import net.minecraft.world.item.trading.MerchantOffers;
import net.minecraft.world.level.Level;

/** FACADE AbstractVillager: abstract villager base carrying the merchant offers. */
public abstract class AbstractVillager extends AgeableMob implements Merchant {
    private MerchantOffers offers = new MerchantOffers();
    private Player tradingPlayer;

    protected AbstractVillager(EntityType<? extends AbstractVillager> type, Level level) {
        super(type, level);
    }

    @Override public void setTradingPlayer(Player player) {
        this.tradingPlayer = player;
    }

    @Override public Player getTradingPlayer() {
        return this.tradingPlayer;
    }

    @Override public MerchantOffers getOffers() {
        if (this.offers == null) this.offers = new MerchantOffers();
        return this.offers;
    }

    @Override public void overrideOffers(MerchantOffers offers) {
        if (offers != null) this.offers = offers;
    }
}
