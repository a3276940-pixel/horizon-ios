import org.objectweb.asm.*;
import org.objectweb.asm.tree.*;
import java.io.*;
import java.nio.file.*;
import java.util.*;
import java.util.jar.*;
import java.util.zip.*;

/**
 * Builds the facade game jar (intermediary names):
 *   copied classes  = PURE (+ render value classes + enums) taken byte-for-byte from the intermediary vanilla jar;
 *   stub classes    = HANDLE/RENDER classes with only the members something references; bodies log a miss and return a default;
 *   hand-written    = classes from the hw jar (written in Mojang names, remapped to intermediary) merged over the stubs.
 * The closure runs to a fixpoint: copied classes are scanned like mods, stub member descriptors pull their types in.
 *
 * usage: FacadeGen <workDir> <hw-inter.jar> <out facade.jar> <mod jars...>
 */
public class FacadeGen {
    static final String MISS = "dev/horizon/facade/Miss";
    static Map<String, ClassNode> hw = new LinkedHashMap<>();
    static Map<String, byte[]> hwRes = new LinkedHashMap<>();
    static List<String> hwExtra = new ArrayList<>();

    /**
     * tiny-remapper only sees the hand-written hierarchy (which leaves out vanilla's interfaces), so overrides of
     * interface/super methods keep their Mojang name. Fix them with the vanilla hierarchy: rename declarations and call sites.
     */
    static void fixInheritedNames() {
        Map<String, Map<String, String>> fix = new HashMap<>();
        for (ClassNode h : hw.values()) {
            if (!Scan.vIdx.containsKey(h.name)) continue;
            for (MethodNode m : h.methods) {
                if (m.name.startsWith("method_") || m.name.startsWith("comp_") || m.name.startsWith("<") || m.name.startsWith("lambda$") || m.name.startsWith("horizon")) continue;
                String found = findInSupers(h.name, m.name, m.desc, new HashSet<>());
                if (found != null && !found.equals(m.name)) fix.computeIfAbsent(h.name, k -> new HashMap<>()).put(m.name + m.desc, found);
            }
        }
        int n = 0;
        for (ClassNode h : hw.values()) {
            Map<String, String> f = fix.get(h.name);
            if (f != null) for (MethodNode m : h.methods) { String r = f.get(m.name + m.desc); if (r != null) { System.out.println("  fix-name " + Scan.nc(h.name) + "." + m.name + " -> " + r); m.name = r; n++; } }
            for (MethodNode m : h.methods) for (AbstractInsnNode in : m.instructions) {
                if (in instanceof MethodInsnNode mi) {
                    for (String k = mi.owner; k != null; ) {
                        Map<String, String> ff = fix.get(k);
                        String r = ff == null ? null : ff.get(mi.name + mi.desc);
                        if (r != null) { mi.name = r; n++; break; }
                        ClassNode kv = Scan.vIdx.get(k); k = kv == null ? null : kv.superName;
                    }
                }
            }
        }
        System.out.println("inherited-name fixes applied: " + n);
    }
    /** intermediary name of a vanilla method somewhere above c whose Mojang name+desc match */
    static String findInSupers(String c, String named, String desc, Set<String> seen) {
        if (c == null || !seen.add(c)) return null;
        ClassNode v = Scan.vIdx.get(c);
        if (v == null) return null;
        for (MethodNode m : v.methods) if (m.desc.equals(desc) && named.equals(Scan.mNamed.get(m.name))) return m.name;
        String r = findInSupers(v.superName, named, desc, seen);
        if (r != null) return r;
        for (String i : v.interfaces) { r = findInSupers(i, named, desc, seen); if (r != null) return r; }
        return null;
    }

