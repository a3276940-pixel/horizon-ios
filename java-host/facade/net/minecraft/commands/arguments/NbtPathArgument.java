package net.minecraft.commands.arguments;

import com.mojang.brigadier.StringReader;
import com.mojang.brigadier.arguments.ArgumentType;
import com.mojang.brigadier.context.CommandContext;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.brigadier.exceptions.DynamicCommandExceptionType;
import com.mojang.brigadier.exceptions.SimpleCommandExceptionType;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Objects;
import java.util.function.Consumer;
import java.util.function.Supplier;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.nbt.ByteArrayTag;
import net.minecraft.nbt.ByteTag;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.DoubleTag;
import net.minecraft.nbt.FloatTag;
import net.minecraft.nbt.IntArrayTag;
import net.minecraft.nbt.IntTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.LongArrayTag;
import net.minecraft.nbt.LongTag;
import net.minecraft.nbt.NbtUtils;
import net.minecraft.nbt.ShortTag;
import net.minecraft.nbt.Tag;
import net.minecraft.nbt.TagParser;
import net.minecraft.network.chat.Component;

/**
 * FACADE NbtPathArgument: vanilla's NBT path command argument, ported from the Rust
 * nbt_path module: child keys (quoted and unquoted), {snbt} root/child/element filters,
 * [], [n] (negative indexes), and get/countMatching/getOrCreate/set/insert/remove.
 */
public class NbtPathArgument implements ArgumentType<NbtPathArgument.NbtPath> {
    private static final Collection<String> EXAMPLES = List.of("foo", "foo.bar", "foo[0]", "[0]", "[]", "{foo=bar}");

    public static final SimpleCommandExceptionType ERROR_INVALID_NODE =
        new SimpleCommandExceptionType(Component.translatable("arguments.nbtpath.node.invalid"));
    public static final SimpleCommandExceptionType ERROR_DATA_TOO_DEEP =
        new SimpleCommandExceptionType(Component.translatable("arguments.nbtpath.too_deep"));
    public static final DynamicCommandExceptionType ERROR_NOTHING_FOUND =
        new DynamicCommandExceptionType(o -> Component.translatable("arguments.nbtpath.nothing_found", o));
    public static final DynamicCommandExceptionType ERROR_EXPECTED_LIST =
        new DynamicCommandExceptionType(o -> Component.translatable("commands.data.modify.expected_list", o));
    public static final DynamicCommandExceptionType ERROR_INVALID_INDEX =
        new DynamicCommandExceptionType(o -> Component.translatable("commands.data.modify.invalid_index", o));

    private static final char INDEX_MATCH_START = '[';
    private static final char INDEX_MATCH_END = ']';
    private static final char KEY_MATCH_START = '{';
    private static final char KEY_MATCH_END = '}';
    private static final char QUOTED_KEY_START = '"';
    private static final char SINGLE_QUOTED_KEY_START = '\'';

    public NbtPathArgument() {
    }

    public static NbtPathArgument nbtPath() {
        return new NbtPathArgument();
    }

    public static NbtPath getPath(CommandContext<CommandSourceStack> context, String name) {
        return context.getArgument(name, NbtPath.class);
    }

    @Override
    public NbtPath parse(StringReader reader) throws CommandSyntaxException {
        int start = reader.getCursor();
        List<PathNode> nodes = new ArrayList<>();
        List<Integer> ends = new ArrayList<>();
        boolean first = true;
        while (reader.canRead() && reader.peek() != ' ') {
            PathNode node = this.parseNode(reader, first);
            nodes.add(node);
            ends.add(reader.getCursor() - start);
            first = false;
            if (reader.canRead()) {
                char c = reader.peek();
                if (c != ' ' && c != INDEX_MATCH_START && c != KEY_MATCH_START) {
                    if (c != '.') throw ERROR_INVALID_NODE.createWithContext(reader);
                    reader.skip();
                }
            }
        }
        String original = reader.getString().substring(start, reader.getCursor());
        int[] endArray = new int[ends.size()];
        for (int i = 0; i < endArray.length; i++) endArray[i] = ends.get(i);
        return new NbtPath(original, nodes, endArray, false);
    }

