package dev.horizonlab.parity;

import com.google.gson.*;
import java.io.*;
import java.lang.reflect.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.inventory.*;
import net.minecraft.client.gui.screens.recipebook.*;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.NonNullList;
import net.minecraft.world.SimpleContainer;
import net.minecraft.world.entity.player.Abilities;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.*;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

/**
 * 1.21.5 container-screen mouse handling oracle.
 *
 * <p>Drives the real 1.21.5 {@code AbstractContainerScreen.mouseClicked(double,
 * double, int)} / {@code mouseReleased(double, double, int)} of
 * ContainerScreen, HopperScreen, ShulkerBoxScreen and BeaconScreen, records
 * every {@code slotClicked(Slot, int, int, ClickType)} call, and checks the
 * real 5-argument {@code hasClickedOutside(double, double, int, int, int)} of
 * those screens, MerchantScreen and the recipe-book screens (InventoryScreen,
 * CraftingScreen, FurnaceScreen) with their RecipeBookComponent visibility and
 * selected tab hover.
 *
 * <p>1.21.5 differences from 26.3: the menu input enum is
 * {@code net.minecraft.world.inventory.ClickType} (not {@code ContainerInput}),
 * mouse events are direct {@code (x, y, button)} calls (no
 * {@code MouseButtonEvent}/{@code MouseButtonInfo}), and the fixture's legacy
 * button ids are mapped to 1.21.5 GLFW button ids (1=left -> 0, 3=right -> 1,
 * 2=middle -> 2).  The output still records the 1.21.5 click button (0/1/2).
 *
 * <p><b>Shift limitation:</b> 1.21.5 reads the physical modifier keys through
 * {@code InputConstants.isKeyDown(Minecraft.getInstance().getWindow().getWindow(),
 * 340/344)} (GLFW key state), not from the event.  The oracle therefore
 * creates a hidden GLFW window for the stand-in Minecraft window, so Shift is
 * not held and only non-Shift cases are reproducible headlessly; the fixture's
 * modifier field ([4]) is ignored.  A display/Xvfb is required for GLFW.
 * Double-click timing is not represented in the fixture either: the screen's
 * {@code lastClickSlot} is cleared before each event so events model
 * clicks more than 250 ms apart (no double-click), as the harness does.
 */
public final class VanillaContainerScreenOracle {
    static Object unsafe;
    static Method allocate;
    static long glfwWindow;
    static final StringBuilder clicks = new StringBuilder();

    @SuppressWarnings("unchecked")
    static <T> T alloc(Class<T> type) throws Exception {
        return (T) allocate.invoke(unsafe, type);
    }

    static void put(Object target, Class<?> owner, String name, Object value) throws Exception {
        Field f = owner.getDeclaredField(name);
        long offset = (long) unsafe.getClass().getMethod("objectFieldOffset", Field.class).invoke(unsafe, f);
        Class<?> t = f.getType();
        String setter = t == int.class ? "putInt" : t == boolean.class ? "putBoolean"
            : t == long.class ? "putLong" : "putObject";
        Class<?> param = t.isPrimitive() ? t : Object.class;
        unsafe.getClass().getMethod(setter, Object.class, long.class, param).invoke(unsafe, target, offset, value);
    }

    static void record(int slotId, int button, ClickType input) {
        clicks.append(" click ").append(slotId).append(' ').append(button).append(' ').append(input.name());
    }

    /** Fixture button ids (1=left, 3=right, 2=middle) to 1.21.5 GLFW button ids. */
    static int button(int fixtureButton) {
        return switch (fixtureButton) {
            case 1 -> 0; // GLFW_MOUSE_BUTTON_LEFT
            case 3 -> 1; // GLFW_MOUSE_BUTTON_RIGHT
            case 2 -> 2; // GLFW_MOUSE_BUTTON_MIDDLE
            default -> throw new IllegalArgumentException("unknown fixture mouse button: " + fixtureButton);
        };
    }

    // The screens with slotClicked recording what the real mouse handling sends.
    public static final class Chest extends ContainerScreen {
        Chest() { super(null, null, null); }
        @Override protected void slotClicked(Slot slot, int slotId, int button, ClickType input) { record(slotId, button, input); }
    }

