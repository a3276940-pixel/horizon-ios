package dev.horizon.host;

import dev.horizon.facade.HorizonEntityFactory;
import dev.horizon.facade.HorizonVariants;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import net.minecraft.client.Minecraft;
import net.minecraft.core.Holder;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityReference;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.Leashable;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.MobCategory;
import net.minecraft.world.entity.OwnableEntity;
import net.minecraft.world.entity.animal.Cat;
import net.minecraft.world.entity.animal.CatVariant;
import net.minecraft.world.entity.animal.Chicken;
import net.minecraft.world.entity.animal.ChickenVariant;
import net.minecraft.world.entity.animal.Cow;
import net.minecraft.world.entity.animal.CowVariant;
import net.minecraft.world.entity.animal.Fox;
import net.minecraft.world.entity.animal.IronGolem;
import net.minecraft.world.entity.animal.MushroomCow;
import net.minecraft.world.entity.animal.Panda;
import net.minecraft.world.entity.animal.Parrot;
import net.minecraft.world.entity.animal.Pig;
import net.minecraft.world.entity.animal.PigVariant;
import net.minecraft.world.entity.animal.Rabbit;
import net.minecraft.world.entity.animal.Salmon;
import net.minecraft.world.entity.animal.TropicalFish;
import net.minecraft.world.entity.animal.axolotl.Axolotl;
import net.minecraft.world.entity.animal.frog.Frog;
import net.minecraft.world.entity.animal.horse.Horse;
import net.minecraft.world.entity.animal.horse.Llama;
import net.minecraft.world.entity.animal.horse.Markings;
import net.minecraft.world.entity.animal.horse.Variant;
import net.minecraft.world.entity.animal.sheep.Sheep;
import net.minecraft.world.entity.animal.wolf.Wolf;
import net.minecraft.world.entity.decoration.Painting;
import net.minecraft.world.entity.decoration.PaintingVariant;
import net.minecraft.world.entity.monster.Creeper;
import net.minecraft.world.entity.monster.MagmaCube;
import net.minecraft.world.entity.monster.Slime;
import net.minecraft.world.entity.monster.ZombieVillager;
import net.minecraft.world.entity.npc.Villager;
import net.minecraft.world.entity.npc.VillagerData;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.level.Level;

/**
 * Diagnostic probe for the entity variant/OwnableEntity/Leashable facade wiring. Static methods never
 * throw: any failure is reported as {@code ok=false ...} so Bridge's smoke test can print it.
 */
public final class HorizonVariantProbe {
    private HorizonVariantProbe() {}

    private static void check(List<String> bad, String label, boolean ok) {
        if (!ok) bad.add(label);
    }

    private static Entity create(String id, Level level) {
        EntityType<Entity> type = new EntityType<>(id, 0.6F, 1.8F, 1.62F, MobCategory.MISC, false);
        return HorizonEntityFactory.create(type, level);
    }

    /**
     * Reads the vanilla axolotl variant's common flag. The copied vanilla enum has a private final
     * boolean field (obfuscated at runtime), so look it up reflectively by type.
     */
    private static boolean isCommonVariant(Object variant) {
        if (variant == null) return false;
        try {
            for (Field f : variant.getClass().getDeclaredFields()) {
                if (!Modifier.isStatic(f.getModifiers()) && f.getType() == boolean.class) {
                    f.setAccessible(true);
                    return f.getBoolean(variant);
                }
            }
        } catch (Throwable ignored) {}
        return false;
    }

