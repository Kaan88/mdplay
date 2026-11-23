// The SDK services the Rust UI needs, behind the C ABI of mdplay_abi.h. Main thread only.
#include "stdafx.h"
#include "mdplay_abi.h"
#include "pure.h"
#include "timing.h"
#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdarg>
#include <cstdio>
#include <cstdlib>
#include <map>
#include <memory>
#include <string>
#include <string_view>
#include <vector>

// {2B8E5C14-93D7-4F60-A1C8-7E0B3D6F9A42}
static const GUID guid_cfg_placement = { 0x2b8e5c14, 0x93d7, 0x4f60, { 0xa1, 0xc8, 0x7e, 0x0b, 0x3d, 0x6f, 0x9a, 0x42 } };
static cfg_string g_cfg_placement(guid_cfg_placement, "");

// The layout tree as text (D-015). Its own key, so the placement and the tree never overwrite each
// other and a broken one falls back on its own.
// {7C41D2A6-5E83-4B97-9A10-6D2F8C4E51B3}
static const GUID guid_cfg_layout = { 0x7c41d2a6, 0x5e83, 0x4b97, { 0x9a, 0x10, 0x6d, 0x2f, 0x8c, 0x4e, 0x51, 0xb3 } };
static cfg_string g_cfg_layout(guid_cfg_layout, "");

// No C++ exception may cross the extern "C" boundary into Rust: each entry point catches, reports to
// the foobar2000 console and returns a safe default.
#define MDP_TRY try {
#define MDP_CATCH(dflt) } catch (std::exception const& e) { console::complain("mdplay", e); return dflt; } catch (...) { return dflt; }
#define MDP_CATCH_VOID } catch (std::exception const& e) { console::complain("mdplay", e); } catch (...) {}

// pure.h carries its own copies of the two row limits so it builds without the ABI header; this is
// where the two are held together.
static_assert(k_row_scripts_max == MDP_ROW_SCRIPTS_MAX, "pure.h and mdplay_abi.h disagree");
static_assert(k_cell_max == MDP_CELL_MAX, "pure.h and mdplay_abi.h disagree");

// A compiled script by its text. One cache serves the status bar, the window title, every playlist
// column and the group key, so it is looked up by string_view (no allocation for a hit), it
// remembers a script that does not compile as a null entry (a bad column costs one compile, not one
// per row per frame), and it is bounded at 256 entries with a wholesale clear as the last resort.
static std::map<std::string, titleformat_object::ptr, std::less<>> g_tf_cache;

static titleformat_object::ptr tf_cached(const char* script) {
	auto it = g_tf_cache.find(std::string_view(script));
	if (it != g_tf_cache.end()) return it->second;
	titleformat_object::ptr obj;
	if (!titleformat_compiler::get()->compile(obj, script)) obj.reset();
	if (g_tf_cache.size() >= 256) g_tf_cache.clear();
	g_tf_cache.emplace(std::string(script), obj);
	return obj;
}

static int32_t copy_out(const char* s, size_t n, char* buf, int32_t cap) {
	if (!buf || cap <= 0) return -1;
	size_t k = n < (size_t)(cap - 1) ? n : (size_t)(cap - 1);
	memcpy(buf, s, k);
	buf[k] = 0;
	return (int32_t)k;
}

// ---- album groups (Phase 3 slice 2a, D-018) ---------------------------------------------------
// One derived index of the active playlist, never a copy of it: the items that start a group. A
// group's key is one script formatted from the item's own static info, and the header text takes the
// same path, so a header cannot disagree with its key. Built on the first mdp_host_pl_groups call
// after a content change: on the main thread up to g_sync_max items, above that on a below-normal
// worker whose result is installed through fb2k::inMainThread only if no change came since (a
// generation counter) and announced by MDP_EV_GROUPS. Nothing polls (D-011).

struct groups_t {
	std::string script;                          // the script the state below is for
	group_fsm fsm;                               // gen, state, dirty
	std::vector<int32_t> starts;                 // ascending; starts[0] == 0 when ready and non-empty
	std::shared_ptr<abort_callback_impl> abort;  // the running build's, if any
	t_size playlist = pfc::infinite_size;        // the playlist those starts describe
	t_size count = 0;                            // its item count when the build began
};
static groups_t g_groups;

