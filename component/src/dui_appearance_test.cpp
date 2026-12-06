#include "dui_appearance.h"
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <map>
#include <memory>
#include <new>

// Fail a real notification allocation in this standalone test executable.
static int allocations_before_failure = -1;

void* operator new(size_t size) {
	if (allocations_before_failure >= 0 && allocations_before_failure-- == 0) throw std::bad_alloc();
	if (void* block = std::malloc(size ? size : 1)) return block;
	throw std::bad_alloc();
}

void operator delete(void* block) noexcept { std::free(block); }
void operator delete(void* block, size_t) noexcept { std::free(block); }

#define CHECK(condition) do { \
	if (!(condition)) { \
		std::fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
		std::exit(1); \
	} \
} while (false)

static int height(HFONT font) {
	LOGFONTW spec{};
	CHECK(GetObjectW(font, sizeof(spec), &spec) == sizeof(spec));
	return -spec.lfHeight;
}

struct test_listener : ui_config_callback {
	std::function<void()> fonts_changed, colors_changed;
	void ui_fonts_changed() override { fonts_changed(); }
	void ui_colors_changed() override { colors_changed(); }
};

static void check_shutdown_during_element_notification() {
	std::map<int, std::shared_ptr<int>> children;
	children.emplace(1, std::make_shared<int>(1));
	children.emplace(2, std::make_shared<int>(2));
	const std::weak_ptr<int> first = children.at(1);
	std::vector<int> called;
	{
		auto visit = snapshot_dui_children(children, [](const auto& child) -> const auto& { return child; });
		visit([&](const auto& instance) {
			called.push_back(*instance);
			if (*instance == 1) {
				children.clear();
				children.emplace(2, std::make_shared<int>(20));
				CHECK(!first.expired());
				CHECK(*instance == 1);
			}
		});
	}
	CHECK(first.expired());
	CHECK((called == std::vector<int>{1}));
	CHECK(*children.at(2) == 20);
}

static std::vector<HFONT> released;
static BOOL WINAPI record_release(HGDIOBJ font) {
	released.push_back(static_cast<HFONT>(font));
	const BOOL ok = DeleteObject(font);
	CHECK(ok != FALSE);
	return ok;
}

static void check_font_dispatch_and_notifications() {
	dui_appearance<CreateFontIndirectW, record_release> appearance;
	cfg_listeners<ui_config_callback> listeners;
	auto ignore = [](const GUID&) {};
	CHECK(GetObjectType(appearance.query_font(ui_font_default)) == OBJ_FONT);

	dui_theme theme;
	theme.px = 13;
	theme.compact_px = 12;
	appearance.publish(theme, listeners, ignore);
	const HFONT old_body = appearance.query_font(ui_font_default);
	const HFONT old_compact = appearance.query_font(ui_font_tabs);
	const HFONT old_console = appearance.query_font(ui_font_console);
	CHECK(height(old_body) == 13);
	CHECK(height(old_compact) == 12);
	CHECK(height(old_console) == 13);
	CHECK(old_body != old_compact && old_body != old_console);
	CHECK(appearance.query_font(ui_font_statusbar) == old_compact);
	CHECK(appearance.query_font(ui_font_playlists) == old_body);
	CHECK(appearance.query_font(ui_font_lists) == old_body);

	std::vector<int> calls;
	const auto check_swap = [&] {
		CHECK(released.empty());
		CHECK(height(old_body) == 13);
		CHECK(height(old_compact) == 12);
		CHECK(height(old_console) == 13);
		CHECK(height(appearance.query_font(ui_font_default)) == 20);
		CHECK(height(appearance.query_font(ui_font_tabs)) == 18);
		CHECK(height(appearance.query_font(ui_font_console)) == 20);
		t_ui_color color = 0;
		CHECK(appearance.query_color(ui_color_background, color) && color == RGB(11, 22, 33));
	};
	test_listener listener;
	listener.fonts_changed = [&] { calls.push_back(1); check_swap(); };
	listener.colors_changed = [&] { calls.push_back(3); check_swap(); };
	listeners.add(&listener);
	theme.px = 20;
	theme.compact_px = 18;
	theme.back = RGB(11, 22, 33);
	const auto element_changed = [&](const GUID& what) {
		CHECK(what == ui_element_notify_font_changed || what == ui_element_notify_colors_changed);
		calls.push_back(what == ui_element_notify_font_changed ? 2 : 4);
		check_swap();
	};
	appearance.publish(theme, listeners, element_changed);
	CHECK((calls == std::vector<int>{1, 2, 3, 4}));
	CHECK((released == std::vector<HFONT>{old_body, old_compact, old_console}));

	calls.clear();
	appearance.publish(theme, listeners, element_changed);
	CHECK(calls.empty());
	const HFONT body = appearance.query_font(ui_font_default);
	const HFONT compact = appearance.query_font(ui_font_statusbar);
	listener.colors_changed = [&] { calls.push_back(3); };
	theme.dark = true;
	appearance.publish(theme, listeners, [&](const GUID& what) {
		CHECK(what == ui_element_notify_colors_changed);
		calls.push_back(4);
	});
	CHECK((calls == std::vector<int>{3, 4}));
	CHECK(appearance.query_font(ui_font_default) == body);
	CHECK(appearance.query_font(ui_font_statusbar) == compact);

	listeners.remove(&listener);
	appearance.publish({}, listeners, ignore);
}

