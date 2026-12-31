// Renames an obfuscated Minecraft jar (1.21.5 and older) to Mojang's names with the
// ProGuard mappings Mojang publishes beside it (client.txt / server.txt), so Horizon's
// exporters and oracles compile and run against it as they do against 26.x's
// unobfuscated jars.
//
//   java -cp asm.jar:asm-commons.jar:asm-tree.jar:. Remap <in.jar> <mappings.txt> <out.jar>
//
// Members are looked up through the jar's own class hierarchy, so a call through a
// subclass (`b.a()` where `a()` is declared in `b`'s superclass) gets the declaring
// class's name, as the compiler resolved it.

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.zip.*;
import org.objectweb.asm.*;
import org.objectweb.asm.commons.*;

public final class Remap {
    // Obfuscated internal name -> named internal name.
    static final Map<String, String> classes = new HashMap<>();
    // obfOwner + "." + obfName + obfDesc -> named
    static final Map<String, String> methods = new HashMap<>();
    // obfOwner + "." + obfName -> named
    static final Map<String, String> fields = new HashMap<>();
    // Obfuscated internal name -> [super, interfaces...], for classes in the jar.
    static final Map<String, String[]> parents = new HashMap<>();

    static String internal(String dotted) {
        return dotted.replace('.', '/');
    }

    static String descOf(String type) {
        int dims = 0;
        while (type.endsWith("[]")) {
            dims++;
            type = type.substring(0, type.length() - 2);
        }
        String d = switch (type) {
            case "void" -> "V";
            case "boolean" -> "Z";
            case "byte" -> "B";
            case "char" -> "C";
            case "short" -> "S";
            case "int" -> "I";
            case "long" -> "J";
            case "float" -> "F";
            case "double" -> "D";
            default -> "L" + internal(type) + ";";
        };
        return "[".repeat(dims) + d;
    }

    record Member(String owner, String named, String obf, String ret, String args, boolean method) {}

    static void readMappings(Path file) throws IOException {
        List<Member> members = new ArrayList<>();
        Map<String, String> namedToObf = new HashMap<>();
        String owner = null;
        for (String line : Files.readAllLines(file, StandardCharsets.UTF_8)) {
            if (line.startsWith("#") || line.isBlank()) continue;
            if (!line.startsWith(" ")) {
                // net.minecraft.Foo -> abc:
                int arrow = line.indexOf(" -> ");
                String named = internal(line.substring(0, arrow));
                String obf = internal(line.substring(arrow + 4, line.length() - 1));
                classes.put(obf, named);
                namedToObf.put(named, obf);
                owner = obf;
                continue;
            }
            String s = line.trim();
            int arrow = s.indexOf(" -> ");
            String obf = s.substring(arrow + 4);
            String left = s.substring(0, arrow);
            // Line numbers "12:34:" before method signatures.
            while (!left.isEmpty() && Character.isDigit(left.charAt(0))) {
                left = left.substring(left.indexOf(':') + 1);
            }
            int space = left.indexOf(' ');
            String type = left.substring(0, space);
            String rest = left.substring(space + 1);
            int paren = rest.indexOf('(');
            if (paren < 0) {
                members.add(new Member(owner, rest, obf, type, null, false));
            } else {
                String name = rest.substring(0, paren);
                String args = rest.substring(paren + 1, rest.indexOf(')'));
                // "12:34:" may also follow the arguments (inlined ranges).
                members.add(new Member(owner, name, obf, type, args, true));
            }
        }
        for (Member m : members) {
            if (!m.method) {
                fields.put(m.owner + "." + m.obf, m.named);
                continue;
            }
            if (m.named.equals("<init>") || m.named.equals("<clinit>")) continue;
            StringBuilder d = new StringBuilder("(");
            if (!m.args.isEmpty()) {
                for (String a : m.args.split(",")) d.append(obfDesc(descOf(a), namedToObf));
            }
            d.append(')').append(obfDesc(descOf(m.ret), namedToObf));
            methods.put(m.owner + "." + m.obf + d, m.named);
        }
    }

