// The test script extracts the actual read_tap function from vis.cpp into the included file.
// These small stand-ins supply its host state while retaining the real ring and seek logic.
#include <cstdint>
#include <cstdio>
#include "pure.h"
#include "mdplay_abi.h"

static int playing_identity;
struct fake_track {
    const int* get_ptr() const { return &playing_identity; }
    bool is_valid() const { return true; }
    void release() {}
};
static fake_track g_playing;
static tap_capture g_tap_ring;
static std::atomic<uint32_t> g_tap_flush{0};
static tap_clock g_tap_clock;
static tap_seek_sequence g_tap_seeks;
static tap_anchor g_tap_anchor;
static tap_drift g_tap_drift;
static vis_gain g_gain;
static uint32_t g_track = 1, g_seeks = 0, g_epoch = 1, g_tap_bad_epoch = 0;
static uint32_t g_tap_from = 0, g_tap_wait_run = 0;
static uint64_t g_tap_wait_since = 0, g_tap_probe_at = 0;
static double g_seek_to = 0, g_tap_end = -1, g_stream_end = -1;
static bool g_tap_gap = false, g_tap_has_suffix = false;
static bool g_after_seek = false, g_vis_logged = false;
static size_t g_tap_last_capacity = 0;
static constexpr double k_lead_s = 0.2;
static constexpr double k_back_s = 2.5;
static struct { bool have = false, gap = false; uint32_t rate = 0; int64_t last_end = 0; } g_rd;

static void mdplay_timing(const char*, ...) {}
struct fake_gain { double query_scale(const fake_track&) const { return 1.0; } };
static fake_gain mdplay_rg_config() { return {}; }
static void tap_discard(const tap_head& h) {
    g_tap_ring.take(h, g_tap_from, h.frames - g_tap_from);
    g_tap_from = 0;
}
static bool tap_rebuild_anchor(const tap_head&, uint64_t, double, double, double&) { return false; }
static uint64_t test_tick = 1000;
static double test_position = 0;
static int test_tap_place = 0;
static uint64_t GetTickCount64() { return test_tick; }

static int32_t g_requested = -1;
static bool g_keep_stream = false, g_vis_reader_open = false, test_paused = true;
// The window is minimized; the tap captures.
static bool test_iconic = false, test_capturing = false;
static int g_tap_place = -1;
static struct {
    bool valid = false;
    int releases = 0;
    bool is_valid() const { return valid; }
    void release() { valid = false; ++releases; }
    auto operator->() { return this; }
    bool get_absolute_time(double&) const { return false; }
    template<class T> bool get_chunk_absolute(T&, double, double) const { return false; }
} g_vis;
static struct {
    uint32_t get_sample_rate() const { return 0; }
    uint32_t get_channels() const { return 1; }
    uint32_t get_channel_config() const { return 0; }
    size_t get_sample_count() const { return 0; }
    const float* get_data() const { return nullptr; }
} g_chunk;
struct playback_control {
    static playback_control* get() { static playback_control value; return &value; }
    bool is_paused() const { return test_paused; }
    bool is_playing() const { return true; }
    double playback_get_position() const { return test_position; }
    void get_now_playing(fake_track&) const {}
};
static bool window_away() { return test_iconic; }
static void stop_capture() { test_capturing = false; }
static void start_capture() { test_capturing = true; }
static int tap_place() { return test_tap_place; }
static void open_stream() {}
struct dsp_chain_config {};
static int chain_tap_place(const dsp_chain_config&) { return test_tap_place; }
struct chain_events {
    virtual ~chain_events() = default;
    virtual void on_core_settings_change(const dsp_chain_config&) = 0;
};
#define MDP_TRY try {
#define MDP_CATCH_VOID } catch (...) {}
#define MDP_CATCH(value) } catch (...) { return value; }

#include "vis_tap_clock_drifting.inc"
#include "vis_read_tap.inc"
struct tap_chain_events : chain_events {
#include "vis_chain.inc"
};
#include "vis_starting.inc"
#include "vis_resumed.inc"
#include "vis_seek.inc"
#include "vis_prepare.inc"
#include "vis_pcm.inc"
#include "vis_close.inc"

static int failed = 0;
#define CHECK(x) do { if (!(x)) { std::printf("FAIL %d: %s\n", __LINE__, #x); ++failed; } } while (0)