    private PathNode parseNode(StringReader reader, boolean first) throws CommandSyntaxException {
        if (!reader.canRead()) throw ERROR_INVALID_NODE.createWithContext(reader);
        char c = reader.peek();
        if (c == QUOTED_KEY_START || c == SINGLE_QUOTED_KEY_START) {
            String name = readQuoted(reader);
            return this.readObjectNode(reader, name);
        }
        if (c == INDEX_MATCH_START) {
            reader.skip();
            if (reader.canRead() && reader.peek() == KEY_MATCH_START) {
                CompoundTag pattern = this.parseCompound(reader);
                expect(reader, INDEX_MATCH_END);
                return new HMatchElement(pattern);
            }
            if (reader.canRead() && reader.peek() == INDEX_MATCH_END) {
                reader.skip();
                return new HAllElements();
            }
            int index = readInt(reader);
            expect(reader, INDEX_MATCH_END);
            return new HIndexed(index);
        }
        if (c == KEY_MATCH_START) {
            if (!first) throw ERROR_INVALID_NODE.createWithContext(reader);
            CompoundTag pattern = this.parseCompound(reader);
            return new HMatchRoot(pattern);
        }
        String name = readUnquotedName(reader);
        if (name.isEmpty()) throw ERROR_INVALID_NODE.createWithContext(reader);
        return this.readObjectNode(reader, name);
    }

    private PathNode readObjectNode(StringReader reader, String name) throws CommandSyntaxException {
        if (name.isEmpty()) throw ERROR_INVALID_NODE.createWithContext(reader);
        if (reader.canRead() && reader.peek() == KEY_MATCH_START) {
            CompoundTag pattern = this.parseCompound(reader);
            return new HMatchChild(name, pattern);
        }
        return new HChild(name);
    }

    private static String readUnquotedName(StringReader reader) {
        int start = reader.getCursor();
        while (reader.canRead() && isAllowedInUnquotedName(reader.peek())) reader.skip();
        return reader.getString().substring(start, reader.getCursor());
    }

    private static boolean isAllowedInUnquotedName(char c) {
        return c != ' ' && c != '"' && c != '\'' && c != '[' && c != ']' && c != '.' && c != '{' && c != '}';
    }

    private static String readQuoted(StringReader reader) throws CommandSyntaxException {
        char quote = reader.read();
        StringBuilder out = new StringBuilder();
        boolean escaped = false;
        while (reader.canRead()) {
            char c = reader.read();
            if (escaped) {
                out.append(c);
                escaped = false;
            } else if (c == '\\') {
                escaped = true;
            } else if (c == quote) {
                return out.toString();
            } else {
                out.append(c);
            }
        }
        throw ERROR_INVALID_NODE.createWithContext(reader);
    }

    private static int readInt(StringReader reader) throws CommandSyntaxException {
        int start = reader.getCursor();
        if (reader.canRead() && reader.peek() == '-') reader.skip();
        while (reader.canRead() && reader.peek() >= '0' && reader.peek() <= '9') reader.skip();
        String text = reader.getString().substring(start, reader.getCursor());
        try {
            return Integer.parseInt(text);
        } catch (NumberFormatException e) {
            throw ERROR_INVALID_NODE.createWithContext(reader);
        }
    }

    private static void expect(StringReader reader, char expected) throws CommandSyntaxException {
        if (!reader.canRead() || reader.peek() != expected) throw ERROR_INVALID_NODE.createWithContext(reader);
        reader.skip();
    }

    private CompoundTag parseCompound(StringReader reader) throws CommandSyntaxException {
        int start = reader.getCursor();
        int depth = 0;
        char quote = 0;
        boolean escaped = false;
        while (reader.canRead()) {
            char c = reader.read();
            if (quote != 0) {
                if (escaped) {
                    escaped = false;
                } else if (c == '\\') {
                    escaped = true;
                } else if (c == quote) {
                    quote = 0;
                }
            } else if (c == '"' || c == '\'') {
                quote = c;
            } else if (c == '{' || c == '[') {
                depth++;
            } else if (c == '}' || c == ']') {
                depth--;
                if (depth == 0) {
                    String snbt = reader.getString().substring(start, reader.getCursor());
                    try {
                        return TagParser.parseCompoundFully(snbt);
                    } catch (CommandSyntaxException e) {
                        throw ERROR_INVALID_NODE.createWithContext(reader);
                    }
                }
            }
        }
        throw ERROR_INVALID_NODE.createWithContext(reader);
    }

