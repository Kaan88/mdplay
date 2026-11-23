// The SDK services the Rust UI needs, behind the C ABI of mdplay_abi.h. Main thread only.
#include "stdafx.h"
#include "mdplay_abi.h"
#include <map>
#include <string>

// {2B8E5C14-93D7-4F60-A1C8-7E0B3D6F9A42}
static const GUID guid_cfg_placement = { 0x2b8e5c14, 0x93d7, 0x4f60, { 0xa1, 0xc8, 0x7e, 0x0b, 0x3d, 0x6f, 0x9a, 0x42 } };
static cfg_string g_cfg_placement(guid_cfg_placement, "");

// The layout tree as text (D-014). Its own key, so the placement and the tree never overwrite each
// other and a broken one falls back on its own.
// {7C41D2A6-5E83-4B97-9A10-6D2F8C4E51B3}
static const GUID guid_cfg_layout = { 0x7c41d2a6, 0x5e83, 0x4b97, { 0x9a, 0x10, 0x6d, 0x2f, 0x8c, 0x4e, 0x51, 0xb3 } };
static cfg_string g_cfg_layout(guid_cfg_layout, "");

// No C++ exception may cross the extern "C" boundary into Rust: each entry point catches, reports to
// the foobar2000 console and returns a safe default.
#define MDP_TRY try {
#define MDP_CATCH(dflt) } catch (std::exception const& e) { console::complain("mdplay", e); return dflt; } catch (...) { return dflt; }
#define MDP_CATCH_VOID } catch (std::exception const& e) { console::complain("mdplay", e); } catch (...) {}

static std::map<std::string, titleformat_object::ptr> g_tf_cache;

// A compiled script by its text; the same cache serves the status bar and the playlist rows.
static titleformat_object::ptr tf_cached(const char* script) {
	auto it = g_tf_cache.find(script);
	if (it == g_tf_cache.end()) {
		titleformat_object::ptr obj;
		if (!titleformat_compiler::get()->compile(obj, script)) return nullptr;
		if (g_tf_cache.size() > 64) g_tf_cache.clear();
		it = g_tf_cache.emplace(script, obj).first;
	}
	return it->second;
}

static int32_t copy_out(const char* s, size_t n, char* buf, int32_t cap) {
	if (!buf || cap <= 0) return -1;
	size_t k = n < (size_t)(cap - 1) ? n : (size_t)(cap - 1);
	memcpy(buf, s, k);
	buf[k] = 0;
	return (int32_t)k;
}

