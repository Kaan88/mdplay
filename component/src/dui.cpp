// Default UI elements hosted in mdplay's layout (Phase 4, D-039): other components' ui_element
// services as child windows of mdplay's window. Main thread only. mdplay chooses each instance's
// handle and where it goes; this file keeps the instances, the host callback they talk to and the
// configurations they save, one per element GUID and instance (D-101): instance 1 in a cfg_blob as
// it always was, the others in a second one (pure.h's dui_cfgs_*).
#include "stdafx.h"
#include "mdplay_abi.h"
#include "pure.h"
#include "dui.h"
#include "shim_guards.h"
#include "skin.h"
#include <algorithm>
#include <map>
#include <memory>
#include <string>
#include <vector>

// {3E0A7C61-58B2-4D94-A6F3-1C9D2B7E4A05}
static const GUID guid_cfg_dui = { 0x3e0a7c61, 0x58b2, 0x4d94, { 0xa6, 0xf3, 0x1c, 0x9d, 0x2b, 0x7e, 0x4a, 0x05 } };
static cfg_blob g_cfg_dui(guid_cfg_dui);
// {9B1D4E27-6C3A-4F85-B2E9-7A0C5D8F1E63}: instances 2 and up (D-101), apart so that a build before
// D-101 reads and writes the first blob as it always did.
static const GUID guid_cfg_dui_more = { 0x9b1d4e27, 0x6c3a, 0x4f85, { 0xb2, 0xe9, 0x7a, 0x0c, 0x5d, 0x8f, 0x1e, 0x63 } };
static cfg_blob g_cfg_dui_more(guid_cfg_dui_more);

static HWND g_parent = nullptr;
void mdplay_dui_parent(HWND wnd) { g_parent = wnd; }

static pure_guid to_pure(const GUID& g) {
	pure_guid p;
	p.d1 = g.Data1;
	p.d2 = g.Data2;
	p.d3 = g.Data3;
	memcpy(p.d4, g.Data4, 8);
	return p;
}
static GUID from_pure(const pure_guid& p) {
	GUID g;
	g.Data1 = p.d1;
	g.Data2 = p.d2;
	g.Data3 = p.d3;
	memcpy(g.Data4, p.d4, 8);
	return g;
}

static std::string cut_text(const pfc::string8& s) {
	const size_t n = utf8_cut(s.c_str(), s.length(), (size_t)(MDP_DUI_NAME_MAX - 1));
	return std::string(s.c_str(), n);
}

// ---- the catalog ------------------------------------------------------------------------------
struct dui_entry {
	GUID guid;
	std::string name, group;
	char text[37];
};
static std::vector<dui_entry> g_catalog;
static bool g_catalog_read = false;

static void catalog_read() {
	if (g_catalog_read) return;
	g_catalog_read = true;
	std::vector<dui_entry> out;
	for (auto elem : ui_element::enumerate()) {
		try {
			if (!elem.is_valid()) continue;
			// A container holds other elements; mdplay's layout is the container here.
			if (elem->get_subclass() == ui_element_subclass_containers) continue;
			if (!elem->is_user_addable()) continue;
			dui_entry e;
			e.guid = elem->get_guid();
			pfc::string8 name, group;
			elem->get_name(name);
			if (!elem->get_element_group(group) || group.is_empty()) group = "Other";
			e.name = cut_text(name);
			e.group = cut_text(group);
			guid_text(to_pure(e.guid), e.text);
			if (e.name.empty()) continue;
			out.push_back(std::move(e));
		} catch (...) {
			// One element that throws while asked its name is left out; the rest are listed.
		}
	}
	std::stable_sort(out.begin(), out.end(), [](const dui_entry& a, const dui_entry& b) {
		const int g = pfc::stricmp_ascii(a.group.c_str(), b.group.c_str());
		if (g != 0) return g < 0;
		return pfc::stricmp_ascii(a.name.c_str(), b.name.c_str()) < 0;
	});
	if (out.size() > (size_t)MDP_DUI_MAX) out.resize((size_t)MDP_DUI_MAX);
	g_catalog = std::move(out);
}

