// Hosted elements' controls drawn as mdplay's own (D-160), without changing any element's code.
// Each element's window and its descendants are walked; a control is taken by its window class
// and style (pure.h's skin_classify), never by an element's control id, and left alone when it is
// something else or something the element draws itself. What is done, all through comctl32's
// window subclassing (SetWindowSubclass), every procedure guarded so nothing unwinds into Windows:
//   - push buttons are painted by mdplay (mdp_ui_skin_button: the toolkit's push button in the
//     look's palette) with their hover, press, focus, disabled and default states;
//   - edit boxes get mdplay's edge over their own (1 px, the accent while they have the keyboard)
//     and the field's colours, from their parent's WM_CTLCOLOREDIT;
//   - tree and list views get mdplay's row height (trees), a selected row and a row under the
//     pointer filled across in mdplay's colours, and no dotted focus rectangle, from their
//     parent's NM_CUSTOMDRAW (a control the element custom-draws itself is left to it);
//   - static texts, check boxes and radio buttons are coloured on the element's background;
//   - every kind is given the Windows theme of mdplay's scheme (DarkMode_Explorer and
//     DarkMode_CFD, or the light ones), the scroll bars with it;
//   - focus rectangles are hidden until a key that moves the keyboard (WM_UPDATEUISTATE).
// Controls made later are found again when the element tells its parent (WM_PARENTNOTIFY) and at
// each place: never by a timer. Every subclass is removed and every change taken back before an
// element is destroyed, when the look turns off, and at shutdown. uxtheme is loaded by name, and
// each of its calls is optional: on a system without it (Wine) the themes are simply not set.
#include "stdafx.h"
#include "mdplay_abi.h"
#include "pure.h"
#include "skin.h"
#include <commctrl.h>
#include <windowsx.h>
#include <algorithm>
#include <unordered_map>
#include <vector>

static_assert(k_btn_hot == MDP_BTN_HOT && k_btn_pressed == MDP_BTN_PRESSED &&
                  k_btn_focused == MDP_BTN_FOCUSED && k_btn_disabled == MDP_BTN_DISABLED &&
                  k_btn_default == MDP_BTN_DEFAULT,
              "pure.h and mdplay_abi.h disagree");

