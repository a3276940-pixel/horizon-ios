package net.minecraft.client.gui.screens.inventory;

import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.Button;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.MerchantMenu;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.trading.MerchantOffer;
import net.minecraft.world.item.trading.MerchantOffers;

/**
 * FACADE MerchantScreen: villager trading screen. ItemScroller's MixinMerchantScreen and TweakerMore's
 * villagerOfferUsesDisplay mixin target this class: the {@code shopItem} (field_19161), {@code
 * tradeOfferButtons} (field_19162) and {@code scrollOff} (field_19163) fields, render() invoking
 * renderScroller(GuiGraphics,int,int,MerchantOffers) and reading tradeOfferButtons, postButtonClick(),
 * canScroll(int), mouseScrolled/mouseDragged/mouseClicked, and TradeOfferButton.renderToolTip invoking getX().
 */
public class MerchantScreen extends AbstractContainerScreen<MerchantMenu> {
    private static final int TEXTURE_WIDTH = 512;
    private static final int TEXTURE_HEIGHT = 256;
    private static final int MERCHANT_MENU_PART_X = 91;
    private static final int PROGRESS_BAR_X = 136;
    private static final int PROGRESS_BAR_Y = 16;
    private static final int SELL_ITEM_1_X = 10;
    private static final int SELL_ITEM_2_X = 28;
    private static final int BUY_ITEM_X = 101;
    private static final int LABEL_Y = 6;
    private static final int NUMBER_OF_OFFER_BUTTONS = 7;
    private static final int TRADE_BUTTON_X = 5;
    private static final int TRADE_BUTTON_HEIGHT = 20;
    private static final int TRADE_BUTTON_WIDTH = 88;
    private static final int SCROLLER_HEIGHT = 139;
    private static final int SCROLLER_WIDTH = 6;
    private static final int SCROLL_BAR_HEIGHT = 27;
    private static final int SCROLL_BAR_TOP_POS_Y = 16;
    private static final int SCROLL_BAR_START_X = 94;
    private static final Component TRADES_LABEL = Component.translatable("merchant.trades");
    private static final Component DEPRECATED_TOOLTIP = Component.translatable("merchant.deprecated");

    // Package-private: TradeOfferButton is merged over a generated stub (no NestHost), so it must not
    // rely on nestmate access to these.
    int shopItem;
    private TradeOfferButton[] tradeOfferButtons = new TradeOfferButton[NUMBER_OF_OFFER_BUTTONS];
    int scrollOff;
    boolean isDragging;

    public MerchantScreen(MerchantMenu menu, Inventory inv, Component title) {
        super(menu, inv, title);
        this.imageWidth = 276;
        this.imageHeight = 166;
    }

    void postButtonClick() {
        if (this.menu != null) {
            this.menu.setSelectionHint(this.shopItem);
            this.menu.tryMoveItems(this.shopItem);
        }
    }

    @Override protected void init() {
        super.init();
        this.tradeOfferButtons = new TradeOfferButton[NUMBER_OF_OFFER_BUTTONS];
        int x = this.leftPos + TRADE_BUTTON_X;
        int y = this.topPos + SCROLL_BAR_TOP_POS_Y + 2;
        for (int i = 0; i < this.tradeOfferButtons.length; i++) {
            this.tradeOfferButtons[i] = new TradeOfferButton(x, y + i * TRADE_BUTTON_HEIGHT, i, null);
        }
    }

    @Override protected void renderLabels(GuiGraphics g, int mouseX, int mouseY) {
        if (g == null || this.font == null) return;
        if (this.title != null) {
            g.drawString(this.font, this.title, this.leftPos + 49, this.topPos + LABEL_Y, 0x404040, false);
        }
        if (this.playerInventoryTitle != null) {
            g.drawString(this.font, this.playerInventoryTitle, this.leftPos + 107,
                this.topPos + this.imageHeight - 94, 0x404040, false);
        }
        g.drawString(this.font, TRADES_LABEL, this.leftPos + 5, this.topPos + LABEL_Y, 0x404040, false);
    }

    @Override public void renderBg(GuiGraphics g, float partialTick, int mouseX, int mouseY) {
        if (g == null) return;
        g.fill(this.leftPos, this.topPos, this.leftPos + this.imageWidth, this.topPos + this.imageHeight, 0xFFC6C6C6);
        g.renderOutline(this.leftPos, this.topPos, this.imageWidth, this.imageHeight, 0xFF373737);
        g.fill(this.leftPos + 5, this.topPos + 16, this.leftPos + 5 + TRADE_BUTTON_WIDTH + 4,
            this.topPos + 16 + SCROLLER_HEIGHT, 0x40000000);
    }

