package dev.horizon.host;

import com.mojang.brigadier.StringReader;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.serialization.JsonOps;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.advancements.critereon.MinMaxBounds;
import net.minecraft.advancements.critereon.WrappedMinMaxBounds;
import net.minecraft.client.Minecraft;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.commands.arguments.NbtPathArgument;
import net.minecraft.commands.arguments.selector.EntitySelector;
import net.minecraft.commands.arguments.selector.EntitySelectorParser;
import net.minecraft.commands.arguments.selector.SelectorPattern;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.IntTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.StringTag;
import net.minecraft.nbt.Tag;
import net.minecraft.nbt.TagParser;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec2;
import net.minecraft.world.phys.Vec3;

/**
 * Selector and NBT-path smoke probe (Horizon Java host phase 5). The host smoke test wires this
 * later; it runs without touching Horizon state beyond reading the facade world snapshot.
 */
public final class HorizonSelectorProbe {
    private HorizonSelectorProbe() {
    }

    public static String probeSelectorsAndNbtPath() {
        try {
            Minecraft mc = Minecraft.getInstance();
            if (mc == null || mc.level == null) return "skipped=no-level";
            checkNbtPath();
            int[] counts = checkSelectors(mc.level, mc.player);
            return "ok=true nbt=ok sel=ok pattern=ok minmax=ok wrapped=ok flag=ok entities=" + counts[0] + " players=" + counts[1];
        } catch (Throwable t) {
            String message = String.valueOf(t.getMessage()).replace(' ', '_');
            return "ok=false error=" + t.getClass().getSimpleName() + ":" + message;
        }
    }

    private static void check(boolean condition, String what) {
        if (!condition) throw new AssertionError(what);
    }

    private static void checkNbtPath() throws Exception {
        CompoundTag root = TagParser.parseCompoundFully(
            "{a:{b:[1,2,3],name:\"x\"},list:[{id:\"a\"},{id:\"b\"}]}");
        NbtPathArgument argument = new NbtPathArgument();

        NbtPathArgument.NbtPath aDotB = argument.parse(new StringReader("a.b"));
        check("a.b".equals(aDotB.asString()), "nbt-asString");
        List<Tag> found = aDotB.get(root);
        check(found.size() == 1 && found.get(0) instanceof ListTag, "nbt-a.b");
        check(((ListTag) found.get(0)).size() == 3, "nbt-a.b-size");
        check(aDotB.countMatching(root) == 1, "nbt-a.b-count");

        List<Tag> indexed = argument.parse(new StringReader("a.b[1]")).get(root);
        check(indexed.size() == 1 && indexed.get(0) instanceof IntTag && ((IntTag) indexed.get(0)).intValue() == 2,
            "nbt-index");

        List<Tag> all = argument.parse(new StringReader("a.b[]")).get(root);
        check(all.size() == 3, "nbt-all-size");
        for (int i = 0; i < 3; i++) {
            check(all.get(i) instanceof IntTag && ((IntTag) all.get(i)).intValue() == i + 1, "nbt-all-value-" + i);
        }
        check(argument.parse(new StringReader("a.b[]")).countMatching(root) == 3, "nbt-countMatching");

        List<Tag> elementId = argument.parse(new StringReader("list[1].id")).get(root);
        check(elementId.size() == 1 && elementId.get(0) instanceof StringTag, "nbt-element-id");
        check("b".equals(elementId.get(0).asString().orElse("")), "nbt-element-id-value");

        List<Tag> filtered = argument.parse(new StringReader("list[{id:\"a\"}].id")).get(root);
        check(filtered.size() == 1 && "a".equals(filtered.get(0).asString().orElse("")), "nbt-filter-match");

        NbtPathArgument.NbtPath namePath = argument.parse(new StringReader("a.name"));
        check(namePath.set(root, StringTag.valueOf("y")) == 1, "nbt-set-count");
        check("y".equals(argument.parse(new StringReader("a.name")).get(root).get(0).asString().orElse("")),
            "nbt-set-value");
        check(namePath.set(root, StringTag.valueOf("y")) == 0, "nbt-set-unchanged");

        List<Tag> created = argument.parse(new StringReader("created.nested.value")).getOrCreate(root, CompoundTag::new);
        check(created.size() == 1 && created.get(0) instanceof CompoundTag, "nbt-getOrCreate");
        check(root.getCompoundOrEmpty("created").getCompoundOrEmpty("nested").contains("value"),
            "nbt-getOrCreate-nested");

        check(argument.parse(new StringReader("list[1]")).remove(root) == 1, "nbt-remove-count");
        List<Tag> listAfterRemove = argument.parse(new StringReader("list")).get(root);
        check(listAfterRemove.size() == 1 && listAfterRemove.get(0) instanceof ListTag
            && ((ListTag) listAfterRemove.get(0)).size() == 1, "nbt-remove-size");

        CompoundTag inserted = TagParser.parseCompoundFully("{id:\"z\"}");
        check(argument.parse(new StringReader("list")).insert(0, root, List.of(inserted)) == 1, "nbt-insert-count");
        ListTag listAfterInsert = root.getListOrEmpty("list");
        check(listAfterInsert.size() == 2, "nbt-insert-size");
        check("z".equals(listAfterInsert.getCompoundOrEmpty(0).getStringOr("id", "")), "nbt-insert-value");

        NbtPathArgument.NbtPath quoted = argument.parse(new StringReader("\"a.b\""));
        check("\"a.b\"".equals(quoted.asString()), "nbt-quoted-asString");
        check(quoted.countMatching(root) == 0, "nbt-quoted-missing");
        check(quoted.set(root, IntTag.valueOf(7)) == 1, "nbt-quoted-set");
        check(root.contains("a.b"), "nbt-quoted-key");
        List<Tag> quotedGet = quoted.get(root);
        check(quotedGet.size() == 1 && quotedGet.get(0) instanceof IntTag
            && ((IntTag) quotedGet.get(0)).intValue() == 7, "nbt-quoted-get");

        boolean quoteRejected = false;
        try {
            argument.parse(new StringReader("\"a.b"));
        } catch (CommandSyntaxException expected) {
            quoteRejected = true;
        }
        check(quoteRejected, "nbt-unterminated-quote");

        boolean invalidRejected = false;
        try {
            argument.parse(new StringReader("a..b"));
        } catch (CommandSyntaxException expected) {
            invalidRejected = true;
        }
        check(invalidRejected, "nbt-invalid-node");

        StringReader prefixReader = new StringReader("a.b rest");
        NbtPathArgument.NbtPath prefix = argument.parse(prefixReader);
        check("a.b".equals(prefix.asString()), "nbt-prefix-asString");
        check(prefixReader.getCursor() == 3 && " rest".equals(prefixReader.getRemaining()), "nbt-prefix-cursor");

        check(NbtPathArgument.NbtPath.of("a.b").countMatching(root) == 1, "nbt-of");
    }

