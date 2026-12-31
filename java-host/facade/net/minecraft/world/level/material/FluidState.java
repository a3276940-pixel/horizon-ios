package net.minecraft.world.level.material;

import com.mojang.serialization.MapCodec;
import it.unimi.dsi.fastutil.objects.Reference2ObjectArrayMap;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

/**
 * FACADE FluidState: a carried fluid state (type, amount 1..8, source/falling) from the world snapshot.
 * {@link #HORIZON_EMPTY} is empty; heights/shapes are approximated from the amount.
 */
public final class FluidState extends net.minecraft.world.level.block.state.StateHolder<Fluid, FluidState> {
    public static final FluidState HORIZON_EMPTY = new FluidState(null, 0, false, false);

    private final Fluid horizonFluid;
    private final int horizonAmount;
    private final boolean horizonSource;
    private final boolean horizonFalling;

    public FluidState(Fluid fluid, Reference2ObjectArrayMap<Property<?>, Comparable<?>> values, MapCodec<FluidState> codec) {
        super(fluid, values, codec);
        this.horizonFluid = null;
        this.horizonAmount = 0;
        this.horizonSource = false;
        this.horizonFalling = false;
    }

    public FluidState(Fluid fluid, int amount, boolean source, boolean falling) {
        super(fluid, new Reference2ObjectArrayMap<>(), null);
        this.horizonFluid = fluid;
        this.horizonAmount = amount;
        this.horizonSource = source;
        this.horizonFalling = falling;
    }

    /** Horizon-only: falling fluid flag for probes and diagnostics. */
    public boolean horizon$isFalling() { return this.horizonFalling; }
    public boolean horizon$isSourceFlag() { return this.horizonSource; }

    public Fluid getType() {
        if (this.horizonFluid != null) return this.horizonFluid;
        return Fluids.EMPTY;
    }
    public boolean isSource() { return !this.isEmpty() && this.horizonSource; }
    public boolean isSourceOfType(Fluid fluid) {
        if (!this.isSource() || fluid == null) return false;
        Fluid type = this.getType();
        return type != null && type.isSame(fluid);
    }
    public boolean isEmpty() { return this.horizonFluid == null || this.horizonAmount <= 0; }
    public float getHeight(BlockGetter level, BlockPos pos) {
        if (this.isEmpty()) return 0.0F;
        if (level != null && pos != null) {
            FluidState above = level.getFluidState(pos.above());
            if (!above.isEmpty() && this.getType().isSame(above.getType())) return 1.0F;
        }
        return this.getOwnHeight();
    }
    public float getOwnHeight() { return this.isEmpty() ? 0.0F : this.horizonAmount / 9.0F; }
    public int getAmount() { return this.horizonAmount; }
    public Vec3 getFlow(BlockGetter level, BlockPos pos) { return Vec3.ZERO; }
    public VoxelShape getShape(BlockGetter level, BlockPos pos) {
        if (this.isEmpty()) return Shapes.empty();
        return Shapes.box(0.0, 0.0, 0.0, 1.0, this.getOwnHeight(), 1.0);
    }
    public boolean is(net.minecraft.tags.TagKey<Fluid> tag) { return false; }
    public boolean is(Fluid fluid) {
        if (fluid == null) return false;
        Fluid type = this.getType();
        return type != null && type.isSame(fluid);
    }
    public float getExplosionResistance() { return this.isEmpty() ? 0.0F : 100.0F; }
    public java.util.stream.Stream<net.minecraft.tags.TagKey<Fluid>> getTags() { return java.util.stream.Stream.empty(); }

    @Override public java.util.Collection<Property<?>> getProperties() { return java.util.List.of(); }
    @Override public boolean hasProperty(Property<?> property) {
        if (property == null || this.isEmpty()) return false;
        String name = property.getName();
        return "level".equals(name) || "falling".equals(name);
    }
    @Override public <T extends Comparable<T>> T getValue(Property<T> property) {
        if (property == null || !this.hasProperty(property)) return null;
        String name = property.getName();
        if ("level".equals(name)) return (T) Integer.valueOf(this.getAmount());
        if ("falling".equals(name)) return (T) Boolean.valueOf(this.horizonFalling);
        return null;
    }
    @Override public <T extends Comparable<T>, V extends T> FluidState setValue(Property<T> property, V value) {
        return this;
    }
    @Override public int hashCode() {
        return java.util.Objects.hash(this.getType(), this.horizonAmount, this.horizonSource, this.horizonFalling);
    }
    @Override public boolean equals(Object o) {
        if (this == o) return true;
        if (!(o instanceof FluidState other)) return false;
        return this.horizonAmount == other.horizonAmount
            && this.horizonSource == other.horizonSource
            && this.horizonFalling == other.horizonFalling
            && java.util.Objects.equals(this.getType(), other.getType());
    }
    @Override public String toString() {
        if (this.isEmpty()) return "HorizonFluidState(empty)";
        return this.getType() + "[amount=" + this.horizonAmount
            + (this.horizonSource ? ",source" : "") + (this.horizonFalling ? ",falling" : "") + "]";
    }
}
