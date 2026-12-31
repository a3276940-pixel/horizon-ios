package dev.horizonlab.parity;
import com.google.gson.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import net.minecraft.world.level.chunk.CarvingMask;

/** Original transport invoking the pinned vanilla carving mask directly. */
public final class VanillaCarvingMaskOracle {
    private static boolean carve(CarvingMask mask,JsonArray q) {
        try {mask.set(q.get(0).getAsInt(),q.get(1).getAsInt(),q.get(2).getAsInt());return true;}
        catch(IndexOutOfBoundsException error){return false;}
    }
    private static final class VisitorFailure extends RuntimeException {}
    private interface ColumnVisitor { void visit(int x,int z,int low,int high); }
    private static java.util.List<int[]> runs(long[] words,int minY) {
        int[] low=new int[256],high=new int[256];boolean[] open=new boolean[256];
        java.util.ArrayList<int[]> runs=new java.util.ArrayList<>();
        for(int w=0;w<words.length;w++) {
            long word=words[w];
            while(word!=0) {
                int bit=Long.numberOfTrailingZeros(word);
                int index=(w<<6)+bit;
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
        return runs;
    }
    private static void visit(CarvingMask mask,int minY,ColumnVisitor visitor) {
        long[] snapshot=mask.toArray();java.util.List<int[]> runs=runs(snapshot,minY);
        int cursorCol=-1;long cursorY=Long.MIN_VALUE;int start=0;
        while(true) {
            int found=-1,foundLow=0,foundHigh=0;
            for(int i=start;i<runs.size();i++) {
                int[] r=runs.get(i);int col=r[0],lo=r[1],hi=r[2];
                if(col<cursorCol) continue;
                if(col==cursorCol) {
                    if(hi<=cursorY) continue;
                    long trimmed=Math.max((long)lo,cursorY+1);
                    if(trimmed>hi) continue;
                    found=i;foundLow=(int)trimmed;foundHigh=hi;break;
                }
                found=i;foundLow=lo;foundHigh=hi;break;
            }
            if(found<0) break;
            int col=runs.get(found)[0];int x=col/16,z=col%16;
            visitor.visit(x,z,foundLow,foundHigh);
            cursorCol=col;cursorY=foundHigh;start=found+1;
            long[] now=mask.toArray();
            if(!java.util.Arrays.equals(now,snapshot)) {snapshot=now;runs=runs(snapshot,minY);start=0;}
        }
    }
    public static void main(String[] args) throws Exception {
        Path dir=Path.of(args[1]);
        try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt"),StandardCharsets.UTF_8))) {
            for(String line:Files.readAllLines(dir.resolve("inputs.txt"))) {
                var f=JsonParser.parseString(line).getAsJsonObject();int min=f.get("min").getAsInt(),max=f.get("max").getAsInt();
                var mask=new CarvingMask(max-min+1,min);
                out.println("mask "+min+" "+max);
                for(var value:f.getAsJsonArray("ops")) {
                    var op=value.getAsJsonObject();
                    switch(op.get("kind").getAsString()) {
                        case "carve" -> out.println("carve "+(carve(mask,op.getAsJsonArray("pos"))?"ok":"error"));
                        case "fill" -> {
                            var b=op.getAsJsonArray("box");int calls=0;
                            for(int x=b.get(0).getAsInt();x<=b.get(1).getAsInt();x++)for(int z=b.get(4).getAsInt();z<=b.get(5).getAsInt();z++) {
                                int low=b.get(2).getAsInt(),high=b.get(3).getAsInt();
                                for(int dy=0;dy<=(long)high-low;dy++){mask.set(x,low+dy,z);calls++;}
                            }
                            out.println("fill "+calls);
                        }
                        case "visit" -> {
                            int[] calls={0};boolean ok=true;
                            try {visit(mask,min,(x,z,low,high)->{
                                out.println("column "+x+" "+z+" "+low+" "+high);int previous=calls[0]++;
                                var points=op.getAsJsonObject("add").get(Integer.toString(previous));
                                if(points!=null)for(var q:points.getAsJsonArray())out.println("add "+(carve(mask,q.getAsJsonArray())?"ok":"error"));
                                if(previous==op.get("fail").getAsInt())throw new VisitorFailure();
                            });}catch(VisitorFailure error){ok=false;}
                            out.println("visit "+(ok?"ok":"error")+" "+calls[0]);
                        }
                        case "read" -> {visit(mask,min,(x,z,low,high)->out.println("column "+x+" "+z+" "+low+" "+high));out.println("read");}
                        default -> throw new IllegalArgumentException("unknown operation");
                    }
                    out.println("empty "+(mask.toArray().length==0));
                }
            }
        }
    }
}