    @Override
    public Collection<String> getExamples() {
        return EXAMPLES;
    }

    // ---------------------------------------------------------------- path nodes

    public interface PathNode {
    }

    public static final class HChild implements PathNode {
        public final String name;
        public HChild(String name) { this.name = name; }
    }

    public static final class HMatchChild implements PathNode {
        public final String name;
        public final CompoundTag pattern;
        public HMatchChild(String name, CompoundTag pattern) { this.name = name; this.pattern = pattern; }
    }

    public static final class HAllElements implements PathNode {
    }

    public static final class HIndexed implements PathNode {
        public final int index;
        public HIndexed(int index) { this.index = index; }
    }

    public static final class HMatchElement implements PathNode {
        public final CompoundTag pattern;
        public HMatchElement(CompoundTag pattern) { this.pattern = pattern; }
    }

    public static final class HMatchRoot implements PathNode {
        public final CompoundTag pattern;
        public HMatchRoot(CompoundTag pattern) { this.pattern = pattern; }
    }

    // ---------------------------------------------------------------- slots for mutation

    public interface Slot {
        Tag get();
        void set(Tag tag);
    }

    public static final class RootSlot implements Slot {
        public Tag value;
        public RootSlot(Tag value) { this.value = value; }
        @Override public Tag get() { return this.value; }
        @Override public void set(Tag tag) { this.value = tag; }
    }

    public static final class CompoundSlot implements Slot {
        public final CompoundTag compound;
        public final String key;
        public CompoundSlot(CompoundTag compound, String key) { this.compound = compound; this.key = key; }
        @Override public Tag get() { return this.compound.get(this.key); }
        @Override public void set(Tag tag) { this.compound.put(this.key, tag); }
    }

    public static final class ListSlot implements Slot {
        public final ListTag list;
        public final int index;
        public ListSlot(ListTag list, int index) { this.list = list; this.index = index; }
        @Override public Tag get() { return this.index < this.list.size() ? this.list.get(this.index) : null; }
        @Override public void set(Tag tag) {
            if (this.index < this.list.size()) this.list.set(this.index, tag);
            else this.list.add(tag);
        }
    }

    public enum ElementKind {
        LIST, NUMERIC_ARRAY;

        public boolean accepts(Tag tag) {
            return this == LIST || isNumericTag(tag);
        }
    }

    /** Vanilla NbtPath: textual path plus evaluated node list. */
    public static class NbtPath {
        public static final Codec<NbtPath> CODEC = Codec.STRING.comapFlatMap(s -> {
            try {
                NbtPath parsed = new NbtPathArgument().parse(new StringReader(s));
                return DataResult.success(parsed);
            } catch (CommandSyntaxException e) {
                return DataResult.error(() -> e.getMessage());
            }
        }, NbtPath::asString);

        private final String original;
        private final List<PathNode> nodes;
        private final int[] ends;
        private final boolean invalid;

        public NbtPath(String original) {
            this.original = original == null ? "" : original;
            boolean bad = false;
            List<PathNode> parsedNodes = List.of();
            int[] parsedEnds = new int[0];
            if (!this.original.isEmpty()) {
                try {
                    NbtPath parsed = new NbtPathArgument().parse(new StringReader(this.original));
                    parsedNodes = parsed.nodes;
                    parsedEnds = parsed.ends;
                } catch (CommandSyntaxException e) {
                    bad = true;
                }
            }
            this.nodes = parsedNodes;
            this.ends = parsedEnds;
            this.invalid = bad;
        }

        public NbtPath(String original, List<PathNode> nodes, int[] ends, boolean invalid) {
            this.original = original == null ? "" : original;
            this.nodes = nodes;
            this.ends = ends == null ? new int[0] : ends;
            this.invalid = invalid;
        }

