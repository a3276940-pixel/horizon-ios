package net.minecraft.world.flag;

/** FACADE FeatureFlagSet: the vanilla feature-flag set, always empty (no feature flags enabled). */
public final class FeatureFlagSet {
    public static final FeatureFlagSet EMPTY = new FeatureFlagSet();

    private FeatureFlagSet() {}

    public static FeatureFlagSet of() {
        return EMPTY;
    }

    public static FeatureFlagSet of(FeatureFlag flag) {
        return EMPTY;
    }

    public static FeatureFlagSet of(FeatureFlag flag, FeatureFlag... others) {
        return EMPTY;
    }

    public boolean contains(FeatureFlag flag) {
        return false;
    }

    public boolean isEmpty() {
        return true;
    }

    public boolean isSubsetOf(FeatureFlagSet other) {
        return true;
    }

    public boolean intersects(FeatureFlagSet other) {
        return false;
    }

    public FeatureFlagSet join(FeatureFlagSet other) {
        return EMPTY;
    }

    public FeatureFlagSet subtract(FeatureFlagSet other) {
        return EMPTY;
    }
}
