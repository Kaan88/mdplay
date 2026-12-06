// Compile the production host translation unit with a synthetic extractor inside a portable
// foobar2000. The SDK drives its real worker threads, timers and main-thread callbacks.
#include "stdafx.h"
#include "timing.h"
#include <SDK/album_art_helpers.h>
#include <atomic>
#include <set>
#include <string_view>

namespace {
constexpr std::string_view scheme = "mdplay-art-test:";
constexpr std::string_view stream_scheme = "fixture-stream://";
constexpr const char* cache_uri = "fixture-stream://cached-picture";
constexpr std::string_view owned_uri = "fixture-owned://picture";
constexpr std::string_view late_uri = "fixture-late://picture";
constexpr std::string_view overlap_uri = "fixture-overlap://picture";
constexpr const char* overlap_prime = "fixture-overlap://prime";
std::atomic<unsigned> owned_opens{}, late_opens{}, filesystem_opens{};
bool pending_before_init = false;
constexpr std::string_view radio_uri = "http://radio.invalid/live";
constexpr std::string_view unowned_uri = "fixture-unowned://track";
std::atomic<unsigned> radio_claim_checks{}, radio_opens{}, unowned_claim_checks{};
std::set<int32_t> stream_pane_jobs; // main thread only
bool stream_pane_received = false;
std::set<int32_t> owned_pane_jobs;
bool owned_pane_received = false;
std::atomic<unsigned> slow_calls{}, abort_calls{}, lost_calls{}, miss_calls{}, absent_calls{}, cache_calls{};
std::atomic<unsigned> gated_calls{}, cancel_calls{}, cancelled{}, grouped_calls{}, long_aborts{}, live_timers{};
std::atomic<bool> slow_done{}, fast_during_slow{}, fast_during_gates{};
pfc::event gate_a, gate_b;
thread_local bool lose_reply = false, delay_reply = false, fast_reply = false;
pfc::event fast_taken;
void observe_fast();
std::shared_ptr<abort_callback_impl> quit_abort;
std::unique_ptr<abort_callback_impl> shutdown_signal;
std::atomic<bool> use_test_shutdown{}, saw_shutdown{};
unsigned long_watchdog_fires = 0;
bool short_watchdog = false;
struct fixture_commands : standard_commands {
	static void main_exit() {
		if (quit_abort) {
			mdplay_timing("art fixture abort-before-host-exit %s", quit_abort->is_aborting() ? "PASS" : "FAIL");
			quit_abort.reset();
		}
		standard_commands::main_exit();
	}
};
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

// This source owns a remote filesystem as well as a separate cover extractor.
// File and directory I/O must never be involved in its cover lookup.
class fixture_remote_fs : public filesystem {
public:
	bool is_our_path(const char* path) override { return path == owned_uri || path == overlap_uri; }
	bool is_remote(const char*) override { return true; }
	bool get_canonical_path(const char* path, pfc::string_base& out) override {
		if (!is_our_path(path)) return false;
		out = path;
		return true;
	}
	bool get_display_path(const char* path, pfc::string_base& out) override { return get_canonical_path(path, out); }
	void open(file::ptr&, const char*, t_open_mode, abort_callback&) override { ++filesystem_opens; throw exception_io_denied(); }
	void remove(const char*, abort_callback&) override { throw exception_io_denied(); }
	void move(const char*, const char*, abort_callback&) override { throw exception_io_denied(); }
	void create_directory(const char*, abort_callback&) override { throw exception_io_denied(); }
	void list_directory(const char*, directory_callback&, abort_callback&) override { throw exception_io_denied(); }
	void get_stats(const char*, t_filestats&, bool&, abort_callback&) override { throw exception_io_not_found(); }
	bool supports_content_types() override { return false; }
};
service_factory_single_t<fixture_remote_fs> remote_fs_factory;
class fixture_local_fs : public fixture_remote_fs {
public:
	bool is_our_path(const char* path) override { return std::string_view(path).starts_with("fixture-overlap://"); }
	bool is_remote(const char*) override { return false; }
};
service_factory_single_t<fixture_local_fs> local_fs_factory;

class fixture_extractor : public album_art_extractor_v2 {
public:
	GUID get_guid() override { return pfc::guid_null; }
	bool is_our_path(const char* path, const char*) override {
		if (path == owned_uri || path == overlap_uri) return true;
		if (path == late_uri) return !core_api::is_initializing();
		if (std::string_view(path) == "fixture-stream://broken-claim") throw exception_io_data();
		if (path == radio_uri) ++radio_claim_checks;
		if (path == unowned_uri) ++unowned_claim_checks;
		return std::string_view(path).starts_with(stream_scheme);
	}
	album_art_extractor_instance_ptr open(file_ptr, const char* path, abort_callback&) override {
		if (path == overlap_uri) return new service_impl_t<fixture_picture>();
		if (path == owned_uri || path == late_uri) {
			if (path == owned_uri) ++owned_opens; else ++late_opens;
			return new service_impl_t<fixture_picture>();
		}
		if (path == radio_uri) { ++radio_opens; throw exception_io_data(); }
		if (std::string_view(path) != cache_uri) {
			++streaming_calls;
			streaming_gate.wait_for(90);
			return new service_impl_t<fixture_picture>();
		}
		++cache_calls;
		return new service_impl_t<fixture_picture>();
	}
};
service_factory_single_t<fixture_extractor> extractor_factory;

struct fixture_manager {
	static fixture_manager* get() { static fixture_manager instance; return &instance; }
	album_art_extractor_instance_v2::ptr open(metadb_handle_list_cref items, const pfc::list_base_const_t<GUID>& ids,
			abort_callback& abort) {
		std::string_view path = items[0]->get_path();
		if (path == overlap_uri) throw exception_io_data();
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
		if (path == radio_uri) { ++radio_opens; throw exception_io_data(); }
		if (path.starts_with(stream_scheme)) throw exception_io_data();
		if (path.ends_with("cover-alpha.png")) return new service_impl_t<fixture_picture>();
		if (!path.starts_with(scheme)) return album_art_manager_v2::get()->open(items, ids, abort);
		auto name = path.substr(scheme.size());
		if (name == "slow") { ++slow_calls; abort.sleep(5); fast_taken.wait_for(12); slow_done = true; }
		if (name == "fast") { fast_reply = true; fast_during_slow = !slow_done.load(); }
		if (name.starts_with("gate")) {
			++gated_calls;
			(name == "gate-b" ? gate_b : gate_a).wait_for(90);
			abort.check();
		}
		if (name == "queued-fast") fast_during_gates = !gate_a.is_set();
		if (name == "long") {
			try { abort.sleep(61); } catch (exception_aborted const&) { ++long_aborts; throw; }
		}
		if (name.starts_with("cancel")) {
			++cancel_calls;
			try { abort.sleep(60); } catch (exception_aborted const&) { ++cancelled; throw; }
		}
		if (name == "shutdown") {
			fb2k::inMainThread([] { shutdown_signal->abort(); });
			try { abort.sleep(45); } catch (exception_aborted const&) { saw_shutdown = true; throw; }
		}
		if (name == "quit") {
			fb2k::inMainThread([] { mdplay_timing("art fixture finished"); });
			try { abort.sleep(45); } catch (exception_aborted const&) {
				mdplay_timing("art fixture shutdown-worker-released PASS");
				throw;
			}
		}
		if (name == "abort" && ++abort_calls == 1) throw exception_aborted();
		if (name == "error") throw exception_io_data();
		if (name == "invalid-instance") return {};
		if (name == "broken") return new service_impl_t<fixture_picture>(true);
		if (name == "stale") delay_reply = true;
		if (name == "replacement") replacement_gate.wait_for(8);
		if (name == "lost" && ++lost_calls == 1) lose_reply = true;
		if (name == "late-loss") { abort.sleep(12); lose_reply = true; }
		if (name == "early-missing" && ++miss_calls == 1) throw exception_album_art_not_found();
		if (name == "absent") { ++absent_calls; throw exception_album_art_not_found(); }
		if (name == "guard-miss") throw exception_album_art_not_found();
		return new service_impl_t<fixture_picture>();
	}
};
}

