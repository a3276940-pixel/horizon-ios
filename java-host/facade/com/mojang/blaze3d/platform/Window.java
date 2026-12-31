package com.mojang.blaze3d.platform;

/** FACADE Window: sizes come from Horizon's window. */
public final class Window {
    public int horizonWidth = 1708, horizonHeight = 960;
    public double horizonGuiScale = 2.0;
    /** Horizon's own GUI size (its HUD batch), so the mods lay out exactly where Horizon draws. */
    public int horizonGuiWidth = 854, horizonGuiHeight = 480;
    public Window(WindowEventHandler h, ScreenManager m, DisplayData d, String pref, String title) {}
    public long getWindow() { return 1L; }
    public int getScreenWidth() { return horizonWidth; }
    public int getScreenHeight() { return horizonHeight; }
    public int getWidth() { return horizonWidth; }
    public int getHeight() { return horizonHeight; }
    public double getGuiScale() { return horizonGuiScale; }
    public int getGuiScaledWidth() { return horizonGuiWidth; }
    public int getGuiScaledHeight() { return horizonGuiHeight; }
}