static std::vector<LONG> created;
static HFONT WINAPI record_creation(const LOGFONTW* font) {
	created.push_back(-font->lfHeight);
	return CreateFontIndirectW(font);
}

static void check_compact_font_is_created_only_on_demand() {
	dui_appearance<record_creation> appearance;
	cfg_listeners<ui_config_callback> listeners;
	auto ignore = [](const GUID&) {};
	dui_theme theme;
	theme.px = 13;
	theme.compact_px = 12;
	appearance.publish(theme, listeners, ignore);
	CHECK(height(appearance.query_font(ui_font_default)) == 13);
	CHECK(height(appearance.query_font(ui_font_console)) == 13);
	CHECK((created == std::vector<LONG>{13, 13}));
	const HFONT tabs = appearance.query_font(ui_font_tabs);
	CHECK(appearance.query_font(ui_font_statusbar) == tabs);
	CHECK((created == std::vector<LONG>{13, 13, 12}));

	theme.px = 20;
	theme.compact_px = 18;
	appearance.publish(theme, listeners, ignore);
	CHECK((created == std::vector<LONG>{13, 13, 12, 20, 20}));
	CHECK(height(appearance.query_font(ui_font_statusbar)) == 18);
	CHECK((created == std::vector<LONG>{13, 13, 12, 20, 20, 18}));

	appearance.publish({}, listeners, ignore);
}

static void check_allocation_failure_keeps_the_published_theme() {
	released.clear();
	dui_appearance<CreateFontIndirectW, record_release> appearance;
	cfg_listeners<ui_config_callback> listeners;
	int notifications = 0;
	const auto element_changed = [&](const GUID&) { ++notifications; };
	dui_theme theme;
	theme.px = 13;
	theme.compact_px = 12;
	appearance.publish(theme, listeners, element_changed);
	const HFONT old_body = appearance.query_font(ui_font_default);
	const HFONT old_compact = appearance.query_font(ui_font_tabs);
	const HFONT old_console = appearance.query_font(ui_font_console);
	const auto old_background = theme.back;
	notifications = 0;
	test_listener listener;
	listener.fonts_changed = listener.colors_changed = [&] { ++notifications; };
	listeners.add(&listener);
	theme.px = 20;
	theme.compact_px = 18;
	theme.back = RGB(10, 20, 30);

	for (int budget : {0, 1}) {
		bool failed = false;
		allocations_before_failure = budget;
		try {
			appearance.publish(theme, listeners, element_changed);
		} catch (const std::bad_alloc&) {
			failed = true;
		}
		allocations_before_failure = -1;
		CHECK(failed && notifications == 0);
		CHECK(released.empty());
		CHECK(appearance.query_font(ui_font_default) == old_body);
		CHECK(appearance.query_font(ui_font_statusbar) == old_compact);
		t_ui_color color = 0;
		CHECK(appearance.query_color(ui_color_background, color) && color == old_background);
	}

	appearance.publish(theme, listeners, element_changed);
	CHECK(notifications == 4);
	CHECK((released == std::vector<HFONT>{old_body, old_compact, old_console}));
	CHECK(height(appearance.query_font(ui_font_default)) == 20);
	CHECK(height(appearance.query_font(ui_font_statusbar)) == 18);
	listeners.remove(&listener);
	appearance.publish({}, listeners, element_changed);
}

static void check_edit_mode_snapshot_failure_can_be_retried() {
	std::map<int, int> children{{1, 1}};
	bool editing = false;
	int notified = 0;
	auto prepare = [&] {
		auto visit = snapshot_dui_children(children, [](int child) { return child; });
		return [&, visit](const GUID& what) {
			CHECK(what == ui_element_notify_edit_mode_changed);
			CHECK(editing);
			visit([&](int child) { CHECK(child == 1); ++notified; });
		};
	};
	bool failed = false;
	allocations_before_failure = 0;
	try {
		publish_dui_edit_mode(editing, true, prepare);
	} catch (const std::bad_alloc&) {
		failed = true;
	}
	allocations_before_failure = -1;
	CHECK(failed && !editing && notified == 0);
	publish_dui_edit_mode(editing, true, prepare);
	CHECK(editing && notified == 1);
	publish_dui_edit_mode(editing, true, prepare);
	CHECK(notified == 1);
}

int main() {
	check_shutdown_during_element_notification();
	check_font_dispatch_and_notifications();
	check_compact_font_is_created_only_on_demand();
	check_allocation_failure_keeps_the_published_theme();
	check_edit_mode_snapshot_failure_can_be_retried();
	std::puts("dui_appearance_test: all checks passed");
}
