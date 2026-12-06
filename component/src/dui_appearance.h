#pragma once

#include "stdafx.h"
#include "pure.h"
#include <type_traits>

// Take strong references before calling out. A callback may remove any child or
// shut down the host. Reused handles and elements added mid-cycle wait for the next one.
template <typename Children, typename Select>
auto snapshot_dui_children(const Children& children, Select select) {
	using target = std::decay_t<decltype(select(children.begin()->second))>;
	std::vector<std::pair<typename Children::key_type, target>> snapshot;
	snapshot.reserve(children.size());
	for (const auto& [handle, child] : children)
		snapshot.emplace_back(handle, select(child));
	return [&children, select, snapshot = std::move(snapshot)](auto notify) {
		for (const auto& [handle, instance] : snapshot) {
			const auto live = children.find(handle);
			if (live != children.end() && select(live->second) == instance)
				notify(instance);
		}
	};
}

template <typename Prepare>
void publish_dui_edit_mode(bool& current, bool next, Prepare prepare) {
	if (current == next) return;
	auto notify = prepare();
	current = next;
	notify(ui_element_notify_edit_mode_changed);
}

struct dui_theme {
	t_ui_color text = RGB(0, 0, 0), back = RGB(255, 255, 255), highlight = RGB(0, 120, 215),
		selection = RGB(204, 228, 247);
	bool dark = false;
	int32_t px = 0, compact_px = 0;
};

// Both foobar2000 theme routes use these answers and share the font-change cycle.
template <auto CreateFont = CreateFontIndirectW, auto DropFont = DeleteObject>
class dui_appearance {
public:
	bool query_color(const GUID& what, t_ui_color& out) const {
		if (!ready) return false;
		if (what == ui_color_text) out = theme.text;
		else if (what == ui_color_background) out = theme.back;
		else if (what == ui_color_highlight) out = theme.highlight;
		else if (what == ui_color_selection) out = theme.selection;
		else if (what == ui_color_darkmode) out = theme.dark ? 0 : 0xFFFFFF;
		else return false;
		return true;
	}

	HFONT query_font(const GUID& what) {
		if (what == ui_font_console && fonts.mono) return fonts.mono;
		if (what == ui_font_tabs || what == ui_font_statusbar) {
			if (!fonts.compact_queried && ready) {
				fonts.compact_queried = true;
				fonts.compact = make_font(theme.compact_px, L"Segoe UI");
			}
			if (fonts.compact) return fonts.compact;
		}
		return fonts.normal ? fonts.normal : system_font();
	}

	template <typename NotifyElements>
	void publish(const dui_theme& next, cfg_listeners<ui_config_callback>& listeners,
	             NotifyElements notify_elements) {
		const bool colors = !ready || next.text != theme.text || next.back != theme.back ||
			next.highlight != theme.highlight || next.selection != theme.selection || next.dark != theme.dark;
		const bool font = !ready || next.px != theme.px || next.compact_px != theme.compact_px;
		if (!colors && !font) return;

		// Finish the allocations while the current theme still owns its fonts.
		const auto callbacks = listeners.list;
		const auto steps = theme_cycle(colors, font);
		theme = next;
		ready = true;

		font_handles old;
		if (font) {
			old = fonts;
			fonts = {};
			fonts.normal = make_font(theme.px, L"Segoe UI");
			fonts.mono = make_font(theme.px, L"Consolas");
		}
		for (cfg_step step : steps) {
			switch (step) {
			case cfg_step::listeners_fonts: notify(listeners, callbacks, &ui_config_callback::ui_fonts_changed); break;
			case cfg_step::elements_fonts: notify_elements(ui_element_notify_font_changed); break;
			case cfg_step::listeners_colors: notify(listeners, callbacks, &ui_config_callback::ui_colors_changed); break;
			case cfg_step::elements_colors: notify_elements(ui_element_notify_colors_changed); break;
			case cfg_step::drop_old_fonts:
				if (old.normal) DropFont(old.normal);
				if (old.compact) DropFont(old.compact);
				if (old.mono) DropFont(old.mono);
				break;
			}
		}
	}

private:
	struct font_handles {
		HFONT normal = nullptr, compact = nullptr, mono = nullptr;
		bool compact_queried = false;
	};
	dui_theme theme;
	bool ready = false;
	font_handles fonts;

	static void notify(const cfg_listeners<ui_config_callback>& listeners,
	                   const std::vector<ui_config_callback*>& callbacks, void (ui_config_callback::*changed)()) {
		for (auto* cb : callbacks) {
			if (!listeners.has(cb)) continue;
			try {
				(cb->*changed)();
			} catch (...) {
			}
		}
	}

	static HFONT make_font(int32_t px, const wchar_t* face) {
		if (px <= 0) return nullptr;
		LOGFONTW lf = {};
		lf.lfHeight = -px;
		lf.lfWeight = FW_NORMAL;
		lf.lfCharSet = DEFAULT_CHARSET;
		lf.lfQuality = CLEARTYPE_QUALITY;
		wcsncpy_s(lf.lfFaceName, face, _TRUNCATE);
		return CreateFont(&lf);
	}

	// Windows' own message font, retained for the process so a fallback handle stays valid.
	static HFONT system_font() {
		static HFONT f = [] {
			NONCLIENTMETRICSW m = {};
			m.cbSize = sizeof(m);
			if (SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, sizeof(m), &m, 0))
				if (HFONT font = CreateFontIndirectW(&m.lfMessageFont)) return font;
			return (HFONT)GetStockObject(DEFAULT_GUI_FONT);
		}();
		return f;
	}
};