    public static String probeEntityVariants() {
        try {
            Minecraft mc = Minecraft.getInstance();
            Level level = mc != null ? mc.level : null;
            Player player = mc != null ? mc.player : null;
            Player resolvableOwner = null;
            if (level != null) {
                try {
                    for (Entity entity : level.getAllEntities()) {
                        if (entity instanceof Player p) {
                            resolvableOwner = p;
                            break;
                        }
                    }
                } catch (Throwable ignored) {}
                if (resolvableOwner == null) {
                    try {
                        for (Player p : level.players()) {
                            if (p != null) {
                                resolvableOwner = p;
                                break;
                            }
                        }
                    } catch (Throwable ignored) {}
                }
                if (resolvableOwner == null && player != null) {
                    try {
                        Entity found = level.getEntity(player.getUUID());
                        if (found == player) resolvableOwner = player;
                    } catch (Throwable ignored) {}
                }
            }
            UUID owner = resolvableOwner != null ? resolvableOwner.getUUID()
                : (player != null ? player.getUUID()
                : UUID.fromString("00000000-0000-0000-0000-000000000001"));
            List<String> bad = new ArrayList<>();
            StringBuilder tok = new StringBuilder();

            // ---- panda genes ----
            Panda panda = (Panda) create("minecraft:panda", level);
            panda.horizon$setVariantData(4, 4, 0, 0, "", null, -1, 0);
            check(bad, "panda-brown", panda.getMainGene() == Panda.Gene.BROWN
                && panda.getHiddenGene() == Panda.Gene.BROWN && panda.getVariant() == Panda.Gene.BROWN);
            check(bad, "panda-recessive-flag", Panda.Gene.BROWN.isRecessive() && !Panda.Gene.NORMAL.isRecessive());
            panda.horizon$setVariantData(4, 0, 0, 0, "", null, -1, 0);
            check(bad, "panda-recessive-normal", panda.getVariant() == Panda.Gene.NORMAL);
            panda.horizon$setVariantData(1, 0, 0, 0, "", null, -1, 0);
            check(bad, "panda-lazy", panda.getVariant() == Panda.Gene.LAZY);
            tok.append("panda=").append(panda.getVariant().name()).append('/')
                .append(Panda.Gene.BROWN.name());

            // ---- sheep colour/sheared ----
            Sheep sheep = (Sheep) create("minecraft:sheep", level);
            sheep.horizon$setVariantData(0, 0, 0, 14, "", null, -1, 4);
            check(bad, "sheep-color", sheep.getColor() == DyeColor.RED);
            check(bad, "sheep-sheared", sheep.isSheared());
            check(bad, "sheep-static", Sheep.getColor(DyeColor.BLUE) == DyeColor.BLUE);
            tok.append(" sheep=RED/sheared");

            // ---- cat variant/collar/owner/tame/sit ----
            Cat cat = (Cat) create("minecraft:cat", level);
            cat.horizon$setVariantData(1, 0, 0, 14, "", owner, -1, 1 | 2);
            check(bad, "cat-flags", cat.isTame() && cat.isSitting() && cat.isInSittingPose());
            check(bad, "cat-collar", cat.getCollarColor() == DyeColor.RED);
            Holder<CatVariant> catVar = cat.getVariant();
            check(bad, "cat-variant-black", catVar != null && "minecraft:black".equals(catVar.getRegisteredName()));
            check(bad, "cat-asset", catVar != null && catVar.value() != null
                && catVar.value().assetInfo() != null
                && "minecraft:entity/cat/black".equals(String.valueOf(catVar.value().assetInfo().id())));
            cat.horizon$setVariantData(0, 0, 0, 0, "minecraft:jellie", owner, -1, 0);
            check(bad, "cat-variant-id", "minecraft:jellie".equals(cat.getVariant().getRegisteredName()));
            cat.horizon$setVariantData(1, 0, 0, 14, "", owner, -1, 1 | 2);
            OwnableEntity catOwnable = cat;
            EntityReference<LivingEntity> catRef = catOwnable.getOwnerReference();
            check(bad, "owner-ref", catRef != null && owner.equals(catRef.getUUID()));
            if (resolvableOwner != null && level != null) {
                LivingEntity resolved = catOwnable.getOwner();
                check(bad, "owner-resolve", resolved != null && owner.equals(resolved.getUUID()));
            }
            EntityReference<LivingEntity> directRef = new EntityReference<>(owner);
            check(bad, "entity-reference", owner.equals(directRef.getUUID()));
            tok.append(" cat=black/jellie");

            // ---- leash ----
            Pig leashPig = (Pig) create("minecraft:pig", level);
            leashPig.horizon$setVariantData(0, 0, 0, 0, "", null, 123, 0);
            Leashable leash = leashPig;
            check(bad, "leash-id", leash.isLeashed());
            check(bad, "leash-data", leash.getLeashData() != null);
            leash.setLeashedTo(cat, false);
            check(bad, "leash-set", leash.getLeashHolder() == cat
                && leash.getLeashData() != null && leash.getLeashData().leashHolder == cat);
            leash.dropLeash(true, false);
            check(bad, "leash-drop", !leash.isLeashed() && leash.getLeashHolder() == null);
            tok.append(" leash=ok");

            // ---- wolf variant/collar/tame/sit ----
            Wolf wolf = (Wolf) create("minecraft:wolf", level);
            wolf.horizon$setVariantData(3, 0, 0, 11, "", owner, -1, 1 | 2);
            check(bad, "wolf-variant", "minecraft:black".equals(wolf.getVariant().getRegisteredName()));
            check(bad, "wolf-collar", wolf.getCollarColor() == DyeColor.BLUE);
            check(bad, "wolf-flags", wolf.isTame() && wolf.isSitting());
            check(bad, "wolf-asset", wolf.getVariant().value() != null
                && wolf.getVariant().value().assets() != null
                && "minecraft:entity/wolf/wolf_black".equals(String.valueOf(wolf.getVariant().value().assets().wild().id())));
            tok.append(" wolf=black");

            // ---- frog ----
            Frog frog = (Frog) create("minecraft:frog", level);
            frog.horizon$setVariantData(1, 0, 0, 0, "", null, -1, 0);
            check(bad, "frog-variant", "minecraft:warm".equals(frog.getVariant().getRegisteredName()));
            check(bad, "frog-asset", frog.getVariant().value() != null
                && frog.getVariant().value().assetInfo() != null
                && "minecraft:textures/entity/frog/warm_frog.png".equals(
                    String.valueOf(frog.getVariant().value().assetInfo().texturePath())));
            tok.append(" frog=warm");

            // ---- pig/cow/chicken ----
            Pig pig = (Pig) create("minecraft:pig", level);
            pig.horizon$setVariantData(2, 0, 0, 0, "", null, -1, 0);
            check(bad, "pig-variant", "minecraft:cold".equals(pig.getVariant().getRegisteredName()));
            check(bad, "pig-model", pig.getVariant().value() != null
                && pig.getVariant().value().modelAndTexture() != null
                && pig.getVariant().value().modelAndTexture().model() == PigVariant.ModelType.COLD);
            pig.horizon$setVariantData(0, 0, 0, 0, "minecraft:warm", null, -1, 0);
            check(bad, "pig-id", "minecraft:warm".equals(pig.getVariant().getRegisteredName())
                && pig.getVariant().value() != null
                && pig.getVariant().value().modelAndTexture().model() == PigVariant.ModelType.NORMAL);
            Cow cow = (Cow) create("minecraft:cow", level);
            cow.horizon$setVariantData(1, 0, 0, 0, "", null, -1, 0);
            check(bad, "cow-variant", "minecraft:warm".equals(cow.getVariant().getRegisteredName())
                && cow.getVariant().value() != null
                && cow.getVariant().value().modelAndTexture().model() == CowVariant.ModelType.WARM);
            Chicken chicken = (Chicken) create("minecraft:chicken", level);
            chicken.horizon$setVariantData(2, 0, 0, 0, "", null, -1, 0);
            check(bad, "chicken-variant", "minecraft:cold".equals(chicken.getVariant().getRegisteredName())
                && chicken.getVariant().value() != null
                && chicken.getVariant().value().modelAndTexture().model() == ChickenVariant.ModelType.COLD);
            tok.append(" pig=warm cow=warm chicken=cold");

            // ---- mushroom cow ----
            MushroomCow mooshroom = (MushroomCow) create("minecraft:mooshroom", level);
            mooshroom.horizon$setVariantData(1, 0, 0, 0, "", null, -1, 0);
            check(bad, "mooshroom", mooshroom.getVariant() == MushroomCow.Variant.BROWN);
            mooshroom.horizon$setVariantData(0, 0, 0, 0, "", null, -1, 0);
            check(bad, "mooshroom-red", mooshroom.getVariant() == MushroomCow.Variant.RED);
            tok.append(" mooshroom=RED");

            // ---- parrot/salmon/rabbit/fox ----
            Parrot parrot = (Parrot) create("minecraft:parrot", level);
            parrot.horizon$setVariantData(3, 0, 0, 0, "", null, -1, 0);
            check(bad, "parrot", parrot.getVariant() == Parrot.Variant.YELLOW_BLUE);
            Salmon salmon = (Salmon) create("minecraft:salmon", level);
            salmon.horizon$setVariantData(2, 0, 0, 0, "", null, -1, 0);
            check(bad, "salmon", salmon.getVariant() == Salmon.Variant.LARGE);
            Rabbit rabbit = (Rabbit) create("minecraft:rabbit", level);
            rabbit.horizon$setVariantData(99, 0, 0, 0, "", null, -1, 0);
            check(bad, "rabbit-evil", rabbit.getVariant() == Rabbit.Variant.EVIL);
            rabbit.horizon$setVariantData(0, 0, 0, 0, "", null, -1, 0);
            check(bad, "rabbit-brown", rabbit.getVariant() == Rabbit.Variant.BROWN);
            Fox fox = (Fox) create("minecraft:fox", level);
            fox.horizon$setVariantData(1, 0, 0, 0, "", null, -1, 0);
            check(bad, "fox-snow", fox.getVariant() == Fox.Variant.SNOW);
            tok.append(" parrot=YELLOW_BLUE salmon=LARGE rabbit=EVIL fox=SNOW");

            // ---- axolotl (correct package) ----
            Entity axoRaw = create("minecraft:axolotl", level);
            check(bad, "axolotl-class", axoRaw instanceof Axolotl);
            if (axoRaw instanceof Axolotl axo) {
                axo.horizon$setVariantData(4, 0, 0, 0, "", null, -1, 0);
                check(bad, "axolotl-blue", axo.getVariant() == Axolotl.Variant.BLUE
                    && !isCommonVariant(axo.getVariant()));
                axo.horizon$setVariantData(0, 0, 0, 0, "", null, -1, 0);
                check(bad, "axolotl-lucy", axo.getVariant() == Axolotl.Variant.LUCY
                    && isCommonVariant(axo.getVariant()));
                tok.append(" axolotl=BLUE/LUCY");
            }

            // ---- horse/llama ----
            Horse horse = (Horse) create("minecraft:horse", level);
            horse.horizon$setVariantData(3, 2, 0, 0, "", owner, -1, 1 | 8);
            check(bad, "horse-variant", horse.getVariant() == Variant.BROWN);
            check(bad, "horse-markings", horse.getMarkings() == Markings.WHITE_FIELD);
            check(bad, "horse-flags", horse.isTamed() && horse.isSaddled());
            OwnableEntity horseOwnable = horse;
            EntityReference<LivingEntity> horseRef = horseOwnable.getOwnerReference();
            check(bad, "horse-owner", horseRef != null && owner.equals(horseRef.getUUID()));
            Llama llama = (Llama) create("minecraft:llama", level);
            llama.horizon$setVariantData(2, 7, 0, 0, "", null, -1, 16);
            check(bad, "llama-variant", llama.getVariant() == Llama.Variant.BROWN);
            check(bad, "llama-strength", llama.getStrength() == 5);
            check(bad, "llama-chest", llama.hasChest() && llama.isChested());
            llama.horizon$setVariantData(0, 0, 0, 0, "", null, -1, 0);
            check(bad, "llama-strength-min", llama.getStrength() == 1);
            tok.append(" horse=BROWN/WHITE_FIELD llama=BROWN/5");

            // ---- villager / zombie villager ----
            Villager villager = (Villager) create("minecraft:villager", level);
            villager.horizon$setVariantData(3, 5, 2, 0, "", null, -1, 0);
            villager.horizon$setVillagerXp(42);
            VillagerData vd = villager.getVillagerData();
            check(bad, "villager-type", vd != null && vd.getType() != null
                && "minecraft:savanna".equals(vd.getType().getRegisteredName()));
            check(bad, "villager-profession", vd != null && vd.getProfession() != null
                && "minecraft:farmer".equals(vd.getProfession().getRegisteredName()));
            check(bad, "villager-level", vd != null && vd.getLevel() == 2);
            check(bad, "villager-type-value", vd != null && vd.getType() != null && vd.getType().value() != null
                && "savanna".equals(vd.getType().value().getName()));
            check(bad, "villager-xp", villager.getVillagerXp() == 42);
            check(bad, "villager-gossips", villager.getGossips() != null);
            check(bad, "villager-brain", villager.getBrain() != null);
            villager.horizon$setVariantData(6, 14, 0, 0, "", null, -1, 0);
            VillagerData vd2 = villager.getVillagerData();
            check(bad, "villager-clamp", vd2 != null && vd2.getType() != null && vd2.getProfession() != null
                && "minecraft:taiga".equals(vd2.getType().getRegisteredName())
                && "minecraft:weaponsmith".equals(vd2.getProfession().getRegisteredName())
                && vd2.getLevel() == 1);
            ZombieVillager zv = (ZombieVillager) create("minecraft:zombie_villager", level);
            zv.horizon$setVariantData(1, 0, 5, 0, "", null, -1, 0);
            VillagerData zvd = zv.getVillagerData();
            check(bad, "zombie-villager", zvd != null && zvd.getType() != null && zvd.getProfession() != null
                && "minecraft:desert".equals(zvd.getType().getRegisteredName())
                && "minecraft:none".equals(zvd.getProfession().getRegisteredName())
                && zvd.getLevel() == 5);
            tok.append(" villager=savanna/farmer/2");

            // ---- painting ----
            Painting painting = (Painting) create("minecraft:painting", level);
            painting.horizon$setVariantData(0, 0, 0, 0, "minecraft:kebab", null, -1, 0);
            Holder<PaintingVariant> pv = painting.getVariant();
            check(bad, "painting-variant", pv != null && "minecraft:kebab".equals(pv.getRegisteredName()));
            check(bad, "painting-value", pv != null && pv.value() != null && pv.value().width() == 1
                && pv.value().height() == 1 && pv.value().area() == 1
                && "minecraft:kebab".equals(String.valueOf(pv.value().assetId())));
            painting.horizon$setVariantData(0, 0, 0, 0, "", null, -1, 0);
            check(bad, "painting-default", "minecraft:kebab".equals(painting.getVariant().getRegisteredName()));
            tok.append(" painting=kebab");

            // ---- tropical fish ----
            TropicalFish fish = (TropicalFish) create("minecraft:tropical_fish", level);
            fish.horizon$setVariantData(3, 14, 11, 0, "", null, -1, 0);
            check(bad, "tropical-pattern", fish.getPattern() == TropicalFish.Pattern.DASHER);
            check(bad, "tropical-colors", fish.getBaseColor() == DyeColor.RED
                && fish.getPatternColor() == DyeColor.BLUE);
            int packed = TropicalFish.packVariant(TropicalFish.Pattern.DASHER, DyeColor.RED, DyeColor.BLUE);
            check(bad, "tropical-packed", packed == (3 << 8 | 14 << 16 | 11 << 24));
            check(bad, "tropical-unpack", TropicalFish.getPattern(packed) == TropicalFish.Pattern.DASHER
                && TropicalFish.getBaseColor(packed) == DyeColor.RED
                && TropicalFish.getPatternColor(packed) == DyeColor.BLUE);
            tok.append(" tropical=DASHER/RED/BLUE");

            // ---- slime/magma/creeper/golem ----
            Slime slime = (Slime) create("minecraft:slime", level);
            slime.horizon$size = 3;
            check(bad, "slime-size", slime.getSize() == 3);
            MagmaCube cube = (MagmaCube) create("minecraft:magma_cube", level);
            cube.horizon$size = 2;
            check(bad, "magma-size", cube.getSize() == 2);
            Creeper creeper = (Creeper) create("minecraft:creeper", level);
            creeper.horizon$setVariantData(0, 0, 0, 0, "", null, -1, 64);
            check(bad, "creeper-charged", creeper.isPowered());
            IronGolem golem = (IronGolem) create("minecraft:iron_golem", level);
            golem.horizon$setVariantData(0, 0, 0, 0, "", null, -1, 32);
            check(bad, "golem-created", golem.isPlayerCreated());
            tok.append(" slime=3 magma=2 creeper=charged golem=created");

            // ---- holder registry keys ----
            check(bad, "variants-cat-order", HorizonVariants.CAT_VARIANTS.length == 11
                && "all_black".equals(HorizonVariants.CAT_VARIANTS[10]));
            check(bad, "variants-wolf-order", HorizonVariants.WOLF_VARIANTS.length == 9
                && "pale".equals(HorizonVariants.WOLF_VARIANTS[0]));
            check(bad, "variants-villager-order", HorizonVariants.VILLAGER_TYPES.length == 7
                && "taiga".equals(HorizonVariants.VILLAGER_TYPES[6]));
            check(bad, "variants-profession-order", HorizonVariants.VILLAGER_PROFESSIONS.length == 15
                && "weaponsmith".equals(HorizonVariants.VILLAGER_PROFESSIONS[14]));

            if (!bad.isEmpty()) return "ok=false bad=" + String.join(",", bad);
            return "ok=true " + tok.toString().trim();
        } catch (Throwable t) {
            return "ok=false error=" + t.getClass().getSimpleName() + ":" + t.getMessage();
        }
    }