namespace fb2k {
abort_callback& fixture_main_aborter() {
	return use_test_shutdown.load() ? *shutdown_signal : mainAborter();
}
template<typename F> void fixture_delivery(F fn) {
	if (lose_reply) { lose_reply = false; return; }
	if (fast_reply) {
		fast_reply = false;
		inMainThread([fn = std::move(fn)] { fn(); observe_fast(); });
		return;
	}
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
	const bool watching_long = short_watchdog && interval == 60.0;
	return registerTimer(watching_long ? 8.0 : interval, [callback, interval, watching_long, lifetime = std::make_shared<registration>()] {
		++timer_fires;
		if (watching_long) ++long_watchdog_fires;
		firing_interval = interval;
		try { callback(); } catch (...) { escaped_timer = true; }
		firing_interval = 0;
	});
}
}

#define standard_commands fixture_commands
#define mainAborter fixture_main_aborter
#define registerTimer fixture_timer
#define abort_callback_impl fixture_abort
#define mdp_host_art_take fixture_take
#define mdp_host_art_request_track fixture_request_track
#define mdp_host_art_take_kind fixture_take_kind
#define album_art_manager_v2 fixture_manager
#define inMainThread fixture_delivery
#include "art_testbed_host.inc"
#undef inMainThread
#undef album_art_manager_v2
#undef mdp_host_art_take
#undef mdp_host_art_request_track
#undef mdp_host_art_take_kind
#undef registerTimer
#undef mainAborter
#undef standard_commands
#undef abort_callback_impl

