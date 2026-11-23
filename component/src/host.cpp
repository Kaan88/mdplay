// The SDK services the Rust UI needs, behind the C ABI of mdplay_abi.h. Main thread only.
#include "stdafx.h"
#include "mdplay_abi.h"
#include <map>
#include <string>

// {2B8E5C14-93D7-4F60-A1C8-7E0B3D6F9A42}
static const GUID guid_cfg_placement = { 0x2b8e5c14, 0x93d7, 0x4f60, { 0xa1, 0xc8, 0x7e, 0x0b, 0x3d, 0x6f, 0x9a, 0x42 } };
static cfg_string g_cfg_placement(guid_cfg_placement, "");

static int32_t copy_out(const char* s, size_t n, char* buf, int32_t cap) {
	if (!buf || cap <= 0) return -1;
	size_t k = n < (size_t)(cap - 1) ? n : (size_t)(cap - 1);
	memcpy(buf, s, k);
	buf[k] = 0;
	return (int32_t)k;
}

extern "C" {

void mdp_host_pb_command(int32_t cmd) {
	auto pc = playback_control::get();
	switch (cmd) {
	case MDP_PB_STOP: pc->stop(); break;
	case MDP_PB_PLAY: if (pc->is_playing() && pc->is_paused()) pc->pause(false); else pc->start(playback_control::track_command_play); break;
	case MDP_PB_PAUSE: if (pc->is_playing()) pc->toggle_pause(); break;
	case MDP_PB_PREV: pc->start(playback_control::track_command_prev); break;
	case MDP_PB_NEXT: pc->start(playback_control::track_command_next); break;
	case MDP_PB_RANDOM: pc->start(playback_control::track_command_rand); break;
	}
}

int32_t mdp_host_pb_state(void) {
	auto pc = playback_control::get();
	int32_t s = 0;
	if (pc->is_playing()) {
		s |= 1;
		if (pc->is_paused()) s |= 2;
		if (pc->playback_can_seek()) s |= 4;
	}
	return s;
}
double mdp_host_pb_position(void) { return playback_control::get()->playback_get_position(); }
double mdp_host_pb_length(void) { return playback_control::get()->playback_get_length(); }
void mdp_host_pb_seek(double t) { playback_control::get()->playback_seek(t); }
float mdp_host_volume_get(void) { return playback_control::get()->get_volume(); }
void mdp_host_volume_set(float db) { playback_control::get()->set_volume(db); }

int32_t mdp_host_order_count(void) { return (int32_t)playlist_manager::get()->playback_order_get_count(); }
int32_t mdp_host_order_name(int32_t i, char* buf, int32_t cap) {
	auto pm = playlist_manager::get();
	if (i < 0 || (size_t)i >= pm->playback_order_get_count()) return -1;
	const char* n = pm->playback_order_get_name((size_t)i);
	return copy_out(n, strlen(n), buf, cap);
}
int32_t mdp_host_order_get(void) { return (int32_t)playlist_manager::get()->playback_order_get_active(); }
void mdp_host_order_set(int32_t i) {
	auto pm = playlist_manager::get();
	if (i >= 0 && (size_t)i < pm->playback_order_get_count()) pm->playback_order_set_active((size_t)i);
}

int32_t mdp_host_format_playing(const char* script, char* buf, int32_t cap) {
	static std::map<std::string, titleformat_object::ptr> cache;
	if (!script) return -1;
	auto it = cache.find(script);
	if (it == cache.end()) {
		titleformat_object::ptr obj;
		if (!titleformat_compiler::get()->compile(obj, script)) return -1;
		if (cache.size() > 64) cache.clear();
		it = cache.emplace(script, obj).first;
	}
	pfc::string8 out;
	if (!playback_control::get()->playback_format_title(nullptr, out, it->second, nullptr, playback_control::display_level_all)) return -1;
	return copy_out(out.c_str(), out.length(), buf, cap);
}

void mdp_host_cmd(int32_t cmd) {
	switch (cmd) {
	case MDP_CMD_PREFERENCES: standard_commands::main_preferences(); break;
	case MDP_CMD_EXIT: standard_commands::main_exit(); break;
	case MDP_CMD_SWITCH_DEFAULT_UI:
		// The core exposes no API to change the user interface module; the choice lives in
		// Preferences > Display > User interface module, so open that page.
		ui_control::get()->show_preferences(preferences_page::guid_display);
		break;
	}
}

int32_t mdp_host_key(uint32_t vk) {
	return keyboard_shortcut_manager::get()->on_keydown_auto(vk) ? 1 : 0;
}

int32_t mdp_host_cfg_get(char* buf, int32_t cap) {
	pfc::string8 v = g_cfg_placement.get();
	return copy_out(v.c_str(), v.length(), buf, cap);
}
void mdp_host_cfg_set(const char* v) { g_cfg_placement.set(v ? v : ""); }

void mdp_host_log(const char* text) { console::info(text); }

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
