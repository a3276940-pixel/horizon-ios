package net.minecraft.client.multiplayer;

import it.unimi.dsi.fastutil.ints.Int2ObjectMap;
import it.unimi.dsi.fastutil.ints.Int2ObjectOpenHashMap;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.prediction.PredictiveAction;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.NonNullList;
import net.minecraft.network.HashedStack;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.game.ServerboundContainerClickPacket;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.ClickType;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.context.UseOnContext;
import net.minecraft.world.item.crafting.display.RecipeDisplayId;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.LevelAccessor;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.EntityHitResult;
import org.apache.commons.lang3.mutable.MutableObject;

/** FACADE MultiPlayerGameMode: the inventory click path keeps vanilla's shape (local simulation + one packet). */
public class MultiPlayerGameMode {
    private final Minecraft minecraft;
    private final ClientPacketListener connection;
    private int destroyDelay;
    private boolean isDestroying;
    private int carriedIndex;

    public MultiPlayerGameMode(Minecraft mc, ClientPacketListener connection) { this.minecraft = mc; this.connection = connection; }

    /**
     * Minimal vanilla-shaped interaction entry points: Minecraft.startAttack/startUseItem call these and the
     * Tweakeroo/TweakerMore mixins inject into them (attack, startDestroyBlock, useItemOn, useItem, interact).
     * The real world simulation stays Horizon's; these are safe no-ops/PASS until a richer facade fills them in.
     */
    public void attack(Player player, Entity target) {}
    public boolean startDestroyBlock(BlockPos pos, Direction direction) {
        if (this.minecraft == null || this.minecraft.level == null || pos == null) return false;
        this.isDestroying = true;
        if (!this.isDestroying) {
            return false;
        }
        BlockState state = this.minecraft.level.getBlockState(pos);
        if (state == null || state.isAir()) {
            this.isDestroying = false;
            return false;
        }
        this.isDestroying = false;
        return false;
    }
    public boolean continueDestroyBlock(BlockPos pos, Direction direction) {
        this.ensureHasSentCarriedItem();
        return false;
    }
    /** Tweakeroo's syncSelectedSlot hook: called at the start of useItem (carried item sync is Horizon's). */
    private void ensureHasSentCarriedItem() {
        if (this.minecraft != null && this.minecraft.player != null) {
            this.carriedIndex = this.minecraft.player.getInventory().getSelectedSlot();
        }
    }
    public boolean hasMissTime() {
        return this.minecraft != null && this.minecraft.player != null && !this.minecraft.player.isCreative();
    }
    /** MiniHUD injects at the Block.destroy call to count broken blocks. */
    public boolean destroyBlock(BlockPos pos) {
        if (this.minecraft == null || this.minecraft.level == null || pos == null) return false;
        BlockState state = this.minecraft.level.getBlockState(pos);
        if (state == null || state.isAir()) return false;
        Block block = state.getBlock();
        if (block != null) {
            LevelAccessor levelAccessor = horizon$levelAccessor(this.minecraft.level);
            block.destroy(levelAccessor, pos, state);
        }
        return false;
    }
    /** The facade Level does not implement LevelAccessor; adapt the snapshot level for mods inspecting the destroy call. */
    private static LevelAccessor horizon$levelAccessor(final ClientLevel level) {
        if (level == null) return null;
        if ((Object) level instanceof LevelAccessor accessor) return accessor;
        return (LevelAccessor) java.lang.reflect.Proxy.newProxyInstance(
            MultiPlayerGameMode.class.getClassLoader(),
            new Class<?>[]{LevelAccessor.class},
            (proxy, method, args) -> {
                String name = method != null ? method.getName() : "";
                if (args != null && args.length > 0 && args[0] instanceof BlockPos pos) {
                    if (name.equals("getBlockState")) return level.getBlockState(pos);
                    if (name.equals("getFluidState")) return level.getFluidState(pos);
                    if (name.equals("getBlockEntity")) return level.getBlockEntity(pos);
                }
                Class<?> returnType = method != null ? method.getReturnType() : void.class;
                if (returnType == boolean.class) return Boolean.FALSE;
                if (returnType == byte.class) return (byte) 0;
                if (returnType == short.class) return (short) 0;
                if (returnType == int.class) return 0;
                if (returnType == long.class) return 0L;
                if (returnType == float.class) return 0.0F;
                if (returnType == double.class) return 0.0D;
                if (returnType == char.class) return (char) 0;
                return null;
            });
    }
    /** TweakerMore injects at the PredictiveAction.predict call. */
    private void startPrediction(ClientLevel level, PredictiveAction action) {
        if (action == null) return;
        Packet<?> packet = action.predict(0);
        if (packet != null && this.connection != null) {
            this.connection.send(packet);
        }
    }
    /** TweakerMore wraps the ItemStack.useOn call to throttle firework rockets. */
    private InteractionResult performUseItemOn(LocalPlayer player, InteractionHand hand, BlockHitResult hitResult) {
        if (player == null || hand == null || hitResult == null) return InteractionResult.PASS;
        ItemStack stack = player.getItemInHand(hand);
        if (stack == null) return InteractionResult.PASS;
        UseOnContext context = new UseOnContext(player, hand, hitResult);
        InteractionResult result = stack.useOn(context);
        return result != null ? result : InteractionResult.PASS;
    }
    public InteractionResult useItemOn(LocalPlayer player, InteractionHand hand, BlockHitResult hitResult) {
        if (player == null || hand == null || hitResult == null) return InteractionResult.PASS;
        this.ensureHasSentCarriedItem();
        final MutableObject<InteractionResult> holder = new MutableObject<>(InteractionResult.PASS);
        this.lambda$useItemOn$4(holder, player, hand, hitResult, 0);
        InteractionResult result = holder.getValue();
        return result != null ? result : InteractionResult.PASS;
    }
    /** TweakerMore fireworkRocketThrottler targets this lambda by its vanilla name and descriptor. */
    private Packet<?> lambda$useItemOn$4(MutableObject<InteractionResult> result, LocalPlayer player, InteractionHand hand, BlockHitResult hitResult, int sequence) {
        if (player == null || hand == null || hitResult == null) return null;
        InteractionResult performed = this.performUseItemOn(player, hand, hitResult);
        if (result != null && performed != null) result.setValue(performed);
        return null;
    }
    public InteractionResult useItem(Player player, InteractionHand hand) {
        this.ensureHasSentCarriedItem();
        if (player == null || hand == null) return InteractionResult.PASS;
        final MutableObject<InteractionResult> holder = new MutableObject<>(InteractionResult.PASS);
        this.lambda$useItem$6(hand, player, holder, 0);
        InteractionResult result = holder.getValue();
        return result != null ? result : InteractionResult.PASS;
    }
    /** TweakerMore fireworkRocketThrottler wraps the ItemStack.use call in this lambda. */
    private Packet<?> lambda$useItem$6(InteractionHand hand, Player player, MutableObject<InteractionResult> result, int sequence) {
        if (player == null || hand == null) return null;
        ItemStack stack = player.getItemInHand(hand);
        if (stack != null && this.minecraft != null && this.minecraft.level != null) {
            InteractionResult used = stack.use(this.minecraft.level, player, hand);
            if (result != null && used != null) result.setValue(used);
        }
        return null;
    }
    public InteractionResult interact(Player player, Entity entity, InteractionHand hand) { return InteractionResult.PASS; }
    public InteractionResult interactAt(Player player, Entity entity, EntityHitResult hitResult, InteractionHand hand) { return InteractionResult.PASS; }
    public void handlePickItemFromBlock(BlockPos pos, boolean includeData) {
        if (this.minecraft == null || this.minecraft.player == null || pos == null) return;
    }
    public void handlePickItemFromEntity(Entity entity, boolean includeData) {
        if (this.minecraft == null || this.minecraft.player == null || entity == null) return;
    }
    public boolean isAlwaysFlying() {
        return false;
    }
    public boolean isDestroying() {
        return this.isDestroying;
    }
    public void handlePlaceRecipe(int containerId, RecipeDisplayId recipeDisplayId, boolean placeAll) {
        if (recipeDisplayId == null) return;
        if (this.connection != null) {
            this.connection.send(new net.minecraft.network.protocol.game.ServerboundPlaceRecipePacket(
                containerId, recipeDisplayId, placeAll));
        }
    }

    public void handleInventoryMouseClick(int containerId, int slotNum, int button, ClickType type, Player player) {
        AbstractContainerMenu menu = player.containerMenu;
        if (containerId != menu.containerId) {
            return;
        }
        NonNullList<Slot> slots = menu.slots;
        int n = slots.size();
        List<ItemStack> before = new ArrayList<>(n);
        for (Slot s : slots) before.add(s.getItem().copy());
        menu.clicked(slotNum, button, type, player);
        Int2ObjectMap<HashedStack> changed = new Int2ObjectOpenHashMap<>();
        for (int i = 0; i < n; i++) {
            ItemStack a = before.get(i), b = slots.get(i).getItem();
            if (!ItemStack.matches(a, b)) changed.put(i, null); // Horizon hashes the stack (HashedStack) when it encodes the packet
        }
        // itemscroller: @Redirect(INVOKE ClientPacketListener.send(Packet))
        this.connection.send(new ServerboundContainerClickPacket(containerId, menu.getStateId(), (short) slotNum, (byte) button, type, changed, null));
    }
}