static void burst_cannot_adopt_a_flush_already_seen_at_the_latest_seek() {
    g_tap_ring.start(1);
    g_tap_clock.have = true;
    g_tap_clock.epoch = 10;
    g_tap_clock.tracks = g_track;
    g_tap_clock.seeks = 0;
    g_seeks = 2;
    g_seek_to = 7.0;
    g_tap_seeks.notify(1000, 10);
    g_tap_seeks.notify(1010, 11);
    g_tap_flush.store(11);
    tap_head h;
    h.track = reinterpret_cast<uintptr_t>(g_playing.get_ptr());
    h.epoch = 11;
    h.reason = k_tap_flush;
    h.rate = 1000;
    h.channels = 1;
    float samples[100]{};
    CHECK(g_tap_ring.write(g_tap_ring.ticket(), samples, 100, h));
    float out[100]{};
    mdp_vis_pcm info{};
    CHECK(read_tap(out, 100, &info, 1090, 0.125, 7.1) < 0);
    CHECK(g_tap_clock.epoch == 10);
    h.epoch = 12;
    CHECK(g_tap_ring.write(g_tap_ring.ticket(), samples, 100, h));
    g_tap_flush.store(12);
    CHECK(read_tap(out, 100, &info, 1090, 0.125, 7.1) > 0);
    CHECK(g_tap_clock.epoch == 12);
    g_tap_ring.stop();
}

static void paused_before_dsp_to_after_releases_the_retained_stream() {
    g_requested = MDP_VIS_BEFORE_DSP;
    g_keep_stream = true;
    g_vis_reader_open = true;
    g_vis.valid = true;
    g_vis.releases = 0;
    test_paused = true;
    mdp_host_vis_close();
    CHECK(g_vis.valid && g_vis.releases == 0);
    mdp_host_vis_prepare(MDP_VIS_AFTER_DSP);
    CHECK(!g_vis.valid && g_vis.releases == 1 && !g_keep_stream);

    g_requested = MDP_VIS_BEFORE_DSP;
    g_keep_stream = true;
    g_vis_reader_open = true;
    g_vis.valid = true;
    g_vis.releases = 0;
    mdp_host_vis_prepare(MDP_VIS_AFTER_DSP);
    CHECK(g_vis.valid && g_vis.releases == 0 && !g_keep_stream);
}

static void a_pane_only_away_keeps_the_stream_and_one_gone_lets_it_go() {
    for (int32_t source : {MDP_VIS_AFTER_DSP, MDP_VIS_BEFORE_DSP}) {
        g_requested = source;
        g_keep_stream = false;
        g_vis_reader_open = true;
        g_vis.valid = true;
        g_vis.releases = 0;
        test_paused = false;
        mdp_host_vis_close(); // minimized
        CHECK(g_vis.valid && g_vis.releases == 0);
        mdp_host_vis_prepare(-1); // then its tab went behind another, with no close to follow
        CHECK(!g_vis.valid && g_vis.releases == 1);

        g_requested = source;
        g_vis_reader_open = true;
        g_vis.valid = true;
        g_vis.releases = 0;
        mdp_host_vis_prepare(-1); // a shown pane goes: its reader is closed next
        CHECK(g_vis.valid);
        mdp_host_vis_close();
        CHECK(!g_vis.valid && g_vis.releases == 1);
    }
    test_paused = true;
}

static void the_tap_captures_from_a_plays_start_unless_the_window_is_minimized() {
    g_requested = MDP_VIS_BEFORE_DSP;
    test_tap_place = 1;
    test_iconic = false;
    test_capturing = false;
    // Stopped, the levels settled and the reader closed, the window shown all along.
    mdplay_vis_starting();
    CHECK(test_capturing);
    test_paused = false;
    mdp_host_vis_close();
    CHECK(!test_capturing);
    mdplay_vis_starting();
    CHECK(test_capturing);
    // Minimized: not from a play's start, nor from a change of the DSP chain.
    test_iconic = true;
    mdp_host_vis_close();
    mdplay_vis_starting();
    CHECK(!test_capturing);
    tap_chain_events chain;
    chain.on_core_settings_change({});
    CHECK(!test_capturing);
    test_iconic = false;
    chain.on_core_settings_change({});
    CHECK(test_capturing);
    // Paused, minimized: what was captured stays. Played on by a media key: nobody reads it.
    test_paused = true;
    test_iconic = true;
    mdp_host_vis_close();
    CHECK(test_capturing);
    mdplay_vis_resumed();
    CHECK(!test_capturing);
    // Played on in a window that shows: it goes on.
    test_iconic = false;
    test_capturing = true;
    mdplay_vis_resumed();
    CHECK(test_capturing);
    test_capturing = false;
    test_tap_place = 0;
}

