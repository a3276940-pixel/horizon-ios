import org.objectweb.asm.*;
import org.objectweb.asm.tree.*;
import java.nio.file.*;
import java.util.*;

/**
 * Reads the classes Mixin exported (-Dmixin.debug.export, after MixinEnvironment.audit()) and tells, for every
 * injector of the mods, whether it was merged into the facade and how many call sites point at it.
 * usage: MixinAudit <workDir> <run/.mixin.out/class> <mixin-errors.txt> <mod jars...>
 */
public class MixinAudit {
    public static void main(String[] a) throws Exception {
        String spike = a[0];
        Scan.loadVanilla(spike + "/game/client-intermediary.jar");
        Scan.loadTiny(spike + "/tools/inter2named.tiny");
        for (int i = 3; i < a.length; i++) Scan.loadModJar(Path.of(a[i]).getFileName().toString(), Files.readAllBytes(Path.of(a[i])));
        Scan.scanMixins();
        Set<String> facade = new HashSet<>();
        try (var z = new java.util.zip.ZipFile(spike + "/build/facade.jar")) { z.stream().forEach(e -> { if (e.getName().endsWith(".class")) facade.add(e.getName().replace(".class", "")); }); }
        List<String> errors = Files.exists(Path.of(a[2])) ? Files.readAllLines(Path.of(a[2])) : List.of();

        // merged handler methods: class -> (handlerSuffix -> callCount)
        Map<String, Map<String, int[]>> merged = new HashMap<>();
        Path root = Path.of(a[1]);
        if (Files.exists(root)) try (var s = Files.walk(root)) {
            for (Path p : (Iterable<Path>) s.filter(x -> x.toString().endsWith(".class"))::iterator) {
                ClassNode cn = new ClassNode(); new ClassReader(Files.readAllBytes(p)).accept(cn, 0);
                Map<String, int[]> m = new HashMap<>();
                Map<String, String> byName = new HashMap<>();
                for (MethodNode mn : cn.methods) if (mn.name.contains("$")) { m.put(mn.name, new int[1]); }
                for (MethodNode mn : cn.methods) for (AbstractInsnNode in : mn.instructions) {
                    if (in instanceof MethodInsnNode mi && mi.owner.equals(cn.name) && m.containsKey(mi.name)) m.get(mi.name)[0]++;
                    if (in instanceof InvokeDynamicInsnNode id) for (Object o : id.bsmArgs) if (o instanceof Handle h && h.getOwner().equals(cn.name) && m.containsKey(h.getName())) m.get(h.getName())[0]++;
                }
                merged.put(cn.name, m);
            }
        }
        Map<String, int[]> tally = new TreeMap<>();
        StringBuilder out = new StringBuilder("mod\tmixin\tkind\ttarget\tmethod\tat\tstatus\n");
        for (Scan.Inj i : Scan.injs) {
            if (i.kind.equals("Shadow") || i.kind.equals("ShadowField")) continue;
            String mod = Scan.lbl(i.jar);
            String status;
            String target = i.targetClass;
            boolean inFacade = facade.contains(target);
            String err = null;
            String mixinDots = i.mixin.replace('/', '.');
            for (String e : errors) if (e.contains(mixinDots)) { err = e; break; }
            if (!inFacade) status = "TARGET CLASS NOT IN FACADE";
            else if (err != null && (i.kind.equals("Accessor") || i.kind.equals("Invoker") || err.contains(i.handler == null ? "\u0000" : i.handler))) status = "FAILED: " + err.replaceAll(".*\t", "").replaceAll(" \\[ -> .*", "").replaceAll("for [a-z-]+\\.mixins?\\.json.*", "");
            else if (err != null && !err.contains("InvalidAccessor")) status = "FAILED (mixin): " + err.replaceAll(".*\t", "").replaceAll(" \\[ -> .*", "");
            else if (i.kind.equals("Accessor") || i.kind.equals("Invoker") || i.kind.equals("Overwrite")) status = merged.containsKey(target) ? "APPLIED" : "NOT LOADED";
            else {
                Map<String, int[]> m = merged.get(target);
                if (m == null) status = "NOT LOADED (class never loaded)";
                else {
                    int found = -1;
                    for (var e : m.entrySet()) if (i.handler != null && (e.getKey().endsWith("$" + i.handler) || e.getKey().endsWith("$" + i.handler.replaceFirst("^[a-z]+_", "")))) found = Math.max(found, 0) + e.getValue()[0];
                    status = found < 0 ? "NOT APPLIED (no handler merged)" : found == 0 ? "NOT APPLIED (0 injection points matched)" : "APPLIED x" + found;
                }
            }
            String key = mod + "\t" + status.replaceAll(" x\\d+", "").replaceAll(":.*", "");
            tally.computeIfAbsent(key, k -> new int[1])[0]++;
            String[] sel = Scan.parseSel(i.targetClass, i.method);
            String meth = sel == null ? i.method : Scan.nm(sel[1]);
            String at = i.at == null ? "" : i.at + (i.atTarget == null ? "" : " " + Scan.nm(Scan.parseSel(null, i.atTarget)[1]));
            out.append(mod).append('\t').append(i.mixin.replaceAll(".*/mixin/", "")).append('\t').append(i.kind).append('\t').append(Scan.nc(target)).append('\t').append(meth).append('\t').append(at).append('\t').append(status).append('\n');
        }
        Files.writeString(Path.of(spike + "/out/mixin-audit.tsv"), out);
        tally.forEach((k, v) -> System.out.println(String.format("%4d  %s", v[0], k)));
    }
}
