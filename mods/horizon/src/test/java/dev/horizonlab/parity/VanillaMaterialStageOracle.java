package dev.horizonlab.parity;
import com.google.gson.*;
import com.mojang.serialization.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.lang.reflect.*;
import java.util.*;
import net.minecraft.core.*;
import net.minecraft.core.BlockPos.MutableBlockPos;
import net.minecraft.core.registries.*;
import net.minecraft.resources.*;
import net.minecraft.world.level.*;
import net.minecraft.world.level.biome.*;
import net.minecraft.world.level.block.*;
import net.minecraft.world.level.block.state.*;
import net.minecraft.world.level.block.state.properties.IntegerProperty;
import net.minecraft.world.level.chunk.*;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.levelgen.*;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.carver.CarverConfiguration;
import net.minecraft.world.level.levelgen.carver.CarvingContext;
import net.minecraft.world.level.levelgen.carver.ConfiguredWorldCarver;
import net.minecraft.world.level.levelgen.carver.WorldCarver;
import org.apache.commons.lang3.mutable.MutableBoolean;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.world.level.levelgen.synth.NormalNoise;

/** Original transport calling the actual MaterialSystem.buildSurface on ProtoChunk. */
public final class VanillaMaterialStageOracle {
    private static MappedRegistry<NormalNoise.NoiseParameters> noises;
    private static MappedRegistry<Biome> biomes;
    private static RegistryOps<JsonElement> ops;
    private static net.minecraft.core.Registry<Biome> factory;
    private static MappedRegistry<ConfiguredWorldCarver<?>> configuredCarvers;
    private static final Method CARVE_BLOCK;
    static {
        try {
            CARVE_BLOCK=WorldCarver.class.getDeclaredMethod("carveBlock",CarvingContext.class,CarverConfiguration.class,ChunkAccess.class,java.util.function.Function.class,CarvingMask.class,MutableBlockPos.class,MutableBlockPos.class,Aquifer.class,MutableBoolean.class);
            CARVE_BLOCK.setAccessible(true);
        } catch(ReflectiveOperationException e) { throw new ExceptionInInitializerError(e); }
    }
    private static Object field(String name) throws Exception {var f=VanillaMaterialConditionOracle.class.getDeclaredField(name);f.setAccessible(true);return f.get(null);}
    static final class EmptyStructureManager extends net.minecraft.world.level.StructureManager {
        EmptyStructureManager(){super(null,new WorldOptions(0L,false,false),null);}
        @Override public List<StructureStart> startsForStructure(ChunkPos pos,java.util.function.Predicate<Structure> predicate){return List.of();}
    }
    @FunctionalInterface interface NoiseValue {double get(double x,double y,double z);}
    private static final class FakePerlin extends net.minecraft.world.level.levelgen.synth.PerlinNoise {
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
    @SuppressWarnings("unchecked")
    private static void load(Path dir) throws Exception {
        noises=new MappedRegistry<>(Registries.NOISE,Lifecycle.stable());
        var data=JsonParser.parseString(Files.readString(dir.resolve("noises.json"))).getAsJsonObject();
        for(var e:data.entrySet())noises.register(ResourceKey.create(Registries.NOISE,ResourceLocation.parse(e.getKey())),NormalNoise.NoiseParameters.DIRECT_CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(e.getValue().getAsString())).getOrThrow(),RegistrationInfo.BUILT_IN);noises.freeze();
        var field=VanillaMaterialConditionOracle.class.getDeclaredField("noises");field.setAccessible(true);field.set(null,noises);
        for(var name:new String[]{"loadBiomes","loadConditions","loadRules"}){var method=VanillaMaterialConditionOracle.class.getDeclaredMethod(name,Path.class);method.setAccessible(true);method.invoke(null,dir);}
        biomes=(MappedRegistry<Biome>)field("biomes");ops=(RegistryOps<JsonElement>)field("ops");
        VanillaHeightmapOracle.bindTags(JsonParser.parseString(Files.readString(dir.resolve("block_tags.json"))).getAsJsonObject());
        factory=biomes;
        var carvers=new MappedRegistry<ConfiguredWorldCarver<?>>(Registries.CONFIGURED_CARVER,Lifecycle.stable());
        var carverJson=JsonParser.parseString(Files.readString(dir.resolve("carvers.json"))).getAsJsonObject();
        var carverOps=RegistryOps.create(JsonOps.INSTANCE,new RegistryOps.RegistryInfoLookup(){@SuppressWarnings("unchecked") public <T> Optional<RegistryOps.RegistryInfo<T>> lookup(ResourceKey<? extends Registry<? extends T>> key){
            if(key.equals(Registries.CONFIGURED_CARVER))return Optional.of(RegistryOps.RegistryInfo.fromRegistryLookup((HolderLookup.RegistryLookup<T>)(Object)carvers));
            Registry<?> registry=key.equals(Registries.BLOCK)?BuiltInRegistries.BLOCK:key.equals(Registries.FLUID)?BuiltInRegistries.FLUID:key.equals(Registries.BIOME)?biomes:null;
            return registry==null?Optional.empty():Optional.of(RegistryOps.RegistryInfo.fromRegistryLookup((HolderLookup.RegistryLookup<T>)(Object)registry));
        }});
        for(var e:carverJson.entrySet())carvers.register(ResourceKey.create(Registries.CONFIGURED_CARVER,ResourceLocation.parse(e.getKey())),ConfiguredWorldCarver.DIRECT_CODEC.parse(carverOps,JsonParser.parseString(e.getValue().getAsString())).getOrThrow(),RegistrationInfo.BUILT_IN);carvers.freeze();configuredCarvers=carvers;
        var biomeGenOps=RegistryOps.create(JsonOps.INSTANCE,new RegistryOps.RegistryInfoLookup(){@SuppressWarnings("unchecked") public <T> Optional<RegistryOps.RegistryInfo<T>> lookup(ResourceKey<? extends Registry<? extends T>> key){
            if(key.equals(Registries.CONFIGURED_CARVER))return Optional.of(RegistryOps.RegistryInfo.fromRegistryLookup((HolderLookup.RegistryLookup<T>)(Object)carvers));
            Registry<?> registry=key.equals(Registries.BIOME)?biomes:key.equals(Registries.BLOCK)?BuiltInRegistries.BLOCK:key.equals(Registries.FLUID)?BuiltInRegistries.FLUID:null;
            return registry==null?Optional.empty():Optional.of(RegistryOps.RegistryInfo.fromRegistryLookup((HolderLookup.RegistryLookup<T>)(Object)registry));
        }});
        var generationField=Biome.class.getDeclaredField("generationSettings");generationField.setAccessible(true);var biomeJson=JsonParser.parseString(Files.readString(dir.resolve("biomes.json"))).getAsJsonObject();
        for(var e:biomeJson.entrySet()) {
            var config=new JsonObject();config.add("carvers",JsonParser.parseString(e.getValue().getAsString()).getAsJsonObject().get("carvers"));config.add("features",new JsonArray());
            generationField.set(biome(e.getKey()).value(),BiomeGenerationSettings.CODEC.codec().parse(biomeGenOps,config).getOrThrow());
        }
    }
    private static MappedRegistry<MultiNoiseBiomeSourceParameterList> presetRegistry;
    private static MappedRegistry<MultiNoiseBiomeSourceParameterList> biomePresets() {
        if(presetRegistry!=null)return presetRegistry;
        var presets=new MappedRegistry<MultiNoiseBiomeSourceParameterList>(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST,Lifecycle.stable());
        for(var preset:List.of(MultiNoiseBiomeSourceParameterList.Preset.OVERWORLD,MultiNoiseBiomeSourceParameterList.Preset.NETHER))presets.register(ResourceKey.create(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST,preset.id()),new MultiNoiseBiomeSourceParameterList(preset,biomes),RegistrationInfo.BUILT_IN);
        presets.freeze();presetRegistry=presets;return presets;
    }
    private static RegistryOps<JsonElement> biomeOps() {
        var presets=biomePresets();
        return RegistryOps.create(JsonOps.INSTANCE,new RegistryOps.RegistryInfoLookup(){@SuppressWarnings("unchecked") public <T> Optional<RegistryOps.RegistryInfo<T>> lookup(ResourceKey<? extends Registry<? extends T>> key){
            Registry<?> registry=key.equals(Registries.BIOME)?biomes:key.equals(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST)?presets:key.equals(Registries.BLOCK)?BuiltInRegistries.BLOCK:key.equals(Registries.FLUID)?BuiltInRegistries.FLUID:null;
            return registry==null?Optional.empty():Optional.of(RegistryOps.RegistryInfo.fromRegistryLookup((HolderLookup.RegistryLookup<T>)(Object)registry));
        }});
    }
    private static Holder<Biome> biome(String name){return biomes.getOrThrow(ResourceKey.create(Registries.BIOME,ResourceLocation.parse(name)));}
    private static void export(Path path) throws Exception {
        var method=VanillaHeightmapOracle.class.getDeclaredMethod("facts");method.setAccessible(true);var facts=(JsonObject)method.invoke(null);
        var integers=new JsonArray();for(var id:new TreeSet<>(BuiltInRegistries.BLOCK.keySet()))for(var p:BuiltInRegistries.BLOCK.getValue(id).getStateDefinition().getProperties())if(p instanceof IntegerProperty){var a=new JsonArray();a.add(id.toString());a.add(p.getName());integers.add(a);}
        facts.add("integers",integers);Files.writeString(path,facts.toString(),StandardCharsets.UTF_8);
    }
    private static SurfaceRules.RuleSource resolveRule(String name) {
        var rule=VanillaMaterialConditionOracle.ruleByName(name);
        if(rule!=null)return rule;
        if(name.startsWith("{"))return SurfaceRules.RuleSource.CODEC.parse(ops,JsonParser.parseString(name)).getOrThrow();
        throw new IllegalArgumentException("unknown surface rule "+name);
    }
    private static void dump(ProtoChunk chunk,int height,PrintWriter out) {
        for(int section=0;section<height/16;section++){out.println("section "+section);var data=chunk.getSection(section);for(int y=0;y<16;y++)for(int z=0;z<16;z++){out.print("blocks");for(int x=0;x<16;x++)out.print(" "+Block.getId(data.getBlockState(x,y,z)));out.println();}}
        for(var type:new Heightmap.Types[]{Heightmap.Types.WORLD_SURFACE_WG,Heightmap.Types.OCEAN_FLOOR_WG}) {out.println("heightmap "+type);for(long word:chunk.getOrCreateHeightmapUnprimed(type).getRawData())out.println(Long.toUnsignedString(word,16));}
        var offsets=chunk.getPostProcessing();for(int section=0;section<offsets.length;section++){var list=offsets[section];out.println("post "+section+" "+(list==null?0:list.size()));if(list!=null)for(short value:list)out.println(Short.toUnsignedInt(value));}
    }
    private static ConfiguredWorldCarver<?> carver(String name) {
        return configuredCarvers.getOrThrow(ResourceKey.create(Registries.CONFIGURED_CARVER,ResourceLocation.parse(name))).value();
    }
    private static RuntimeException rethrow(Throwable error) {
        if(error instanceof RuntimeException runtime)return runtime;
        if(error instanceof Error severe)throw severe;
        return new RuntimeException(error);
    }
    private static void carveBlockNative(ConfiguredWorldCarver<?> carver,CarvingContext context,ChunkAccess chunk,java.util.function.Function<BlockPos,Holder<Biome>> biomeGetter,CarvingMask mask,MutableBlockPos pos,MutableBlockPos helper,Aquifer aquifer,MutableBoolean grass) {
        try {CARVE_BLOCK.invoke(carver.worldCarver(),context,carver.config(),chunk,biomeGetter,mask,pos,helper,aquifer,grass);}
        catch(java.lang.reflect.InvocationTargetException error){throw rethrow(error.getCause());}
        catch(ReflectiveOperationException error){throw new IllegalStateException(error);}
    }
    private static void applyCarvingMask(CarvingMask mask,int maskMinY,int maskHeight,int cx,int cz,ConfiguredWorldCarver<?> carver,CarvingContext context,ChunkAccess chunk,java.util.function.Function<BlockPos,Holder<Biome>> biomeGetter,Aquifer aquifer,int filterMode,PrintWriter out) {
        MutableBlockPos pos=new MutableBlockPos(),helper=new MutableBlockPos();
        int highY=maskMinY+maskHeight-1;
        for(int x=0;x<16;x++)for(int z=0;z<16;z++) {
            int y=maskMinY;
            while(y<=highY) {
                while(y<=highY && !mask.get(x,y,z))y++;
                if(y>highY)break;
                int low=y;
                while(y<=highY && mask.get(x,y,z))y++;
                int high=y-1;
                MutableBoolean grass=new MutableBoolean(false);
                int worldX=(cx<<4)+x,worldZ=(cz<<4)+z;
                for(int worldY=high;worldY>=low;worldY--) {
                    boolean keep;
                    if(filterMode<0||filterMode==0)keep=true;
                    else {
                        int hash=x*31+worldY*7+z*17;
                        keep=Math.floorMod(hash,5)!=0;
                        out.println("filter "+x+" "+worldY+" "+z+" "+keep);
                    }
                    if(!keep)continue;
                    pos.set(worldX,worldY,worldZ);
                    carveBlockNative(carver,context,chunk,biomeGetter,mask,pos,helper,aquifer,grass);
                }
            }
        }
    }
    @SuppressWarnings("unchecked")
    private static void fixture(JsonObject f,PrintWriter out) throws Exception {
        int cx=f.get("cx").getAsInt(),cz=f.get("cz").getAsInt(),min=f.get("min").getAsInt(),height=f.get("height").getAsInt(),sea=f.get("sea").getAsInt();
        long seed=f.get("seed").getAsLong();boolean legacy=f.get("legacy").getAsBoolean();
        var rule=resolveRule(f.get("rule").getAsString());
        var routerJson=new JsonObject();for(var name:new String[]{"barrier","fluid_level_floodedness","fluid_level_spread","lava","temperature","vegetation","continents","erosion","depth","ridges","initial_density_without_jaggedness","final_density","vein_toggle","vein_ridged","vein_gap"})routerJson.addProperty(name,0);routerJson.add("initial_density_without_jaggedness",f.get("preliminary"));
        if(f.has("router"))routerJson=f.getAsJsonObject("router");
        var router=NoiseRouter.CODEC.parse(ops,routerJson).getOrThrow();var defaultBlock=Block.stateById(f.get("default").getAsInt());
        boolean aquifersEnabled=f.has("aquifers")&&!f.get("aquifers").isJsonNull();
        var fluid=f.has("fluid")?Block.stateById(f.get("fluid").getAsInt()):Blocks.WATER.defaultBlockState();
        int sizeH=f.has("noise_size_horizontal")?f.get("noise_size_horizontal").getAsInt():1;
        int sizeV=f.has("noise_size_vertical")?f.get("noise_size_vertical").getAsInt():2;
        var noiseSettings=NoiseSettings.create(f.get("noise_min").getAsInt(),f.get("noise_height").getAsInt(),sizeH,sizeV);
        var settings=new NoiseGeneratorSettings(noiseSettings,defaultBlock,fluid,router,rule,List.of(),sea,false,aquifersEnabled,false,legacy);
        var random=RandomState.create(settings,noises,seed);
        var bounds=LevelHeightAccessor.create(f.get("write_min").getAsInt(),f.get("write_max").getAsInt()-f.get("write_min").getAsInt()+1);
        var chunk=new ProtoChunk(new ChunkPos(cx,cz),UpgradeData.EMPTY,LevelHeightAccessor.create(min,height),factory,null){@Override public LevelHeightAccessor getHeightAccessorForGeneration(){return bounds;}};
        chunk.setPersistedStatus(ChunkStatus.BIOMES);
        for(var value:f.getAsJsonArray("initial")){var a=value.getAsJsonArray();int x=a.get(0).getAsInt(),z=a.get(2).getAsInt();for(int y=a.get(1).getAsInt();y<=a.get(3).getAsInt();y++)chunk.getSection(chunk.getSectionIndex(y)).setBlockState(x&15,y&15,z&15,Block.stateById(a.get(4).getAsInt()),false);}
        if(f.get("prime").getAsBoolean())Heightmap.primeHeightmaps(chunk,EnumSet.of(Heightmap.Types.WORLD_SURFACE_WG,Heightmap.Types.OCEAN_FLOOR_WG));
        var neighborhood=new HashMap<Long,ProtoChunk>();
        BiomeSource source=null;
        if(f.has("biome_source")) {
            source=BiomeSource.CODEC.parse(biomeOps(),f.get("biome_source_json")).getOrThrow();
            var generator=new NoiseBasedChunkGenerator(source,Holder.direct(settings));
            var create=NoiseBasedChunkGenerator.class.getDeclaredMethod("doCreateBiomes",Blender.class,RandomState.class,net.minecraft.world.level.StructureManager.class,ChunkAccess.class);create.setAccessible(true);
            for(int dx=-1;dx<=1;dx++)for(int dz=-1;dz<=1;dz++) {
                int x=cx+dx,z=cz+dz;var neighbor=dx==0&&dz==0?chunk:new ProtoChunk(new ChunkPos(x,z),UpgradeData.EMPTY,LevelHeightAccessor.create(min,height),factory,null);
                neighbor.setPersistedStatus(ChunkStatus.BIOMES);create.invoke(generator,Blender.empty(),random,new EmptyStructureManager(),neighbor);
                out.println("biomechunk "+x+" "+z);
                for(int section=0;section<height/16;section++){var data=neighbor.getSection(section);for(int y=0;y<4;y++)for(int lz=0;lz<4;lz++)for(int lx=0;lx<4;lx++)out.println("stored "+biomes.getKey(data.getNoiseBiome(lx,y,lz).value()));}
                neighborhood.put(ChunkPos.asLong(x,z),neighbor);
            }
        }
        var names=f.getAsJsonArray("biome_choices");boolean zoom=f.has("biome_zoom")&&f.get("biome_zoom").getAsBoolean();
        var manager=new BiomeManager((x,y,z)->{
            Holder<Biome> value;
            if(!neighborhood.isEmpty())value=neighborhood.get(ChunkPos.asLong(x>>2,z>>2)).getNoiseBiome(x,y,z);
            else {int hash=x*31+y*7+z*17;value=biome(names.get(Math.floorMod(hash,names.size())).getAsString());}
            out.println("quart "+x+" "+y+" "+z+" "+biomes.getKey(value.value()));return value;
        },BiomeManager.obfuscateSeed(seed)) {
            @Override public Holder<Biome> getBiome(BlockPos pos) {
                Holder<Biome> value;
                if(zoom)value=super.getBiome(pos);
                else {int hash=pos.getX()*31+pos.getY()*7+pos.getZ()*17;value=biome(names.get(Math.floorMod(hash,names.size())).getAsString());}
                out.println("biome "+pos.getX()+" "+pos.getY()+" "+pos.getZ()+" "+biomes.getKey(value.value()));return value;
            }
        };
        Set<Holder<Biome>> possible=null;if(!f.get("possible").isJsonNull()){possible=new HashSet<>();for(var name:f.getAsJsonArray("possible"))possible.add(biome(name.getAsString()));}
        var contextInput=new JsonObject();var contextArray=new JsonArray();contextArray.add(min);contextArray.add(height);contextArray.add(sea);contextInput.add("context",contextArray);
        var contextMethod=VanillaAnchorOracle.class.getDeclaredMethod("context",JsonObject.class);contextMethod.setAccessible(true);var context=(WorldGenerationContext)contextMethod.invoke(null,contextInput);
        var pickerMethod=NoiseBasedChunkGenerator.class.getDeclaredMethod("createFluidPicker",NoiseGeneratorSettings.class);pickerMethod.setAccessible(true);
        var picker=(Aquifer.FluidPicker)pickerMethod.invoke(null,settings);
        var generatorForTop=new NoiseBasedChunkGenerator(new FixedBiomeSource(biome(names.get(0).getAsString())),Holder.direct(settings));
        var beard=new Beardifier(new it.unimi.dsi.fastutil.objects.ObjectArrayList<Beardifier.Rigid>().iterator(),new it.unimi.dsi.fastutil.objects.ObjectArrayList<net.minecraft.world.level.levelgen.structure.pools.JigsawJunction>().iterator());
        var noise=new NoiseChunk(16/noiseSettings.getCellWidth(),random,cx<<4,cz<<4,noiseSettings,beard,settings,picker,Blender.empty());
        if(f.has("router")) {
            var generator=new NoiseBasedChunkGenerator(new FixedBiomeSource(biome(names.get(0).getAsString())),Holder.direct(settings));
            chunk.getOrCreateNoiseChunk(ignored->noise);
            generator.fillFromNoise(Blender.empty(),random,new EmptyStructureManager(),chunk).join();
            out.println("terrain "+noise.aquifer().shouldScheduleFluidUpdate());dump(chunk,height,out);
        }
        for(int repeat=0;repeat<f.get("repeats").getAsInt();repeat++) {
            try{random.surfaceSystem().buildSurface(random,manager,biomes,legacy,context,chunk,noise,rule);out.println("surface "+repeat+" ok");}catch(RuntimeException error){out.println("surface "+repeat+" error");error.printStackTrace();}
            dump(chunk,height,out);
        }
        var carving=new CarvingContext(generatorForTop,new RegistryAccess.ImmutableRegistryAccess(List.of(biomes)),chunk.getHeightAccessorForGeneration(),noise,random,rule);
        for(var query:f.getAsJsonArray("top_queries")) {
            var q=query.getAsJsonArray();var pos=new BlockPos(q.get(0).getAsInt(),q.get(1).getAsInt(),q.get(2).getAsInt());
            try {
                var result=random.surfaceSystem().topMaterial(rule,carving,manager::getBiome,chunk,noise,pos,q.get(3).getAsBoolean());
                out.println("top "+(result.isPresent()?Integer.toString(Block.getId(result.get())):"none"));
            }catch(RuntimeException error){out.println("top error");error.printStackTrace();}
        }
        var delegate=noise.aquifer();var traced=new Aquifer() {
            public BlockState computeSubstance(DensityFunction.FunctionContext ctx,double density) {
                out.println("aquifer "+ctx.blockX()+" "+ctx.blockY()+" "+ctx.blockZ()+" "+Long.toHexString(Double.doubleToRawLongBits(density)));
                var result=delegate.computeSubstance(ctx,density);out.println("substance "+(result==null?"none":Integer.toString(Block.getId(result))));return result;
            }
            public boolean shouldScheduleFluidUpdate(){boolean result=delegate.shouldScheduleFluidUpdate();out.println("fluid_schedule "+result);return result;}
        };
        var aquiferField=NoiseChunk.class.getDeclaredField("aquifer");aquiferField.setAccessible(true);aquiferField.set(noise,traced);
        if(source!=null) {
            // 1.21.5 applyCarvers is split here into its two observable phases:
            // native ConfiguredWorldCarver.carve fills a CarvingMask against an
            // air dummy chunk (mask cells do not depend on block state), then
            // native WorldCarver.carveBlock applies it in mask-run order.
            var generatedMask=new CarvingMask(height,min);
            var dummyChunk=new ProtoChunk(new ChunkPos(cx,cz),UpgradeData.EMPTY,LevelHeightAccessor.create(min,height),factory,null);
            dummyChunk.setPersistedStatus(ChunkStatus.BIOMES);
            var dummyAquifer=new Aquifer(){public BlockState computeSubstance(DensityFunction.FunctionContext ctx,double density){return null;}public boolean shouldScheduleFluidUpdate(){return false;}};
            var dummyBiome=(java.util.function.Function<BlockPos,Holder<Biome>>)(p->biome(names.get(0).getAsString()));
            var wr=new WorldgenRandom(new LegacyRandomSource(RandomSupport.generateUniqueSeed()));
            try {
                for(int dx=-8;dx<=8;dx++)for(int dz=-8;dz<=8;dz++) {
                    var sourcePos=new ChunkPos(cx+dx,cz+dz);int qx=QuartPos.fromBlock(sourcePos.getMinBlockX()),qz=QuartPos.fromBlock(sourcePos.getMinBlockZ());
                    var holder=source.getNoiseBiome(qx,0,qz,random.sampler());
                    out.println("rawquart "+qx+" 0 "+qz+" "+biomes.getKey(holder.value()));
                    int ordinal=0;
                    for(var carverHolder:holder.value().getGenerationSettings().getCarvers()) {
                        ConfiguredWorldCarver<?> configured=carverHolder.value();
                        wr.setLargeFeatureSeed(seed+ordinal,sourcePos.x,sourcePos.z);
                        if(configured.isStartChunk(wr))configured.carve(carving,dummyChunk,dummyBiome,wr,dummyAquifer,sourcePos,generatedMask);
                        ordinal++;
                    }
                }
                var finalSource=source;
                var tracedSource=new BiomeManager.NoiseBiomeSource(){
                    public Holder<Biome> getNoiseBiome(int x,int y,int z){
                        var value=finalSource.getNoiseBiome(x,y,z,random.sampler());
                        out.println("rawquart "+x+" "+y+" "+z+" "+biomes.getKey(value.value()));return value;
                    }
                };
                var carverManager=manager.withDifferentSource(tracedSource);
                applyCarvingMask(generatedMask,min,height,cx,cz,carver(f.get("carve_config").getAsString()),carving,chunk,carverManager::getBiome,traced,-1,out);
                out.println("generatedcarving ok");
            }catch(RuntimeException error){out.println("generatedcarving error");error.printStackTrace();}
            dump(chunk,height,out);
        }
        var carvingJson=f.getAsJsonObject("carving");
        for(var value:carvingJson.getAsJsonArray("initial")) {var q=value.getAsJsonArray();chunk.setBlockState(new BlockPos(q.get(0).getAsInt(),q.get(1).getAsInt(),q.get(2).getAsInt()),Block.stateById(q.get(3).getAsInt()));}
        var mask=new CarvingMask(height,min+1);
        for(var value:carvingJson.getAsJsonArray("spans")) {var q=value.getAsJsonArray();for(int y=q.get(2).getAsInt();y<=q.get(3).getAsInt();y++)mask.set(q.get(0).getAsInt(),y,q.get(1).getAsInt());}
        for(var value:carvingJson.getAsJsonArray("filters")) {
            int mode=value.getAsInt();
            try {
                applyCarvingMask(mask,min+1,height,cx,cz,carver(f.get("carve_config").getAsString()),carving,chunk,manager::getBiome,traced,mode,out);
                out.println("carving "+mode+" ok");
            } catch(RuntimeException error) {out.println("carving "+mode+" error");error.printStackTrace();}
            dump(chunk,height,out);
        }
    }
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();Path dir=Path.of(args[1]);if(args[0].equals("export")){export(dir);return;}load(dir);
        try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt"),StandardCharsets.UTF_8))){for(var line:Files.readAllLines(dir.resolve("inputs.txt")))fixture(JsonParser.parseString(line).getAsJsonObject(),out);}
    }
}
