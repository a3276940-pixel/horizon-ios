package net.minecraft.world.level.block.entity;

import com.mojang.serialization.Codec;
import dev.horizon.facade.HorizonNbt;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.chat.Component;
import net.minecraft.world.item.DyeColor;

/** FACADE SignText: four text lines, dye colour and glowing flag for one side of a sign. */
public class SignText {
    public static final int LINES = 4;
    /** Vanilla's codec field, bridged to the facade payload shape so mods parsing sign NBT work. */
    public static final Codec<SignText> DIRECT_CODEC = CompoundTag.CODEC.xmap(
        (CompoundTag tag) -> HorizonNbt.signTextFromTag(tag),
        (SignText text) -> HorizonNbt.signTextToTag(text));
    private final Component[] messages;
    private final Component[] filteredMessages;
    private DyeColor color;
    private boolean hasGlowingText;

    public SignText() {
        this(new Component[LINES], new Component[LINES], DyeColor.BLACK, false);
    }

    public SignText(Component[] messages, Component[] filteredMessages, DyeColor color, boolean hasGlowingText) {
        this.messages = new Component[LINES];
        this.filteredMessages = new Component[LINES];
        for (int i = 0; i < LINES; i++) {
            Component m = messages != null && i < messages.length && messages[i] != null
                ? messages[i] : Component.literal("");
            Component f = filteredMessages != null && i < filteredMessages.length && filteredMessages[i] != null
                ? filteredMessages[i] : m;
            this.messages[i] = m;
            this.filteredMessages[i] = f;
        }
        this.color = color != null ? color : DyeColor.BLACK;
        this.hasGlowingText = hasGlowingText;
    }

    public boolean hasGlowingText() { return this.hasGlowingText; }
    public SignText setHasGlowingText(boolean glowing) { this.hasGlowingText = glowing; return this; }
    public DyeColor getColor() { return this.color; }
    public SignText setColor(DyeColor color) { if (color != null) this.color = color; return this; }

    public Component getMessage(int line, boolean filtered) {
        if (line < 0 || line >= LINES) return Component.literal("");
        return filtered ? this.filteredMessages[line] : this.messages[line];
    }

    public SignText setMessage(int line, Component message) {
        return this.setMessage(line, message, message);
    }

    public SignText setMessage(int line, Component message, Component filtered) {
        if (line >= 0 && line < LINES) {
            this.messages[line] = message != null ? message : Component.literal("");
            this.filteredMessages[line] = filtered != null ? filtered : this.messages[line];
        }
        return this;
    }

    public Component[] getMessages(boolean filtered) {
        return (filtered ? this.filteredMessages : this.messages).clone();
    }

    public boolean hasMessage(net.minecraft.world.entity.player.Player player) {
        for (Component m : this.messages) if (m != null && !m.getString().isEmpty()) return true;
        return false;
    }
}