    private static EntitySelector parseSelector(String text) throws CommandSyntaxException {
        return new EntitySelectorParser(new StringReader(text)).parse();
    }

    private static List<Entity> nonRemoved(Level level) {
        List<Entity> out = new ArrayList<>();
        for (Entity entity : level.getAllEntities()) {
            if (!entity.isRemoved()) out.add(entity);
        }
        return out;
    }

    private static List<Player> nonRemovedPlayers(Level level) {
        List<Player> out = new ArrayList<>();
        for (Player player : level.players()) {
            if (!player.isRemoved()) out.add(player);
        }
        return out;
    }

    private static int[] checkSelectors(Level level, Entity self) throws Exception {
        Vec3 origin = self != null ? self.position() : Vec3.ZERO;
        CommandSourceStack source = new CommandSourceStack(level, origin, Vec2.ZERO, self, 4);
        List<Entity> entities = nonRemoved(level);
        List<Player> players = nonRemovedPlayers(level);

        EntitySelector all = parseSelector("@e");
        check(all.includesEntities() && all.usesSelector(), "@e-flags");
        check(all.findEntities(source).size() == entities.size(), "@e-count");

        EntitySelector allPlayers = parseSelector("@a");
        check(!allPlayers.includesEntities(), "@a-flags");
        check(allPlayers.findEntities(source).size() == players.size(), "@a-count");
        check(allPlayers.findPlayers(source).size() == players.size(), "@a-players");

        EntitySelector nearestPlayer = parseSelector("@p");
        int expectedNearestPlayer = players.isEmpty() ? 0 : 1;
        check(nearestPlayer.findEntities(source).size() == expectedNearestPlayer, "@p-count");

        EntitySelector current = parseSelector("@s");
        check(current.isCurrentEntity() && current.isSelfSelector(), "@s-flags");
        List<? extends Entity> currentFound = current.findEntities(source);
        if (self == null) {
            check(currentFound.isEmpty(), "@s-null");
        } else {
            check(currentFound.size() == 1 && currentFound.get(0) == self, "@s-self");
        }

        EntitySelector random = parseSelector("@r");
        check(random.findEntities(source).size() == Math.min(1, players.size()), "@r-count");

        EntitySelector pigs = parseSelector("@e[type=minecraft:pig]");
        check(pigs.getType() != null, "type-option");
        EntityType<?> pigType = EntityType.byString("minecraft:pig").orElse(null);
        check(pigType != null, "pig-type-missing");
        int expectedPigs = 0;
        for (Entity entity : entities) {
            if (entity.getType() == pigType) expectedPigs++;
        }
        check(pigs.findEntities(source).size() == expectedPigs, "pig-count");

        EntitySelector limited = parseSelector("@e[limit=1,sort=nearest]");
        List<? extends Entity> limitedFound = limited.findEntities(source);
        check(limited.getMaxResults() == 1, "limit-option");
        check(limitedFound.size() == Math.min(1, entities.size()), "limit-count");
        if (!entities.isEmpty()) {
            double nearestSqr = Double.MAX_VALUE;
            for (Entity entity : entities) nearestSqr = Math.min(nearestSqr, entity.distanceToSqr(origin));
            check(Math.abs(limitedFound.get(0).distanceToSqr(origin) - nearestSqr) <= 1.0e-6, "limit-nearest");
        }

        EntitySelector within = parseSelector("@e[distance=..64]");
        check(within.getRange().max().isPresent() && within.getRange().max().get() == 64.0, "distance-option");
        int expectedWithin = 0;
        for (Entity entity : entities) {
            if (entity.distanceToSqr(origin) <= 64.0 * 64.0) expectedWithin++;
        }
        check(within.findEntities(source).size() == expectedWithin, "distance-count");

        EntitySelector boxed = parseSelector("@e[x=0,y=0,z=0,dx=5,dy=5,dz=5]");
        EntitySelectorParser boxedParser = new EntitySelectorParser(new StringReader("@e[x=0,y=0,z=0,dx=5,dy=5,dz=5]"));
        boxedParser.parse();
        check(boxedParser.getX() != null && boxedParser.getX() == 0.0, "x-option");
        check(boxedParser.getY() != null && boxedParser.getY() == 0.0, "y-option");
        check(boxedParser.getZ() != null && boxedParser.getZ() == 0.0, "z-option");
        check(boxedParser.getDx() != null && boxedParser.getDx() == 5.0, "dx-option");
        check(boxedParser.getDy() != null && boxedParser.getDy() == 5.0, "dy-option");
        check(boxedParser.getDz() != null && boxedParser.getDz() == 5.0, "dz-option");
        AABB expectedBox = new AABB(0.0, 0.0, 0.0, 6.0, 6.0, 6.0);
        int expectedBoxed = 0;
        for (Entity entity : entities) {
            if (expectedBox.intersects(entity.getBoundingBox())) expectedBoxed++;
        }
        check(boxed.findEntities(source).size() == expectedBoxed, "box-count");

        parseSelector("@e[name=foo]").findEntities(source);
        if (!entities.isEmpty()) {
            Entity named = entities.get(0);
            String display = named.getName() != null ? named.getName().getString() : "";
            if (!display.isEmpty() && display.indexOf('"') < 0 && display.indexOf('\\') < 0) {
                EntitySelector byName = parseSelector("@e[name=\"" + display + "\"]");
                int expectedName = 0;
                for (Entity entity : entities) {
                    String d = entity.getName() != null ? entity.getName().getString() : "";
                    String s = entity.getScoreboardName();
                    if (d.equals(display) || (s != null && s.equals(display))) expectedName++;
                }
                check(byName.findEntities(source).size() == expectedName, "name-count");
            }
        }

        parseSelector("@e[tag=foo]").findEntities(source);
        if (!entities.isEmpty()) {
            Entity tagged = entities.get(0);
            tagged.addTag("horizon_probe_tag");
            try {
                EntitySelector byTag = parseSelector("@e[tag=horizon_probe_tag]");
                List<? extends Entity> tagFound = byTag.findEntities(source);
                boolean contains = false;
                for (Entity entity : tagFound) if (entity == tagged) contains = true;
                check(contains, "tag-match");
            } finally {
                tagged.removeTag("horizon_probe_tag");
            }
        }

        EntitySelectorParser syntax = new EntitySelectorParser(new StringReader(
            "@e[gamemode=creative,team=red,type=!#minecraft:pigs,scores={a=1..5},advancements={x=true},predicate=minecraft:foo]"));
        syntax.getSelector(); // before parse the fields are defaults; parse next
        EntitySelector syntaxSelector = syntax.parse();
        check(syntax.hasGamemodeEquals(), "gamemode-flag");
        check(syntax.hasTeamEquals(), "team-flag");
        check(syntax.hasScores(), "scores-flag");
        check(syntax.hasAdvancements(), "advancements-flag");
        check(syntax.isTypeLimitedInversely(), "type-inverse-flag");
        syntaxSelector.findEntities(source);

        EntitySelector rotation = parseSelector("@e[x_rotation=-45..45,y_rotation=0..90]");
        EntitySelectorParser rotationParser = new EntitySelectorParser(new StringReader("@e[x_rotation=-45..45,y_rotation=0..90]"));
        rotationParser.parse();
        check(rotationParser.getRotX() != null && rotationParser.getRotX().matches(0.0F), "rotX-bounds");
        check(rotationParser.getRotY() != null && rotationParser.getRotY().matches(90.0F), "rotY-bounds");
        rotation.findEntities(source);

        EntitySelector nearestEntity = parseSelector("@n");
        check(nearestEntity.findEntities(source).size() == Math.min(1, entities.size()), "@n-count");

        parseSelector("@e[type=#minecraft:pigs]").findEntities(source);

        SelectorPattern selectorPattern = SelectorPattern.parse("@e[type=minecraft:pig]").result().orElse(null);
        check(selectorPattern != null && "@e[type=minecraft:pig]".equals(selectorPattern.pattern()),
            "selector-pattern");
        check(selectorPattern.resolved() != null, "selector-pattern-resolved");
        SelectorPattern codecPattern = SelectorPattern.CODEC.parse(JsonOps.INSTANCE, new com.google.gson.JsonPrimitive("@p")).result().orElse(null);
        check(codecPattern != null && "@p".equals(codecPattern.pattern()), "selector-pattern-codec");
        check(codecPattern.resolved() != null, "selector-pattern-codec-resolved");

        EntitySelectorParser flagParser = new EntitySelectorParser(new StringReader("@e"));
        ResourceLocation flag = ResourceLocation.tryParse("horizon:probe_flag");
        check(flag != null, "flag-id");
        check(!flagParser.getCustomFlag(flag), "flag-default");
        flagParser.setCustomFlag(flag, true);
        check(flagParser.getCustomFlag(flag), "flag-true");
        flagParser.setCustomFlag(flag, false);
        check(!flagParser.getCustomFlag(flag), "flag-false");
        check(!flagParser.getCustomFlag(ResourceLocation.tryParse("horizon:other_flag")), "flag-other");

        MinMaxBounds.Doubles doubles = MinMaxBounds.Doubles.fromReader(new StringReader("1..5"));
        check(doubles.min().isPresent() && doubles.min().get() == 1.0, "double-min");
        check(doubles.max().isPresent() && doubles.max().get() == 5.0, "double-max");
        check(doubles.matches(3.0) && !doubles.matches(6.0) && !doubles.matches(0.0), "double-matches");
        check(doubles.matchesSqr(9.0) && !doubles.matchesSqr(0.0) && !doubles.matchesSqr(26.0), "double-matchesSqr");
        check(MinMaxBounds.Doubles.ANY.isAny(), "double-any");
        check(MinMaxBounds.Doubles.exactly(2.0).matches(2.0), "double-exactly");
        check(MinMaxBounds.Doubles.between(1.0, 3.0).matches(2.0), "double-between");
        check(MinMaxBounds.Doubles.atLeast(2.0).matches(2.0) && !MinMaxBounds.Doubles.atLeast(2.0).matches(1.0),
            "double-atLeast");
        check(MinMaxBounds.Doubles.atMost(2.0).matches(2.0), "double-atMost");
        MinMaxBounds.Doubles openMax = MinMaxBounds.Doubles.fromReader(new StringReader("..4"));
        check(openMax.min().isEmpty() && openMax.max().orElse(-1.0) == 4.0, "double-open-max");
        MinMaxBounds.Doubles openMin = MinMaxBounds.Doubles.fromReader(new StringReader("3.."));
        check(openMin.min().orElse(-1.0) == 3.0 && openMin.max().isEmpty(), "double-open-min");

        MinMaxBounds.Ints ints = MinMaxBounds.Ints.fromReader(new StringReader("2..4"));
        check(ints.min().orElse(-1) == 2 && ints.max().orElse(-1) == 4, "int-bounds");
        check(ints.matches(3) && !ints.matches(5), "int-matches");
        check(ints.matchesSqr(9L) && !ints.matchesSqr(1L), "int-matchesSqr");
        check(MinMaxBounds.Ints.ANY.isAny() && MinMaxBounds.Ints.exactly(2).matches(2), "int-any-exactly");

        WrappedMinMaxBounds wrapped = WrappedMinMaxBounds.fromReader(new StringReader("350..10"), false);
        check(wrapped.matches(5.0F) && wrapped.matches(350.0F) && !wrapped.matches(20.0F), "wrapped-matches");
        WrappedMinMaxBounds direct = WrappedMinMaxBounds.fromReader(new StringReader("0..90"), false);
        check(direct.matches(45.0F) && !direct.matches(100.0F), "wrapped-direct");

        return new int[]{entities.size(), players.size()};
    }
}