    public static final class Hopper extends HopperScreen {
        Hopper() { super(null, null, null); }
        @Override protected void slotClicked(Slot slot, int slotId, int button, ClickType input) { record(slotId, button, input); }
    }

    public static final class Shulker extends ShulkerBoxScreen {
        Shulker() { super(null, null, null); }
        @Override protected void slotClicked(Slot slot, int slotId, int button, ClickType input) { record(slotId, button, input); }
    }

    public static final class Beacon extends BeaconScreen {
        Beacon() { super(null, null, null); }
        @Override protected void slotClicked(Slot slot, int slotId, int button, ClickType input) { record(slotId, button, input); }
    }

    static AbstractContainerScreen<?> screen(String kind) throws Exception {
        return switch (kind) {
            case "chest" -> alloc(Chest.class);
            case "hopper" -> alloc(Hopper.class);
            case "shulker" -> alloc(Shulker.class);
            case "beacon" -> alloc(Beacon.class);
            case "merchant" -> alloc(MerchantScreen.class);
            case "inventory" -> alloc(InventoryScreen.class);
            case "crafting" -> alloc(CraftingScreen.class);
            case "furnace" -> alloc(FurnaceScreen.class);
            default -> throw new IllegalArgumentException(kind);
        };
    }

    /** A hidden GLFW window handle so 1.21.5's physical Shift lookup can run (returns not-held). */
    static void installWindow(Minecraft shell) throws Exception {
        if (!org.lwjgl.glfw.GLFW.glfwInit()) {
            throw new IllegalStateException("GLFW init failed: 1.21.5 container-screen input reads physical "
                + "key state (Shift) through GLFW; run with a display/Xvfb (non-Shift cases only)");
        }
        org.lwjgl.glfw.GLFW.glfwDefaultWindowHints();
        org.lwjgl.glfw.GLFW.glfwWindowHint(org.lwjgl.glfw.GLFW.GLFW_VISIBLE, org.lwjgl.glfw.GLFW.GLFW_FALSE);
        glfwWindow = org.lwjgl.glfw.GLFW.glfwCreateWindow(1, 1, "horizon-container-screen-oracle", 0L, 0L);
        if (glfwWindow == 0L) {
            throw new IllegalStateException("GLFW hidden window creation failed");
        }
        com.mojang.blaze3d.platform.Window window =
            alloc(com.mojang.blaze3d.platform.Window.class);
        put(window, com.mojang.blaze3d.platform.Window.class, "window", glfwWindow);
        put(shell, Minecraft.class, "window", window);
    }

