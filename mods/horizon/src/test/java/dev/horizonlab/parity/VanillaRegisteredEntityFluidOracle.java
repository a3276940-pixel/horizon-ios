package dev.horizonlab.parity;
import com.google.gson.*;import java.nio.file.*;
/** Run actual entity immersion with registered fluid heights, flows and support. */
public final class VanillaRegisteredEntityFluidOracle {
    public static void main(String[] args)throws Exception {
        if(args[0].equals("export")){VanillaRegistryFluidOracle.main(args);return;}
        net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();Path dir=Path.of(args[1]);VanillaHeightmapOracle.bindTags(JsonParser.parseString(Files.readString(dir.resolve("tags.json"))).getAsJsonObject());
        VanillaEntityFluidOracle.main(args);
    }
}
