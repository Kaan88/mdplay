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
};
static fake_track g_playing;
static tap_capture g_tap_ring;
static std::atomic<uint32_t> g_tap_flush{0};
static std::atomic<uint64_t> g_tap_seen{0};
static tap_clock g_tap_clock;
static tap_seek_sequence g_tap_seeks;
static tap_anchor g_tap_anchor;
static tap_drift g_tap_drift;
static vis_gain g_gain;
static uint32_t g_track = 1, g_seeks = 0, g_epoch = 1, g_tap_bad_epoch = 0;
static uint32_t g_tap_from = 0, g_tap_wait_run = 0;
static uint64_t g_tap_wait_since = 0, g_tap_probe_at = 0;
static uint64_t g_tap_enabled_at = 0;
static double g_seek_to = 0, g_tap_end = -1, g_stream_end = -1;
static bool g_tap_gap = false;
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
static bool tap_clock_drifting(const tap_head&, uint64_t, double, double) { return false; }
static bool tap_rebuild_anchor(const tap_head&, uint64_t, double, double, double&) { return false; }
static uint64_t GetTickCount64() { return 1000; }

static int32_t g_requested = -1;
static bool g_keep_stream = false, g_vis_reader_open = false, test_paused = true;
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
    double playback_get_position() const { return 0; }
    void get_now_playing(fake_track&) const {}
};
static void stop_capture() {}
static void start_capture(uint64_t) {}
static int tap_place() { return 0; }
static void open_stream() {}
#define MDP_TRY try {
#define MDP_CATCH_VOID } catch (...) {}
#define MDP_CATCH(value) } catch (...) { return value; }

#include "vis_read_tap.inc"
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

int main() {
    burst_cannot_adopt_a_flush_already_seen_at_the_latest_seek();
    paused_before_dsp_to_after_releases_the_retained_stream();
    seek_snapshots_the_current_flush_generation();
    pcm_marks_an_open_reader_before_switching_source();
    if (failed) return 1;
    std::puts("vis_callsite_test: all checks passed");
}
