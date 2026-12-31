package dev.horizonlab.parity;

import com.google.gson.*;
import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.math.Quadrant;
import java.io.*;
import java.nio.file.*;
import java.util.*;
import net.minecraft.client.renderer.block.model.*;
import net.minecraft.client.renderer.texture.*;
import net.minecraft.client.resources.metadata.animation.FrameSize;
import net.minecraft.client.resources.model.*;
import net.minecraft.core.Direction;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.packs.resources.ResourceMetadata;
import org.joml.*;
import static dev.horizonlab.parity.VanillaCuboidModelOracle.map;

/**
 * Geometry-only native baker probe with a real 16x16 sprite in a unit atlas,
 * calling 1.21.5 FaceBakery.bakeQuad directly. 1.21.5 has no CuboidRotation
 * matrix accessor (BlockElementRotation is origin/axis/angle/rescale) and no
 * per-face shade-direction override (BlockElement.shade is a boolean), so the
 * result reports rotations (not baked matrices) and shade as a boolean; block
 * state transforms support only x/y rotation (z rotation is rejected).
 */
public final class VanillaModelBakingOracle {
    private static final Gson JSON = new GsonBuilder().serializeNulls().create();
    private static final class Sprite extends TextureAtlasSprite {
        Sprite(SpriteContents contents) { super(ResourceLocation.parse("horizon:atlas"),contents,16,16,0,0); }
    }
    private static long bits(float value) { return Integer.toUnsignedLong(Float.floatToIntBits(value)); }
    private static Object rotation(BlockElementRotation rotation) {
        if(rotation==null)return null;
        var origin=rotation.origin();
        return map("origin",new long[]{bits(origin.x()),bits(origin.y()),bits(origin.z())},
            "axis",rotation.axis().getName(),"angle",bits(rotation.angle()),"rescale",rotation.rescale());
    }
    private static Map<String,Object> bake(ResolvedModel model, Sprite sprite, ModelState state) throws Exception {
        var geometry=model.getTopGeometry();
        var quads=new ArrayList<Object>(); var rotations=new ArrayList<Object>();
        if(geometry==UnbakedGeometry.EMPTY)return map("quads",quads,"rotations",rotations);
        var textures=model.getTopTextureSlots();
        for(var element:((SimpleUnbakedGeometry)geometry).elements()) {
            rotations.add(rotation(element.rotation()));
            for(var entry:element.faces().entrySet()) {
                var face=entry.getValue();
                var material=textures.getMaterial(face.texture());
                if(material==null)material=new Material(ResourceLocation.withDefaultNamespace("blocks"),ResourceLocation.parse("minecraft:missingno"));
                var quad=FaceBakery.bakeQuad(element.from(),element.to(),face,sprite,entry.getKey(),state,element.rotation(),element.shade(),element.lightEmission());
                int[] vertices=quad.vertices();
                var positions=new long[4][3];var uvs=new long[4][2];
                for(int i=0;i<4;i++) {
                    int at=i*FaceBakery.VERTEX_INT_SIZE;
                    positions[i]=new long[]{bits(Float.intBitsToFloat(vertices[at])),bits(Float.intBitsToFloat(vertices[at+1])),bits(Float.intBitsToFloat(vertices[at+2]))};
                    uvs[i]=new long[]{bits(Float.intBitsToFloat(vertices[at+FaceBakery.UV_INDEX])),bits(Float.intBitsToFloat(vertices[at+FaceBakery.UV_INDEX+1]))};
                }
                quads.add(map("positions",positions,"uv",uvs,"facing",quad.direction().getName(),
                    "cull",face.cullForDirection()==null?null:Direction.rotate(state.transformation().getMatrix(),face.cullForDirection()).getName(),
                    "tint",quad.tintIndex(),"shade",element.shade(),"light",element.lightEmission(),
                    "material",map("sprite",material.texture().toString(),"translucent",false)));
            }
        }
        return map("quads",quads,"rotations",rotations);
    }
    private static Object affine(Matrix4fc matrix) {
        var rows=new long[3][4];
        for(int r=0;r<3;r++)for(int c=0;c<4;c++)rows[r][c]=bits(matrix.get(c,r));
        return rows;
    }
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        if(org.joml.Options.FASTMATH || org.joml.Options.USE_MATH_FMA)throw new AssertionError("Expected default JOML math options");
        var image=new NativeImage(16,16,true);
        var contents=new SpriteContents(ResourceLocation.parse("horizon:probe"),new FrameSize(16,16),image,ResourceMetadata.EMPTY);
        var sprite=new Sprite(contents);
        try (contents; var input=Files.newBufferedReader(Path.of(args[0])); var output=Files.newBufferedWriter(Path.of(args[1]))) {
            int index=0;
            for(String line;(line=input.readLine())!=null;index++) {
                var row=JsonParser.parseString(line).getAsJsonObject();var models=new HashMap<ResourceLocation,UnbakedModel>();
                for(var entry:row.getAsJsonObject("models").entrySet())models.put(ResourceLocation.parse(entry.getKey()),BlockModel.fromStream(new StringReader(entry.getValue().getAsString())));
                var discovery=new ModelDiscovery(models,MissingBlockModel.missingModel());
                discovery.addRoot(resolver->{for(var root:row.getAsJsonArray("roots"))resolver.markDependency(ResourceLocation.parse(root.getAsString()));});
                var resolved=discovery.resolve();
                ModelState state=Variant.SimpleModelState.DEFAULT.asModelState();
                boolean badTransform=row.has("transform") && row.getAsJsonArray("transform").get(2).getAsInt()!=0;
                if(row.has("transform") && !badTransform) {
                    var t=row.getAsJsonArray("transform");
                    state=new Variant.SimpleModelState(Quadrant.values()[t.get(0).getAsInt()],Quadrant.values()[t.get(1).getAsInt()],t.get(3).getAsBoolean()).asModelState();
                }
                for(var root:row.getAsJsonArray("roots")) {
                    String name=root.getAsString();Map<String,Object> value;
                    try {if(badTransform)throw new IllegalArgumentException("1.21.5 blockstate variants support only x/y rotations");
                        value=bake(Objects.requireNonNull(resolved.get(ResourceLocation.parse(name))),sprite,state);
                        if(row.has("transform") && !badTransform) {
                            var inverse=new ArrayList<Object>();
                            for(var d:Direction.values())inverse.add(affine(state.inverseFaceTransformation(d)));
                            value.put("transform",map("matrix",affine(state.transformation().getMatrix()),"inverse_uv",inverse));
                        }}
                    catch(RuntimeException error) {output.write(JSON.toJson(map("case",index,"name",name,"error",true)));output.newLine();continue;}
                    output.write(JSON.toJson(map("case",index,"name",name,"baked",value)));output.newLine();
                }
            }
        }
    }
}
