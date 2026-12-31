package dev.horizonlab.parity;
import com.google.gson.*;
import com.mojang.serialization.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.lang.reflect.*;
import java.util.*;
import net.minecraft.core.*;
import net.minecraft.core.registries.*;
import net.minecraft.resources.*;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.block.*;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.levelgen.*;
import net.minecraft.world.level.levelgen.synth.*;

/** Original transport for the material system's bands and surface queries. */
public final class VanillaMaterialSurfaceOracle {
    private static final String[] COLORS={"terracotta","orange_terracotta","yellow_terracotta","brown_terracotta","red_terracotta","white_terracotta","light_gray_terracotta"};
    private static MappedRegistry<NormalNoise.NoiseParameters> noises;
    private static int label(BlockState state) {
        String name=BuiltInRegistries.BLOCK.getKey(state.getBlock()).toString();
        for(int i=0;i<COLORS.length;i++)if(name.equals("minecraft:"+COLORS[i]))return i;
        throw new AssertionError("unknown band state "+name);
    }
    private static String bits(double value) {return Long.toUnsignedString(Double.doubleToLongBits(value),16);}
    @FunctionalInterface interface NoiseValue {double get(double x,double y,double z);}
    private static final class FakePerlin extends PerlinNoise {
        final NoiseValue value;
        FakePerlin(NoiseValue value){super(new XoroshiroRandomSource(0),com.mojang.datafixers.util.Pair.of(0,new it.unimi.dsi.fastutil.doubles.DoubleArrayList(new double[]{0.0})),true);this.value=value;}
        @Override public double getValue(double x,double y,double z){return this.value.get(x,y,z);}
    }
    private static NormalNoise fakeNoise(NoiseValue value) {
        var noise=NormalNoise.create(new XoroshiroRandomSource(0),new NormalNoise.NoiseParameters(0,new it.unimi.dsi.fastutil.doubles.DoubleArrayList(new double[]{0.0})));
        try {
            var first=NormalNoise.class.getDeclaredField("first");first.setAccessible(true);first.set(noise,new FakePerlin(value));
            var second=NormalNoise.class.getDeclaredField("second");second.setAccessible(true);second.set(noise,new FakePerlin((x,y,z)->0.0));
            var factor=NormalNoise.class.getDeclaredField("valueFactor");factor.setAccessible(true);factor.setDouble(noise,1.0);
        } catch(ReflectiveOperationException error){throw new IllegalStateException(error);}
        return noise;
    }
    private static void setField(Field field,Object target,Object value) throws Exception {
        field.setAccessible(true);field.set(target,value);
    }
    private static void fixture(JsonObject f,PrintWriter out) throws Exception {
        long seed=f.get("seed").getAsLong();boolean legacy=f.get("legacy").getAsBoolean();
        RandomSource direct=legacy?new LegacyRandomSource(seed):new XoroshiroRandomSource(seed);
        if(f.get("child").getAsBoolean())direct=direct.forkPositional().fromHashOf(ResourceLocation.parse("minecraft:clay_bands"));
        direct.consumeCount(f.get("consume").getAsInt());
        var generate=SurfaceSystem.class.getDeclaredMethod("generateBands",RandomSource.class);generate.setAccessible(true);
        var bands=(BlockState[])generate.invoke(null,direct);out.println("bands "+bands.length);
        for(var band:bands)out.println(label(band));
        out.println("next "+direct.nextLong()+" "+direct.nextInt());
        var zero=DensityFunctions.zero();
        var settings=new NoiseGeneratorSettings(new NoiseSettings(-64,384,1,2),Blocks.STONE.defaultBlockState(),Blocks.WATER.defaultBlockState(),new NoiseRouter(zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero),SurfaceRules.state(Blocks.STONE.defaultBlockState()),List.of(),63,false,false,false,legacy);
        var random=RandomState.create(settings,noises,seed);
        var system=random.surfaceSystem();
        var bandsField=SurfaceSystem.class.getDeclaredField("clayBands");bandsField.setAccessible(true);
        out.println("system bands");for(var band:(BlockState[])bandsField.get(system))out.println(label(band));
        String[] names={"clayBandsOffsetNoise","surfaceNoise","surfaceSecondaryNoise"};
        for(int field=0;field<names.length;field++) {
            if(f.getAsJsonArray("overrides").get(field).isJsonNull())continue;
            float value=Float.intBitsToFloat(Integer.parseUnsignedInt(f.getAsJsonArray("overrides").get(field).getAsString(),16));
            var target=SurfaceSystem.class.getDeclaredField(names[field]);
            setField(target,system,fakeNoise((x,y,z)->{if(y!=0)throw new AssertionError("unexpected noise Y");return value;}));
        }
        var bandMethod=SurfaceSystem.class.getDeclaredMethod("getBand",int.class,int.class,int.class);bandMethod.setAccessible(true);
        var depthMethod=SurfaceSystem.class.getDeclaredMethod("getSurfaceDepth",int.class,int.class);depthMethod.setAccessible(true);
        var secondaryMethod=SurfaceSystem.class.getDeclaredMethod("getSurfaceSecondary",int.class,int.class);secondaryMethod.setAccessible(true);
        for(var e:f.getAsJsonArray("points")) {
            var p=e.getAsJsonArray();int x=p.get(0).getAsInt(),y=p.get(1).getAsInt(),z=p.get(2).getAsInt();
            try {out.println("band "+label((BlockState)bandMethod.invoke(system,x,y,z)));}
            catch(java.lang.reflect.InvocationTargetException ex) {if(!(ex.getCause() instanceof ArrayIndexOutOfBoundsException))throw ex;out.println("band error");}
            out.println("depth "+depthMethod.invoke(system,x,z));
            out.println("secondary "+bits((Double)secondaryMethod.invoke(system,x,z)));
        }
    }
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();
        Path dir=Path.of(args[1]);noises=new MappedRegistry<>(Registries.NOISE,Lifecycle.stable());
        var definitions=JsonParser.parseString(Files.readString(dir.resolve("noises.json"))).getAsJsonObject();
        for(var e:definitions.entrySet())noises.register(ResourceKey.create(Registries.NOISE,ResourceLocation.parse(e.getKey())),NormalNoise.NoiseParameters.DIRECT_CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(e.getValue().getAsString())).getOrThrow(),RegistrationInfo.BUILT_IN);
        noises.freeze();
        try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt"),StandardCharsets.UTF_8))) {
            for(String line:Files.readAllLines(dir.resolve("inputs.txt")))fixture(JsonParser.parseString(line).getAsJsonObject(),out);
        }
    }
}