static void seek_snapshots_the_current_flush_generation() {
    g_tap_seeks = {};
    g_tap_flush.store(42);
    mdplay_vis_seek(7.0);
    CHECK(!g_tap_seeks.newer_than_notification(42));
    CHECK(g_tap_seeks.newer_than_notification(43));
    CHECK(g_seek_to == 7.0);
}

static void pcm_marks_an_open_reader_before_switching_source() {
    g_requested = MDP_VIS_BEFORE_DSP;
    g_keep_stream = true;
    g_vis_reader_open = false;
    g_vis.valid = true;
    g_vis.releases = 0;
    float sample = 0;
    CHECK(mdp_host_vis_pcm(&sample, 1, MDP_VIS_AFTER_DSP, nullptr) == 0);
    CHECK(g_vis_reader_open);
    mdp_host_vis_prepare(MDP_VIS_AFTER_DSP);
    CHECK(g_vis.valid && g_vis.releases == 0);
}

static void batched_output_does_not_retire_tap_pcm_on_the_playing_clock() {
    g_tap_ring.start(1);
    tap_head h;
    h.epoch = 20;
    h.rate = 1000;
    h.channels = 1;
    h.start = 13.9; // the suffix has read well beyond its published output
    float samples[100]{};
    CHECK(g_tap_ring.write(g_tap_ring.ticket(), samples, 100, h));
    CHECK(g_tap_ring.front() != nullptr);
    h.frames = 100;

    g_tap_has_suffix = true;
    g_tap_probe_at = 0;
    g_tap_drift = {};
    CHECK(!tap_clock_drifting(h, 1000, 1.0, 1.5));
    CHECK(!tap_clock_drifting(h, 1500, 1.5, 2.0));
    CHECK(!tap_clock_drifting(h, 2000, 2.0, 2.5));
    // A real, sustained change in the playing clocks still retires the run.
    CHECK(!tap_clock_drifting(h, 2500, 2.5, 3.5));
    CHECK(!tap_clock_drifting(h, 3000, 3.0, 4.0));
    CHECK(tap_clock_drifting(h, 3500, 3.5, 4.5));
    g_tap_ring.stop();
    g_tap_has_suffix = false;
}

static void pcm_drains_an_already_queued_chunk_between_writer_batches() {
    g_tap_ring.start(1);
    test_tick = 4000;
    test_position = 0.05;
    test_tap_place = 1;
    g_tap_clock = {};
    g_tap_clock.have = true;
    g_tap_clock.epoch = 21;
    g_tap_clock.tracks = g_track;
    g_tap_clock.seeks = g_seeks;
    g_tap_from = 0;
    g_stream_end = -1;
    tap_head h;
    h.track = reinterpret_cast<uintptr_t>(g_playing.get_ptr());
    h.epoch = 21;
    h.rate = 1000;
    h.channels = 1;
    float samples[100]{0.25f};
    CHECK(g_tap_ring.write(g_tap_ring.ticket(), samples, 100, h));
    float out[100]{};
    mdp_vis_pcm info{};
    CHECK(mdp_host_vis_pcm(out, 100, MDP_VIS_BEFORE_DSP, &info) == 50);
    CHECK(info.flags & MDP_VIS_TAP_LIVE);
    CHECK(info.rate == 1000 && out[0] == 0.25f);
    // With the same playhead and a contiguous tap head waiting, a 96 kHz
    // downstream reader must not get a turn.
    CHECK(mdp_host_vis_pcm(out, 100, MDP_VIS_BEFORE_DSP, &info) == 0);
    CHECK(info.flags == MDP_VIS_TAP_LIVE);
    g_tap_ring.stop();
}

int main() {
    burst_cannot_adopt_a_flush_already_seen_at_the_latest_seek();
    paused_before_dsp_to_after_releases_the_retained_stream();
    a_pane_only_away_keeps_the_stream_and_one_gone_lets_it_go();
    the_tap_captures_from_a_plays_start_unless_the_window_is_minimized();
    seek_snapshots_the_current_flush_generation();
    pcm_marks_an_open_reader_before_switching_source();
    batched_output_does_not_retire_tap_pcm_on_the_playing_clock();
    pcm_drains_an_already_queued_chunk_between_writer_batches();
    if (failed) return 1;
    std::puts("vis_callsite_test: all checks passed");
}
