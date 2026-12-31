package net.minecraft.world.level.material;

import java.util.Optional;
import java.util.stream.Stream;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.tags.TagKey;
import net.minecraft.world.item.Item;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.StateDefinition;
import net.minecraft.world.level.block.state.StateHolder;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE Fluid: the fluid instances ({@code Fluids.WATER}, {@code Fluids.LAVA}, ...) the world snapshot's
 * FluidStates refer to. Only identity/family, source/amount/height queries are filled in; flow, bucket
 * and ticking behaviour are neutral.
 */
public class Fluid {
    private String horizonId = "minecraft:empty";
    private String horizonFamily = "empty";
    private boolean horizonEmpty = true;
    private FluidState horizonDefaultState;
    private Holder<Fluid> horizonHolder;

    protected Fluid() {}

    public String horizon$id() { return this.horizonId; }
    public String horizon$family() { return this.horizonFamily; }
    public void horizon$init(String id, String family, boolean empty) {
        this.horizonId = id;
        this.horizonFamily = family;
        this.horizonEmpty = empty;
    }
    public void horizon$setDefaultState(FluidState state) { this.horizonDefaultState = state; }

    public FluidState defaultFluidState() {
        return this.horizonDefaultState != null ? this.horizonDefaultState : FluidState.HORIZON_EMPTY;
    }
    public StateDefinition<Fluid, FluidState> getStateDefinition() { return null; }
    public Item getBucket() { return null; }
    public boolean isEmpty() { return this.horizonEmpty; }
    public boolean isSame(Fluid other) {
        return other != null && this.horizonFamily.equals(other.horizonFamily);
    }
    public boolean is(TagKey<Fluid> tag) { return false; }
    public boolean isSource(FluidState state) { return state != null && state.isSource(); }
    public int getAmount(FluidState state) { return state != null ? state.getAmount() : 0; }
    public float getHeight(FluidState state, BlockGetter level, BlockPos pos) {
        return state != null ? state.getHeight(level, pos) : 0.0F;
    }
    public float getOwnHeight(FluidState state) { return state != null ? state.getOwnHeight() : 0.0F; }
    public Vec3 getFlow(BlockGetter level, BlockPos pos, FluidState state) { return Vec3.ZERO; }
    public boolean canBeReplacedWith(FluidState state, BlockGetter level, BlockPos pos, Fluid other, net.minecraft.core.Direction direction) {
        return false;
    }
    public int getTickDelay(LevelReader level) { return 5; }
    public boolean isRandomlyTicking() { return false; }
    public float getExplosionResistance() { return this.horizonEmpty ? 0.0F : 100.0F; }
    public BlockState createLegacyBlock(FluidState state) { return null; }
    public Optional<net.minecraft.sounds.SoundEvent> getPickupSound() { return Optional.empty(); }
    public Holder<Fluid> builtInRegistryHolder() {
        if (this.horizonHolder == null) this.horizonHolder = new Holder.Reference<>(this);
        return this.horizonHolder;
    }
    public Stream<TagKey<Fluid>> getTags() { return Stream.empty(); }
    @Override public String toString() { return this.horizonId; }
}