extern "C" {

void mdp_host_pb_command(int32_t cmd) { MDP_TRY
	auto pc = playback_control::get();
	switch (cmd) {
	case MDP_PB_STOP: pc->stop(); break;
	case MDP_PB_PLAY: if (pc->is_playing() && pc->is_paused()) pc->pause(false); else pc->start(playback_control::track_command_play); break;
	case MDP_PB_PAUSE: if (pc->is_playing()) pc->toggle_pause(); break;
	case MDP_PB_PREV: pc->start(playback_control::track_command_prev); break;
	case MDP_PB_NEXT: pc->start(playback_control::track_command_next); break;
	case MDP_PB_RANDOM: pc->start(playback_control::track_command_rand); break;
	}
MDP_CATCH_VOID
}
int32_t mdp_host_pb_state(void) { MDP_TRY
	auto pc = playback_control::get();
	int32_t s = 0;
	if (pc->is_playing()) {
		s |= 1;
		if (pc->is_paused()) s |= 2;
		if (pc->playback_can_seek()) s |= 4;
	}
	return s;
MDP_CATCH(0)
}
double mdp_host_pb_position(void) { MDP_TRY return playback_control::get()->playback_get_position(); MDP_CATCH(0)
}
double mdp_host_pb_length(void) { MDP_TRY return playback_control::get()->playback_get_length(); MDP_CATCH(0)
}
void mdp_host_pb_seek(double t) { MDP_TRY playback_control::get()->playback_seek(t); MDP_CATCH_VOID
}
float mdp_host_volume_get(void) { MDP_TRY return playback_control::get()->get_volume(); MDP_CATCH(0)
}
void mdp_host_volume_set(float db) { MDP_TRY playback_control::get()->set_volume(db); MDP_CATCH_VOID
}
int32_t mdp_host_order_count(void) { MDP_TRY return (int32_t)playlist_manager::get()->playback_order_get_count(); MDP_CATCH(0)
}
int32_t mdp_host_order_name(int32_t i, char* buf, int32_t cap) { MDP_TRY
	auto pm = playlist_manager::get();
	if (i < 0 || (size_t)i >= pm->playback_order_get_count()) return -1;
	const char* n = pm->playback_order_get_name((size_t)i);
	return copy_out(n, strlen(n), buf, cap);
MDP_CATCH(-1)
}
int32_t mdp_host_order_get(void) { MDP_TRY return (int32_t)playlist_manager::get()->playback_order_get_active(); MDP_CATCH(0)
}
void mdp_host_order_set(int32_t i) { MDP_TRY
	auto pm = playlist_manager::get();
	if (i >= 0 && (size_t)i < pm->playback_order_get_count()) pm->playback_order_set_active((size_t)i);
MDP_CATCH_VOID
}
int32_t mdp_host_format_playing(const char* script, char* buf, int32_t cap) { MDP_TRY
	if (!script) return -1;
	auto obj = tf_cached(script);
	if (!obj.is_valid()) return -1;
	pfc::string8 out;
	if (!playback_control::get()->playback_format_title(nullptr, out, obj, nullptr, playback_control::display_level_all)) return -1;
	return copy_out(out.c_str(), out.length(), buf, cap);
MDP_CATCH(-1)
}

// ---- the active playlist (the playlist view) -------------------------------------------------

static bool has_active_playlist() {
	auto pm = playlist_manager::get();
	return pm->get_active_playlist() != pfc::infinite_size;
}

int32_t mdp_host_pl_count(void) { MDP_TRY
	if (!has_active_playlist()) return 0;
	return (int32_t)playlist_manager::get()->activeplaylist_get_item_count();
MDP_CATCH(0)
}
int32_t mdp_host_pl_focus(void) { MDP_TRY
	if (!has_active_playlist()) return -1;
	t_size f = playlist_manager::get()->activeplaylist_get_focus_item();
	return f == pfc::infinite_size ? -1 : (int32_t)f;
MDP_CATCH(-1)
}
int32_t mdp_host_pl_playing(void) { MDP_TRY
	auto pm = playlist_manager::get();
	t_size pl = pfc::infinite_size, item = pfc::infinite_size;
	if (!pm->get_playing_item_location(&pl, &item)) return -1;
	if (pl != pm->get_active_playlist()) return -1;
	return (int32_t)item;
MDP_CATCH(-1)
}
int32_t mdp_host_pl_format_item(const char* script, int32_t index, char* buf, int32_t cap) { MDP_TRY
	if (!script || index < 0 || !has_active_playlist()) return -1;
	auto pm = playlist_manager::get();
	if ((t_size)index >= pm->activeplaylist_get_item_count()) return -1;
	// The formatter has nothing to format without the item's handle (a path that is gone, say);
	// its call has no result to check, so the handle is what says whether a row can be drawn.
	metadb_handle_ptr item;
	if (!pm->activeplaylist_get_item_handle(item, (t_size)index)) return -1;
	if (!item.is_valid()) return -1;
	auto obj = tf_cached(script);
	if (!obj.is_valid()) return -1;
	pfc::string8 out;
	pm->activeplaylist_item_format_title((t_size)index, nullptr, out, obj, nullptr, playback_control::display_level_all);
	return copy_out(out.c_str(), out.length(), buf, cap);
MDP_CATCH(-1)
}
int32_t mdp_host_pl_selection(int32_t first, uint8_t* buf, int32_t cap) { MDP_TRY
	if (!buf || cap <= 0 || first < 0) return -1;
	auto pm = playlist_manager::get();
	if (!has_active_playlist()) return 0;
	t_size n = pm->activeplaylist_get_item_count();
	for (int32_t i = 0; i < cap; i++) {
		t_size item = (t_size)first + (t_size)i;
		buf[i] = item < n && pm->activeplaylist_is_item_selected(item) ? 1 : 0;
	}
	return (int32_t)n;
MDP_CATCH(-1)
}
void mdp_host_pl_select(int32_t index) { MDP_TRY
	if (index < 0 || !has_active_playlist()) return;
	auto pm = playlist_manager::get();
	if ((t_size)index >= pm->activeplaylist_get_item_count()) return;
	// One selection, as a click makes: the old selection goes, then this item is the only one.
	pm->activeplaylist_clear_selection();
	pm->activeplaylist_set_selection_single((t_size)index, true);
	pm->activeplaylist_set_focus_item((t_size)index);
	pm->activeplaylist_ensure_visible((t_size)index);
MDP_CATCH_VOID
}
void mdp_host_pl_play(int32_t index) { MDP_TRY
	if (index < 0 || !has_active_playlist()) return;
	auto pm = playlist_manager::get();
	if ((t_size)index >= pm->activeplaylist_get_item_count()) return;
	pm->activeplaylist_execute_default_action((t_size)index);
MDP_CATCH_VOID
}
void mdp_host_cmd(int32_t cmd) { MDP_TRY
	switch (cmd) {
	case MDP_CMD_PREFERENCES: standard_commands::main_preferences(); break;
	case MDP_CMD_EXIT: standard_commands::main_exit(); break;
	case MDP_CMD_SWITCH_DEFAULT_UI:
		// The core exposes no API to change the user interface module; the choice lives in
		// Preferences > Display > User interface module, so open that page.
		ui_control::get()->show_preferences(preferences_page::guid_display);
		break;
	}
MDP_CATCH_VOID
}
int32_t mdp_host_key(uint32_t vk) { MDP_TRY
	return keyboard_shortcut_manager::get()->on_keydown_auto(vk) ? 1 : 0;
MDP_CATCH(0)
}
int32_t mdp_host_cfg_get(char* buf, int32_t cap) { MDP_TRY
	pfc::string8 v = g_cfg_placement.get();
	return copy_out(v.c_str(), v.length(), buf, cap);
MDP_CATCH(-1)
}
void mdp_host_cfg_set(const char* v) { MDP_TRY g_cfg_placement.set(v ? v : ""); MDP_CATCH_VOID
}
int32_t mdp_host_layout_get(char* buf, int32_t cap) { MDP_TRY
	pfc::string8 v = g_cfg_layout.get();
	return copy_out(v.c_str(), v.length(), buf, cap);
MDP_CATCH(-1)
}
void mdp_host_layout_set(const char* v) { MDP_TRY g_cfg_layout.set(v ? v : ""); MDP_CATCH_VOID
}
void mdp_host_log(const char* text) { MDP_TRY console::info(text); MDP_CATCH_VOID
}
void mdp_host_shutdown(void) { MDP_TRY g_tf_cache.clear(); MDP_CATCH_VOID
}

} // extern "C"