        public static NbtPath of(String path) {
            return new NbtPath(path);
        }

        public List<Tag> get(Tag tag) throws CommandSyntaxException {
            if (this.invalid) throw ERROR_NOTHING_FOUND.create(this.original);
            return this.readSteps(tag);
        }

        public int countMatching(Tag tag) {
            if (this.invalid) return 0;
            try {
                return this.readSteps(tag).size();
            } catch (CommandSyntaxException e) {
                return 0;
            }
        }

        public List<Tag> getOrCreate(Tag tag, Supplier<Tag> supplier) throws CommandSyntaxException {
            if (this.invalid) throw ERROR_NOTHING_FOUND.create(this.original);
            if (tag == null) throw ERROR_NOTHING_FOUND.create(this.original);
            Supplier<Tag> maker = supplier != null ? supplier : CompoundTag::new;
            List<Tag> out = new ArrayList<>();
            this.descend(0, this.nodes.size(), new RootSlot(tag), true, maker, slot -> out.add(slot.get()));
            return out;
        }

        public int set(Tag tag, Tag value) throws CommandSyntaxException {
            if (this.invalid) throw ERROR_NOTHING_FOUND.create(this.original);
            if (isTooDeep(value, this.nodes.size())) throw ERROR_DATA_TOO_DEEP.create();
            if (tag == null || value == null || this.nodes.isEmpty()) return 0;
            PathNode last = this.nodes.get(this.nodes.size() - 1);
            int[] changed = {0};
            this.visitParents(tag, true, slot -> changed[0] += setTag(last, slot, value));
            return changed[0];
        }

        public int insert(int index, CompoundTag tag, List<Tag> values) throws CommandSyntaxException {
            if (this.invalid) throw ERROR_NOTHING_FOUND.create(this.original);
            List<Tag> list = values == null ? List.of() : values;
            for (Tag value : list) {
                if (isTooDeep(value, this.nodes.size())) throw ERROR_DATA_TOO_DEEP.create();
            }
            if (tag == null) throw ERROR_NOTHING_FOUND.create(this.original);
            List<Slot> targets = new ArrayList<>();
            this.descend(0, this.nodes.size(), new RootSlot(tag), true, ListTag::new, targets::add);
            int modified = 0;
            CommandSyntaxException error = null;
            for (Slot slot : targets) {
                if (error != null) break;
                Tag target = slot.get();
                if (target instanceof ListTag targetList) {
                    try {
                        modified += insertIntoElements(targetList, ElementKind.LIST, index, list);
                    } catch (CommandSyntaxException e) {
                        error = e;
                    }
                } else if (isArray(target)) {
                    ListTag temp = arrayToList(target);
                    try {
                        modified += insertIntoElements(temp, ElementKind.NUMERIC_ARRAY, index, list);
                    } catch (CommandSyntaxException e) {
                        error = e;
                    }
                    slot.set(arrayFromList(target, temp));
                } else {
                    error = ERROR_EXPECTED_LIST.create(target);
                }
            }
            if (error != null) throw error;
            return modified;
        }

        public int remove(Tag tag) {
            if (this.invalid || tag == null || this.nodes.isEmpty()) return 0;
            PathNode last = this.nodes.get(this.nodes.size() - 1);
            int[] removed = {0};
            try {
                this.visitParents(tag, false, slot -> removed[0] += removeTag(last, slot));
            } catch (CommandSyntaxException ignored) {
                // vanilla remove ignores missing paths and returns what was removed so far
            }
            return removed[0];
        }

        public String asString() {
            return this.original;
        }

        @Override
        public String toString() {
            return this.original;
        }

        // ---- reading ----

        private List<Tag> readSteps(Tag root) throws CommandSyntaxException {
            if (root == null) throw ERROR_NOTHING_FOUND.create(this.original);
            List<Tag> current = new ArrayList<>();
            current.add(root);
            for (int i = 0; i < this.nodes.size(); i++) {
                PathNode node = this.nodes.get(i);
                List<Tag> next = new ArrayList<>();
                for (Tag parent : current) {
                    Tag working = parent;
                    if ((node instanceof HAllElements || node instanceof HIndexed) && isArray(parent)) {
                        working = arrayToList(parent);
                    }
                    stepRead(node, working, next);
                }
                if (next.isEmpty()) throw this.createNotFoundException(i);
                current = next;
            }
            return current;
        }

