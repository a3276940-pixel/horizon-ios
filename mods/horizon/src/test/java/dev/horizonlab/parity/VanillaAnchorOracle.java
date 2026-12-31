package dev.horizonlab.parity;
import com.google.gson.*;
import com.mojang.serialization.JsonOps;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import net.minecraft.core.*;
import net.minecraft.world.level.*;
import net.minecraft.world.level.biome.*;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.levelgen.*;

/** Original transport for vertical anchor codecs and generation contexts. */
public final class VanillaAnchorOracle {
    private static WorldGenerationContext context(JsonObject f) {
        var v=f.getAsJsonArray("context");int min=v.get(0).getAsInt(),height=v.get(1).getAsInt(),sea=v.get(2).getAsInt();
        if(f.has("generator")) {
            var g=f.getAsJsonArray("generator");
            var zero=net.minecraft.world.level.levelgen.DensityFunctions.zero();
            var settings=new NoiseGeneratorSettings(new NoiseSettings(g.get(0).getAsInt(),g.get(1).getAsInt(),1,2),Blocks.STONE.defaultBlockState(),Blocks.WATER.defaultBlockState(),new NoiseRouter(zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero),SurfaceRules.state(Blocks.STONE.defaultBlockState()),List.of(),g.get(2).getAsInt(),false,false,false,false);
            var biome=Holder.Reference.createStandAlone(new HolderOwner<Biome>(){},Biomes.PLAINS);
            var generator=new NoiseBasedChunkGenerator(new FixedBiomeSource(biome),Holder.direct(settings));
            return new WorldGenerationContext(generator,LevelHeightAccessor.create(min,height));
        }
        // 1.21.5's WorldGenerationContext has no LevelAccessor factory; the generator
        // constructor reproduces the same combined bounds and sea level.
        var zero=net.minecraft.world.level.levelgen.DensityFunctions.zero();
        var settings=new NoiseGeneratorSettings(new NoiseSettings(min,height,1,2),Blocks.STONE.defaultBlockState(),Blocks.WATER.defaultBlockState(),new NoiseRouter(zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero),SurfaceRules.state(Blocks.STONE.defaultBlockState()),List.of(),sea,false,false,false,false);
        var biome=Holder.Reference.createStandAlone(new HolderOwner<Biome>(){},Biomes.PLAINS);
        var generator=new NoiseBasedChunkGenerator(new FixedBiomeSource(biome),Holder.direct(settings));
        return new WorldGenerationContext(generator,LevelHeightAccessor.create(min,height));
    }
    private static void anchor(VerticalAnchor anchor,WorldGenerationContext context,PrintWriter out) {
        var encoded=VerticalAnchor.CODEC.encodeStart(JsonOps.INSTANCE,anchor).result();
        out.println("anchor "+anchor.resolveY(context)+" "+encoded.map(Object::toString).orElse("error"));
    }
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();
        Path dir=Path.of(args[1]);
        try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt"),StandardCharsets.UTF_8))) {
            for(String line:Files.readAllLines(dir.resolve("inputs.txt"))) {
                var f=JsonParser.parseString(line).getAsJsonObject();var context=context(f);
                var v=f.getAsJsonArray("context");
                int sea=f.has("generator")?f.getAsJsonArray("generator").get(2).getAsInt():v.get(2).getAsInt();
                out.println("context "+context.getMinGenY()+" "+context.getGenDepth()+" "+sea);
                anchor(VerticalAnchor.bottom(),context,out);anchor(VerticalAnchor.top(),context,out);
                for(var e:f.getAsJsonArray("values")) {
                    int value=e.getAsInt();
                    for(var a:List.of(VerticalAnchor.absolute(value),VerticalAnchor.aboveBottom(value),VerticalAnchor.belowTop(value)))anchor(a,context,out);
                }
                for(var e:f.getAsJsonArray("json")) {
                    var result=VerticalAnchor.CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(e.getAsString())).result();
                    if(result.isPresent())anchor(result.get(),context,out);else out.println("error");
                }
            }
        }
    }
}
