package net.minecraft.client.player;

import com.mojang.authlib.GameProfile;
import net.minecraft.client.ClientRecipeBook;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.syncher.EntityDataAccessor;
import net.minecraft.stats.StatsCounter;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.level.GameType;

/** FACADE LocalPlayer: Horizon's own player, mirrored once per tick. */
public class LocalPlayer extends AbstractClientPlayer {
    protected final Minecraft minecraft;
    public final ClientPacketListener connection;
    private final ClientRecipeBook recipeBook;
    private final net.minecraft.stats.StatsCounter horizon$stats;
    public GameType horizonGameMode = GameType.SURVIVAL;
    public ClientInput input;
    public int sprintTriggerTime;
    private boolean wasFallFlying;
    public float portalEffectIntensity;
    public float oPortalEffectIntensity;

    public LocalPlayer(Minecraft mc, ClientLevel level, ClientPacketListener connection, StatsCounter stats, ClientRecipeBook recipeBook, boolean lastShift, boolean lastSprint) {
        super(level, connection == null ? new GameProfile(java.util.UUID.randomUUID(), "Player") : connection.horizonProfile());
        this.minecraft = mc;
        this.connection = connection;
        this.recipeBook = recipeBook;
        this.horizon$stats = stats;
        this.input = new KeyboardInput(mc != null ? mc.options : null);
    }
    public ClientRecipeBook getRecipeBook() { return this.recipeBook; }
    /** Vanilla LocalPlayer stats accessor (intermediary method_3143), invoked by Tweakeroo's CameraEntity. */
    public net.minecraft.stats.StatsCounter getStats() { return this.horizon$stats; }
    /** Vanilla Player attack cooldown scale; Tweakeroo's MixinHeldItemRenderer redirects ItemInHandRenderer.tick. */
    public float getAttackStrengthScale(float adjustTicks) { return 1.0F; }
    @Override public boolean isSpectator() { return this.horizonGameMode == GameType.SPECTATOR; }
    @Override public boolean isCreative() { return this.horizonGameMode == GameType.CREATIVE; }
    @Override public boolean isLocalPlayer() { return true; }

    @Override
    public void aiStep() {
        super.aiStep();
        if (this.input != null) {
            this.input.tick();
        }
        boolean fallFlying = this.isFallFlying();
        boolean startedFlying = this.tryToStartFallFlying();
        this.wasFallFlying = fallFlying || startedFlying;
        if (this.sprintTriggerTime > 0) {
            --this.sprintTriggerTime;
        }
        boolean alwaysFlying = this.minecraft != null && this.minecraft.gameMode != null && this.minecraft.gameMode.isAlwaysFlying();
        if (alwaysFlying) {
            this.fallDistance = 0.0;
        }
        if (this.input != null && this.input.hasForwardImpulse() && this.sprintTriggerTime < 0) {
            this.sprintTriggerTime = 0;
        }
        // Vanilla's double-tap-sprint start assignment (third putfield of sprintTriggerTime).
        // Tweakeroo's MixinClientPlayerEntity injects at FIELD ticksLeftToDoubleTapSprint
        // with opcode PUTFIELD, ordinal=2, shift=AFTER to disable double-tap sprint.
        if (this.input != null && !this.input.hasForwardImpulse() && this.sprintTriggerTime <= 0) {
            this.sprintTriggerTime = 7;
        }
    }

    private void handlePortalTransitionEffect(boolean fromPortalEffect) {
        this.oPortalEffectIntensity = this.portalEffectIntensity;
        float target = fromPortalEffect ? 1.0F : 0.0F;
        Screen screen = this.minecraft != null ? this.minecraft.screen : null;
        if (screen != null && screen.isPauseScreen()) {
            this.portalEffectIntensity = target;
        } else {
            this.portalEffectIntensity = Math.max(0.0F, this.portalEffectIntensity - 0.0625F);
        }
    }

    private boolean shouldStopRunSprinting() {
        return this.horizontalCollision;
    }

    public void tick() {
        this.tickCount++;
    }

    protected boolean isControlledCamera() {
        return false;
    }

    public void onSyncedDataUpdated(EntityDataAccessor<?> accessor) {}

    @Override
    public void swing(InteractionHand hand) {
        super.swing(hand);
    }
}