        private CommandSyntaxException createNotFoundException(int nodeIndex) {
            int end = nodeIndex < this.ends.length ? this.ends[nodeIndex] : this.original.length();
            end = Math.max(0, Math.min(end, this.original.length()));
            return ERROR_NOTHING_FOUND.create(this.original.substring(0, end));
        }

        // ---- descending / mutation ----

        private void visitParents(Tag root, boolean create, Consumer<Slot> consumer) throws CommandSyntaxException {
            if (this.nodes.isEmpty()) return;
            this.descend(0, this.nodes.size() - 1, new RootSlot(root), create, null, consumer);
        }

        private void descend(int from, int to, Slot slot, boolean create, Supplier<Tag> lastValue, Consumer<Slot> consumer) throws CommandSyntaxException {
            if (from >= to) {
                consumer.accept(slot);
                return;
            }
            PathNode node = this.nodes.get(from);
            boolean[] found = {false};
            CommandSyntaxException[] error = {null};
            Consumer<Slot> visit = child -> {
                found[0] = true;
                if (error[0] == null) {
                    try {
                        this.descend(from + 1, to, child, create, lastValue, consumer);
                    } catch (CommandSyntaxException e) {
                        error[0] = e;
                    }
                }
            };
            Supplier<Tag> defaultChild = create ? () -> {
                PathNode next = from + 1 < this.nodes.size() ? this.nodes.get(from + 1) : null;
                if (next != null && from + 1 < to) return preferredParent(next);
                if (lastValue != null) return lastValue.get();
                if (next != null) return preferredParent(next);
                return new CompoundTag();
            } : null;
            stepMutate(node, slot, defaultChild, visit);
            if (error[0] != null) throw error[0];
            if (!found[0]) throw this.createNotFoundException(from);
        }
    }

    public static Tag preferredParent(PathNode node) {
        if (node instanceof HAllElements || node instanceof HIndexed || node instanceof HMatchElement) {
            return new ListTag();
        }
        return new CompoundTag();
    }

    public static boolean compareNbt(Tag expected, Tag actual) {
        if (expected == null || actual == null) return false;
        return NbtUtils.compareNbt(expected, actual, true);
    }

    public static boolean isTooDeep(Tag tag, int depth) {
        if (depth >= 512) return true;
        if (tag instanceof CompoundTag compound) {
            for (String key : compound.keySet()) {
                if (isTooDeep(compound.get(key), depth + 1)) return true;
            }
        } else if (tag instanceof ListTag list) {
            for (int i = 0; i < list.size(); i++) {
                if (isTooDeep(list.get(i), depth + 1)) return true;
            }
        }
        return false;
    }

    public static boolean isArray(Tag tag) {
        return tag instanceof ByteArrayTag || tag instanceof IntArrayTag || tag instanceof LongArrayTag;
    }

    public static boolean isNumericTag(Tag tag) {
        return tag instanceof ByteTag || tag instanceof ShortTag || tag instanceof IntTag
            || tag instanceof LongTag || tag instanceof FloatTag || tag instanceof DoubleTag;
    }

    public static Integer intValue(Tag tag) {
        if (tag instanceof ByteTag t) return (int) t.byteValue();
        if (tag instanceof ShortTag t) return (int) t.shortValue();
        if (tag instanceof IntTag t) return t.intValue();
        if (tag instanceof LongTag t) return (int) t.longValue();
        if (tag instanceof FloatTag t) return (int) Math.floor(t.floatValue());
        if (tag instanceof DoubleTag t) return (int) Math.floor(t.doubleValue());
        return null;
    }

    public static Long longValue(Tag tag) {
        if (tag instanceof ByteTag t) return (long) t.byteValue();
        if (tag instanceof ShortTag t) return (long) t.shortValue();
        if (tag instanceof IntTag t) return (long) t.intValue();
        if (tag instanceof LongTag t) return t.longValue();
        if (tag instanceof FloatTag t) return (long) t.floatValue();
        if (tag instanceof DoubleTag t) return (long) Math.floor(t.doubleValue());
        return null;
    }