// ---- the theme the elements are given -------------------------------------------------------
struct dui_theme {
	t_ui_color text = RGB(0, 0, 0), back = RGB(255, 255, 255), highlight = RGB(0, 120, 215),
		selection = RGB(204, 228, 247);
	bool dark = false;
	int32_t px = 0;
};
static dui_theme g_theme;
static bool g_theme_set = false;
static HFONT g_font = nullptr, g_font_mono = nullptr;
static bool g_edit_mode = false;

// How the elements' controls are drawn (D-160), as mdplay last said; off until it says.
struct dui_controls {
	bool on = false;
	COLORREF field = 0, line = 0, hover = 0, muted = 0;
	int row_px = 0;
};
static dui_controls g_controls;

static t_ui_color colorref(uint32_t rgb) {
	return RGB((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
}

static HFONT make_font(int32_t px, const wchar_t* face) {
	if (px <= 0) return nullptr;
	LOGFONTW lf = {};
	lf.lfHeight = -px;
	lf.lfWeight = FW_NORMAL;
	lf.lfCharSet = DEFAULT_CHARSET;
	lf.lfQuality = CLEARTYPE_QUALITY;
	wcsncpy_s(lf.lfFaceName, face, _TRUNCATE);
	return CreateFontIndirectW(&lf);
}

// One answer for an element's colour query, from the element callback or the UI's config manager.
static bool theme_color(const GUID& what, t_ui_color& out) {
	if (!g_theme_set) return false;
	if (what == ui_color_text) out = g_theme.text;
	else if (what == ui_color_background) out = g_theme.back;
	else if (what == ui_color_highlight) out = g_theme.highlight;
	else if (what == ui_color_selection) out = g_theme.selection;
	else if (what == ui_color_darkmode) out = g_theme.dark ? 0 : 0xFFFFFF;
	else return false;
	return true;
}

static HFONT theme_font(const GUID& what) {
	if (what == ui_font_console && g_font_mono) return g_font_mono;
	return g_font;
}

// Before mdplay has told its font: Windows' own message font, made once and kept for the process
// (a handle given out is never deleted under its holder).
static HFONT system_font() {
	static HFONT f = nullptr;
	if (!f) {
		NONCLIENTMETRICSW m = {};
		m.cbSize = sizeof(m);
		if (SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, sizeof(m), &m, 0)) f = CreateFontIndirectW(&m.lfMessageFont);
		if (!f) f = (HFONT)GetStockObject(DEFAULT_GUI_FONT);
	}
	return f;
}

// ---- foobar2000's UI configuration, answered by mdplay (D-057) ---------------------------------
// The active user interface's config manager (user_interface_v3) is what foobar2000 answers every
// `ui_config_manager` query with: an element's own dark mode hooks (fb2k::coreDarkMode, created
// "auto"), its scrollbars, edit boxes and buttons, and core dialogs then follow mdplay's scheme and
// font, not the system's. Before mdplay has told its theme, nothing is answered (the defaults).
// On the heap and never freed: foobar2000 may unregister after mdplay's shutdown, and nothing of it
// is left to static destruction (host.cpp's rule).
static cfg_listeners<ui_config_callback>& listeners() {
	static auto* l = new cfg_listeners<ui_config_callback>();
	return *l;
}

namespace {
	class mdplay_config_manager : public ui_config_manager {
	public:
		void add_callback(ui_config_callback* cb) override { listeners().add(cb); }
		void remove_callback(ui_config_callback* cb) override { listeners().remove(cb); }
		bool query_color(const GUID& what, t_ui_color& out) override { return theme_color(what, out); }
		t_ui_font query_font(const GUID& what) override {
			HFONT f = theme_font(what);
			return f ? f : system_font();
		}
	};
}

// mdplay's reference, let go in mdplay_dui_shutdown so none is left to static destruction.
static ui_config_manager::ptr g_mgr;

ui_config_manager::ptr mdplay_config_manager_get() {
	if (!g_mgr.is_valid()) g_mgr = fb2k::service_new<mdplay_config_manager>();
	return g_mgr;
}

// Each registered listener told (pure.h's cfg_listeners: one may register or unregister from inside).
static void cfg_callbacks_notify(bool colors, bool fonts) {
	listeners().each([&](ui_config_callback* cb) {
		try {
			if (fonts) cb->ui_fonts_changed();
			if (colors) cb->ui_colors_changed();
		} catch (...) {
		}
	});
}

// ---- the instances ----------------------------------------------------------------------------
class dui_child : public ui_element_instance_callback_receiver {
public:
	uint32_t handle = 0;
	GUID guid = {};
	// Which instance of the element (D-101): its settings are its own.
	uint32_t instance = 1;
	ui_element_instance::ptr inst;
	bool shown = false;
	// The window mdplay made a layered child (D-057): only that window, and only while it is still
	// the element's, is ever changed back. Null when mdplay set nothing.
	HWND layered = nullptr;

	bool query_color(const GUID& what, t_ui_color& out) override { return theme_color(what, out); }
	bool request_activation(ui_element_instance::ptr) override {
		// Every element is hidden in Layout Editing Mode: not now. (A tab behind another is not
		// shown either, and that is what activation is for.)
		if (g_edit_mode) return false;
		// Later, from the main loop: mdplay may be in the middle of a call that made this one.
		const uint32_t h = handle;
		fb2k::inMainThread([h] { mdp_ui_event(MDP_EV_DUI_ACTIVATE, (double)h); });
		return true;
	}
	bool is_edit_mode_enabled() override { return g_edit_mode; }
	t_ui_font query_font_ex(const GUID& what) override { return theme_font(what); }
	bool is_elem_visible(ui_element_instance::ptr) override { return shown; }
};

static std::map<uint32_t, std::unique_ptr<dui_child>> g_children;

// ---- the saved configurations ----------------------------------------------------------------
// Both stores in one list (pure.h's dui_store): a store that could not be read is never written
// back (D-106).
static dui_store g_store;
static bool g_cfgs_read = false;

static void cfgs_read() {
	if (g_cfgs_read) return;
	g_cfgs_read = true;
	fb2k::memBlockRef b = g_cfg_dui.get();
	fb2k::memBlockRef m = g_cfg_dui_more.get();
	const bool hb = b.is_valid() && b->size() > 0, hm = m.is_valid() && m->size() > 0;
	dui_store_read(g_store, hb ? static_cast<const uint8_t*>(b->begin()) : nullptr, hb ? b->size() : 0,
	               hm ? static_cast<const uint8_t*>(m->begin()) : nullptr, hm ? m->size() : 0);
	if (g_store.first_failed)
		console::print("mdplay: the saved element settings could not be read; they are left out and kept as they are");
	if (g_store.more_failed)
		console::print("mdplay: the saved settings of further element instances could not be read; they are left out and kept as they are");
}

static const dui_cfg* cfg_find(const GUID& guid, uint32_t instance) {
	return dui_store_find(g_store, to_pure(guid), instance);
}

// Both blobs written from the store: instance 1 as "MDE1", the rest as "MDE2" (D-101); a store
// that failed to read is left as it is (D-106).
static void cfgs_write() {
	std::vector<uint8_t> bytes;
	if (dui_store_write_first(g_store, bytes)) g_cfg_dui.set(bytes.data(), bytes.size());
	if (dui_store_write_more(g_store, bytes)) g_cfg_dui_more.set(bytes.data(), bytes.size());
}

// A record the store has no room for is said, not dropped unseen (D-106).
static void cfg_refused(const GUID& guid) {
	pfc::string8 name;
	try {
		ui_element::ptr elem;
		if (ui_element::g_find(elem, guid)) elem->get_name(name);
	} catch (...) {
	}
	FB2K_console_formatter() << "mdplay: no room to keep the settings of "
	                         << (name.is_empty() ? "an element" : name.c_str()) << " (" << k_dui_cfg_count
	                         << " are kept at most); they are not saved";
}

// Keeps what the instance says its configuration is, and writes the whole set back.
static void cfg_save(dui_child& c) {
	try {
		if (!c.inst.is_valid()) return;
		ui_element_config::ptr cfg = c.inst->get_configuration();
		if (!cfg.is_valid() || cfg->get_guid() != c.guid) return;
		const uint8_t* p = static_cast<const uint8_t*>(cfg->get_data());
		const size_t n = cfg->get_data_size();
		if (n > k_dui_cfg_max || (n > 0 && p == nullptr)) return;
		cfgs_read();
		if (!dui_store_set(g_store, to_pure(c.guid), std::vector<uint8_t>(p, p + n), c.instance)) {
			cfg_refused(c.guid);
			return;
		}
		cfgs_write();
	} catch (std::exception const& e) {
		mdplay_report_exception(e);
	} catch (...) {
	}
}

// An element going out of sight with the keyboard gives it to mdplay's window: left in a hidden
// window the keys reach no one, and with no focus at all Windows sends them as WM_SYSKEYDOWN.
static void focus_back(HWND wnd) {
	HWND f = GetFocus();
	if (g_parent && IsWindow(g_parent) && f && (f == wnd || IsChild(wnd, f))) SetFocus(g_parent);
}

// ---- opaque to the compositor (D-057) ---------------------------------------------------------
// With a backdrop on mdplay's window DWM honours the alpha of every pixel of it, child windows'
// included, and GDI, which nearly every element draws with, leaves alpha 0: the element shows the
// backdrop through its background and text. A layered child at full constant opacity has a surface
// of its own that DWM composes opaque, so the element is drawn exactly as without a backdrop.
static bool g_opaque = false;

// The element's window drawn again now, its children too, so no frame shows it half made.
static void redraw_now(HWND w) {
	RedrawWindow(w, nullptr, nullptr,
	             RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW);
}

// Brings one element's window in line with g_opaque (pure.h's opaque_decide). Returns whether the
// window changed; `redraw` says whether to draw a shown window again here.
static bool opaque_apply(dui_child& c, bool redraw) {
	try {
		if (!c.inst.is_valid()) return false;
		HWND w = c.inst->get_wnd();
		if (!w || !IsWindow(w)) return false;
		const LONG_PTR ex = GetWindowLongPtrW(w, GWL_EXSTYLE);
		const bool layered = (ex & WS_EX_LAYERED) != 0;
		bool mine = false;
		if (layered && c.layered == w) {
			COLORREF key = 0;
			BYTE alpha = 0;
			DWORD flags = 0;
			mine = GetLayeredWindowAttributes(w, &key, &alpha, &flags) && alpha == 255 &&
				flags == LWA_ALPHA;
		}
		switch (opaque_decide(g_opaque, c.layered != nullptr, c.layered == w, layered, mine)) {
		case opaque_op::none:
			return false;
		case opaque_op::forget:
			c.layered = nullptr;
			return false;
		case opaque_op::set:
			c.layered = nullptr;
			SetWindowLongPtrW(w, GWL_EXSTYLE, ex | WS_EX_LAYERED);
			if (SetLayeredWindowAttributes(w, 0, 255, LWA_ALPHA)) {
				c.layered = w;
			} else {
				// Refused (a system without layered children): left as it was.
				SetWindowLongPtrW(w, GWL_EXSTYLE, ex);
				return false;
			}
			break;
		case opaque_op::clear:
			SetWindowLongPtrW(w, GWL_EXSTYLE, ex & ~(LONG_PTR)WS_EX_LAYERED);
			c.layered = nullptr;
			break;
		}
		// Either way the window's surface is new: draw it now, not at the next idle paint, so the
		// frame between shows neither the backdrop nor a stale picture.
		if (redraw && IsWindowVisible(w)) redraw_now(w);
		return true;
	} catch (...) {
		return false;
	}
}

static void child_destroy(std::unique_ptr<dui_child>& c) {
	cfg_save(*c);
	try {
		if (c->inst.is_valid()) {
			HWND w = c->inst->get_wnd();
			if (w) skin_detach(w);
			if (w && IsWindow(w)) DestroyWindow(w);
		}
	} catch (...) {
	}
	try {
		c->inst.release();
	} catch (...) {
	}
	c->ui_element_instance_callback_release();
}

static void notify_all(const GUID& what) {
	for (auto& [h, c] : g_children) {
		try {
			if (c->inst.is_valid()) c->inst->notify(what, 0, nullptr, 0);
		} catch (...) {
		}
	}
}

// The controls' look from the theme and mdplay's choice; off before both are known.
static skin_look skin_now() {
	skin_look l;
	l.on = g_controls.on && g_theme_set;
	l.dark = g_theme.dark;
	l.text = g_theme.text;
	l.back = g_theme.back;
	l.accent = g_theme.highlight;
	l.selection = g_theme.selection;
	l.field = g_controls.field;
	l.line = g_controls.line;
	l.hover = g_controls.hover;
	l.muted = g_controls.muted;
	l.row_px = g_controls.row_px;
	return l;
}

// The controls let go: each element and its dark mode hooks are told the colours again, so they
// put back their own looks (D-160's off is today's drawing).
static void skin_apply() {
	if (skin_set(skin_now())) {
		cfg_callbacks_notify(true, false);
		notify_all(ui_element_notify_colors_changed);
	}
}

extern "C" {

int32_t mdp_host_dui_count(void) { MDP_TRY
	catalog_read();
	return (int32_t)g_catalog.size();
MDP_CATCH(0)
}

int32_t mdp_host_dui_info(int32_t i, char* guid, char* name, char* group, int32_t cap) { MDP_TRY
	catalog_read();
	if (i < 0 || (size_t)i >= g_catalog.size() || !guid || !name || !group || cap <= 0) return -1;
	const dui_entry& e = g_catalog[(size_t)i];
	memcpy(guid, e.text, 37);
	const size_t gn = utf8_cut(e.group.data(), e.group.size(), (size_t)cap - 1);
	memcpy(group, e.group.data(), gn);
	group[gn] = 0;
	const size_t nn = utf8_cut(e.name.data(), e.name.size(), (size_t)cap - 1);
	memcpy(name, e.name.data(), nn);
	name[nn] = 0;
	return (int32_t)nn;
MDP_CATCH(-1)
}

// Makes the element. `imported` (may be null) are settings an import hands over (D-106): tried
// first, and kept as the instance's saved settings only once the element was made with them, so
// bytes an element cannot take never reach the next start.
static int32_t dui_create(uint32_t handle, const char* text, uint32_t instance,
                          const std::vector<uint8_t>* imported) {
	if (!g_parent || !IsWindow(g_parent) || handle == 0 || !text) return 0;
	if (instance < 1 || instance > k_dui_instance_max) return 0;
	if (g_children.count(handle)) return 0;
	pure_guid pg;
	if (!guid_parse(text, pg)) return 0;
	const GUID guid = from_pure(pg);
	ui_element::ptr elem;
	if (!ui_element::g_find(elem, guid)) return 0;
	// Never a container, and never one the catalog would not list.
	if (elem->get_subclass() == ui_element_subclass_containers || !elem->is_user_addable()) return 0;
	cfgs_read();
	auto child = std::make_unique<dui_child>();
	child->handle = handle;
	child->guid = guid;
	child->instance = instance;
	ui_element_instance::ptr inst;
	const dui_cfg* saved = cfg_find(guid, instance);
	dui_from made = dui_from::defaults;
	for (dui_from from : dui_create_order(imported != nullptr, saved != nullptr)) {
		try {
			ui_element_config::ptr cfg;
			if (from == dui_from::imported)
				cfg = ui_element_config::g_create(guid, imported->data(), imported->size());
			else if (from == dui_from::saved)
				cfg = ui_element_config::g_create(guid, saved->data.data(), saved->data.size());
			else
				cfg = elem->get_default_configuration();
			inst = elem->instantiate(g_parent, cfg, child->ui_element_instance_callback_get_ptr());
		} catch (std::exception const& e) {
			// Settings the element does not read: it starts from the next ones.
			mdplay_report_exception(e);
			inst.release();
		}
		if (inst.is_valid()) {
			made = from;
			break;
		}
	}
	if (!inst.is_valid() || !inst->get_wnd()) {
		child->ui_element_instance_callback_release();
		return -1;
	}
	if (imported) {
		if (made != dui_from::imported)
			console::print("mdplay: an element did not take the imported layout's settings; it starts from its own");
		else if (dui_store_made(g_store, pg, instance, made, *imported))
			cfgs_write();
		else
			cfg_refused(guid);
	}
	child->inst = inst;
	ShowWindow(inst->get_wnd(), SW_HIDE);
	opaque_apply(*child, false);
	if (g_controls.on && g_theme_set) skin_attach(inst->get_wnd());
	g_children.emplace(handle, std::move(child));
	return 1;
}

int32_t mdp_host_dui_create(uint32_t handle, const char* text) { MDP_TRY
	return dui_create(handle, text, 1, nullptr);
MDP_CATCH(-1)
}

int32_t mdp_host_dui_create_instance(uint32_t handle, const char* text, uint32_t instance) { MDP_TRY
	if (instance < 2) return 0;
	return dui_create(handle, text, instance, nullptr);
MDP_CATCH(-1)
}

int32_t mdp_host_dui_create_with(uint32_t handle, const char* text, uint32_t instance,
                                 const uint8_t* data, int32_t len) { MDP_TRY
	if (len < 0 || (len > 0 && !data) || (uint32_t)len > k_dui_cfg_max) return 0;
	const std::vector<uint8_t> bytes(data, data + len);
	return dui_create(handle, text, instance, &bytes);
MDP_CATCH(-1)
}

int32_t mdp_host_dui_config_get(const char* text, uint32_t instance, uint8_t* buf, int32_t cap) { MDP_TRY
	if (!text || !buf || cap < 0) return -1;
	pure_guid pg;
	if (!guid_parse(text, pg)) return -1;
	const GUID guid = from_pure(pg);
	cfgs_read();
	// A live instance's settings as it gives them now: saved first, then read as any other.
	const dui_cfg* saved = dui_store_current(g_store, pg, instance, [&] {
		for (auto& [h, c] : g_children)
			if (c->guid == guid && c->instance == instance) cfg_save(*c);
	});
	if (!saved || saved->data.size() > (size_t)cap) return -1;
	if (!saved->data.empty()) memcpy(buf, saved->data.data(), saved->data.size());
	return (int32_t)saved->data.size();
MDP_CATCH(-1)
}

int32_t mdp_host_dui_config_drop(const char* text, uint32_t instance) { MDP_TRY
	if (!text || instance < 2 || instance > k_dui_instance_max) return 0;
	pure_guid pg;
	if (!guid_parse(text, pg)) return 0;
	cfgs_read();
	if (!dui_store_drop(g_store, pg, instance)) return 0;
	cfgs_write();
	return 1;
MDP_CATCH(0)
}

int32_t mdp_host_dui_config_prune(const char* keep) { MDP_TRY
	std::vector<dui_ref> refs;
	if (!dui_refs_parse(keep, refs)) return -1;
	// A live instance's own record is kept too: it is saved again when it goes.
	for (auto& [h, c] : g_children)
		if (c->instance >= 2) refs.push_back(dui_ref{to_pure(c->guid), c->instance});
	cfgs_read();
	const size_t gone = dui_store_prune(g_store, refs);
	if (gone > 0) cfgs_write();
	return (int32_t)gone;
MDP_CATCH(-1)
}

void mdp_host_dui_place(uint32_t handle, int32_t x, int32_t y, int32_t w, int32_t h, int32_t shown,
                        const int32_t* cuts, int32_t count) { MDP_TRY
	auto it = g_children.find(handle);
	if (it == g_children.end() || !it->second->inst.is_valid()) return;
	dui_child& c = *it->second;
	HWND wnd = c.inst->get_wnd();
	if (!wnd || !IsWindow(wnd)) return;
	const bool show = shown != 0 && w > 0 && h > 0;
	// The cut first, so a window shown at its new place never shows over a popup for a frame.
	if (count > 0 && cuts && show) {
		HRGN rgn = CreateRectRgn(0, 0, w, h);
		for (int32_t k = 0; k < count && k < 64; ++k) {
			const int32_t* r = cuts + (size_t)k * 4;
			HRGN cut = CreateRectRgn(r[0] - x, r[1] - y, r[0] - x + r[2], r[1] - y + r[3]);
			if (rgn && cut) CombineRgn(rgn, rgn, cut, RGN_DIFF);
			if (cut) DeleteObject(cut);
		}
		// The system owns the region from here, also when it fails.
		if (rgn && !SetWindowRgn(wnd, rgn, TRUE)) DeleteObject(rgn);
	} else {
		SetWindowRgn(wnd, nullptr, TRUE);
	}
	if (!show) focus_back(wnd);
	// An element may have replaced its extended style since: made opaque again (one read).
	if (g_opaque) opaque_apply(c, false);
	SetWindowPos(wnd, nullptr, x, y, std::max(w, 0), std::max(h, 0),
	             SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER |
	             (show ? SWP_SHOWWINDOW : SWP_HIDEWINDOW));
	// A changed region redraws the window itself only; its own child windows (an edit box, a
	// button) are drawn again too, or what a popup uncovered stays blank.
	// Opaque (a layered child), drawn at once: its surface is new after a resize, and until the
	// element paints it DWM would show it black or stale (D-057).
	// Controls the element made since are drawn as mdplay's before it is drawn (D-160).
	if (show && g_controls.on) skin_rewalk(wnd);
	if (show) {
		if (g_opaque) redraw_now(wnd);
		else RedrawWindow(wnd, nullptr, nullptr, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
	}
	if (show != c.shown) {
		c.shown = show;
		try {
			c.inst->notify(ui_element_notify_visibility_changed, show ? 1 : 0, nullptr, 0);
		} catch (...) {
		}
	}
MDP_CATCH_VOID
}

void mdp_host_dui_destroy(uint32_t handle) { MDP_TRY
	auto it = g_children.find(handle);
	if (it == g_children.end()) return;
	std::unique_ptr<dui_child> c = std::move(it->second);
	g_children.erase(it);
	child_destroy(c);
MDP_CATCH_VOID
}

void mdp_host_dui_destroy_all(void) { MDP_TRY
	std::map<uint32_t, std::unique_ptr<dui_child>> all;
	all.swap(g_children);
	for (auto& [h, c] : all) child_destroy(c);
MDP_CATCH_VOID
}

void mdp_host_dui_theme(uint32_t text, uint32_t back, uint32_t highlight, uint32_t selection,
                        int32_t dark, int32_t font_px) { MDP_TRY
	dui_theme t;
	t.text = colorref(text);
	t.back = colorref(back);
	t.highlight = colorref(highlight);
	t.selection = colorref(selection);
	t.dark = dark != 0;
	t.px = font_px > 0 && font_px < 200 ? font_px : 0;
	const bool colors = !g_theme_set || t.text != g_theme.text || t.back != g_theme.back ||
		t.highlight != g_theme.highlight || t.selection != g_theme.selection || t.dark != g_theme.dark;
	const bool font = !g_theme_set || t.px != g_theme.px;
	g_theme = t;
	g_theme_set = true;
	// The old fonts stay valid until everyone has heard of the new ones (pure.h's theme_cycle).
	HFONT old = nullptr, old_mono = nullptr;
	if (font) {
		old = g_font;
		old_mono = g_font_mono;
		g_font = make_font(t.px, L"Segoe UI");
		g_font_mono = make_font(t.px, L"Consolas");
	}
	for (cfg_step step : theme_cycle(colors, font)) {
		switch (step) {
		case cfg_step::listeners_fonts: cfg_callbacks_notify(false, true); break;
		case cfg_step::elements_fonts: notify_all(ui_element_notify_font_changed); break;
		case cfg_step::listeners_colors: cfg_callbacks_notify(true, false); break;
		case cfg_step::elements_colors: notify_all(ui_element_notify_colors_changed); break;
		case cfg_step::drop_old_fonts:
			if (old) DeleteObject(old);
			if (old_mono) DeleteObject(old_mono);
			break;
		}
	}
	// After every listener and element: mdplay's themes over the ones their hooks just set.
	if (colors || font) skin_apply();
MDP_CATCH_VOID
}

void mdp_host_dui_controls(int32_t on, uint32_t field, uint32_t line, uint32_t hover,
                           uint32_t muted, int32_t row_px) { MDP_TRY
	dui_controls c;
	c.on = on != 0;
	c.field = colorref(field);
	c.line = colorref(line);
	c.hover = colorref(hover);
	c.muted = colorref(muted);
	c.row_px = row_px > 0 && row_px < 400 ? row_px : 0;
	const bool was = g_controls.on && g_theme_set;
	g_controls = c;
	// Off to on: every live element is taken in; otherwise the new colours are applied.
	if (c.on && g_theme_set && !was) {
		skin_set(skin_now());
		for (auto& [h, ch] : g_children) {
			try {
				if (ch->inst.is_valid() && ch->inst->get_wnd()) skin_attach(ch->inst->get_wnd());
			} catch (...) {
			}
		}
		return;
	}
	skin_apply();
MDP_CATCH_VOID
}

void mdp_host_dui_edit_mode(int32_t on) { MDP_TRY
	const bool v = on != 0;
	if (v == g_edit_mode) return;
	g_edit_mode = v;
	notify_all(ui_element_notify_edit_mode_changed);
MDP_CATCH_VOID
}

int32_t mdp_host_dui_owns(void* p) { MDP_TRY
	HWND wnd = static_cast<HWND>(p);
	if (!wnd || !IsWindow(wnd) || !IsWindowEnabled(wnd)) return 0;
	for (auto& [h, c] : g_children) {
		if (!c->inst.is_valid()) continue;
		HWND e = c->inst->get_wnd();
		if (e && (e == wnd || IsChild(e, wnd))) return 1;
	}
	return 0;
MDP_CATCH(0)
}

void mdp_host_dui_opaque(int32_t on) { MDP_TRY
	const bool v = on != 0;
	if (v == g_opaque) return;
	g_opaque = v;
	for (auto& [h, c] : g_children) opaque_apply(*c, true);
MDP_CATCH_VOID
}

} // extern "C"

void mdplay_dui_shutdown() {
	try {
		mdp_host_dui_destroy_all();
		skin_shutdown();
		// The theme and its fonts stay as they are: foobar2000 (core dialogs, its listeners) may
		// still hold the fonts it was given, and no change cycle runs after this. They go with the
		// process. Only mdplay's reference to its config manager is let go.
		g_mgr.release();
		g_opaque = false;
		g_parent = nullptr;
		g_catalog.clear();
		g_catalog_read = false;
	} catch (...) {
	}
}
