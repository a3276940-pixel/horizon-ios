package dev.horizonlab.parity;

import com.google.gson.*;
import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.client.gui.screens.inventory.ContainerScreen;
import net.minecraft.core.NonNullList;
import net.minecraft.world.SimpleContainer;
import net.minecraft.world.inventory.*;

/** The actual 1.21.5 AbstractContainerScreen.getHoveredSlot, including its padded boundaries. */
public final class VanillaSlotHoverOracle {
    static Object unsafe;
    static Method allocate;

    @SuppressWarnings("unchecked")
    static <T> T alloc(Class<T> type) throws Exception {
        return (T) allocate.invoke(unsafe, type);
    }

    static void put(Object target, Class<?> owner, String name, Object value) throws Exception {
        Field f = owner.getDeclaredField(name);
        long offset = (long) unsafe.getClass().getMethod("objectFieldOffset", Field.class).invoke(unsafe, f);
        Class<?> t = f.getType();
        String setter = t == int.class ? "putInt" : t == boolean.class ? "putBoolean" : "putObject";
        Class<?> param = t.isPrimitive() ? t : Object.class;
        unsafe.getClass().getMethod(setter, Object.class, long.class, param).invoke(unsafe, target, offset, value);
    }

    public static final class Chest extends ContainerScreen {
        Chest() { super(null, null, null); }
    }

    public static void main(String[] args) throws Exception {
        ParityData.init();
        Class<?> u = Class.forName("sun.misc.Unsafe");
        Field field = u.getDeclaredField("theUnsafe");
        field.setAccessible(true);
        unsafe = field.get(null);
        allocate = u.getMethod("allocateInstance", Class.class);
        Method hovered = AbstractContainerScreen.class.getDeclaredMethod("getHoveredSlot", double.class, double.class);
        hovered.setAccessible(true);
        try (var out = new PrintWriter(Files.newBufferedWriter(Path.of(args[1])))) {
            for (String line : Files.readAllLines(Path.of(args[0]))) {
                JsonObject c = JsonParser.parseString(line).getAsJsonObject();
                var screen = alloc(Chest.class);
                var menu = alloc(ChestMenu.class);
                NonNullList<Slot> slots = NonNullList.create();
                for (var entry : c.getAsJsonArray("slots")) {
                    var s = entry.getAsJsonArray();
                    Slot slot = new Slot(new SimpleContainer(1), 0, s.get(1).getAsInt(), s.get(2).getAsInt());
                    slot.index = s.get(0).getAsInt();
                    slots.add(slot);
                }
                put(menu, AbstractContainerMenu.class, "slots", slots);
                put(screen, AbstractContainerScreen.class, "menu", menu);
                for (var point : c.getAsJsonArray("points")) {
                    var p = point.getAsJsonArray();
                    Slot slot = (Slot) hovered.invoke(screen, p.get(0).getAsDouble(), p.get(1).getAsDouble());
                    out.println(slot == null ? -1 : slot.index);
                }
            }
        }
    }
}
