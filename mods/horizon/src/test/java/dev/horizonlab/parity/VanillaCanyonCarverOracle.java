package dev.horizonlab.parity;
import com.google.gson.*;
import com.mojang.serialization.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.function.Function;
import net.minecraft.core.*;
import net.minecraft.core.registries.*;
import net.minecraft.resources.*;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.*;
import net.minecraft.world.level.biome.*;
import net.minecraft.world.level.block.*;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.*;
import net.minecraft.world.level.levelgen.*;
import net.minecraft.world.level.levelgen.carver.*;

/** Original transport calling actual decoded canyon carvers and tracing mask writes. */
public final class VanillaCanyonCarverOracle {
    private static final class OutputFailure extends RuntimeException {}
    private static final class ProbeMask extends CarvingMask {
        final PrintWriter out;final int fail;int calls;
        ProbeMask(int range,int minY,PrintWriter out,int fail){super(range,minY);this.out=out;this.fail=fail;}
        @Override public void set(int x,int y,int z){
            out.println("cell "+x+" "+y+" "+z);int previous=calls++;if(previous==fail)throw new OutputFailure();super.set(x,y,z);
        }
    }
    private static RegistryOps<JsonElement> registryOps() {
        var blocks=BuiltInRegistries.BLOCK;
        HolderGetter<Block> getter=new HolderGetter<Block>(){
            public Optional<Holder.Reference<Block>> get(ResourceKey<Block> key){return blocks.get(key);}
            @SuppressWarnings("deprecation")
            public Optional<HolderSet.Named<Block>> get(TagKey<Block> tag){return blocks.get(tag).or(()->Optional.of(HolderSet.emptyNamed(blocks,tag)));}
        };
        return RegistryOps.create(JsonOps.INSTANCE,new RegistryOps.RegistryInfoLookup(){
            @SuppressWarnings("unchecked")
            public <T> Optional<RegistryOps.RegistryInfo<T>> lookup(ResourceKey<? extends Registry<? extends T>> key){
                if(key.equals(Registries.BLOCK))return Optional.of(new RegistryOps.RegistryInfo<T>((HolderOwner<T>)(Object)blocks,(HolderGetter<T>)(Object)getter,Lifecycle.stable()));
                return Optional.empty();
            }
        });
    }
    private static CarvingContext carvingContext(WorldGenerationContext context) {
        int min=context.getMinGenY(),depth=context.getGenDepth();
        var zero=DensityFunctions.zero();
        var settings=new NoiseGeneratorSettings(new NoiseSettings(min,depth,1,2),Blocks.STONE.defaultBlockState(),Blocks.WATER.defaultBlockState(),new NoiseRouter(zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero),SurfaceRules.state(Blocks.STONE.defaultBlockState()),List.of(),63,false,false,false,false);
        var biome=Holder.Reference.<Biome>createStandAlone(new HolderOwner<Biome>(){},Biomes.PLAINS);
        var generator=new NoiseBasedChunkGenerator(new FixedBiomeSource(biome),Holder.direct(settings));
        return new CarvingContext(generator,RegistryAccess.EMPTY,LevelHeightAccessor.create(min,depth),null,null,null);
    }
    private static void visitColumns(CarvingMask mask,int minY,PrintWriter out) {
        long[] words=mask.toArray();int[] low=new int[256],high=new int[256];boolean[] open=new boolean[256];var runs=new ArrayList<int[]>();
        for(int w=0;w<words.length;w++) {
            long word=words[w];
            while(word!=0) {
                int bit=Long.numberOfTrailingZeros(word);int index=(w<<6)+bit;
                int col=index&255;int y=(index>>8)+minY;
                if(open[col]&&(long)high[col]+1==y) high[col]=y;
                else {
                    if(open[col]) runs.add(new int[]{(col&15)*16+(col>>4),low[col],high[col]});
                    open[col]=true;low[col]=y;high[col]=y;
                }
                word&=word-1;
            }
        }
        for(int col=0;col<256;col++) if(open[col]) runs.add(new int[]{(col&15)*16+(col>>4),low[col],high[col]});
        runs.sort((a,b)->{int c=Integer.compare(a[0],b[0]);return c!=0?c:Integer.compare(a[1],b[1]);});
        for(var r:runs) out.println("column "+(r[0]/16)+" "+(r[0]%16)+" "+r[1]+" "+r[2]);
    }
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();Path dir=Path.of(args[1]);
        var contextMethod=VanillaAnchorOracle.class.getDeclaredMethod("context",JsonObject.class);contextMethod.setAccessible(true);
        var ops=registryOps();var biomeRegistry=Compat1215.plainsOnly();Holder<Biome> plains=biomeRegistry.getOrThrow(Biomes.PLAINS);
        Aquifer aquifer=new Aquifer(){
            public BlockState computeSubstance(DensityFunction.FunctionContext context,double density){return null;}
            public boolean shouldScheduleFluidUpdate(){return false;}
        };
        try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt"),StandardCharsets.UTF_8))) {
            for(var line:Files.readAllLines(dir.resolve("inputs.txt"))) {
                var f=JsonParser.parseString(line).getAsJsonObject();long seed=f.get("seed").getAsLong();
                var context=(WorldGenerationContext)contextMethod.invoke(null,f);
                RandomSource random=f.get("legacy").getAsBoolean()?new LegacyRandomSource(seed):new XoroshiroRandomSource(seed);
                var decoded=ConfiguredWorldCarver.DIRECT_CODEC.parse(ops,JsonParser.parseString(f.get("definition").getAsString()));
                if(decoded.result().isEmpty())out.println("decode error");else {
                    var carver=decoded.result().get();out.println("decode ok");
                    int minY=context.getMinGenY()+1,depth=context.getGenDepth();
                    var mask=new ProbeMask(depth-8,minY,out,f.get("fail").getAsInt());
                    var target=new ChunkPos(f.getAsJsonArray("target").get(0).getAsInt(),f.getAsJsonArray("target").get(1).getAsInt());
                    var origin=new ChunkPos(f.getAsJsonArray("origin").get(0).getAsInt(),f.getAsJsonArray("origin").get(1).getAsInt());
                    var carvingContext=carvingContext(context);
                    ChunkAccess chunk=new ProtoChunk(target,UpgradeData.EMPTY,LevelHeightAccessor.create(context.getMinGenY(),context.getGenDepth()),biomeRegistry,null);
                    for(int repeat=0;repeat<f.get("repeats").getAsInt();repeat++) {
                        out.println("start "+carver.isStartChunk(random));mask.calls=0;
                        try{out.println("carve "+carver.carve(carvingContext,chunk,p->plains,random,aquifer,origin,mask)+" "+mask.calls);}catch(OutputFailure|IllegalArgumentException error){out.println("carve error "+mask.calls);}
                        visitColumns(mask,minY,out);out.println("next "+random.nextLong());
                    }
                }
                out.println("tail "+random.nextLong());
            }
        }
    }
}
