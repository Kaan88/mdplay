// The SDK services the Rust UI needs, behind the C ABI of mdplay_abi.h. Main thread only.
#include "stdafx.h"
#include "mdplay_abi.h"
#include "pure.h"
#include "drag_origin.h"
#include "timing.h"
#include "dui.h"
#include "vis.h"
#include "shim_guards.h"
#include <shobjidl.h>
#include "status_totals.h"
#include "titleformat_cache.h"
#include <winhttp.h>
#include <bit>
#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdarg>
#include <cstdio>
#include <cstdlib>
#include <map>
#include <mutex>
#include <memory>
#include <string>
#include <string_view>
#include <vector>

// {2B8E5C14-93D7-4F60-A1C8-7E0B3D6F9A42}
static const GUID guid_cfg_placement = { 0x2b8e5c14, 0x93d7, 0x4f60, { 0xa1, 0xc8, 0x7e, 0x0b, 0x3d, 0x6f, 0x9a, 0x42 } };
static int32_t copy_out(const char*, size_t, char*, int32_t);
static cfg_string g_offsets({0xd6b7e14b,0xd463,0x42a2,{0x98,0x99,0x0a,0xff,0xa5,0xdd,0xee,0x00}}, "");
int32_t mdp_host_offsets_get(char* buf, int32_t cap) { MDP_TRY
    pfc::string8 v = g_offsets.get();
    return copy_out(v.c_str(), v.length(), buf, cap);
MDP_CATCH(-1)
}
void mdp_host_offsets_set(const char* text) { MDP_TRY
    g_offsets.set(text ? text : "");
MDP_CATCH_VOID
}

int32_t mdp_host_start_work(void* job) { MDP_TRY
    fb2k::splitTask([job] {
        mdp_ui_work(job);
        try {
            fb2k::inMainThread([] { mdp_ui_event(MDP_EV_LYRICS, 0); });
        } catch (...) {}
    });
    return 1;
MDP_CATCH(0)
}

namespace {
    http_gate<abort_callback_impl> http;

    void CALLBACK expire_http(void* context, BOOLEAN) noexcept {
        try { static_cast<abort_callback_impl*>(context)->abort(); } catch (...) {}
    }

    // Never hold the mutex over a host call or wait for a timer on the UI thread.
    struct http_scope {
        abort_callback_impl abort;
        HANDLE timer = nullptr;
        bool registered = false;
        bool start(const void* token) {
            registered = http.enter(token, abort, [token] { return mdp_ui_http_live(token) != 0; });
            return registered && CreateTimerQueueTimer(&timer, nullptr, expire_http, &abort,
                10000, 0, WT_EXECUTEONLYONCE);
        }
        ~http_scope() {
            if (registered) http.leave(abort);
            if (timer) DeleteTimerQueueTimer(nullptr, timer, INVALID_HANDLE_VALUE);
        }
    };
}
void mdp_host_http_cancel(const void* token) { MDP_TRY
    http.cancel(token);
MDP_CATCH_VOID
}
int32_t mdp_host_http_get(const void* token, const char* url, const char* agent, uint8_t* data, int32_t cap, int32_t* status_rate) {
    // Network errors may contain the URL. Do not log them.
    try {
        http_scope scope;
        if (!url || !agent || !data || cap <= 0 || !token || !scope.start(token)) return -1;
        fb2k::abort_notify shutdown(fb2k::mainAborter(), [&scope] { scope.abort.abort(); });
        scope.abort.check();
        auto request = http_client::get()->create_request("GET");
        request->add_header("User-Agent", agent);
        scope.abort.check();
        auto stream = status_rate ? request->run_ex(url, scope.abort) : request->run(url, scope.abort);
        if (status_rate) {
            http_reply::ptr reply;
            if (!stream->service_query_t(reply)) return -1;
            pfc::string8 status;
            reply->get_status(status);
            const auto code = strtol(status.c_str(), nullptr, 10);
            if (code < 100 || code > 599) return -1;
            status_rate[0] = static_cast<int32_t>(code);
            int slot = 1;
            for (const char* name : {"X-RateLimit-Remaining", "X-RateLimit-Reset-In", "Retry-After"}) {
                pfc::string8 text;
                if (reply->get_http_header(name, text)) {
                    char* end = nullptr;
                    const auto n = strtol(text.c_str(), &end, 10);
                    if (end != text.c_str() && n >= 0) status_rate[slot] = static_cast<int32_t>(n);
                }
                ++slot;
            }
            if (code < 200 || code >= 300) return 0;
        }
        size_t used = 0;
        while (used < size_t(cap)) {
            scope.abort.check();
            const auto n = stream->read(data + used, size_t(cap) - used, scope.abort);
            if (!n) return int32_t(used);
            used += n;
        }
        uint8_t extra;
        return stream->read(&extra, 1, scope.abort) ? -1 : cap;
    } catch (...) { return -1; }
}

