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
import net.minecraft.world.level.*;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.BlockColumn;
import net.minecraft.world.level.levelgen.*;
import net.minecraft.world.level.levelgen.synth.*;

/** Original transport invoking the actual private column extension methods. */
public final class VanillaMaterialExtensionOracle {
    private static final String[] NAMES={"badlands_surface","badlands_pillar","badlands_pillar_roof","iceberg_surface","iceberg_pillar","iceberg_pillar_roof"};
    private static final String[] FIELDS={"badlandsSurfaceNoise","badlandsPillarNoise","badlandsPillarRoofNoise","icebergSurfaceNoise","icebergPillarNoise","icebergPillarRoofNoise"};
    private static MappedRegistry<NormalNoise.NoiseParameters> noises;
    private static JsonObject biomes;
    private static BlockState[] states;
    private static Method badlands,frozen,climate,make;
    private static final Object UNSAFE;
    private static final Method PUT_OBJECT,OBJECT_FIELD_OFFSET;
    static {
        try {
            var unsafeClass=Class.forName("sun.misc.Unsafe");
            var theUnsafe=unsafeClass.getDeclaredField("theUnsafe");theUnsafe.setAccessible(true);UNSAFE=theUnsafe.get(null);
            PUT_OBJECT=unsafeClass.getMethod("putObject",Object.class,long.class,Object.class);
            OBJECT_FIELD_OFFSET=unsafeClass.getMethod("objectFieldOffset",Field.class);
        } catch(ReflectiveOperationException e){throw new ExceptionInInitializerError(e);}
    }
    private static void setField(Field field,Object target,Object value) throws Exception {
        try {field.setAccessible(true);field.set(target,value);}
        catch(ReflectiveOperationException|RuntimeException error) {
            long offset=(Long)OBJECT_FIELD_OFFSET.invoke(UNSAFE,field);PUT_OBJECT.invoke(UNSAFE,target,offset,value);
        }
    }
    private static int label(BlockState state){for(int i=0;i<states.length;i++)if(states[i]==state)return i;throw new AssertionError("unexpected state "+state);}
    @FunctionalInterface interface NoiseValue {double get(double x,double y,double z);}
    private static final class FakePerlin extends PerlinNoise {
        final NoiseValue value;
        FakePerlin(NoiseValue value){super(new XoroshiroRandomSource(0),com.mojang.datafixers.util.Pair.of(0,new it.unimi.dsi.fastutil.doubles.DoubleArrayList(new double[]{0.0})),true);this.value=value;}
        @Override public double getValue(double x,double y,double z){return this.value.get(x,y,z);}
    }
    private static NormalNoise fakeNoise(NoiseValue value) {
        var noise=NormalNoise.create(new XoroshiroRandomSource(0),new NormalNoise.NoiseParameters(0,new it.unimi.dsi.fastutil.doubles.DoubleArrayList(new double[]{0.0})));
        try {
            var first=NormalNoise.class.getDeclaredField("first");setField(first,noise,new FakePerlin(value));
            var second=NormalNoise.class.getDeclaredField("second");setField(second,noise,new FakePerlin((x,y,z)->0.0));
            var factor=NormalNoise.class.getDeclaredField("valueFactor");factor.setAccessible(true);factor.setDouble(noise,1.0);
        } catch(Exception e){throw new IllegalStateException(e);}
        return noise;
    }
    private static void fixture(JsonObject f,PrintWriter out) throws Exception {
        var zero=DensityFunctions.zero();
        var settings=new NoiseGeneratorSettings(new NoiseSettings(-64,384,1,2),states[f.get("default").getAsInt()],net.minecraft.world.level.block.Blocks.WATER.defaultBlockState(),new NoiseRouter(zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero),SurfaceRules.state(net.minecraft.world.level.block.Blocks.STONE.defaultBlockState()),List.of(),f.get("sea").getAsInt(),false,false,false,f.get("legacy").getAsBoolean());
        var system=RandomState.create(settings,noises,f.get("seed").getAsLong()).surfaceSystem();
        for(int i=0;i<6;i++) {
            var field=SurfaceSystem.class.getDeclaredField(FIELDS[i]);field.setAccessible(true);var real=(NormalNoise)field.get(system);final int index=i;
            setField(field,system,fakeNoise((x,y,z)->{
                out.println("noise "+NAMES[index]+" "+Long.toUnsignedString(Double.doubleToLongBits(x),16)+" "+Long.toUnsignedString(Double.doubleToLongBits(y),16)+" "+Long.toUnsignedString(Double.doubleToLongBits(z),16));
                return f.has("noise_bits")?Float.intBitsToFloat(Integer.parseUnsignedInt(f.getAsJsonArray("noise_bits").get(index).getAsString(),16)):real.getValue(x,y,z);
            }));
        }
        var climateInput=new JsonObject();climateInput.add("json",biomes.get(f.get("biome").getAsString()));var biome=(Biome)make.invoke(null,climate.invoke(null,climateInput));
        int min=f.get("min").getAsInt();var values=new BlockState[f.getAsJsonArray("initial").size()];for(int i=0;i<values.length;i++)values[i]=states[f.getAsJsonArray("initial").get(i).getAsInt()];
        int[] remaining={0};
        BlockColumn column=new BlockColumn(){
            public BlockState getBlock(int y){if(remaining[0]==0){out.println("read error "+y);throw new IllegalStateException("fixture read limit");}remaining[0]--;long i=(long)y-min;var state=i>=0 && i<values.length?values[(int)i]:states[2];out.println("read "+y+" "+label(state));return state;}
            public void setBlock(int y,BlockState state){out.println("write "+y+" "+label(state));long i=(long)y-min;if(i>=0 && i<values.length)values[(int)i]=state;}
        };
        for(var value:f.getAsJsonArray("ops")) {
            var op=value.getAsJsonArray();remaining[0]=f.get("limit").getAsInt();int x=op.get(1).getAsInt(),z=op.get(2).getAsInt(),surface=op.get(3).getAsInt(),minimum=op.get(4).getAsInt();
            try{if(op.get(0).getAsString().equals("badlands"))badlands.invoke(system,column,x,z,surface,LevelHeightAccessor.create(minimum,values.length));else frozen.invoke(system,minimum,biome,column,new BlockPos.MutableBlockPos(),x,z,surface);out.println("result ok");}
            catch(InvocationTargetException error){if(!(error.getCause() instanceof RuntimeException))throw error;out.println("result error");}
            out.print("column");for(var state:values)out.print(" "+label(state));out.println();
        }
    }
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();Path dir=Path.of(args[1]);
        String[] descriptors={"{\"Name\":\"minecraft:air\"}","{\"Name\":\"minecraft:cave_air\"}","{\"Name\":\"minecraft:void_air\"}","{\"Name\":\"minecraft:stone\"}","{\"Name\":\"minecraft:water\"}","{\"Name\":\"minecraft:water\",\"Properties\":{\"level\":\"5\"}}","{\"Name\":\"minecraft:snow_block\"}","{\"Name\":\"minecraft:packed_ice\"}","{\"Name\":\"minecraft:oak_log\"}","{\"Name\":\"minecraft:oak_log\",\"Properties\":{\"axis\":\"x\"}}","{\"Name\":\"minecraft:oak_stairs\",\"Properties\":{\"waterlogged\":\"true\"}}","{\"Name\":\"minecraft:dirt\"}","{\"Name\":\"minecraft:lava\"}"};
        states=Arrays.stream(descriptors).map(text->BlockState.CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(text)).getOrThrow()).toArray(BlockState[]::new);
        noises=new MappedRegistry<>(Registries.NOISE,Lifecycle.stable());var definitions=JsonParser.parseString(Files.readString(dir.resolve("noises.json"))).getAsJsonObject();
        for(var e:definitions.entrySet())noises.register(ResourceKey.create(Registries.NOISE,ResourceLocation.parse(e.getKey())),NormalNoise.NoiseParameters.DIRECT_CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(e.getValue().getAsString())).getOrThrow(),RegistrationInfo.BUILT_IN);noises.freeze();
        biomes=JsonParser.parseString(Files.readString(dir.resolve("biomes.json"))).getAsJsonObject();
        badlands=SurfaceSystem.class.getDeclaredMethod("erodedBadlandsExtension",BlockColumn.class,int.class,int.class,int.class,LevelHeightAccessor.class);badlands.setAccessible(true);
        frozen=SurfaceSystem.class.getDeclaredMethod("frozenOceanExtension",int.class,Biome.class,BlockColumn.class,BlockPos.MutableBlockPos.class,int.class,int.class,int.class);frozen.setAccessible(true);
        climate=VanillaBiomeTemperatureOracle.class.getDeclaredMethod("climate",JsonObject.class);climate.setAccessible(true);make=VanillaBiomeTemperatureOracle.class.getDeclaredMethod("make",Object.class);make.setAccessible(true);
        try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt"),StandardCharsets.UTF_8))){for(var line:Files.readAllLines(dir.resolve("inputs.txt")))fixture(JsonParser.parseString(line).getAsJsonObject(),out);}
    }
}
