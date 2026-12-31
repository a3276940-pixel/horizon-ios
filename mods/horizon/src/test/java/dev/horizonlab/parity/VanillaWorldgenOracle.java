package dev.horizonlab.parity;

import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.serialization.Codec;
import com.mojang.serialization.JsonOps;
import it.unimi.dsi.fastutil.doubles.DoubleList;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.HolderOwner;
import net.minecraft.core.MappedRegistry;
import net.minecraft.core.RegistrationInfo;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.RegistryOps;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.KeyDispatchDataCodec;
import net.minecraft.util.Mth;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.levelgen.Aquifer;
import net.minecraft.world.level.levelgen.Beardifier;
import net.minecraft.world.level.levelgen.DensityFunction;
import net.minecraft.world.level.levelgen.DensityFunctions;
import net.minecraft.world.level.levelgen.LegacyRandomSource;
import net.minecraft.world.level.levelgen.NoiseChunk;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.NoiseRouter;
import net.minecraft.world.level.levelgen.NoiseSettings;
import net.minecraft.world.level.levelgen.Noises;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.SurfaceRules;
import net.minecraft.world.level.levelgen.XoroshiroRandomSource;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.synth.NormalNoise;

/** Original JSON transport; decoding and evaluation use vanilla classes. */
public final class VanillaWorldgenOracle {
    private static java.util.Map<net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterList.Preset,net.minecraft.world.level.biome.Climate.ParameterList<net.minecraft.resources.ResourceKey<net.minecraft.world.level.biome.Biome>>> biomePresets;
    private static String densityFixturePath;
    private static RegistryOps<JsonElement> densityFixtureOps;
    private static final java.util.Map<Class<?>,java.lang.reflect.Method> FITNESS_METHODS=new java.util.HashMap<>();
    private static void registryProbe(String path,long seed,boolean legacy,boolean optimized,String setting,PrintWriter out) throws Exception {
        registryProbe(path,seed,legacy,optimized,setting,null,out);
    }
    @SuppressWarnings("unchecked")
    private static RegistryOps<JsonElement> createOps(MappedRegistry<NormalNoise.NoiseParameters> noises,HolderGetter<NormalNoise.NoiseParameters> noiseGetter,MappedRegistry<DensityFunction> densities,HolderGetter<DensityFunction> densityGetter) {
        return RegistryOps.create(JsonOps.INSTANCE,new RegistryOps.RegistryInfoLookup() {
            @SuppressWarnings("unchecked")
            public <T> java.util.Optional<RegistryOps.RegistryInfo<T>> lookup(ResourceKey<? extends net.minecraft.core.Registry<? extends T>> key) {
                if(key.equals(Registries.NOISE))return java.util.Optional.of(new RegistryOps.RegistryInfo<>((HolderOwner<T>)(Object)noises,(HolderGetter<T>)(Object)noiseGetter,noises.registryLifecycle()));
                if(key.equals(Registries.DENSITY_FUNCTION))return java.util.Optional.of(new RegistryOps.RegistryInfo<>((HolderOwner<T>)(Object)densities,(HolderGetter<T>)(Object)densityGetter,densities.registryLifecycle()));
                if(key.equals(Registries.BLOCK))return java.util.Optional.of(RegistryOps.RegistryInfo.fromRegistryLookup((HolderLookup.RegistryLookup<T>)(Object)BuiltInRegistries.BLOCK));
                if(key.equals(Registries.FLUID))return java.util.Optional.of(RegistryOps.RegistryInfo.fromRegistryLookup((HolderLookup.RegistryLookup<T>)(Object)BuiltInRegistries.FLUID));
                return java.util.Optional.empty();
            }
        });
    }
    private static void collectDensityFunctions(Object obj,java.util.IdentityHashMap<Object,Object> seen,List<DensityFunction> out,int depth) {
        if(obj==null||depth>10000)return;
        if(obj instanceof Number||obj instanceof CharSequence||obj instanceof Boolean||obj instanceof java.util.Map||obj instanceof java.util.Set||obj instanceof java.util.Collection && !(obj instanceof List))return;
        if(obj instanceof net.minecraft.core.Registry<?>||obj instanceof HolderLookup<?>)return;
        if(seen.put(obj,obj)!=null)return;
        if(obj instanceof DensityFunction function)out.add(function);
        if(obj instanceof Holder<?> holder) {
            try {collectDensityFunctions(holder.value(),seen,out,depth+1);}catch(RuntimeException ignored){}
            return;
        }
        if(obj instanceof List<?> list) {for(var value:list)collectDensityFunctions(value,seen,out,depth+1);return;}
        if(obj instanceof java.util.Optional<?> optional) {optional.ifPresent(value->collectDensityFunctions(value,seen,out,depth+1));return;}
        if(obj.getClass().isArray()) {
            if(obj.getClass().getComponentType()==DensityFunction.class)for(var value:(Object[])obj)collectDensityFunctions(value,seen,out,depth+1);
            return;
        }
        String name=obj.getClass().getName();
        if(obj instanceof DensityFunction||name.startsWith("net.minecraft.world.level.levelgen.DensityFunctions")||name.startsWith("net.minecraft.util.CubicSpline")||name.contains("DensityFunctions$Spline")||name.contains("Coordinate")) {
            for(var field:allFields(obj.getClass())) {
                if(java.lang.reflect.Modifier.isStatic(field.getModifiers()))continue;
                try {field.setAccessible(true);collectDensityFunctions(field.get(obj),seen,out,depth+1);}catch(ReflectiveOperationException|RuntimeException ignored){}
            }
        }
    }
    private static List<java.lang.reflect.Field> allFields(Class<?> type) {
        var fields=new java.util.ArrayList<java.lang.reflect.Field>();
        for(Class<?> current=type;current!=null&&current!=Object.class;current=current.getSuperclass())fields.addAll(List.of(current.getDeclaredFields()));
        return fields;
    }
    private static double doubleField(Object object,String name) throws ReflectiveOperationException {
        var field=object.getClass().getDeclaredField(name);field.setAccessible(true);return field.getDouble(object);
    }
    private static int scaleAxes(Object function) throws ReflectiveOperationException {
        int axes=doubleField(function,"xzScale")!=0.0?5:0;
        if(doubleField(function,"yScale")!=0.0)axes|=2;
        return axes;
    }
    private static boolean isLeaf(String name) {
        return name.endsWith("DensityFunctions$Constant")||name.endsWith("DensityFunctions$YClampedGradient")
            ||name.endsWith("DensityFunctions$EndIslandDensityFunction")
            ||name.endsWith("DensityFunctions$BlendAlpha")||name.endsWith("DensityFunctions$BlendOffset")
            ||name.endsWith("DensityFunctions$BeardifierMarker")
            ||name.endsWith("DensityFunctions$Shift")||name.endsWith("DensityFunctions$ShiftA")||name.endsWith("DensityFunctions$ShiftB")
            ||name.endsWith("DensityFunctions$Noise")||name.endsWith("DensityFunctions$ShiftedNoise")
            ||name.endsWith("DensityFunctions$WeirdScaledSampler")||name.contains("BlendedNoise");
    }
    private static int leafAxes(DensityFunction function) throws ReflectiveOperationException {
        String name=function.getClass().getName();
        if(name.endsWith("DensityFunctions$Constant")||name.endsWith("ConstantFunction"))return 0;
        if(name.endsWith("DensityFunctions$YClampedGradient"))return 2;
        if(name.endsWith("DensityFunctions$EndIslandDensityFunction"))return 5;
        if(name.endsWith("DensityFunctions$BlendAlpha")||name.endsWith("DensityFunctions$BlendOffset"))return 5;
        if(name.endsWith("DensityFunctions$BeardifierMarker"))return 7;
        if(name.endsWith("DensityFunctions$Shift"))return 7;
        if(name.endsWith("DensityFunctions$ShiftA")||name.endsWith("DensityFunctions$ShiftB"))return 5;
        if(name.contains("BlendedNoise"))return 7;
        if(name.endsWith("DensityFunctions$WeirdScaledSampler"))return 7;
        if(name.endsWith("DensityFunctions$Noise")||name.endsWith("DensityFunctions$ShiftedNoise"))return scaleAxes(function);
        return 7;
    }
    private static boolean isConstantSpline(DensityFunction function) throws ReflectiveOperationException {
        if(!function.getClass().getName().endsWith("DensityFunctions$Spline"))return false;
        var field=function.getClass().getDeclaredField("spline");field.setAccessible(true);
        return field.get(function).getClass().getName().endsWith("CubicSpline$Constant");
    }
    private static int domainAxes(DensityFunction function) throws ReflectiveOperationException {
        var seen=new java.util.IdentityHashMap<Object,Object>();var nodes=new java.util.ArrayList<DensityFunction>();
        collectDensityFunctions(function,seen,nodes,0);
        if(nodes.size()<=1)return isConstantSpline(function)?0:leafAxes(function);
        int axes=0;boolean found=false;
        for(var node:nodes) {
            String name=node.getClass().getName();
            if(isLeaf(name)){axes|=leafAxes(node);found=true;}
        }
        return found?axes:(isConstantSpline(function)?0:7);
    }
    private static int countCacheMarkers(DensityFunction function) {
        var seen=new java.util.IdentityHashMap<Object,Object>();var nodes=new java.util.ArrayList<DensityFunction>();
        collectDensityFunctions(function,seen,nodes,0);
        int count=0;
        for(var node:nodes)if(node.getClass().getName().contains("DensityFunctions$Marker"))count++;
        return count;
    }
    private static final class GradientDF implements DensityFunction.SimpleFunction {
        final Direction.Axis axis;final int fromCoordinate,toCoordinate;final double fromValue,toValue;
        GradientDF(Direction.Axis axis,int fromCoordinate,int toCoordinate,double fromValue,double toValue){this.axis=axis;this.fromCoordinate=fromCoordinate;this.toCoordinate=toCoordinate;this.fromValue=fromValue;this.toValue=toValue;}
        public double compute(DensityFunction.FunctionContext ctx) {
            int coordinate=switch(this.axis){case X->ctx.blockX();case Y->ctx.blockY();case Z->ctx.blockZ();};
            return Mth.clampedMap((double)coordinate,this.fromCoordinate,this.toCoordinate,this.fromValue,this.toValue);
        }
        public double minValue(){return Math.min(this.fromValue,this.toValue);}
        public double maxValue(){return Math.max(this.fromValue,this.toValue);}
        public KeyDispatchDataCodec<? extends DensityFunction> codec(){throw new UnsupportedOperationException("fixture gradient");}
    }
    private static DensityFunction decodeDensity(JsonElement value,RegistryOps<JsonElement> ops) {
        if(value!=null&&value.isJsonObject()) {
            var object=value.getAsJsonObject();
            if(object.has("type")) {
                String type=object.get("type").getAsString();
                if(type.equals("gradient")||type.equals("minecraft:gradient")) {
                    String axisName=object.get("axis").getAsString();
                    var axis=switch(axisName){case "x"->Direction.Axis.X;case "y"->Direction.Axis.Y;case "z"->Direction.Axis.Z;default->throw new IllegalArgumentException("axis");};
                    return new GradientDF(axis,object.get("from_coordinate").getAsInt(),object.get("to_coordinate").getAsInt(),object.get("from_value").getAsDouble(),object.get("to_value").getAsDouble());
                }
            }
        }
        var decoded=DensityFunctions.DIRECT_CODEC.parse(ops,value).result();
        if(decoded.isEmpty())throw new IllegalArgumentException("density decode error");
        return decoded.get();
    }
    private static final class TracedDF implements DensityFunction.SimpleFunction {
        final int field;final DensityFunction delegate;final java.util.List<String> events;final int[] calls;final int[] fail;
        TracedDF(int field,DensityFunction delegate,java.util.List<String> events,int[] calls,int[] fail){this.field=field;this.delegate=delegate;this.events=events;this.calls=calls;this.fail=fail;}
        private void enter(DensityFunction.FunctionContext ctx) {
            this.events.add("sample "+this.field+" value "+ctx.blockX()+" "+ctx.blockY()+" "+ctx.blockZ());
            int call=++this.calls[0];
            if(this.fail!=null&&this.fail[0]==this.field&&this.fail[1]==call){this.events.add("sample failure "+this.field);throw new IllegalStateException("injected sampler failure");}
        }
        public double compute(DensityFunction.FunctionContext ctx) {
            enter(ctx);
            try {double value=this.delegate.compute(ctx);this.events.add("value "+bits(value));return value;}
            catch(IllegalArgumentException|IllegalStateException error){this.events.add("value error");throw error;}
        }
        double[] sampleVolume(int[] sizes,int[] minimum,int[] steps) {
            this.events.add("sample "+this.field+" volume "+sizes[0]+" "+sizes[1]+" "+sizes[2]+" "+minimum[0]+" "+minimum[1]+" "+minimum[2]+" "+steps[0]+" "+steps[1]+" "+steps[2]);
            int call=++this.calls[0];
            if(this.fail!=null&&this.fail[0]==this.field&&this.fail[1]==call){this.events.add("sample failure "+this.field);throw new IllegalStateException("injected sampler failure");}
            int count=Math.multiplyExact(Math.multiplyExact(sizes[0],sizes[1]),sizes[2]);
            double[] output=new double[count];
            boolean ok=true;
            try {
                int index=0;
                for(int z=0;z<sizes[2];z++)for(int x=0;x<sizes[0];x++)for(int y=0;y<sizes[1];y++) {
                    int bx=minimum[0]+x*steps[0],by=minimum[1]+y*steps[1],bz=minimum[2]+z*steps[2];
                    output[index++]=this.delegate.compute(new DensityFunction.SinglePointContext(bx,by,bz));
                }
            }catch(RuntimeException error){ok=false;}
            this.events.add("sample volume "+(ok?"ok":"error"));
            for(double value:output)this.events.add("sample cell "+bits(value));
            if(!ok)throw new IllegalStateException("injected volume failure");
            return output;
        }
        public double minValue(){return this.delegate.minValue();}
        public double maxValue(){return this.delegate.maxValue();}
        public KeyDispatchDataCodec<? extends DensityFunction> codec(){return this.delegate.codec();}
    }
    private static final class ExclusionSource {
        final DensityFunction exclusion;long key=Long.MIN_VALUE;double value;
        ExclusionSource(DensityFunction exclusion){this.exclusion=exclusion;}
        void reset(){this.key=Long.MIN_VALUE;}
        double sample(DensityFunction.FunctionContext ctx) {
            long current=BlockPos.asLong(ctx.blockX(),ctx.blockY(),ctx.blockZ());
            if(current!=this.key){this.key=current;this.value=this.exclusion.compute(ctx)>0.0?1.0:0.0;}
            return this.value;
        }
    }
    private static final class ExclusionSide implements DensityFunction.SimpleFunction {
        final ExclusionSource source;final boolean erosion;
        ExclusionSide(ExclusionSource source,boolean erosion){this.source=source;this.erosion=erosion;}
        public double compute(DensityFunction.FunctionContext ctx){return this.source.sample(ctx)>0.0?(this.erosion?-1.0:1.0):0.0;}
        public double minValue(){return this.erosion?-1.0:0.0;}
        public double maxValue(){return this.erosion?0.0:1.0;}
        public KeyDispatchDataCodec<? extends DensityFunction> codec(){throw new UnsupportedOperationException("exclusion adapter");}
    }
    private static final class PrelimNoiseChunk extends NoiseChunk {
        final DensityFunction surfaceLevel;
        final java.util.Map<Long,Integer> surfaceCache=new java.util.HashMap<>();
        int skipAboveY=Integer.MAX_VALUE;
        PrelimNoiseChunk(RandomState random,NoiseGeneratorSettings settings,DensityFunction surfaceLevel,Beardifier beard,Aquifer.FluidPicker picker) {
            super(0,random,0,0,settings.noiseSettings(),beard,settings,picker,Blender.empty());
            this.surfaceLevel=surfaceLevel;
        }
        static long pack(int x,int z){return ((long)x&0xffffffffL)|(((long)z&0xffffffffL)<<32);}
        void precompute(int[] sizes,int[] minimum,int[] steps) {
            int lowX=minimum[0],lowY=minimum[1],lowZ=minimum[2];
            int highX=lowX+sizes[0]*steps[0]-1;
            int highY=lowY+sizes[1]*steps[1]-1;
            int highZ=lowZ+sizes[2]*steps[2]-1;
            int minGridX=(lowX-5)>>4;
            int minGridY=Math.floorDiv(lowY+1,12)-1;
            int minGridZ=(lowZ-5)>>4;
            int maxGridX=((highX-5)>>4)+1;
            int maxGridZ=((highZ-5)>>4)+1;
            int minBlockX=minGridX<<4,minBlockZ=minGridZ<<4;
            int maxBlockX=(maxGridX<<4)+9,maxBlockZ=(maxGridZ<<4)+9;
            int lowQX=minBlockX>>2,lowQZ=minBlockZ>>2;
            int highQX=maxBlockX>>2,highQZ=maxBlockZ>>2;
            int sx=highQX-lowQX+1,sz=highQZ-lowQZ+1;
            if(sx<=0||sz<=0||(long)sx*sz>2097152)throw new IllegalStateException("aquifer grid invalid");
            int[] volumeSizes={sx,1,sz};
            int[] volumeMinimum={lowQX<<2,0,lowQZ<<2};
            int[] volumeSteps={4,1,4};
            double[] values=((TracedDF)this.surfaceLevel).sampleVolume(volumeSizes,volumeMinimum,volumeSteps);
            int maximum=Integer.MIN_VALUE;
            for(int z=0;z<sz;z++)for(int x=0;x<sx;x++) {
                int value=Mth.floor(values[x+z*sx]);
                this.surfaceCache.put(pack((lowQX+x)<<2,(lowQZ+z)<<2),value);
                if(value>maximum)maximum=value;
            }
            int maxSurface=maximum+8;
            int skipGrid=Math.floorDiv(maxSurface+12,12)+1;
            this.skipAboveY=skipGrid*12+11-1;
        }
        @Override public int preliminarySurfaceLevel(int x,int z) {
            int qx=net.minecraft.core.QuartPos.toBlock(net.minecraft.core.QuartPos.fromBlock(x));
            int qz=net.minecraft.core.QuartPos.toBlock(net.minecraft.core.QuartPos.fromBlock(z));
            long key=pack(qx,qz);
            Integer cached=this.surfaceCache.get(key);
            if(cached!=null)return cached;
            int value=Mth.floor(this.surfaceLevel.compute(new DensityFunction.SinglePointContext(qx,0,qz)));
            this.surfaceCache.put(key,value);
            return value;
        }
    }
    private static void registryProbe(String path,long seed,boolean legacy,boolean optimized,String setting,String aquiferFixture,PrintWriter out) throws Exception {
        var bundle=JsonParser.parseString(Files.readString(Path.of(path))).getAsJsonObject();
        var noises=new MappedRegistry<NormalNoise.NoiseParameters>(Registries.NOISE,com.mojang.serialization.Lifecycle.stable());
        var densities=new MappedRegistry<DensityFunction>(Registries.DENSITY_FUNCTION,com.mojang.serialization.Lifecycle.stable());
        var noiseLookup=noises.createRegistrationLookup();var densityLookup=densities.createRegistrationLookup();
        var ops=createOps(noises,noiseLookup,densities,densityLookup);
        for(var entry:bundle.getAsJsonObject("noises").entrySet()) {
            var key=ResourceKey.create(Registries.NOISE,ResourceLocation.parse(entry.getKey()));
            var noise=NormalNoise.NoiseParameters.DIRECT_CODEC.parse(ops,JsonParser.parseString(entry.getValue().getAsString())).getOrThrow();
            noises.register(key,noise,RegistrationInfo.BUILT_IN);
        }
        noises.freeze();
        java.util.Map<String,DensityFunction> functions=new java.util.TreeMap<>();
        for(var entry:bundle.getAsJsonObject("densities").entrySet()) {
            var key=ResourceKey.create(Registries.DENSITY_FUNCTION,ResourceLocation.parse(entry.getKey()));
            var function=DensityFunctions.DIRECT_CODEC.parse(ops,JsonParser.parseString(entry.getValue().getAsString())).getOrThrow();
            densities.register(key,function,RegistrationInfo.BUILT_IN);functions.put(entry.getKey(),function);
        }
        densities.freeze();
        ops=createOps(noises,noises,densities,densities);
        var zero=DensityFunctions.zero();
        var settingsJson=setting!=null?JsonParser.parseString(bundle.getAsJsonObject("settings").get(setting).getAsString()).getAsJsonObject():null;
        NoiseGeneratorSettings settings=null;NoiseRouter router=new NoiseRouter(zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero);
        if(setting!=null) {
            settings=NoiseGeneratorSettings.DIRECT_CODEC.parse(ops,settingsJson).getOrThrow();
            router=settings.noiseRouter();
        }
        if(aquiferFixture!=null) {
            var fixture=JsonParser.parseString(aquiferFixture).getAsJsonObject();
            var configJson=fixture.has("config")?JsonParser.parseString(fixture.get("config").getAsString()):settingsJson==null?null:settingsJson.get("aquifers");
            if(configJson==null||!configJson.isJsonObject()){out.println("aquifer config error");return;}
            noiseAquiferProbe(fixture,configJson.getAsJsonObject(),ops,noises,seed,legacy,out);return;
        }
        NoiseGeneratorSettings baseSettings=settings;
        if(baseSettings==null)baseSettings=new NoiseGeneratorSettings(new NoiseSettings(-64,384,1,2),Blocks.STONE.defaultBlockState(),Blocks.WATER.defaultBlockState(),router,SurfaceRules.state(Blocks.STONE.defaultBlockState()),List.of(),63,false,false,false,legacy);
        var state=RandomState.create(baseSettings,noises,seed);
        if(setting!=null) {
            router=state.router();
            functions=new java.util.LinkedHashMap<>();
            functions.put("temperature",router.temperature());functions.put("vegetation",router.vegetation());
            functions.put("continents",router.continents());functions.put("erosion",router.erosion());
            functions.put("depth",router.depth());functions.put("ridges",router.ridges());
            functions.put("chunk_surface_level",router.initialDensityWithoutJaggedness());functions.put("final_density",router.finalDensity());
        }
        DensityFunction.Visitor wiring;
        try {
            var randomField=RandomState.class.getDeclaredField("random");randomField.setAccessible(true);
            var positional=(net.minecraft.world.level.levelgen.PositionalRandomFactory)randomField.get(state);
            var wrapped=new java.util.HashMap<DensityFunction,DensityFunction>();
            wiring=new DensityFunction.Visitor() {
                public DensityFunction.NoiseHolder visitNoise(DensityFunction.NoiseHolder holder) {
                    var data=holder.noiseData();
                    if(holder.noise()!=null)return holder;
                    if(legacy) {
                        if(data.is(Noises.TEMPERATURE))return new DensityFunction.NoiseHolder(data,NormalNoise.createLegacyNetherBiome(new LegacyRandomSource(seed),new NormalNoise.NoiseParameters(-7,1.0,1.0)));
                        if(data.is(Noises.VEGETATION))return new DensityFunction.NoiseHolder(data,NormalNoise.createLegacyNetherBiome(new LegacyRandomSource(seed+1L),new NormalNoise.NoiseParameters(-7,1.0,1.0)));
                        if(data.is(Noises.SHIFT))return new DensityFunction.NoiseHolder(data,NormalNoise.create(positional.fromHashOf(Noises.SHIFT.location()),new NormalNoise.NoiseParameters(0,0.0)));
                    }
                    return new DensityFunction.NoiseHolder(data,state.getOrCreateNoise(data.unwrapKey().orElseThrow()));
                }
                public DensityFunction apply(DensityFunction function) {
                    return wrapped.computeIfAbsent(function,f->{
                        if(f instanceof net.minecraft.world.level.levelgen.synth.BlendedNoise blended) {
                            var rnd=legacy?new LegacyRandomSource(seed):positional.fromHashOf(ResourceLocation.withDefaultNamespace("terrain"));
                            return blended.withNewRandom(rnd);
                        }
                        if(f.getClass().getName().endsWith("EndIslandDensityFunction")) {
                            try {var ctor=f.getClass().getDeclaredConstructor(long.class);ctor.setAccessible(true);return (DensityFunction)ctor.newInstance(seed);}catch(ReflectiveOperationException error){return f;}
                        }
                        return f;
                    });
                }
            };
        } catch(ReflectiveOperationException error){throw new IllegalStateException(error);}
        out.println(setting==null?"registry "+functions.size():"router "+setting+" "+functions.size());
        int cacheTotal=0;
        for(var entry:functions.entrySet()) {
            var function=setting==null?entry.getValue().mapAll(wiring):entry.getValue();
            out.printf("entry %s %s %s %d%n",entry.getKey(),bits(function.minValue()),bits(function.maxValue()),domainAxes(function));
            if(optimized)cacheTotal+=countCacheMarkers(function);
            out.println("compile ok "+cacheTotal);
            int[][] points={{0,0,0},{-17,-64,32},{30000000,319,-30000000},{1,-1,-1}};
            for(var point:points)out.println("density "+bits(function.compute(new DensityFunction.SinglePointContext(point[0],point[1],point[2]))));
            int[][] origins={{-17,-64,32},{-16,-64,32},{-17,0,32}},steps={{1,1,1},{4,8,4},{4,1,4}},extents={{2,9,2},{2,9,2},{3,1,2}};
            for(int v=0;v<(setting==null?2:3);v++) {
                int size=extents[v][0]*extents[v][1]*extents[v][2];
                var buffer=new double[size];
                for(int repeat=0;repeat<2;repeat++) {
                    String status="ok";
                    try {
                        int index=0;
                        for(int z=0;z<extents[v][2];z++)for(int x=0;x<extents[v][0];x++)for(int y=0;y<extents[v][1];y++) {
                            int blockX=origins[v][0]+x*steps[v][0],blockY=origins[v][1]+y*steps[v][1],blockZ=origins[v][2]+z*steps[v][2];
                            buffer[index++]=function.compute(new DensityFunction.SinglePointContext(blockX,blockY,blockZ));
                        }
                    }catch(IllegalArgumentException|IllegalStateException error){status="error";}
                    out.println("volume "+status);for(int i=0;i<buffer.length;i++)out.println("cell "+bits(buffer[i]));
                }
            }
        }
        if(setting!=null) {
            var climate=state.sampler();
            out.println("climate caches "+cacheTotal);
            int[][] positions={{0,0,0},{-5,-16,8},{7500000,79,-7500000},{Integer.MIN_VALUE,Integer.MAX_VALUE,-1},{536870912,-536870913,17},{-4,0,8}};
            for(var position:positions) {
                var point=climate.sample(position[0],position[1],position[2]);
                out.printf("climate %d %d %d %d %d %d 0%n",point.temperature(),point.humidity(),point.continentalness(),point.erosion(),point.depth(),point.weirdness());
            }
            if(biomePresets==null)biomePresets=net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterList.knownPresets();
            var presets=new java.util.TreeMap<String,net.minecraft.world.level.biome.Climate.ParameterList<ResourceKey<net.minecraft.world.level.biome.Biome>>>();
            biomePresets.forEach((preset,list)->presets.put(preset.id().toString(),list));
            for(var preset:presets.entrySet()) {
                var biomes=new MappedRegistry<net.minecraft.world.level.biome.Biome>(Registries.BIOME,com.mojang.serialization.Lifecycle.stable());
                var lookup=biomes.createRegistrationLookup();
                var entries=new java.util.ArrayList<com.mojang.datafixers.util.Pair<net.minecraft.world.level.biome.Climate.ParameterPoint,Holder<net.minecraft.world.level.biome.Biome>>>();
                for(var entry:preset.getValue().values())entries.add(com.mojang.datafixers.util.Pair.of(entry.getFirst(),lookup.getOrThrow(entry.getSecond())));
                var source=net.minecraft.world.level.biome.MultiNoiseBiomeSource.createFromList(new net.minecraft.world.level.biome.Climate.ParameterList<>(entries));
                out.println("biomes "+preset.getKey()+" "+entries.size());
                for(var position:positions)out.println("biome "+source.getNoiseBiome(position[0],position[1],position[2],climate).unwrapKey().orElseThrow().location());
                int[][] minima={{-5,-16,8},{-4,-16,8},{Integer.MAX_VALUE-1,Integer.MIN_VALUE,-1}},extents={{3,4,2},{3,4,2},{2,2,2}};
                for(int v=0;v<3;v++) {
                    var min=minima[v];var size=extents[v];
                    var queries=new java.util.ArrayList<int[]>();
                    for(int z=0;z<size[2];z++)for(int x=0;x<size[0];x++)for(int y=0;y<size[1];y++)queries.add(new int[]{min[0]+x,min[1]+y,min[2]+z});
                    var forward=new java.util.ArrayList<>(queries);var reverse=new java.util.ArrayList<>(queries);java.util.Collections.reverse(reverse);queries.addAll(reverse);queries.addAll(forward.subList(0,3));
                    for(var position:queries)out.println("biomecell "+source.getNoiseBiome(position[0],position[1],position[2],climate).unwrapKey().orElseThrow().location());
                }
            }
        }
    }
    private static void leafOrder(Object node,PrintWriter out) throws Exception {
        try {
            var value=node.getClass().getDeclaredField("value");value.setAccessible(true);out.println("leaf "+value.get(node));
        } catch(NoSuchFieldException e) {
            var children=node.getClass().getDeclaredField("children");children.setAccessible(true);
            for(var child:(Object[])children.get(node))leafOrder(child,out);
        }
    }
    private static long fitness(net.minecraft.world.level.biome.Climate.ParameterPoint point,net.minecraft.world.level.biome.Climate.TargetPoint target) throws Exception {
        var method=FITNESS_METHODS.computeIfAbsent(point.getClass(),type->{try{var value=type.getDeclaredMethod("fitness",net.minecraft.world.level.biome.Climate.TargetPoint.class);value.setAccessible(true);return value;}catch(ReflectiveOperationException error){throw new IllegalStateException(error);}});
        return (Long)method.invoke(point,target);
    }
    @SuppressWarnings("unchecked")
    private static void indexProbe(int branching,String json,PrintWriter out) throws Exception {
        var input=JsonParser.parseString(json).getAsJsonObject();
        var entries=new java.util.ArrayList<com.mojang.datafixers.util.Pair<net.minecraft.world.level.biome.Climate.ParameterPoint,Integer>>();
        for(var raw:input.getAsJsonArray("entries")) {
            var entry=raw.getAsJsonObject();var coordinates=entry.getAsJsonArray("coordinates");
            var p=new net.minecraft.world.level.biome.Climate.Parameter[6];
            for(int i=0;i<6;i++){var coord=coordinates.get(i).getAsJsonArray();p[i]=new net.minecraft.world.level.biome.Climate.Parameter(coord.get(0).getAsLong(),coord.get(1).getAsLong());}
            entries.add(com.mojang.datafixers.util.Pair.of(new net.minecraft.world.level.biome.Climate.ParameterPoint(p[0],p[1],p[2],p[3],p[4],p[5],entry.get("offset").getAsLong()),entries.size()));
        }
        if(branching<2 || branching>32){out.println("index error");return;}
        net.minecraft.world.level.biome.Climate.ParameterList<Integer> index;
        try{index=new net.minecraft.world.level.biome.Climate.ParameterList<>(entries);}
        catch(IllegalArgumentException|IllegalStateException error){out.println("index error");return;}
        var indexField=index.getClass().getDeclaredField("index");indexField.setAccessible(true);var tree=indexField.get(index);
        var rootField=tree.getClass().getDeclaredField("root");rootField.setAccessible(true);
        var lastField=tree.getClass().getDeclaredField("lastResult");lastField.setAccessible(true);var last=(ThreadLocal<Object>)lastField.get(tree);
        out.println("index ok "+entries.size());leafOrder(rootField.get(tree),out);
        for(var target:input.getAsJsonArray("targets")) {
            var values=target.getAsJsonArray();var point=new net.minecraft.world.level.biome.Climate.TargetPoint(values.get(0).getAsLong(),values.get(1).getAsLong(),values.get(2).getAsLong(),values.get(3).getAsLong(),values.get(4).getAsLong(),values.get(5).getAsLong());
            int brute=index.findValueBruteForce(point);out.println("brute "+brute+" "+fitness(entries.get(brute).getFirst(),point));
            try{int found=index.findValue(point);out.println("cached "+found+" "+fitness(entries.get(found).getFirst(),point));}
            catch(NullPointerException e){out.println("cached error");}
            var previous=last.get();last.remove();
            try{int found=index.findValue(point);out.println("fresh "+found+" "+fitness(entries.get(found).getFirst(),point));}
            catch(NullPointerException e){out.println("fresh error");}
            finally{if(previous==null)last.remove();else last.set(previous);}
        }
    }
    private static void settingsProbe(NoiseSettings settings,PrintWriter out) {
        out.println("settings "+settings.minY()+" "+settings.height());
        int[][] accessors={{-64,384},{0,128},{-2032,4064},{17,15},{2048,16},{Integer.MAX_VALUE,1},{Integer.MIN_VALUE,Integer.MAX_VALUE}};
        for(var accessor:accessors) {
            var clamped=settings.clampToHeightAccessor(LevelHeightAccessor.create(accessor[0],accessor[1]));
            out.println("clamped "+clamped.minY()+" "+clamped.height());
        }
    }
    private static BlockState fluidState(int label) {
        return switch(label) {
            case 0 -> Blocks.WATER.defaultBlockState();
            case 1 -> Blocks.LAVA.defaultBlockState();
            case 2 -> Blocks.AIR.defaultBlockState();
            case 3 -> Blocks.STONE.defaultBlockState();
            case 4 -> Blocks.CAVE_AIR.defaultBlockState();
            case 5 -> Blocks.VOID_AIR.defaultBlockState();
            case 6 -> Blocks.WATER.defaultBlockState().setValue(net.minecraft.world.level.block.LiquidBlock.LEVEL,1);
            case 7 -> Blocks.LAVA.defaultBlockState().setValue(net.minecraft.world.level.block.LiquidBlock.LEVEL,1);
            default -> throw new AssertionError("unknown fluid label");
        };
    }
    private static int fluidLabel(BlockState state) {
        for(int label=0;label<8;label++)if(fluidState(label)==state)return label;
        throw new AssertionError("unknown fluid state");
    }
    private static Aquifer.FluidPicker fluidPicker(int sea,int label,PrintWriter out,List<String> events) {
        var empty=new Aquifer.FluidStatus(-4064,fluidState(2));
        var lava=new Aquifer.FluidStatus(-54,fluidState(1));
        var fluid=new Aquifer.FluidStatus(sea,fluidState(label));
        return (x,y,z)->{
            var result=net.minecraft.SharedConstants.DEBUG_DISABLE_FLUID_GENERATION?empty:(y<Math.min(-54,sea)?lava:fluid);
            if(events!=null)events.add("pick "+x+" "+y+" "+z+" "+result.fluidLevel()+" "+fluidLabel(result.fluidType()));
            return result;
        };
    }
    private static void aquiferProbe(String line,PrintWriter out) throws Exception {
        if(net.minecraft.SharedConstants.DEBUG_DISABLE_FLUID_GENERATION)throw new AssertionError("reference requires regular fluid generation");
        var args=line.split(" ");int sea=Integer.parseInt(args[1]),label=Integer.parseInt(args[2]),x=Integer.parseInt(args[3]),y=Integer.parseInt(args[4]),z=Integer.parseInt(args[5]);
        double density=Double.longBitsToDouble(Long.parseUnsignedLong(args[6],16));
        var picker=fluidPicker(sea,label,out,null);
        var status=picker.computeFluid(x,y,z);out.println("fluid "+status.fluidLevel()+" "+fluidLabel(status.fluidType())+" "+fluidLabel(status.at(y)));
        var calls=new java.util.concurrent.atomic.AtomicInteger();
        var aquifer=Aquifer.createDisabled((px,py,pz)->{calls.incrementAndGet();return picker.computeFluid(px,py,pz);});
        var substance=aquifer.computeSubstance(new DensityFunction.SinglePointContext(x,y,z),density);
        out.println("substance "+(substance==null?"default_solid":Integer.toString(fluidLabel(substance)))+" "+aquifer.shouldScheduleFluidUpdate()+" "+calls.get());
    }
    private static void noiseAquiferProbe(JsonObject fixture,JsonObject config,RegistryOps<JsonElement> ops,MappedRegistry<NormalNoise.NoiseParameters> noises,long seed,boolean legacy,PrintWriter out) throws Exception {
        String[] names={"barrier","fluid_level_floodedness","fluid_level_spread","lava","exclusion","surface_level"};
        DensityFunction[] functions=new DensityFunction[6];
        try {
            for(int i=0;i<6;i++){if(!config.has(names[i]))throw new IllegalArgumentException("missing field");functions[i]=decodeDensity(config.get(names[i]),ops);}
        }catch(RuntimeException error){out.println("aquifer config error");return;}
        if(fixture.has("overrides"))for(int field=0;field<6;field++) {
            var entry=fixture.getAsJsonArray("overrides").get(field);
            if(!entry.isJsonNull())functions[field]=DensityFunctions.constant(Float.intBitsToFloat(Integer.parseUnsignedInt(entry.getAsString(),16)));
        }
        var events=new java.util.ArrayList<String>();var fail=fixture.has("fail")?new int[]{fixture.getAsJsonArray("fail").get(0).getAsInt(),fixture.getAsJsonArray("fail").get(1).getAsInt()}:null;
        var traced=new DensityFunction[6];
        for(int field=0;field<6;field++)traced[field]=new TracedDF(field,functions[field],events,new int[1],fail);
        out.println("aquifer compile ok 0");
        var zero=DensityFunctions.zero();
        var exclusionSource=new ExclusionSource(traced[4]);
        var erosion=new ExclusionSide(exclusionSource,true);var depth=new ExclusionSide(exclusionSource,false);
        var router=new NoiseRouter(traced[0],traced[1],traced[2],traced[3],zero,zero,zero,erosion,depth,zero,zero,zero,zero,zero,zero);
        var baseSettings=new NoiseGeneratorSettings(new NoiseSettings(-64,384,1,2),Blocks.STONE.defaultBlockState(),Blocks.WATER.defaultBlockState(),new NoiseRouter(zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero,zero),SurfaceRules.state(Blocks.STONE.defaultBlockState()),List.of(),63,false,false,false,legacy);
        var baseState=RandomState.create(baseSettings,noises,seed);
        int sea=fixture.get("sea").getAsInt(),label=fixture.get("fluid").getAsInt();
        var picker=fluidPicker(sea,label,out,events);
        var size=fixture.getAsJsonArray("sizes");var min=fixture.getAsJsonArray("minimum");var steps=fixture.getAsJsonArray("steps");
        int minX=min.get(0).getAsInt(),minY=min.get(1).getAsInt(),minZ=min.get(2).getAsInt();
        int sizeY=size.get(1).getAsInt()*steps.get(1).getAsInt();
        var beard=new Beardifier(new it.unimi.dsi.fastutil.objects.ObjectArrayList<Beardifier.Rigid>().iterator(),new it.unimi.dsi.fastutil.objects.ObjectArrayList<net.minecraft.world.level.levelgen.structure.pools.JigsawJunction>().iterator());
        var noiseChunk=new PrelimNoiseChunk(baseState,baseSettings,traced[5],beard,(x,y,z)->new Aquifer.FluidStatus(sea,fluidState(label)));
        var sizeArray=new int[]{size.get(0).getAsInt(),size.get(1).getAsInt(),size.get(2).getAsInt()};
        var minArray=new int[]{min.get(0).getAsInt(),min.get(1).getAsInt(),min.get(2).getAsInt()};
        var stepArray=new int[]{steps.get(0).getAsInt(),steps.get(1).getAsInt(),steps.get(2).getAsInt()};
        Aquifer aquifer;
        try {
            noiseChunk.precompute(sizeArray,minArray,stepArray);
            aquifer=Aquifer.create(noiseChunk,new ChunkPos(Math.floorDiv(minX,16),Math.floorDiv(minZ,16)),router,baseState.getOrCreateRandomFactory(ResourceLocation.withDefaultNamespace("aquifer")),minY,Math.max(1,sizeY),picker);
        }catch(IllegalArgumentException|IllegalStateException error){events.forEach(out::println);out.println("aquifer create error");return;}
        events.forEach(out::println);events.clear();
        out.println("aquifer ready "+noiseChunk.skipAboveY);
        var scheduleField=aquifer.getClass().getDeclaredField("shouldScheduleFluidUpdate");scheduleField.setAccessible(true);
        for(var raw:fixture.getAsJsonArray("queries")) {
            var query=raw.getAsJsonArray();String result;
            int qx=query.get(0).getAsInt(),qy=query.get(1).getAsInt(),qz=query.get(2).getAsInt();
            double density=Double.longBitsToDouble(Long.parseUnsignedLong(query.get(3).getAsString(),16));
            exclusionSource.reset();
            try {
                if(!(density>0.0)&&qy>noiseChunk.skipAboveY) {
                    var status=picker.computeFluid(qx,qy,qz);
                    result=Integer.toString(fluidLabel(status.at(qy)));
                    scheduleField.setBoolean(aquifer,false);
                } else {
                    var block=aquifer.computeSubstance(new DensityFunction.SinglePointContext(qx,qy,qz),density);
                    result=block==null?"default_solid":Integer.toString(fluidLabel(block));
                }
            }catch(IllegalArgumentException|IllegalStateException|IndexOutOfBoundsException error){result="error";}
            events.forEach(out::println);events.clear();out.println("aquifer result "+result+" "+aquifer.shouldScheduleFluidUpdate());
        }
        var locationsField=aquifer.getClass().getDeclaredField("aquiferLocationCache");locationsField.setAccessible(true);var locations=(long[])locationsField.get(aquifer);
        var statusesField=aquifer.getClass().getDeclaredField("aquiferCache");statusesField.setAccessible(true);var statuses=(Aquifer.FluidStatus[])statusesField.get(aquifer);
        for(int i=0;i<locations.length;i++)out.println("aquifer cell "+i+" "+locations[i]+" "+(statuses[i]==null?"none":statuses[i].fluidLevel()+" "+fluidLabel(statuses[i].fluidType())));
        var sortedSurfaces=new java.util.TreeMap<Long,Integer>(noiseChunk.surfaceCache);
        for(var entry:sortedSurfaces.entrySet())out.println("aquifer surface "+entry.getKey()+" "+entry.getValue());
    }
    private static RegistryOps<JsonElement> densityFixtureOps(String path) throws Exception {
        if(path.equals(densityFixturePath)&&densityFixtureOps!=null)return densityFixtureOps;
        var bundle=JsonParser.parseString(Files.readString(Path.of(path))).getAsJsonObject();
        var noises=new MappedRegistry<NormalNoise.NoiseParameters>(Registries.NOISE,com.mojang.serialization.Lifecycle.stable());
        var densities=new MappedRegistry<DensityFunction>(Registries.DENSITY_FUNCTION,com.mojang.serialization.Lifecycle.stable());
        var noiseLookup=noises.createRegistrationLookup();var densityLookup=densities.createRegistrationLookup();
        var ops=createOps(noises,noiseLookup,densities,densityLookup);
        var noiseMap=bundle.getAsJsonObject("noises");
        if(noiseMap!=null)for(var entry:noiseMap.entrySet()) {
            var key=ResourceKey.create(Registries.NOISE,ResourceLocation.parse(entry.getKey()));
            noises.register(key,NormalNoise.NoiseParameters.DIRECT_CODEC.parse(ops,JsonParser.parseString(entry.getValue().getAsString())).getOrThrow(),RegistrationInfo.BUILT_IN);
        }
        noises.freeze();
        var densityMap=bundle.getAsJsonObject("densities");
        if(densityMap!=null)for(var entry:densityMap.entrySet()) {
            var key=ResourceKey.create(Registries.DENSITY_FUNCTION,ResourceLocation.parse(entry.getKey()));
            densities.register(key,DensityFunctions.DIRECT_CODEC.parse(ops,JsonParser.parseString(entry.getValue().getAsString())).getOrThrow(),RegistrationInfo.BUILT_IN);
        }
        densities.freeze();
        densityFixtureOps=createOps(noises,noises,densities,densities);
        densityFixturePath=path;
        return densityFixtureOps;
    }
    private static void densityFunctionProbe(String fixturePath,String json,PrintWriter out){
        try {
            var ops=densityFixtureOps(fixturePath);
            var parsed=DensityFunctions.DIRECT_CODEC.parse(ops,JsonParser.parseString(json)).result();
            out.println(parsed.isPresent()?"density ok":"density error");
        }catch(Exception error){out.println("density error");}
    }
    private static void tagEntryProbe(String json,PrintWriter out){
        var decoded=net.minecraft.tags.TagEntry.CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(json)).result();
        if(decoded.isEmpty())out.println("tag entry error");else out.println("tag entry "+decoded.get());
    }
    private static void tagFileProbe(String json,PrintWriter out){
        var decoded=net.minecraft.tags.TagFile.CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(json)).result();
        if(decoded.isEmpty()){out.println("tag file error");return;}
        var file=decoded.get();out.println("tag file "+file.replace()+" "+file.entries().size());
        for(var entry:file.entries())out.println("tag entry "+entry);
    }
    private static void tagsProbe(com.google.gson.JsonObject fixture,PrintWriter out)throws Exception {
        out.println("tags resources "+fixture.getAsJsonArray("files").size());
        var definitions=new java.util.HashMap<ResourceLocation,java.util.List<net.minecraft.tags.TagLoader.EntryWithSource>>();
        for(var raw:fixture.getAsJsonArray("files")){
            var row=raw.getAsJsonArray();var name=ResourceLocation.parse(row.get(0).getAsString());String source=row.get(1).getAsString();
            var json=JsonParser.parseString(row.get(2).getAsString());var entries=definitions.computeIfAbsent(name,ignored->new java.util.ArrayList<>());
            var decoded=net.minecraft.tags.TagFile.CODEC.parse(JsonOps.INSTANCE,json).result();
            if(decoded.isEmpty()){out.println("tag resource error "+name+" "+source);continue;}
            var file=decoded.get();if(file.replace())entries.clear();
            for(var entry:file.entries())entries.add(new net.minecraft.tags.TagLoader.EntryWithSource(entry,source));
        }
        var elements=fixture.getAsJsonObject("elements");var trace=new java.util.ArrayList<String>();
        var loader=new net.minecraft.tags.TagLoader<String>((id,required)->{
            trace.add("tag lookup "+id+" "+required);
            return elements.has(id.toString())?java.util.Optional.of(elements.get(id.toString()).getAsString()):java.util.Optional.empty();
        },"tags/block");
        var result=loader.build(definitions);trace.forEach(out::println);
        var sorted=new java.util.TreeMap<String,java.util.List<String>>();result.forEach((key,value)->sorted.put(key.toString(),value));
        out.println("tags built "+sorted.size());
        for(var entry:sorted.entrySet()){out.println("tag members "+entry.getKey()+" "+entry.getValue().size());for(var value:entry.getValue())out.println("tag member "+value);}
        definitions.keySet().stream().filter(name->!result.containsKey(name)).map(Object::toString).sorted().forEach(name->out.println("tag missing "+name));
    }
    private static void tagRegistryProbe(String path,PrintWriter out)throws Exception {
        var bundle=JsonParser.parseString(Files.readString(Path.of(path))).getAsJsonObject();
        var fixture=new com.google.gson.JsonObject();var files=new JsonArray();
        var sorted=new java.util.TreeMap<String,JsonElement>();bundle.getAsJsonObject("tags").entrySet().forEach(entry->sorted.put(entry.getKey(),entry.getValue()));
        sorted.forEach((name,json)->{var row=new JsonArray();row.add(name);row.add("vanilla");row.add(json);files.add(row);});fixture.add("files",files);
        // This lookup table must agree with the actual reference registry.
        var elements=bundle.getAsJsonObject("block_elements");
        if(elements.size()!=BuiltInRegistries.BLOCK.keySet().size())throw new AssertionError("block identifiers differ");
        for(var name:elements.keySet())if(!BuiltInRegistries.BLOCK.containsKey(ResourceLocation.parse(name)))throw new AssertionError("unknown exported block");
        fixture.add("elements",elements);tagsProbe(fixture,out);
    }

    private static String bits(double value) { return Long.toUnsignedString(Double.doubleToLongBits(value)); }
    public static void main(String[] paths) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        try(var reader=Files.newBufferedReader(Path.of(paths[0]),StandardCharsets.UTF_8);
            var out=new PrintWriter(Files.newBufferedWriter(Path.of(paths[1]),StandardCharsets.UTF_8))) {
            String line;
            while((line=reader.readLine())!=null) {
                if(line.startsWith("density_function ")){var fields=line.split(" ",3);densityFunctionProbe(fields[1],fields[2],out);continue;}
                if(line.startsWith("tag_entry ")){tagEntryProbe(line.substring(10),out);continue;}
                if(line.startsWith("tag_file ")){tagFileProbe(line.substring(9),out);continue;}
                if(line.startsWith("tag_registry ")){tagRegistryProbe(line.substring(13),out);continue;}
                if(line.startsWith("tags ")){tagsProbe(JsonParser.parseString(line.substring(5)).getAsJsonObject(),out);continue;}
                if(line.startsWith("noise_aquifer ")){var fields=line.split(" ",6);registryProbe(fields[3],Long.parseLong(fields[1]),fields[2].equals("1"),true,fields[4],fields[5],out);continue;}
                if(line.startsWith("aquifer ")){aquiferProbe(line,out);continue;}
                if(line.startsWith("noise_settings ")) {
                    var decoded=NoiseSettings.CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(line.substring("noise_settings ".length()))).result();
                    if(decoded.isEmpty())out.println("settings error");else settingsProbe(decoded.get(),out);continue;
                }
                if(line.startsWith("settings_create ")) {
                    var values=line.split(" ");
                    try{settingsProbe(NoiseSettings.create(Integer.parseInt(values[1]),Integer.parseInt(values[2]),1,2),out);}
                    catch(IllegalStateException e){out.println("settings error");}continue;
                }
                if(line.startsWith("climate_parameter ")) {
                    var decoded=net.minecraft.world.level.biome.Climate.Parameter.CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(line.substring("climate_parameter ".length()))).result();
                    if(decoded.isEmpty())out.println("parameter error");else{var p=decoded.get();out.println("parameter "+p.min()+" "+p.max());}continue;
                }
                if(line.startsWith("climate_point ")) {
                    var decoded=net.minecraft.world.level.biome.Climate.ParameterPoint.CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(line.substring("climate_point ".length()))).result();
                    if(decoded.isEmpty())out.println("parameterpoint error");else{
                        var p=decoded.get();out.print("parameterpoint");
                        for(var coordinate:new net.minecraft.world.level.biome.Climate.Parameter[]{p.temperature(),p.humidity(),p.continentalness(),p.erosion(),p.depth(),p.weirdness()})out.print(" "+coordinate.min()+" "+coordinate.max());
                        out.println(" "+p.offset());
                    }continue;
                }
                if(line.startsWith("index ")) {var fields=line.split(" ",3);indexProbe(Integer.parseInt(fields[1]),fields[2],out);continue;}
                if(line.startsWith("quantize ")) {
                    var values=line.split(" ");out.print("quantized");
                    for(int i=1;i<=6;i++)out.print(" "+net.minecraft.world.level.biome.Climate.quantizeCoord(Float.intBitsToFloat(Integer.parseUnsignedInt(values[i],16))));
                    out.println();out.println("unquantized "+bits((double)net.minecraft.world.level.biome.Climate.unquantizeCoord(Long.parseLong(values[7]))));continue;
                }
                String[] args=line.split(" ",5);
                if(args[0].equals("router")){var fields=args[4].split(" ",2);registryProbe(fields[0],Long.parseLong(args[1]),args[2].equals("1"),args[3].equals("1"),fields[1],out);continue;}
                if(args[0].equals("registry")){registryProbe(args[4],Long.parseLong(args[1]),args[2].equals("1"),args[3].equals("1"),null,out);continue;}
                if(!args[0].equals("noise"))throw new AssertionError("unknown command");
                long seed=Long.parseLong(args[1]);boolean legacy=args[2].equals("1"),nether=args[3].equals("1");
                var decoded=NormalNoise.NoiseParameters.DIRECT_CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(args[4])).result();
                if(decoded.isEmpty()){out.println("decode error");continue;}
                var parameters=decoded.get();DoubleList amplitudes=parameters.amplitudes();
                NormalNoise definition;
                try {definition=NormalNoise.create(new XoroshiroRandomSource(0),parameters);}
                catch(IllegalArgumentException|IllegalStateException error){out.println("decode error");continue;}
                int octaveCount=0;double frequency=Math.pow(2.0,parameters.firstOctave());
                var octaves=new java.util.ArrayList<double[]>();
                for(int i=0;i<amplitudes.size();i++) {double amplitude=amplitudes.getDouble(i);if(amplitude!=0.0){octaves.add(new double[]{parameters.firstOctave()+i,frequency,amplitude});octaveCount++;}frequency*=2.0;}
                double normalizationFactor;
                try {var factorField=NormalNoise.class.getDeclaredField("valueFactor");factorField.setAccessible(true);normalizationFactor=factorField.getDouble(definition);}
                catch(ReflectiveOperationException error){throw new IllegalStateException(error);}
                double rangeMax=definition.maxValue();
                out.printf("decode %d %s %s %s%n",octaveCount,Long.toUnsignedString(Double.doubleToLongBits(normalizationFactor)),bits(-rangeMax),bits(rangeMax));
                for(var octave:octaves) {
                    out.printf("octave %d %s %s%n",(int)octave[0],Long.toUnsignedString(Double.doubleToLongBits(octave[1])),Long.toUnsignedString(Double.doubleToLongBits(octave[2])));
                }
                net.minecraft.util.RandomSource random=legacy?new LegacyRandomSource(seed):new XoroshiroRandomSource(seed);
                NormalNoise sampler;
                try { sampler=nether?NormalNoise.createLegacyNetherBiome(random,parameters):NormalNoise.create(random,parameters); }
                catch(IllegalArgumentException | IllegalStateException e){out.println("sample error "+random.nextLong());continue;}
                double[][] points={{0,0,0},{-17.25,64.125,32.5},{30e6,-64,-30e6},{1.25,-.5,-3.75},{33554432,-2048,-33554433}};
                for(var point:points)out.printf("query %s %s%n",bits(sampler.getValue(point[0],0.0,point[2])),bits(sampler.getValue(point[0],point[1],point[2])));
                out.println("parent "+random.nextLong());
            }
        }
    }
}