extern "C" int32_t mdp_host_art_take(int32_t id, uint8_t* rgba, int32_t cap, int32_t* w, int32_t* h) {
	auto result = fixture_take(id, rgba, cap, w, h);
	if (result == 1 && grouped_probe()) ++column_covers;
	return result;
}

extern "C" int32_t mdp_host_art_request_track(int32_t which, int32_t size) {
	auto id = fixture_request_track(which, size);
	auto item = art_track(which);
	if (which == MDP_ART_FOCUS && id > 0 && item.is_valid() && std::string_view(item->get_path()) == cache_uri)
		stream_pane_jobs.insert(id);
	if (which == MDP_ART_FOCUS && id > 0 && item.is_valid() && item->get_path() == owned_uri)
		owned_pane_jobs.insert(id);
	return id;
}
extern "C" int32_t mdp_host_art_take_kind(int32_t id, uint8_t* rgba, int32_t cap, int32_t* w, int32_t* h, int32_t* kind) {
	auto result = fixture_take_kind(id, rgba, cap, w, h, kind);
	if (result != -2 && stream_pane_jobs.erase(id) && result == 1 && *w > 0 && *h > 0) stream_pane_received = true;
	if (result != -2 && owned_pane_jobs.erase(id) && result == 1 && *w > 0 && *h > 0) owned_pane_received = true;
	return result;
}