    // A descriptor in named classes -> the same in obfuscated classes.
    static String obfDesc(String desc, Map<String, String> namedToObf) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < desc.length(); i++) {
            char c = desc.charAt(i);
            out.append(c);
            if (c == 'L') {
                int end = desc.indexOf(';', i);
                String cls = desc.substring(i + 1, end);
                out.append(namedToObf.getOrDefault(cls, cls)).append(';');
                i = end;
            }
        }
        return out.toString();
    }

    static String findMethod(String owner, String name, String desc, Set<String> seen) {
        if (owner == null || !seen.add(owner)) return null;
        String hit = methods.get(owner + "." + name + desc);
        if (hit != null) return hit;
        String[] ps = parents.get(owner);
        if (ps == null) return null;
        for (String p : ps) {
            hit = findMethod(p, name, desc, seen);
            if (hit != null) return hit;
        }
        return null;
    }

    static String findField(String owner, String name, Set<String> seen) {
        if (owner == null || !seen.add(owner)) return null;
        String hit = fields.get(owner + "." + name);
        if (hit != null) return hit;
        String[] ps = parents.get(owner);
        if (ps == null) return null;
        for (String p : ps) {
            hit = findField(p, name, seen);
            if (hit != null) return hit;
        }
        return null;
    }

    static final Remapper REMAPPER = new Remapper() {
        @Override
        public String map(String internalName) {
            return classes.getOrDefault(internalName, internalName);
        }

        @Override
        public String mapMethodName(String owner, String name, String descriptor) {
            if (name.startsWith("<")) return name;
            String hit = findMethod(owner, name, descriptor, new HashSet<>());
            return hit != null ? hit : name;
        }

        @Override
        public String mapInvokeDynamicMethodName(String name, String descriptor) {
            return name;
        }

        @Override
        public String mapFieldName(String owner, String name, String descriptor) {
            String hit = findField(owner, name, new HashSet<>());
            return hit != null ? hit : name;
        }

        @Override
        public String mapRecordComponentName(String owner, String name, String descriptor) {
            return mapFieldName(owner, name, descriptor);
        }
    };

    // Lambdas and method references: the implemented interface method is named by
    // the indy's bootstrap arguments, which ASM maps through mapMethodName on the
    // interface; the indy name itself is the functional interface's method.
    static final class IndyFix extends ClassVisitor {
        IndyFix(ClassVisitor cv) {
            super(Opcodes.ASM9, cv);
        }

        @Override
        public MethodVisitor visitMethod(int access, String name, String desc, String sig, String[] exc) {
            MethodVisitor mv = super.visitMethod(access, name, desc, sig, exc);
            return new MethodVisitor(Opcodes.ASM9, mv) {
                @Override
                public void visitInvokeDynamicInsn(String n, String d, Handle bsm, Object... args) {
                    if (bsm.getOwner().equals("java/lang/invoke/LambdaMetafactory") && args.length >= 1
                            && args[0] instanceof Type samType) {
                        // d's return type is the (already renamed) functional interface.
                        String iface = Type.getReturnType(d).getInternalName();
                        String obfIface = obf(iface);
                        String named = findMethod(obfIface, n, obfDescFromNamed(samType.getDescriptor()), new HashSet<>());
                        if (named != null) n = named;
                    }
                    super.visitInvokeDynamicInsn(n, d, bsm, args);
                }
            };
        }
    }

    static Map<String, String> reverse;

    static String obf(String named) {
        return reverse.getOrDefault(named, named);
    }

    static String obfDescFromNamed(String desc) {
        return obfDesc(desc, reverse);
    }

    public static void main(String[] args) throws Exception {
        Path in = Path.of(args[0]), map = Path.of(args[1]), out = Path.of(args[2]);
        readMappings(map);
        reverse = new HashMap<>();
        classes.forEach((o, n) -> reverse.put(n, o));
        Map<String, byte[]> entries = new LinkedHashMap<>();
        try (ZipInputStream z = new ZipInputStream(new BufferedInputStream(Files.newInputStream(in)))) {
            for (ZipEntry e; (e = z.getNextEntry()) != null; ) {
                if (e.isDirectory()) continue;
                entries.put(e.getName(), z.readAllBytes());
            }
        }
        for (var e : entries.entrySet()) {
            if (!e.getKey().endsWith(".class")) continue;
            ClassReader r = new ClassReader(e.getValue());
            String[] ifs = r.getInterfaces();
            String[] ps = new String[ifs.length + 1];
            ps[0] = r.getSuperName();
            System.arraycopy(ifs, 0, ps, 1, ifs.length);
            parents.put(r.getClassName(), ps);
        }
        Path tmp = out.resolveSibling(out.getFileName() + ".part");
        int n = 0;
        try (ZipOutputStream z = new ZipOutputStream(new BufferedOutputStream(Files.newOutputStream(tmp)))) {
            for (var e : entries.entrySet()) {
                String name = e.getKey();
                // The jar's signature no longer matches renamed classes.
                if (name.startsWith("META-INF/") && (name.endsWith(".SF") || name.endsWith(".RSA") || name.endsWith(".DSA"))) {
                    continue;
                }
                byte[] data = e.getValue();
                if (name.endsWith(".class")) {
                    ClassReader r = new ClassReader(data);
                    ClassWriter w = new ClassWriter(0);
                    r.accept(new ClassRemapper(new IndyFix(w), REMAPPER), 0);
                    data = w.toByteArray();
                    name = REMAPPER.map(r.getClassName()) + ".class";
                    n++;
                } else if (name.equals("META-INF/MANIFEST.MF")) {
                    // Keep Main-Class and the like, drop the per-entry digests.
                    String text = new String(data, StandardCharsets.UTF_8);
                    int cut = text.indexOf("\r\n\r\n");
                    if (cut < 0) cut = text.indexOf("\n\n");
                    if (cut >= 0) text = text.substring(0, cut) + "\r\n\r\n";
                    data = text.getBytes(StandardCharsets.UTF_8);
                }
                z.putNextEntry(new ZipEntry(name));
                z.write(data);
                z.closeEntry();
            }
        }
        Files.move(tmp, out, StandardCopyOption.REPLACE_EXISTING);
        System.out.println("remapped " + n + " classes (" + classes.size() + " mapped) into " + out);
    }
}