    public static ListTag arrayToList(Tag array) {
        ListTag list = new ListTag();
        if (array instanceof ByteArrayTag byteArray) {
            for (byte b : byteArray.getAsByteArray()) list.add(ByteTag.valueOf(b));
        } else if (array instanceof IntArrayTag intArray) {
            for (int v : intArray.getAsIntArray()) list.add(IntTag.valueOf(v));
        } else if (array instanceof LongArrayTag longArray) {
            for (long v : longArray.getAsLongArray()) list.add(LongTag.valueOf(v));
        }
        return list;
    }

    public static Tag arrayFromList(Tag original, ListTag list) {
        if (original instanceof ByteArrayTag) {
            int count = 0;
            for (int i = 0; i < list.size(); i++) if (intValue(list.get(i)) != null) count++;
            byte[] out = new byte[count];
            int at = 0;
            for (int i = 0; i < list.size(); i++) {
                Integer value = intValue(list.get(i));
                if (value != null) out[at++] = (byte) (int) value;
            }
            return new ByteArrayTag(out);
        }
        if (original instanceof IntArrayTag) {
            int count = 0;
            for (int i = 0; i < list.size(); i++) if (intValue(list.get(i)) != null) count++;
            int[] out = new int[count];
            int at = 0;
            for (int i = 0; i < list.size(); i++) {
                Integer value = intValue(list.get(i));
                if (value != null) out[at++] = value;
            }
            return new IntArrayTag(out);
        }
        if (original instanceof LongArrayTag) {
            int count = 0;
            for (int i = 0; i < list.size(); i++) if (longValue(list.get(i)) != null) count++;
            long[] out = new long[count];
            int at = 0;
            for (int i = 0; i < list.size(); i++) {
                Long value = longValue(list.get(i));
                if (value != null) out[at++] = value;
            }
            return new LongArrayTag(out);
        }
        return original;
    }

    // ---- reading step ----

    public static void stepRead(PathNode node, Tag parent, List<Tag> out) {
        if (node instanceof HChild child) {
            if (parent instanceof CompoundTag compound) {
                Tag value = compound.get(child.name);
                if (value != null) out.add(value);
            }
        } else if (node instanceof HMatchChild matchChild) {
            if (parent instanceof CompoundTag compound) {
                Tag value = compound.get(matchChild.name);
                if (value != null && compareNbt(matchChild.pattern, value)) out.add(value);
            }
        } else if (node instanceof HAllElements) {
            if (parent instanceof ListTag list) {
                for (int i = 0; i < list.size(); i++) out.add(list.get(i));
            }
        } else if (node instanceof HIndexed indexed) {
            if (parent instanceof ListTag list) {
                long idx = indexed.index < 0 ? (long) list.size() + indexed.index : indexed.index;
                if (idx >= 0 && idx < list.size()) out.add(list.get((int) idx));
            }
        } else if (node instanceof HMatchElement matchElement) {
            if (parent instanceof ListTag list) {
                for (int i = 0; i < list.size(); i++) {
                    Tag value = list.get(i);
                    if (compareNbt(matchElement.pattern, value)) out.add(value);
                }
            }
        } else if (node instanceof HMatchRoot matchRoot) {
            if (parent instanceof CompoundTag && compareNbt(matchRoot.pattern, parent)) out.add(parent);
        }
    }

    // ---- mutation step ----

