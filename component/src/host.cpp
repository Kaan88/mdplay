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
	auto it = g_tf_cache.find(script);
	if (it == g_tf_cache.end()) {
		titleformat_object::ptr obj;
		if (!titleformat_compiler::get()->compile(obj, script)) return -1;
		if (g_tf_cache.size() > 64) g_tf_cache.clear();
		it = g_tf_cache.emplace(script, obj).first;
	}
	pfc::string8 out;
	if (!playback_control::get()->playback_format_title(nullptr, out, it->second, nullptr, playback_control::display_level_all)) return -1;
	return copy_out(out.c_str(), out.length(), buf, cap);
MDP_CATCH(-1)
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
}void mdp_host_shutdown(void) { g_tf_cache.clear(); }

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

	class mdplay_initquit : public initquit {
		std::unique_ptr<mdplay_order_callback> m_order;
	public:
		void on_init() override { m_order = std::make_unique<mdplay_order_callback>(); }
		void on_quit() override { m_order.reset(); }
	};
	static initquit_factory_t<mdplay_initquit> g_initquit;
}