    /**
     * Verifies the version 8 world snapshot entity variant/owner/leash fields on the smoke world's
     * pig (id 1001: cold variant, size 3, owner/flags and leash holder 1) and zombie (id 1002:
     * delayed leash point).
     */
    public static String probeSnapshotVariants() {
        try {
            Minecraft mc = Minecraft.getInstance();
            if (mc == null || mc.level == null) return "ok=false no-level";
            List<String> bad = new ArrayList<>();
            Entity pigEntity = mc.level.getEntity(1001);
            boolean pigVariantOk = false;
            String pigVariant = "-";
            boolean pigLeashOk = false;
            String pigLeash = "-";
            if (pigEntity instanceof Pig pig) {
                Holder<PigVariant> holder = pig.getVariant();
                pigVariant = holder != null ? String.valueOf(holder.getRegisteredName()) : "null";
                pigVariantOk = holder != null && "minecraft:cold".equals(holder.getRegisteredName())
                    && pig.horizon$variant == 2
                    && "minecraft:cold".equals(pig.horizon$variantId)
                    && pig.horizon$size == 3
                    && pig.horizon$owner != null
                    && pig.horizon$owner.equals(UUID.fromString("8667ba71-b85a-4004-af54-457a9734eed7"))
                    && pig.horizon$tame && pig.horizon$sitting && !pig.horizon$sheared;
                check(bad, "pig-variant", pigVariantOk);
                Leashable leash = pig;
                Entity leashHolder = leash.getLeashHolder();
                pigLeash = (leash.isLeashed() ? "leashed" : "unleashed")
                    + ":" + (leashHolder != null ? leashHolder.getId() : -1);
                pigLeashOk = leash.isLeashed() && leash.getLeashData() != null
                    && leashHolder != null && leashHolder.getId() == 1
                    && pig.horizon$leashHolder == 1
                    && !pig.horizon$hasDelayedLeash;
                check(bad, "pig-leash", pigLeashOk);
            } else {
                bad.add("pig-missing");
            }
            Entity zombieEntity = mc.level.getEntity(1002);
            boolean delayedLeashOk = zombieEntity != null
                && zombieEntity.horizon$hasDelayedLeash
                && zombieEntity.horizon$leashX == 150.0
                && zombieEntity.horizon$leashY == 64.0
                && zombieEntity.horizon$leashZ == -200.0;
            check(bad, "zombie-delayed-leash", delayedLeashOk);
            if (!bad.isEmpty()) return "ok=false bad=" + String.join(",", bad);
            return "ok=true pigVariant=" + pigVariant + " pigSize=" + pigEntity.horizon$size
                + " pigLeash=" + pigLeash + " zombieDelayedLeash=true";
        } catch (Throwable t) {
            return "ok=false error=" + t.getClass().getSimpleName() + ":" + t.getMessage();
        }
    }

