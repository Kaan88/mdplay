// Compile the production host translation unit with a synthetic extractor inside a portable
// foobar2000. The SDK drives its real worker threads, timers and main-thread callbacks.
#include "stdafx.h"
#include <SDK/album_art_helpers.h>
#include <atomic>
#include <string_view>

namespace {
constexpr std::string_view scheme = "mdplay-art-test:";
constexpr const char* cache_uri = "spotify:track:mdplay-offline-fixture";
std::atomic<unsigned> slow_calls{}, abort_calls{}, lost_calls{}, miss_calls{}, absent_calls{}, cache_calls{};
std::atomic<unsigned> gated_calls{}, cancel_calls{}, cancelled{}, grouped_calls{}, long_aborts{}, live_timers{};
std::atomic<bool> slow_done{}, fast_during_slow{}, fast_during_gates{};
pfc::event gate_a, gate_b;
thread_local bool lose_reply = false, delay_reply = false;
std::function<void()> delayed_reply; // main thread only
pfc::event replacement_gate;
pfc::event streaming_gate;
std::atomic<unsigned> streaming_calls{};
std::atomic<unsigned> grouped_errors{};
bool fast_before_slow = false;
thread_local double firing_interval = 0;
bool inject_retry = false, inject_handoff = false;
bool threw_retry = false, threw_handoff = false, escaped_timer = false;

// Fail dispatch from each real SDK timer, before a worker can own the job.
struct fixture_abort : abort_callback_impl {
	fixture_abort() {
		if (firing_interval == 1.0 && std::exchange(inject_retry, false)) {
			threw_retry = true;
			throw std::bad_alloc();
		}
		if (firing_interval == 3.0 && std::exchange(inject_handoff, false)) {
			threw_handoff = true;
			throw std::bad_alloc();
		}
	}
};
unsigned column_covers = 0, timer_fires = 0;
bool refuse_timers = false;
bool grouped_probe() { return GetEnvironmentVariableA("MDPLAY_ART_GROUPED_FIXTURE", nullptr, 0) != 0; }

class fixture_picture : public album_art_extractor_instance_v2 {
public:
	explicit fixture_picture(bool broken = false) : broken(broken) {}
	album_art_data_ptr query(const GUID&, abort_callback& abort) override {
		abort.check();
		if (broken) return album_art_data_impl::g_create("bad", 3);
		file_ptr f;
		char path[4096];
		auto length = GetEnvironmentVariableA("MDPLAY_ART_FIXTURE_PNG", path, sizeof path);
		if (!length || length >= sizeof path) throw exception_io_not_found();
		filesystem::g_open_read(f, path, abort);
		return album_art_data_impl::g_create(f.get_ptr(), static_cast<size_t>(f->get_size(abort)), abort);
	}
	album_art_path_list::ptr query_paths(const GUID&, abort_callback&) override { return {}; }
private:
	bool broken;
};

class fixture_extractor : public album_art_extractor_v2 {
public:
	GUID get_guid() override { return pfc::guid_null; }
	bool is_our_path(const char* path, const char*) override { return std::string_view(path).starts_with("spotify:track:mdplay-"); }
	album_art_extractor_instance_ptr open(file_ptr, const char* path, abort_callback&) override {
		if (std::string_view(path) != cache_uri) {
			++streaming_calls;
			streaming_gate.wait_for(25);
			return new service_impl_t<fixture_picture>();
		}
		++cache_calls;
		return new service_impl_t<fixture_picture>();
	}
};
service_factory_single_t<fixture_extractor> extractor_factory;

struct fixture_filesystem : filesystem {
	static bool g_is_remote_or_unrecognized(const char* path) {
		if (std::string_view(path).starts_with("spotify:track:mdplay-")) return true;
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
			if (path.ends_with("02 - Olson.wav")) {
				++grouped_errors;
				abort.sleep(0.1);
				throw exception_io_data();
			}
			abort.sleep(5);
			return new service_impl_t<fixture_picture>();
		}
		if (path.ends_with("cover-alpha.png")) return new service_impl_t<fixture_picture>();
		if (!path.starts_with(scheme)) return album_art_manager_v2::get()->open(items, ids, abort);
		auto name = path.substr(scheme.size());
		if (name == "slow") { ++slow_calls; abort.sleep(5); slow_done = true; }
		if (name == "fast") fast_during_slow = !slow_done.load();
		if (name.starts_with("gate")) {
			++gated_calls;
			(name == "gate-b" ? gate_b : gate_a).wait_for(20);
			abort.check();
		}
		if (name == "queued-fast") fast_during_gates = !gate_a.is_set();
		if (name == "long") {
			try { abort.sleep(61); } catch (exception_aborted const&) { ++long_aborts; throw; }
		}
		if (name.starts_with("cancel")) {
			++cancel_calls;
			try { abort.sleep(12); } catch (exception_aborted const&) { ++cancelled; throw; }
		}
		if (name == "abort" && ++abort_calls == 1) throw exception_aborted();
		if (name == "error") throw exception_io_data();
		if (name == "invalid-instance") return {};
		if (name == "broken") return new service_impl_t<fixture_picture>(true);
		if (name == "stale") delay_reply = true;
		if (name == "replacement") replacement_gate.wait_for(8);
		if (name == "lost" && ++lost_calls == 1) lose_reply = true;
		if (name == "early-missing" && ++miss_calls == 1) throw exception_album_art_not_found();
		if (name == "absent") { ++absent_calls; throw exception_album_art_not_found(); }
		if (name == "guard-miss") throw exception_album_art_not_found();
		return new service_impl_t<fixture_picture>();
	}
};
}

