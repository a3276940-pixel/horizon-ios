package dev.horizonlab.parity;
import com.google.gson.*;
import it.unimi.dsi.fastutil.objects.ObjectArrayList;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import net.minecraft.world.level.levelgen.Beardifier;
import net.minecraft.world.level.levelgen.DensityFunction;
import net.minecraft.world.level.levelgen.structure.*;
import net.minecraft.world.level.levelgen.structure.pools.*;

/** Original transport for vanilla's structure-density sampler. */
public final class VanillaStructureDensityOracle {
    private static BoundingBox box(JsonElement e) {
        if(e.isJsonNull())return null;var a=e.getAsJsonArray();return new BoundingBox(a.get(0).getAsInt(),a.get(1).getAsInt(),a.get(2).getAsInt(),a.get(3).getAsInt(),a.get(4).getAsInt(),a.get(5).getAsInt());
    }
    private static String bits(float value) {return Integer.toUnsignedString(Float.floatToIntBits(value),16);}
    private static void fixture(JsonObject f,PrintWriter out) {
        var pieces=new ObjectArrayList<Beardifier.Rigid>();var junctions=new ObjectArrayList<JigsawJunction>();
        for(var e:f.getAsJsonArray("pieces")) {var a=e.getAsJsonArray();pieces.add(new Beardifier.Rigid(box(a.get(0)),TerrainAdjustment.valueOf(a.get(1).getAsString()),a.get(2).getAsInt()));}
        for(var e:f.getAsJsonArray("junctions")) {var a=e.getAsJsonArray();junctions.add(new JigsawJunction(a.get(0).getAsInt(),a.get(1).getAsInt(),a.get(2).getAsInt(),0,StructureTemplatePool.Projection.RIGID));}
        var sampler=new Beardifier(pieces.iterator(),junctions.iterator());
        out.println("beardifier "+pieces.size()+" "+junctions.size());
        for(var e:f.getAsJsonArray("points")) {var a=e.getAsJsonArray();out.println("value "+bits((float)sampler.compute(new DensityFunction.SinglePointContext(a.get(0).getAsInt(),a.get(1).getAsInt(),a.get(2).getAsInt()))));}
        for(var e:f.getAsJsonArray("volumes")) {
            var a=e.getAsJsonArray();
            int sizeX=a.get(0).getAsInt(),sizeY=a.get(1).getAsInt(),sizeZ=a.get(2).getAsInt();
            int minX=a.get(3).getAsInt(),minY=a.get(4).getAsInt(),minZ=a.get(5).getAsInt();
            int stepX=a.get(6).getAsInt(),stepY=a.get(7).getAsInt(),stepZ=a.get(8).getAsInt();
            if(sizeX<=0||sizeY<=0||sizeZ<=0)throw new IllegalArgumentException("Size must be positive, was: "+sizeX+"x"+sizeY+"x"+sizeZ);
            if(stepX<=0||stepY<=0||stepZ<=0)throw new IllegalArgumentException("Step must be positive, was: "+stepX+"; "+stepY+"; "+stepZ);
            float[] values=new float[sizeX*sizeY*sizeZ+a.get(9).getAsInt()];
            Arrays.fill(values,-123.5f);
            // 26.3's DensitySampler.sampleVolume clears the whole buffer, then evaluates the
            // volume's lattice; 1.21.5's Beardifier is a scalar DensityFunction.
            Arrays.fill(values,0.0f);
            for(int z=0;z<sizeZ;z++) {
                int blockZ=minZ+z*stepZ;
                for(int x=0;x<sizeX;x++) {
                    int blockX=minX+x*stepX;
                    for(int y=0;y<sizeY;y++) {
                        int blockY=minY+y*stepY;
                        int index=y+(x+z*sizeX)*sizeY;
                        values[index]=(float)sampler.compute(new DensityFunction.SinglePointContext(blockX,blockY,blockZ));
                    }
                }
            }
            out.println("volume "+values.length);
            for(float value:values)out.println(bits(value));
        }
    }
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();
        try(var out=new PrintWriter(Files.newBufferedWriter(Path.of(args[1]),StandardCharsets.UTF_8))) {
            for(String line:Files.readAllLines(Path.of(args[0])))fixture(JsonParser.parseString(line).getAsJsonObject(),out);
        }
    }
}
