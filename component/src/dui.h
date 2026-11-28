#pragma once
// dui.cpp's hooks for the rest of the shim; not part of the C ABI.
#include "stdafx.h"
// The window hosted elements are children of: set by ui.cpp once mdplay's window exists.
void mdplay_dui_parent(HWND wnd);
// Saves and destroys every hosted element and lets go of the fonts and the catalog.
void mdplay_dui_shutdown();
// foobar2000's UI configuration as mdplay answers it (user_interface_v3::get_config_manager): the
// colours, dark mode and fonts mdplay last told the shim (D-057).
ui_config_manager::ptr mdplay_config_manager_get();
