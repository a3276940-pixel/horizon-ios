package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE SignBlockEntity: front/back {@link SignText} sides and the waxed flag from the snapshot. */
public class SignBlockEntity extends BlockEntity {
    private SignText frontText = new SignText();
    private SignText backText = new SignText();
    private boolean waxed;

    public SignBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    public SignBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected SignBlockEntity() { super(); }

    public SignText getFrontText() { return this.frontText; }
    public SignText getBackText() { return this.backText; }
    public SignText getText(boolean front) { return front ? this.frontText : this.backText; }
    public SignText getText(boolean front, boolean filtered) { return getText(front); }

    public boolean setText(SignText text, boolean front) {
        if (text == null) return false;
        if (front) this.frontText = text; else this.backText = text;
        return true;
    }

    public boolean updateText(java.util.function.UnaryOperator<SignText> operator, boolean front) {
        SignText updated = operator.apply(getText(front));
        return updated != null && setText(updated, front);
    }

    public boolean isWaxed() { return this.waxed; }
    public boolean setWaxed(boolean waxed) {
        if (this.waxed == waxed) return false;
        this.waxed = waxed;
        return true;
    }

    public boolean isFacingFrontText(net.minecraft.world.entity.player.Player player) { return true; }
    public int getTextLineHeight() { return 10; }
    public int getMaxTextLineWidth() { return 90; }

    public void horizon$configure(SignText front, SignText back, boolean waxed) {
        this.frontText = front != null ? front : new SignText();
        this.backText = back != null ? back : new SignText();
        this.waxed = waxed;
    }

    public static SignText horizon$text(String[] lines, int colorId, boolean glowing) {
        net.minecraft.network.chat.Component[] messages =
            new net.minecraft.network.chat.Component[SignText.LINES];
        for (int i = 0; i < SignText.LINES; i++) {
            String line = lines != null && i < lines.length && lines[i] != null ? lines[i] : "";
            messages[i] = net.minecraft.network.chat.Component.literal(line);
        }
        DyeColor color = DyeColor.byId(colorId);
        return new SignText(messages, messages.clone(), color, glowing);
    }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null) return;
        if (tag.contains("front_text")) {
            CompoundTag front = tag.getCompoundOrEmpty("front_text");
            if (!front.isEmpty()) this.frontText = HorizonNbt.signTextFromTag(front);
        }
        if (tag.contains("back_text")) {
            CompoundTag back = tag.getCompoundOrEmpty("back_text");
            if (!back.isEmpty()) this.backText = HorizonNbt.signTextFromTag(back);
        }
        if (tag.contains("is_waxed")) this.waxed = tag.getBooleanOr("is_waxed", this.waxed);
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        tag.put("front_text", HorizonNbt.signTextToTag(this.frontText));
        tag.put("back_text", HorizonNbt.signTextToTag(this.backText));
        tag.putBoolean("is_waxed", this.waxed);
    }
}