    /**
     * Static initializers of copied classes that compute a constant through handle classes (world gen, registries)
     * get that sub-expression replaced by the value a real vanilla JVM computed at build time (tools/oracle/ClinitValues).
     * ChunkPos: ChunkPyramid.GENERATION_PYRAMID.getStepTo(ChunkStatus.FULL).accumulatedDependencies().size() == 12
     * (vanilla SAFETY_MARGIN_CHUNKS = (32 + 12 + 1) * 2 = 90).
     */
    static final Map<String, Integer> FOLDS = Map.of("net/minecraft/class_1923", 12);
    static void fold(ClassNode node, List<String> warn) {
        Integer value = FOLDS.get(node.name);
        if (value == null) {
            // report other copied classes whose <clinit> reads handle/render classes: candidates for a fold
            for (MethodNode m : node.methods) if (m.name.equals("<clinit>")) for (AbstractInsnNode in : m.instructions)
                if (in instanceof FieldInsnNode f && in.getOpcode() == Opcodes.GETSTATIC && Scan.vIdx.containsKey(f.owner) && !Scan.copied(f.owner) && !hw.containsKey(f.owner))
                    clinitReads.add(Scan.nc(node.name) + " <clinit> reads " + Scan.nc(f.owner) + "." + Scan.nm(f.name));
            return;
        }
        for (MethodNode m : node.methods) if (m.name.equals("<clinit>")) {
            AbstractInsnNode start = null;
            for (AbstractInsnNode in : m.instructions.toArray()) {
                if (start == null && in instanceof FieldInsnNode f && in.getOpcode() == Opcodes.GETSTATIC && Scan.vIdx.containsKey(f.owner) && !Scan.copied(f.owner)) start = in;
                else if (start != null && in instanceof MethodInsnNode mi && Type.getReturnType(mi.desc).getSort() == Type.INT) {
                    AbstractInsnNode x = start;
                    while (x != in) { AbstractInsnNode nx = x.getNext(); m.instructions.remove(x); x = nx; }
                    m.instructions.set(in, new LdcInsnNode(value));
                    warn.add("folded a build-time constant into " + Scan.nc(node.name) + ".<clinit>: " + value);
                    return;
                }
            }
        }
    }
    static final Set<String> clinitReads = new TreeSet<>();

    /** true if a hand-written class above c (exclusive) implements name+desc concretely: then c needs no stub for it. */
    static Set<String> mixinTargetMembers;
    static boolean hwImplementsAbove(String c, String name, String desc) {
        if (name.equals("<init>")) return false;
        if (mixinTargetMembers == null) {
            mixinTargetMembers = new HashSet<>();
            for (Scan.Inj i : Scan.injs) {
                String[] s = Scan.parseSel(i.targetClass, i.method);
                if (s != null && s[0] != null) mixinTargetMembers.add(s[0] + "." + s[1] + (s[2] == null ? "" : s[2]));
            }
        }
        // a method the mods inject into must exist in this very class (Mixin targets the declaring class)
        if (mixinTargetMembers.contains(c + "." + name + desc) || mixinTargetMembers.contains(c + "." + name)) return false;
        ClassNode v = Scan.vIdx.get(c);
        for (String s = v == null ? null : v.superName; s != null; ) {
            ClassNode h = hw.get(s);
            if (h != null) for (MethodNode m : h.methods) if (m.name.equals(name) && m.desc.equals(desc) && (m.access & Opcodes.ACC_ABSTRACT) == 0) return true;
            ClassNode sv = Scan.vIdx.get(s);
            s = sv == null ? null : sv.superName;
        }
        return false;
    }