namespace {
std::map<std::string, int32_t> ids;
void ask(const char* name) {
	auto path = std::string(scheme) + name;
	if (std::string_view(name) == "radio") path = radio_uri;
	if (std::string_view(name) == "unowned") path = unowned_uri;
	if (std::string_view(name) == "remote-owned") path = owned_uri;
	if (std::string_view(name) == "late-provider") path = late_uri;
	if (std::string_view(name) == "overlap") path = overlap_uri;
	if (std::string_view(name) == "cache") path = cache_uri;
	if (std::string_view(name) == "broken-claim") path = "fixture-stream://broken-claim";
	if (std::string_view(name).starts_with("stream-")) path = std::string(stream_scheme) + name;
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
void observe_fast() {
	fast_before_slow = take("fast") == 1 && take("slow") == -2;
	fast_taken.set_state(true);
}
void check(const char* label, bool ok) { mdplay_timing("art fixture %s %s", label, ok ? "PASS" : "FAIL"); }
void check_remote_mp3(const char* label, const char* path) {
	auto item = metadb::get()->handle_create(path, 0);
	auto actual = item->get_path();
	filesystem::ptr fs;
	const bool remote = filesystem::g_get_interface(fs, actual) && fs->is_remote(actual);
	album_art_extractor::ptr claimant;
	const bool claimed = album_art_extractor::g_get_interface(claimant, actual);
	mdplay_timing("art fixture SDK probe %s remote=%d claimed=%d extractor=%s", actual, remote, claimed,
		claimed ? pfc::print_guid(claimant->get_guid()).c_str() : "none");
	// Even on the reverted host, a refused timer prevents dispatch from opening the URL.
	refuse_timers = true;
	ids[label] = art_enqueue(item, 16);
	refuse_timers = false;
	const int result = take(label);
	if (result == -2) mdp_host_art_cancel_all(); // Drop a regressed, still-queued URL before the main thread yields.
	mdplay_timing("art fixture %s immediate result %d", label, result);
	check(label, remote && ids.at(label) > 0 && result == 0);
}
void run_probe() {
	check_remote_mp3("http-mp3-no-art", "http://radio.invalid/stream.mp3");
	check_remote_mp3("https-mp3-no-art", "https://radio.invalid/stream.mp3");
	for (auto name : {"slow", "lost", "broken", "invalid-instance", "error", "absent", "early-missing", "abort", "cache", "fast"}) ask(name);
	ask("remote-owned");
	// Seed the SDK protocol cache with its local claimant, just as a previous
	// unrelated lookup can do. The second path also has a registered remote owner.
	filesystem::ptr fs;
	const bool local_first = filesystem::g_get_interface(fs, overlap_prime)
		&& filesystem::g_get_interface(fs, overlap_uri.data()) && !fs->is_remote(overlap_uri.data());
	ask("overlap");
	ask("radio");
	check("remote-none-without-worker", ids.at("radio") > 0 && take("radio") == 0
		&& !g_art.requests.contains(ids.at("radio")) && radio_claim_checks == 0 && radio_opens == 0);
	ask("unowned");
	check("unclaimed-private-no-art", ids.at("unowned") > 0 && take("unowned") == 0
		&& !g_art.requests.contains(ids.at("unowned")) && unowned_claim_checks > 0);
	ask("broken-claim");
	check("claim-error-retryable", take("broken-claim") == -4);
	fb2k::callLater(14, [local_first] {
		check("remote-owner-beats-cached-local-owner", local_first && take("overlap") == 1);
		check("remote-filesystem-extractor-cover", filesystem::g_is_recognized_and_remote(owned_uri.data())
			&& take("remote-owned") == 1 && owned_opens == 1 && filesystem_opens == 0);
		check("pre-init-request-recovers-after-init", pending_before_init && take("late-provider") == 1 && late_opens == 1);
		check("five-second-cover-installed-once", take("slow") == 1 && slow_calls == 1);
		check("fast-cover-before-slow-reply", fast_before_slow && fast_during_slow);
		check("real-not-found-bounded", take("absent") == 0 && absent_calls == 2);
		check("startup-missing-recovers", take("early-missing") == 1 && miss_calls == 2);
		check("abort-forgotten", take("abort") == -4 && abort_calls == 1);
		check("errors-unknown", take("error") == -4 && take("invalid-instance") == -4 && take("broken") == -4);
		check("opaque-cache-extractor", take("cache") == 1 && cache_calls == 1);
		check("detached-id-still-running", take("lost") == -2);
		inject_retry = true;
		ask("guard-miss");
		fb2k::callLater(4, [] {
			ask("abort");
			for (auto name : {"queued-fast", "gate-c", "gate-b", "gate-a"}) ask(name);
		});
		// The newest waiting gates run first. All three ignore the handoff.
	});
	fb2k::callLater(30, [] {
		check("refused-lease-stays-queued", gated_calls == 3 && take("queued-fast") == -2);
		gate_b.set_state(true);
	});
	fb2k::callLater(38, [] {
		check("reply-restarts-queued-cover", take("queued-fast") == 1 && fast_during_gates);
		gate_a.set_state(true);
	});
	fb2k::callLater(48, [] {
		check("all-detached-covers-installed", take("gate-a") == 1 && take("gate-b") == 1 && take("gate-c") == 1);
		check("next-load-recovers-after-abort", take("abort") == 1 && abort_calls == 2);
		refuse_timers = true;
		ask("no-timer");
		refuse_timers = false;
		check("refused-timer-forgotten", take("no-timer") == -4);
		short_watchdog = true;
		ask("long");
		short_watchdog = false;
		ask("after-long");
		inject_handoff = true;
	});
	fb2k::callLater(95, [] {
		check("timer-contains-exceptions", threw_handoff && threw_retry && !escaped_timer);
		check("lost-reply-expires-unknown", take("lost") == -4 && lost_calls == 1);
		ask("lost");
		check("one-watchdog-while-worker-blocked", long_watchdog_fires == 1);
		check("45-second-open-still-pending", take("long") == -2 && long_aborts == 0);
	});
	fb2k::callLater(99, [] {
		short_watchdog = true;
		ask("late-loss");
		short_watchdog = false;
	});
	fb2k::callLater(120, [] {
		check("lost-after-watchdog-detected-on-read", mdp_host_art_has_abandoned() && take("late-loss") == -4
			&& !mdp_host_art_has_abandoned());
		check("61-second-cover-installed", take("long") == 1 && long_aborts == 0);
		for (auto name : {"stream-a", "local", "stream-b", "stream-c"}) ask(name);
	});
	fb2k::callLater(133, [] {
		check("local-cover-with-streams-blocked", take("local") == 1 && streaming_calls == 2);
		streaming_gate.set_state(true);
	});
	fb2k::callLater(140, [] {
		check("all-stream-covers-installed", take("stream-a") == 1 && take("stream-b") == 1 && take("stream-c") == 1);
		ask("stale");
		ask("cancel-detached");
		ask("cancel-current");
	});
	fb2k::callLater(154, [] {
		check("later-load-recovers-lost-cover", take("lost") == 1 && lost_calls == 2);
		mdp_host_art_cancel_all();
		// Exercise ID reuse with a successful old answer already in transit.
		g_art.last_id = ids.at("stale") - 1;
		ask("replacement");
		if (delayed_reply) std::exchange(delayed_reply, {})();
		check("stale-token-preserves-new-request", take("replacement") == -2);
		replacement_gate.set_state(true);
	});
	fb2k::callLater(161, [] {
		check("cancel-aborts-detached-and-current", cancelled == 2 && cancel_calls == 2 && long_aborts == 0);
		check("cancelled-replies-stay-forgotten", take("cancel-detached") == -1 && take("cancel-current") == -1 && take("replacement") == 1);
		shutdown_signal = std::make_unique<abort_callback_impl>();
		use_test_shutdown = true;
		ask("shutdown");
		fb2k::callLater(8, [] {
			const auto result = take("shutdown");
			check("sdk-shutdown-before-wait", result == -4 && saw_shutdown);
			use_test_shutdown = false;
			if (result == -4) shutdown_signal.reset();
			fb2k::callLater(5, [before = timer_fires] {
				check("no-art-timers-at-rest", before == timer_fires && live_timers == 0);
				mdplay_timing("art fixture finished");
			});
		});
	});
}

// Request art at a real core startup stage. No second ask or view change in the fixture.
void probe_before_ui_init() {
	char flag[2]{};
	if (GetEnvironmentVariableA("MDPLAY_TEST_OFFSCREEN", flag, sizeof flag) != 1 || flag[0] != '1' || grouped_probe()) return;
	ask("late-provider");
	pending_before_init = core_api::is_initializing() && take("late-provider") == -2;
}
FB2K_ON_INIT_STAGE(probe_before_ui_init, init_stages::before_ui_init);

class art_probe : public initquit {
public:
	void on_init() override {
		char flag[2]{};
		if (GetEnvironmentVariableA("MDPLAY_TEST_OFFSCREEN", flag, sizeof flag) != 1 || flag[0] != '1') return;
		if (grouped_probe()) {
			fb2k::callLater(38, [] {
				mdplay_timing("art fixture grouped-startup-after-abort %s (%u opens, %u slow column covers)",
					grouped_calls >= 3 && column_covers >= 2 ? "PASS" : "FAIL", grouped_calls.load(), column_covers);
				fb2k::callLater(3, [before = grouped_errors.load()] {
					check("persistent-error-at-rest", before > 0 && grouped_errors == before && live_timers == 0);
					// Exercise the real playback clock even on a CI machine without an audio device.
					output_manager_v2::get()->setCoreConfigDevice(output_id_null, pfc::guid_null);
					auto pm = playlist_manager::get();
					pm->activeplaylist_execute_default_action(1);
					fb2k::callLater(24, [] {
						const auto before = grouped_errors.load();
						const auto position = playback_control::get()->playback_get_position();
						fb2k::callLater(8, [before, position] {
							const auto after = grouped_errors.load();
							const auto end = playback_control::get()->playback_get_position();
							mdplay_timing("art fixture playback %.2f to %.2f seconds, failing opens %u to %u",
								position, end, before, after);
							check("persistent-error-while-playing", before > 0 && after == before && end > position + 3);
							playback_control::get()->stop();
							auto pm = playlist_manager::get();
							auto stream = metadb::get()->handle_create(cache_uri, 0);
							metadb_handle_list items;
							items.add_item(stream);
							pm->activeplaylist_insert_items(pfc_infinite, items, pfc::bit_array_true());
							pm->activeplaylist_set_focus_by_handle(stream);
							fb2k::callLater(12, [] {
								check("claimed-stream-cover-in-art-pane", cache_calls > 0 && stream_pane_received);
								auto pm = playlist_manager::get();
								auto owned = metadb::get()->handle_create(owned_uri.data(), 0);
								metadb_handle_list items;
								items.add_item(owned);
								pm->activeplaylist_insert_items(pfc_infinite, items, pfc::bit_array_true());
								pm->activeplaylist_set_focus_by_handle(owned);
								fb2k::callLater(12, [] {
									check("remote-filesystem-cover-in-art-pane", owned_pane_received && owned_opens > 0 && filesystem_opens == 0);
									ask("quit");
									quit_abort = g_art.workers.live.back().worker.lock();
								});
							});
						});
					});
				});
			});
		} else fb2k::callLater(0.25, run_probe);
	}
};
initquit_factory_t<art_probe> art_probe_factory;
}
