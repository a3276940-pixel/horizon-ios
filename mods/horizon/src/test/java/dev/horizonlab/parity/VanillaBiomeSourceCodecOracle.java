package dev.horizonlab.parity;
import com.google.gson.*;
import com.mojang.serialization.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import net.minecraft.core.*;
import net.minecraft.core.registries.*;
import net.minecraft.resources.*;
import net.minecraft.world.level.biome.*;

/** Original transport using BiomeSource.CODEC and decoded vanilla resolvers. */
public final class VanillaBiomeSourceCodecOracle {
    private static JsonElement normalized(JsonElement value) {
        if(value.isJsonArray()){var a=new JsonArray();for(var v:value.getAsJsonArray())a.add(normalized(v));return a;}
        if(value.isJsonObject()){var a=new JsonObject();for(var key:new TreeSet<>(value.getAsJsonObject().keySet()))a.add(key,normalized(value.getAsJsonObject().get(key)));return a;}
        if(value.isJsonPrimitive()&&value.getAsJsonPrimitive().isNumber()){var a=new JsonObject();a.addProperty("float64_bits",String.format("%016x",Double.doubleToRawLongBits(Double.parseDouble(value.toString()))));return a;}
        return value;
    }
    @SuppressWarnings("unchecked")
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();Path dir=Path.of(args[1]);
        var load=VanillaMaterialConditionOracle.class.getDeclaredMethod("loadBiomes",Path.class);load.setAccessible(true);load.invoke(null,dir);
        var field=VanillaMaterialConditionOracle.class.getDeclaredField("biomes");field.setAccessible(true);var biomes=(MappedRegistry<Biome>)field.get(null);
        var presets=new MappedRegistry<MultiNoiseBiomeSourceParameterList>(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST,Lifecycle.stable());
        for(var preset:List.of(MultiNoiseBiomeSourceParameterList.Preset.OVERWORLD,MultiNoiseBiomeSourceParameterList.Preset.NETHER))presets.register(ResourceKey.create(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST,preset.id()),new MultiNoiseBiomeSourceParameterList(preset,biomes),RegistrationInfo.BUILT_IN);presets.freeze();
        var ops=RegistryOps.create(JsonOps.INSTANCE,new RegistryOps.RegistryInfoLookup(){@SuppressWarnings("unchecked") public <T> Optional<RegistryOps.RegistryInfo<T>> lookup(ResourceKey<? extends Registry<? extends T>> key){
            Registry<?> registry=key.equals(Registries.BIOME)?biomes:key.equals(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST)?presets:null;
            return registry==null?Optional.empty():Optional.of(RegistryOps.RegistryInfo.fromRegistryLookup((HolderLookup.RegistryLookup<T>)(Object)registry));}});
        var positions=JsonParser.parseString(Files.readString(dir.resolve("positions.json"))).getAsJsonArray();
        var zero=net.minecraft.world.level.levelgen.DensityFunctions.zero();
        var climate=new Climate.Sampler(zero,zero,zero,zero,zero,zero,List.of());
        try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt"),StandardCharsets.UTF_8))) {
            for(var json:Files.readAllLines(dir.resolve("inputs.txt"))) {
                Optional<BiomeSource> decoded;
                try { decoded=BiomeSource.CODEC.parse(ops,JsonParser.parseString(json)).result(); }catch(IllegalArgumentException|IllegalStateException error){decoded=Optional.empty();}
                if(decoded.isEmpty()){out.println("codec error");continue;}
                var source=decoded.get();out.println("codec "+normalized(BiomeSource.CODEC.encodeStart(ops,source).getOrThrow()));
                var names=new TreeSet<String>();for(var biome:source.possibleBiomes())names.add(biome.unwrapKey().orElseThrow().location().toString());out.println("possible "+new Gson().toJson(names));
                for(var p:positions){var q=p.getAsJsonArray();try{out.println("biome "+source.getNoiseBiome(q.get(0).getAsInt(),q.get(1).getAsInt(),q.get(2).getAsInt(),climate).unwrapKey().orElseThrow().location());}catch(ArithmeticException|IllegalStateException error){out.println("biome error");}}
            }
        }
    }
}