namespace {

constexpr UINT_PTR k_id = 0x6D64706C;  // 'mdpl'

struct ctl {
	HWND root = nullptr;
	skin_kind kind = skin_kind::none;
	bool is_root = false;
	// Answers its children's WM_CTLCOLOR* and NM_CUSTOMDRAW.
	bool parent = false;
	bool themed = false;
	// A push button: the pointer is over it. A tree or list: the row under it.
	bool hot = false;
	void* hot_item = nullptr;
	// A tree or list the element custom-draws itself: left to it.
	bool element_draws = false;
	// A tree's row height before mdplay set one, and what it set (0: none).
	int height_orig = 0, height_set = 0;
	// The root: a walk is posted and not yet run.
	bool walk_posted = false;
};

std::unordered_map<HWND, ctl> g_ctls;
std::vector<HWND> g_roots;
skin_look g_look;
HBRUSH g_back = nullptr, g_field = nullptr;
UINT g_walk_msg = 0;

// ---- uxtheme, optional ------------------------------------------------------------------------
using set_theme_fn = HRESULT(WINAPI*)(HWND, LPCWSTR, LPCWSTR);
using allow_dark_fn = BOOL(WINAPI*)(HWND, BOOL);
using parent_back_fn = HRESULT(WINAPI*)(HWND, HDC, const RECT*);
set_theme_fn g_set_theme = nullptr;
parent_back_fn g_parent_back = nullptr;
allow_dark_fn g_allow_dark = nullptr;
bool g_ux_loaded = false;

// Windows 10 1809 (build 17763) or later, and not Wine: only there is uxtheme's ordinal 133
// AllowDarkModeForWindow.
bool dark_ordinals_known() {
	HMODULE nt = GetModuleHandleW(L"ntdll.dll");
	if (!nt || GetProcAddress(nt, "wine_get_version")) return false;
	using rtl_fn = LONG(WINAPI*)(OSVERSIONINFOW*);
	auto rtl = reinterpret_cast<rtl_fn>(GetProcAddress(nt, "RtlGetVersion"));
	if (!rtl) return false;
	OSVERSIONINFOW v = {};
	v.dwOSVersionInfoSize = sizeof(v);
	if (rtl(&v) != 0) return false;
	return v.dwMajorVersion > 10 || (v.dwMajorVersion == 10 && v.dwBuildNumber >= 17763);
}

void ux_load() {
	if (g_ux_loaded) return;
	g_ux_loaded = true;
	HMODULE ux = LoadLibraryExW(L"uxtheme.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
	if (!ux) return;
	g_set_theme = reinterpret_cast<set_theme_fn>(GetProcAddress(ux, "SetWindowTheme"));
	g_parent_back = reinterpret_cast<parent_back_fn>(GetProcAddress(ux, "DrawThemeParentBackground"));
	if (dark_ordinals_known())
		g_allow_dark = reinterpret_cast<allow_dark_fn>(GetProcAddress(ux, MAKEINTRESOURCEA(133)));
}

HBRUSH brush_for(COLORREF c) {
	return c == g_look.field ? g_field : g_back;
}

LRESULT CALLBACK skin_proc(HWND, UINT, WPARAM, LPARAM, UINT_PTR, DWORD_PTR);

ctl* find(HWND w) {
	auto it = g_ctls.find(w);
	return it == g_ctls.end() ? nullptr : &it->second;
}

// ---- what is set on a control, and taken back ---------------------------------------------------
void theme(HWND w, ctl& c) {
	ux_load();
	if (!g_set_theme) return;
	const bool dark = g_look.dark;
	const wchar_t* name = nullptr;
	switch (c.kind) {
	case skin_kind::push:
		// Drawn by mdplay: no theme, so Windows runs no hover animation of its own under it.
		name = L"";
		break;
	case skin_kind::edit:
		// A box of several lines has scroll bars: Explorer's dark theme draws them dark, the
		// field theme does not.
		if (GetWindowLongPtrW(w, GWL_STYLE) & ES_MULTILINE) name = dark ? L"DarkMode_Explorer" : nullptr;
		else name = dark ? L"DarkMode_CFD" : nullptr;
		break;
	case skin_kind::combo:
		name = dark ? L"DarkMode_CFD" : nullptr;
		break;
	case skin_kind::button:
		name = dark ? L"DarkMode_Explorer" : nullptr;
		break;
	case skin_kind::tree:
	case skin_kind::list:
	case skin_kind::header:
	case skin_kind::scrollbar:
		name = dark ? L"DarkMode_Explorer" : L"Explorer";
		break;
	default:
		return;
	}
	if (g_allow_dark) g_allow_dark(w, dark ? TRUE : FALSE);
	// An empty pair turns the theme off; nullptr names give back the default.
	if (name && !*name) g_set_theme(w, L"", L"");
	else g_set_theme(w, name, nullptr);
	c.themed = true;
}

void unthemed(HWND w, ctl& c) {
	if (!c.themed) return;
	c.themed = false;
	if (g_allow_dark) g_allow_dark(w, FALSE);
	if (g_set_theme) g_set_theme(w, nullptr, nullptr);
}

void tree_height(HWND w, ctl& c) {
	if (c.kind != skin_kind::tree || g_look.row_px <= 0) return;
	const int now = TreeView_GetItemHeight(w);
	if (c.height_set != 0 && now == c.height_set) return;
	if (c.height_set == 0 || now != c.height_set) c.height_orig = now;
	TreeView_SetItemHeight(w, g_look.row_px);
	c.height_set = TreeView_GetItemHeight(w);
}

// Everything set on `w` taken back; the subclass stays (the caller removes it).
void let_go(HWND w, ctl& c) {
	unthemed(w, c);
	if (c.kind == skin_kind::tree && c.height_set != 0) {
		if (TreeView_GetItemHeight(w) == c.height_set && c.height_orig > 0)
			TreeView_SetItemHeight(w, c.height_orig);
		c.height_set = 0;
	}
	if (c.is_root) SendMessageW(w, WM_UPDATEUISTATE, MAKEWPARAM(UIS_CLEAR, UISF_HIDEFOCUS), 0);
}

void redraw(HWND w) {
	RedrawWindow(w, nullptr, nullptr, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
}

// ---- the walk ---------------------------------------------------------------------------------
ctl& record(HWND w, HWND root) {
	auto [it, made] = g_ctls.try_emplace(w);
	if (made) {
		it->second.root = root;
		SetWindowSubclass(w, skin_proc, k_id, 0);
	}
	return it->second;
}

void take(HWND root, HWND w) {
	wchar_t cls[64];
	if (!GetClassNameW(w, cls, 64)) return;
	const skin_kind k = skin_classify(cls, (uint32_t)GetWindowLongPtrW(w, GWL_STYLE));
	if (k == skin_kind::none) return;
	HWND parent = GetParent(w);
	if (parent) record(parent, root).parent = true;
	const bool known = find(w) != nullptr && find(w)->kind == k;
	ctl& c = record(w, root);
	if (known) return;
	c.kind = k;
	theme(w, c);
	tree_height(w, c);
	redraw(w);
}

BOOL CALLBACK take_one(HWND w, LPARAM root) {
	take(reinterpret_cast<HWND>(root), w);
	return TRUE;
}

void walk(HWND root) {
	if (!g_look.on || !root || !IsWindow(root)) return;
	ctl& r = record(root, root);
	if (!r.is_root) {
		r.is_root = true;
		r.parent = true;
		// No focus rectangle until a key (D-065's rule).
		SendMessageW(root, WM_UPDATEUISTATE, MAKEWPARAM(UIS_SET, UISF_HIDEFOCUS), 0);
	}
	EnumChildWindows(root, take_one, reinterpret_cast<LPARAM>(root));
}

// Every record of `root` let go and its subclass removed.
void release(HWND root) {
	std::vector<HWND> mine;
	for (auto& [w, c] : g_ctls)
		if (c.root == root) mine.push_back(w);
	for (HWND w : mine) {
		ctl* c = find(w);
		if (!c) continue;
		if (IsWindow(w)) {
			let_go(w, *c);
			RemoveWindowSubclass(w, skin_proc, k_id);
		}
		g_ctls.erase(w);
	}
	for (HWND w : mine)
		if (IsWindow(w)) redraw(w);
}

// ---- drawing ----------------------------------------------------------------------------------
uint32_t button_state(HWND w, const ctl& c) {
	const bool hide = (SendMessageW(w, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS) != 0;
	return skin_button_state((uint32_t)SendMessageW(w, BM_GETSTATE, 0, 0), c.hot,
	                         IsWindowEnabled(w) != FALSE, GetFocus() == w, hide);
}

bool still_push(HWND w) {
	const uint32_t style = (uint32_t)GetWindowLongPtrW(w, GWL_STYLE);
	return (style & 0xF) <= 1 && (style & 0xC0) == 0;
}

// The button drawn into `dc` by mdplay over what its parent draws behind it; false when it could
// not be (Windows then draws it).
bool paint_button(HWND w, HDC dc, const ctl& c) {
	RECT rc;
	if (!GetClientRect(w, &rc)) return false;
	const int W = rc.right - rc.left, H = rc.bottom - rc.top;
	if (W <= 0 || H <= 0) return true;
	if (W > 4096 || H > 4096) return false;
	wchar_t raw[256], label[256];
	const int n = GetWindowTextW(w, raw, 256);
	const size_t len = skin_label(raw, n > 0 ? (size_t)n : 0, label, 256);
	BITMAPINFO bi = {};
	bi.bmiHeader.biSize = sizeof(bi.bmiHeader);
	bi.bmiHeader.biWidth = W;
	bi.bmiHeader.biHeight = -H;
	bi.bmiHeader.biPlanes = 1;
	bi.bmiHeader.biBitCount = 32;
	bi.bmiHeader.biCompression = BI_RGB;
	void* bits = nullptr;
	HDC mem = CreateCompatibleDC(dc);
	HBITMAP bmp = mem ? CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &bits, nullptr, 0) : nullptr;
	if (!mem || !bmp || !bits) {
		if (bmp) DeleteObject(bmp);
		if (mem) DeleteDC(mem);
		return false;
	}
	HGDIOBJ was = SelectObject(mem, bmp);
	// What is behind the button: its parent's own background where uxtheme can ask for it (a
	// strip of another colour under a row of buttons), else the element's.
	FillRect(mem, &rc, g_back);
	ux_load();
	if (g_parent_back) g_parent_back(w, mem, &rc);
	GdiFlush();
	const size_t size = (size_t)W * (size_t)H * 4;
	auto* px = static_cast<uint8_t*>(bits);
	for (size_t i = 3; i < size; i += 4) px[i] = 255;
	const bool ok = mdp_ui_skin_button(px, size, W, H, reinterpret_cast<const uint16_t*>(label),
	                                   (int32_t)len, button_state(w, c)) != 0;
	if (ok) BitBlt(dc, 0, 0, W, H, mem, 0, 0, SRCCOPY);
	SelectObject(mem, was);
	DeleteObject(bmp);
	DeleteDC(mem);
	return ok;
}

// An edit box's edge, over the one Windows drew: 1 px of the line colour (the accent while it has
// the keyboard), the field's fill inside a 2 px edge, the background at the corners.
void edit_frame(HWND w) {
	const int e = skin_edge((uint32_t)GetWindowLongPtrW(w, GWL_STYLE),
	                        (uint32_t)GetWindowLongPtrW(w, GWL_EXSTYLE));
	if (e == 0) return;
	RECT r;
	if (!GetWindowRect(w, &r)) return;
	OffsetRect(&r, -r.left, -r.top);
	if (r.right < 4 || r.bottom < 4) return;
	HDC dc = GetWindowDC(w);
	if (!dc) return;
	const bool ro = (GetWindowLongPtrW(w, GWL_STYLE) & ES_READONLY) != 0;
	HBRUSH edge = CreateSolidBrush(GetFocus() == w && !ro ? g_look.accent : g_look.line);
	if (edge) {
		FrameRect(dc, &r, edge);
		DeleteObject(edge);
	}
	if (e >= 2) {
		RECT in = r;
		InflateRect(&in, -1, -1);
		FrameRect(dc, &in, ro ? g_back : g_field);
	}
	SetPixel(dc, r.left, r.top, g_look.back);
	SetPixel(dc, r.right - 1, r.top, g_look.back);
	SetPixel(dc, r.left, r.bottom - 1, g_look.back);
	SetPixel(dc, r.right - 1, r.bottom - 1, g_look.back);
	ReleaseDC(w, dc);
}

// A tree's or list's item about to be drawn: a selected row and the row under the pointer are
// filled across in mdplay's colours, and the control draws its text on that with no focus
// rectangle and no selection of its own.
LRESULT item_prepaint(NMCUSTOMDRAW* cd, const ctl& c) {
	const bool sel = (cd->uItemState & CDIS_SELECTED) != 0;
	// A list's row is kept as its index + 1, so row 0 is not null.
	const DWORD_PTR spec = c.kind == skin_kind::tree ? cd->dwItemSpec : cd->dwItemSpec + 1;
	const bool hot = (cd->uItemState & CDIS_HOT) != 0 ||
		(c.hot_item != nullptr && reinterpret_cast<void*>(spec) == c.hot_item);
	COLORREF fill = sel ? g_look.selection : hot ? g_look.hover : g_look.back;
	if (sel || hot) {
		HBRUSH b = CreateSolidBrush(fill);
		if (b) {
			FillRect(cd->hdc, &cd->rc, b);
			DeleteObject(b);
		}
	}
	if (c.kind == skin_kind::tree) {
		auto* tv = reinterpret_cast<NMTVCUSTOMDRAW*>(cd);
		tv->clrText = g_look.text;
		tv->clrTextBk = fill;
	} else {
		auto* lv = reinterpret_cast<NMLVCUSTOMDRAW*>(cd);
		lv->clrText = g_look.text;
		lv->clrTextBk = fill;
	}
	cd->uItemState &= ~(UINT)(CDIS_FOCUS | CDIS_SELECTED | CDIS_HOT);
	return CDRF_DODEFAULT;
}

// The tree or list row under the pointer (client point), or null.
void* row_at(HWND w, const ctl& c, LPARAM lp) {
	if (c.kind == skin_kind::tree) {
		TVHITTESTINFO hit = {};
		hit.pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
		HTREEITEM i = TreeView_HitTest(w, &hit);
		return (hit.flags & (TVHT_ONITEM | TVHT_ONITEMINDENT | TVHT_ONITEMRIGHT | TVHT_ONITEMBUTTON))
			? reinterpret_cast<void*>(i) : nullptr;
	}
	LVHITTESTINFO hit = {};
	hit.pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
	const int i = ListView_HitTest(w, &hit);
	return i >= 0 ? reinterpret_cast<void*>((INT_PTR)i + 1) : nullptr;
}

void redraw_row(HWND w, const ctl& c, void* row) {
	if (!row) return;
	RECT r = {};
	bool ok;
	if (c.kind == skin_kind::tree) {
		ok = TreeView_GetItemRect(w, reinterpret_cast<HTREEITEM>(row), &r, FALSE) != FALSE;
	} else {
		ok = ListView_GetItemRect(w, (int)reinterpret_cast<INT_PTR>(row) - 1, &r, LVIR_BOUNDS) != FALSE;
	}
	if (ok) InvalidateRect(w, &r, TRUE);
}

void hot_row(HWND w, ctl& c, void* row) {
	if (row == c.hot_item) return;
	void* old = c.hot_item;
	c.hot_item = row;
	if (row && !c.hot) {
		c.hot = true;
		TRACKMOUSEEVENT t = {sizeof(t), TME_LEAVE, w, 0};
		TrackMouseEvent(&t);
	}
	redraw_row(w, c, old);
	redraw_row(w, c, row);
}

void focus_cue(HWND w, const ctl& c, bool show) {
	HWND root = c.root;
	if (!root || !IsWindow(root)) return;
	const bool hidden = (SendMessageW(w, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS) != 0;
	if (show == !hidden) return;
	SendMessageW(root, WM_UPDATEUISTATE, MAKEWPARAM(show ? UIS_CLEAR : UIS_SET, UISF_HIDEFOCUS), 0);
}

// A push button's message that may change how it looks: Windows' own handling first, then
// mdplay's picture over whatever it drew.
bool button_restate(UINT msg) {
	switch (msg) {
	case WM_LBUTTONDOWN: case WM_LBUTTONUP: case WM_LBUTTONDBLCLK: case WM_KEYDOWN: case WM_KEYUP:
	case WM_SETFOCUS: case WM_KILLFOCUS: case WM_ENABLE: case WM_SETTEXT: case BM_SETSTATE:
	case BM_SETSTYLE: case BM_CLICK: case WM_UPDATEUISTATE: case WM_CAPTURECHANGED:
	case WM_STYLECHANGED: case WM_THEMECHANGED: case WM_SYSCOLORCHANGE: case WM_CANCELMODE:
		return true;
	default:
		return false;
	}
}

LRESULT parent_message(HWND w, UINT msg, WPARAM wp, LPARAM lp, bool& done) {
	done = false;
	switch (msg) {
	case WM_CTLCOLOREDIT:
	case WM_CTLCOLORSTATIC:
	case WM_CTLCOLORBTN: {
		HWND child = reinterpret_cast<HWND>(lp);
		const ctl* c = find(child);
		if (!c) return 0;
		HDC dc = reinterpret_cast<HDC>(wp);
		COLORREF bk = g_look.back;
		switch (c->kind) {
		case skin_kind::edit:
			if (!(GetWindowLongPtrW(child, GWL_STYLE) & ES_READONLY)) bk = g_look.field;
			SetTextColor(dc, IsWindowEnabled(child) ? g_look.text : g_look.muted);
			break;
		case skin_kind::text:
		case skin_kind::button:
			SetTextColor(dc, IsWindowEnabled(child) ? g_look.text : g_look.muted);
			break;
		case skin_kind::push:
			break;
		default:
			return 0;
		}
		SetBkColor(dc, bk);
		done = true;
		return reinterpret_cast<LRESULT>(brush_for(bk));
	}
	case WM_NOTIFY: {
		const NMHDR* h = reinterpret_cast<const NMHDR*>(lp);
		if (!h || h->code != NM_CUSTOMDRAW) return 0;
		ctl* c = find(h->hwndFrom);
		if (!c || (c->kind != skin_kind::tree && c->kind != skin_kind::list)) return 0;
		auto* cd = reinterpret_cast<NMCUSTOMDRAW*>(lp);
		if (cd->dwDrawStage == CDDS_PREPAINT) {
			HWND from = h->hwndFrom;
			const LRESULT own = DefSubclassProc(w, msg, wp, lp);
			c = find(from);
			done = true;
			if (!c) return own;
			bool element = false;
			const LRESULT r = skin_prepaint((long)own, element);
			c->element_draws = element;
			return r;
		}
		if (cd->dwDrawStage == CDDS_ITEMPREPAINT && !c->element_draws) {
			done = true;
			return item_prepaint(cd, *c);
		}
		return 0;
	}
	case WM_PARENTNOTIFY:
		if (LOWORD(wp) == WM_CREATE) {
			ctl* c = find(w);
			ctl* r = c ? find(c->root) : nullptr;
			if (r && !r->walk_posted && g_walk_msg) {
				r->walk_posted = true;
				PostMessageW(c->root, g_walk_msg, 0, 0);
			}
		}
		return 0;
	default:
		if (msg != 0 && msg == g_walk_msg) {
			ctl* c = find(w);
			if (c && c->is_root) {
				c->walk_posted = false;
				walk(w);
				done = true;
			}
		}
		return 0;
	}
}

LRESULT control_message(HWND w, UINT msg, WPARAM wp, LPARAM lp, ctl& c, bool& done) {
	done = false;
	switch (msg) {
	case WM_KEYDOWN:
	case WM_SYSKEYDOWN:
		if (skin_key_shows_focus((uint32_t)wp)) focus_cue(w, c, true);
		break;
	case WM_LBUTTONDOWN:
	case WM_RBUTTONDOWN:
	case WM_MBUTTONDOWN:
		focus_cue(w, c, false);
		break;
	default:
		break;
	}
	HWND self = w;
	switch (c.kind) {
	case skin_kind::push: {
		if (!still_push(w)) return 0;
		if (msg == WM_ERASEBKGND) {
			done = true;
			return 1;
		}
		if (msg == WM_PAINT) {
			PAINTSTRUCT ps;
			HDC dc = BeginPaint(w, &ps);
			if (dc && !paint_button(w, dc, c))
				DefSubclassProc(w, WM_PRINTCLIENT, reinterpret_cast<WPARAM>(dc), PRF_CLIENT);
			EndPaint(w, &ps);
			done = true;
			return 0;
		}
		if (msg == WM_PRINTCLIENT) {
			HDC dc = reinterpret_cast<HDC>(wp);
			if (dc && paint_button(w, dc, c)) {
				done = true;
				return 0;
			}
			return 0;
		}
		if (msg == WM_MOUSEMOVE && !c.hot) {
			c.hot = true;
			TRACKMOUSEEVENT t = {sizeof(t), TME_LEAVE, w, 0};
			TrackMouseEvent(&t);
			InvalidateRect(w, nullptr, FALSE);
			return 0;
		}
		if (msg == WM_MOUSELEAVE) {
			c.hot = false;
			InvalidateRect(w, nullptr, FALSE);
			return 0;
		}
		if (button_restate(msg)) {
			const LRESULT r = DefSubclassProc(w, msg, wp, lp);
			done = true;
			// The button may be gone, or no longer one of mdplay's, after its own handling.
			if (IsWindow(self) && find(self)) RedrawWindow(self, nullptr, nullptr, RDW_INVALIDATE | RDW_UPDATENOW);
			return r;
		}
		return 0;
	}
	case skin_kind::edit:
		if (msg == WM_NCPAINT) {
			const LRESULT r = DefSubclassProc(w, msg, wp, lp);
			done = true;
			if (IsWindow(self) && find(self)) edit_frame(self);
			return r;
		}
		if (msg == WM_SETFOCUS || msg == WM_KILLFOCUS || msg == WM_ENABLE || msg == WM_MOUSEMOVE ||
		    msg == WM_MOUSELEAVE || msg == WM_STYLECHANGED) {
			const LRESULT r = DefSubclassProc(w, msg, wp, lp);
			done = true;
			if (IsWindow(self) && find(self)) edit_frame(self);
			return r;
		}
		return 0;
	case skin_kind::tree:
	case skin_kind::list:
		if (msg == WM_MOUSEMOVE) {
			hot_row(w, c, row_at(w, c, lp));
		} else if (msg == WM_MOUSELEAVE) {
			c.hot = false;
			hot_row(w, c, nullptr);
		} else if (msg == WM_SETFONT && c.kind == skin_kind::tree) {
			// A new font sets the tree's own row height: mdplay's is put back after it.
			const LRESULT r = DefSubclassProc(w, msg, wp, lp);
			done = true;
			if (IsWindow(self)) {
				if (ctl* again = find(self)) {
					again->height_set = 0;
					tree_height(self, *again);
				}
			}
			return r;
		}
		return 0;
	default:
		return 0;
	}
}

LRESULT CALLBACK skin_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR, DWORD_PTR) {
	try {
		if (msg == WM_NCDESTROY) {
			RemoveWindowSubclass(w, skin_proc, k_id);
			if (ctl* c = find(w)) {
				if (c->is_root) g_roots.erase(std::remove(g_roots.begin(), g_roots.end(), w), g_roots.end());
				g_ctls.erase(w);
			}
			return DefSubclassProc(w, msg, wp, lp);
		}
		ctl* c = find(w);
		if (c && g_look.on) {
			bool done = false;
			if (c->parent) {
				const LRESULT r = parent_message(w, msg, wp, lp, done);
				if (done) return r;
				c = find(w);
			}
			if (c && c->kind != skin_kind::none) {
				const LRESULT r = control_message(w, msg, wp, lp, *c, done);
				if (done) return r;
			}
		}
	} catch (...) {
	}
	return DefSubclassProc(w, msg, wp, lp);
}

void apply_all() {
	for (auto& [w, c] : g_ctls) {
		if (!IsWindow(w)) continue;
		if (c.kind != skin_kind::none) theme(w, c);
		tree_height(w, c);
	}
	for (HWND root : g_roots)
		if (IsWindow(root)) redraw(root);
}

} // namespace

void skin_attach(HWND root) {
	try {
		if (!root || !IsWindow(root)) return;
		if (!g_walk_msg) g_walk_msg = RegisterWindowMessageW(L"mdplay.skin.walk");
		if (std::find(g_roots.begin(), g_roots.end(), root) == g_roots.end()) g_roots.push_back(root);
		walk(root);
	} catch (...) {
	}
}

void skin_detach(HWND root) {
	try {
		g_roots.erase(std::remove(g_roots.begin(), g_roots.end(), root), g_roots.end());
		release(root);
	} catch (...) {
	}
}

void skin_rewalk(HWND root) {
	try {
		walk(root);
	} catch (...) {
	}
}

bool skin_set(const skin_look& look) {
	try {
		const bool was = g_look.on;
		const bool same = was == look.on && g_look.dark == look.dark && g_look.text == look.text &&
			g_look.back == look.back && g_look.accent == look.accent &&
			g_look.selection == look.selection && g_look.field == look.field &&
			g_look.line == look.line && g_look.hover == look.hover && g_look.muted == look.muted &&
			g_look.row_px == look.row_px;
		HBRUSH old_back = g_back, old_field = g_field;
		g_look = look;
		if (!g_back || !same) {
			g_back = CreateSolidBrush(look.back);
			g_field = CreateSolidBrush(look.field);
		} else {
			old_back = old_field = nullptr;
		}
		bool let = false;
		if (was && !look.on) {
			const std::vector<HWND> roots = g_roots;
			for (HWND r : roots) release(r);
			let = true;
		} else if (look.on && !was) {
			for (HWND r : std::vector<HWND>(g_roots)) walk(r);
		} else if (look.on) {
			// The same look still asks for the themes again: a theme cycle (D-057) has just let
			// the elements' dark mode hooks set their own.
			apply_all();
		}
		if (old_back) DeleteObject(old_back);
		if (old_field) DeleteObject(old_field);
		return let;
	} catch (...) {
		return false;
	}
}

void skin_shutdown() {
	try {
		const std::vector<HWND> roots = g_roots;
		for (HWND r : roots) skin_detach(r);
		// Anything left (a window whose root went first) is let go too.
		std::vector<HWND> rest;
		for (auto& [w, c] : g_ctls) rest.push_back(w);
		for (HWND w : rest) {
			if (IsWindow(w)) RemoveWindowSubclass(w, skin_proc, k_id);
		}
		g_ctls.clear();
		g_roots.clear();
		g_look.on = false;
	} catch (...) {
	}
}
