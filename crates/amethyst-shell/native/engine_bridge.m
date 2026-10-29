/*
 * The input bridge, in place of Amethyst's input_bridge_v3.m: Pojav's controls, gestures,
 * keyboard, mouse and gamepad call CallbackBridge_*, and these hand the input to the game
 * (amethyst_engine_* in engine.h) instead of to LWJGL's GLFW. Everything runs on the main
 * thread, where the game's frames run too.
 */

#import <UIKit/UIKit.h>
#import "PLLogOutputView.h"
#import "MinecraftOptionUtils.h"
#import "SurfaceViewController.h"

#include "glfw_keycodes.h"
#include "engine.h"
#include "ios_uikit_bridge.h"
#include "utils.h"

// The pointer as the game last saw it (menus), and the last absolute touch (looking).
static double lastTouchX, lastTouchY;

void amethyst_set_grabbing(bool grabbing) {
    // Called from inside the game's frame: change the controls after it, as Pojav does.
    dispatch_async(dispatch_get_main_queue(), ^{
        isGrabbing = grabbing;
        if (grabbing) {
            [MinecraftOptionUtils.sharedInstance updateMCGuiScale];
        }
        UIViewController *vc = UIWindow.mainWindow.rootViewController;
        if ([vc isKindOfClass:SurfaceViewController.class]) {
            [(SurfaceViewController *)vc updateGrabState];
        }
    });
}

// From Amethyst's main_hook.m: a thread that crashes shows the log and waits for the player.
void handle_fatal_exit(int code) {
    if (NSThread.isMainThread) {
        return;
    }
    if (![PLLogOutputView handleExitCode:code]) {
        return;
    }
    if (fatalExitGroup != nil) {
        // Likely other threads are crashing, put them to sleep
        sleep(INT_MAX);
    }
    fatalExitGroup = dispatch_group_create();
    dispatch_group_enter(fatalExitGroup);
    dispatch_group_wait(fatalExitGroup, DISPATCH_TIME_FOREVER);
}

void closeGLFWWindow() {
    NSLog(@"Closing the game");
    exit(-1);
}

const int hotbarKeys[9] = {
    GLFW_KEY_1, GLFW_KEY_2, GLFW_KEY_3,
    GLFW_KEY_4, GLFW_KEY_5, GLFW_KEY_6,
    GLFW_KEY_7, GLFW_KEY_8, GLFW_KEY_9
};
int mcscale(CGFloat input) {
    return (int)((guiScale * input)/resolutionScale);
}
int callback_SurfaceViewController_touchHotbar(CGFloat x, CGFloat y) {
    if (!isGrabbing) {
        return -1;
    }

    int barHeight = mcscale(20);
    int barY = physicalHeight - barHeight;
    if (y < barY) return -1;

    int barWidth = mcscale(180);
    int barX = (physicalWidth / 2) - (barWidth / 2);
    if (x < barX || x >= barX + barWidth) return -1;

    return hotbarKeys[(int) MathUtils_map(x, barX, barX + barWidth, 0, 9)];
}

void CallbackBridge_nativeSetInputReady(BOOL inputReady) {
    isInputReady = inputReady;
}

BOOL CallbackBridge_nativeSendChar(jchar codepoint) {
    amethyst_engine_char(codepoint);
    return YES;
}

BOOL CallbackBridge_nativeSendCharMods(jchar codepoint, int mods) {
    // Hardware keys send both this and the plain character: the game takes the plain one.
    return YES;
}

void CallbackBridge_nativeSendCursorPos(char event, CGFloat x, CGFloat y) {
    switch (event) {
        case ACTION_DOWN:
        case ACTION_UP:
            lastTouchX = x;
            lastTouchY = y;
            if (!isGrabbing) {
                cursorX = x;
                cursorY = y;
                amethyst_engine_cursor(cursorX, cursorY);
            }
            break;

        case ACTION_MOVE:
            if (isGrabbing) {
                amethyst_engine_motion(x - lastTouchX, y - lastTouchY);
            } else {
                cursorX = x;
                cursorY = y;
                amethyst_engine_cursor(cursorX, cursorY);
            }
            lastTouchX = x;
            lastTouchY = y;
            break;

        case ACTION_MOVE_MOTION:
            if (isGrabbing) {
                amethyst_engine_motion(x, y);
            } else {
                cursorX = clamp(cursorX + x, 0, windowWidth);
                cursorY = clamp(cursorY + y, 0, windowHeight);
                amethyst_engine_cursor(cursorX, cursorY);
            }
            break;
    }
}

void CallbackBridge_nativeSendKey(int key, int scancode, int action, int mods) {
    amethyst_engine_key(key, action != 0);
}

void CallbackBridge_nativeSendMouseButton(int button, int action, int mods) {
    // The game knows left, right and middle (GLFW's 0, 1, 2).
    if (button >= GLFW_MOUSE_BUTTON_LEFT && button <= GLFW_MOUSE_BUTTON_MIDDLE) {
        amethyst_engine_mouse_button(button, action != 0);
    }
}

void CallbackBridge_nativeSendScreenSize(int width, int height) {
    windowWidth = width;
    windowHeight = height;
    if (width > 0 && height > 0) {
        amethyst_engine_resize(width, height);
    }
}

void CallbackBridge_nativeSendScroll(CGFloat xoffset, CGFloat yoffset) {
    // Pojav sends a wheel as the same offset on both axes (MC-121772): the game scrolls on y.
    amethyst_engine_scroll(0, yoffset);
}

void CallbackBridge_pauseGameIfNeed() {
    if (isGrabbing) {
        CallbackBridge_nativeSendKey(GLFW_KEY_ESCAPE, 0, 1, 0);
        CallbackBridge_nativeSendKey(GLFW_KEY_ESCAPE, 0, 0, 0);
    }
}
