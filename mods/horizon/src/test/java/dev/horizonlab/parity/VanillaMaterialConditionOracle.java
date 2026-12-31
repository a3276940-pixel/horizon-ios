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
import net.minecraft.tags.*;
import net.minecraft.util.Mth;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.levelgen.*;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.placement.CaveSurface;
import net.minecraft.world.level.levelgen.synth.NormalNoise;
import net.minecraft.world.level.levelgen.synth.PerlinNoise;

/** Original transport for explicitly constructed material conditions and caches. */
public final class VanillaMaterialConditionOracle {
    private static MappedRegistry<NormalNoise.NoiseParameters> noises;
    private static Map<String,SurfaceRules.ConditionSource> definitions=new LinkedHashMap<>();
    private static MappedRegistry<Biome> biomes;
    private static RegistryOps<JsonElement> ops;
    private static MappedRegistry<DensityFunction> densities;
    private static HolderGetter<DensityFunction> densityLookup;
    private static Map<String,SurfaceRules.RuleSource> ruleDefinitions;
    private static final Object UNSAFE;
    private static final java.lang.reflect.Method PUT_OBJECT,OBJECT_FIELD_OFFSET;
    private static final Class<?> CONTEXT_CLASS;
    private static final java.lang.reflect.Constructor<?> CONTEXT_CTOR;
    private static final java.lang.reflect.Method UPDATE_XZ,UPDATE_Y,GET_MIN_SURFACE,GET_SURFACE_SECONDARY,CONDITION_TEST,SURFACE_RULE_TRY_APPLY,SOURCE_APPLY;
    private static final java.lang.reflect.Field SURFACE_DEPTH;
    static {
        try {
            var unsafeClass=Class.forName("sun.misc.Unsafe");
            var theUnsafe=unsafeClass.getDeclaredField("theUnsafe");theUnsafe.setAccessible(true);UNSAFE=theUnsafe.get(null);
            PUT_OBJECT=unsafeClass.getMethod("putObject",Object.class,long.class,Object.class);
            OBJECT_FIELD_OFFSET=unsafeClass.getMethod("objectFieldOffset",java.lang.reflect.Field.class);
            CONTEXT_CLASS=Class.forName("net.minecraft.world.level.levelgen.SurfaceRules$Context");
            CONTEXT_CTOR=CONTEXT_CLASS.getDeclaredConstructors()[0];CONTEXT_CTOR.setAccessible(true);
            UPDATE_XZ=CONTEXT_CLASS.getDeclaredMethod("updateXZ",int.class,int.class);UPDATE_XZ.setAccessible(true);
            UPDATE_Y=CONTEXT_CLASS.getDeclaredMethod("updateY",int.class,int.class,int.class,int.class,int.class,int.class);UPDATE_Y.setAccessible(true);
            GET_MIN_SURFACE=CONTEXT_CLASS.getDeclaredMethod("getMinSurfaceLevel");GET_MIN_SURFACE.setAccessible(true);
            GET_SURFACE_SECONDARY=CONTEXT_CLASS.getDeclaredMethod("getSurfaceSecondary");GET_SURFACE_SECONDARY.setAccessible(true);
            SURFACE_DEPTH=CONTEXT_CLASS.getDeclaredField("surfaceDepth");SURFACE_DEPTH.setAccessible(true);
            var conditionClass=Class.forName("net.minecraft.world.level.levelgen.SurfaceRules$Condition");
            CONDITION_TEST=conditionClass.getMethod("test");CONDITION_TEST.setAccessible(true);
            var surfaceRuleClass=Class.forName("net.minecraft.world.level.levelgen.SurfaceRules$SurfaceRule");
            SURFACE_RULE_TRY_APPLY=surfaceRuleClass.getMethod("tryApply",int.class,int.class,int.class);SURFACE_RULE_TRY_APPLY.setAccessible(true);
            SOURCE_APPLY=Function.class.getMethod("apply",Object.class);
        } catch(ReflectiveOperationException e) { throw new ExceptionInInitializerError(e); }
    }
    private static void setField(java.lang.reflect.Field field,Object target,Object value) {
        try { field.setAccessible(true); field.set(target,value); }
        catch(ReflectiveOperationException|RuntimeException error) {
            try { long offset=(Long)OBJECT_FIELD_OFFSET.invoke(UNSAFE,field); PUT_OBJECT.invoke(UNSAFE,target,offset,value); }
            catch(ReflectiveOperationException e) { throw new IllegalStateException(e); }
        }
    }
    private static RuntimeException rethrow(Throwable error) {
        if(error instanceof RuntimeException runtime)return runtime;
        if(error instanceof Error severe)throw severe;
        return new RuntimeException(error);
    }
    private static JsonElement canonical(JsonElement value) {
        if(value.isJsonObject()) {var result=new JsonObject();for(var e:new TreeMap<>(value.getAsJsonObject().asMap()).entrySet())result.add(e.getKey(),canonical(e.getValue()));return result;}
        if(value.isJsonArray()){var result=new JsonArray();for(var e:value.getAsJsonArray())result.add(canonical(e));return result;}
        if(value.isJsonPrimitive() && value.getAsJsonPrimitive().isNumber())return new JsonPrimitive("number:"+Long.toUnsignedString(Double.doubleToLongBits(value.getAsDouble()),16));
        return value;
    }
    private static String encode(SurfaceRules.ConditionSource value) {return SurfaceRules.ConditionSource.CODEC.encodeStart(ops,value).result().map(v->canonical(v).toString()).orElse("error");}
    private static void setField(java.lang.reflect.Field field,Object target,double value) {setField(field,target,(Object)value);}
    @SuppressWarnings("unchecked")
    private static RegistryOps<JsonElement> conditionOps() {
        return RegistryOps.create(JsonOps.INSTANCE,new RegistryOps.RegistryInfoLookup(){
            @SuppressWarnings("unchecked")
            public <T> Optional<RegistryOps.RegistryInfo<T>> lookup(ResourceKey<? extends Registry<? extends T>> key){
                if(key.equals(Registries.DENSITY_FUNCTION)&&densities!=null&&densityLookup!=null)return Optional.of(new RegistryOps.RegistryInfo<>((HolderOwner<T>)(Object)densities,(HolderGetter<T>)(Object)densityLookup,densities.registryLifecycle()));
                Registry<?> registry=key.equals(Registries.NOISE)?noises:key.equals(Registries.BIOME)?biomes:key.equals(Registries.BLOCK)?BuiltInRegistries.BLOCK:key.equals(Registries.FLUID)?BuiltInRegistries.FLUID:null;
                return registry==null?Optional.empty():Optional.of(RegistryOps.RegistryInfo.fromRegistryLookup((HolderLookup.RegistryLookup<T>)(Object)registry));
            }
        });
    }
    private static void loadBiomes(Path dir) throws Exception {
        biomes=new MappedRegistry<>(Registries.BIOME,Lifecycle.stable());
        var climate=VanillaBiomeTemperatureOracle.class.getDeclaredMethod("climate",JsonObject.class);climate.setAccessible(true);
        var make=VanillaBiomeTemperatureOracle.class.getDeclaredMethod("make",Object.class);make.setAccessible(true);
        var definitions=JsonParser.parseString(Files.readString(dir.resolve("biomes.json"))).getAsJsonObject();
        for(var e:definitions.entrySet()) {
            var f=new JsonObject();f.addProperty("json",e.getValue().getAsString());
            var biome=(Biome)make.invoke(null,climate.invoke(null,f));
            biomes.register(ResourceKey.create(Registries.BIOME,ResourceLocation.parse(e.getKey())),biome,RegistrationInfo.BUILT_IN);
        }
        biomes.freeze();
        var tagResources=JsonParser.parseString(Files.readString(dir.resolve("biome_tags.json"))).getAsJsonObject();
        var loader=new TagLoader<Holder<Biome>>((id,required)->biomes.get(id).map(value->(Holder<Biome>)value),"tags/worldgen/biome");
        var tags=new HashMap<ResourceLocation,List<TagLoader.EntryWithSource>>();
        for(var e:tagResources.entrySet()) {
            var file=TagFile.CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(e.getValue().getAsString())).getOrThrow();
            var entries=new ArrayList<TagLoader.EntryWithSource>();for(var entry:file.entries())entries.add(new TagLoader.EntryWithSource(entry,"vanilla"));
            tags.put(ResourceLocation.parse(e.getKey()),entries);
        }
        var resolved=new HashMap<TagKey<Biome>,List<Holder<Biome>>>();
        loader.build(tags).forEach((id,values)->resolved.put(TagKey.create(Registries.BIOME,id),List.copyOf(values)));
        if(resolved.size()!=tagResources.size())throw new AssertionError("unresolved biome tags");
        biomes.prepareTagReload(new TagLoader.LoadResult<>(Registries.BIOME,resolved)).apply();
    }
    private static Holder<Biome> biome(String name) {return biomes.getOrThrow(ResourceKey.create(Registries.BIOME,ResourceLocation.parse(name)));}
    private static String test(ConditionEvaluator condition) {try{return Boolean.toString(condition.test());}catch(RuntimeException error){return "error";}}
    private static void loadConditions(Path dir) throws Exception {
        definitions=new LinkedHashMap<>();
        ops=conditionOps();
        if(!Files.exists(dir.resolve("conditions.json")))return;
        var data=JsonParser.parseString(Files.readString(dir.resolve("conditions.json"))).getAsJsonObject();
        for(var e:new TreeMap<>(data.asMap()).entrySet()) {
            try {
                var parsed=SurfaceRules.ConditionSource.CODEC.parse(ops,JsonParser.parseString(e.getValue().getAsString())).result();
                if(parsed.isPresent())definitions.put(e.getKey(),parsed.get());
            } catch(RuntimeException ignored) {}
        }
        ops=conditionOps();
    }
    static SurfaceRules.RuleSource ruleByName(String name) {
        return ruleDefinitions==null?null:ruleDefinitions.get(name);
    }
    private static void loadRules(Path dir) throws Exception {
        ruleDefinitions=null;
        var densityFile=dir.resolve("densities.json");
        if(Files.exists(densityFile)) {
            densities=new MappedRegistry<>(Registries.DENSITY_FUNCTION,Lifecycle.stable());
            densityLookup=densities.createRegistrationLookup();
            if(ops==null)ops=conditionOps();
            var densityJson=JsonParser.parseString(Files.readString(densityFile)).getAsJsonObject();
            for(var e:new TreeMap<>(densityJson.asMap()).entrySet()) {
                try {densities.register(ResourceKey.create(Registries.DENSITY_FUNCTION,ResourceLocation.parse(e.getKey())),DensityFunctions.DIRECT_CODEC.parse(ops,JsonParser.parseString(e.getValue().getAsString())).getOrThrow(),RegistrationInfo.BUILT_IN);} catch(RuntimeException ignored) {}
            }
            densities.freeze();densityLookup=densities;ops=conditionOps();
        }
        if(!Files.exists(dir.resolve("rules.json")))return;
        if(ops==null)ops=conditionOps();
        var resolved=new LinkedHashMap<String,SurfaceRules.RuleSource>();
        var data=JsonParser.parseString(Files.readString(dir.resolve("rules.json"))).getAsJsonObject();
        for(var e:new TreeMap<>(data.asMap()).entrySet()) {
            try {
                var parsed=SurfaceRules.RuleSource.CODEC.parse(ops,JsonParser.parseString(e.getValue().getAsString())).result();
                if(parsed.isPresent())resolved.put(e.getKey(),parsed.get());
            } catch(RuntimeException ignored) {}
        }
        ruleDefinitions=resolved;
    }
    private static VerticalAnchor anchor(JsonElement e) {
        var a=e.getAsJsonArray();int v=a.get(1).getAsInt();
        return switch(a.get(0).getAsInt()) {case 0->VerticalAnchor.absolute(v);case 1->VerticalAnchor.aboveBottom(v);case 2->VerticalAnchor.belowTop(v);default->throw new AssertionError("relative anchor unavailable in 1.21.5");};
    }
    private static SurfaceRules.ConditionSource condition(JsonElement e) {
        var a=e.getAsJsonArray();return switch(a.get(0).getAsString()) {
            case "temperature"->SurfaceRules.temperature();
            case "above"->SurfaceRules.abovePreliminarySurface();
            case "biome"->{var selected=new ArrayList<ResourceKey<Biome>>();for(var name:a.get(1).getAsJsonArray())selected.add(ResourceKey.create(Registries.BIOME,ResourceLocation.parse(name.getAsString())));yield SurfaceRules.isBiome(selected.toArray(new ResourceKey[0]));}
            case "noise"->SurfaceRules.noiseCondition(ResourceKey.create(Registries.NOISE,ResourceLocation.parse(a.get(1).getAsString())),Double.longBitsToDouble(Long.parseUnsignedLong(a.get(2).getAsString(),16)),Double.longBitsToDouble(Long.parseUnsignedLong(a.get(3).getAsString(),16)));
            case "json"->{var parsed=SurfaceRules.ConditionSource.CODEC.parse(ops,JsonParser.parseString(a.get(1).getAsString())).result();if(parsed.isEmpty())throw new IllegalArgumentException("condition decode error");yield parsed.get();}
            case "hole"->SurfaceRules.hole();
            case "steep"->SurfaceRules.steep();
            case "y"->a.get(3).getAsBoolean()?SurfaceRules.yStartCheck(anchor(a.get(1)),a.get(2).getAsInt()):SurfaceRules.yBlockCheck(anchor(a.get(1)),a.get(2).getAsInt());
            case "water"->a.get(3).getAsBoolean()?SurfaceRules.waterStartCheck(a.get(1).getAsInt(),a.get(2).getAsInt()):SurfaceRules.waterBlockCheck(a.get(1).getAsInt(),a.get(2).getAsInt());
            case "stone"->SurfaceRules.stoneDepthCheck(a.get(1).getAsInt(),a.get(2).getAsBoolean(),a.get(3).getAsInt(),a.get(4).getAsBoolean()?CaveSurface.CEILING:CaveSurface.FLOOR);
            case "gradient"->SurfaceRules.verticalGradient(a.get(1).getAsString(),anchor(a.get(2)),anchor(a.get(3)));
            case "not"->SurfaceRules.not(condition(a.get(1)));
            default->throw new AssertionError("unknown condition "+a);
        };
    }
    private static BlockState[] BLOCKS;
    private static int label(BlockState state){if(ruleDefinitions!=null)return net.minecraft.world.level.block.Block.getId(state);for(int i=0;i<BLOCKS.length;i++)if(state==BLOCKS[i])return i;throw new AssertionError("unexpected rule result "+state);}
    private static SurfaceRules.RuleSource emptySequence() {
        try {
            var type=Class.forName("net.minecraft.world.level.levelgen.SurfaceRules$SequenceRuleSource");
            var ctor=type.getDeclaredConstructors()[0];ctor.setAccessible(true);
            return (SurfaceRules.RuleSource)ctor.newInstance(List.of());
        } catch(ReflectiveOperationException error){throw new IllegalStateException(error);}
    }
    private static SurfaceRules.RuleSource rule(JsonElement value) {
        var a=value.getAsJsonArray();return switch(a.get(0).getAsString()){
            case "block"->SurfaceRules.state(BLOCKS[a.get(1).getAsInt()]);
            case "band"->SurfaceRules.bandlands();
            case "ore"->throw new UnsupportedOperationException("ore vein rules are not surface rules in 1.21.5");
            case "if"->SurfaceRules.ifTrue(condition(a.get(1)),rule(a.get(2)));
            case "sequence"->{var rules=new ArrayList<SurfaceRules.RuleSource>();for(var child:a.get(1).getAsJsonArray())rules.add(rule(child));yield rules.isEmpty()?emptySequence():SurfaceRules.sequence(rules.toArray(new SurfaceRules.RuleSource[0]));}
            default->throw new AssertionError("unknown rule "+a);
        };
    }
    private static Object applySource(Object source,Object context) {
        try {return SOURCE_APPLY.invoke(source,context);}
        catch(java.lang.reflect.InvocationTargetException e){throw rethrow(e.getCause());}
        catch(ReflectiveOperationException e){throw new IllegalStateException(e);}
    }
    private static ConditionEvaluator compileCondition(SurfaceRules.ConditionSource source,Object context) {
        var compiled=applySource(source,context);
        return ()->{
            try {return (Boolean)CONDITION_TEST.invoke(compiled);}
            catch(java.lang.reflect.InvocationTargetException e){throw rethrow(e.getCause());}
            catch(ReflectiveOperationException e){throw new IllegalStateException(e);}
        };
    }
    private static RuleEvaluator compileRule(SurfaceRules.RuleSource source,Object context) {
        var compiled=applySource(source,context);
        return (x,y,z)->{
            try {return (BlockState)SURFACE_RULE_TRY_APPLY.invoke(compiled,x,y,z);}
            catch(java.lang.reflect.InvocationTargetException e){throw rethrow(e.getCause());}
            catch(ReflectiveOperationException e){throw new IllegalStateException(e);}
        };
    }
    @FunctionalInterface
    private interface NoiseValue {double get(double x,double y,double z);}
    private static final class FakePerlin extends PerlinNoise {
        final NoiseValue value;
        FakePerlin(NoiseValue value){super(new XoroshiroRandomSource(0),com.mojang.datafixers.util.Pair.of(0,new it.unimi.dsi.fastutil.doubles.DoubleArrayList(new double[]{0.0})),true);this.value=value;}
        @Override public double getValue(double x,double y,double z){return this.value.get(x,y,z);}
    }
    private static NormalNoise fakeNoise(NoiseValue value) {
        var noise=NormalNoise.create(new XoroshiroRandomSource(0),new NormalNoise.NoiseParameters(0,new it.unimi.dsi.fastutil.doubles.DoubleArrayList(new double[]{0.0})));
        try {
            var first=NormalNoise.class.getDeclaredField("first");var second=NormalNoise.class.getDeclaredField("second");var factor=NormalNoise.class.getDeclaredField("valueFactor");
            setField(first,noise,new FakePerlin(value));setField(second,noise,new FakePerlin((x,y,z)->0.0));setField(factor,noise,1.0);
        } catch(ReflectiveOperationException e){throw new IllegalStateException(e);}
        return noise;
    }
    private static final class FixtureNoiseChunk extends NoiseChunk {
        final PrintWriter out;final float[] density;final int[] remaining;
        FixtureNoiseChunk(RandomState random,NoiseGeneratorSettings settings,PrintWriter out,float[] density,int[] remaining) {
            super(0,random,0,0,settings.noiseSettings(),new Beardifier(new it.unimi.dsi.fastutil.objects.ObjectArrayList<Beardifier.Rigid>().iterator(),new it.unimi.dsi.fastutil.objects.ObjectArrayList<net.minecraft.world.level.levelgen.structure.pools.JigsawJunction>().iterator()),settings,(x,y,z)->new Aquifer.FluidStatus(settings.seaLevel(),settings.defaultFluid()),Blender.empty());
            this.out=out;this.density=density;this.remaining=remaining;
        }
        @Override public int preliminarySurfaceLevel(int x,int z) {
            out.println("density query "+x+" 0 "+z);
            if(remaining[0]==0)throw new IllegalStateException("fixture density failure");
            if(remaining[0]>0)remaining[0]--;
            return Mth.floor(density[0]);
        }
    }
    @SuppressWarnings("unchecked")
    private static void fixture(JsonObject f,PrintWriter out) throws Exception {
        long seed=f.get("seed").getAsLong();boolean legacy=f.get("legacy").getAsBoolean();
        if(f.has("library_json"))for(var value:f.getAsJsonArray("library_json")) {
            var parsed=SurfaceRules.RuleSource.CODEC.parse(ops,JsonParser.parseString(value.getAsString())).result();
            out.println("rule decode "+(parsed.isPresent()?"ok":"error"));
        }
        // 1.21.5 SurfaceSystem.getSeaLevel comes from the noise settings (which
        // the generation context also derives from the fixture's context).
        int seaLevel=f.getAsJsonArray("context").get(2).getAsInt();
        var zero=DensityFunctions.zero();
        var settings=new NoiseGeneratorSettings(new NoiseSettings(-64,384,1,2),Blocks.STONE.defaultBlockState(),Blocks.WATER.defaultBlockState(),new NoiseRouter(zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero),SurfaceRules.state(Blocks.STONE.defaultBlockState()),List.of(),seaLevel,false,false,false,legacy);
        var random=RandomState.create(settings,noises,seed);var system=random.surfaceSystem();
        int[] depth={0};float[] secondary={0};
        if(!f.has("real_noise")||!f.get("real_noise").getAsBoolean()) {
            var noiseField=RandomState.class.getDeclaredField("noiseIntances");noiseField.setAccessible(true);
            var noiseCache=(Map<ResourceKey<NormalNoise.NoiseParameters>,NormalNoise>)noiseField.get(random);
            for(var key:noises.registryKeySet())noiseCache.put(key,fakeNoise((x,y,z)->{out.println("noise query "+key.location()+" "+(int)x+" "+(int)y+" "+(int)z);return secondary[0];}));
        }
        var secondaryField=SurfaceSystem.class.getDeclaredField("surfaceSecondaryNoise");secondaryField.setAccessible(true);
        secondaryField.set(system,fakeNoise((x,y,z)->{if(y!=0)throw new AssertionError("unexpected secondary Y");out.println("secondary query "+(int)x+" "+(int)z);return secondary[0];}));
        var getContext=VanillaAnchorOracle.class.getDeclaredMethod("context",JsonObject.class);getContext.setAccessible(true);
        var generation=(WorldGenerationContext)getContext.invoke(null,f);
        String[] currentBiome={"minecraft:plains"};
        Function<BlockPos,Holder<Biome>> biomeGetter=pos->{
            out.println("biome query "+pos.getX()+" "+pos.getY()+" "+pos.getZ());
            if(currentBiome[0]==null)return null;
            if(currentBiome[0].equals("#throw"))throw new IllegalStateException("fixture biome lookup failure");
            return biome(currentBiome[0]);
        };
        Set<Holder<Biome>> possible=null;
        if(f.has("possible_biomes")&&!f.get("possible_biomes").isJsonNull()){possible=new HashSet<>();for(var name:f.getAsJsonArray("possible_biomes"))possible.add(biome(name.getAsString()));}
        float[] density={0};int[] remaining={-1};
        // 1.21.5 SurfaceRules.SteepMaterialCondition reads WORLD_SURFACE_WG
        // heightmap neighbours; expose the fixture's gradient through that
        // heightmap (the 26.3 Context carried gradient fields instead).
        int[] steep={0,0,0,0};
        var chunk=new ProtoChunk(new ChunkPos(0,0),UpgradeData.EMPTY,LevelHeightAccessor.create(-64,384),Compat1215.plainsOnly(),null){
            @Override public int getHeight(Heightmap.Types type,int x,int z) {
                if(type==Heightmap.Types.WORLD_SURFACE_WG) {
                    int gradientX=steep[0],gradientZ=steep[1],lx=steep[2],lz=steep[3];
                    int f=(gradientX<=-4 && x==Math.max(lx-1,0))?4:0;
                    int g=(gradientZ>=4 && z==Math.min(lz+1,15))?4:0;
                    return f+g;
                }
                return super.getHeight(type,x,z);
            }
        };
        var noiseChunk=new FixtureNoiseChunk(random,settings,out,density,remaining);
        var context=CONTEXT_CTOR.newInstance(system,random,chunk,noiseChunk,biomeGetter,biomes,generation);
        var conditions=new ArrayList<ConditionEvaluator>();
        for(var c:f.getAsJsonArray("conditions")) {
            try {
                var value=condition(c);out.println("runtime "+encode(value));
                conditions.add(compileCondition(value,context));
            } catch(RuntimeException error){out.println("runtime error");}
        }
        if(f.has("json"))for(var c:f.getAsJsonArray("json")) {
            var value=SurfaceRules.ConditionSource.CODEC.parse(ops,JsonParser.parseString(c.getAsString())).result();
            if(value.isEmpty())out.println("decode error");else {out.println("decode "+encode(value.get()));try{conditions.add(compileCondition(value.get(),context));}catch(RuntimeException error){out.println("compile error");}}
        }
        var rules=new ArrayList<RuleEvaluator>();
        if(f.has("rules"))for(var r:f.getAsJsonArray("rules")) {
            try {rules.add(compileRule(rule(r),context));}catch(RuntimeException error){rules.add((x,y,z)->{throw error;});}
        }
        if(ruleDefinitions!=null)for(var name:f.getAsJsonArray("library_rules")) {
            var source=ruleDefinitions.get(name.getAsString());
            if(source==null)rules.add((x,y,z)->{throw new IllegalArgumentException("missing rule");});
            else {try{rules.add(compileRule(source,context));}catch(RuntimeException error){rules.add((x,y,z)->{throw error;});}}
        }
        int lastX=0,lastZ=0;
        for(var item:f.getAsJsonArray("ops")) {
            var op=item.getAsJsonArray();switch(op.get(0).getAsString()) {
                case "ore_input"->{}
                case "density"->{density[0]=Float.intBitsToFloat(Integer.parseUnsignedInt(op.get(1).getAsString(),16));remaining[0]=op.get(2).getAsInt();}
                case "minimum"->{try{out.println("minimum "+GET_MIN_SURFACE.invoke(context));}catch(ReflectiveOperationException|RuntimeException error){out.println("minimum error");}}
                case "biome"->currentBiome[0]=op.get(1).isJsonNull()?null:op.get(1).getAsString();
                case "rule"->{try{rules.add(compileRule(rule(op.get(1)),context));out.println("rule added "+(rules.size()-1));}catch(RuntimeException error){out.println("rule compile error");}}
                case "apply"->{for(int i=0;i<rules.size();i++){
                    try{var value=rules.get(i).tryApply(op.get(1).getAsInt(),op.get(2).getAsInt(),op.get(3).getAsInt());out.println("rule "+i+" "+(value==null?"none":Integer.toString(label(value))));}
                    catch(RuntimeException error){out.println("rule "+i+" error");}
                }}
                case "input"->{depth[0]=op.get(1).getAsInt();secondary[0]=Float.intBitsToFloat(Integer.parseUnsignedInt(op.get(2).getAsString(),16));}
                case "xz"->{lastX=op.get(1).getAsInt();lastZ=op.get(2).getAsInt();UPDATE_XZ.invoke(context,lastX,lastZ);SURFACE_DEPTH.setInt(context,depth[0]);steep[2]=lastX&15;steep[3]=lastZ&15;steep[0]=op.size()>3?op.get(3).getAsInt():0;steep[1]=op.size()>4?op.get(4).getAsInt():0;}
                case "y"->UPDATE_Y.invoke(context,op.get(1).getAsInt(),op.get(2).getAsInt(),op.get(3).getAsInt(),lastX,op.get(4).getAsInt(),lastZ);
                case "add"->{try{conditions.add(compileCondition(condition(op.get(1)),context));out.println("added "+(conditions.size()-1));}catch(RuntimeException error){out.println("add error");}}
                case "eval"->{if(op.size()==1){for(int i=0;i<conditions.size();i++)out.println("eval "+i+" "+test(conditions.get(i)));}else{for(var i:op.get(1).getAsJsonArray())out.println("eval "+i.getAsInt()+" "+test(conditions.get(i.getAsInt())));}}
                case "secondary"->{try{out.println("secondary "+Long.toUnsignedString(Double.doubleToLongBits((Double)GET_SURFACE_SECONDARY.invoke(context)),16));}catch(java.lang.reflect.InvocationTargetException error){throw rethrow(error.getCause());}}
                default->throw new AssertionError("unknown operation "+op);
            }
        }
    }
    @SuppressWarnings("unchecked")
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();
        BLOCKS=Arrays.stream(new String[]{"terracotta","orange_terracotta","yellow_terracotta","brown_terracotta","red_terracotta","white_terracotta","light_gray_terracotta","stone","air","water"}).map(name->BuiltInRegistries.BLOCK.getValue(ResourceLocation.withDefaultNamespace(name)).defaultBlockState()).toArray(BlockState[]::new);
        Path dir=Path.of(args[1]);noises=new MappedRegistry<>(Registries.NOISE,Lifecycle.stable());
        var noiseDefinitions=JsonParser.parseString(Files.readString(dir.resolve("noises.json"))).getAsJsonObject();
        for(var e:noiseDefinitions.entrySet())noises.register(ResourceKey.create(Registries.NOISE,ResourceLocation.parse(e.getKey())),NormalNoise.NoiseParameters.DIRECT_CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(e.getValue().getAsString())).getOrThrow(),RegistrationInfo.BUILT_IN);
        noises.freeze();ops=conditionOps();loadBiomes(dir);loadConditions(dir);loadRules(dir);
        try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt"),StandardCharsets.UTF_8))) {
            for(var name:new TreeSet<>(definitions.keySet()))out.println("registry "+name+" "+encode(definitions.get(name)));
            for(String line:Files.readAllLines(dir.resolve("inputs.txt")))fixture(JsonParser.parseString(line).getAsJsonObject(),out);
        }
    }
    @FunctionalInterface
    interface ConditionEvaluator {boolean test();}
    @FunctionalInterface
    interface RuleEvaluator {BlockState tryApply(int blockX,int blockY,int blockZ);}
}
