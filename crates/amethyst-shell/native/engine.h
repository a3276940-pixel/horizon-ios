#pragma once

// The game this app runs, as the Rust side of amethyst-shell exports it (src/lib.rs): the
// shell starts it in its GameSurfaceView, calls a frame per display link tick and hands it
// the input Pojav's controls make (GLFW key codes, mouse buttons 0-2, pixels).

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

bool amethyst_engine_launch(int argc, const char **argv, void *view, uint32_t width,
    uint32_t height, float scale, char *error, size_t error_len);
bool amethyst_engine_frame(void);
void amethyst_engine_resize(uint32_t width, uint32_t height);
void amethyst_engine_key(int glfw_key, bool pressed);
void amethyst_engine_char(uint32_t codepoint);
void amethyst_engine_mouse_button(int button, bool pressed);
void amethyst_engine_cursor(float x, float y);
void amethyst_engine_motion(float dx, float dy);
void amethyst_engine_scroll(float dx, float dy);

// engine_bridge.m, for the game: it took (true) or released the pointer.
void amethyst_set_grabbing(bool grabbing);
