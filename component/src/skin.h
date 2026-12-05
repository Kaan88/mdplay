#pragma once
// skin.cpp's hooks for dui.cpp (D-160); not part of the C ABI. Main thread only.
#include "stdafx.h"

// The colours and sizes the controls are drawn with, as COLORREFs and pixels.
struct skin_look {
	bool on = false;
	bool dark = false;
	COLORREF text = 0, back = 0, accent = 0, selection = 0;
	COLORREF field = 0, line = 0, hover = 0, muted = 0;
	int row_px = 0;
};

// An element's window was made: its controls are drawn as mdplay's while the look is on.
void skin_attach(HWND root);
// Before an element's window is destroyed: everything skin.cpp changed in it is put back.
void skin_detach(HWND root);
// The element was placed or shown: controls it made since are taken in.
void skin_rewalk(HWND root);
// A new look, or the same one after a theme change cycle (D-057): while on, the themes are set
// again over what the elements' dark mode hooks just set. Returns true when the controls were let
// go (on to off): the caller then runs a colours change, so each element and its dark mode hooks
// set their own looks again.
bool skin_set(const skin_look& look);
// Every element let go (mdplay's shutdown).
void skin_shutdown();