    private void renderProgressBar(GuiGraphics g, int x, int y, MerchantOffer offer) {
        if (g == null || offer == null) return;
        int bx = this.leftPos + PROGRESS_BAR_X;
        int by = this.topPos + PROGRESS_BAR_Y;
        g.fill(bx, by, bx + 102, by + 5, 0xFF555555);
        float uses = offer.getMaxUses() <= 0 ? 0.0F : (float) (offer.getMaxUses() - offer.getUses()) / (float) offer.getMaxUses();
        int width = Math.max(0, Math.min(102, (int) (102.0F * uses)));
        g.fill(bx, by, bx + width, by + 5, 0xFF80FF20);
    }

    private void renderScroller(GuiGraphics g, int x, int y, MerchantOffers offers) {
        if (g == null || offers == null) return;
        int extra = offers.size() + 1 - NUMBER_OF_OFFER_BUTTONS;
        if (extra > 1) {
            int clamped = Math.max(0, Math.min(this.scrollOff, extra - 1));
            int barY = y + SCROLL_BAR_TOP_POS_Y + clamped * (SCROLLER_HEIGHT - SCROLL_BAR_HEIGHT) / (extra - 1);
            g.fill(x + SCROLL_BAR_START_X, barY, x + SCROLL_BAR_START_X + SCROLLER_WIDTH,
                barY + SCROLL_BAR_HEIGHT, 0xFF8B8B8B);
        }
    }