namespace fb2k {
template<typename F> void fixture_delivery(F fn) {
	if (lose_reply) { lose_reply = false; return; }
	if (delay_reply) {
		delay_reply = false;
		inMainThread([fn = std::move(fn)] { delayed_reply = fn; });
	} else inMainThread(std::move(fn));
}
template<typename F> objRef fixture_timer(double interval, F callback) {
	if (refuse_timers) return {};
	struct registration {
		registration() { ++live_timers; }
		~registration() { --live_timers; }
	};
	return registerTimer(interval, [callback, interval, lifetime = std::make_shared<registration>()] {
		++timer_fires;
		firing_interval = interval;
		try { callback(); } catch (...) { escaped_timer = true; }
		firing_interval = 0;
	});
}
}

#define registerTimer fixture_timer
#define abort_callback_impl fixture_abort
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
#undef abort_callback_impl

extern "C" int32_t mdp_host_art_take(int32_t id, uint8_t* rgba, int32_t cap, int32_t* w, int32_t* h) {
	auto result = fixture_take(id, rgba, cap, w, h);
	if (result == 1 && grouped_probe()) ++column_covers;
	return result;
}

namespace {
std::map<std::string, int32_t> ids;
void ask(const char* name) {
	auto path = std::string(scheme) + name;
	if (std::string_view(name) == "cache") path = cache_uri;
	if (std::string_view(name).starts_with("stream-")) path = std::string("spotify:track:mdplay-") + name;
	if (std::string_view(name) == "local") {
		char local[4096]{};
		GetEnvironmentVariableA("MDPLAY_ART_FIXTURE_PNG", local, sizeof local);
		path = local;
	}
	auto handle = metadb::get()->handle_create(path.c_str(), 0);
	ids[name] = art_enqueue(handle, 16);
}
int take(const char* name) {
	uint8_t pixels[16 * 16 * 4];
	int32_t w = 0, h = 0;
	return mdp_host_art_take(ids.at(name), pixels, sizeof pixels, &w, &h);
}
void check(const char* label, bool ok) { mdplay_timing("art fixture %s %s", label, ok ? "PASS" : "FAIL"); }
void run_probe() {
	for (auto name : {"slow", "lost", "broken", "invalid-instance", "error", "absent", "early-missing", "abort", "cache", "fast"}) ask(name);
	fb2k::callLater(4, [] { fast_before_slow = take("fast") == 1 && take("slow") == -2; });
	fb2k::callLater(9, [] {
		check("five-second-cover-installed-once", take("slow") == 1 && slow_calls == 1);
		check("fast-cover-before-slow-reply", fast_before_slow && fast_during_slow);
		check("real-not-found-bounded", take("absent") == 0 && absent_calls == 2);
		check("startup-missing-recovers", take("early-missing") == 1 && miss_calls == 2);
		check("abort-forgotten", take("abort") == -1 && abort_calls == 1);
		check("errors-unknown", take("error") == -1 && take("invalid-instance") == -1 && take("broken") == -1);
		check("opaque-cache-extractor", take("cache") == 1 && cache_calls == 1);
		check("detached-id-still-running", take("lost") == -2);
		ask("abort");
		for (auto name : {"queued-fast", "gate-c", "gate-b", "gate-a"}) ask(name);
		// The newest waiting gates run first. All three ignore the handoff.
	});
	fb2k::callLater(20, [] {
		check("refused-lease-stays-queued", gated_calls == 3 && take("queued-fast") == -2);
		gate_b.set_state(true);
	});
	fb2k::callLater(22, [] {
		check("reply-restarts-queued-cover", take("queued-fast") == 1 && fast_during_gates);
		gate_a.set_state(true);
		inject_retry = true;
		ask("guard-miss");
	});
	fb2k::callLater(24, [] {
		check("all-detached-covers-installed", take("gate-a") == 1 && take("gate-b") == 1 && take("gate-c") == 1);
		check("next-load-recovers-after-abort", take("abort") == 1 && abort_calls == 2);
		refuse_timers = true;
		ask("no-timer");
		refuse_timers = false;
		check("refused-timer-forgotten", take("no-timer") == -1);
		ask("long");
		ask("after-long");
		inject_handoff = true;
	});
	fb2k::callLater(69, [] {
		check("timer-contains-exceptions", threw_handoff && threw_retry && !escaped_timer);
		check("lost-reply-expires-unknown", take("lost") == -1 && lost_calls == 1);
		ask("lost");
		check("45-second-open-still-pending", take("long") == -2 && long_aborts == 0);
	});
	fb2k::callLater(86, [] {
		check("61-second-cover-installed", take("long") == 1 && long_aborts == 0);
		for (auto name : {"stream-a", "local", "stream-b", "stream-c"}) ask(name);
	});
	fb2k::callLater(96, [] {
		check("local-cover-with-streams-blocked", take("local") == 1 && streaming_calls == 2);
		streaming_gate.set_state(true);
	});
	fb2k::callLater(98, [] {
		check("all-stream-covers-installed", take("stream-a") == 1 && take("stream-b") == 1 && take("stream-c") == 1);
		ask("stale");
		ask("cancel-detached");
		ask("cancel-current");
	});
	fb2k::callLater(106, [] {
		check("later-load-recovers-lost-cover", take("lost") == 1 && lost_calls == 2);
		mdp_host_art_cancel_all();
		// Exercise ID reuse with a successful old answer already in transit.
		g_art.last_id = ids.at("stale") - 1;
		ask("replacement");
		if (delayed_reply) std::exchange(delayed_reply, {})();
		check("stale-token-preserves-new-request", take("replacement") == -2);
		replacement_gate.set_state(true);
	});
	fb2k::callLater(108, [] {
		check("cancel-aborts-detached-and-current", cancelled == 2 && cancel_calls == 2 && long_aborts == 0);
		check("cancelled-replies-stay-forgotten", take("cancel-detached") == -1 && take("cancel-current") == -1 && take("replacement") == 1);
		auto before = timer_fires;
		fb2k::callLater(4, [before] {
			check("no-art-timers-at-rest", before == timer_fires && live_timers == 0);
			mdplay_timing("art fixture finished");
		});
	});
}

class art_probe : public initquit {
public:
	void on_init() override {
		char flag[2]{};
		if (GetEnvironmentVariableA("MDPLAY_TEST_OFFSCREEN", flag, sizeof flag) != 1 || flag[0] != '1') return;
		if (grouped_probe()) {
			fb2k::callLater(22, [] {
				mdplay_timing("art fixture grouped-startup-after-abort %s (%u opens, %u slow column covers)",
					grouped_calls >= 3 && column_covers >= 2 ? "PASS" : "FAIL", grouped_calls.load(), column_covers);
				fb2k::callLater(3, [before = grouped_errors.load()] {
					check("persistent-error-at-rest", before > 0 && grouped_errors == before && live_timers == 0);
					mdplay_timing("art fixture finished");
				});
			});
		} else fb2k::callLater(0.25, run_probe);
	}
};
initquit_factory_t<art_probe> art_probe_factory;
}
