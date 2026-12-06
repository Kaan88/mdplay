// Test-only translation unit. The production shim, real timers, splitTask and main-thread
// callbacks run inside the portable host. Only extraction and one lost delivery are simulated.
#include "stdafx.h"
#include <SDK/album_art_helpers.h>
#include <atomic>
#include "mdplay_abi.h"
#include <string_view>

namespace {
constexpr std::string_view scheme = "mdplay-art-test:";
constexpr const char* cache_uri = "mdplay-cache:track:test-cover";
std::atomic<unsigned> slow_calls{}, abort_calls{}, lost_calls{}, miss_calls{}, absent_calls{}, cache_calls{};
std::atomic<bool> late_returned{}, passed_blocker{}, saw_abort{};
thread_local bool lose_reply = false, late_reply = false;
pfc::event sentinel_started, late_delivered;
std::atomic<unsigned> sentinel_calls{}, grouped_calls{};
unsigned column_covers = 0, timer_fires = 0;
bool refuse_timers = false; // fixture and timer registration both run on the main thread
bool grouped_probe() { return GetEnvironmentVariableA("MDPLAY_ART_GROUPED_FIXTURE", nullptr, 0) != 0; }

class fixture_picture : public album_art_extractor_instance_v2 {
public:
	album_art_data_ptr query(const GUID&, abort_callback& abort) override {
		abort.check();
		file_ptr f;
		char path[4096];
		auto length = GetEnvironmentVariableA("MDPLAY_ART_FIXTURE_PNG", path, sizeof path);
		if (!length || length >= sizeof path) throw exception_io_not_found();
		filesystem::g_open_read(f, path, abort);
		return album_art_data_impl::g_create(f.get_ptr(), static_cast<size_t>(f->get_size(abort)), abort);
	}
	album_art_path_list::ptr query_paths(const GUID&, abort_callback&) override { return {}; }
};

class fixture_extractor : public album_art_extractor_v2 {
public:
	GUID get_guid() override { return pfc::guid_null; }
	bool is_our_path(const char* path, const char*) override { return std::string_view(path) == cache_uri; }
	album_art_extractor_instance_ptr open(file_ptr, const char*, abort_callback&) override {
		++cache_calls;
		return new service_impl_t<fixture_picture>();
	}
};
service_factory_single_t<fixture_extractor> extractor_factory;

struct fixture_filesystem : filesystem {
	static bool g_is_remote_or_unrecognized(const char* path) {
		return !std::string_view(path).starts_with(scheme) && filesystem::g_is_remote_or_unrecognized(path);
	}
};
struct fixture_manager {
	static fixture_manager* get() { static fixture_manager instance; return &instance; }
	album_art_extractor_instance_v2::ptr open(metadb_handle_list_cref items, const pfc::list_base_const_t<GUID>& ids,
			abort_callback& abort) {
		std::string_view path = items[0]->get_path();
		if (grouped_probe() && path.find("mdplay-art-albums") != path.npos) {
			if (++grouped_calls == 1) throw exception_aborted();
			return new service_impl_t<fixture_picture>();
		}
		if (!path.starts_with(scheme)) return album_art_manager_v2::get()->open(items, ids, abort);
		auto name = path.substr(scheme.size());
		if (name == "slow" && ++slow_calls == 1) {
			sentinel_started.wait_for(10); // Ignore abort until a different generation owns the slot.
			late_reply = true;
			saw_abort = abort.is_aborting();
			late_returned = true;
			throw exception_album_art_not_found();
		}
		if (name == "sentinel") {
			++sentinel_calls;
			sentinel_started.set_state(true);
			late_delivered.wait_for(1.5);
		}
		if (name == "healthy") passed_blocker = !late_returned.load();
		if (name == "abort" && ++abort_calls == 1) throw exception_aborted();
		if (name == "lost" && ++lost_calls == 1) lose_reply = true;
		if (name == "early-missing" && ++miss_calls == 1) throw exception_album_art_not_found();
		if (name == "absent") { ++absent_calls; throw exception_album_art_not_found(); }
		return new service_impl_t<fixture_picture>();
	}
};
}