// The largest playlist built on the main thread, and whether the first build after start goes to the
// worker regardless: placeholders, set from the cold measurement (D-018, §9.3).
static size_t g_sync_max = 2000;
static bool g_group_first_async = false;

static bool g_group_first_build = true;  // nothing built since start
static bool g_group_env_read = false;
static bool g_log_timing = false;
static std::wstring g_log_file;  // MDPLAY_LOG_FILE, empty when unset (then no file is ever touched)
static constexpr size_t k_group_chunk = 4096;  // items per batch query, and per abort check

// The test hooks: read once, at the first mdp_host_pl_groups (or the first timing line, whichever
// comes first, so a startup line is not lost), so a testbed run can drive the worker path
// (MDPLAY_GROUP_SYNC_MAX=0) and the timing lines (MDPLAY_LOG_TIMING=1) and, where the console cannot
// be read, a log file (MDPLAY_LOG_FILE). GetEnvironmentVariableA and strtoul do not throw; an
// absent, empty, garbage or too long a value is ignored.
static bool env_number(const char* name, unsigned long& out) {
	char buf[32];
	const DWORD n = GetEnvironmentVariableA(name, buf, (DWORD)sizeof buf);
	if (n == 0 || n >= (DWORD)sizeof buf) return false;
	char* end = nullptr;
	const unsigned long v = strtoul(buf, &end, 10);
	if (!end || end == buf || *end != 0 || v > INT32_MAX) return false;
	out = v;
	return true;
}

static void groups_read_env() {
	g_group_env_read = true;
	unsigned long v = 0;
	if (env_number("MDPLAY_GROUP_SYNC_MAX", v)) g_sync_max = (size_t)v;
	if (env_number("MDPLAY_LOG_TIMING", v)) g_log_timing = v != 0;
	try {
		// Read wide, so a path outside the ANSI code page names the right file. A shorter path than
		// this; a longer value is ignored like the others.
		wchar_t file[1024];
		const DWORD n = GetEnvironmentVariableW(L"MDPLAY_LOG_FILE", file, (DWORD)(sizeof file / sizeof file[0]));
		if (n == 0 || n >= (DWORD)(sizeof file / sizeof file[0])) return;
		g_log_file.assign(file, n);
	} catch (...) {}
}

