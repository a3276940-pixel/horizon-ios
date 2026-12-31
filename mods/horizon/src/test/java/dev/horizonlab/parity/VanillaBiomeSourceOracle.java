package dev.horizonlab.parity;
import com.google.gson.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import net.minecraft.core.*;
import net.minecraft.core.registries.*;
import net.minecraft.resources.*;
import net.minecraft.util.KeyDispatchDataCodec;
import net.minecraft.world.level.biome.*;
import net.minecraft.world.level.levelgen.DensityFunction;

/** Original transport calling actual fixed/checkerboard/End biome resolvers. */
public final class VanillaBiomeSourceOracle {
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();
        var ids=new IdMapper<Holder<Biome>>();for(int i=0;i<512;i++)ids.add(Holder.Reference.createStandAlone(new HolderOwner<Biome>(){},ResourceKey.create(Registries.BIOME,ResourceLocation.parse("horizon:biome_"+i))));
        var constructor=TheEndBiomeSource.class.getDeclaredConstructor(Holder.class,Holder.class,Holder.class,Holder.class,Holder.class);constructor.setAccessible(true);
        var end=constructor.newInstance(ids.byId(0),ids.byId(1),ids.byId(2),ids.byId(3),ids.byId(4));
        Path dir=Path.of(args[1]);try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt"),StandardCharsets.UTF_8))) {
            for(var line:Files.readAllLines(dir.resolve("inputs.txt"))) {
                var f=JsonParser.parseString(line).getAsJsonObject();BiomeResolver resolver;Climate.Sampler climate=Climate.empty();
                switch(f.get("kind").getAsString()) {
                    case "fixed" -> resolver=new FixedBiomeSource(ids.byId(7));
                    case "checkerboard" -> {var values=new ArrayList<Holder<Biome>>();for(var v:f.getAsJsonArray("biomes"))values.add(ids.byId(v.getAsInt()));resolver=new CheckerboardColumnBiomeSource(HolderSet.direct(values),f.get("scale").getAsInt());}
                    case "end" -> {
                        float sampleValue=Float.intBitsToFloat(Integer.parseUnsignedInt(f.get("bits").getAsString(),16));
                        boolean fail=f.get("fail").getAsBoolean();
                        DensityFunction function=new DensityFunction.SimpleFunction(){
                            public double compute(DensityFunction.FunctionContext context){
                                out.println("sample "+context.blockX()+" "+context.blockY()+" "+context.blockZ());
                                if(fail)throw new IllegalStateException("synthetic sampler failure");
                                return sampleValue;
                            }
                            @Override public void fillArray(double[] array,DensityFunction.ContextProvider provider){throw new AssertionError("unexpected bulk query");}
                            public double minValue(){return sampleValue;}
                            public double maxValue(){return sampleValue;}
                            public KeyDispatchDataCodec<? extends DensityFunction> codec(){throw new UnsupportedOperationException();}
                        };
                        climate=new Climate.Sampler(function,function,function,function,function,function,List.of());
                        resolver=end;
                    }
                    default -> throw new IllegalArgumentException("invalid source");
                }
                for(var p:f.getAsJsonArray("positions")){var q=p.getAsJsonArray();try{out.println("biome "+ids.getId(resolver.getNoiseBiome(q.get(0).getAsInt(),q.get(1).getAsInt(),q.get(2).getAsInt(),climate)));}catch(ArithmeticException|IllegalStateException error){out.println("error");}}
            }
        }
    }
}
