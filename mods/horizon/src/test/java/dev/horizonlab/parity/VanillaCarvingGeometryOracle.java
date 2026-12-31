package dev.horizonlab.parity;
import com.google.gson.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.function.Function;
import net.minecraft.core.*;
import net.minecraft.util.RandomSource;
import net.minecraft.util.valueproviders.ConstantFloat;
import net.minecraft.world.level.*;
import net.minecraft.world.level.biome.*;
import net.minecraft.world.level.block.*;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.*;
import net.minecraft.world.level.levelgen.*;
import net.minecraft.world.level.levelgen.carver.*;
import net.minecraft.world.level.levelgen.heightproviders.ConstantHeight;

/** Original transport invoking native shared cave/canyon geometry. */
public final class VanillaCarvingGeometryOracle {
    private static double d(JsonElement v){return Double.longBitsToDouble(Long.parseUnsignedLong(v.getAsString(),16));}
    private static float f(JsonElement v){return Float.intBitsToFloat(Integer.parseUnsignedInt(v.getAsString(),16));}
    private static String bits(double v){return Long.toHexString(Double.doubleToLongBits(v));}
    private static final class OutputFailure extends RuntimeException {}
    private static final class ProbeCarver extends WorldCarver<CarverConfiguration> {
        ProbeCarver(){super(CarverConfiguration.CODEC.codec());}
        @Override public boolean carve(CarvingContext context,CarverConfiguration config,ChunkAccess chunk,Function<BlockPos,Holder<Biome>> biome,RandomSource random,Aquifer aquifer,ChunkPos pos,CarvingMask mask){return false;}
        @Override public boolean isStartChunk(CarverConfiguration config,RandomSource random){return false;}
        boolean ellipsoid(CarvingContext context,CarverConfiguration config,ChunkAccess chunk,Function<BlockPos,Holder<Biome>> biome,Aquifer aquifer,double x,double y,double z,double horizontal,double vertical,CarvingMask mask,WorldCarver.CarveSkipChecker skip){
            return this.carveEllipsoid(context,config,chunk,biome,aquifer,x,y,z,horizontal,vertical,mask,skip);
        }
        static boolean reach(ChunkPos pos,double x,double z,int currentStep,int totalSteps,float thickness){return WorldCarver.canReach(pos,x,z,currentStep,totalSteps,thickness);}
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
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();
        Path dir=Path.of(args[1]);
        var plain=Compat1215.plainsOnly();
        var carver=new ProbeCarver();
        var config=new CarverConfiguration(0f,ConstantHeight.of(VerticalAnchor.absolute(0)),ConstantFloat.of(1f),VerticalAnchor.absolute(0),CarverDebugSettings.DEFAULT,HolderSet.empty());
        Aquifer aquifer=new Aquifer(){
            public BlockState computeSubstance(DensityFunction.FunctionContext context,double density){return null;}
            public boolean shouldScheduleFluidUpdate(){return false;}
        };
        try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt"),StandardCharsets.UTF_8))) {
            for(String line:Files.readAllLines(dir.resolve("inputs.txt"))) {
                var input=JsonParser.parseString(line).getAsJsonObject();var cp=input.getAsJsonArray("chunk");var chunkPos=new ChunkPos(cp.get(0).getAsInt(),cp.get(1).getAsInt());
                int min=input.get("min").getAsInt(),max=input.get("max").getAsInt(),height=max-min+1;
                var accessor=LevelHeightAccessor.create(min-1,height+8);
                var zero=DensityFunctions.zero();
                var settings=new NoiseGeneratorSettings(new NoiseSettings(min-1,height+8,1,2),Blocks.STONE.defaultBlockState(),Blocks.WATER.defaultBlockState(),new NoiseRouter(zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero),SurfaceRules.state(Blocks.STONE.defaultBlockState()),List.of(),63,false,false,false,false);
                var biome=Holder.Reference.<Biome>createStandAlone(new HolderOwner<Biome>(){},Biomes.PLAINS);
                var generator=new NoiseBasedChunkGenerator(new FixedBiomeSource(biome),Holder.direct(settings));
                var carvingContext=new CarvingContext(generator,RegistryAccess.EMPTY,accessor,null,null,null);
                ChunkAccess chunk=new ProtoChunk(chunkPos,UpgradeData.EMPTY,accessor,plain,null);
                int[] calls={0},currentFail={-1};
                CarvingMask mask=new CarvingMask(height,min){
                    @Override public void set(int x,int y,int z){
                        out.println("cell "+x+" "+y+" "+z);int previous=calls[0]++;if(previous==currentFail[0])throw new OutputFailure();super.set(x,y,z);
                    }
                };
                for(var value:input.getAsJsonArray("ellipsoids")) {
                    var e=value.getAsJsonObject();var center=e.getAsJsonArray("center");calls[0]=0;currentFail[0]=e.get("fail").getAsInt();
                    int mode=e.get("skip").getAsInt();boolean ok=true;
                    try {carver.ellipsoid(carvingContext,config,chunk,p->null,aquifer,d(center.get(0)),d(center.get(1)),d(center.get(2)),d(e.get("horizontal")),d(e.get("vertical")),mask,(context,x,y,z,by)->{
                        boolean skip=switch(mode){case 0->x*x+y*y+z*z>=1;case 1->y<=-0.7||x*x+y*y+z*z>=1;case 2->Math.floorMod(by,3)==0;default->false;};
                        out.println("skip "+bits(x)+" "+bits(y)+" "+bits(z)+" "+by+" "+skip);return skip;
                    });}catch(OutputFailure error){ok=false;}
                    out.println("ellipsoid "+(ok?"ok":"error")+" "+calls[0]);
                    visitColumns(mask,min,out);
                }
            }
            for(String line:Files.readAllLines(dir.resolve("reach.txt"))) {
                var q=JsonParser.parseString(line).getAsJsonArray();
                out.println("reach "+ProbeCarver.reach(new ChunkPos(q.get(0).getAsInt(),q.get(1).getAsInt()),d(q.get(2)),d(q.get(3)),q.get(4).getAsInt(),q.get(5).getAsInt(),f(q.get(6))));
            }
        }
    }
}
