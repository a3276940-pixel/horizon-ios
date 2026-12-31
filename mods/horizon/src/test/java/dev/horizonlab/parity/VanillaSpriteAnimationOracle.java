package dev.horizonlab.parity;

import com.google.gson.*;
import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.serialization.JsonOps;
import it.unimi.dsi.fastutil.ints.Int2ObjectOpenHashMap;
import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;
import net.minecraft.client.renderer.texture.SpriteContents;
import net.minecraft.client.renderer.texture.SpriteTicker;
import net.minecraft.client.resources.metadata.animation.*;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.packs.metadata.MetadataSectionType;
import net.minecraft.server.packs.resources.ResourceMetadata;
import static dev.horizonlab.parity.VanillaCuboidModelOracle.map;

/**
 * Invokes the 1.21.5 animation metadata codec and the real SpriteContents
 * ticker state without GPU draws. 1.21.5's Ticker exposes only frame/subFrame
 * (no dirty/needsToDraw state), so samples are [index, subFrame, currentFrame,
 * nextFrame, blend]. The ticker's GPU upload is attempted by the real method
 * after the state update and fails in this headless process; the exception is
 * ignored because state has already advanced, as in a failed upload.
 */
public final class VanillaSpriteAnimationOracle {
    private static final Gson JSON = new GsonBuilder().serializeNulls().create();
    private static Object field(Object target, String name) throws Exception {
        var field=target.getClass().getDeclaredField(name); field.setAccessible(true); return field.get(target);
    }
    private static void setInt(Object target,String name,int value) throws Exception {
        var field=target.getClass().getDeclaredField(name); field.setAccessible(true); field.setInt(target,value);
    }
    private static void tick(SpriteTicker ticker) {
        try { ticker.tickAndUpload(0,0,null); }
        catch(RuntimeException uploadUnavailable) { /* headless: no RenderSystem device */ }
    }
    private static Object probe(JsonObject row) throws Exception {
        AnimationMetadataSection metadata;
        try { metadata=AnimationMetadataSection.CODEC.parse(JsonOps.INSTANCE,JsonParser.parseString(row.get("json").getAsString())).getOrThrow(); }
        catch(RuntimeException error) { return null; }
        int width=row.get("width").getAsInt(),height=row.get("height").getAsInt();
        var size=metadata.calculateFrameSize(width,height);
        Object frames=metadata.frames().map(list->list.stream().map(f->map("index",f.index(),"time",f.time().orElse(null))).toList()).orElse(null);
        var result=map("metadata",map("frames",frames,"width",metadata.frameWidth().orElse(null),"height",metadata.frameHeight().orElse(null),"frametime",metadata.defaultFrameTime(),"interpolate",metadata.interpolatedFrames()),"size",new int[]{size.width(),size.height()});
        // This guard scopes allocation to valid sprite grids. Frame-size calculation
        // above remains tested for impossible dimensions; loader errors are separate.
        if(size.width()>width || size.height()>height || width%size.width()!=0 || height%size.height()!=0) return result;
        @SuppressWarnings("unchecked")
        ResourceMetadata resourceMetadata=new ResourceMetadata(){
            public <T> Optional<T> getSection(MetadataSectionType<T> type){
                return type==AnimationMetadataSection.TYPE ? Optional.of((T)metadata) : Optional.empty();
            }
        };
        try(var contents=new SpriteContents(ResourceLocation.parse("horizon:probe"),size,new NativeImage(width,height,true),resourceMetadata)) {
            var animation=field(contents,"animatedTexture");
            if(animation==null) { result.put("animation",null); return result; }
            var nativeFrames=(List<?>)field(animation,"frames"); var sequence=new ArrayList<int[]>();
            for(var frame:nativeFrames) sequence.add(new int[]{(int)field(frame,"index"),(int)field(frame,"time")});
            SpriteTicker ticker=contents.createTicker();
            if(ticker==null) { result.put("animation",null); return result; }
            var samples=new ArrayList<Object>();
            int ticks=row.get("ticks").getAsInt();
            try {
                for(int tick=0;tick<=ticks;tick++) {
                    samples.add(sample(ticker,sequence));
                    tick(ticker);
                }
                // Probe native tick transitions near very long frame durations too.
                var edges=new ArrayList<Object>();
                for(int index=0;index<sequence.size();index++) {
                    int duration=sequence.get(index)[1];
                    for(int sub: new int[]{0,1,duration/2,duration-2,duration-1}) {
                        if(sub<0 || sub>=duration)continue;
                        setInt(ticker,"frame",index);setInt(ticker,"subFrame",sub);tick(ticker);
                        edges.add(sample(ticker,sequence));
                    }
                }
                result.put("animation",map("sequence",sequence,"columns",field(animation,"frameRowSize"),"samples",samples,"edges",edges));
            } finally { ticker.close(); }
        }
        return result;
    }
    private static Object sample(SpriteTicker ticker,List<int[]> sequence) throws Exception {
        int index=(int)field(ticker,"frame"),sub=(int)field(ticker,"subFrame");var current=sequence.get(index);
        int blend=(int)((float)sub/(float)current[1]*1000.0f);
        return Arrays.asList(index,sub,current[0],sequence.get((index+1)%sequence.size())[0],blend);
    }
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        try(var input=Files.newBufferedReader(Path.of(args[0]));var output=Files.newBufferedWriter(Path.of(args[1]))) {
            for(String line;(line=input.readLine())!=null;) {
                var row=JsonParser.parseString(line).getAsJsonObject();Object value;
                var probe=probe(row);
                value=probe==null ? map("name",row.get("name").getAsString(),"error",true) : map("name",row.get("name").getAsString(),"value",probe);
                output.write(JSON.toJson(value));output.newLine();
            }
        }
    }
}
