package net.minecraft.client;

import java.util.Locale;
import net.minecraft.core.BlockPos;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.HitResult;
import net.minecraft.world.phys.Vec3;

/** FACADE KeyboardHandler: Horizon forwards key events here. */
public class KeyboardHandler {
    private final Minecraft minecraft;
    private long debugCrashKeyTime = -1L;
    private boolean handledDebugKey;
    private String clipboard = "";
    /** Set once the body runs past the mods' cancellable injection point: false after a call = a mod consumed the key. */
    public boolean horizonReached;

    public KeyboardHandler(Minecraft mc) { this.minecraft = mc; }

    public void keyPress(long window, int key, int scancode, int action, int mods) {
        if (window == this.minecraft.getWindow().getWindow()) {
            if (this.debugCrashKeyTime > 0L) { this.debugCrashKeyTime = -1L; }   // malilib: @At(FIELD debugCrashKeyTime, ordinal 0)
            this.horizonReached = true;
            if (action == 1 && key == 292) {
                this.handledDebugKey = this.handleDebugKeys(key);
            }
            if (this.minecraft.screen != null) {
                if (action == 1 || action == 2) this.minecraft.screen.keyPressed(key, scancode, mods);
                else this.minecraft.screen.keyReleased(key, scancode, mods);
            }
        }
    }
    public void charTyped(long window, int codepoint, int mods) {
        if (this.minecraft.screen != null) this.minecraft.screen.charTyped((char) codepoint, mods);
    }
    public void tick() {}

    /** TweakerMore's legacyF3NLogic injects at the LocalPlayer.isSpectator call below. */
    private boolean handleDebugKeys(int key) {
        if (key == 292 || key == 293) {
            this.copyRecreateCommand(true, key == 293);
        }
        if (this.minecraft != null && this.minecraft.player != null && this.minecraft.player.isSpectator()) {
            return true;
        }
        return false;
    }

    /** TweakerMore's clientEntityTargetingSelectAll wraps the Minecraft.hitResult field read here. */
    private void copyRecreateCommand(boolean command, boolean nbt) {
        if (this.minecraft == null) return;
        HitResult hitResult = this.minecraft.hitResult;
        if (hitResult == null) return;
        if (hitResult instanceof BlockHitResult blockHit) {
            if (command && this.minecraft.level != null) {
                BlockPos pos = blockHit.getBlockPos();
                BlockState state = this.minecraft.level.getBlockState(pos);
                if (state != null) {
                    this.copyCreateBlockCommand(state, pos, null);
                }
            }
        } else if (hitResult instanceof EntityHitResult entityHit) {
            Entity entity = entityHit.getEntity();
            if (command && entity != null) {
                ResourceLocation id = EntityType.getKey(entity.getType());
                this.copyCreateEntityCommand(id, entity.position(), null);
            }
        }
    }

    public String getClipboard() { return this.clipboard; }

    public void setClipboard(String text) { this.clipboard = text == null ? "" : text; }

    /** F3+I block copy: copies a /setblock command (built with String.format for TweakerMore's ModifyArgs). */
    private void copyCreateBlockCommand(BlockState state, BlockPos pos, CompoundTag tag) {
        String command = String.format(Locale.ROOT, "setblock %d %d %d %s", pos.getX(), pos.getY(), pos.getZ(), state);
        this.setClipboard(command);
    }

    /** F3+I entity copy: copies a /summon command (two String.format calls: NBT and plain). */
    private void copyCreateEntityCommand(ResourceLocation id, Vec3 pos, CompoundTag tag) {
        String command;
        if (tag != null) {
            command = String.format(Locale.ROOT, "summon %s %.2f %.2f %.2f %s", id, pos.x, pos.y, pos.z, tag);
        } else {
            command = String.format(Locale.ROOT, "summon %s %.2f %.2f %.2f", id, pos.x, pos.y, pos.z);
        }
        this.setClipboard(command);
    }
}