    public static void stepMutate(PathNode node, Slot slot, Supplier<Tag> create, Consumer<Slot> out) {
        Tag parent = slot.get();
        if (node instanceof HChild child) {
            if (parent instanceof CompoundTag compound) {
                if (!compound.contains(child.name)) {
                    if (create == null) return;
                    Tag made = create.get();
                    if (made == null) return;
                    compound.put(child.name, made);
                }
                if (compound.contains(child.name)) out.accept(new CompoundSlot(compound, child.name));
            }
        } else if (node instanceof HMatchChild matchChild) {
            if (parent instanceof CompoundTag compound) {
                if (!compound.contains(matchChild.name)) {
                    if (create == null) return;
                    compound.put(matchChild.name, matchChild.pattern.copy());
                    out.accept(new CompoundSlot(compound, matchChild.name));
                } else if (compareNbt(matchChild.pattern, compound.get(matchChild.name))) {
                    out.accept(new CompoundSlot(compound, matchChild.name));
                }
            }
        } else if (node instanceof HAllElements) {
            if (parent instanceof ListTag list) {
                mutateAllElements(list, ElementKind.LIST, create, out);
            } else if (isArray(parent)) {
                ListTag list = arrayToList(parent);
                mutateAllElements(list, ElementKind.NUMERIC_ARRAY, create, out);
                slot.set(arrayFromList(parent, list));
            }
        } else if (node instanceof HIndexed indexed) {
            if (parent instanceof ListTag list) {
                long idx = indexed.index < 0 ? (long) list.size() + indexed.index : indexed.index;
                if (idx >= 0 && idx < list.size()) out.accept(new ListSlot(list, (int) idx));
            } else if (isArray(parent)) {
                ListTag list = arrayToList(parent);
                long idx = indexed.index < 0 ? (long) list.size() + indexed.index : indexed.index;
                if (idx >= 0 && idx < list.size()) out.accept(new ListSlot(list, (int) idx));
                slot.set(arrayFromList(parent, list));
            }
        } else if (node instanceof HMatchElement matchElement) {
            if (parent instanceof ListTag list) {
                boolean[] any = {false};
                int size = list.size();
                for (int i = 0; i < size && i < list.size(); i++) {
                    if (compareNbt(matchElement.pattern, list.get(i))) {
                        any[0] = true;
                        out.accept(new ListSlot(list, i));
                    }
                }
                if (!any[0] && create != null) {
                    list.add(matchElement.pattern.copy());
                    out.accept(new ListSlot(list, list.size() - 1));
                }
            }
        } else if (node instanceof HMatchRoot matchRoot) {
            if (parent instanceof CompoundTag && compareNbt(matchRoot.pattern, parent)) out.accept(slot);
        }
    }

    public static void mutateAllElements(ListTag list, ElementKind kind, Supplier<Tag> create, Consumer<Slot> out) {
        if (list.isEmpty()) {
            if (create != null) {
                Tag made = create.get();
                if (made != null && kind.accepts(made)) {
                    list.add(made);
                    out.accept(new ListSlot(list, 0));
                }
            }
        } else {
            int size = list.size();
            for (int i = 0; i < size && i < list.size(); i++) {
                out.accept(new ListSlot(list, i));
            }
        }
    }

    public static int insertIntoElements(ListTag list, ElementKind kind, int index, List<Tag> values) throws CommandSyntaxException {
        long at = index < 0 ? (long) list.size() + index + 1L : (long) index;
        boolean any = false;
        for (Tag value : values) {
            if (!kind.accepts(value)) continue;
            if (at < 0 || at > list.size()) throw ERROR_INVALID_INDEX.create((int) at);
            list.add((int) at, value.copy());
            at++;
            any = true;
        }
        return any ? 1 : 0;
    }

    // ---- node setters / removers ----

