package net.minecraft.world.entity.player;

import com.mojang.authlib.GameProfile;
import net.minecraft.core.BlockPos;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.InventoryMenu;
import net.minecraft.world.level.Level;

/** FACADE Player: owns the facade inventory + inventory menu that Horizon keeps in sync. */
public abstract class Player extends LivingEntity {
    final Inventory inventory;
    public final InventoryMenu inventoryMenu;
    public AbstractContainerMenu containerMenu;
    public int experienceLevel, totalExperience;
    public float experienceProgress;
    private final GameProfile gameProfile;

    public Player(Level level, BlockPos pos, float yRot, GameProfile profile) {
        super(null, level);
        this.gameProfile = profile;
        this.inventory = new Inventory(this, null);
        this.inventoryMenu = new InventoryMenu(this.inventory, !level.isClientSide, this);
        this.containerMenu = this.inventoryMenu;
        this.setPos(pos.getX() + 0.5, pos.getY(), pos.getZ() + 0.5);
        this.setYRot(yRot);
    }
    public Inventory getInventory() { return this.inventory; }
    public GameProfile getGameProfile() { return this.gameProfile; }
    public boolean isSpectator() { return false; }
    public boolean isCreative() { return false; }
    public boolean hasInfiniteMaterials() { return this.isCreative(); }
    public double blockInteractionRange() { return 4.5; }
}