    /** Verifies HorizonEntityFactory maps the variant entity ids to the expected facade classes. */
    public static String probeVariantFactory() {
        try {
            List<String> bad = new ArrayList<>();
            checkFactory(bad, "minecraft:axolotl", Axolotl.class);
            checkFactory(bad, "minecraft:cat", Cat.class);
            checkFactory(bad, "minecraft:wolf", Wolf.class);
            checkFactory(bad, "minecraft:frog", Frog.class);
            checkFactory(bad, "minecraft:pig", Pig.class);
            checkFactory(bad, "minecraft:cow", Cow.class);
            checkFactory(bad, "minecraft:chicken", Chicken.class);
            checkFactory(bad, "minecraft:mooshroom", MushroomCow.class);
            checkFactory(bad, "minecraft:painting", Painting.class);
            checkFactory(bad, "minecraft:villager", Villager.class);
            checkFactory(bad, "minecraft:zombie_villager", ZombieVillager.class);
            checkFactory(bad, "minecraft:horse", Horse.class);
            checkFactory(bad, "minecraft:llama", Llama.class);
            checkFactory(bad, "minecraft:parrot", Parrot.class);
            checkFactory(bad, "minecraft:salmon", Salmon.class);
            checkFactory(bad, "minecraft:rabbit", Rabbit.class);
            checkFactory(bad, "minecraft:fox", Fox.class);
            checkFactory(bad, "minecraft:tropical_fish", TropicalFish.class);
            checkFactory(bad, "minecraft:panda", Panda.class);
            checkFactory(bad, "minecraft:sheep", Sheep.class);
            checkFactory(bad, "minecraft:slime", Slime.class);
            checkFactory(bad, "minecraft:magma_cube", MagmaCube.class);
            checkFactory(bad, "minecraft:creeper", Creeper.class);
            checkFactory(bad, "minecraft:iron_golem", IronGolem.class);
            if (!bad.isEmpty()) return "ok=false bad=" + String.join(",", bad);
            return "ok=true factory=24";
        } catch (Throwable t) {
            return "ok=false error=" + t.getClass().getSimpleName() + ":" + t.getMessage();
        }
    }

    private static void checkFactory(List<String> bad, String id, Class<?> expected) {
        EntityType<Entity> type = new EntityType<>(id, 0.6F, 1.8F, 1.62F, MobCategory.MISC, false);
        Entity entity = HorizonEntityFactory.create(type, null);
        if (entity == null || !expected.isInstance(entity)) {
            bad.add(id + "=" + (entity == null ? "null" : entity.getClass().getSimpleName()));
        }
        Class<?> cls = HorizonEntityFactory.entityClass(id);
        if (cls != expected) bad.add(id + ".class=" + (cls == null ? "null" : cls.getSimpleName()));
    }
}
