package net.minecraft.world.item.trading;

import java.util.ArrayList;
import java.util.Collection;
import net.minecraft.world.item.ItemStack;

/** FACADE MerchantOffers: vanilla's list of offers with the recipe lookup and copy helpers. */
public class MerchantOffers extends ArrayList<MerchantOffer> {
    public MerchantOffers() {
        super();
    }

    public MerchantOffers(int initialCapacity) {
        super(initialCapacity);
    }

    public MerchantOffers(Collection<? extends MerchantOffer> offers) {
        super();
        if (offers != null) this.addAll(offers);
    }

    public MerchantOffer getRecipeFor(ItemStack first, ItemStack second, int startIndex) {
        int from = Math.max(0, startIndex);
        for (int i = from; i < this.size(); i++) {
            MerchantOffer offer = this.get(i);
            if (offer != null && !offer.isOutOfStock() && offer.satisfiedBy(first, second)) {
                return offer;
            }
        }
        return null;
    }

    public MerchantOffers copy() {
        MerchantOffers copy = new MerchantOffers(this.size());
        for (MerchantOffer offer : this) {
            copy.add(offer == null ? null : offer.copy());
        }
        return copy;
    }
}
