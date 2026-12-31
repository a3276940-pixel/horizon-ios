package dev.horizon.facade;

/** One chat message stored by the ChatComponent facade. */
public final class HorizonChatEntry {
    public final net.minecraft.network.chat.Component content;
    public final int addedTime;
    public final Object signature;
    public final Object tag;
    public final boolean overlay;

    public HorizonChatEntry(net.minecraft.network.chat.Component content, int addedTime, Object signature, Object tag, boolean overlay) {
        this.content = content;
        this.addedTime = addedTime;
        this.signature = signature;
        this.tag = tag;
        this.overlay = overlay;
    }
}
