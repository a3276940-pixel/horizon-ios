package net.minecraft.client.multiplayer;

import com.mojang.authlib.GameProfile;
import net.minecraft.client.resources.PlayerSkin;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.RemoteChatSession;
import net.minecraft.network.chat.SignedMessageValidator;
import net.minecraft.world.level.GameType;
import net.minecraft.world.scores.PlayerTeam;

/**
 * FACADE PlayerInfo: one tab-list entry (profile, game mode, latency, display name, list order and hat).
 * The chat-session accessors answer null/false: chat verification is not modelled by the facade.
 */
public class PlayerInfo {
    private final GameProfile profile;
    private boolean listed;
    private GameType gameMode = GameType.DEFAULT_MODE;
    private int latency;
    private Component tabListDisplayName;
    private boolean showHat = true;
    private int tabListOrder;
    private RemoteChatSession chatSession;

    public PlayerInfo(GameProfile profile, boolean listed) {
        this.profile = profile;
        this.listed = listed;
    }

    public GameProfile getProfile() {
        return this.profile;
    }

    public RemoteChatSession getChatSession() {
        return this.chatSession;
    }

    protected void setChatSession(RemoteChatSession chatSession) {
        this.chatSession = chatSession;
    }

    protected void clearChatSession(boolean enforcesSecureChat) {
        this.chatSession = null;
    }

    public SignedMessageValidator getMessageValidator() {
        return null;
    }

    public boolean hasVerifiableChat() {
        return this.chatSession != null;
    }

    public GameType getGameMode() {
        return this.gameMode;
    }

    protected void setGameMode(GameType gameMode) {
        this.gameMode = gameMode;
    }

    public int getLatency() {
        return this.latency;
    }

    protected void setLatency(int latency) {
        this.latency = latency;
    }

    public PlayerSkin getSkin() {
        return null;
    }

    public PlayerTeam getTeam() {
        return null;
    }

    public Component getTabListDisplayName() {
        return this.tabListDisplayName;
    }

    public void setTabListDisplayName(Component tabListDisplayName) {
        this.tabListDisplayName = tabListDisplayName;
    }

    public boolean showHat() {
        return this.showHat;
    }

    public void setShowHat(boolean showHat) {
        this.showHat = showHat;
    }

    public int getTabListOrder() {
        return this.tabListOrder;
    }

    public void setTabListOrder(int tabListOrder) {
        this.tabListOrder = tabListOrder;
    }

    public boolean isListed() {
        return this.listed;
    }

    public void setListed(boolean listed) {
        this.listed = listed;
    }

    /** Horizon helper: packet handling in this package updates the profile fields through package-private setters. */
    public void horizon$setGameMode(GameType gameMode) {
        this.setGameMode(gameMode);
    }

    public void horizon$setLatency(int latency) {
        this.setLatency(latency);
    }
}