// ---- playback events forwarded to Rust --------------------------------------------------------
namespace {
	class mdplay_play_callback : public play_callback_static {
	public:
		unsigned get_flags() override {
			return flag_on_playback_new_track | flag_on_playback_stop | flag_on_playback_pause | flag_on_playback_seek |
				flag_on_playback_time | flag_on_volume_change | flag_on_playback_dynamic_info_track | flag_on_playback_edited;
		}
		void on_playback_starting(play_control::t_track_command, bool) override {}
		void on_playback_new_track(metadb_handle_ptr) override { mdp_ui_event(MDP_EV_NEW_TRACK, 0); }
		void on_playback_stop(play_control::t_stop_reason r) override { mdp_ui_event(MDP_EV_STOP, (double)r); }
		void on_playback_seek(double t) override { mdp_ui_event(MDP_EV_SEEK, t); }
		void on_playback_pause(bool p) override { mdp_ui_event(MDP_EV_PAUSE, p ? 1 : 0); }
		void on_playback_edited(metadb_handle_ptr) override { mdp_ui_event(MDP_EV_NEW_TRACK, 0); }
		void on_playback_dynamic_info(const file_info&) override {}
		void on_playback_dynamic_info_track(const file_info&) override { mdp_ui_event(MDP_EV_NEW_TRACK, 0); }
		void on_playback_time(double t) override { mdp_ui_event(MDP_EV_TIME, t); }
		void on_volume_change(float v) override { mdp_ui_event(MDP_EV_VOLUME, v); }
	};
	static play_callback_static_factory_t<mdplay_play_callback> g_pcb;
}

