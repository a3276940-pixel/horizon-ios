import org.objectweb.asm.*;
import org.objectweb.asm.tree.*;
import org.objectweb.asm.commons.*;
import com.google.gson.*;
import java.io.*;
import java.nio.file.*;
import java.util.*;
import java.util.zip.*;

/**
 * Static scanner for the facade spike.
 *  - indexes the intermediary vanilla client jar,
 *  - reads every class of the given mod jars (and their jar-in-jar entries),
 *  - records every net/minecraft + com/mojang class and member they reference (resolving inherited members
 *    through mod class hierarchies onto the declaring vanilla class),
 *  - parses mixin configs + refmaps and lists every mixin, injector, @At and accessor target.
 * Output: refs (class -> members), mixin catalog. Used by FacadeGen.
 */
public class Scan {
    // ---------- vanilla index ----------
    public static final Map<String, byte[]> vanillaBytes = new HashMap<>();
    public static final Map<String, ClassNode> vIdx = new HashMap<>();
    public static final Map<String, String> cNamed = new HashMap<>(), mNamed = new HashMap<>(), fNamed = new HashMap<>();
    public static final Set<String> libClasses = new HashSet<>();

    public static void loadVanilla(String jar) throws IOException {
        try (ZipFile z = new ZipFile(jar)) {
            for (Enumeration<? extends ZipEntry> e = z.entries(); e.hasMoreElements(); ) {
                ZipEntry en = e.nextElement();
                if (!en.getName().endsWith(".class")) continue;
                byte[] b = z.getInputStream(en).readAllBytes();
                String n = en.getName().substring(0, en.getName().length() - 6);
                vanillaBytes.put(n, b);
                ClassNode cn = new ClassNode();
                new ClassReader(b).accept(cn, ClassReader.SKIP_CODE | ClassReader.SKIP_DEBUG | ClassReader.SKIP_FRAMES);
                vIdx.put(n, cn);
            }
        }
    }
    public static void loadTiny(String f) throws IOException {
        for (String l : Files.readAllLines(Path.of(f))) {
            String[] p = l.split("\t", -1);
            if (p.length >= 3 && p[0].equals("c")) cNamed.put(p[1], p[2]);
            else if (p.length >= 5 && p[0].isEmpty() && p[1].equals("m")) mNamed.put(p[3], p[4]);
            else if (p.length >= 5 && p[0].isEmpty() && p[1].equals("f")) fNamed.put(p[3], p[4]);
        }
    }
    public static String nc(String c) { // named class (nested classes: map outer + inner each)
        String n = cNamed.get(c);
        return n != null ? n : c;
    }
    public static String nm(String m) { String n = mNamed.get(m); if (n == null) n = fNamed.get(m); return n != null ? n : m; }
    public static String ndesc(String d) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < d.length(); i++) {
            char ch = d.charAt(i);
            if (ch == 'L') { int j = d.indexOf(';', i); String c = d.substring(i + 1, j); String s = nc(c); int k = s.lastIndexOf('/'); sb.append(s.substring(k + 1)); i = j; }
            else sb.append(ch);
        }
        return sb.toString();
    }
    public static boolean isGame(String c) {
        return c != null && (c.startsWith("net/minecraft/") || c.startsWith("com/mojang/blaze3d/") || c.startsWith("com/mojang/math/") || c.startsWith("com/mojang/realmsclient/")) && vIdx.containsKey(c);
    }

    // ---------- mod classes ----------
    public static class ModClass { String jar; String name; byte[] bytes; ClassNode node; }
    public static final Map<String, ModClass> modClasses = new LinkedHashMap<>();
    public static final List<String[]> mixinConfigs = new ArrayList<>(); // jar, configJson, refmapJson
    public static final Map<String, byte[]> modJarBytes = new LinkedHashMap<>();

    public static void loadModJar(String label, byte[] jarBytes) throws IOException {
        modJarBytes.put(label, jarBytes);
        Map<String, byte[]> files = new LinkedHashMap<>();
        try (ZipInputStream z = new ZipInputStream(new ByteArrayInputStream(jarBytes))) {
            for (ZipEntry e; (e = z.getNextEntry()) != null; ) if (!e.isDirectory()) files.put(e.getName(), z.readAllBytes());
        }
        for (var en : files.entrySet()) {
            String n = en.getKey();
            if (n.endsWith(".class") && !n.startsWith("META-INF/")) {
                ModClass mc = new ModClass(); mc.jar = label; mc.name = n.substring(0, n.length() - 6); mc.bytes = en.getValue();
                mc.node = new ClassNode(); new ClassReader(mc.bytes).accept(mc.node, ClassReader.SKIP_FRAMES);
                modClasses.put(mc.name, mc);
            } else if (n.startsWith("META-INF/jars/") && n.endsWith(".jar")) {
                loadModJar(label + "!" + n.substring(14), en.getValue());
            }
        }
        if (files.containsKey("fabric.mod.json")) {
            JsonObject fmj = JsonParser.parseString(new String(files.get("fabric.mod.json"), "UTF-8")).getAsJsonObject();
            if (fmj.has("mixins")) for (JsonElement el : fmj.getAsJsonArray("mixins")) {
                String cfg = el.isJsonPrimitive() ? el.getAsString() : el.getAsJsonObject().get("config").getAsString();
                byte[] cb = files.get(cfg);
                if (cb == null) continue;
                JsonObject cj = JsonParser.parseString(new String(cb, "UTF-8")).getAsJsonObject();
                String rm = cj.has("refmap") ? cj.get("refmap").getAsString() : null;
                String rmj = rm != null && files.containsKey(rm) ? new String(files.get(rm), "UTF-8") : "{\"mappings\":{}}";
                mixinConfigs.add(new String[]{label, cfg, new String(cb, "UTF-8"), rmj});
            }
        }
    }

    // ---------- references ----------
    /** class -> set of member keys "f name desc" / "m name desc" (declaring vanilla class). */
    public static final Map<String, Set<String>> refs = new TreeMap<>();
    /** class -> set of jars that reference it */
    public static final Map<String, Set<String>> refBy = new TreeMap<>();
    public static String curJar;

    public static void refClass(String c) {
        if (c == null) return;
        if (c.startsWith("[")) { Type t = Type.getType(c); while (t.getSort() == Type.ARRAY) t = t.getElementType(); if (t.getSort() == Type.OBJECT) refClass(t.getInternalName()); return; }
        if (!isGame(c)) return;
        refs.computeIfAbsent(c, k -> new TreeSet<>());
        if (curJar != null) refBy.computeIfAbsent(c, k -> new TreeSet<>()).add(curJar);
    }
    public static void refMember(String owner, String name, String desc, boolean method) {
        if (owner == null) return;
        if (owner.startsWith("[")) return;
        String decl;
        if (isGame(owner)) decl = resolveVanilla(owner, name, desc, method);
        else if (modClasses.containsKey(owner)) {
            if (!(name.startsWith("method_") || name.startsWith("field_") || name.startsWith("comp_"))) return;
            decl = resolveThroughMods(owner, name, desc, method);
        } else return;
        if (decl == null) { if (isGame(owner)) decl = owner; else return; }
        refClass(decl);
        refs.get(decl).add((method ? "m " : "f ") + name + " " + desc);
    }
    /** Walk vanilla hierarchy from c to find the class that declares name+desc. */
    public static String resolveVanilla(String c, String name, String desc, boolean method) {
        Deque<String> q = new ArrayDeque<>(); q.add(c); Set<String> seen = new HashSet<>();
        while (!q.isEmpty()) {
            String k = q.poll(); if (!seen.add(k)) continue;
            ClassNode cn = vIdx.get(k); if (cn == null) continue;
            if (method) { for (MethodNode m : cn.methods) if (m.name.equals(name) && m.desc.equals(desc)) return k; }
            else { for (FieldNode f : cn.fields) if (f.name.equals(name) && f.desc.equals(desc)) return k; }
            if (cn.superName != null) q.add(cn.superName);
            q.addAll(cn.interfaces);
        }
        return null;
    }
    static String resolveThroughMods(String c, String name, String desc, boolean method) {
        Deque<String> q = new ArrayDeque<>(); q.add(c); Set<String> seen = new HashSet<>();
        while (!q.isEmpty()) {
            String k = q.poll(); if (!seen.add(k)) continue;
            if (isGame(k)) { String r = resolveVanilla(k, name, desc, method); if (r != null) return r; continue; }
            ModClass mc = modClasses.get(k); if (mc == null) continue;
            if (mc.node.superName != null) q.add(mc.node.superName);
            q.addAll(mc.node.interfaces);
        }
        return null;
    }

    static class Rec extends Remapper {
        @Override public String map(String internalName) { refClass(internalName); return internalName; }
        @Override public String mapMethodName(String owner, String name, String desc) { refMember(owner, name, desc, true); return name; }
        @Override public String mapFieldName(String owner, String name, String desc) { refMember(owner, name, desc, false); return name; }
        @Override public String mapInvokeDynamicMethodName(String name, String desc) { return name; }
        @Override public String mapRecordComponentName(String owner, String name, String desc) { return name; }
    }

    /** Scan one class's bytes for references. Also: methods it declares that override vanilla methods. */
    public static void scanClass(String jar, byte[] b) {
        curJar = jar;
        ClassReader cr = new ClassReader(b);
        cr.accept(new ClassRemapper(new ClassNode(), new Rec()), 0);
        // overrides of inherited vanilla methods count as references (Horizon will call them virtually)
        ClassNode cn = new ClassNode(); cr.accept(cn, ClassReader.SKIP_CODE);
        if (!isGame(cn.name)) {
            for (MethodNode m : cn.methods) if (m.name.startsWith("method_") || m.name.startsWith("comp_")) {
                String d = cn.superName == null ? null : resolveThroughMods(cn.name, m.name, m.desc, true);
                if (d != null) refMember(d, m.name, m.desc, true);
            }
        }
        curJar = null;
    }

    // ---------- mixins ----------
    public static class Inj { public String jar, mixin, kind, targetClass, method, at, atTarget, extra; public boolean isMixinAccessorIface; public String handler; }
    public static String curHandler;
    public static final List<Inj> injs = new ArrayList<>();
    public static final Map<String, Set<String>> mixinTargets = new TreeMap<>(); // target class -> mixins

    static final Map<String, String> ANN = new LinkedHashMap<>();
    static {
        ANN.put("Lorg/spongepowered/asm/mixin/injection/Inject;", "Inject");
        ANN.put("Lorg/spongepowered/asm/mixin/injection/Redirect;", "Redirect");
        ANN.put("Lorg/spongepowered/asm/mixin/injection/ModifyArg;", "ModifyArg");
        ANN.put("Lorg/spongepowered/asm/mixin/injection/ModifyArgs;", "ModifyArgs");
        ANN.put("Lorg/spongepowered/asm/mixin/injection/ModifyVariable;", "ModifyVariable");
        ANN.put("Lorg/spongepowered/asm/mixin/injection/ModifyConstant;", "ModifyConstant");
        ANN.put("Lcom/llamalad7/mixinextras/injector/wrapoperation/WrapOperation;", "WrapOperation");
        ANN.put("Lcom/llamalad7/mixinextras/injector/ModifyExpressionValue;", "ModifyExpressionValue");
        ANN.put("Lcom/llamalad7/mixinextras/injector/ModifyReturnValue;", "ModifyReturnValue");
        ANN.put("Lcom/llamalad7/mixinextras/injector/v2/WrapWithCondition;", "WrapWithCondition");
        ANN.put("Lcom/llamalad7/mixinextras/injector/WrapWithCondition;", "WrapWithCondition");
        ANN.put("Lcom/llamalad7/mixinextras/injector/wrapmethod/WrapMethod;", "WrapMethod");
        ANN.put("Lorg/spongepowered/asm/mixin/gen/Accessor;", "Accessor");
        ANN.put("Lorg/spongepowered/asm/mixin/gen/Invoker;", "Invoker");
        ANN.put("Lorg/spongepowered/asm/mixin/Overwrite;", "Overwrite");
        ANN.put("Lorg/spongepowered/asm/mixin/Shadow;", "Shadow");
    }

    @SuppressWarnings("unchecked")
    static Map<String, Object> annMap(AnnotationNode a) {
        Map<String, Object> m = new LinkedHashMap<>();
        if (a.values != null) for (int i = 0; i < a.values.size(); i += 2) m.put((String) a.values.get(i), a.values.get(i + 1));
        return m;
    }
    @SuppressWarnings("unchecked")
    static List<Object> list(Object o) { if (o == null) return List.of(); if (o instanceof List) return (List<Object>) o; return List.of(o); }

    public static void scanMixins() {
        for (String[] cfgArr : mixinConfigs) {
            String jar = cfgArr[0];
            JsonObject cfg = JsonParser.parseString(cfgArr[2]).getAsJsonObject();
            JsonObject rm = JsonParser.parseString(cfgArr[3]).getAsJsonObject().getAsJsonObject("mappings");
            String pkg = cfg.get("package").getAsString().replace('.', '/');
            List<String> names = new ArrayList<>();
            for (String sec : new String[]{"mixins", "client"}) if (cfg.has(sec)) for (JsonElement e : cfg.getAsJsonArray(sec)) names.add(pkg + "/" + e.getAsString().replace('.', '/'));
            for (String mn : names) {
                ModClass mc = modClasses.get(mn);
                if (mc == null) { System.err.println("missing mixin class " + mn); continue; }
                JsonObject rmc = rm != null && rm.has(mn) ? rm.getAsJsonObject(mn) : new JsonObject();
                List<String> targets = new ArrayList<>();
                for (AnnotationNode a : inv(mc.node)) if (a.desc.equals("Lorg/spongepowered/asm/mixin/Mixin;")) {
                    Map<String, Object> m = annMap(a);
                    for (Object t : list(m.get("value"))) targets.add(((Type) t).getInternalName());
                    for (Object t : list(m.get("targets"))) { String s = (String) t; String r = rmc.has(s) ? rmc.get(s).getAsString() : s; targets.add(r.replace('.', '/')); }
                }
                boolean iface = (mc.node.access & Opcodes.ACC_INTERFACE) != 0;
                for (String t : targets) { mixinTargets.computeIfAbsent(t, k -> new TreeSet<>()).add(mn); curJar = jar; refClass(t); curJar = null; }
                for (MethodNode m : mc.node.methods) for (AnnotationNode a : allAnn(m.visibleAnnotations, m.invisibleAnnotations)) {
                    curHandler = m.name;
                    String kind = ANN.get(a.desc); if (kind == null) continue;
                    Map<String, Object> am = annMap(a);
                    for (String t : targets) {
                        if (kind.equals("Shadow") || kind.equals("Overwrite")) {
                            String name = m.name;
                            Object pre = am.get("prefix"); if (pre != null && name.startsWith((String) pre)) name = name.substring(((String) pre).length());
                            else if (name.startsWith("shadow$")) name = name.substring(7);
                            add(jar, mn, kind, t, name + m.desc, null, null, null, true);
                            continue;
                        }
                        if (kind.equals("Accessor") || kind.equals("Invoker")) {
                            String v = (String) am.get("value");
                            String key = v != null ? v : guessAccessor(m, kind);
                            String r = rmc.has(key) ? rmc.get(key).getAsString() : (v != null ? v : guessAccessor(m, kind));
                            add(jar, mn, kind, t, r, null, null, m.desc, true);
                            continue;
                        }
                        List<Object> meths = list(am.get("method"));
                        List<Object> ats = new ArrayList<>(list(am.get("at")));
                        if (am.get("slice") != null) {}
                        Object constant = am.get("constant");
                        for (Object mo : meths) {
                            String s = (String) mo; String r = rmc.has(s) ? rmc.get(s).getAsString() : s;
                            if (ats.isEmpty()) add(jar, mn, kind, t, r, constant != null ? "CONSTANT" : (kind.equals("WrapMethod") ? "METHOD" : "?"), null, null, true);
                            for (Object ao : ats) {
                                Map<String, Object> at = annMap((AnnotationNode) ao);
                                String av = (String) at.get("value");
                                String atg = (String) at.get("target");
                                String atr = atg == null ? null : (rmc.has(atg) ? rmc.get(atg).getAsString() : atg);
                                String extra = "";
                                if (at.get("ordinal") != null) extra += "ordinal=" + at.get("ordinal") + " ";
                                if (at.get("shift") != null) extra += "shift=" + ((String[]) at.get("shift"))[1] + " ";
                                if (am.get("cancellable") != null) extra += "cancellable ";
                                if (am.get("require") != null) extra += "require=" + am.get("require") + " ";
                                add(jar, mn, kind, t, r, av, atr, extra.trim(), true);
                            }
                        }
                    }
                }
                for (FieldNode f : mc.node.fields) for (AnnotationNode a : allAnn(f.visibleAnnotations, f.invisibleAnnotations)) {
                    if (!"Shadow".equals(ANN.get(a.desc))) continue;
                    for (String t : targets) add(jar, mn, "ShadowField", t, f.name + ":" + f.desc, null, null, null, true);
                }
            }
        }
    }
    static String guessAccessor(MethodNode m, String kind) {
        String n = m.name;
        for (String p : new String[]{"get", "set", "is", "call", "invoke", "new", "create"}) if (n.startsWith(p) && n.length() > p.length()) { n = Character.toLowerCase(n.charAt(p.length())) + n.substring(p.length() + 1); break; }
        return n;
    }
    static List<AnnotationNode> inv(ClassNode c) { return allAnn(c.visibleAnnotations, c.invisibleAnnotations); }
    static List<AnnotationNode> allAnn(List<AnnotationNode> a, List<AnnotationNode> b) { List<AnnotationNode> l = new ArrayList<>(); if (a != null) l.addAll(a); if (b != null) l.addAll(b); return l; }

    static void add(String jar, String mixin, String kind, String targetClass, String method, String at, String atTarget, String extra, boolean addRefs) {
        Inj i = new Inj(); i.handler = curHandler; i.jar = jar; i.mixin = mixin; i.kind = kind; i.targetClass = targetClass; i.method = method; i.at = at; i.atTarget = atTarget; i.extra = extra;
        injs.add(i);
        if (!addRefs) return;
        curJar = jar;
        // target member must exist in the facade
        String[] sel = parseSel(targetClass, method);
        if (sel != null && isGame(sel[0])) {
            if (sel[2] != null) refMember(sel[0], sel[1], sel[2], !sel[3].equals("f"));
            else { for (MethodNode mn : vIdx.get(sel[0]).methods) if (mn.name.equals(sel[1])) refMember(sel[0], mn.name, mn.desc, true);
                   for (FieldNode fn : vIdx.get(sel[0]).fields) if (fn.name.equals(sel[1])) refMember(sel[0], fn.name, fn.desc, false); }
            if (sel[2] == null && kind.equals("ShadowField")) {}
        }
        if (atTarget != null) {
            String[] s2 = parseSel(null, atTarget);
            if (s2 != null && s2[0] != null && isGame(s2[0]) && s2[2] != null) refMember(s2[0], s2[1], s2[2], !s2[3].equals("f"));
        }
        curJar = null;
    }
    /** -> {owner, name, desc|null, "m"|"f"} */
    public static String[] parseSel(String defOwner, String s) {
        if (s == null) return null;
        String owner = defOwner;
        if (s.startsWith("L")) { int j = s.indexOf(';'); owner = s.substring(1, j); s = s.substring(j + 1); }
        if (s.contains(":")) { int j = s.indexOf(':'); return new String[]{owner, s.substring(0, j), s.substring(j + 1), "f"}; }
        int p = s.indexOf('(');
        if (p >= 0) return new String[]{owner, s.substring(0, p), s.substring(p), "m"};
        return new String[]{owner, s, null, "m"};
    }

    // ---------- classification ----------
    public enum Kind { PURE, HANDLE, RENDER }
    public static Kind classify(String inter) {
        String n = nc(inter);
        String top = n.contains("$") ? n.substring(0, n.indexOf('$')) : n;
        for (String h : HANDLE_FORCE) if (top.equals(h)) return Kind.HANDLE;
        for (String r : RENDER_PREFIX) if (top.startsWith(r)) { for (String p : PURE_EXACT) if (top.equals(p)) return Kind.PURE; return Kind.RENDER; }
        for (String p : PURE_EXACT) if (top.equals(p)) return Kind.PURE;
        for (String p : PURE_PREFIX) if (top.startsWith(p)) { for (String h : HANDLE_EXACT) if (top.equals(h)) return Kind.HANDLE; return Kind.PURE; }
        return Kind.HANDLE;
    }
    static final String[] RENDER_PREFIX = {
        "com/mojang/blaze3d/", "net/minecraft/client/renderer/", "net/minecraft/client/gui/GuiGraphics", "net/minecraft/client/gui/Font",
        "net/minecraft/client/gui/font/", "net/minecraft/client/gui/render/", "net/minecraft/client/model/", "net/minecraft/client/resources/model/",
        "net/minecraft/client/gui/navigation/ScreenRectangle", "net/minecraft/client/gui/components/toasts/",
    };
    static final String[] PURE_EXACT = {
        "com/mojang/blaze3d/vertex/PoseStack", "net/minecraft/ChatFormatting", "net/minecraft/core/BlockPos", "net/minecraft/core/Vec3i",
        "net/minecraft/core/Direction", "net/minecraft/core/Direction8", "net/minecraft/core/SectionPos", "net/minecraft/core/Position", "net/minecraft/core/AxisCycle",
        "net/minecraft/core/FrontAndTop", "net/minecraft/core/GlobalPos", "net/minecraft/core/NonNullList", "net/minecraft/core/Cursor3D", "net/minecraft/core/Rotations",
        "net/minecraft/core/BlockBox", "net/minecraft/core/UUIDUtil", "net/minecraft/resources/ResourceLocation", "net/minecraft/resources/ResourceKey",
        "net/minecraft/world/level/ChunkPos", "net/minecraft/world/level/levelgen/structure/BoundingBox", "net/minecraft/ResourceLocationException",
        "net/minecraft/client/gui/navigation/ScreenRectangle", "net/minecraft/client/gui/navigation/ScreenPosition", "net/minecraft/client/gui/navigation/ScreenAxis",
        "net/minecraft/client/gui/navigation/ScreenDirection", "net/minecraft/world/InteractionHand", "net/minecraft/world/inventory/ClickType",
        "net/minecraft/world/InteractionResult", "net/minecraft/world/entity/EquipmentSlot", "net/minecraft/world/level/block/Rotation", "net/minecraft/world/level/block/Mirror",
        "net/minecraft/world/Difficulty", "net/minecraft/world/level/GameType", "net/minecraft/core/registries/Registries", "net/minecraft/client/gui/LayeredDraw", "net/minecraft/util/StringRepresentable",
        "net/minecraft/network/protocol/common/ClientboundCustomPayloadPacket", "net/minecraft/network/protocol/common/ServerboundCustomPayloadPacket",
    };
    static final String[] PURE_PREFIX = {
        "net/minecraft/util/Mth", "net/minecraft/util/ARGB", "net/minecraft/util/CommonColors", "net/minecraft/util/StringUtil", "net/minecraft/util/FormattedCharSequence",
        "net/minecraft/util/FormattedCharSink", "net/minecraft/util/StringDecomposer", "net/minecraft/util/ExtraCodecs", "net/minecraft/util/Unit",
        "net/minecraft/util/RandomSource", "net/minecraft/util/SingleKeyCache", "net/minecraft/util/Crypt", "net/minecraft/util/GsonHelper",
        "net/minecraft/util/LowerCaseEnumTypeAdapterFactory", "net/minecraft/util/InclusiveRange", "net/minecraft/util/KeyDispatchDataCodec", "net/minecraft/util/ByIdMap",
        "net/minecraft/util/StringRepresentable", "net/minecraft/util/Tuple", "net/minecraft/util/CubicSpline", "net/minecraft/util/ColorRGBA",
        "net/minecraft/nbt/", "net/minecraft/util/profiling/Profiler", "net/minecraft/util/profiling/ProfilerFiller", "net/minecraft/util/profiling/InactiveProfiler", "net/minecraft/util/profiling/Zone", "net/minecraft/util/profiling/metrics/", "net/minecraft/util/thread/BlockableEventLoop", "net/minecraft/util/thread/ReentrantBlockableEventLoop", "net/minecraft/world/level/levelgen/RandomSupport", "net/minecraft/network/chat/", "net/minecraft/network/codec/", "net/minecraft/network/protocol/common/custom/", "net/minecraft/network/FriendlyByteBuf", "net/minecraft/network/VarInt", "net/minecraft/network/VarLong", "net/minecraft/network/Utf8String", "net/minecraft/network/RegistryFriendlyByteBuf", "net/minecraft/world/phys/", "com/mojang/math/", "net/minecraft/locale/",
        "net/minecraft/util/parsing/packrat/",
    };
    static final String[] HANDLE_EXACT = {};
    /** render-side descriptor/value classes: counted as RENDER-family but copied unchanged (no GPU work inside). */
    static final String[] RENDER_VALUE = {
        "com/mojang/blaze3d/pipeline/RenderPipeline", "com/mojang/blaze3d/pipeline/BlendFunction", "com/mojang/blaze3d/platform/DepthTestFunction",
        "com/mojang/blaze3d/platform/DestFactor", "com/mojang/blaze3d/platform/SourceFactor", "com/mojang/blaze3d/platform/PolygonMode", "com/mojang/blaze3d/platform/LogicOp",
        "com/mojang/blaze3d/shaders/ShaderType", "com/mojang/blaze3d/shaders/UniformType", "com/mojang/blaze3d/shaders/FogShape", "com/mojang/blaze3d/vertex/VertexFormat", "com/mojang/blaze3d/vertex/VertexFormatElement",
        "com/mojang/blaze3d/vertex/DefaultVertexFormat", "com/mojang/blaze3d/buffers/BufferType", "com/mojang/blaze3d/buffers/BufferUsage", "com/mojang/blaze3d/textures/TextureFormat",
        "com/mojang/blaze3d/textures/FilterMode", "com/mojang/blaze3d/textures/AddressMode", "com/mojang/blaze3d/vertex/VertexSorting", "com/mojang/blaze3d/shaders/ShaderSource",
        "com/mojang/blaze3d/vertex/BufferBuilder", "com/mojang/blaze3d/vertex/ByteBufferBuilder", "com/mojang/blaze3d/vertex/MeshData", "com/mojang/blaze3d/vertex/VertexConsumer", "com/mojang/blaze3d/vertex/Tesselator",
        "com/mojang/blaze3d/buffers/GpuBuffer", "com/mojang/blaze3d/textures/GpuTexture", "net/minecraft/client/renderer/RenderPipelines", "net/minecraft/client/renderer/ShaderDefines", "com/mojang/blaze3d/pipeline/BlendFunction", "com/mojang/blaze3d/systems/ScissorState", "com/mojang/blaze3d/platform/InputConstants",
    };
    static final String[] HANDLE_FORCE = {"com/mojang/blaze3d/platform/Window"};
    /** copy unchanged? (PURE, or a render value class, or an enum outside RENDER) */
    public static boolean copied(String inter) {
        String n = nc(inter); String top = n.contains("$") ? n.substring(0, n.indexOf('$')) : n;
        for (String r : RENDER_VALUE) if (top.equals(r) || n.equals(r) || (r.endsWith("/") && n.startsWith(r))) return true;
        Kind k = classify(inter);
        if (k == Kind.PURE) return true;
        ClassNode cn = vIdx.get(inter);
        return k == Kind.HANDLE && cn != null && (cn.access & Opcodes.ACC_ENUM) != 0 && COPY_ENUMS;
    }
    public static boolean COPY_ENUMS = true;

    public static String lbl(String j) { if (j.contains("!")) j = j.substring(j.indexOf("!") + 1); return j.replaceAll("-fabric-1.21.5.*|-\\d+\\.\\d+\\.\\d+\\+.*|\\.jar$", ""); }
    // ---------- main ----------
    public static void main(String[] a) throws Exception {
        String spike = a[0];
        loadVanilla(spike + "/game/client-intermediary.jar");
        loadTiny(spike + "/tools/inter2named.tiny");
        for (int i = 1; i < a.length; i++) loadModJar(Path.of(a[i]).getFileName().toString(), Files.readAllBytes(Path.of(a[i])));
        for (ModClass mc : modClasses.values()) scanClass(mc.jar, mc.bytes);
        scanMixins();
        writeReports(spike + "/out");
    }

    public static void writeReports(String outDir) throws IOException {
        Files.createDirectories(Path.of(outDir));
        try (PrintWriter w = new PrintWriter(outDir + "/refs.txt", "UTF-8")) {
            Map<Kind, int[]> cnt = new EnumMap<>(Kind.class);
            for (var e : refs.entrySet()) {
                Kind k = classify(e.getKey());
                cnt.computeIfAbsent(k, x -> new int[2]); cnt.get(k)[0]++; cnt.get(k)[1] += e.getValue().size();
                w.println(k + " " + nc(e.getKey()) + " (" + e.getKey() + ") by " + refBy.getOrDefault(e.getKey(), Set.of()));
                for (String m : e.getValue()) { String[] p = m.split(" "); w.println("    " + p[0] + " " + nm(p[1]) + " " + ndesc(p[2]) + "   [" + p[1] + "]"); }
            }
            w.println("TOTAL " + cnt.entrySet().stream().map(x -> x.getKey() + "=" + x.getValue()[0] + " classes/" + x.getValue()[1] + " members").toList());
            System.out.println("refs: " + refs.size() + " classes; " + cnt.entrySet().stream().map(x -> x.getKey() + "=" + x.getValue()[0] + "/" + x.getValue()[1]).toList());
        }
        try (PrintWriter w = new PrintWriter(outDir + "/mixins.txt", "UTF-8")) {
            for (Inj i : injs) {
                String[] s = parseSel(i.targetClass, i.method);
                String meth = s == null ? i.method : nm(s[1]) + (s[2] == null ? "" : ndesc(s[2]));
                String atT = null;
                if (i.atTarget != null) { String[] s2 = parseSel(null, i.atTarget); atT = s2 == null ? i.atTarget : (s2[0] == null ? "" : nc(s2[0]).replaceAll(".*/", "") + ".") + nm(s2[1]) + (s2[2] == null ? "" : ndesc(s2[2])); }
                w.println(lbl(i.jar) + "\t" + i.mixin.replaceAll(".*/mixin/|.*/fabric/mixin/", "") + "\t" + i.kind + "\t" + nc(i.targetClass) + "\t" + meth + "\t" + (i.at == null ? "" : i.at) + "\t" + (atT == null ? "" : atT) + "\t" + (i.extra == null ? "" : i.extra));
            }
        }
        System.out.println("mixin entries: " + injs.size() + ", targets: " + mixinTargets.size());
    }
}
