/*
 * RETIRED 1.21.5: 1.21.5 has no world.level.levelgen.densityfunction.op package, UnaryFunction/LogSampler, DensitySampler, SamplerContext, DensityBuffer or DensityVolume, and DensityFunctions.Mapped.Type has no LOG variant.
 * 1.21.5 replacement plan: Retire from the 1.21.5 jar-parity gate; if the log density op is retained as a deliberate 26.3 backport, cover it with an independent Rust reference/unit test and do not claim 1.21.5 jar parity.
 * See docs/port-1.21.5-oracles.md. Do not delete: parity oracles stay in the tree and are excluded from the 1.21.5 gate until replaced.
 */
package dev.horizonlab.parity;

import java.io.BufferedOutputStream;
import net.minecraft.world.level.levelgen.densityfunction.*;
import net.minecraft.world.level.levelgen.densityfunction.op.UnaryFunction;

/** Original binary transport; all logarithms use vanilla's compiled sampler. */
public final class VanillaFloatLogOracle {
    public static void main(String[] args) throws Exception {
        long start=Long.parseLong(args[0]),remaining=Long.parseLong(args[1]);
        if(args.length!=2 || start<0 || remaining<0 || start+remaining>0x100000000L)
            throw new IllegalArgumentException("invalid float bit range");
        var sampler=new UnaryFunction.LogSampler(new DensitySampler() {
            public float sampleValue(SamplerContext context,int x,int y,int z) {return Float.intBitsToFloat(x);}
            public void sampleVolume(SamplerContext context,DensityBuffer buffer,DensityVolume volume) {throw new AssertionError("unexpected volume");}
        });
        byte[] buffer=new byte[1<<20];
        try(var out=new BufferedOutputStream(System.out,1<<20)) {
            while(remaining>0) {
                int count=(int)Math.min(remaining,buffer.length/4);
                for(int i=0;i<count;i++) {
                    int bits=Float.floatToIntBits(sampler.sampleValue(SamplerContext.EMPTY_UNCACHED,(int)(start+i),0,0));
                    int at=i*4;
                    buffer[at]=(byte)(bits>>>24);buffer[at+1]=(byte)(bits>>>16);
                    buffer[at+2]=(byte)(bits>>>8);buffer[at+3]=(byte)bits;
                }
                out.write(buffer,0,count*4);
                start+=count;remaining-=count;
            }
        }
    }
}
