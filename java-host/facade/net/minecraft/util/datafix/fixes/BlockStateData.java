package net.minecraft.util.datafix.fixes;

import com.mojang.serialization.Dynamic;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.NbtOps;

/**
 * FACADE BlockStateData: the vanilla datafixer flattening registry. Vanilla's static initializer feeds every
 * flattening entry through register(int, Dynamic, Dynamic...), where Litematica's MixinBlockStateFlattening
 * captures them for its schematic conversion maps (computeMaps needs at least one entry). Only the small
 * registry surface the mods touch is kept here.
 */
public class BlockStateData {
    static {
        CompoundTag air = new CompoundTag();
        air.putString("Name", "minecraft:air");
        register(0, new Dynamic<>(NbtOps.INSTANCE, air), new Dynamic<?>[0]);
    }

    @SuppressWarnings("unchecked")
    private static void register(int id, Dynamic<?> dynamic, Dynamic<?>... oldStates) {
        // Litematica's MixinBlockStateFlattening injects here. Vanilla fills its flattening map; the facade
        // has no datafixer, so nothing else to do.
    }

    public static Dynamic<?> upgradeBlockStateTag(Dynamic<?> dynamic) {
        return dynamic;
    }

    public static String upgradeBlock(String name) {
        return name;
    }

    public static String upgradeBlock(int id) {
        return "minecraft:air";
    }
}