    @Override public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        this.renderBg(g, partialTick, mouseX, mouseY);
        super.render(g, mouseX, mouseY, partialTick);
        if (g == null) return;
        MerchantOffers offers = this.menu == null ? null : this.menu.getOffers();
        this.renderScroller(g, this.leftPos, this.topPos, offers);
        int offerCount = offers == null ? 0 : offers.size();
        int x = this.leftPos + TRADE_BUTTON_X;
        int y = this.topPos + SCROLL_BAR_TOP_POS_Y + 2;
        MerchantOffer selected = offers != null && this.shopItem >= 0 && this.shopItem < offerCount ? offers.get(this.shopItem) : null;
        if (selected != null) {
            this.renderProgressBar(g, this.leftPos, this.topPos, selected);
            ItemStack costA = selected.getCostA();
            ItemStack costB = selected.getCostB();
            ItemStack result = selected.getResult();
            this.renderAndDecorateCostA(g, costA, selected.getBaseCostA(), this.leftPos + SELL_ITEM_1_X, this.topPos + 37);
            if (costB != null && !costB.isEmpty()) {
                this.renderAndDecorateCostA(g, costB, costB, this.leftPos + SELL_ITEM_2_X, this.topPos + 37);
            }
            if (result != null && !result.isEmpty()) {
                g.renderItem(result, this.leftPos + BUY_ITEM_X, this.topPos + 37);
                if (this.font != null) g.renderItemDecorations(this.font, result, this.leftPos + BUY_ITEM_X, this.topPos + 37, null);
            }
        }
        for (int k = 0; k < this.tradeOfferButtons.length; k++) {
            TradeOfferButton button = this.tradeOfferButtons[k];
            if (button == null) continue;
            int offerIndex = this.scrollOff + k;
            boolean show = offerIndex >= 0 && offerIndex < offerCount;
            button.visible = show;
            if (show) {
                button.setPosition(x, y + k * TRADE_BUTTON_HEIGHT);
                button.render(g, mouseX, mouseY, partialTick);
                button.renderToolTip(g, mouseX, mouseY);
            }
        }
    }

    private void renderButtonArrows(GuiGraphics g, MerchantOffer offer, int x, int y) {
        if (g == null || offer == null) return;
        g.fill(x, y, x + 16, y + 16, 0x60FFFFFF);
    }

    private void renderAndDecorateCostA(GuiGraphics g, ItemStack cost, ItemStack baseCost, int x, int y) {
        if (g == null || cost == null || cost.isEmpty()) return;
        g.renderItem(cost, x, y);
        if (this.font != null) g.renderItemDecorations(this.font, cost, x, y, null);
    }

    protected boolean canScroll(int listSize) {
        return listSize > NUMBER_OF_OFFER_BUTTONS;
    }

    private int clampScroll(int scroll, int offerCount) {
        int max = Math.max(0, offerCount - NUMBER_OF_OFFER_BUTTONS);
        return Math.max(0, Math.min(max, scroll));
    }

    public boolean mouseScrolled(double mouseX, double mouseY, double scrollX, double scrollY) {
        MerchantOffers offers = this.menu == null ? null : this.menu.getOffers();
        int count = offers == null ? 0 : offers.size();
        if (this.canScroll(count)) {
            int next = this.clampScroll(this.scrollOff + (int) -scrollY, count);
            if (next != this.scrollOff) {
                this.scrollOff = next;
                this.postButtonClick();
                return true;
            }
        }
        return false;
    }

    public boolean mouseDragged(double mouseX, double mouseY, int button, double dragX, double dragY) {
        MerchantOffers offers = this.menu == null ? null : this.menu.getOffers();
        int count = offers == null ? 0 : offers.size();
        if (this.isDragging && this.canScroll(count)) {
            int start = this.topPos + SCROLL_BAR_TOP_POS_Y;
            int max = Math.max(0, count - NUMBER_OF_OFFER_BUTTONS);
            if (mouseY < start) {
                this.scrollOff = 0;
            } else if (mouseY > start + SCROLLER_HEIGHT) {
                this.scrollOff = max;
            } else {
                float f = (float) (mouseY - start - (double) (SCROLL_BAR_HEIGHT / 2)) / (float) (SCROLLER_HEIGHT - SCROLL_BAR_HEIGHT);
                this.scrollOff = Math.max(0, Math.min(max, Math.round(f * (float) max)));
            }
            return true;
        }
        return false;
    }

    public boolean mouseClicked(double mouseX, double mouseY, int button) {
        this.isDragging = false;
        MerchantOffers offers = this.menu == null ? null : this.menu.getOffers();
        int count = offers == null ? 0 : offers.size();
        if (this.canScroll(count) && this.minecraft != null && this.minecraft.player != null) {
            int barX = this.leftPos + SCROLL_BAR_START_X;
            int barY = this.topPos + SCROLL_BAR_TOP_POS_Y;
            if (mouseX >= barX && mouseX <= barX + SCROLLER_WIDTH && mouseY >= barY && mouseY <= barY + SCROLLER_HEIGHT) {
                this.isDragging = true;
                int max = Math.max(0, count - NUMBER_OF_OFFER_BUTTONS);
                float f = (float) (mouseY - barY - (double) (SCROLL_BAR_HEIGHT / 2)) / (float) (SCROLLER_HEIGHT - SCROLL_BAR_HEIGHT);
                this.scrollOff = Math.max(0, Math.min(max, Math.round(f * (float) max)));
                return true;
            }
        }
        if (super.mouseClicked(mouseX, mouseY, button)) return true;
        for (TradeOfferButton tradeButton : this.tradeOfferButtons) {
            if (tradeButton != null && tradeButton.visible && tradeButton.mouseClicked(mouseX, mouseY, button)) {
                return true;
            }
        }
        return false;
    }

    /**
     * Vanilla inner class for one trade list button. TweakerMore shadows this$0/index and injects at the getX()
     * call in renderToolTip; ItemScroller's MixinMerchantScreen targets the tradeOfferButtons array field.
     */
    public class TradeOfferButton extends Button {
        final int index;

        public TradeOfferButton(int x, int y, int index, Button.OnPress onPress) {
            super(0, 0, TRADE_BUTTON_WIDTH, TRADE_BUTTON_HEIGHT, Component.empty(), onPress, null);
            this.index = index;
            this.setPosition(x, y);
            this.setWidth(TRADE_BUTTON_WIDTH);
            this.setHeight(TRADE_BUTTON_HEIGHT);
            this.visible = true;
            this.active = true;
            this.setAlpha(1.0F);
        }

        public int getIndex() {
            return this.index;
        }

        public int getX() {
            return super.getX();
        }

        public void renderToolTip(GuiGraphics g, int mouseX, int mouseY) {
            int x = this.getX();
            if (g == null || !this.isHovered() || MerchantScreen.this.font == null) return;
            MerchantScreen screen = MerchantScreen.this;
            MerchantOffers offers = screen.menu == null ? null : screen.menu.getOffers();
            int offerIndex = screen.scrollOff + this.index;
            if (offers != null && offerIndex >= 0 && offerIndex < offers.size()) {
                MerchantOffer offer = offers.get(offerIndex);
                if (offer != null) {
                    ItemStack result = offer.getResult();
                    if (result != null && !result.isEmpty()) {
                        g.renderTooltip(screen.font, result, x, this.getY());
                    }
                }
            }
        }

        @Override protected void renderWidget(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
            if (g == null || !this.visible) return;
            int x = this.getX();
            int y = this.getY();
            int w = this.getWidth();
            int h = this.getHeight();
            boolean selected = this.index == MerchantScreen.this.shopItem;
            int color = selected ? 0x60FFD37A : (this.isHovered() ? 0x50FFFFFF : 0x30FFFFFF);
            g.fill(x, y, x + w, y + h, color);
        }

        public void onPress() {
            MerchantScreen.this.shopItem = MerchantScreen.this.scrollOff + this.index;
            MerchantScreen.this.postButtonClick();
        }

        public void onClick(double mouseX, double mouseY) {
            this.onPress();
        }

        @Override public boolean mouseClicked(double mouseX, double mouseY, int button) {
            if (!this.visible || !this.active) return false;
            int x = this.getX();
            int y = this.getY();
            if (mouseX >= x && mouseX < x + this.getWidth() && mouseY >= y && mouseY < y + this.getHeight()) {
                this.onPress();
                return true;
            }
            return false;
        }
    }
}
