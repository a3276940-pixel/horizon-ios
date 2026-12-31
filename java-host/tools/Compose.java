import java.nio.file.*;
import java.util.*;

/**
 * intermediary -> named tiny v2 from Fabric's official->intermediary tiny v1 and Mojang's ProGuard client.txt
 * (named -> official). usage: Compose <intermediary mappings.tiny> <client.txt> <out.tiny>
 */
public class Compose {
    static Map<String, String> n2o = new HashMap<>(), o2n = new HashMap<>(), o2i = new HashMap<>();
    static Map<String, String> pgMember = new HashMap<>(); // officialOwner + " " + officialName + " " + officialDesc(or "" for fields) -> named name

    public static void main(String[] a) throws Exception {
        List<String> pg = Files.readAllLines(Path.of(a[1]));
        for (String l : pg) {
            if (l.startsWith("#") || l.startsWith(" ") || l.isBlank()) continue;
            String[] p = l.substring(0, l.length() - 1).split(" -> ");
            String named = p[0].replace('.', '/'), obf = p[1].replace('.', '/');
            n2o.put(named, obf); o2n.put(obf, named);
        }
        String owner = null;
        for (String l : pg) {
            if (l.startsWith("#") || l.isBlank()) continue;
            if (!l.startsWith(" ")) { owner = l.substring(0, l.length() - 1).split(" -> ")[1].replace('.', '/'); continue; }
            String s = l.trim();
            if (s.startsWith("#")) continue;
            String[] p = s.split(" -> ");
            String left = p[0], obfName = p[1];
            left = left.replaceFirst("^\\d+:\\d+:", "");
            int sp = left.indexOf(' ');
            String type = left.substring(0, sp), rest = left.substring(sp + 1);
            int par = rest.indexOf('(');
            if (par >= 0) {
                String name = rest.substring(0, par);
                String args = rest.substring(par + 1, rest.indexOf(')'));
                StringBuilder d = new StringBuilder("(");
                if (!args.isEmpty()) for (String t : args.split(",")) d.append(desc(t));
                d.append(')').append(desc(type));
                pgMember.put(owner + " " + obfName + " " + d, name);
            } else {
                pgMember.put(owner + " " + obfName + " " + desc(type), rest);
            }
        }
        List<String> im = Files.readAllLines(Path.of(a[0]));
        for (String l : im) { String[] p = l.split("\t"); if (p[0].equals("CLASS")) o2i.put(p[1], p[2]); }
        Map<String, List<String>> members = new TreeMap<>();
        int hit = 0, miss = 0;
        for (String l : im) {
            String[] p = l.split("\t");
            if (!(p[0].equals("FIELD") || p[0].equals("METHOD"))) continue;
            String o = p[1], d = p[2], on = p[3], in = p[4];
            String named = pgMember.get(o + " " + on + " " + d);
            if (named == null) { miss++; continue; }
            hit++;
            members.computeIfAbsent(o, k -> new ArrayList<>()).add("\t" + (p[0].equals("FIELD") ? "f" : "m") + "\t" + remapDesc(d) + "\t" + in + "\t" + named);
        }
        StringBuilder out = new StringBuilder("tiny\t2\t0\tintermediary\tnamed\n");
        Set<String> classes = new TreeSet<>(o2i.keySet());
        classes.addAll(members.keySet());
        for (String o : classes) {
            String inter = o2i.getOrDefault(o, o), named = o2n.getOrDefault(o, o);
            out.append("c\t").append(inter).append('\t').append(named).append('\n');
            for (String m : members.getOrDefault(o, List.of())) out.append(m).append('\n');
        }
        Files.writeString(Path.of(a[2]), out);
        System.out.println("classes " + classes.size() + ", members mapped " + hit + ", unmatched " + miss);
    }
    static String desc(String t) {
        int dims = 0;
        while (t.endsWith("[]")) { dims++; t = t.substring(0, t.length() - 2); }
        String b = switch (t) {
            case "void" -> "V"; case "boolean" -> "Z"; case "byte" -> "B"; case "char" -> "C"; case "short" -> "S";
            case "int" -> "I"; case "long" -> "J"; case "float" -> "F"; case "double" -> "D";
            default -> { String c = t.replace('.', '/'); yield "L" + n2o.getOrDefault(c, c) + ";"; }
        };
        return "[".repeat(dims) + b;
    }
    static String remapDesc(String d) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < d.length(); i++) {
            char c = d.charAt(i);
            if (c == 'L') { int j = d.indexOf(';', i); String cl = d.substring(i + 1, j); sb.append('L').append(o2i.getOrDefault(cl, cl)).append(';'); i = j; }
            else sb.append(c);
        }
        return sb.toString();
    }
}
