package net.minecraft.world.item.trading;

import net.minecraft.network.chat.Component;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;

/** FACADE Merchant: the trading partner interface. Defaults keep facade merchants safe no-ops. */
public interface Merchant {
    void setTradingPlayer(Player player);

    Player getTradingPlayer();

    MerchantOffers getOffers();

    default void overrideOffers(MerchantOffers offers) {}

    default void notifyTrade(MerchantOffer offer) {}

    default void notifyTradeUpdated(ItemStack stack) {}

    default int getVillagerXp() { return 0; }

    default void overrideXp(int xp) {}

    default boolean showProgressBar() { return false; }

    default SoundEvent getNotifyTradeSound() { return null; }

    default boolean canRestock() { return false; }

    default void openTradingScreen(Player player, Component title, int level) {}

    default boolean isClientSide() { return false; }

    default boolean stillValid(Player player) { return true; }
}