// The SDK does not specify redirect handling. For the two authenticated
// reads only, load the operating system's WinHTTP on the worker. This entry
// point takes an artist and list number, never a URL or arbitrary headers.
int32_t mdp_host_popularity(const void* token, const char* agent, const char* artist, int32_t list,
    const uint8_t* secret, int32_t length, uint8_t* data, int32_t cap, int32_t* status_rate) {
    try {
        if (!agent || !artist || !token || !secret || !data || !status_rate ||
            length <= 0 || length > 512 || cap != 4 * 1024 * 1024) return -1;
        const auto path = popularity_path(artist, list);
        if (path.empty()) return -1;
        for (int32_t i = 0; i < length; ++i) if (secret[i] < 33 || secret[i] > 126) return -1;
        http_scope scope;
        if (!scope.start(token)) return -1;
        fb2k::abort_notify shutdown(fb2k::mainAborter(), [&scope] { scope.abort.abort(); });

        struct module {
            HMODULE h = LoadLibraryExW(L"winhttp.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
            ~module() { if (h) FreeLibrary(h); }
        } lib;
        if (!lib.h) return -1;
#define MDP_WINHTTP(name) \
        const auto name = std::bit_cast<decltype(&::WinHttp##name)>(GetProcAddress(lib.h, "WinHttp" #name)); \
        if (!name) return -1
        MDP_WINHTTP(Open);
        MDP_WINHTTP(CloseHandle);
        MDP_WINHTTP(SetTimeouts);
        MDP_WINHTTP(Connect);
        MDP_WINHTTP(OpenRequest);
        MDP_WINHTTP(SetOption);
        MDP_WINHTTP(SendRequest);
        MDP_WINHTTP(ReceiveResponse);
        MDP_WINHTTP(QueryHeaders);
        MDP_WINHTTP(ReadData);
#undef MDP_WINHTTP

        using handle = std::unique_ptr<void, decltype(&::WinHttpCloseHandle)>;
        const std::wstring user_agent(agent, agent + strlen(agent));
        handle session(Open(user_agent.c_str(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0), CloseHandle);
        if (!session || !SetTimeouts(session.get(), 3000, 3000, 3000, 5000)) return -1;
        handle conn(Connect(session.get(), L"api.listenbrainz.org", INTERNET_DEFAULT_HTTPS_PORT, 0), CloseHandle);
        if (!conn) return -1;
        handle req(OpenRequest(conn.get(), L"GET", path.c_str(), nullptr, WINHTTP_NO_REFERER,
            WINHTTP_DEFAULT_ACCEPT_TYPES, WINHTTP_FLAG_SECURE), CloseHandle);
        DWORD policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        DWORD disable = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_REDIRECTS;
        if (!req || !SetOption(req.get(), WINHTTP_OPTION_REDIRECT_POLICY, &policy, sizeof(policy))
            || !SetOption(req.get(), WINHTTP_OPTION_DISABLE_FEATURE, &disable, sizeof(disable))) return -1;
        scope.abort.check();
        {
            struct header {
                wchar_t text[560] = L"Authorization: Token ";
                ~header() { SecureZeroMemory(text, sizeof(text)); }
            } auth;
            auto pos = wcslen(auth.text);
            for (int32_t i = 0; i < length; ++i) auth.text[pos++] = secret[i];
            if (!SendRequest(req.get(), auth.text, static_cast<DWORD>(pos), nullptr, 0, 0, 0)) return -1;
        }
        scope.abort.check();
        if (!ReceiveResponse(req.get(), nullptr)) return -1;
        DWORD size = sizeof(DWORD), status = 0;
        if (!QueryHeaders(req.get(), WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            nullptr, &status, &size, nullptr)) return -1;
        status_rate[0] = static_cast<int32_t>(status);
        int slot = 1;
        for (auto key : {L"X-RateLimit-Remaining", L"X-RateLimit-Reset-In", L"Retry-After"}) {
            wchar_t value[64]{};
            size = sizeof(value);
            if (QueryHeaders(req.get(), WINHTTP_QUERY_CUSTOM, key, value, &size, nullptr)) {
                wchar_t* end = nullptr;
                const long n = wcstol(value, &end, 10);
                if (end != value && n >= 0) status_rate[slot] = static_cast<int32_t>(n);
            }
            ++slot;
        }
        if (status != 200) return 0;
        DWORD used = 0;
        for (;;) {
            scope.abort.check();
            DWORD got = 0;
            uint8_t extra = 0;
            const DWORD room = static_cast<DWORD>(cap) - used;
            if (!ReadData(req.get(), room ? data + used : &extra, room ? room : 1, &got)) return -1;
            if (got == 0) return static_cast<int32_t>(used);
            if (!room) return -1;
            used += got;
        }
    } catch (...) { return -1; }
}

static cfg_string g_cfg_placement(guid_cfg_placement, "");

// The layout tree as text (D-015). Its own key, so the placement and the tree never overwrite each
// other and a broken one falls back on its own.
// {7C41D2A6-5E83-4B97-9A10-6D2F8C4E51B3}
static const GUID guid_cfg_layout = { 0x7c41d2a6, 0x5e83, 0x4b97, { 0x9a, 0x10, 0x6d, 0x2f, 0x8c, 0x4e, 0x51, 0xb3 } };
static cfg_string g_cfg_layout(guid_cfg_layout, "");

// The look as text (D-024): scheme, accent, shapes. Its own key, beside the layout's.
// {FA187AF8-0C9C-422D-9D6A-A0F7006B0ACC}
static const GUID guid_cfg_look = { 0xfa187af8, 0x0c9c, 0x422d, { 0x9d, 0x6a, 0xa0, 0xf7, 0x00, 0x6b, 0x0a, 0xcc } };
static cfg_string g_cfg_look(guid_cfg_look, "");

// The saved layouts (D-070): named copies of the layout text. Their own key, so a broken list
// never takes the layout with it.
// {3E9D5A71-2C84-4F1B-B6E0-8A47D19C2F65}
static const GUID guid_cfg_layout_presets = { 0x3e9d5a71, 0x2c84, 0x4f1b, { 0xb6, 0xe0, 0x8a, 0x47, 0xd1, 0x9c, 0x2f, 0x65 } };
static cfg_string g_cfg_layout_presets(guid_cfg_layout_presets, "");

// The playlist view's own choices as text (D-059): its grouping. Its own key, beside the look's, so a
// look file never carries how a playlist is grouped.
// {5D0B7E21-8A4C-4F3E-B6D9-2C71E9A04F58}
static const GUID guid_cfg_view = { 0x5d0b7e21, 0x8a4c, 0x4f3e, { 0xb6, 0xd9, 0x2c, 0x71, 0xe9, 0xa0, 0x4f, 0x58 } };
static cfg_string g_cfg_view(guid_cfg_view, "");
// The playlist's column model (D-180): its columns, widths, order and scripts as mdplay's text.
static const GUID guid_cfg_columns = { 0x9a3f61c2, 0x47d8, 0x4b0e, { 0x8e, 0x15, 0x3c, 0x92, 0xd7, 0x6a, 0x04, 0xb1 } };
static cfg_string g_cfg_columns(guid_cfg_columns, "");

// pure.h carries its own copies of the two row limits so it builds without the ABI header; this is
// where the two are held together.
static_assert(k_row_scripts_max == MDP_ROW_SCRIPTS_MAX, "pure.h and mdplay_abi.h disagree");
static_assert(k_cell_max == MDP_CELL_MAX, "pure.h and mdplay_abi.h disagree");
static_assert(k_group_sep == MDP_GROUP_SEP && k_group_blank == MDP_GROUP_BLANK && k_group_sub_only == MDP_GROUP_SUB_ONLY
	&& k_group_sub_blank == MDP_GROUP_SUB_BLANK, "pure.h and mdplay_abi.h disagree");
static_assert(k_ctx_rows_max == MDP_CTX_ROWS_MAX, "pure.h and mdplay_abi.h disagree");
static_assert(k_ctx_depth_max == MDP_CTX_DEPTH_MAX, "pure.h and mdplay_abi.h disagree");
static_assert(k_ctx_label_max == MDP_CTX_LABEL_MAX, "pure.h and mdplay_abi.h disagree");
static_assert(k_ctx_command == MDP_CTX_COMMAND && k_ctx_popup == MDP_CTX_POPUP && k_ctx_separator == MDP_CTX_SEPARATOR,
	"pure.h and mdplay_abi.h disagree");
static_assert(k_pls_no_rename == MDP_PLS_NO_RENAME && k_pls_no_remove == MDP_PLS_NO_REMOVE &&
	k_pls_no_add == MDP_PLS_NO_ADD && k_pls_locked == MDP_PLS_LOCKED, "pure.h and mdplay_abi.h disagree");
static_assert(k_pls_recycled_max == MDP_PLS_RECYCLED_MAX, "pure.h and mdplay_abi.h disagree");
static_assert(k_art_size_max == MDP_ART_SIZE_MAX, "pure.h and mdplay_abi.h disagree");
static_assert(k_art_bytes_max == MDP_ART_BYTES_MAX, "pure.h and mdplay_abi.h disagree");
static_assert(k_art_queue_max == MDP_ART_QUEUE_MAX, "pure.h and mdplay_abi.h disagree");
static_assert(k_art_kinds == MDP_ART_KINDS, "pure.h and mdplay_abi.h disagree");
static_assert(k_ctx_checked == MDP_CTX_CHECKED && k_ctx_disabled == MDP_CTX_DISABLED && k_ctx_radio == MDP_CTX_RADIO,
	"pure.h and mdplay_abi.h disagree");
// The SDK's node types and display flags, as pure.h holds them without the SDK.
static_assert(k_sdk_group == contextmenu_item_node::type_group, "the SDK's node types moved");
static_assert(k_sdk_command == contextmenu_item_node::type_command, "the SDK's node types moved");
static_assert(k_sdk_separator == contextmenu_item_node::type_separator, "the SDK's node types moved");
static_assert(k_sdk_checked == contextmenu_item_node::FLAG_CHECKED, "the SDK's display flags moved");
static_assert(k_sdk_disabled == contextmenu_item_node::FLAG_DISABLED, "the SDK's display flags moved");
static_assert(k_sdk_grayed == contextmenu_item_node::FLAG_GRAYED, "the SDK's display flags moved");
static_assert(k_sdk_radio == contextmenu_item_node::FLAG_RADIOCHECKED, "the SDK's display flags moved");
static_assert(k_mm_separator == menu_tree_item::itemSeparator && k_mm_command == menu_tree_item::itemCommand &&
	k_mm_submenu == menu_tree_item::itemSubmenu, "the SDK's menu item types moved");
static_assert(k_mm_disabled == menu_flags::disabled && k_mm_checked == menu_flags::checked &&
	k_mm_radio == menu_flags::radiochecked && k_mm_hidden == menu_flags::defaulthidden, "the SDK's menu flags moved");

static titleformat_cache<titleformat_object::ptr> g_tf_cache;

static titleformat_object::ptr tf_compile(const char* script) {
	titleformat_object::ptr obj;
	if (!titleformat_compiler::get()->compile(obj, script)) obj.reset();
	return obj;
}

static titleformat_object::ptr tf_cached(const char* script) {
	return g_tf_cache.get_shared(script, tf_compile);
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
	std::vector<uint8_t> blank;                  // one per start: pure.h's k_group_* bits (D-060, D-190)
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
// callbacks on the calling thread, so each build can reuse its scratch buffers. The compiled object
// can also run on the UI thread. The SDK's sort_by_format_get_order_v3 shares its compiled object
// across parallel formatters too. Nothing may escape a callback (rule 10), and the worker notices
// an abort at once.
// `obj2` and `keys2`, when given, are the subgroup script and its keys (D-190): the same info read
// formats both, so a second level costs one more script run per item and no second query.
static bool keys_for(metadb_handle_list_cref items, const titleformat_object::ptr& obj,
	const titleformat_object::ptr& obj2, bool batch, abort_callback& abort, uint64_t* keys,
	uint64_t* keys2) {
	const bool two = keys2 && obj2.is_valid();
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
					keys[base + idx] = group_key_value(text.c_str(), strlen(text.c_str()));
					if (two) {
						group_key(h->get_location(), *info, obj2, text);
						keys2[base + idx] = group_key_value(text.c_str(), strlen(text.c_str()));
					}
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
			keys[i] = group_key_value(out.c_str(), strlen(out.c_str()));
			if (two) {
				group_key(h->get_location(), info->info(), obj2, out);
				keys2[i] = group_key_value(out.c_str(), strlen(out.c_str()));
			}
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
		g_groups.blank.clear();
		g_groups.blank.shrink_to_fit();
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
		g_groups.blank.clear();
		if (g_groups.abort) {
			g_groups.abort->abort();
			g_groups.abort.reset();
		}
	} catch (...) {}
}

// The answer to a ready state: the count of groups, and the first cap of them (and of their blank
// bytes) when asked for. A blank byte the build has none for is 0.
static int32_t groups_answer(int32_t* starts, uint8_t* blank, int32_t cap) {
	const size_t n = g_groups.starts.size();
	if (cap > 0) {
		const size_t k = (std::min)((size_t)cap, n);
		if (starts && k) memcpy(starts, g_groups.starts.data(), k * sizeof(int32_t));
		if (blank) {
			for (size_t g = 0; g < k; ++g) blank[g] = g < g_groups.blank.size() ? g_groups.blank[g] : 0;
		}
	}
	return (int32_t)n;
}

// What one build makes: the starts and, for each, whether its key is empty.
struct group_result {
	std::vector<int32_t> starts;
	std::vector<uint8_t> blank;
};

// Main thread. The worker's result arrives here; only a build whose generation is still the current
// one installs, and an aborted one is dropped without a word.
static void groups_complete(std::shared_ptr<abort_callback_impl> abort, uint32_t gen,
	std::shared_ptr<group_result> res, bool ok, size_t items, bool worker, bool batch,
	bool first, std::chrono::steady_clock::time_point t0) {
	if (abort && abort->is_aborting()) return;
	const auto done = g_groups.fsm.complete(gen, ok);
	switch (done) {
	case group_fsm::install:
		if (res) {
			g_groups.starts = std::move(res->starts);
			g_groups.blank = std::move(res->blank);
		} else {
			g_groups.starts.clear();
			g_groups.blank.clear();
		}
		g_groups.abort.reset();
		groups_log(items, g_groups.starts.size(), worker, batch, first, t0);
		break;
	case group_fsm::ask_again:
		// An info-only change came while the build ran: its item list is still the playlist's, its
		// infos may not be, so one new build follows and the view asks again.
		g_groups.starts.clear();
		g_groups.blank.clear();
		g_groups.abort.reset();
		break;
	case group_fsm::fail:
		g_groups.starts.clear();
		g_groups.blank.clear();
		g_groups.abort.reset();
		break;
	case group_fsm::ignore:
	default:
		break;
	}
	if (group_fsm::notify(done)) mdp_ui_event(MDP_EV_GROUPS, 0);
}

// The worker. fb2k::splitTask runs this body bare on a pfc::splitThread, so anything escaping it
// would end foobar2000: every path stays inside try/catch. It never touches g_groups or g_tf_cache;
// its own references keep the snapshot and the compiled script alive.
static void groups_worker(std::shared_ptr<metadb_handle_list> items, titleformat_object::ptr obj,
	titleformat_object::ptr obj2, bool has_sub, std::shared_ptr<abort_callback_impl> abort, uint32_t gen, bool batch, bool first,
	std::chrono::steady_clock::time_point t0) {
	const size_t n = items->get_count();
	try {
		std::vector<uint64_t> keys(n, 0);
		std::vector<uint64_t> keys2(has_sub ? n : 0, k_blank_key);
		uint64_t* sub = has_sub ? keys2.data() : nullptr;
		const bool ok = keys_for(*items, obj, obj2, batch, *abort, keys.data(), sub);
		std::shared_ptr<group_result> res;
		if (ok) {
			res = std::make_shared<group_result>();
			group_levels(keys.data(), sub, n, res->starts, res->blank);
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

// ---- the playlist's right-click menu (Phase 3 slice 2b, D-020) --------------------------------
// foobar2000's own menu for the active playlist's selection, walked once per opening into a flat,
// depth-first table of rows (kind, depth, flags, command id, name) and kept with its manager until
// the command runs, the menu closes, another is built or foobar2000 shuts down. Each build has a
// generation, so a request meant for an older menu never acts on a newer one. Nothing here runs
// until a right-click.

static service_ptr_t<contextmenu_manager> g_ctx;
static std::vector<ctx_row> g_ctx_rows;
static uint32_t g_ctx_gen = 0;  // grows only; 0 means no menu has been built yet

// A main menu (L2, D-028) is kept in the same slot instead: its manager and the commands its rows
// name by index. One menu is kept at a time, either kind, under the one generation.
static service_ptr_t<mainmenu_manager_v2> g_mm;
static std::vector<menu_tree_item::ptr> g_mm_items;
// Or every main menu at once, for the command palette (D-038): a manager per top-level menu, each
// living while the table names its commands.
static std::vector<service_ptr_t<mainmenu_manager_v2>> g_mm_all;

// Drops the kept menu and its table, on the main thread (every caller is). The generation is left
// alone: it only grows, so the released menu can never be named again by a later request.
static void ctx_release() {
	g_ctx_rows.clear();
	g_mm_items.clear();
	g_ctx.release();
	g_mm.release();
	g_mm_all.clear();
}
static bool ctx_held() { return g_ctx.is_valid() || g_mm.is_valid() || !g_mm_all.empty(); }

// The top-level main menus: every mainmenu_group_popup whose parent is the null GUID, by sort
// priority (File, Edit, View, Playback, Library, Help and any a component adds), read once, at the
// first ask.
struct mm_top {
	GUID guid;
	uint32_t priority;
	std::string name;
};
static std::vector<mm_top> g_mm_tops;
static bool g_mm_tops_read = false;
static void mm_tops_read() {
	if (g_mm_tops_read) return;
	g_mm_tops_read = true;
	std::vector<mm_top> tops;
	for (auto group : mainmenu_group::enumerate()) {
		if (!group.is_valid() || group->get_parent() != pfc::guid_null) continue;
		mainmenu_group_popup::ptr popup;
		if (!group->service_query_t(popup)) continue;
		pfc::string8 name;
		popup->get_display_string(name);
		const size_t n = utf8_cut(name.c_str(), name.length(), (size_t)(MDP_CTX_LABEL_MAX - 1));
		tops.push_back({group->get_guid(), group->get_sort_priority(), std::string(name.c_str(), n)});
	}
	mm_order(tops, (size_t)MDP_MM_MAX);
	g_mm_tops = std::move(tops);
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
static int32_t format_now_playing(const titleformat_object::ptr& obj, char* buf, int32_t cap) {
	if (!obj.is_valid()) return -1;
	pfc::string8 out;
	if (!playback_control::get()->playback_format_title(nullptr, out, obj, nullptr, playback_control::display_level_all)) return -1;
	return copy_out(out.c_str(), out.length(), buf, cap);
}
int32_t mdp_host_format_playing(const char* script, char* buf, int32_t cap) { MDP_TRY
	return script ? format_now_playing(tf_cached(script), buf, cap) : -1;
MDP_CATCH(-1)
}
int32_t mdp_host_format_status(const char* script, int32_t fallback, char* buf, int32_t cap) { MDP_TRY
	return script ? format_now_playing(g_tf_cache.get_status(script, fallback != 0, tf_compile), buf, cap) : -1;
MDP_CATCH(-1)
}
int32_t mdp_host_format_own(const char* script, int32_t slot, char* buf, int32_t cap) { MDP_TRY
	return script ? format_now_playing(g_tf_cache.get_own(script, slot, tf_compile), buf, cap) : -1;
MDP_CATCH(-1)
}

// ---- the active playlist (the playlist view) -------------------------------------------------

static bool has_active_playlist() {
	auto pm = playlist_manager::get();
	return pm->get_active_playlist() != pfc::infinite_size;
}

// D-074. Snapshot only the scope the bar will show. Playlist order changes don't affect the
// sum, and a selection change never discards the cached whole-playlist sum.
using status_cache = status_totals<abort_callback_impl>;
static status_cache g_status_totals;
static t_size g_status_playlist = pfc::infinite_size;
static t_size g_status_count = 0;

static void status_invalidate(bool content) {
	g_status_totals.invalidate(content);
}

static double status_sum(metadb_handle_list_cref items, abort_callback& abort) {
	double sum = 0;
	for (t_size i = 0, n = items.get_count(); i < n; ++i) {
		if (i % 4096 == 0) abort.check();
		const auto& item = items[i];
		if (item.is_valid()) sum = status_duration(sum, item->get_length());
	}
	return sum;
}

int32_t mdp_host_status_total(int32_t* count, double* seconds) { MDP_TRY
	if (!count || !seconds) return -1;
	auto pm = playlist_manager::get();
	const auto pl = pm->get_active_playlist();
	const auto n = pl == pfc::infinite_size ? 0 : pm->playlist_get_item_count(pl);
	if (pl != g_status_playlist || n != g_status_count) {
		status_invalidate(true);
		g_status_playlist = pl;
		g_status_count = n;
	}
	if (pl == pfc::infinite_size) return -1;
	const auto started = std::chrono::steady_clock::now();
	const auto sel = pm->playlist_get_selected_count(pl, bit_array_true());
	const bool selected = status_uses_selection(sel);
	const auto wanted = selected ? sel : n;
	*count = static_cast<int32_t>(std::min<t_size>(wanted, INT32_MAX));
	auto& cached = g_status_totals.for_scope(selected);
	*seconds = cached.ready ? cached.seconds : -1;
	const auto action = g_status_totals.request(selected, wanted);
	if (action == status_cache::action::cached || action == status_cache::action::wait)
		return selected ? 1 : 0;

	auto items = std::make_shared<metadb_handle_list>();
	if (selected) pm->playlist_get_selected_items(pl, *items);
	else pm->playlist_get_all_items(pl, *items);
	if (action == status_cache::action::inline_sum) {
		abort_callback_dummy abort;
		*seconds = status_sum(*items, abort);
		g_status_totals.finish(selected, cached.version, *seconds);
	} else {
		auto work = g_status_totals.start(selected);
		try {
			fb2k::splitTask(pfc::thread::argWinPriority(THREAD_PRIORITY_BELOW_NORMAL),
				[items, work] {
					double result = -1;
					const auto t0 = std::chrono::steady_clock::now();
					try { result = status_sum(*items, work->abort); } catch (...) {}
					const auto ms = std::chrono::duration<double, std::milli>(
						std::chrono::steady_clock::now() - t0).count();
					const auto size = items->get_count();
					try {
						fb2k::inMainThread([work, result, size, ms] {
							try {
								const auto complete = g_status_totals.complete(work, result);
								if (complete.installed) {
									mdplay_timing("mdplay timing: status sum %zu items %.2f ms (worker)", size, ms);
								}
								if (complete.notify) mdp_ui_event(MDP_EV_STATUS_TOTAL, 0);
							} catch (...) {}
						});
					} catch (...) { work->failed_to_post(); }
				});
		} catch (...) {
			g_status_totals.abandon(work);
			throw;
		}
		const auto ms = std::chrono::duration<double, std::milli>(
			std::chrono::steady_clock::now() - started).count();
		mdplay_timing("mdplay timing: status snapshot %zu items %.2f ms (main thread)", wanted, ms);
	}
	return selected ? 1 : 0;
MDP_CATCH(-1)
}

uint32_t mdp_host_status_flags(void) { MDP_TRY
	auto pm = playlist_manager::get();
	const auto pl = pm->get_active_playlist();
	const bool locked = pl != pfc::infinite_size && pm->playlist_lock_is_present(pl);
	return status_flags(locked, playback_control::get().get_ptr());
MDP_CATCH(0)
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
int32_t mdp_host_pl_groups(const char* script, int32_t* starts, uint8_t* blank, int32_t cap) {
	try {
		if (!g_group_env_read) groups_read_env();
		if (!script || !*script) return -1;
		if (g_groups.script != script) {
			groups_invalidate(false);
			g_groups.script = script;
		}
		if (g_groups.fsm.st == group_fsm::ready) return groups_answer(starts, blank, cap);
		if (g_groups.fsm.st == group_fsm::building) return -2;
		if (g_groups.fsm.st == group_fsm::failed) return -1;

		// stale: build. An empty or absent playlist has no groups and needs no script.
		if (!has_active_playlist()) {
			g_groups.fsm.st = group_fsm::ready;
			g_groups.starts.clear();
			g_groups.blank.clear();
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
			g_groups.blank.clear();
			g_groups.playlist = pl;
			g_groups.count = 0;
			return 0;
		}
		// The group script, then after k_group_sep the subgroup script when there is one (D-190). A
		// subgroup script that is empty or does not compile is no second level, not no groups.
		const char* sep = strchr(script, k_group_sep);
		const std::string top = sep ? std::string(script, sep) : std::string(script);
		if (top.empty()) {
			groups_fail();
			return -1;
		}
		auto obj = tf_cached(top.c_str());
		if (!obj.is_valid()) {
			groups_fail();
			return -1;
		}
		titleformat_object::ptr obj2;
		if (sep && sep[1]) obj2 = tf_cached(sep + 1);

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
			std::vector<uint64_t> keys2(sep ? count : 0, k_blank_key);
			uint64_t* sub = sep ? keys2.data() : nullptr;
			if (!keys_for(items, obj, obj2, batch, fb2k::noAbort, keys.data(), sub)) {
				groups_fail();
				return -1;
			}
			group_result res;
			group_levels(keys.data(), sub, count, res.starts, res.blank);
			// The pass finishes through the same state machine a worker's does, so an info-only change
			// raised while it ran is not lost: that leaves the state stale and the next ask rebuilds.
			// The map is the playlist's own either way, so it is answered now in both cases.
			const group_fsm::done done = g_groups.fsm.complete(gen, true);
			if (done == group_fsm::install || done == group_fsm::ask_again) {
				g_groups.starts = std::move(res.starts);
				g_groups.blank = std::move(res.blank);
				groups_log(count, g_groups.starts.size(), false, batch, first, t0);
				return groups_answer(starts, blank, cap);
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
				[snapshot, obj, obj2, has_sub = sep != nullptr, abort, gen, batch, first, t0] {
					groups_worker(snapshot, obj, obj2, has_sub, abort, gen, batch, first, t0);
				});
		} catch (...) {
			groups_fail();
			return -1;
		}
		return -2;
	} catch (std::exception const& e) {
		mdplay_report_exception(e);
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
int32_t mdp_host_pl_selection(int32_t first, uint8_t* buf, int32_t cap, uint8_t* selected) { MDP_TRY
	if (!buf || cap <= 0 || first < 0) return -1;
	auto pm = playlist_manager::get();
	const t_size pl = pm->get_active_playlist();
	if (pl == pfc::infinite_size) return 0;
	t_size n = pm->playlist_get_item_count(pl);
	if (selected) {
		const t_size focus = pm->playlist_get_focus_item(pl);
		*selected = focus < n && pm->playlist_is_item_selected(pl, focus)
			&& pm->playlist_get_selection_count(pl, 2) == 1;
	}
	for (int32_t i = 0; i < cap; i++) {
		t_size item = (t_size)first + (t_size)i;
		buf[i] = item < n && pm->playlist_is_item_selected(pl, item) ? 1 : 0;
	}
	return (int32_t)n;
MDP_CATCH(-1)
}
int32_t mdp_host_pl_selection_mask(uint64_t* words, int32_t cap) { MDP_TRY
	if (!words || cap < 0) return -1;
	auto pm = playlist_manager::get();
	const t_size pl = pm->get_active_playlist();
	if (pl == pfc::infinite_size) return 0;
	const t_size n = pm->playlist_get_item_count(pl);
	if (n > INT32_MAX) return -1;
	const t_size required = (n + 63) / 64;
	if (required > (t_size)cap) return (int32_t)n;
	bit_array_bittable mask(n);
	pm->playlist_get_selection_mask(pl, mask);
	std::fill_n(words, required, uint64_t{0});
	for (t_size i = mask.find_first(true, 0, n); i < n; i = mask.find_next(true, i, n)) {
		words[i / 64] |= uint64_t{1} << (i % 64);
	}
	return (int32_t)n;
MDP_CATCH(-1)
}
void mdp_host_pl_select(int32_t index) { MDP_TRY
	mdp_host_pl_select_range(index, 1, index);
MDP_CATCH_VOID
}
void mdp_host_pl_select_range(int32_t first, int32_t count, int32_t focus) { MDP_TRY
	select_playlist_range(*playlist_manager::get(), pfc::infinite_size, first, count, focus,
		bit_array_true(), [](size_t start, size_t len) { return bit_array_range(start, len); });
MDP_CATCH_VOID
}
void mdp_host_pl_play(int32_t index) { MDP_TRY
	if (index < 0 || !has_active_playlist()) return;
	auto pm = playlist_manager::get();
	if ((t_size)index >= pm->activeplaylist_get_item_count()) return;
	pm->activeplaylist_execute_default_action((t_size)index);
MDP_CATCH_VOID
}
int32_t mdp_host_pl_move_selection(int32_t to) { MDP_TRY
	if (to < 0 || !has_active_playlist()) return 0;
	auto pm = playlist_manager::get();
	const t_size n = pm->activeplaylist_get_item_count();
	if ((t_size)to > n) return 0;
	std::vector<uint8_t> sel(n);
	for (t_size i = 0; i < n; ++i) sel[i] = pm->activeplaylist_is_item_selected(i) ? 1 : 0;
	std::vector<size_t> order(n);
	if (!move_order(sel.data(), n, (size_t)to, order.data())) return 0;
	// A locked playlist refuses the reorder: no undo step is left behind for it.
	if (pm->activeplaylist_lock_get_filter_mask() & playlist_lock::filter_reorder) return -1;
	pm->activeplaylist_undo_backup();
	return pm->activeplaylist_reorder_items(order.data(), n) ? 1 : -1;
MDP_CATCH(-1)
}

int32_t mdp_host_pl_sort(const char* script, int32_t descending) { MDP_TRY
	if (!script || !*script) return -2;
	if (!has_active_playlist()) return 0;
	auto pm = playlist_manager::get();
	const t_size pl = pm->get_active_playlist();
	// A locked playlist is refused before anything is formatted, and leaves no undo step (D-058).
	if (pm->playlist_lock_get_filter_mask(pl) & playlist_lock::filter_reorder) return -1;
	metadb_handle_list items;
	pm->playlist_get_all_items(pl, items);
	const t_size n = items.get_count();
	if (n < 2) return 0;
	auto obj = tf_cached(script);
	if (!obj.is_valid()) return -2;
	const auto t0 = std::chrono::steady_clock::now();
	// Default UI's own column sort: the order from the script over each item's info, stable, in the
	// direction asked; then one undo step and one reorder, which raises the playlist's own callback.
	pfc::array_t<t_size> order;
	order.set_size(n);
	metadb_handle_list_helper::sort_by_format_get_order(items, order.get_ptr(), obj, nullptr, descending ? -1 : 1);
	const double order_ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
	// Already in that order: sorted, with no undo step and no reorder (D-058).
	if (is_identity(order.get_ptr(), n)) {
		mdplay_timing("mdplay timing: sort %zu items %.2f ms (in order already)", (size_t)n, order_ms);
		return 1;
	}
	// The undo step is taken first, as Default UI does; a reorder foobar2000 then refuses (a lock
	// another component holds, say) leaves that step behind, restoring the order it had.
	pm->playlist_undo_backup(pl);
	const bool done = pm->playlist_reorder_items(pl, order.get_ptr(), n);
	const double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
	mdplay_timing("mdplay timing: sort %zu items %.2f ms (order %.2f ms)", (size_t)n, ms, order_ms);
	return done ? 1 : -1;
MDP_CATCH(-2)
}


// The completion of a read foobar2000 does in the background (dropped files, a paste): the items
// go into the playlist `target` (found again by its GUID: the x64 component loads only in 2.0 and
// later, where every playlist has one) before item `base` (clamped to its end), unless it is gone
// or locked against adds, as one undo step, selected, the first focused and shown.
extern "C++" {
static process_locations_notify::ptr insert_notify(const GUID& target, t_size base) {
	return process_locations_notify::create([target, base](metadb_handle_list_cref items) {
		// Runs on the main thread when the read ends, outside any mdplay call: nothing may escape.
		try {
			if (items.get_count() == 0) return;
			const t_size pl = playlist_manager_v5::get()->find_playlist_by_guid(target);
			if (pl == pfc::infinite_size) return;
			auto pm = playlist_manager::get();
			if (pm->playlist_lock_get_filter_mask(pl) & playlist_lock::filter_add) return;
			const t_size at = std::min(base, pm->playlist_get_item_count(pl));
			pm->playlist_undo_backup(pl);
			pm->playlist_clear_selection(pl);
			const t_size first = pm->playlist_insert_items(pl, at, items, bit_array_true());
			if (first != pfc::infinite_size) {
				pm->playlist_set_focus_item(pl, first);
				pm->playlist_ensure_visible(pl, first);
			}
		} catch (std::exception const& e) {
			mdplay_report_exception(e);
		} catch (...) {
		}
	});
}

} // extern "C++"

int32_t mdp_host_pl_add_paths(const char* paths, int32_t count, int32_t to) { MDP_TRY
	if (!paths || count <= 0 || !has_active_playlist()) return 0;
	auto pm = playlist_manager::get();
	const GUID target = playlist_manager_v5::get()->playlist_get_guid(pm->get_active_playlist());
	pfc::list_t<const char*> urls;
	const char* p = paths;
	for (int32_t i = 0; i < count; ++i) {
		urls.add_item(p);
		p += strlen(p) + 1;
	}
	const t_size base = to < 0 ? 0 : (t_size)to;
	playlist_incoming_item_filter_v2::get()->process_locations_async(
		urls, playlist_incoming_item_filter_v2::op_flag_delay_ui, nullptr, nullptr, core_api::get_main_window(),
		insert_notify(target, base));
	return 1;
MDP_CATCH(-1)
}

// ---- editing the playlist (D-085) ----------------------------------------------------------------

static_assert(k_sel_replace == MDP_SEL_REPLACE && k_sel_add == MDP_SEL_ADD && k_sel_toggle == MDP_SEL_TOGGLE,
	"pure.h and mdplay_abi.h disagree");

void mdp_host_pl_select_mod(int32_t first, int32_t count, int32_t mode, int32_t focus) { MDP_TRY
	select_playlist_mode(*playlist_manager::get(), pfc::infinite_size, first, count, mode, focus,
		[](size_t start, size_t len) { return bit_array_range(start, len); },
		[] { return bit_array_true(); },
		[](bool v) { return bit_array_val(v); });
MDP_CATCH_VOID
}

int32_t mdp_host_pl_remove(int32_t crop) { MDP_TRY
	// Default UI's own: one undo step, then foobar2000's removal (which moves the focus itself).
	return remove_selected(*playlist_manager::get(), pfc::infinite_size, crop != 0,
		playlist_lock::filter_remove, [] { return 1; }, false);
MDP_CATCH(-2)
}

int32_t mdp_host_pl_copy(int32_t cut) { MDP_TRY
	auto pm = playlist_manager::get();
	const t_size pl = pm->get_active_playlist();
	if (pl == pfc::infinite_size) return 0;
	// foobar2000's own data object: its private format for other playlists and UIs, and the files
	// for Explorer, as Default UI's and Columns UI's Copy put there.
	auto copy = [&]() -> int32_t {
		metadb_handle_list items;
		pm->playlist_get_selected_items(pl, items);
		if (items.get_count() == 0) return 0;
		pfc::com_ptr_t<IDataObject> obj = ole_interaction::get()->create_dataobject(items);
		if (obj.is_empty() || FAILED(OleSetClipboard(obj.get_ptr()))) return -2;
		return 1;
	};
	if (!cut) return copy();
	// The lock is asked before anything is copied; one undo step, then the removal.
	return remove_selected(*pm, pfc::infinite_size, false, playlist_lock::filter_remove, copy, true);
MDP_CATCH(-2)
}

extern "C++" {
// The drag out of mdplay under way (D-200): its data object, and the items it carries with their
// places in the playlist (by GUID) they came from, for a move's removal. One at a time, main thread.
struct drag_out {
	pfc::com_ptr_t<IDataObject> obj;
	GUID playlist = {};
	bool origin_unchanged = true;
	bool dropping = false;
	size_t original_size = 0;
	std::vector<size_t> at;
	std::vector<metadb_handle_ptr> items;
};
static drag_out g_drag;

// A duplicate of a dragged handle could occupy the same index after an edit. Do not remove
// by index after any structural change to the source playlist, even if the handles still match.
static void drag_origin_changed(t_size pl) noexcept {
	notify_drag_origin_change(g_drag.obj.is_valid(), g_drag.origin_unchanged, pl, [] {
		return playlist_manager_v5::get()->find_playlist_by_guid(g_drag.playlist);
	});
}

// The clipboard's data object when foobar2000 can read items from it, else empty.
static pfc::com_ptr_t<IDataObject> clip_items() {
	pfc::com_ptr_t<IDataObject> obj;
	if (FAILED(OleGetClipboard(obj.receive_ptr())) || obj.is_empty()) return {};
	DWORD effect = DROPEFFECT_COPY;
	bool native = false;
	if (FAILED(ole_interaction::get()->check_dataobject(obj, effect, native))) return {};
	return obj;
}

} // extern "C++"

int32_t mdp_host_pl_drag_begin(void** obj, uint32_t* effects) { MDP_TRY
	if (!obj || !effects) return -2;
	*obj = nullptr;
	*effects = 0;
	if (g_drag.obj.is_valid()) return -2;
	auto pm = playlist_manager::get();
	const t_size pl = pm->get_active_playlist();
	if (pl == pfc::infinite_size) return 0;
	const t_size n = pm->playlist_get_item_count(pl);
	pfc::bit_array_bittable sel(n);
	pm->playlist_get_selection_mask(pl, sel);
	drag_out d;
	d.original_size = n;
	metadb_handle_list items;
	for (t_size i = 0; i < n; ++i) {
		if (!sel.get(i)) continue;
		metadb_handle_ptr h = pm->playlist_get_item_handle(pl, i);
		d.at.push_back(i);
		d.items.push_back(h);
		items.add_item(h);
	}
	if (items.get_count() == 0) return 0;
	d.playlist = playlist_manager_v5::get()->playlist_get_guid(pl);
	d.obj = ole_interaction::get()->create_dataobject(items);
	if (d.obj.is_empty()) return -2;
	uint32_t fx = DROPEFFECT_COPY;
	if (!(pm->playlist_lock_get_filter_mask(pl) & playlist_lock::filter_remove))
		fx |= DROPEFFECT_MOVE;
	g_drag = std::move(d);
	*obj = g_drag.obj.get_ptr();
	*effects = fx;
	return 1;
MDP_CATCH(-2)
}

void mdp_host_pl_drag_released(void) { MDP_TRY
    if (g_drag.obj.is_valid() && g_drag.origin_unchanged) g_drag.dropping = true;
MDP_CATCH_VOID
}

int32_t mdp_host_pl_drag_done(int32_t moved) { MDP_TRY
	drag_out d = std::move(g_drag);
	g_drag = drag_out{};
	if (!moved || d.obj.is_empty()) return 0;
	auto pm = playlist_manager::get();
	const t_size pl = playlist_manager_v5::get()->find_playlist_by_guid(d.playlist);
	return remove_dragged(*pm, pl, pfc::infinite_size, d.origin_unchanged, d.at, d.items,
		playlist_lock::filter_remove, [&](t_size p, const std::vector<uint8_t>& mask) {
			pfc::bit_array_bittable bits(mask.size());
			for (size_t i = 0; i < mask.size(); ++i) bits.set(i, mask[i] != 0);
			pm->playlist_undo_backup(p);
			return pm->playlist_remove_items(p, bits);
		});
MDP_CATCH(-2)
}

int32_t mdp_host_pl_drop_native_probe(void* obj) { MDP_TRY
	if (!obj) return 0;
	pfc::com_ptr_t<IDataObject> data(static_cast<IDataObject*>(obj));
	DWORD effect = 0;
	bool native = false;
	return SUCCEEDED(ole_interaction::get()->check_dataobject(data, effect, native)) && native ? 1 : 0;
MDP_CATCH(0)
}

int32_t mdp_host_pl_drop_native(void* obj, int32_t to) { MDP_TRY
	if (!obj) return 0;
	auto pm = playlist_manager::get();
	const t_size pl = pm->get_active_playlist();
	if (pl == pfc::infinite_size || (pm->playlist_lock_get_filter_mask(pl) & playlist_lock::filter_add)) return 0;
	const GUID target = playlist_manager_v5::get()->playlist_get_guid(pl);
	const t_size base = to < 0 ? pfc::infinite_size : static_cast<t_size>(to);
	playlist_incoming_item_filter_v2::get()->process_dropped_files_async(
		static_cast<IDataObject*>(obj), playlist_incoming_item_filter_v2::op_flag_delay_ui,
		core_api::get_main_window(), insert_notify(target, base));
	return 1;
MDP_CATCH(0)
}

int32_t mdp_host_pl_can_paste(void) { MDP_TRY
	return clip_items().is_valid() ? 1 : 0;
MDP_CATCH(0)
}

int32_t mdp_host_pl_paste(void) { MDP_TRY
	auto pm = playlist_manager::get();
	const t_size pl = pm->get_active_playlist();
	if (pl == pfc::infinite_size) return 0;
	if (pm->playlist_lock_get_filter_mask(pl) & playlist_lock::filter_add) return -1;
	auto obj = clip_items();
	if (obj.is_empty()) return 0;
	const t_size at = paste_at(pm->playlist_get_focus_item(pl), pm->playlist_get_item_count(pl));
	const GUID target = playlist_manager_v5::get()->playlist_get_guid(pl);
	playlist_incoming_item_filter_v2::get()->process_dropped_files_async(
		obj.get_ptr(), playlist_incoming_item_filter_v2::op_flag_delay_ui, core_api::get_main_window(),
		insert_notify(target, at));
	return 1;
MDP_CATCH(-2)
}

int32_t mdp_host_pl_undo(int32_t redo) { MDP_TRY
	auto pm = playlist_manager::get();
	if (!has_active_playlist()) return 0;
	return (redo ? pm->activeplaylist_redo_restore() : pm->activeplaylist_undo_restore()) ? 1 : 0;
MDP_CATCH(0)
}

int32_t mdp_host_pl_queue(int32_t* items, int32_t* places, int32_t cap) { MDP_TRY
	auto pm = playlist_manager::get();
	const t_size pl = pm->get_active_playlist();
	if (pl == pfc::infinite_size) return 0;
	pfc::list_t<t_playback_queue_item> q;
	pm->queue_get_contents(q);
	if (q.get_count() == 0) return 0;
	return queue_marks(q.get_ptr(), q.get_count(), pl, items, places, cap);
MDP_CATCH(0)
}

// ---- the playlists: the tabs and the manager (Phase 3, D-037) ------------------------------------

static bool pls_valid(int32_t i) {
	return i >= 0 && (t_size)i < playlist_manager::get()->get_playlist_count();
}
static int32_t pls_index(t_size i) {
	return i == pfc::infinite_size || i > (t_size)INT32_MAX ? -1 : (int32_t)i;
}

int32_t mdp_host_pls_count(void) { MDP_TRY
	const int32_t n = pls_index(playlist_manager::get()->get_playlist_count());
	return n < 0 ? 0 : n;
MDP_CATCH(0)
}
int32_t mdp_host_pls_active(void) { MDP_TRY
	return pls_index(playlist_manager::get()->get_active_playlist());
MDP_CATCH(-1)
}
int32_t mdp_host_pls_playing(void) { MDP_TRY
	return pls_index(playlist_manager::get()->get_playing_playlist());
MDP_CATCH(-1)
}
int32_t mdp_host_pls_name(int32_t i, char* buf, int32_t cap) { MDP_TRY
	if (!buf || cap <= 0 || !pls_valid(i)) return -1;
	pfc::string8 name;
	if (!playlist_manager::get()->playlist_get_name((t_size)i, name)) return -1;
	return copy_out(name.c_str(), name.length(), buf, cap);
MDP_CATCH(-1)
}
int32_t mdp_host_pls_items(int32_t i) { MDP_TRY
	if (!pls_valid(i)) return -1;
	const t_size n = playlist_manager::get()->playlist_get_item_count((t_size)i);
	return n > (t_size)INT32_MAX ? INT32_MAX : (int32_t)n;
MDP_CATCH(-1)
}
uint32_t mdp_host_pls_locks(int32_t i) { MDP_TRY
	if (!pls_valid(i)) return 0;
	auto pm = playlist_manager::get();
	const t_uint32 mask = pm->playlist_lock_get_filter_mask((t_size)i);
	return pls_lock_bits(pm->playlist_lock_is_present((t_size)i), (mask & playlist_lock::filter_rename) != 0,
		(mask & playlist_lock::filter_remove_playlist) != 0, (mask & playlist_lock::filter_add) != 0);
MDP_CATCH(0)
}
void mdp_host_pls_activate(int32_t i) { MDP_TRY
	if (pls_valid(i)) playlist_manager::get()->set_active_playlist((t_size)i);
MDP_CATCH_VOID
}
int32_t mdp_host_pls_create(int32_t at) { MDP_TRY
	auto pm = playlist_manager::get();
	const t_size n = pm->get_playlist_count();
	const t_size where = at < 0 || (t_size)at > n ? pfc::infinite_size : (t_size)at;
	const t_size made = pm->create_playlist_autoname(where);
	if (made == pfc::infinite_size) return -1;
	pm->set_active_playlist(made);
	return pls_index(made);
MDP_CATCH(-1)
}
int32_t mdp_host_pls_rename(int32_t i, const char* name) { MDP_TRY
	if (!name || !*name || !pls_valid(i)) return 0;
	auto pm = playlist_manager::get();
	pfc::string8 old;
	if (pm->playlist_get_name((t_size)i, old) && strcmp(old.c_str(), name) == 0) return 0;
	if (pm->playlist_lock_get_filter_mask((t_size)i) & playlist_lock::filter_rename) return -1;
	return pm->playlist_rename((t_size)i, name, pfc::infinite_size) ? 1 : -1;
MDP_CATCH(-1)
}
int32_t mdp_host_pls_remove(int32_t i) { MDP_TRY
	if (!pls_valid(i)) return 0;
	return playlist_manager::get()->remove_playlist_user((t_size)i) ? 1 : 0;
MDP_CATCH(0)
}
int32_t mdp_host_pls_move(int32_t from, int32_t to) { MDP_TRY
	auto pm = playlist_manager::get();
	const t_size n = pm->get_playlist_count();
	if (from < 0 || to < 0 || (t_size)from >= n || (t_size)to > n) return 0;
	std::vector<uint8_t> sel(n, 0);
	sel[(size_t)from] = 1;
	std::vector<size_t> order(n);
	if (!move_order(sel.data(), n, (size_t)to, order.data())) return 0;
	return pm->reorder(order.data(), n) ? 1 : 0;
MDP_CATCH(0)
}
int32_t mdp_host_pls_send(int32_t target) { MDP_TRY
	auto pm = playlist_manager::get();
	const t_size active = pm->get_active_playlist();
	if (active == pfc::infinite_size || !pls_valid(target) || (t_size)target == active) return 0;
	metadb_handle_list items;
	pm->activeplaylist_get_selected_items(items);
	if (items.get_count() == 0) return 0;
	const t_size pl = (t_size)target;
	if (pm->playlist_lock_get_filter_mask(pl) & playlist_lock::filter_add) return -1;
	pm->playlist_undo_backup(pl);
	pm->playlist_clear_selection(pl);
	const t_size first = pm->playlist_insert_items(pl, pfc::infinite_size, items, bit_array_true());
	if (first == pfc::infinite_size) return -1;
	pm->playlist_set_focus_item(pl, first);
	return 1;
MDP_CATCH(-1)
}

int32_t mdp_host_pls_lock_name(int32_t i, char* buf, int32_t cap) { MDP_TRY
	if (!buf || cap <= 0 || !pls_valid(i)) return -1;
	pfc::string8 name;
	if (!playlist_manager::get()->playlist_lock_query_name((t_size)i, name)) return -1;
	return copy_out(name.c_str(), utf8_cut(name.c_str(), name.length(), (size_t)(cap - 1)), buf, cap);
MDP_CATCH(-1)
}
int32_t mdp_host_pls_lock_show(int32_t i) { MDP_TRY
	if (!pls_valid(i)) return 0;
	return playlist_manager::get()->playlist_lock_show_ui((t_size)i) ? 1 : 0;
MDP_CATCH(0)
}
int32_t mdp_host_pls_recycled_count(void) { MDP_TRY
	return pls_recycled_listed(playlist_manager_v3::get()->recycler_get_count());
MDP_CATCH(0)
}
int32_t mdp_host_pls_recycled(int32_t i, uint32_t* id, char* buf, int32_t cap) { MDP_TRY
	if (!id || !buf || cap <= 0 || i < 0) return -1;
	auto pm = playlist_manager_v3::get();
	if (i >= pls_recycled_listed(pm->recycler_get_count())) return -1;
	pfc::string8 name;
	pm->recycler_get_name((t_size)i, name);
	*id = pm->recycler_get_id((t_size)i);
	return copy_out(name.c_str(), utf8_cut(name.c_str(), name.length(), (size_t)(cap - 1)), buf, cap);
MDP_CATCH(-1)
}
int32_t mdp_host_pls_restore(uint32_t id) { MDP_TRY
	auto pm = playlist_manager_v3::get();
	// By id, not by place: a removal between the menu's read and the click moves the places.
	const t_size at = pm->recycler_find_by_id(id);
	if (at == pfc::infinite_size) return 0;
	pm->recycler_restore(at);
	return 1;
MDP_CATCH(0)
}
void mdp_host_pls_recycled_clear(void) { MDP_TRY
	playlist_manager_v3::get()->recycler_purge(bit_array_true());
MDP_CATCH_VOID
}
int32_t mdp_host_pls_save(int32_t i) { MDP_TRY
	if (!pls_valid(i)) return 0;
	metadb_handle_list items;
	playlist_manager::get()->playlist_get_all_items((t_size)i, items);
	if (items.get_count() == 0) return 0;
	return standard_commands::context_save_playlist(items, contextmenu_item::caller_playlist_manager) ? 1 : 0;
MDP_CATCH(0)
}
int32_t mdp_host_pls_save_all(void) { MDP_TRY
	return standard_commands::main_save_all_playlists() ? 1 : 0;
MDP_CATCH(0)
}
int32_t mdp_host_pls_load(void) { MDP_TRY
	return standard_commands::main_load_playlist() ? 1 : 0;
MDP_CATCH(0)
}

void mdp_host_pl_context_select(int32_t first, int32_t count) { MDP_TRY
	// With no active playlist the count is 0, which only the clear plan acts on, and the clear does
	// nothing without a playlist: exactly "nothing changes".
	auto pm = playlist_manager::get();
	const bool active = has_active_playlist();
	const t_size n = active ? pm->activeplaylist_get_item_count() : 0;
	// Whether the whole range is already selected: read only for a range that can be acted on, and
	// only until the first unselected item (one cheap read per item, once per right-click).
	const bool valid = count > 0 && first >= 0 && (t_size)first < n && (t_size)count <= n - (t_size)first;
	bool all = true;
	for (t_size i = 0; valid && all && i < (t_size)count; ++i) {
		all = pm->activeplaylist_is_item_selected((t_size)first + i);
	}
	switch (ctx_select_plan(first, count, (size_t)n, valid && all)) {
	case ctx_sel_keep:
		pm->activeplaylist_set_focus_item((t_size)first);
		break;
	case ctx_sel_replace:
		// The selection becomes exactly the range, as Default UI's list does; no ensure_visible, the
		// row was on screen when it was clicked.
		pm->activeplaylist_set_selection(bit_array_true(), bit_array_range((t_size)first, (t_size)count));
		pm->activeplaylist_set_focus_item((t_size)first);
		break;
	case ctx_sel_clear:
		if (active) pm->activeplaylist_clear_selection();
		break;
	case ctx_sel_ignore:
	default:
		break;
	}
MDP_CATCH_VOID
}
static unsigned ctx_flags(int32_t view) {
	return contextmenu_manager::flag_show_shortcuts |
		(view == MDP_CTX_FULL ? contextmenu_manager::flag_view_full : contextmenu_manager::flag_view_reduced);
}
// Flattens a built context menu and keeps it under the current generation: the row count, 0 when
// it has none (nothing kept). Throws on the SDK's errors, so its caller's guard leaves nothing kept.
static int32_t ctx_keep(service_ptr_t<contextmenu_manager> m, std::chrono::steady_clock::time_point t0,
	const char* what, uint32_t* gen) {
	contextmenu_node* root = m->get_root();
	if (!root || static_cast<int>(root->get_type()) != k_sdk_group) return 0;
	std::vector<ctx_row> rows;
	const bool cut = ctx_flatten(root, 0, rows);
	if (rows.empty()) return 0;
	if (cut) console::info("mdplay: the menu was cut at its row or depth limit");
	{
		const double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
		mdplay_timing("mdplay timing: %s %zu rows %.2f ms", what, rows.size(), ms);
	}
	// Only here, so anything thrown on the way leaves nothing kept.
	g_ctx = m;
	g_ctx_rows = std::move(rows);
	*gen = g_ctx_gen;
	return (int32_t)g_ctx_rows.size();
}
int32_t mdp_host_tf_valid(const char* script) { MDP_TRY
    return script && *script && tf_cached(script).is_valid() ? 1 : 0;
MDP_CATCH(0)
}

int32_t mdp_host_extensions(void) { MDP_TRY
    int32_t result = 0;
    for (auto entry : componentversion::enumerate()) {
        pfc::string8 file;
        entry->get_file_name(file);
        result |= extension_bit(file.c_str());
    }
    return result;
MDP_CATCH(0)
}

int32_t mdp_host_track_command(int32_t row, int32_t command) { MDP_TRY
    if (command < 0 || command > 7 || !(mdp_host_extensions() & (command < 6 ? 1 : 2))) return 0;
    metadb_handle_ptr item;
    if (command < 6) {
        if (row < 0 || !has_active_playlist()) return 0;
        auto pm = playlist_manager::get();
        if (size_t(row) >= pm->activeplaylist_get_item_count() ||
            !pm->activeplaylist_get_item_handle(item, size_t(row))) return 0;
    } else if (!playback_control::get()->get_now_playing(item)) return 0;
    if (!item.is_valid()) return 0;
    metadb_handle_list items;
    items.add_item(item);
    auto m = contextmenu_manager::g_create();
    m->init_context_ex(items, contextmenu_manager::flag_view_full,
        command < 6 ? contextmenu_item::caller_playlist : contextmenu_item::caller_now_playing);
    std::vector<ctx_row> rows;
    if (ctx_flatten(m->get_root(), 0, rows)) return 0;
    const auto id = track_command_id(rows, command);
    if (id < 0) return 0;
    auto* node = m->find_by_id(unsigned(id));
    if (!node || int(node->get_type()) != k_sdk_command) return 0;
    node->execute();
    return 1;
MDP_CATCH(0)
}

int32_t mdp_host_ctx_build(int32_t view, uint32_t* gen) { MDP_TRY
	if (!gen) return -1;
	*gen = 0;
	ctx_release();
	// Every build takes a new generation, a failed or empty one included, so a request for the menu
	// just released can never match what is kept now.
	g_ctx_gen = ctx_gen_next(g_ctx_gen);
	if (!has_active_playlist()) return 0;
	const auto t0 = std::chrono::steady_clock::now();
	auto m = contextmenu_manager::g_create();
	m->init_context_playlist(ctx_flags(view));
	return ctx_keep(m, t0, "ctx_build", gen);
MDP_CATCH(-1)
}
int32_t mdp_host_pls_ctx_build(int32_t i, int32_t view, uint32_t* gen) { MDP_TRY
	if (!gen) return -1;
	*gen = 0;
	ctx_release();
	g_ctx_gen = ctx_gen_next(g_ctx_gen);
	if (!pls_valid(i)) return 0;
	const auto t0 = std::chrono::steady_clock::now();
	metadb_handle_list items;
	playlist_manager::get()->playlist_get_all_items((t_size)i, items);
	if (items.get_count() == 0) return 0;
	// What Default UI's tabs and playlist manager ask for (D-080): the playlist's items with the
	// manager as the caller, so a component's items for a playlist show.
	auto m = contextmenu_manager::g_create();
	m->init_context_ex(items, ctx_flags(view), contextmenu_item::caller_playlist_manager);
	return ctx_keep(m, t0, "pls_ctx_build", gen);
MDP_CATCH(-1)
}
int32_t mdp_host_mm_count(void) { MDP_TRY
	mm_tops_read();
	return (int32_t)g_mm_tops.size();
MDP_CATCH(0)
}
int32_t mdp_host_mm_title(int32_t i, char* buf, int32_t cap) { MDP_TRY
	mm_tops_read();
	if (!buf || cap <= 0 || i < 0 || (size_t)i >= g_mm_tops.size()) return -1;
	const std::string& name = g_mm_tops[(size_t)i].name;
	return copy_out(name.c_str(), utf8_cut(name.c_str(), name.size(), (size_t)(cap - 1)), buf, cap);
MDP_CATCH(-1)
}
int32_t mdp_host_mm_build(int32_t menu, int32_t view, uint32_t* gen) { MDP_TRY
	if (!gen) return -1;
	*gen = 0;
	ctx_release();
	g_ctx_gen = ctx_gen_next(g_ctx_gen);
	mm_tops_read();
	if (menu < 0 || (size_t)menu >= g_mm_tops.size()) return 0;
	const auto t0 = std::chrono::steady_clock::now();
	auto m = mainmenu_manager_v2::tryGet();
	if (!m.is_valid()) return 0;
	const bool full = view == MDP_CTX_FULL;
	m->instantiate(g_mm_tops[(size_t)menu].guid);
	auto root = m->generate_menu(mainmenu_manager::flag_show_shortcuts |
		(full ? mainmenu_manager::flag_view_full : mainmenu_manager::flag_view_reduced));
	std::vector<ctx_row> rows;
	std::vector<menu_tree_item::ptr> items;
	const bool cut = mm_flatten(root, 0, full, rows, items);
	if (rows.empty()) return 0;
	if (cut) console::info("mdplay: the menu was cut at its row or depth limit");
	{
		const double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
		mdplay_timing("mdplay timing: mm_build %zu rows %.2f ms", rows.size(), ms);
	}
	// Only here, so anything thrown on the way leaves nothing kept.
	g_mm = m;
	g_mm_items = std::move(items);
	g_ctx_rows = std::move(rows);
	*gen = g_ctx_gen;
	return (int32_t)g_ctx_rows.size();
MDP_CATCH(-1)
}
int32_t mdp_host_mm_build_all(int32_t view, uint32_t* gen) { MDP_TRY
	if (!gen) return -1;
	*gen = 0;
	ctx_release();
	g_ctx_gen = ctx_gen_next(g_ctx_gen);
	mm_tops_read();
	const auto t0 = std::chrono::steady_clock::now();
	const bool full = view == MDP_CTX_FULL;
	std::vector<service_ptr_t<mainmenu_manager_v2>> managers;
	std::vector<ctx_row> rows;
	std::vector<menu_tree_item::ptr> items;
	// A manager per menu (an instance holds one), kept while its items are.
	auto root = [&](const mm_top& top, menu_tree_item::ptr& out) {
		auto m = mainmenu_manager_v2::tryGet();
		if (!m.is_valid()) return false;
		m->instantiate(top.guid);
		out = m->generate_menu(mainmenu_manager::flag_show_shortcuts |
			(full ? mainmenu_manager::flag_view_full : mainmenu_manager::flag_view_reduced));
		managers.push_back(m);
		return true;
	};
	const bool cut = mm_flatten_all(g_mm_tops, root, full, rows, items);
	if (items.empty()) return 0;
	if (cut) console::info("mdplay: the command palette was cut at its row or depth limit");
	{
		const double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
		mdplay_timing("mdplay timing: mm_build_all %zu rows %.2f ms", rows.size(), ms);
	}
	// Only here, so anything thrown on the way leaves nothing kept.
	g_mm_all = std::move(managers);
	g_mm_items = std::move(items);
	g_ctx_rows = std::move(rows);
	*gen = g_ctx_gen;
	return (int32_t)g_ctx_rows.size();
MDP_CATCH(-1)
}
int32_t mdp_host_ctx_row(int32_t i, int32_t* kind, int32_t* depth, uint32_t* flags, int32_t* id,
	char* label, int32_t cap) { MDP_TRY
	if (!kind || !depth || !flags || !id || !label || cap <= 0) return -1;
	if (i < 0 || (size_t)i >= g_ctx_rows.size()) return -1;
	const ctx_row& row = g_ctx_rows[(size_t)i];
	*kind = row.kind;
	*depth = row.depth;
	*flags = row.flags;
	*id = row.id;
	// The stored label never splits a character; a caller's smaller cap still can, so cut first and
	// let copy_out do the copy.
	const size_t n = utf8_cut(row.label.c_str(), row.label.size(), (size_t)(cap - 1));
	return copy_out(row.label.c_str(), n, label, cap);
MDP_CATCH(-1)
}
int32_t mdp_host_ctx_run(uint32_t gen, int32_t id) { MDP_TRY
	if (!ctx_gen_ok(ctx_held(), g_ctx_gen, gen)) return 0;
	// Let go of the menu before any component code runs: a command may call back into mdplay, build
	// another menu, change the playlist or show a modal dialog, and must find none of this one.
	if (g_mm.is_valid() || !g_mm_all.empty()) {
		auto mm = g_mm;  // its manager lives while its item runs
		auto all = g_mm_all;  // or the palette's managers
		auto items = std::move(g_mm_items);
		ctx_release();
		if (id < 0 || (size_t)id >= items.size()) return 0;
		auto item = items[(size_t)id];
		items.clear();
		if (!item.is_valid() || item->type() != menu_tree_item::itemCommand) return 0;
		item->execute(nullptr);
		return 1;
	}
	auto m = g_ctx;
	ctx_release();
	if (id < 0) return 0;
	contextmenu_node* node = m->find_by_id((unsigned)id);
	if (!node || static_cast<int>(node->get_type()) != k_sdk_command) return 0;
	// Never contextmenu_manager::execute_by_id: it is noexcept over a component's execute(), so a
	// throw there would end foobar2000. Here it reaches the catch above (D-020, rule 10).
	node->execute();
	return 1;
MDP_CATCH(0)
}
void mdp_host_ctx_close(uint32_t gen) { MDP_TRY
	if (ctx_gen_ok(ctx_held(), g_ctx_gen, gen)) ctx_release();
MDP_CATCH_VOID
}
// ---- album art (Phase 3 slice 2c, D-021) ------------------------------------------------------
// The main thread dispatches one current request and installs finished thumbnails. Each worker
// owns its SDK handle and abort while fetching and decoding. A deadline releases the queue if
// the worker or its delivery stalls. Nothing polls once outstanding work settles (D-021.2).

struct art_reply {
	bool ok = false;
	bool missing = false;
	std::vector<uint8_t> rgba;  // w * h * 4 bytes, rows packed
	int32_t w = 0, h = 0;
	int32_t kind = 0;           // the kind of picture found (D-120)
	size_t bytes = 0;           // the picture's own size, for the timing line
	double fetch_ms = 0;        // open + query
	double total_ms = 0;        // everything the job did
};

extern "C++" {
struct art_request {
	metadb_handle_ptr item;
	int32_t size;
	std::vector<int32_t> kinds;
	album_art_extractor::ptr extractor;
	bool retried = false;
	uint64_t token = 0;
	fb2k::objRef timer; // delivery watchdog while dispatched, or the delayed startup reread
	std::weak_ptr<art_reply> delivery;
	std::weak_ptr<abort_callback_impl> cancel;
	bool abandoned() const { return token && !timer.is_valid() && delivery.expired(); }
};

struct art_t {
	art_queue queue;
	art_results results;
	std::map<int32_t, art_request> requests;
	int32_t last_id = 0;
	int32_t active = 0;
	uint64_t next_token = 0;
	fb2k::objRef handoff;
	bool shim_initialized = false, art_ready = false;
	fb2k::objRef init_timer;
	art_worker_leases<abort_callback_impl> workers;
	std::chrono::steady_clock::time_point startup = std::chrono::steady_clock::now();
};
static art_t g_art;
static void art_start();
static void art_worker(metadb_handle_ptr item, int32_t size, int32_t id,
	std::vector<int32_t> kinds, std::shared_ptr<abort_callback_impl> abort, uint64_t job, album_art_extractor::ptr extractor,
	std::shared_ptr<art_reply> reply);

// The SDK's identifier of each mdp_art_kind (D-120).
static const GUID& art_kind_guid(int32_t kind) {
	switch (kind) {
	case MDP_ART_BACK: return album_art_ids::cover_back;
	case MDP_ART_DISC: return album_art_ids::disc;
	case MDP_ART_ARTIST: return album_art_ids::artist;
	default: return album_art_ids::cover_front;
	}
}

static double ms_since(std::chrono::steady_clock::time_point t0) {
	return std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
}

static void art_queue_id(int32_t id) {
	if (const auto dropped = g_art.queue.push(id)) {
		g_art.results.forget(dropped);
		g_art.requests.erase(dropped);
	}
}

template<typename F>
static fb2k::objRef art_timer(double interval, F callback) {
	return fb2k::registerTimer(interval, [callback = std::move(callback)] {
		try { callback(); } catch (...) {} // SDK callback boundary (D-007).
	});
}

// The slot controls pacing. The token belongs to the individual attempt and survives handoff.
static void art_complete(int32_t id, uint64_t token, art_reply* reply) {
	auto it = g_art.requests.find(id);
	if (it == g_art.requests.end() || it->second.token != token) {
		art_start(); // A cancelled worker may just have freed a physical lease.
		return;
	}
	auto& request = it->second;
	auto timer = std::move(request.timer);
	if (g_art.active == id) {
		g_art.active = 0;
		g_art.handoff.release();
	}
	const bool startup = std::chrono::steady_clock::now() - g_art.startup < std::chrono::seconds(30);
	if (reply && reply->missing && startup && !request.retried && g_art.requests.size() <= 2 * k_art_queue_max) {
		request.retried = true;
		const uint64_t retry = request.token = ++g_art.next_token;
		try {
			request.timer = art_timer(1.0, [id, retry] {
				auto it = g_art.requests.find(id);
				if (it == g_art.requests.end() || it->second.token != retry) return;
				it->second.token = 0;
				auto timer = std::move(it->second.timer);
				art_queue_id(id);
				art_start();
			});
		} catch (...) {}
		if (request.timer.is_valid()) {
			art_start();
			return;
		}
	}
	g_art.requests.erase(it);
	if (reply && reply->ok) {
		mdplay_timing("mdplay timing: art %zu bytes %dx%d %.2f ms (fetch %.2f ms)", reply->bytes,
			reply->w, reply->h, reply->total_ms, reply->fetch_ms);
		g_art.results.art(id, std::move(reply->rgba), reply->w, reply->h, reply->kind);
	} else if (reply && reply->missing) {
		g_art.results.none(id);
	} else {
		g_art.results.failed(id);
	}
	mdp_ui_event(MDP_EV_ART, reply && (reply->ok || reply->missing) ? 0 : MDP_EV_ART_RETRYABLE);
	art_start();
}

static void art_start() {
	if (!g_art.art_ready || g_art.active || g_art.queue.empty()) return;
	auto abort = std::make_shared<abort_callback_impl>();
	auto& waiting = g_art.queue.ids;
	// Leave refused requests in place. Another path can still use the reserved capacity.
	auto next = std::find_if(waiting.rbegin(), waiting.rend(), [&](int32_t id) {
		const auto& request = g_art.requests.at(id);
		return g_art.workers.acquire(request.item->get_path(), request.extractor.is_valid(), abort);
	});
	if (next == waiting.rend()) return;
	const int32_t id = *next;
	waiting.erase(std::next(next).base());
	auto& request = g_art.requests.at(id);
	const uint64_t token = request.token = ++g_art.next_token;
	g_art.active = id;
	try {
		auto reply = std::make_shared<art_reply>();
		request.delivery = reply;
		request.cancel = abort;
		request.timer = art_timer(60.0, [id, token] {
			auto it = g_art.requests.find(id);
			if (it == g_art.requests.end() || it->second.token != token) return;
			auto timer = std::move(it->second.timer);
			if (!it->second.delivery.expired()) return;
			mdplay_timing("mdplay timing: art expired id %d queue %zu", id, g_art.queue.size());
			art_complete(id, token, nullptr);
		});
		g_art.handoff = art_timer(3.0, [id, token] {
			auto it = g_art.requests.find(id);
			if (g_art.active != id || it == g_art.requests.end() || it->second.token != token) return;
			auto timer = std::move(g_art.handoff);
			g_art.active = 0;
			mdplay_timing("mdplay timing: art detached id %d queue %zu", id, g_art.queue.size());
			art_start();
		});
		if (request.timer.is_valid() && g_art.handoff.is_valid()) {
			fb2k::splitTask(pfc::thread::argWinPriority(THREAD_PRIORITY_BELOW_NORMAL),
				[item = request.item, size = request.size, kinds = request.kinds, extractor = request.extractor,
				 id, abort, token, reply, queued = waiting.size()]() mutable {
					mdplay_timing("mdplay timing: art started id %d token %llu queue-at-dispatch %zu tick %llu",
						id, token, queued, GetTickCount64());
					try {
						art_worker(item, size, id, std::move(kinds), std::move(abort), token, std::move(extractor), std::move(reply));
					} catch (...) {} // Expiry releases the id if allocating or posting a reply failed.
				});
			return;
		}
	} catch (...) {}
	abort.reset();
	art_complete(id, token, nullptr);
}

// The worker. fb2k::splitTask runs this body bare on a pfc::splitThread, so nothing may escape it.
// It owns its inputs. Only the main thread touches the scheduler and installs the result.
static void art_worker(metadb_handle_ptr item, int32_t size, int32_t id,
	std::vector<int32_t> kinds, std::shared_ptr<abort_callback_impl> abort, uint64_t job, album_art_extractor::ptr extractor,
	std::shared_ptr<art_reply> reply) {
	bool aborted = false;
	const auto t0 = std::chrono::steady_clock::now();
	try {
		// The core signals this before waiting for splitTask's lifetime reference.
		fb2k::abort_notify shutdown(fb2k::mainAborter(), [&abort] { abort->abort(); });
		abort->check();
		std::vector<uint8_t> bytes;
		std::vector<uint8_t> out;
		int32_t w = 0, h = 0, found = -1;
		double decode_ms = 0;
		const auto t1 = std::chrono::steady_clock::now();
		try {
			album_art_extractor_instance_ptr inst;
			if (extractor.is_valid()) {
				inst = extractor->open({}, item->get_path(), *abort);
			} else {
				// Only local items use the manager's embedded, folder and fallback sources.
				metadb_handle_list items;
				items.add_item(item);
				pfc::list_t<GUID> ids;
				for (int32_t k : kinds) ids.add_item(art_kind_guid(k));
				inst = album_art_manager_v2::get()->open(items, ids, *abort);
			}
			if (inst.is_valid()) {
				size_t missing = 0;
				auto fetch = [&](int32_t k) -> bool {
					bytes.clear();
					try {
						album_art_data_ptr data = inst->query(art_kind_guid(k), *abort);
						if (data.is_valid()) {
							const size_t n = data->get_size();
							const void* p = data->get_ptr();
							if (p && n > 0 && n <= k_art_bytes_max) {
								const uint8_t* b = static_cast<const uint8_t*>(p);
								bytes.assign(b, b + n);
							}
						}
					} catch (exception_album_art_not_found const&) {
						++missing;
					}
					return !bytes.empty();
				};
				auto decode = [&]() -> bool {
					if (abort->is_aborting()) return false;
					if (size == 0) return true; // Artwork takes the original.
					const auto td = std::chrono::steady_clock::now();
					out.assign(static_cast<size_t>(size) * static_cast<size_t>(size) * 4, 0);
					w = 0;
					h = 0;
					const bool ok =
						mdp_ui_art_decode(bytes.data(), bytes.size(), size, out.data(), out.size(), &w, &h) &&
						w > 0 && h > 0 && static_cast<size_t>(w) * static_cast<size_t>(h) * 4 <= out.size();
					decode_ms += ms_since(td);
					return ok;
				};
				found = art_first_shown(kinds.data(), static_cast<int32_t>(kinds.size()), fetch, decode);
				reply->missing = missing == kinds.size();
			}
		} catch (exception_album_art_not_found const&) {
			reply->missing = true;
		} catch (exception_aborted const&) {
			aborted = true;
		} catch (...) {
			reply->missing = false;
		}
		reply->fetch_ms = ms_since(t1) - decode_ms;
		reply->bytes = found >= 0 ? bytes.size() : 0;
		if (found >= 0 && !abort->is_aborting()) {
			out.resize(static_cast<size_t>(w) * static_cast<size_t>(h) * 4);
			reply->rgba = size == 0 ? std::move(bytes) : std::move(out);
			reply->w = w;
			reply->h = h;
			reply->kind = found;
			reply->ok = true;
		}
	} catch (...) {
		reply->missing = false;
	}
	aborted |= abort->is_aborting();
	if (aborted) reply->missing = reply->ok = false;
	abort.reset(); // Release the worker's lease before the main thread starts the next job.
	reply->total_ms = ms_since(t0);
	mdplay_timing("mdplay timing: art finished id %d token %llu %s %.2f ms tick %llu", id, job,
		aborted ? "aborted" : reply->ok ? "art" : reply->missing ? "none" : "error", reply->total_ms, GetTickCount64());
	try {
		fb2k::inMainThread([id, job, reply] {
			try { art_complete(id, job, reply.get()); } catch (...) {}
		});
	} catch (...) {} // The deadline also covers failure to post this reply.
}

// More than one filesystem can claim an opaque path. The SDK caches the first
// match, which can be a local catch-all. Honour a remote owner in either order.
static bool art_nonlocal(const char* path) {
	if (std::string_view(path).starts_with("file://"))
		return filesystem::g_is_remote_or_unrecognized(path);
	bool recognized = false;
	for (auto fs : filesystem::enumerate()) {
		if (!fs->is_our_path(path)) continue;
		if (fs->is_remote(path)) return true;
		recognized = true;
	}
	return !recognized;
}

static void art_route(int32_t id) {
	auto it = g_art.requests.find(id);
	if (it == g_art.requests.end()) return;
	try {
		const char* path = it->second.item->get_path();
		if (art_network_url(path) || (art_nonlocal(path) &&
				!album_art_extractor::g_get_interface(it->second.extractor, path))) {
			g_art.requests.erase(it);
			g_art.results.none(id);
			mdp_ui_event(MDP_EV_ART, 0);
			return;
		}
	} catch (...) {
		g_art.requests.erase(id);
		g_art.results.failed(id);
		mdp_ui_event(MDP_EV_ART, MDP_EV_ART_RETRYABLE);
		return;
	}
	art_queue_id(id);
	mdplay_timing("mdplay timing: art request sent id %d queue %zu tick %llu", id, g_art.queue.size(), GetTickCount64());
	art_start();
}

// The UI can request covers before initquit runs, and other components can init
// after us. Preserve the pending IDs so both panes and columns receive the answer.
static void art_finish_init() {
	if (g_art.art_ready || !g_art.shim_initialized) return;
	if (core_api::is_initializing()) {
		if (g_art.queue.empty() || g_art.init_timer.is_valid()) return;
		// A nested message pump ran the posted callback before startup returned.
		try { g_art.init_timer = art_timer(0.05, art_finish_init); } catch (...) {}
		if (!g_art.init_timer.is_valid()) {
			for (auto id : std::exchange(g_art.queue.ids, {})) {
				g_art.requests.erase(id);
				g_art.results.failed(id);
			}
			mdp_ui_event(MDP_EV_ART, MDP_EV_ART_RETRYABLE);
		}
		return;
	}
	g_art.init_timer.release();
	g_art.art_ready = true;
	auto deferred = std::exchange(g_art.queue.ids, {});
	for (auto id : deferred) art_route(id);
}

static int32_t art_enqueue(metadb_handle_ptr const& h, int32_t size,
	std::vector<int32_t> kinds = {}) {
	const int32_t id = g_art.results.next_id(g_art.last_id);
	g_art.last_id = id;
	g_art.results.running(id);
	if (kinds.empty()) kinds.push_back(MDP_ART_FRONT);
	g_art.requests.emplace(id, art_request{h, size, std::move(kinds), {}});
	if (g_art.art_ready) art_route(id);
	else {
		art_queue_id(id);
		art_finish_init();
	}
	return id;
}

// A reply dropped after the one-shot watchdog is discovered on demand.
static void art_check_delivery(int32_t id) {
	auto it = g_art.requests.find(id);
	if (it != g_art.requests.end() && it->second.abandoned()) art_complete(id, it->second.token, nullptr);
}

} // extern "C++"

int32_t mdp_host_art_request(int32_t item, int32_t size) { MDP_TRY
	if (!art_size_ok(size) || item < 0 || !has_active_playlist()) return 0;
	auto pm = playlist_manager::get();
	if ((t_size)item >= pm->activeplaylist_get_item_count()) return 0;
	metadb_handle_ptr h;
	if (!pm->activeplaylist_get_item_handle(h, (t_size)item) || !h.is_valid()) return 0;
	return art_enqueue(h, size);
MDP_CATCH(0)
}
// The panes' track: the one playing (paused counts), or the active playlist's focused item. An
// invalid handle when there is none or `which` is neither.
extern "C++" {
static metadb_handle_ptr art_track(int32_t which) {
	metadb_handle_ptr h;
	if (which == MDP_ART_PLAYING) {
		if (!playback_control::get()->get_now_playing(h)) return metadb_handle_ptr();
	} else if (which == MDP_ART_FOCUS) {
		if (!has_active_playlist()) return metadb_handle_ptr();
		if (!playlist_manager::get()->activeplaylist_get_focus_item_handle(h)) return metadb_handle_ptr();
	} else {
		return metadb_handle_ptr();
	}
	return h;
}
} // extern "C++"
int32_t mdp_host_playing_path(char* buf, int32_t cap) { MDP_TRY
    auto h = art_track(MDP_ART_PLAYING);
    if (!h.is_valid()) return -1;
    const char* path = h->get_path();
    if (!path || cap <= 0 || strlen(path) >= size_t(cap)) return -1;
    return copy_out(path, strlen(path), buf, cap);
MDP_CATCH(-1)
}
int32_t mdp_host_original_request(int32_t kind) { MDP_TRY
    auto h = art_track(MDP_ART_PLAYING);
    if (!h.is_valid() || kind < 0 || kind >= k_art_kinds) return 0;
    return art_enqueue(h, 0, {kind});
MDP_CATCH(0)
}
int32_t mdp_host_original_take(int32_t id, uint8_t* data, int32_t cap) { MDP_TRY
    const bool probe = !data && cap == 0;
    if (!probe && (!data || cap <= 0)) return -1;
    art_check_delivery(id);
    const auto it = g_art.results.m.find(id);
    if (it == g_art.results.m.end()) return -1;
    const auto n = it->second.rgba.size();
    if (probe && it->second.st == art_done_art) return static_cast<int32_t>(n);
    uint8_t unused = 0;
    if (probe) data = &unused;
    int32_t w = 0, h = 0;
    const auto code = g_art.results.take(id, data, size_t(cap), &w, &h);
    return code == 1 ? static_cast<int32_t>(n) : code;
MDP_CATCH(-1)
}
void mdp_host_original_cancel(int32_t id) { MDP_TRY
    auto it = g_art.requests.find(id);
    if (it != g_art.requests.end() && it->second.size == 0) {
        if (auto abort = it->second.cancel.lock()) abort->abort();
        std::erase(g_art.queue.ids, id);
        g_art.requests.erase(it);
        if (g_art.active == id) {
            g_art.active = 0;
            g_art.handoff.release();
        }
    }
    g_art.results.forget(id);
    art_start();
MDP_CATCH_VOID
}
int32_t mdp_host_art_request_track(int32_t which, int32_t size) { MDP_TRY
	if (!art_size_ok(size)) return 0;
	metadb_handle_ptr h = art_track(which);
	if (!h.is_valid()) return 0;
	return art_enqueue(h, size);
MDP_CATCH(0)
}
int32_t mdp_host_art_request_track_kind(int32_t which, int32_t size, int32_t kind, int32_t step) { MDP_TRY
	if (!art_size_ok(size)) return 0;
	int32_t order[k_art_kinds] = {};
	const int32_t n = art_kind_order(kind, step, order);
	if (n <= 0) return 0;
	metadb_handle_ptr h = art_track(which);
	if (!h.is_valid()) return 0;
	return art_enqueue(h, size, std::vector<int32_t>(order, order + n));
MDP_CATCH(0)
}

// foobar2000's own picture viewer for `h`'s picture of `kind` (D-120): what Default UI's album art
// element opens on a double click. The viewer loads the picture itself. Nothing for a path that is
// not on this machine: looking beside it could reach the network (D-079).
static int32_t art_view(metadb_handle_ptr const& h, int32_t kind) {
	if (!h.is_valid() || kind < 0 || kind >= k_art_kinds) return 0;
	if (filesystem::g_is_remote_or_unrecognized(h->get_path())) return 0;
	fb2k::imageViewer::ptr viewer;
	if (!fb2k::imageViewer::tryGet(viewer) || viewer.is_empty()) return 0;
	metadb_handle_list items;
	items.add_item(h);
	viewer->load_and_show(core_api::get_main_window(), items, art_kind_guid(kind), 0);
	return 1;
}
int32_t mdp_host_art_view_track(int32_t which, int32_t kind) { MDP_TRY
	return art_view(art_track(which), kind);
MDP_CATCH(0)
}
int32_t mdp_host_art_view_item(int32_t item, int32_t kind) { MDP_TRY
	if (item < 0 || !has_active_playlist()) return 0;
	auto pm = playlist_manager::get();
	if ((t_size)item >= pm->activeplaylist_get_item_count()) return 0;
	metadb_handle_ptr h;
	if (!pm->activeplaylist_get_item_handle(h, (t_size)item)) return 0;
	return art_view(h, kind);
MDP_CATCH(0)
}
int32_t mdp_host_art_take(int32_t id, uint8_t* rgba, int32_t cap, int32_t* w, int32_t* h) { MDP_TRY
	if (!rgba || !w || !h || cap <= 0) return -1;
	art_check_delivery(id);
	return g_art.results.take(id, rgba, static_cast<size_t>(cap), w, h);
MDP_CATCH(-1)
}
int32_t mdp_host_art_take_kind(int32_t id, uint8_t* rgba, int32_t cap, int32_t* w, int32_t* h,
	int32_t* kind) { MDP_TRY
	if (!rgba || !w || !h || !kind || cap <= 0) return -1;
	art_check_delivery(id);
	return g_art.results.take(id, rgba, static_cast<size_t>(cap), w, h, kind);
MDP_CATCH(-1)
}
int32_t mdp_host_art_has_abandoned(void) { MDP_TRY
	return std::any_of(g_art.requests.begin(), g_art.requests.end(),
		[](auto const& entry) { return entry.second.abandoned(); });
MDP_CATCH(0)
}
void mdp_host_art_cancel_all(void) { MDP_TRY
	// Include detached requests whose extractors are still running.
	for (const auto& lease : g_art.workers.live) {
		if (auto abort = lease.worker.lock()) abort->abort();
	}
	g_art.handoff.release();
	g_art.init_timer.release();
	g_art.active = 0;
	g_art.queue.clear();
	g_art.results.clear();
	g_art.requests.clear();
MDP_CATCH_VOID
}

void mdp_host_cmd(int32_t cmd) { MDP_TRY
	switch (cmd) {
	case MDP_CMD_PREFERENCES: standard_commands::main_preferences(); break;
	case MDP_CMD_EXIT:
		mdp_host_art_cancel_all();
		standard_commands::main_exit();
		break;
	case MDP_CMD_SWITCH_DEFAULT_UI:
		// The core exposes no API to change the user interface module; the choice lives in
		// Preferences > Display > User interface module, so open that page.
		ui_control::get()->show_preferences(preferences_page::guid_display);
		break;
	}
MDP_CATCH_VOID
}
void* mdp_host_main_icon(int32_t size) { MDP_TRY
	if (size < 1 || size > 256) return nullptr;
	return ui_control::get()->load_main_icon((unsigned)size, (unsigned)size);
MDP_CATCH(nullptr)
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
int32_t mdp_host_cfg_cursor_follows(void) { MDP_TRY
	// foobar2000's own preference (Preferences > Playback), the one Default UI's playlist obeys:
	// off unless the user turned it on.
	return config_object::g_get_data_bool_simple(
		standard_config_objects::bool_cursor_follows_playback, false) ? 1 : 0;
MDP_CATCH(0)
}
int32_t mdp_host_layout_get(char* buf, int32_t cap) { MDP_TRY
	pfc::string8 v = g_cfg_layout.get();
	return copy_out(v.c_str(), v.length(), buf, cap);
MDP_CATCH(-1)
}
void mdp_host_layout_set(const char* v) { MDP_TRY g_cfg_layout.set(v ? v : ""); MDP_CATCH_VOID
}
int32_t mdp_host_look_get(char* buf, int32_t cap) { MDP_TRY
	pfc::string8 v = g_cfg_look.get();
	return copy_out(v.c_str(), v.length(), buf, cap);
MDP_CATCH(-1)
}
void mdp_host_look_set(const char* v) { MDP_TRY g_cfg_look.set(v ? v : ""); MDP_CATCH_VOID
}
int32_t mdp_host_view_get(char* buf, int32_t cap) { MDP_TRY
	pfc::string8 v = g_cfg_view.get();
	return copy_out(v.c_str(), v.length(), buf, cap);
MDP_CATCH(-1)
}
void mdp_host_view_set(const char* v) { MDP_TRY g_cfg_view.set(v ? v : ""); MDP_CATCH_VOID
}
int32_t mdp_host_columns_get(char* buf, int32_t cap) { MDP_TRY
	pfc::string8 v = g_cfg_columns.get();
	return copy_out(v.c_str(), v.length(), buf, cap);
MDP_CATCH(-1)
}
void mdp_host_columns_set(const char* v) { MDP_TRY g_cfg_columns.set(v ? v : ""); MDP_CATCH_VOID
}
// ---- F2's tag edit (D-182) ----------------------------------------------------------------------
// The items F2 took and the field it edits, from its begin to its end: the handles, never indices,
// so a playlist change in between writes to the items the edit started on.
static metadb_handle_list g_field_items;
static std::string g_field_name;
static bool g_field_split;

// The core's Properties Dialog > Multivalue fields entry in Advanced Preferences.
static bool field_allows_splitting(std::string_view field) {
	static constexpr GUID guid = {0x09035da1, 0x0e77, 0x4772, {0xb6, 0xf2, 0x49, 0x08, 0xff, 0x2e, 0x70, 0xd8}};
	try {
		advconfig_entry_string::ptr entry;
		if (advconfig_entry::g_find_t(entry, guid)) {
			pfc::string8 fields;
			entry->get_state(fields);
			return is_multivalue_field(fields.c_str(), field);
		}
	} catch (...) {
		// A missing or unreadable setting has the same conservative policy.
	}
	console::print("mdplay: Could not read the Properties Multivalue fields setting. Fields with several values require Properties.");
	return false;
}

// File attributes in the metadb can be stale. The updater checks current permissions.
static bool field_local_target(const metadb_handle_ptr& h) {
	return h.is_valid() && is_local_field_target(h->get_path());
}

static t_size field_value_count(const file_info& info, t_size idx) {
	return idx == pfc::infinite_size ? 0 : info.meta_enum_value_count(idx);
}

static int32_t field_values(const metadb_handle_ptr& h, const char* field, bool split, size_t cap,
		std::vector<std::string>& out) {
	metadb_info_container::ptr info = h->get_info_ref();
	if (!info.is_valid()) return -1;
	const file_info& fi = info->info();
	const t_size idx = fi.meta_find(field);
	const auto count = field_value_count(fi, idx);
	if (!field_values_editable(split, count)) return MDP_FIELD_NEEDS_PROPERTIES;
	return read_field_values(count, cap, [&](size_t k) { return fi.meta_enum_value(idx, k); }, out) ? 0 : -1;
}

int32_t mdp_host_pl_field_begin(const char* field, char* buf, int32_t cap, int32_t* multiple) { MDP_TRY
	const auto started = std::chrono::steady_clock::now();
	g_field_items.remove_all();
	g_field_name.clear();
	if (!field || !*field || !buf || cap <= 0 || !multiple) return -1;
	*multiple = 0;
	buf[0] = 0;
	if (!has_active_playlist()) return 0;
	auto pm = playlist_manager::get();
	const t_size n = pm->activeplaylist_get_item_count();
	const t_size focus = pm->activeplaylist_get_focus_item();
	// The selection when the focused item is in it, as Default UI's inline edit takes it; else
	// the focused item alone.
	metadb_handle_list items;
	const auto scope = field_edit_scope(n, focus, [&](size_t i) {
		return pm->activeplaylist_is_item_selected(i);
	});
	if (scope == field_scope::none) return 0;
	if (scope == field_scope::selection) {
		metadb_handle_list entries;
		pm->activeplaylist_get_selected_items(entries);
		copy_unique_field_targets(entries.get_count(), [&](size_t i) { return entries[i].get_ptr(); },
			[&](size_t i) { items.add_item(entries[i]); });
	} else {
		metadb_handle_ptr h;
		if (pm->activeplaylist_get_item_handle(h, focus) && h.is_valid()) items.add_item(h);
	}
	const bool split = field_allows_splitting(field);
	field_draft_values draft;
	for (t_size i = 0; i < items.get_count(); ++i) {
		if (!field_local_target(items[i])) return 0;
		std::vector<std::string> v;
		const auto result = field_values(items[i], field, split, static_cast<size_t>(cap), v);
		if (result < 0) return result;
		draft.add(std::move(v));
	}
	const auto shown = draft.text();
	if (copy_out(shown.c_str(), shown.size(), buf, cap) < 0) return -1;
	g_field_items = items;
	g_field_name = field;
	g_field_split = split;
	*multiple = draft.multiple ? 1 : 0;
	mdplay_timing("mdplay timing: F2 %zu tracks %.2f ms", (size_t)items.get_count(), ms_since(started));
	return (int32_t)items.get_count();
MDP_CATCH(-1)
}

// Sets one field to the values typed, on the tag updater's own thread: only its own copies are read
// there. An item whose values are already those is left unwritten.
class field_filter : public file_info_filter {
public:
	field_filter(std::string name, std::vector<std::string> values, bool split)
		: m_name(std::move(name)), m_values(std::move(values)), m_split(split) {}
	bool apply_filter(trackRef, t_filestats, file_info& info) override {
		const t_size idx = info.meta_find(m_name.c_str());
		// The file can have changed since the cached check at Enter.
		return apply_field_values(m_split, m_values, field_value_count(info, idx),
			[&](size_t k) { return info.meta_enum_value(idx, k); },
			[&] { info.meta_remove_field(m_name.c_str()); },
			[&](const std::string& v) { info.meta_add(m_name.c_str(), v.c_str()); });
	}
private:
	std::string m_name;
	std::vector<std::string> m_values;
	bool m_split;
};

int32_t mdp_host_pl_field_commit(const char* value) { MDP_TRY
	const auto started = std::chrono::steady_clock::now();
	metadb_handle_list items = g_field_items;
	std::string name = std::move(g_field_name);
	g_field_items.remove_all();
	g_field_name.clear();
	if (!value || name.empty()) return -1;
	const t_size n = items.get_count();
	const bool split = field_allows_splitting(name);
	if (!split) {
		for (t_size i = 0; i < n; ++i) {
			const auto info = items[i]->get_info_ref();
			const auto& fi = info->info();
			if (!field_values_editable(split, field_value_count(fi, fi.meta_find(name.c_str()))))
				return MDP_FIELD_NEEDS_PROPERTIES;
		}
	}
	if (split != g_field_split) return -1;
	return (int32_t)submit_field_update(n, [&](size_t i) { return field_local_target(items[i]); }, [&] {
		// The updater owns the file I/O and reports permission failures.
		auto filter = fb2k::service_new<field_filter>(std::move(name), tag_values(value, split), split);
		metadb_io_v2::get()->update_info_async(items, filter, core_api::get_main_window(),
			metadb_io_v2::op_flag_delay_ui, nullptr);
		mdplay_timing("mdplay timing: Enter %zu tracks %.2f ms", (size_t)n, ms_since(started));
	});
MDP_CATCH(-1)
}
void mdp_host_pl_field_end(void) { MDP_TRY
	g_field_items.remove_all();
	g_field_name.clear();
MDP_CATCH_VOID
}

int32_t mdp_host_profile_path(char* buf, int32_t cap) { MDP_TRY
	const char* profile = core_api::get_profile_path();
	if (!profile) return -1;
	pfc::string8 path(profile);
	if (strstr(profile, "://") && !filesystem::g_get_native_path(profile, path)) return -1;
	return copy_out(path.c_str(), path.length(), buf, cap);
MDP_CATCH(-1)
}
int32_t mdp_host_look_file_dialog(int32_t save, const char* folder, char* buf, int32_t cap) { MDP_TRY
	pfc::string8 path;
	const char* title = save ? "Save look preset as" : "Open look preset";
	if (!uGetOpenFileName(core_api::get_main_window(), "mdplay look|*.mdlook|All files|*.*", 0, "mdlook",
			title, folder, path, save ? TRUE : FALSE))
		return 0;
	return copy_out(path.c_str(), path.length(), buf, cap);
MDP_CATCH(-1)
}
int32_t mdp_host_layout_presets_get(char* buf, int32_t cap) { MDP_TRY
	pfc::string8 v = g_cfg_layout_presets.get();
	return copy_out(v.c_str(), v.length(), buf, cap);
MDP_CATCH(-1)
}
void mdp_host_layout_presets_set(const char* v) { MDP_TRY g_cfg_layout_presets.set(v ? v : ""); MDP_CATCH_VOID
}
// Windows' common item dialog (IFileOpenDialog / IFileSaveDialog), modal over foobar2000's
// window. COM is already initialised on the main thread (foobar2000's, and mdplay's own
// OleInitialize for the drop target, D-051).
int32_t mdp_host_layout_file_dialog(int32_t save, char* buf, int32_t cap) { MDP_TRY
	pfc::com_ptr_t<IFileDialog> dlg;
	if (FAILED(CoCreateInstance(save ? CLSID_FileSaveDialog : CLSID_FileOpenDialog, nullptr,
			CLSCTX_INPROC_SERVER, IID_PPV_ARGS(dlg.receive_ptr()))))
		return -1;
	const COMDLG_FILTERSPEC types[] = {
		{ L"mdplay layout (*.mdlayout)", L"*.mdlayout" },
		{ L"All files (*.*)", L"*.*" },
	};
	dlg->SetFileTypes(2, types);
	dlg->SetFileTypeIndex(1);
	dlg->SetDefaultExtension(L"mdlayout");
	dlg->SetTitle(save ? L"Export layout" : L"Import layout");
	FILEOPENDIALOGOPTIONS opts = 0;
	dlg->GetOptions(&opts);
	opts |= FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | (save ? FOS_OVERWRITEPROMPT : FOS_FILEMUSTEXIST);
	dlg->SetOptions(opts);
	if (save) dlg->SetFileName(L"layout.mdlayout");
	HRESULT hr = dlg->Show(core_api::get_main_window());
	if (hr == HRESULT_FROM_WIN32(ERROR_CANCELLED)) return 0;
	if (FAILED(hr)) return -1;
	pfc::com_ptr_t<IShellItem> item;
	if (FAILED(dlg->GetResult(item.receive_ptr()))) return -1;
	PWSTR wide = nullptr;
	if (FAILED(item->GetDisplayName(SIGDN_FILESYSPATH, &wide)) || !wide) return -1;
	pfc::string8 path = pfc::stringcvt::string_utf8_from_wide(wide).get_ptr();
	CoTaskMemFree(wide);
	return copy_out(path.c_str(), path.length(), buf, cap);
MDP_CATCH(-1)
}
void mdp_host_log(const char* text) { MDP_TRY console::info(text); MDP_CATCH_VOID
}
void mdp_host_timing(const char* text) { MDP_TRY if (text) mdplay_timing("%s", text); MDP_CATCH_VOID
}
void mdp_host_shutdown(void) { MDP_TRY
	mdp_host_art_cancel_all();
	// A posted completion then finds a newer generation and does nothing, and a running build is
	// aborted so foobar2000's shutdown does not wait on it.
	groups_invalidate(false);
	g_status_totals.shutdown();
	// The menu's manager is released here too (a release is main-thread only), so no path leaves a
	// service reference to static destruction.
	ctx_release();
	// Any hosted element mdplay did not destroy (it does, before its window goes).
	mdplay_dui_shutdown();
	// The visualisation stream, if the spectrum left it open.
	mdplay_vis_shutdown();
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
				flag_on_playback_starting | flag_on_playback_time | flag_on_volume_change | flag_on_playback_dynamic_info_track | flag_on_playback_edited;
		}
		void on_playback_starting(play_control::t_track_command, bool) override { mdplay_vis_starting(); }
		void on_playback_new_track(metadb_handle_ptr t) override { mdplay_vis_new_track(t); mdp_ui_event(MDP_EV_NEW_TRACK, 0); }
		void on_playback_stop(play_control::t_stop_reason r) override { mdplay_vis_stop(); mdp_ui_event(MDP_EV_STOP, (double)r); }
		void on_playback_seek(double t) override { mdplay_vis_seek(t); mdp_ui_event(MDP_EV_SEEK, t); }
		void on_playback_pause(bool p) override { if (!p) mdplay_vis_resumed(); mdp_ui_event(MDP_EV_PAUSE, p ? 1 : 0); }
		// The same item, its info or its stream title changed (a tag write, the play count, a
		// radio stream's title): the rows are re-read, and nothing treats it as a new track (D-050).
		void on_playback_edited(metadb_handle_ptr) override { mdp_ui_event(MDP_EV_TRACK_INFO, 0); }
		void on_playback_dynamic_info(const file_info&) override {}
		void on_playback_dynamic_info_track(const file_info&) override { mdp_ui_event(MDP_EV_TRACK_INFO, 0); }
		void on_playback_time(double t) override { mdp_ui_event(MDP_EV_TIME, t); }
		void on_volume_change(float v) override { mdp_ui_event(MDP_EV_VOLUME, v); }
	};
	static play_callback_static_factory_t<mdplay_play_callback> g_pcb;

	class mdplay_status_config : public config_object_notify {
	public:
		t_size get_watched_object_count() override { return 1; }
		GUID get_watched_object(t_size) override {
			return standard_config_objects::bool_playlist_stop_after_current;
		}
		void on_watched_object_changed(const service_ptr_t<config_object>&) override {
			mdp_ui_event(MDP_EV_STATUS_FLAGS, 0);
		}
	};
	static service_factory_single_t<mdplay_status_config> g_status_config;

	// foobar2000's playback queue (D-085): the playlist view's queue marks are read again on this
	// event only. Its own service, so it exists for the whole run; an event before the window
	// exists reaches no app and is dropped.
	class mdplay_queue_callback : public playback_queue_callback {
	public:
		void on_changed(t_change_origin) override { mdp_ui_event(MDP_EV_QUEUE, 0); }
	};
	static service_factory_single_t<mdplay_queue_callback> g_queue_callback;
}

// The playback order can be changed elsewhere (Playback menu, another component). There is no UI
// timer polling for it, so the change arrives as an event. The callback exists between init and quit.
namespace {
	class mdplay_order_callback : public playlist_callback_single_impl_base {
	public:
		mdplay_order_callback() : playlist_callback_single_impl_base(flag_on_playback_order_changed) {}
		        void on_playback_order_changed(t_size index) override {
            mdplay_vis_order(playlist_manager::get()->playback_order_get_name(index));
            mdp_ui_event(MDP_EV_ORDER, (double)index);
        }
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
	using status_playlist_callback = status_playlist_events<playlist_callback_single_impl_base, bit_array, t_size>;
	class mdplay_playlist_callback : public status_playlist_callback {
		void status_invalidate(bool content) override { ::status_invalidate(content); }
		void playlist_changed() override { groups_invalidate(false); mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void selection_changed() override { mdp_ui_event(MDP_EV_SELECTION, 0); }
	public:
		mdplay_playlist_callback() : status_playlist_callback(
			flag_on_items_added | flag_on_items_reordered | flag_on_items_removed |
			flag_on_items_modified | flag_on_items_replaced |
			flag_on_items_selection_change | flag_on_item_focus_change | flag_on_playlist_switch) {}
		void on_items_added(t_size, metadb_handle_list_cref, const bit_array&) override { status_invalidate(true); groups_invalidate(false); mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void on_items_reordered(const t_size*, t_size) override { groups_invalidate(false); mdp_ui_event(MDP_EV_PLAYLIST, 0); }
		void on_items_modified(const bit_array&) override { status_invalidate(true); groups_invalidate(true); mdp_ui_event(MDP_EV_PLAYLIST, 1); }
		void on_items_replaced(const bit_array&, const pfc::list_base_const_t<playlist_callback::t_on_items_replaced_entry>&) override {
			status_invalidate(true);
			groups_invalidate(false);
			mdp_ui_event(MDP_EV_PLAYLIST, 0);
		}
		void on_item_focus_change(t_size, t_size) override { mdp_ui_event(MDP_EV_SELECTION, MDP_EV_SELECTION_FOCUS); }
	};

	// The playlists themselves, for the tabs and the manager (D-037): any made, removed, renamed,
	// moved, locked or made active, and items added to or removed from any of them (the manager
	// shows the counts). One event for each; the UI reads the list again when it next draws.
	using drag_callbacks = drag_playlist_events<playlist_callback_impl_base, bit_array, metadb_handle_list_cref,
		pfc::list_base_const_t<playlist_callback::t_on_items_replaced_entry>>;
	class mdplay_playlists_callback : public drag_callbacks {
        void origin_added(size_t pl, size_t base, metadb_handle_list_cref items) override {
            try {
                if (g_drag.dropping && g_drag.origin_unchanged &&
                    playlist_manager_v5::get()->find_playlist_by_guid(g_drag.playlist) == pl &&
                    drag_insert(g_drag.dropping, base, items.get_count(), g_drag.original_size,
                        g_drag.at, g_drag.items, [&](size_t i) { return items[i]; })) return;
            } catch (...) {}
            drag_origin_changed(pl);
        }
        void origin_changed(size_t pl) override { drag_origin_changed(pl); }
		void origin_maybe_removed() override { drag_origin_changed(pfc::infinite_size); }
		void playlist_counts_changed() override { mdp_ui_event(MDP_EV_PLAYLISTS, 0); }
	public:
		mdplay_playlists_callback() : drag_callbacks(
			flag_on_playlist_activate | flag_on_playlist_created | flag_on_playlists_reorder |
			flag_on_playlist_renamed | flag_on_playlist_locked) {}
		void on_playlist_activate(t_size, t_size) override { mdp_ui_event(MDP_EV_PLAYLISTS, 0); }
		void on_playlist_created(t_size, const char*, t_size) override { mdp_ui_event(MDP_EV_PLAYLISTS, 0); }
		void on_playlists_reorder(const t_size*, t_size) override { mdp_ui_event(MDP_EV_PLAYLISTS, 0); }
		void on_playlist_renamed(t_size, const char*, t_size) override { mdp_ui_event(MDP_EV_PLAYLISTS, 0); }
		void on_playlist_locked(t_size, bool) override { mdp_ui_event(MDP_EV_PLAYLISTS, 0); }
	};

	// Construct all three listeners together. A failed constructor unregisters the
	// preceding listeners and leaves on_init free to retry.
	struct playlist_watches {
		mdplay_order_callback order;
		mdplay_playlist_callback playlist;
		mdplay_playlists_callback playlists;
	};
	static std::unique_ptr<playlist_watches> g_watches;

	class mdplay_initquit : public initquit {
	public:
		void on_init() override {
			if (!g_watches) {
				mdp_host_watch_playlists();
				// Early registration failed, or another UI is active. Reconcile
				// even a same-count change made during the unobserved interval.
				try {
					groups_invalidate(false);
					mdp_ui_event(MDP_EV_PLAYLISTS, 0);
					mdp_ui_event(MDP_EV_PLAYLIST, 0);
				} catch (std::exception const& e) { mdplay_report_exception(e); } catch (...) {}
			}
			mdp_ui_host_initialized();
			auto resume = [] {
				g_art.shim_initialized = true;
                mdp_ui_event(MDP_EV_READY, 0);
				try { art_finish_init(); } catch (std::exception const& e) { mdplay_report_exception(e); } catch (...) {}
			};
			try { fb2k::inMainThread(resume); } catch (...) { resume(); }
		}
		void on_quit() override {
            mdp_host_http_cancel(nullptr);
            mdp_host_pl_field_end();
			// The menu's manager is released on this thread too, when the UI shut down first or not
			// at all; the earlier release leaves nothing here. Nothing may unwind out of a callback.
			try { mdp_host_art_cancel_all(); } catch (...) {}
			try { ctx_release(); } catch (...) {}
			g_watches.reset();
		}
	};
	static initquit_factory_t<mdplay_initquit> g_initquit;
}

void mdp_host_watch_playlists(void) { MDP_TRY
	if (!g_watches) g_watches = std::make_unique<playlist_watches>();
MDP_CATCH_VOID
}
