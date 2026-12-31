package net.minecraft.world.entity.player;

import com.mojang.authlib.GameProfile;
import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.network.chat.Component;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.MoverType;
import net.minecraft.world.food.FoodData;
import net.minecraft.world.item.ItemCooldowns;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.InventoryMenu;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.Vec3;

/** FACADE Player: owns the facade inventory + inventory menu that Horizon keeps in sync. */
public abstract class Player extends LivingEntity {
    final Inventory inventory;
    public final InventoryMenu inventoryMenu;
    public AbstractContainerMenu containerMenu;
    public int experienceLevel, totalExperience;
    public float experienceProgress;
    private final GameProfile gameProfile;
    private final ItemCooldowns cooldowns = new ItemCooldowns();
    private final Abilities abilities = new Abilities();
    protected FoodData foodData = new FoodData();
    protected net.minecraft.world.inventory.PlayerEnderChestContainer enderChestInventory;
    private boolean horizonCreative;

    public Player(Level level, BlockPos pos, float yRot, GameProfile profile) {
        super(null, level);
        this.gameProfile = profile;
        if (profile != null && profile.getId() != null) this.uuid = profile.getId();
        this.inventory = new Inventory(this, null);
        this.inventoryMenu = new InventoryMenu(this.inventory, !level.isClientSide, this);
        this.containerMenu = this.inventoryMenu;
        this.setPos(pos.getX() + 0.5, pos.getY(), pos.getZ() + 0.5);
        this.setYRot(yRot);
    }
    public Inventory getInventory() { return this.inventory; }
    public ItemCooldowns getCooldowns() { return this.cooldowns; }
    public Abilities getAbilities() { return this.abilities; }
    @Override public Component getDisplayName() { return this.getName(); }
    public FoodData getFoodData() { return this.foodData; }
    public GameProfile getGameProfile() { return this.gameProfile; }
    @Override public ItemStack getMainHandItem() {
        ItemStack stack = this.inventory != null ? this.inventory.getSelectedItem() : null;
        return stack != null && !stack.isEmpty() ? stack : super.getMainHandItem();
    }
    @Override public ItemStack getOffhandItem() {
        ItemStack stack = this.inventory != null ? this.inventory.getItem(40) : null;
        return stack != null && !stack.isEmpty() ? stack : super.getOffhandItem();
    }
    @Override public ItemStack getItemBySlot(EquipmentSlot slot) {
        if (slot == null) return ItemStack.EMPTY;
        ItemStack stack = this.inventory != null ? switch (slot) {
            case MAINHAND -> this.inventory.getSelectedItem();
            case OFFHAND -> this.inventory.getItem(40);
            case FEET -> this.inventory.getItem(36);
            case LEGS -> this.inventory.getItem(37);
            case CHEST -> this.inventory.getItem(38);
            case HEAD -> this.inventory.getItem(39);
            default -> ItemStack.EMPTY;
        } : ItemStack.EMPTY;
        return stack != null && !stack.isEmpty() ? stack : super.getItemBySlot(slot);
    }
    @Override public boolean isSpectator() { return super.isSpectator(); }
    public boolean isCreative() { return this.horizonCreative; }
    public void horizon$setCreative(boolean creative) { this.horizonCreative = creative; }
    public boolean hasInfiniteMaterials() { return this.isCreative(); }
    public boolean isLocalPlayer() { return false; }
    @Override public Component getName() {
        if (this.gameProfile != null && this.gameProfile.getName() != null && !this.gameProfile.getName().isEmpty()) {
            return Component.literal(this.gameProfile.getName());
        }
        return super.getName();
    }
    @Override public String getScoreboardName() {
        if (this.gameProfile != null && this.gameProfile.getName() != null) return this.gameProfile.getName();
        return super.getScoreboardName();
    }
    public double blockInteractionRange() { return 4.5; }
    public double entityInteractionRange() { return 3.0; }
    public boolean tryToStartFallFlying() { return false; }
    protected boolean isStayingOnGroundSurface() { return false; }
    private boolean isAboveGround(float threshold) { return this.onGround(); }
    protected Vec3 maybeBackOffFromEdge(Vec3 movement, MoverType type) {
        if (movement == null) return Vec3.ZERO;
        if (this.isStayingOnGroundSurface()) {
            return movement;
        }
        return movement;
    }
    @Override public boolean isAlwaysTicking() { return true; }
    public void displayClientMessage(Component message, boolean overlay) {}

    @Override public void addAdditionalSaveData(CompoundTag tag) {
        super.addAdditionalSaveData(tag);
        if (tag == null) return;
        try {
            tag.put("Inventory", HorizonNbt.saveInventory(this.inventory));
            tag.putInt("SelectedItemSlot", this.inventory.getSelectedSlot());
            tag.putFloat("XpP", this.experienceProgress);
            tag.putInt("XpLevel", this.experienceLevel);
            tag.putInt("XpTotal", this.totalExperience);
        } catch (Throwable ignored) {
            // keep the base entity keys
        }
    }

    @Override public void readAdditionalSaveData(CompoundTag tag) {
        super.readAdditionalSaveData(tag);
        if (tag == null) return;
        try {
            if (tag.contains("Inventory")) {
                ListTag list = tag.getListOrEmpty("Inventory");
                HorizonNbt.loadInventory(list, this.inventory);
            }
            if (tag.contains("SelectedItemSlot")) {
                this.inventory.setSelectedSlot(Math.max(0, Math.min(8, tag.getIntOr("SelectedItemSlot", 0))));
            }
            this.experienceProgress = tag.getFloatOr("XpP", this.experienceProgress);
            this.experienceLevel = tag.getIntOr("XpLevel", this.experienceLevel);
            this.totalExperience = tag.getIntOr("XpTotal", this.totalExperience);
        } catch (Throwable ignored) {
            // best effort
        }
    }
}
