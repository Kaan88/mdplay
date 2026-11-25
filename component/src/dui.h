#pragma once
// dui.cpp's hooks for the rest of the shim; not part of the C ABI.
#include <windows.h>
// The window hosted elements are children of: set by ui.cpp once mdplay's window exists.
void mdplay_dui_parent(HWND wnd);
// Saves and destroys every hosted element and lets go of the fonts and the catalog.
void mdplay_dui_shutdown();
