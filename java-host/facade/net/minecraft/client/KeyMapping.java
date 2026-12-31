package net.minecraft.client;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.HashMap;
import java.util.Map;

/** FACADE KeyMapping: vanilla's key bindings, their pressed state set by Horizon's input. */
public class KeyMapping implements Comparable<KeyMapping> {
    private static final Map<String, KeyMapping> ALL = new HashMap<>();
    private static final Map<InputConstants.Key, KeyMapping> MAP = new HashMap<>();
    private final String name;
    private final InputConstants.Key defaultKey;
    private final String category;
    private InputConstants.Key key;
    private boolean isDown;
    private int clickCount;

    public KeyMapping(String name, int keyCode, String category) { this(name, InputConstants.Type.KEYSYM, keyCode, category); }
    public KeyMapping(String name, InputConstants.Type type, int keyCode, String category) {
        this.name = name; this.key = type.getOrCreate(keyCode); this.defaultKey = this.key; this.category = category;
        ALL.put(name, this);
        MAP.put(this.key, this);
    }
    /** Vanilla's key-state helpers used by Tweakeroo's hold tweaks (KeyMapping.set / click). */
    public static void set(InputConstants.Key key, boolean down) {
        KeyMapping mapping = MAP.get(key);
        if (mapping != null) mapping.setDown(down);
    }
    public static void click(InputConstants.Key key) {
        KeyMapping mapping = MAP.get(key);
        if (mapping != null) ++mapping.clickCount;
    }
    public static KeyMapping get(String name) { return ALL.get(name); }
    public boolean isDown() { return this.isDown; }
    public void setDown(boolean d) { this.isDown = d; }
    public boolean consumeClick() { if (this.clickCount == 0) return false; this.clickCount--; return true; }
    public String getName() { return this.name; }
    public String getCategory() { return this.category; }
    public InputConstants.Key getDefaultKey() { return this.defaultKey; }
    public void setKey(InputConstants.Key k) { this.key = k; }
    public String saveString() { return this.key.getName(); }
    public boolean isUnbound() { return this.key.equals(InputConstants.UNKNOWN); }
    public boolean matches(int keysym, int scancode) {
        return keysym == InputConstants.UNKNOWN.getValue() ? this.key.getType() == InputConstants.Type.SCANCODE && this.key.getValue() == scancode
            : this.key.getType() == InputConstants.Type.KEYSYM && this.key.getValue() == keysym;
    }
    public boolean matchesMouse(int button) { return this.key.getType() == InputConstants.Type.MOUSE && this.key.getValue() == button; }
    @Override public int compareTo(KeyMapping o) { return this.name.compareTo(o.name); }
}