    public static void main(String[] a) throws Exception {
        String spike = a[0];
        Scan.loadVanilla(spike + "/game/client-intermediary.jar");
        Scan.loadTiny(spike + "/tools/inter2named.tiny");
        for (int i = 3; i < a.length; i++) Scan.loadModJar(Path.of(a[i]).getFileName().toString(), Files.readAllBytes(Path.of(a[i])));
        for (Scan.ModClass mc : Scan.modClasses.values()) Scan.scanClass(mc.jar, mc.bytes);
        Scan.scanMixins();
        Scan.writeReports(spike + "/out");
        Map<String, Set<String>> modRefs = new TreeMap<>();
        for (var e : Scan.refs.entrySet()) modRefs.put(e.getKey(), new TreeSet<>(e.getValue()));

        // hand-written facade classes
        try (ZipInputStream z = new ZipInputStream(new FileInputStream(a[1]))) {
            for (ZipEntry e; (e = z.getNextEntry()) != null; ) {
                if (e.isDirectory()) continue;
                byte[] b = z.readAllBytes();
                if (e.getName().endsWith(".class")) {
                    ClassNode cn = new ClassNode(); new ClassReader(b).accept(cn, 0);
                    hw.put(cn.name, cn);
                } else if (!e.getName().startsWith("META-INF/MANIFEST")) hwRes.put(e.getName(), b);
            }
        }
        fixInheritedNames();
        for (ClassNode cn : hw.values()) { ClassWriter cw = new ClassWriter(0); cn.accept(cw); Scan.scanClass("hw", cw.toByteArray()); }
        // hw classes that are vanilla classes count as referenced even if nothing else names them
        for (String n : hw.keySet()) if (Scan.vIdx.containsKey(n)) Scan.refClass(n);

        // ---------- closure ----------
        Set<String> scannedCopies = new HashSet<>();
        Map<String, Set<String>> stubDone = new HashMap<>();
        boolean changed = true; int rounds = 0;
        while (changed) {
            changed = false; rounds++;
            for (String c : new ArrayList<>(Scan.refs.keySet())) {
                ClassNode v = Scan.vIdx.get(c);
                if (Scan.copied(c)) {
                    if (scannedCopies.add(c)) { Scan.scanClass("closure", Scan.vanillaBytes.get(c)); changed = true; }
                    continue;
                }
                // stub: hierarchy + member descriptor types
                if (stubDone.computeIfAbsent(c, k -> new HashSet<>()).add("<class>")) {
                    Scan.curJar = "closure";
                    if (v.superName != null) Scan.refClass(v.superName);
                    for (String i : v.interfaces) Scan.refClass(i);
                    // super ctor used by our synthetic ctors when the super is copied
                    Scan.curJar = null; changed = true;
                }
                for (String m : new ArrayList<>(Scan.refs.get(c))) {
                    if (!stubDone.get(c).add(m)) continue;
                    changed = true;
                    String[] p = m.split(" ");
                    Scan.curJar = "closure";
                    for (Type t : descTypes(p[0].equals("m"), p[2])) Scan.refClass(t.getInternalName());
                    Scan.curJar = null;
                }
            }
            // the super of a stub that is copied needs a ctor we can call
        }
        // ---------- generate ----------
        Map<String, byte[]> out = new TreeMap<>();
        int nCopy = 0, nStub = 0, nHwMerged = 0, nHwNew = 0, nMembers = 0;
        Map<Scan.Kind, int[]> kinds = new EnumMap<>(Scan.Kind.class);
        List<String> warnings = new ArrayList<>();
        Set<String> present = new HashSet<>(Scan.refs.keySet());
        present.addAll(hw.keySet());
        try (PrintWriter w = new PrintWriter(spike + "/out/facade-classes.txt", "UTF-8")) {
            for (String c : Scan.refs.keySet()) {
                Scan.Kind k = Scan.classify(c);
                boolean cp = Scan.copied(c);
                int[] kc = kinds.computeIfAbsent(k, x -> new int[4]);
                ClassNode node;
                if (cp) { node = new ClassNode(); new ClassReader(Scan.vanillaBytes.get(c)).accept(node, 0); nCopy++; kc[0]++; fold(node, warnings); }
                else { node = stub(c, present); nStub++; kc[1]++; nMembers += node.methods.size() + node.fields.size(); kc[2] += node.methods.size() + node.fields.size(); }
                String tag = cp ? "COPY" : "STUB";
                if (hw.containsKey(c) && cp) warnings.add(Scan.nc(c) + ": hand-written version ignored, the class is copied from vanilla");
                else if (hw.containsKey(c)) {
                    ClassNode h = hw.get(c);
                    for (MethodNode m : h.methods) {
                        boolean inVanilla = Scan.vIdx.get(c).methods.stream().anyMatch(v -> v.name.equals(m.name) && v.desc.equals(m.desc));
                        if (!inVanilla && !m.name.startsWith("lambda$") && (m.access & Opcodes.ACC_SYNTHETIC) == 0) hwExtra.add(Scan.nc(c).replaceAll(".*/", "") + "." + m.name + Scan.ndesc(m.desc));
                    }
                    node = merge(node, h, warnings); nHwMerged++; kc[3]++; tag += "+HW";
                }
                ClassWriter cw = new ClassWriter(0);
                node.accept(cw);
                out.put(c + ".class", cw.toByteArray());
                boolean modRef = modRefs.containsKey(c);
                w.println(String.format("%-6s %-8s %s %s%s", k, tag, Scan.nc(c), c, modRef ? "" : "   (closure only)"));
            }
            for (var e : hw.entrySet()) if (!Scan.vIdx.containsKey(e.getKey())) {
                ClassWriter cw = new ClassWriter(0); e.getValue().accept(cw); out.put(e.getKey() + ".class", cw.toByteArray()); nHwNew++;
                w.println("HW     NEW      " + e.getKey());
            }
        }
        widenHwCrossClassAccess(out);
        // resources the copied code loads
        try (ZipFile z = new ZipFile(spike + "/game/client-intermediary.jar")) {
            for (String r : new String[]{"assets/minecraft/lang/en_us.json", "version.json"}) { ZipEntry e = z.getEntry(r); if (e != null) out.put(r, z.getInputStream(e).readAllBytes()); }
        }
        // Intermediary -> Mojang field names: facade stubs keep intermediary member names, while
        // reflection helpers (Blocks/Items/Fluids/BlockStateProperties constants) look up Mojang names.
        {
            StringBuilder names = new StringBuilder();
            for (var e : new TreeMap<>(Scan.fNamed).entrySet()) {
                names.append(e.getKey()).append('\t').append(e.getValue()).append('\n');
            }
            out.put("dev/horizon/facade/field-names.tsv",
                names.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
        }
        out.putAll(hwRes);
        try (JarOutputStream jo = new JarOutputStream(new FileOutputStream(a[2]))) {
            for (var e : out.entrySet()) { jo.putNextEntry(new JarEntry(e.getKey())); jo.write(e.getValue()); jo.closeEntry(); }
        }
        for (String s : warnings) System.out.println("WARN " + s);
        Files.write(Path.of(spike + "/out/hw-extra-members.txt"), hwExtra);
        Files.write(Path.of(spike + "/out/clinit-hazards.txt"), clinitReads);
        System.out.println("copied classes whose static init reads stub classes (may NPE at class init): " + clinitReads.size() + " -> out/clinit-hazards.txt");
        System.out.println("hand-written members that are not vanilla members (Horizon-only API or a name/desc mistake): " + hwExtra.size() + " -> out/hw-extra-members.txt");
        System.out.println("closure rounds " + rounds + "; classes copied=" + nCopy + " stubbed=" + nStub + " (stub members " + nMembers + ") hw merged=" + nHwMerged + " hw new=" + nHwNew + "; jar entries " + out.size());
        for (var e : kinds.entrySet()) System.out.println("  " + e.getKey() + ": copied " + e.getValue()[0] + ", stubbed " + e.getValue()[1] + " (" + e.getValue()[2] + " members), hand-written " + e.getValue()[3]);
        // classes referenced directly by the mods, by kind
        Map<String, int[]> direct = new TreeMap<>();
        for (var e : modRefs.entrySet()) {
            String key = Scan.classify(e.getKey()) + (Scan.copied(e.getKey()) ? "/copy" : "/stub");
            direct.computeIfAbsent(key, x -> new int[2]); direct.get(key)[0]++; direct.get(key)[1] += e.getValue().size();
        }
        System.out.println("  referenced directly by the mods: " + direct.entrySet().stream().map(x -> x.getKey() + "=" + x.getValue()[0] + " classes/" + x.getValue()[1] + " members").toList());
    }

    static List<Type> descTypes(boolean method, String desc) {
        List<Type> l = new ArrayList<>();
        if (method) { for (Type t : Type.getArgumentTypes(desc)) l.add(t); l.add(Type.getReturnType(desc)); } else l.add(Type.getType(desc));
        List<Type> r = new ArrayList<>();
        for (Type t : l) { while (t.getSort() == Type.ARRAY) t = t.getElementType(); if (t.getSort() == Type.OBJECT) r.add(t); }
        return r;
    }

    /** Build a stub class with only the referenced members (bodies: Miss.hit + default return). */
    static ClassNode stub(String c, Set<String> present) {
        ClassNode v = new ClassNode(); new ClassReader(Scan.vanillaBytes.get(c)).accept(v, ClassReader.SKIP_CODE);
        ClassNode s = new ClassNode();
        s.version = Opcodes.V21;
        s.access = v.access & ~Opcodes.ACC_ENUM & ~Opcodes.ACC_RECORD;
        s.name = v.name; s.superName = v.superName; s.interfaces = new ArrayList<>(v.interfaces); s.signature = v.signature;
        s.sourceFile = "facade-stub";
        boolean iface = (v.access & Opcodes.ACC_INTERFACE) != 0;
        Set<String> want = Scan.refs.getOrDefault(c, Set.of());
        for (FieldNode f : v.fields) if (want.contains("f " + f.name + " " + f.desc)) {
            int acc = f.access;
            if (f.value == null && !iface) acc &= ~Opcodes.ACC_FINAL; // let Horizon fill it
            s.fields.add(new FieldNode(acc, f.name, f.desc, f.signature, f.value));
        }
        boolean hasNoArg = false;
        for (MethodNode m : v.methods) {
            if (!want.contains("m " + m.name + " " + m.desc)) continue;
            if (m.name.equals("<clinit>")) continue;
            if (hwImplementsAbove(c, m.name, m.desc)) continue; // inherit the hand-written body
            MethodNode n = new MethodNode(m.access & ~Opcodes.ACC_NATIVE & ~Opcodes.ACC_SYNCHRONIZED, m.name, m.desc, m.signature, m.exceptions.toArray(new String[0]));
            if ((m.access & Opcodes.ACC_ABSTRACT) == 0) body(s, n, iface);
            if (m.name.equals("<init>") && m.desc.equals("()V")) hasNoArg = true;
            s.methods.add(n);
        }
        if (!iface && !hasNoArg) {
            MethodNode n = new MethodNode(Opcodes.ACC_PUBLIC | Opcodes.ACC_SYNTHETIC, "<init>", "()V", null, null);
            body(s, n, false);
            s.methods.add(n);
        }
        // nest info: keep entries for classes that exist in the facade
        for (InnerClassNode ic : v.innerClasses) if (present.contains(ic.name) && (ic.outerName == null || present.contains(ic.outerName))) s.innerClasses.add(ic);
        if (v.outerClass != null && present.contains(v.outerClass)) { s.outerClass = v.outerClass; }
        // keep vanilla nest membership for classes that exist in the facade
        if (v.nestHostClass != null && present.contains(v.nestHostClass)) s.nestHostClass = v.nestHostClass;
        if (v.nestMembers != null && !v.nestMembers.isEmpty()) {
            List<String> kept = new ArrayList<>();
            for (String nm : v.nestMembers) if (present.contains(nm)) kept.add(nm);
            if (!kept.isEmpty()) s.nestMembers = kept;
        }
        return s;
    }

    static void body(ClassNode owner, MethodNode n, boolean iface) {
        InsnList il = n.instructions;
        if (n.name.equals("<init>")) {
            il.add(new VarInsnNode(Opcodes.ALOAD, 0));
            superCtor(owner.superName, il);
            il.add(new InsnNode(Opcodes.RETURN));
            n.maxStack = 8; n.maxLocals = Type.getArgumentsAndReturnSizes(n.desc) >> 2;
            return;
        }
        il.add(new LdcInsnNode(Scan.nc(owner.name).replaceAll(".*/", "") + "." + Scan.nm(n.name) + Scan.ndesc(n.desc)));
        il.add(new MethodInsnNode(Opcodes.INVOKESTATIC, MISS, "hit", "(Ljava/lang/String;)V", false));
        Type r = Type.getReturnType(n.desc);
        il.add(defaultValue(r));
        il.add(new InsnNode(r.getOpcode(Opcodes.IRETURN)));
        if (r.getSort() == Type.VOID) { il.remove(il.getLast().getPrevious()); }
        n.maxStack = 2; n.maxLocals = Type.getArgumentsAndReturnSizes(n.desc) >> 2;
    }
    static AbstractInsnNode defaultValue(Type t) {
        switch (t.getSort()) {
            case Type.VOID: return new InsnNode(Opcodes.NOP);
            case Type.LONG: return new InsnNode(Opcodes.LCONST_0);
            case Type.FLOAT: return new InsnNode(Opcodes.FCONST_0);
            case Type.DOUBLE: return new InsnNode(Opcodes.DCONST_0);
            case Type.OBJECT: case Type.ARRAY: return new InsnNode(Opcodes.ACONST_NULL);
            default: return new InsnNode(Opcodes.ICONST_0);
        }
    }
    /** invokespecial a constructor of the super class: our synthetic ()V for stubs, else the cheapest real one with default args. */
    static void superCtor(String sup, InsnList il) {
        String desc = "()V";
        if (Scan.vIdx.containsKey(sup) && Scan.copied(sup)) {
            desc = null;
            for (MethodNode m : Scan.vIdx.get(sup).methods) if (m.name.equals("<init>") && (m.access & Opcodes.ACC_PRIVATE) == 0) { if (desc == null || m.desc.length() < desc.length()) desc = m.desc; }
            if (desc == null) desc = "()V";
        } else if (!Scan.vIdx.containsKey(sup)) {
            try {
                Class<?> k = Class.forName(sup.replace('/', '.'), false, FacadeGen.class.getClassLoader());
                boolean noArg = false; String best = null;
                for (var ct : k.getDeclaredConstructors()) {
                    if (java.lang.reflect.Modifier.isPrivate(ct.getModifiers())) continue;
                    String d = Type.getConstructorDescriptor(ct);
                    if (d.equals("()V")) noArg = true;
                    if (best == null || d.length() < best.length()) best = d;
                }
                desc = noArg ? "()V" : (best != null ? best : "()V");
            } catch (Throwable t) { desc = "()V"; }
        }
        for (Type t : Type.getArgumentTypes(desc)) il.add(defaultValue(t));
        il.add(new MethodInsnNode(Opcodes.INVOKESPECIAL, sup, "<init>", desc, false));
    }

    /** hand-written class wins member by member; hierarchy follows the hand-written class when it differs. */
    static ClassNode merge(ClassNode base, ClassNode h, List<String> warn) {
        boolean superChanged = !Objects.equals(base.superName, h.superName);
        if (superChanged) {
            warn.add(Scan.nc(base.name) + ": hand-written super " + h.superName + " != vanilla " + base.superName + " (adopting hand-written)");
            base.superName = h.superName;
            base.signature = h.signature;
        }
        Map<String, MethodNode> hm = new LinkedHashMap<>();
        for (MethodNode m : h.methods) hm.put(m.name + m.desc, m);
        List<MethodNode> ms = new ArrayList<>();
        for (MethodNode m : base.methods) {
            MethodNode r = hm.remove(m.name + m.desc);
            if (r == null && m.name.equals("<init>") && m.desc.equals("()V") && (m.access & Opcodes.ACC_SYNTHETIC) != 0) {
                // keep a ()V ctor for generated stub subclasses, but it must chain to the hand-written super correctly: rebuild it
                MethodNode n = new MethodNode(Opcodes.ACC_PUBLIC | Opcodes.ACC_SYNTHETIC, "<init>", "()V", null, null);
                body(base, n, false); ms.add(n); continue;
            }
            if (r == null && superChanged && m.name.equals("<init>")) {
                // hand-written super adopted: rebuild this stub constructor to chain to the new superclass
                MethodNode n = new MethodNode(m.access, m.name, m.desc, m.signature, m.exceptions.toArray(new String[0]));
                body(base, n, false); ms.add(n); continue;
            }
            if (r == null && hm.isEmpty() && false) continue;
            ms.add(r != null ? r : m);
        }
        ms.addAll(hm.values());
        // keep a ()V ctor only if hw or vanilla really has one; otherwise re-add synthetic if no ctor at all
        boolean anyCtor = ms.stream().anyMatch(m -> m.name.equals("<init>"));
        if (!anyCtor && (base.access & Opcodes.ACC_INTERFACE) == 0) {
            MethodNode n = new MethodNode(Opcodes.ACC_PUBLIC | Opcodes.ACC_SYNTHETIC, "<init>", "()V", null, null);
            body(base, n, false); ms.add(n);
        }
        base.methods = ms;
        Map<String, FieldNode> fm = new LinkedHashMap<>();
        for (FieldNode f : base.fields) fm.put(f.name, f);
        for (FieldNode f : h.fields) fm.put(f.name, f);
        base.fields = new ArrayList<>(fm.values());
        for (String i : h.interfaces) if (!base.interfaces.contains(i)) base.interfaces.add(i);
        if ((h.access & Opcodes.ACC_ABSTRACT) == 0) base.access &= ~Opcodes.ACC_ABSTRACT;
        base.version = Math.max(base.version, h.version);
        base.sourceFile = "facade-hw";
        // keep hw nest info (lambdas/anonymous classes)
        Set<String> seen = new HashSet<>();
        for (InnerClassNode ic : base.innerClasses) seen.add(ic.name);
        for (InnerClassNode ic : h.innerClasses) if (seen.add(ic.name)) base.innerClasses.add(ic);
        if ((h.access & Opcodes.ACC_PUBLIC) != 0) base.access |= Opcodes.ACC_PUBLIC;
        return base;
    }

    static Set<String> widenTargets;
    static boolean widenRestricted;
    /**
     * FacadeGen drops NestHost/NestMembers when merging and tiny-remapper can leave hand-written-only nested
     * classes in their Mojang-named package while the mapped outer moves to an intermediary package. Java 21
     * nestmate/private access across classes then throws IllegalAccessError at runtime even though the source
     * compiled. Widen every non-public member/class that hand-written output code references from another class:
     * private cross-class accesses become public, and package-private/protected ones become public when caller and
     * declaration are in different packages. All output classes are scanned as callers; hand-written callers may
     * widen any output class, while copied/vanilla callers only widen hand-written facade targets.
     */
    static void widenHwCrossClassAccess(Map<String, byte[]> out) {
        Map<String, ClassNode> nodes = new LinkedHashMap<>();
        for (var e : out.entrySet()) {
            if (!e.getKey().endsWith(".class")) continue;
            ClassNode cn = new ClassNode();
            new ClassReader(e.getValue()).accept(cn, 0);
            nodes.put(cn.name, cn);
        }
        Set<String> hwTargets = new HashSet<>();
        for (String n : hw.keySet()) if (!(Scan.vIdx.containsKey(n) && Scan.copied(n))) hwTargets.add(n);
        widenTargets = hwTargets;
        Set<String> changed = new TreeSet<>();
        int[] counts = new int[2];
        for (ClassNode caller : nodes.values()) {
            widenRestricted = !hwTargets.contains(caller.name);
            String callerPkg = pkgOf(caller.name);
            for (MethodNode m : caller.methods) {
                if (m.instructions == null) continue;
                for (AbstractInsnNode in : m.instructions) {
                    if (in instanceof MethodInsnNode mi) widenMember(nodes, changed, counts, caller, callerPkg, mi.owner, mi.name, mi.desc, true);
                    else if (in instanceof FieldInsnNode fi) widenMember(nodes, changed, counts, caller, callerPkg, fi.owner, fi.name, fi.desc, false);
                    else if (in instanceof TypeInsnNode ti) widenClass(nodes, changed, counts, caller, typeName(ti.desc));
                    else if (in instanceof MultiANewArrayInsnNode ma) widenClass(nodes, changed, counts, caller, typeName(ma.desc));
                    else if (in instanceof InvokeDynamicInsnNode id) {
                        widenHandle(nodes, changed, counts, caller, callerPkg, id.bsm);
                        if (id.bsmArgs != null) for (Object arg : id.bsmArgs) widenConst(nodes, changed, counts, caller, callerPkg, arg);
                    } else if (in instanceof LdcInsnNode ld) widenConst(nodes, changed, counts, caller, callerPkg, ld.cst);
                }
            }
        }
        widenRestricted = false;
        widenTargets = null;
        for (String c : changed) {
            ClassWriter cw = new ClassWriter(0);
            nodes.get(c).accept(cw);
            out.put(c + ".class", cw.toByteArray());
        }
        System.out.println("widen cross-class access: " + counts[0] + " classes, " + counts[1] + " members (hand-written facade calls)");
    }

    static String pkgOf(String internal) {
        int i = internal.lastIndexOf('/');
        return i < 0 ? "" : internal.substring(0, i);
    }

    static String typeName(String desc) {
        if (desc == null) return null;
        if (!desc.startsWith("[")) return desc;
        Type t = Type.getType(desc);
        while (t.getSort() == Type.ARRAY) t = t.getElementType();
        return t.getSort() == Type.OBJECT ? t.getInternalName() : null;
    }

    static void widenClass(Map<String, ClassNode> nodes, Set<String> changed, int[] counts, ClassNode caller, String target) {
        if (target == null || target.equals(caller.name)) return;
        ClassNode tn = nodes.get(target);
        if (tn == null || (tn.access & Opcodes.ACC_PUBLIC) != 0) return;
        if (widenRestricted && !widenTargets.contains(target)) return;
        tn.access |= Opcodes.ACC_PUBLIC;
        changed.add(target);
        counts[0]++;
    }

    static void widenConst(Map<String, ClassNode> nodes, Set<String> changed, int[] counts, ClassNode caller, String callerPkg, Object c) {
        if (c instanceof Type t) {
            Type e = t;
            while (e.getSort() == Type.ARRAY) e = e.getElementType();
            if (e.getSort() == Type.OBJECT) widenClass(nodes, changed, counts, caller, e.getInternalName());
        } else if (c instanceof Handle h) {
            widenHandle(nodes, changed, counts, caller, callerPkg, h);
        } else if (c instanceof ConstantDynamic cd) {
            widenHandle(nodes, changed, counts, caller, callerPkg, cd.getBootstrapMethod());
            for (int i = 0; i < cd.getBootstrapMethodArgumentCount(); i++) {
                widenConst(nodes, changed, counts, caller, callerPkg, cd.getBootstrapMethodArgument(i));
            }
        }
    }

    static void widenHandle(Map<String, ClassNode> nodes, Set<String> changed, int[] counts, ClassNode caller, String callerPkg, Handle h) {
        if (h == null) return;
        int tag = h.getTag();
        boolean field = tag >= Opcodes.H_GETFIELD && tag <= Opcodes.H_PUTSTATIC;
        widenMember(nodes, changed, counts, caller, callerPkg, h.getOwner(), h.getName(), h.getDesc(), !field);
    }

    static void widenMember(Map<String, ClassNode> nodes, Set<String> changed, int[] counts, ClassNode caller, String callerPkg, String owner, String name, String desc, boolean method) {
        if (owner == null) return;
        widenClass(nodes, changed, counts, caller, owner);
        if (owner.equals(caller.name)) return;
        ClassNode decl = findDeclaring(nodes, owner, name, desc, method);
        if (decl == null || decl.name.equals(caller.name)) return;
        if (widenRestricted && !widenTargets.contains(decl.name)) return;
        boolean samePkg = pkgOf(decl.name).equals(callerPkg);
        if (method) {
            for (MethodNode m : decl.methods) {
                if (!m.name.equals(name) || !m.desc.equals(desc)) continue;
                boolean priv = (m.access & Opcodes.ACC_PRIVATE) != 0;
                if ((m.access & Opcodes.ACC_PUBLIC) == 0 && (priv || !samePkg)) {
                    m.access = (m.access & ~(Opcodes.ACC_PRIVATE | Opcodes.ACC_PROTECTED)) | Opcodes.ACC_PUBLIC;
                    changed.add(decl.name);
                    counts[1]++;
                }
                return;
            }
        } else {
            for (FieldNode f : decl.fields) {
                if (!f.name.equals(name) || !f.desc.equals(desc)) continue;
                boolean priv = (f.access & Opcodes.ACC_PRIVATE) != 0;
                if ((f.access & Opcodes.ACC_PUBLIC) == 0 && (priv || !samePkg)) {
                    f.access = (f.access & ~(Opcodes.ACC_PRIVATE | Opcodes.ACC_PROTECTED)) | Opcodes.ACC_PUBLIC;
                    changed.add(decl.name);
                    counts[1]++;
                }
                return;
            }
        }
    }

    static ClassNode findDeclaring(Map<String, ClassNode> nodes, String owner, String name, String desc, boolean method) {
        Deque<String> q = new ArrayDeque<>();
        Set<String> seen = new HashSet<>();
        q.add(owner);
        while (!q.isEmpty()) {
            String c = q.poll();
            if (!seen.add(c)) continue;
            ClassNode n = nodes.get(c);
            if (n == null) continue;
            if (method) {
                for (MethodNode m : n.methods) if (m.name.equals(name) && m.desc.equals(desc)) return n;
            } else {
                for (FieldNode f : n.fields) if (f.name.equals(name) && f.desc.equals(desc)) return n;
            }
            if (n.superName != null) q.add(n.superName);
            if (n.interfaces != null) q.addAll(n.interfaces);
        }
        return null;
    }
}