    public static void main(String[] args) throws Exception {
        ParityData.init();
        var u = Class.forName("sun.misc.Unsafe");
        Field theUnsafe = u.getDeclaredField("theUnsafe");
        theUnsafe.setAccessible(true);
        unsafe = theUnsafe.get(null);
        allocate = u.getMethod("allocateInstance", Class.class);
        Minecraft shell = alloc(Minecraft.class);
        put(shell, Minecraft.class, "fixerUpper", net.minecraft.util.datafix.DataFixers.getDataFixer());
        Field instance = Minecraft.class.getDeclaredField("instance");
        instance.setAccessible(true);
        instance.set(null, shell);
        Options options = new Options(shell, Files.createTempDirectory("opts").toFile());
        put(shell, Minecraft.class, "options", options);
        installWindow(shell);
        Method outside = AbstractContainerScreen.class.getDeclaredMethod(
            "hasClickedOutside", double.class, double.class, int.class, int.class, int.class);
        outside.setAccessible(true);
        Method hovered = AbstractContainerScreen.class.getDeclaredMethod("getHoveredSlot", double.class, double.class);
        hovered.setAccessible(true);
        Field carried = AbstractContainerMenu.class.getDeclaredField("carried");
        carried.setAccessible(true);
        try (var out = new PrintWriter(Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8));
             var lines = Files.lines(Path.of(args[0]))) {
            int n = 0;
            for (var line : (Iterable<String>) lines::iterator) {
                var c = JsonParser.parseString(line).getAsJsonObject();
                out.println("== " + n++);
                // mouseClicked's keyPickItem test asks the player whether it has
                // infinite materials (Player.hasInfiniteMaterials: the abilities'
                // instabuild), so the shell gets a player with just those.
                var player = alloc(LocalPlayer.class);
                var abilities = new Abilities();
                abilities.instabuild = c.has("creative") && c.get("creative").getAsBoolean();
                put(player, Player.class, "abilities", abilities);
                put(shell, Minecraft.class, "player", player);
                String kind = c.get("kind").getAsString();
                var screen = screen(kind);
                var image = c.getAsJsonArray("image");
                put(screen, AbstractContainerScreen.class, "leftPos", image.get(0).getAsInt());
                put(screen, AbstractContainerScreen.class, "topPos", image.get(1).getAsInt());
                put(screen, AbstractContainerScreen.class, "imageWidth", image.get(2).getAsInt());
                put(screen, AbstractContainerScreen.class, "imageHeight", image.get(3).getAsInt());
                put(screen, Screen.class, "minecraft", shell);
                put(screen, Screen.class, "children", new ArrayList<>());
                put(screen, AbstractContainerScreen.class, "quickCraftSlots", new HashSet<Slot>());
                put(screen, AbstractContainerScreen.class, "lastQuickMoved", ItemStack.EMPTY);
                if (c.has("book")) {
                    var book = c.getAsJsonArray("book");
                    var component = alloc(CraftingRecipeBookComponent.class);
                    put(component, RecipeBookComponent.class, "visible", book.get(0).getAsBoolean());
                    var tab = alloc(RecipeBookTabButton.class);
                    put(tab, net.minecraft.client.gui.components.AbstractWidget.class, "isHovered", book.get(1).getAsBoolean());
                    put(component, RecipeBookComponent.class, "selectedTab", tab);
                    put(screen, AbstractRecipeBookScreen.class, "recipeBookComponent", component);
                }
                var menu = alloc(ChestMenu.class);
                NonNullList<Slot> slots = NonNullList.create();
                var pos = c.getAsJsonArray("slot");
                var slot = new Slot(new SimpleContainer(1), 0, pos.get(0).getAsInt(), pos.get(1).getAsInt());
                slot.index = 7;
                slots.add(slot);
                put(menu, AbstractContainerMenu.class, "slots", slots);
                carried.set(menu, ItemStack.EMPTY);
                put(screen, AbstractContainerScreen.class, "menu", menu);
                int left = image.get(0).getAsInt(), top = image.get(1).getAsInt();
                for (var e : c.getAsJsonArray("events")) {
                    var ev = e.getAsJsonArray();
                    String name = ev.get(0).getAsString();
                    double x = ev.get(1).getAsDouble(), y = ev.get(2).getAsDouble();
                    boolean point = name.equals("point");
                    int clickButton = point ? 0 : button(ev.get(3).getAsInt());
                    var sb = new StringBuilder(name);
                    sb.append(' ').append(outside.invoke(screen, x, y, left, top, clickButton));
                    if (!point) {
                        sb.append(' ').append(hovered.invoke(screen, x, y) != null);
                        carried.set(menu, ev.get(5).getAsBoolean() ? new ItemStack(Items.STONE, 5) : ItemStack.EMPTY);
                        // Model non-double clicks: clear the previous-click slot so
                        // Util.getMillis() cannot make a fast replay a double click.
                        put(screen, AbstractContainerScreen.class, "lastClickSlot", null);
                        clicks.setLength(0);
                        if (name.equals("press")) {
                            screen.mouseClicked(x, y, clickButton);
                        } else {
                            screen.mouseReleased(x, y, clickButton);
                        }
                        sb.append(clicks);
                    }
                    out.println(sb);
                }
            }
        } finally {
            if (glfwWindow != 0L) {
                org.lwjgl.glfw.GLFW.glfwDestroyWindow(glfwWindow);
            }
        }
        System.exit(0);
    }
}
