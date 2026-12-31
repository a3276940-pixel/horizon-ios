package dev.horizonlab.parity;

import com.google.gson.JsonParser;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.renderer.entity.state.ArmedEntityRenderState;
import net.minecraft.client.renderer.item.ItemModelResolver;
import net.minecraft.client.renderer.item.ItemStackRenderState;
import net.minecraft.client.resources.model.ModelManager;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.HumanoidArm;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.ItemDisplayContext;
import net.minecraft.world.item.ItemStack;

/** Record the actual stacks the shipped extraction method passes to the model resolver. */
public final class VanillaHeldItemStackOracle {
    static final class Player extends LocalPlayer {
        ItemStack main, off;
        HumanoidArm arm;
        Player() { super(null, null, null, null, null, false, false); }
        @Override public HumanoidArm getMainArm() { return arm; }
        @Override public ItemStack getMainHandItem() { return main; }
        @Override public ItemStack getOffhandItem() { return off; }
        @Override public ItemStack getItemInHand(InteractionHand hand) {
            return hand == InteractionHand.MAIN_HAND ? main : off;
        }
    }
    static final class Resolver extends ItemModelResolver {
        final java.io.PrintWriter out;
        Resolver(ModelManager models, java.io.PrintWriter out) { super(models); this.out = out; }
        @Override public void updateForLiving(ItemStackRenderState state, ItemStack stack,
                                               ItemDisplayContext context, LivingEntity entity) {
            out.println(BuiltInRegistries.ITEM.getKey(stack.getItem()));
        }
    }
    static ItemStack stack(String id) {
        return new ItemStack(BuiltInRegistries.ITEM.getValue(ResourceLocation.parse("minecraft:" + id)));
    }
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        var allocator = Class.forName("sun.misc.Unsafe");
        var field = allocator.getDeclaredField("theUnsafe");
        field.setAccessible(true);
        var unsafe = field.get(null);
        var allocate = allocator.getMethod("allocateInstance", Class.class);
        var player = (Player) allocate.invoke(unsafe, Player.class);
        // 1.21.5 ItemModelResolver rejects a null ModelManager.
        var models = (ModelManager) allocate.invoke(unsafe, ModelManager.class);
        try (var out = new java.io.PrintWriter(Files.newBufferedWriter(Path.of(args[1])))) {
            var resolver = new Resolver(models, out);
            for (var line : Files.readAllLines(Path.of(args[0]))) {
                var c = JsonParser.parseString(line).getAsJsonObject();
                player.main = stack(c.get("main").getAsString());
                player.off = stack(c.get("off").getAsString());
                player.arm = c.get("left").getAsBoolean() ? HumanoidArm.LEFT : HumanoidArm.RIGHT;
                ArmedEntityRenderState.extractArmedEntityRenderState(
                    player, new ArmedEntityRenderState(), resolver);
            }
        }
    }
}