// One timing line to the file MDPLAY_LOG_FILE names: opened for append, written, closed, never held
// open, so a reader sees every line and a crash costs at most the line in flight. Any failure is
// silently ignored: a measurement must never change what the component does.
static void timing_to_file(const char* line) {
	try {
		HANDLE h = CreateFileW(g_log_file.c_str(), FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE,
			nullptr, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
		if (h == INVALID_HANDLE_VALUE) return;
		char buf[520];
		size_t n = strlen(line);
		if (n > sizeof buf - 1) n = sizeof buf - 1;
		memcpy(buf, line, n);
		buf[n] = '\n';
		DWORD wrote = 0;
		WriteFile(h, buf, (DWORD)(n + 1), &wrote, nullptr);
		CloseHandle(h);
	} catch (...) {}
}

// The shim's one timing sink, shared with ui.cpp: nothing at all unless MDPLAY_LOG_TIMING is set,
// then the line to the foobar2000 console and, when MDPLAY_LOG_FILE is set too, the same line
// appended to that file (an off-screen testbed run cannot read the console).
void mdplay_timing(const char* fmt, ...) {
	try {
		if (!g_group_env_read) groups_read_env();
		if (!g_log_timing) return;
		char line[512];
		va_list ap;
		va_start(ap, fmt);
		const int n = vsnprintf(line, sizeof line, fmt, ap);
		va_end(ap);
		if (n < 0) return;
		console::info(line);
		if (!g_log_file.empty()) timing_to_file(line);
	} catch (...) {}
}

// One line per build, what §9.3 measures. t0 is taken before activeplaylist_get_all_items and read
// here once the starts are installed.
static void groups_log(size_t items, size_t groups, bool worker, bool batch, bool first,
	std::chrono::steady_clock::time_point t0) {
	const double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
	mdplay_timing("mdplay: groups: %zu items, %zu groups, %.2f ms (%s, %s, %s)", items, groups, ms,
		worker ? "worker" : "main thread", batch ? "batch" : "fallback", first ? "first" : "later");
}

// The one path both the key and the header text take: the script run over the item's own static
// info, with no playlist or playback fields. Safe off the main thread: run_hook builds a stack-local
// titleformat_hook_impl_file_info over the info it is given and the info is an immutable snapshot
// (D-018 names what would overturn that).
static void group_key(const playable_location& loc, const file_info& info,
	const titleformat_object::ptr& obj, pfc::string8& out) {
	out.reset();
	obj->run_hook(loc, &info, nullptr, out, nullptr);
}

// keys[i] becomes the hash of item base + i's group key, for count items (base + count <= n). A
// batch query (considerably faster than reading one record at a time) is preferred; the fallback
// reads each item's own info reference, which is never null. Infos arrive in any order, so every
// callback writes the index it was given. A record whose info is not loaded yet is formatted against
// empty info and regroups when the info read's on_items_modified arrives. queryMulti_ delivers its
// callbacks on the calling thread, so one compiled script is never run from two threads at once (the
// parallel query would do that, and run_hook's thread safety is not documented); nothing may escape
// a callback (rule 10), and in the worker an abort is noticed at once.
static bool keys_for(metadb_handle_list_cref items, const titleformat_object::ptr& obj, bool batch,
	abort_callback& abort, uint64_t* keys) {
	const size_t n = items.get_count();
	std::atomic<bool> failed{ false };
	file_info_impl empty;
	pfc::string8 out;
	metadb_v2::ptr rec;
	if (batch) rec = metadb_v2::tryGet();
	for (size_t base = 0; base < n; base += k_group_chunk) {
		abort.check();
		const size_t count = (std::min)(k_group_chunk, n - base);
		if (rec.is_valid()) {
			metadb_handle_list chunk;
			chunk.set_count(count);
			for (size_t i = 0; i < count; ++i) chunk[i] = items[base + i];
			auto on_info = [&](size_t idx, const metadb_v2_rec_t& r) {
				if (failed.load(std::memory_order_relaxed)) return;
				if (abort.is_aborting() || idx >= count) return;
				try {
					const file_info* info = r.info.is_valid() ? &r.info->info() : &empty;
					metadb_handle_ptr h = items[base + idx];
					pfc::string8 text;
					group_key(h->get_location(), *info, obj, text);
					keys[base + idx] = key_hash(text.c_str(), strlen(text.c_str()));
				} catch (...) {
					failed.store(true, std::memory_order_relaxed);
				}
			};
			rec->queryMulti_(chunk, on_info);
			if (failed.load()) return false;
			continue;
		}
		for (size_t i = base; i < base + count; ++i) {
			abort.check();
			metadb_handle_ptr h = items[i];
			metadb_info_container::ptr info = h->get_info_ref();
			group_key(h->get_location(), info->info(), obj, out);
			keys[i] = key_hash(out.c_str(), strlen(out.c_str()));
		}
	}
	return true;
}

// The items changed. Called at the top of every playlist content callback, before its
// MDP_EV_PLAYLIST, so a mdp_host_pl_groups call made while handling the event already builds anew.
// A full change aborts a running build and drops its starts; an info-only change lets it finish and
// asks once more instead. Never throws (rule 10).
static void groups_invalidate(bool info_only) {
	try {
		if (!g_groups.fsm.invalidate(info_only)) return;
		g_groups.starts.clear();
		g_groups.starts.shrink_to_fit();
		if (g_groups.abort) {
			g_groups.abort->abort();
			g_groups.abort.reset();
		}
	} catch (...) {}
}

// A build that cannot run or that failed: the groups are failed until the next playlist change.
static void groups_fail() {
	try {
		g_groups.fsm.st = group_fsm::failed;
		g_groups.fsm.dirty = false;
		g_groups.starts.clear();
		if (g_groups.abort) {
			g_groups.abort->abort();
			g_groups.abort.reset();
		}
	} catch (...) {}
}

// The answer to a ready state: the count of groups, and the first cap of them when asked for.
static int32_t groups_answer(int32_t* starts, int32_t cap) {
	const size_t n = g_groups.starts.size();
	if (starts && cap > 0) {
		const size_t k = (std::min)((size_t)cap, n);
		if (k) memcpy(starts, g_groups.starts.data(), k * sizeof(int32_t));
	}
	return (int32_t)n;
}

// Main thread. The worker's result arrives here; only a build whose generation is still the current
// one installs, and an aborted one is dropped without a word.
static void groups_complete(std::shared_ptr<abort_callback_impl> abort, uint32_t gen,
	std::shared_ptr<std::vector<int32_t>> res, bool ok, size_t items, bool worker, bool batch,
	bool first, std::chrono::steady_clock::time_point t0) {
	if (abort && abort->is_aborting()) return;
	switch (g_groups.fsm.complete(gen, ok)) {
	case group_fsm::install:
		if (res) g_groups.starts = std::move(*res);
		else g_groups.starts.clear();
		g_groups.abort.reset();
		groups_log(items, g_groups.starts.size(), worker, batch, first, t0);
		mdp_ui_event(MDP_EV_GROUPS, 0);
		break;
	case group_fsm::ask_again:
		// An info-only change came while the build ran: its item list is still the playlist's, its
		// infos may not be, so one new build follows and the view asks again.
		g_groups.starts.clear();
		g_groups.abort.reset();
		mdp_ui_event(MDP_EV_GROUPS, 0);
		break;
	case group_fsm::fail:
		g_groups.starts.clear();
		g_groups.abort.reset();
		break;
	case group_fsm::ignore:
	default:
		break;
	}
}

// The worker. fb2k::splitTask runs this body bare on a pfc::splitThread, so anything escaping it
// would end foobar2000: every path stays inside try/catch. It never touches g_groups or g_tf_cache;
// its own references keep the snapshot and the compiled script alive.
static void groups_worker(std::shared_ptr<metadb_handle_list> items, titleformat_object::ptr obj,
	std::shared_ptr<abort_callback_impl> abort, uint32_t gen, bool batch, bool first,
	std::chrono::steady_clock::time_point t0) {
	const size_t n = items->get_count();
	try {
		std::vector<uint64_t> keys(n, 0);
		const bool ok = keys_for(*items, obj, batch, *abort, keys.data());
		std::shared_ptr<std::vector<int32_t>> res;
		if (ok) {
			res = std::make_shared<std::vector<int32_t>>();
			group_starts(keys.data(), n, *res);
		}
		fb2k::inMainThread([abort, gen, res, ok, n, batch, first, t0] {
			try { groups_complete(abort, gen, res, ok, n, true, batch, first, t0); } catch (...) {}
		});
	} catch (exception_aborted const&) {
		// A playlist change or shutdown aborted the build; its generation moved with it.
	} catch (...) {
		try {
			fb2k::inMainThread([gen, n, batch, first, t0] {
				try { groups_complete(nullptr, gen, nullptr, false, n, true, batch, first, t0); } catch (...) {}
			});
		} catch (...) {}
	}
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

// Whether the groups still describe the active playlist as it is now: the state is ready or building
// and both the playlist and its item count are the ones the build saw. Used at init, where the first
// load has already built the groups and a second pass would double the start cost.
static bool groups_current() {
	if (g_groups.fsm.st != group_fsm::ready && g_groups.fsm.st != group_fsm::building) return false;
	auto pm = playlist_manager::get();
	const t_size pl = pm->get_active_playlist();
	if (pl == pfc::infinite_size) return g_groups.playlist == pfc::infinite_size;
	return pl == g_groups.playlist && pm->activeplaylist_get_item_count() == g_groups.count;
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
int32_t mdp_host_pl_format_row(int32_t index, const char* const* scripts, int32_t count,
	char* buf, int32_t cap) { MDP_TRY
	if (!scripts || !buf || count < 1 || count > MDP_ROW_SCRIPTS_MAX || cap < count) return -1;
	if (index < 0 || !has_active_playlist()) return -1;
	auto pm = playlist_manager::get();
	if ((t_size)index >= pm->activeplaylist_get_item_count()) return -1;
	// The formatter has nothing to format without the item's handle (a path that is gone, say);
	// its call has no result to check, so the handle is what says whether a row can be drawn.
	metadb_handle_ptr item;
	if (!pm->activeplaylist_get_item_handle(item, (t_size)index)) return -1;
	if (!item.is_valid()) return -1;
	// One handle lookup and one run per script, with the item as the context: %list_index% and the
	// playlist's own fields behave exactly as the single-format call did. A text's length comes from
	// strlen, so an embedded NUL in the formatter's output cannot smuggle in a second piece.
	std::string_view texts[MDP_ROW_SCRIPTS_MAX];
	pfc::string8 out[MDP_ROW_SCRIPTS_MAX];
	for (int32_t i = 0; i < count; ++i) {
		out[i].reset();
		const char* script = scripts[i];
		if (!script) continue;
		auto obj = tf_cached(script);
		if (!obj.is_valid()) continue;
		pm->activeplaylist_item_format_title((t_size)index, nullptr, out[i], obj, nullptr, playback_control::display_level_all);
		texts[i] = std::string_view(out[i].c_str(), strlen(out[i].c_str()));
	}
	return pack_row(texts, count, buf, cap);
MDP_CATCH(-1)
}
int32_t mdp_host_pl_groups(const char* script, int32_t* starts, int32_t cap) {
	try {
		if (!g_group_env_read) groups_read_env();
		if (!script || !*script) return -1;
		if (g_groups.script != script) {
			groups_invalidate(false);
			g_groups.script = script;
		}
		if (g_groups.fsm.st == group_fsm::ready) return groups_answer(starts, cap);
		if (g_groups.fsm.st == group_fsm::building) return -2;
		if (g_groups.fsm.st == group_fsm::failed) return -1;

		// stale: build. An empty or absent playlist has no groups and needs no script.
		if (!has_active_playlist()) {
			g_groups.fsm.st = group_fsm::ready;
			g_groups.starts.clear();
			g_groups.playlist = pfc::infinite_size;
			g_groups.count = 0;
			return 0;
		}
		auto pm = playlist_manager::get();
		const t_size pl = pm->get_active_playlist();
		const size_t n = pm->activeplaylist_get_item_count();
		if (n == 0) {
			g_groups.fsm.st = group_fsm::ready;
			g_groups.starts.clear();
			g_groups.playlist = pl;
			g_groups.count = 0;
			return 0;
		}
		auto obj = tf_cached(script);
		if (!obj.is_valid()) {
			groups_fail();
			return -1;
		}

		const auto t0 = std::chrono::steady_clock::now();
		const bool batch = metadb_v2::tryGet().is_valid();
		const bool first = g_group_first_build;
		g_group_first_build = false;

		if (n <= g_sync_max && !(g_group_first_async && first)) {
			// A pass runs only on a content change foobar2000 itself made, never on a timer, so the
			// main-thread path keeps idle CPU at zero (D-011). This is where the threshold is paid.
			metadb_handle_list items;
			pm->activeplaylist_get_all_items(items);
			const size_t count = items.get_count();
			g_groups.playlist = pl;
			g_groups.count = count;
			const uint32_t gen = g_groups.fsm.begin(false);
			std::vector<uint64_t> keys(count, 0);
			if (!keys_for(items, obj, batch, fb2k::noAbort, keys.data())) {
				groups_fail();
				return -1;
			}
			std::vector<int32_t> res;
			group_starts(keys.data(), count, res);
			// The pass finishes through the same state machine a worker's does, so an info-only change
			// raised while it ran is not lost: that leaves the state stale and the next ask rebuilds.
			// The map is the playlist's own either way, so it is answered now in both cases.
			const group_fsm::done done = g_groups.fsm.complete(gen, true);
			if (done == group_fsm::install || done == group_fsm::ask_again) {
				g_groups.starts = std::move(res);
				groups_log(count, g_groups.starts.size(), false, batch, first, t0);
				return groups_answer(starts, cap);
			}
			// Out of date: the playlist was replaced under the pass and its own event asks again.
			return -1;
		}

		// Above the threshold: the same keys on a below-normal worker. The handles go straight into
		// the snapshot the worker owns, so the playlist is walked once, not copied.
		auto snapshot = std::make_shared<metadb_handle_list>();
		pm->activeplaylist_get_all_items(*snapshot);
		g_groups.playlist = pl;
		g_groups.count = snapshot->get_count();
		const uint32_t gen = g_groups.fsm.begin(true);
		auto abort = std::make_shared<abort_callback_impl>();
		g_groups.abort = abort;
		try {
			fb2k::splitTask(pfc::thread::argWinPriority(THREAD_PRIORITY_BELOW_NORMAL),
				[snapshot, obj, abort, gen, batch, first, t0] {
					groups_worker(snapshot, obj, abort, gen, batch, first, t0);
				});
		} catch (...) {
			groups_fail();
			return -1;
		}
		return -2;
	} catch (std::exception const& e) {
		console::complain("mdplay", e);
		groups_fail();
		return -1;
	} catch (...) {
		groups_fail();
		return -1;
	}
}
int32_t mdp_host_pl_group_text(int32_t index, const char* script, char* buf, int32_t cap) { MDP_TRY
	if (!script || !buf || cap <= 0) return -1;
	if (index < 0 || !has_active_playlist()) return -1;
	auto pm = playlist_manager::get();
	if ((t_size)index >= pm->activeplaylist_get_item_count()) return -1;
	metadb_handle_ptr item;
	if (!pm->activeplaylist_get_item_handle(item, (t_size)index)) return -1;
	if (!item.is_valid()) return -1;
	auto obj = tf_cached(script);
	if (!obj.is_valid()) return -1;
	// The key's own path, over the item's static info: the header always reads as its key, with no
	// playlist or playback fields (a playing stream shows its static album, as its key does).
	pfc::string8 out;
	metadb_info_container::ptr info = item->get_info_ref();
	group_key(item->get_location(), info->info(), obj, out);
	const size_t n = strlen(out.c_str());
	const size_t k = utf8_cut(out.c_str(), n, (size_t)(cap - 1));
	memcpy(buf, out.c_str(), k);
	buf[k] = 0;
	return (int32_t)k;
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
void mdp_host_shutdown(void) { MDP_TRY
	// A posted completion then finds a newer generation and does nothing, and a running build is
	// aborted so foobar2000's shutdown does not wait on it.
	groups_invalidate(false);
	g_tf_cache.clear();
MDP_CATCH_VOID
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
//
// The album groups are marked stale before each of those events: a full change aborts a running
// build, while on_items_modified (a tag or statistics write, the late info read after an add) only
// asks for one more build, so a burst of them costs one rebuild (D-018).
namespace {
	class mdplay_playlist_callback : public playlist_callback_single_impl_base {
	public:
		mdplay_playlist_callback() : playlist_callback_single_impl_base(
			flag_on_items_added | flag_on_items_reordered | flag_on_items_removed |
			flag_on_items_modified | flag_on_items_replaced |
			flag_on_items_selection_change | flag_on_item_focus_change | flag_on_playlist_switch) {}
		void on_items_added(t_size, metadb_handle_list_cref, const bit_array&) override { groups_invalidate(false); mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void on_items_reordered(const t_size*, t_size) override { groups_invalidate(false); mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void on_items_removed(const bit_array&, t_size, t_size) override { groups_invalidate(false); mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void on_items_modified(const bit_array&) override { groups_invalidate(true); mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void on_items_replaced(const bit_array&, const pfc::list_base_const_t<playlist_callback::t_on_items_replaced_entry>&) override {
			groups_invalidate(false);
			mdp_ui_event(MDP_EV_PLAYLIST, 0);
		}
		void on_playlist_switch() override { groups_invalidate(false); mdp_ui_event(MDP_EV_PLAYLIST, 0); }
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
				// on_init runs after the main window exists, so the first load inside mdp_ui_init
				// came before these callbacks were registered, and whatever changed in between would
				// otherwise leave stale cells. The groups need no second pass, though: that load
				// already built them, so they are kept when the playlist and its item count are
				// still the ones the build saw; invalidating here would run the pass twice at every
				// start. Residual risk: a change between that load and here that keeps the count (a
				// tag edit, an in-place replace) is unseen, and the headers show the old text until
				// the next change.
				if (!groups_current()) groups_invalidate(false);
				mdp_ui_event(MDP_EV_PLAYLIST, 0);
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