// The playback order can be changed elsewhere (Playback menu, another component). There is no UI
// timer polling for it, so the change arrives as an event. The callback exists between init and quit.
namespace {
	class mdplay_order_callback : public playlist_callback_single_impl_base {
	public:
		mdplay_order_callback() : playlist_callback_single_impl_base(flag_on_playback_order_changed) {}
		void on_playback_order_changed(t_size index) override { mdp_ui_event(MDP_EV_ORDER, (double)index); }
	};
}

// The active playlist can change from anywhere (another component, foobar2000's own commands, an
// external file operation). Content changes arrive as MDP_EV_PLAYLIST so the view re-formats the
// rows it shows; selection and focus changes as MDP_EV_SELECTION, which never re-formats. Both are
// event-driven: nothing polls, and nothing is registered for on_items_modified_fromplayback, which
// would fire on every playback tick.
namespace {
	class mdplay_playlist_callback : public playlist_callback_single_impl_base {
	public:
		mdplay_playlist_callback() : playlist_callback_single_impl_base(
			flag_on_items_added | flag_on_items_reordered | flag_on_items_removed |
			flag_on_items_modified | flag_on_items_replaced |
			flag_on_items_selection_change | flag_on_item_focus_change | flag_on_playlist_switch) {}
		void on_items_added(t_size, metadb_handle_list_cref, const bit_array&) override { mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void on_items_reordered(const t_size*, t_size) override { mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void on_items_removed(const bit_array&, t_size, t_size) override { mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void on_items_modified(const bit_array&) override { mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void on_items_replaced(const bit_array&, const pfc::list_base_const_t<playlist_callback::t_on_items_replaced_entry>&) override {
			mdp_ui_event(MDP_EV_PLAYLIST, 0);
		}
		void on_playlist_switch() override { mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void on_items_selection_change(const bit_array&, const bit_array&) override { mdp_ui_event(MDP_EV_SELECTION, 0); }
		void on_item_focus_change(t_size, t_size) override { mdp_ui_event(MDP_EV_SELECTION, 0); }
	};

	class mdplay_initquit : public initquit {
		std::unique_ptr<mdplay_order_callback> m_order;
		std::unique_ptr<mdplay_playlist_callback> m_playlist;
	public:
		void on_init() override {
			// An allocation that throws here would unwind out of foobar2000's own init chain: the
			// callback is a nicety, the component is not, so a failure leaves it out.
			try {
				m_order = std::make_unique<mdplay_order_callback>();
				m_playlist = std::make_unique<mdplay_playlist_callback>();
			} catch (std::exception const& e) {
				console::complain("mdplay", e);
				m_order.reset();
				m_playlist.reset();
			} catch (...) {}
		}
		void on_quit() override {
			m_order.reset();
			m_playlist.reset();
		}
	};
	static initquit_factory_t<mdplay_initquit> g_initquit;
}
