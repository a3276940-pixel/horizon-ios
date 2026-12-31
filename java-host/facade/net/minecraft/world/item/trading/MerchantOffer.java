package net.minecraft.world.item.trading;

import java.util.Optional;
import net.minecraft.world.item.ItemStack;

/** FACADE MerchantOffer: vanilla trade data (costs, result, uses, xp and price modifiers). */
public class MerchantOffer {
    private final ItemCost baseCostA;
    private final Optional<ItemCost> costB;
    private final ItemStack result;
    private int uses;
    private final int maxUses;
    private final boolean rewardExp;
    private int specialPriceDiff;
    private int demand;
    private final float priceMultiplier;
    private final int xp;

    public MerchantOffer(ItemCost baseCostA, Optional<ItemCost> costB, ItemStack result, int uses, int maxUses,
                         boolean rewardExp, int specialPriceDiff, int demand, float priceMultiplier, int xp) {
        this.baseCostA = baseCostA;
        this.costB = costB != null ? costB : Optional.empty();
        this.result = result != null ? result : ItemStack.EMPTY;
        this.uses = uses;
        this.maxUses = maxUses;
        this.rewardExp = rewardExp;
        this.specialPriceDiff = specialPriceDiff;
        this.demand = demand;
        this.priceMultiplier = priceMultiplier;
        this.xp = xp;
    }

    public MerchantOffer(ItemCost baseCostA, ItemStack result, int maxUses, int xp, float priceMultiplier) {
        this(baseCostA, Optional.<ItemCost>empty(), result, 0, maxUses, false, 0, 0, priceMultiplier, xp);
    }

    public MerchantOffer(ItemCost baseCostA, Optional<ItemCost> costB, ItemStack result, int maxUses, int xp, float priceMultiplier) {
        this(baseCostA, costB, result, 0, maxUses, false, 0, 0, priceMultiplier, xp);
    }

    public MerchantOffer(ItemCost baseCostA, Optional<ItemCost> costB, ItemStack result, int uses, int maxUses, int xp, float priceMultiplier) {
        this(baseCostA, costB, result, uses, maxUses, false, 0, 0, priceMultiplier, xp);
    }

    public MerchantOffer(ItemCost baseCostA, Optional<ItemCost> costB, ItemStack result, int uses, int maxUses, int xp,
                         float priceMultiplier, int demand) {
        this(baseCostA, costB, result, uses, maxUses, false, 0, demand, priceMultiplier, xp);
    }

    public MerchantOffer(MerchantOffer other) {
        this(other != null ? other.baseCostA : null, other != null ? other.costB : Optional.<ItemCost>empty(),
            other != null ? other.result : ItemStack.EMPTY, other != null ? other.uses : 0,
            other != null ? other.maxUses : 0, other != null && other.rewardExp, other != null ? other.specialPriceDiff : 0,
            other != null ? other.demand : 0, other != null ? other.priceMultiplier : 0.0F, other != null ? other.xp : 0);
    }

    public ItemStack getBaseCostA() {
        return this.baseCostA != null ? this.baseCostA.itemStack() : ItemStack.EMPTY;
    }

    public ItemStack getCostA() {
        ItemStack base = this.getBaseCostA();
        if (base.isEmpty()) return ItemStack.EMPTY;
        ItemStack copy = base.copy();
        copy.setCount(this.getModifiedCostCount(this.baseCostA));
        return copy;
    }

    public int getModifiedCostCount(ItemCost cost) {
        if (cost == null) return 0;
        return Math.max(1, cost.count() - this.specialPriceDiff);
    }

    public ItemStack getCostB() {
        if (this.costB != null && this.costB.isPresent() && this.costB.get() != null) {
            return this.costB.get().itemStack();
        }
        return ItemStack.EMPTY;
    }

    public ItemCost getItemCostA() {
        return this.baseCostA;
    }

    public Optional<ItemCost> getItemCostB() {
        return this.costB != null ? this.costB : Optional.empty();
    }

    public ItemStack getResult() {
        return this.result != null ? this.result : ItemStack.EMPTY;
    }

    public void updateDemand() {
        this.demand++;
    }

    public ItemStack assemble() {
        return this.getResult().copy();
    }

    public int getUses() {
        return this.uses;
    }

    public void resetUses() {
        this.uses = 0;
    }

    public int getMaxUses() {
        return this.maxUses;
    }

    public void increaseUses() {
        this.uses++;
    }

    public int getDemand() {
        return this.demand;
    }

    public void addToSpecialPriceDiff(int diff) {
        this.specialPriceDiff += diff;
    }

    public void resetSpecialPriceDiff() {
        this.specialPriceDiff = 0;
    }

    public int getSpecialPriceDiff() {
        return this.specialPriceDiff;
    }

    public void setSpecialPriceDiff(int diff) {
        this.specialPriceDiff = diff;
    }

    public float getPriceMultiplier() {
        return this.priceMultiplier;
    }

    public int getXp() {
        return this.xp;
    }

    public boolean isOutOfStock() {
        return this.uses >= this.maxUses;
    }

    public void setToOutOfStock() {
        this.uses = this.maxUses;
    }

    public boolean needsRestock() {
        return this.uses >= this.maxUses;
    }

    public boolean shouldRewardExp() {
        return this.rewardExp;
    }

    public boolean satisfiedBy(ItemStack first, ItemStack second) {
        ItemCost costA = this.baseCostA;
        if (costA == null) return false;
        int countA = this.getModifiedCostCount(costA);
        if (first == null || first.isEmpty() || !costA.test(first) || first.getCount() < countA) return false;
        Optional<ItemCost> costB = this.costB;
        if (costB != null && costB.isPresent() && costB.get() != null) {
            ItemCost b = costB.get();
            if (second == null || second.isEmpty() || !b.test(second) || second.getCount() < b.count()) return false;
        }
        return true;
    }

    public boolean take(ItemStack first, ItemStack second) {
        return this.satisfiedBy(first, second);
    }

    public MerchantOffer copy() {
        return new MerchantOffer(this);
    }
}