    public static int setTag(PathNode node, Slot parentSlot, Tag value) {
        Tag parent = parentSlot.get();
        if (node instanceof HChild child) {
            if (parent instanceof CompoundTag compound) {
                Tag previous = compound.get(child.name);
                boolean changed = !Objects.equals(previous, value);
                compound.put(child.name, value.copy());
                return changed ? 1 : 0;
            }
            return 0;
        }
        if (node instanceof HMatchChild matchChild) {
            if (parent instanceof CompoundTag compound) {
                Tag current = compound.get(matchChild.name);
                if (compareNbt(matchChild.pattern, current) && !Objects.equals(current, value)) {
                    compound.put(matchChild.name, value.copy());
                    return 1;
                }
            }
            return 0;
        }
        if (node instanceof HAllElements) {
            if (parent instanceof ListTag list) return setAllElements(list, ElementKind.LIST, value);
            if (isArray(parent)) {
                ListTag list = arrayToList(parent);
                int changed = setAllElements(list, ElementKind.NUMERIC_ARRAY, value);
                parentSlot.set(arrayFromList(parent, list));
                return changed;
            }
            return 0;
        }
        if (node instanceof HIndexed indexed) {
            if (parent instanceof ListTag list) return setIndexed(list, indexed.index, ElementKind.LIST, value);
            if (isArray(parent)) {
                ListTag list = arrayToList(parent);
                int changed = setIndexed(list, indexed.index, ElementKind.NUMERIC_ARRAY, value);
                parentSlot.set(arrayFromList(parent, list));
                return changed;
            }
            return 0;
        }
        if (node instanceof HMatchElement matchElement) {
            if (parent instanceof ListTag list) {
                if (list.isEmpty()) {
                    list.add(value.copy());
                    return 1;
                }
                int changed = 0;
                int size = list.size();
                for (int i = 0; i < size && i < list.size(); i++) {
                    Tag current = list.get(i);
                    if (compareNbt(matchElement.pattern, current) && !Objects.equals(current, value)) {
                        list.set(i, value.copy());
                        changed++;
                    }
                }
                return changed;
            }
            return 0;
        }
        return 0;
    }

    public static int setAllElements(ListTag list, ElementKind kind, Tag value) {
        int len = list.size();
        if (len == 0) {
            if (kind.accepts(value)) list.add(value.copy());
            return 1;
        }
        int changed = 0;
        for (int i = 0; i < len; i++) {
            if (!Objects.equals(list.get(i), value)) changed++;
        }
        if (changed == 0) return 0;
        list.clear();
        if (!kind.accepts(value)) return 0;
        for (int i = 0; i < len; i++) list.add(value.copy());
        return changed;
    }

    public static int setIndexed(ListTag list, int index, ElementKind kind, Tag value) {
        long idx = index < 0 ? (long) list.size() + index : index;
        if (idx >= 0 && idx < list.size()) {
            Tag current = list.get((int) idx);
            if (!Objects.equals(current, value) && kind.accepts(value)) {
                list.set((int) idx, value.copy());
                return 1;
            }
        }
        return 0;
    }

    public static int removeTag(PathNode node, Slot parentSlot) {
        Tag parent = parentSlot.get();
        if (node instanceof HChild child) {
            if (parent instanceof CompoundTag compound && compound.contains(child.name)) {
                compound.remove(child.name);
                return 1;
            }
            return 0;
        }
        if (node instanceof HMatchChild matchChild) {
            if (parent instanceof CompoundTag compound && compareNbt(matchChild.pattern, compound.get(matchChild.name))
                    && compound.contains(matchChild.name)) {
                compound.remove(matchChild.name);
                return 1;
            }
            return 0;
        }
        if (node instanceof HAllElements) {
            if (parent instanceof ListTag list) {
                int size = list.size();
                list.clear();
                return size;
            }
            if (isArray(parent)) {
                ListTag list = arrayToList(parent);
                int size = list.size();
                list.clear();
                parentSlot.set(arrayFromList(parent, list));
                return size;
            }
            return 0;
        }
        if (node instanceof HIndexed indexed) {
            if (parent instanceof ListTag list) {
                long idx = indexed.index < 0 ? (long) list.size() + indexed.index : indexed.index;
                if (idx >= 0 && idx < list.size()) {
                    list.remove((int) idx);
                    return 1;
                }
                return 0;
            }
            if (isArray(parent)) {
                ListTag list = arrayToList(parent);
                long idx = indexed.index < 0 ? (long) list.size() + indexed.index : indexed.index;
                int removed = 0;
                if (idx >= 0 && idx < list.size()) {
                    list.remove((int) idx);
                    removed = 1;
                }
                parentSlot.set(arrayFromList(parent, list));
                return removed;
            }
            return 0;
        }
        if (node instanceof HMatchElement matchElement) {
            if (parent instanceof ListTag list) {
                int before = list.size();
                for (int i = list.size() - 1; i >= 0; i--) {
                    if (compareNbt(matchElement.pattern, list.get(i))) list.remove(i);
                }
                return before - list.size();
            }
            return 0;
        }
        return 0;
    }
}