namespace fb2k {
template<typename F> void fixture_delivery(F fn) {
	if (lose_reply) { lose_reply = false; return; }
	if (late_reply) {
		late_reply = false;
		inMainThread([fn = std::move(fn)] { fn(); late_delivered.set_state(true); });
	} else inMainThread(std::move(fn));
}
}

namespace fb2k {
template<typename F> objRef fixture_timer(double interval, F callback) {
	if (refuse_timers) return {};
	return registerTimer(interval, [callback] { ++timer_fires; callback(); });
}
}
#define registerTimer fixture_timer
#define mdp_host_art_take fixture_take
#define filesystem fixture_filesystem
#define album_art_manager_v2 fixture_manager
#define inMainThread fixture_delivery
#include "art_testbed_host.inc"
#undef inMainThread
#undef album_art_manager_v2
#undef filesystem
#undef mdp_host_art_take
#undef registerTimer

extern "C" int32_t mdp_host_art_take(int32_t id, uint8_t* rgba, int32_t cap, int32_t* w, int32_t* h) {
	auto result = fixture_take(id, rgba, cap, w, h);
	if (result == 1 && grouped_probe()) ++column_covers;
	return result;
}

namespace {
class art_probe : public initquit {
public:
	void on_init() override {
		char flag[2]{};
		if (GetEnvironmentVariableA("MDPLAY_TEST_OFFSCREEN", flag, sizeof flag) != 1 || flag[0] != '1') return;
		if (grouped_probe()) {
			fb2k::callLater(8, [] {
				mdplay_timing("art fixture grouped-startup-after-abort %s (%u opens, %u column covers)",
					grouped_calls >= 3 && column_covers >= 2 ? "PASS" : "FAIL", grouped_calls.load(), column_covers);
				mdplay_timing("art fixture finished");
			});
			return;
		}
		fb2k::callLater(0.25, [] {
			std::vector<int32_t> ids;
			for (const char* uri : {"mdplay-art-test:slow", "mdplay-art-test:lost", "mdplay-art-test:absent",
					"mdplay-art-test:early-missing", "mdplay-art-test:abort", cache_uri, "mdplay-art-test:healthy"}) {
				auto handle = metadb::get()->handle_create(uri, 0);
				ids.push_back(art_enqueue(handle, 16));
			}
			auto sentinel = std::make_shared<int32_t>(0);
			fb2k::callLater(8, [sentinel] {
				*sentinel = art_enqueue(metadb::get()->handle_create("mdplay-art-test:sentinel", 0), 16);
			});
			fb2k::callLater(13, [ids, sentinel] {
				uint8_t pixels[16 * 16 * 4];
				auto result = [&](size_t n) {
					int32_t w = 0, h = 0;
					return mdp_host_art_take(ids[n], pixels, sizeof pixels, &w, &h);
				};
				auto check = [](const char* label, bool ok) {
					mdplay_timing("art fixture %s %s", label, ok ? "PASS" : "FAIL");
				};
				check("next-cover-before-blocker-exits", result(6) == 1 && passed_blocker);
				check("deadline-signals-abort", saw_abort);
				check("retry-and-ignore-late-reply", result(0) == 1 && slow_calls == 2);
				check("lost-main-thread-reply", result(1) == 1 && lost_calls == 2);
				check("bounded-missing", result(2) == 0 && absent_calls == 2);
				check("startup-missing-recovers", result(3) == 1 && miss_calls == 2);
				check("unexpected-abort-recovers", result(4) == 1 && abort_calls == 2);
				check("opaque-cache-extractor", result(5) == 1 && cache_calls == 1);
				int32_t w = 0, h = 0;
				check("late-reply-preserves-next-job",
					mdp_host_art_take(*sentinel, pixels, sizeof pixels, &w, &h) == 1 && sentinel_calls == 1);
				refuse_timers = true;
				auto refused = art_enqueue(metadb::get()->handle_create("mdplay-art-test:refused-timer", 0), 16);
				refuse_timers = false;
				check("refused-timer-can-be-asked-again",
					mdp_host_art_take(refused, pixels, sizeof pixels, &w, &h) == -1);
				fb2k::callLater(4, [before = timer_fires, check] {
					check("no-art-timers-at-rest", timer_fires == before);
					mdplay_timing("art fixture finished");
				});
			});
		});
	}
};
initquit_factory_t<art_probe> art_probe_factory;
}
