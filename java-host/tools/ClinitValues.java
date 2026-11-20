import java.lang.reflect.*;
/** Build-time oracle: reads static constants of vanilla classes whose initializers depend on non-facade code. */
public class ClinitValues {
    public static void main(String[] a) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion(); net.minecraft.server.Bootstrap.bootStrap();
        for (String spec : a) {
            String[] p = spec.split("#");
            Class<?> c = Class.forName(p[0]);
            Field f = c.getDeclaredField(p[1]); f.setAccessible(true);
            System.out.println(spec + "=" + f.get(null));
        }
    }
}
