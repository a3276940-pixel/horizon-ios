package dev.horizonlab.parity;
import com.google.gson.*;
import com.mojang.serialization.JsonOps;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import net.minecraft.core.*;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.WorldGenLevel;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.levelgen.*;
import net.minecraft.world.level.levelgen.feature.ConfiguredFeature;
import net.minecraft.world.level.levelgen.feature.Feature;
import net.minecraft.world.level.levelgen.feature.FeaturePlaceContext;
import net.minecraft.world.level.levelgen.feature.configurations.NoneFeatureConfiguration;
import net.minecraft.world.level.levelgen.placement.*;

/** Actual FeaturePlacer executing native modifiers and an observable feature sink. */
public final class VanillaFeaturePlacementOracle {
    private static final class Stop extends RuntimeException {}
    /** 1.21.5 has no FeaturePlacer; 26.3's placer (with reusable buffers) over 1.21.5 placement APIs. */
    private static final class FeaturePlacer {
        final WorldGenLevel level;final net.minecraft.world.level.chunk.ChunkGenerator generator;
        final List<BlockPos> positions=new ArrayList<>();final List<Integer> modifierIndices=new ArrayList<>();final List<BlockPos> modifiedPositions=new ArrayList<>();
        FeaturePlacer(WorldGenLevel level,net.minecraft.world.level.chunk.ChunkGenerator generator){this.level=level;this.generator=generator;}
        boolean place(PlacedFeature placedFeature,RandomSource random,BlockPos origin){return place(placedFeature,random,origin,false);}
        boolean placeWithBiomeCheck(PlacedFeature placedFeature,RandomSource random,BlockPos origin){return place(placedFeature,random,origin,true);}
        @SuppressWarnings({"unchecked","rawtypes"})
        private boolean place(PlacedFeature placedFeature,RandomSource random,BlockPos origin,boolean biomeCheck){
            var topFeature=biomeCheck?Optional.of(placedFeature):Optional.<PlacedFeature>empty();
            var context=new PlacementContext(level,generator,topFeature);
            ConfiguredFeature rawFeature=placedFeature.feature().value();
            Feature feature=rawFeature.feature();
            List<PlacementModifier> placement=placedFeature.placement();
            if(placement.isEmpty())return feature.place(new FeaturePlaceContext(Optional.empty(),level,generator,random,origin,rawFeature.config()));
            boolean placedAny=false;
            positions.add(origin);modifierIndices.add(0);
            for(;!positions.isEmpty();modifiedPositions.clear()){
                BlockPos pos=positions.remove(positions.size()-1);
                int modifierIndex=modifierIndices.remove(modifierIndices.size()-1);
                PlacementModifier modifier=placement.get(modifierIndex);
                modifier.getPositions(context,random,pos).forEach(modifiedPositions::add);
                int nextModifierIndex=modifierIndex+1;
                if(nextModifierIndex<placement.size()){
                    for(int i=modifiedPositions.size()-1;i>=0;i--){positions.add(modifiedPositions.get(i));modifierIndices.add(nextModifierIndex);}
                } else {
                    for(BlockPos nextPos:modifiedPositions)placedAny|=feature.place(new FeaturePlaceContext(Optional.empty(),level,generator,random,nextPos,rawFeature.config()));
                }
            }
            return placedAny;
        }
    }
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();Path dir=Path.of(args[1]);
        var contextMethod=VanillaPlacementOracle.class.getDeclaredMethod("context",JsonObject.class,PrintWriter.class);contextMethod.setAccessible(true);
        try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt"),StandardCharsets.UTF_8))) {
            for(var line:Files.readAllLines(dir.resolve("inputs.txt"))) {
                var f=JsonParser.parseString(line).getAsJsonObject();var context=(PlacementContext)contextMethod.invoke(null,f,out);long seed=f.get("seed").getAsLong();
                RandomSource random=f.get("legacy").getAsBoolean()?new LegacyRandomSource(seed):new XoroshiroRandomSource(seed);
                var modifiers=new ArrayList<PlacementModifier>();boolean valid=true;
                for(var json:f.getAsJsonArray("modifiers")) {
                    try {var decoded=PlacementModifier.CODEC.parse(JsonOps.INSTANCE,json).result();if(decoded.isPresent())modifiers.add(decoded.get());else valid=false;}
                    catch(IllegalArgumentException error){valid=false;}
                }
                if(!valid)out.println("decode error");else {
                    out.println("decode ok");int[] count={0};int fail=f.get("fail").getAsInt();boolean draw=f.get("draw").getAsBoolean();int mode=f.get("result").getAsInt();
                    var feature=new Feature<NoneFeatureConfiguration>(NoneFeatureConfiguration.CODEC) {
                        @Override public boolean place(FeaturePlaceContext<NoneFeatureConfiguration> context) {
                            BlockPos p=context.origin();RandomSource rng=context.random();
                            if(count[0]++==fail)throw new Stop();
                            out.println("feature "+p.getX()+" "+p.getY()+" "+p.getZ());
                            long value=p.getX()+p.getY()+p.getZ();if(draw){value=rng.nextLong();out.println("consumer "+value);}
                            boolean result=mode==1||(mode==2&&(value&1)==0);out.println("result "+result);return result;
                        }
                    };
                    ConfiguredFeature<?, ?> configured=new ConfiguredFeature<>(feature,NoneFeatureConfiguration.INSTANCE);
                    var placed=new PlacedFeature(Holder.direct(configured),modifiers);var placer=new FeaturePlacer(context.getLevel(),context.generator());
                    for(var value:f.getAsJsonArray("positions")) {
                        var p=value.getAsJsonArray();var position=new BlockPos(p.get(0).getAsInt(),p.get(1).getAsInt(),p.get(2).getAsInt());count[0]=0;
                        try {out.println("place "+placer.place(placed,random,position));}catch(Stop|IllegalArgumentException error){out.println("place error");}
                        out.println("next "+random.nextLong());
                    }
                }
                out.println("tail "+random.nextLong());
            }
        }
    }
}
