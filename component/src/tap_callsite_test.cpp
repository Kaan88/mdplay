// Compile the production tap implementation against a small SDK stand-in. The checks below
// exercise mdplay_tap's real callbacks and the ring, without opening a window or an audio device.
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <memory>
#include <utility>

struct GUID { uint32_t a; uint16_t b, c; uint8_t d[8]; };
inline bool operator==(const GUID& a, const GUID& b) { return std::memcmp(&a, &b, sizeof a) == 0; }
inline bool operator!=(const GUID& a, const GUID& b) { return !(a == b); }
struct fake_track {};
struct metadb_handle_ptr {
    std::shared_ptr<fake_track> value;
    bool is_valid() const { return bool(value); }
    fake_track* get_ptr() const { return value.get(); }
};
static metadb_handle_ptr test_track;
struct t_replaygain_config {
    static constexpr int source_mode_byPlaybackOrder = 0, source_mode_track = 1, source_mode_album = 2;
    int m_source_mode = source_mode_track;
    double query_scale(const metadb_handle_ptr&) const { return 1.0; }
};
struct replaygain_manager {
    static replaygain_manager* get() { static replaygain_manager value; return &value; }
    t_replaygain_config get_core_settings() const { return {}; }
};
inline uint64_t GetTickCount64() { return 100; }
struct abort_callback {};
struct audio_chunk {
    float sample = 0.5f;
    uint32_t get_sample_count() const { return 1; }
    uint32_t get_sample_rate() const { return 44100; }
    uint32_t get_channels() const { return 1; }
    uint32_t get_channel_config() const { return 0; }
    const float* get_data() const { return &sample; }
};
struct dsp { using ptr = dsp*; virtual ~dsp() = default; };
struct dsp_impl_base : dsp {
    virtual bool on_chunk(audio_chunk*, abort_callback&) = 0;
    virtual void on_endofplayback(abort_callback&) = 0;
    virtual void on_endoftrack(abort_callback&) = 0;
    virtual void flush() = 0;
    virtual double get_latency() = 0;
    virtual bool need_track_change_mark() = 0;
protected:
    metadb_handle_ptr get_cur_file() const { return test_track; }
};
namespace pfc { struct string_base { string_base& operator=(const char*) { return *this; } }; }
namespace fb2k { using hwnd_t = void*; }
struct dsp_preset_edit_callback {};
struct dsp_preset_edit_callback_v2 { using ptr = void*; };
using service_ptr = void*;
struct dsp_preset {
    GUID owner{};
    size_t size = 0;
    GUID get_owner() const { return owner; }
    size_t get_data_size() const { return size; }
};
struct dsp_entry {
    static constexpr unsigned flag_playback = 1, flag_conversion = 2;
};
struct dsp_entry_v4 {
    virtual ~dsp_entry_v4() = default;
    virtual void show_config_popup_v2(const dsp_preset&, fb2k::hwnd_t, dsp_preset_edit_callback&) = 0;
    virtual void get_display_name(const dsp_preset&, pfc::string_base&) = 0;
    virtual service_ptr show_config_popup_v3(fb2k::hwnd_t, dsp_preset_edit_callback_v2::ptr) = 0;
    virtual dsp::ptr instantiate_v4(const dsp_preset&, unsigned) = 0;
};
template<class T, class Base> struct dsp_entry_impl_nopreset_t : Base {};
template<class T> struct service_impl_t : T { template<class... A> explicit service_impl_t(A&&... a) : T(std::forward<A>(a)...) {} };
template<class T> struct service_factory_single_t {};

#define MDPLAY_TAP_CALLSITE_TEST
#include "tap.cpp"

static int failed = 0;
#define CHECK(x) do { if (!(x)) { std::printf("FAIL %d: %s\n", __LINE__, #x); ++failed; } } while (0)

static void passive_callbacks_cannot_capture_or_advance_runs(unsigned flags) {
    g_tap_ring.start(1);
    abort_callback abort;
    audio_chunk chunk;
    mdplay_tap passive(flags);
    CHECK(!passive.need_track_change_mark());
    const auto epoch = g_epochs.load();
    CHECK(passive.on_chunk(&chunk, abort));
    CHECK(g_tap_ring.front() == nullptr);
    CHECK(g_writer.claim(999));
    g_writer.release(999);
    passive.on_endoftrack(abort);
    CHECK(g_epochs.load() == epoch);
    passive.flush();
    CHECK(g_epochs.load() == epoch);
    g_tap_ring.stop();
}

static void entry_preserves_playback_and_conversion_context() {
    tap_entry entry;
    dsp_preset preset;
    preset.owner = g_tap_guid;
    for (unsigned flags : {dsp_entry::flag_playback, dsp_entry::flag_conversion}) {
        g_tap_ring.start(1);
        auto* instance = entry.instantiate_v4(preset, flags);
        CHECK(instance != nullptr);
        if (instance) {
            auto* tap = static_cast<mdplay_tap*>(instance);
            abort_callback abort;
            audio_chunk chunk;
            CHECK(tap->need_track_change_mark() == (flags == dsp_entry::flag_playback));
            CHECK(tap->on_chunk(&chunk, abort));
            CHECK((g_tap_ring.front() != nullptr) == (flags == dsp_entry::flag_playback));
            delete instance;
        }
        g_tap_ring.stop();
    }
}

static void new_track_replaces_the_retained_identity() {
    auto first = std::make_shared<fake_track>();
    auto second = std::make_shared<fake_track>();
    test_track.value = first;
    g_tap_ring.start(1);
    {
        mdplay_tap playback(dsp_entry::flag_playback);
        abort_callback abort;
        audio_chunk chunk;
        CHECK(playback.on_chunk(&chunk, abort));
        const auto* old = g_tap_ring.front();
        if (old) g_tap_ring.take(*old, 0, old->frames);
        test_track.value = second;
        CHECK(playback.on_chunk(&chunk, abort));
        const auto* head = g_tap_ring.front();
        CHECK(head && head->track_lifetime);
        if (head && head->track_lifetime) {
            const auto held = std::static_pointer_cast<const metadb_handle_ptr>(head->track_lifetime);
            CHECK(held->get_ptr() == second.get());
        }
    }
    test_track.value.reset();
    g_tap_ring.stop();
}

static void each_callback_skips_zero_at_epoch_wrap() {
    g_epochs.store(UINT32_MAX);
    {
        mdplay_tap playback(dsp_entry::flag_playback);
        CHECK(g_epochs.load() == 1); // constructor
        abort_callback abort;
        audio_chunk chunk;
        auto first = std::make_shared<fake_track>();
        auto second = std::make_shared<fake_track>();
        test_track.value = first;
        g_tap_ring.start(1);
        CHECK(playback.on_chunk(&chunk, abort));
        test_track.value = second;
        g_epochs.store(UINT32_MAX);
        CHECK(playback.on_chunk(&chunk, abort));
        CHECK(g_epochs.load() == 1); // changed file
        g_epochs.store(UINT32_MAX);
        playback.on_endoftrack(abort);
        CHECK(g_epochs.load() == 1);
        g_epochs.store(UINT32_MAX);
        playback.flush();
        CHECK(g_epochs.load() == 1);
        g_tap_ring.stop();
    }
    test_track.value.reset();
}

static void queued_head_keeps_the_real_callback_track_alive_until_taken() {
    auto track = std::make_shared<fake_track>();
    std::weak_ptr<fake_track> weak = track;
    test_track.value = track;
    g_tap_ring.start(1);
    {
        mdplay_tap playback(dsp_entry::flag_playback);
        abort_callback abort;
        audio_chunk chunk;
        CHECK(playback.on_chunk(&chunk, abort));
        const auto* head = g_tap_ring.front();
        CHECK(head && head->track_lifetime);
        test_track.value.reset();
        track.reset();
    }
    CHECK(!weak.expired());
    const auto* head = g_tap_ring.front();
    if (head) g_tap_ring.take(*head, 0, head->frames);
    CHECK(weak.expired());
    g_tap_ring.stop();
}

static void drain_releases_the_queued_track() {
    auto track = std::make_shared<fake_track>();
    std::weak_ptr<fake_track> weak = track;
    tap_head head;
    head.channels = 1;
    head.track_lifetime = track;
    tap_ring ring;
    ring.provision(4, 4);
    const float sample = 0.5f;
    CHECK(ring.write(&sample, 1, head));
    track.reset();
    head = {};
    CHECK(!weak.expired());
    ring.drain();
    CHECK(weak.expired());
}

static void malformed_preset_is_a_valid_passive_dsp() {
    tap_entry entry;
    dsp_preset preset;
    preset.owner = g_tap_guid;
    preset.size = 1;
    auto* instance = entry.instantiate_v4(preset, dsp_entry::flag_playback);
    CHECK(instance != nullptr);
    if (instance) {
        g_tap_ring.start(1);
        abort_callback abort;
        audio_chunk chunk;
        CHECK(static_cast<mdplay_tap*>(instance)->on_chunk(&chunk, abort));
        CHECK(g_tap_ring.front() == nullptr);
        delete instance;
        g_tap_ring.stop();
    }
}

int main() {
    passive_callbacks_cannot_capture_or_advance_runs(dsp_entry::flag_conversion);
    passive_callbacks_cannot_capture_or_advance_runs(0);
    entry_preserves_playback_and_conversion_context();
    new_track_replaces_the_retained_identity();
    each_callback_skips_zero_at_epoch_wrap();
    queued_head_keeps_the_real_callback_track_alive_until_taken();
    drain_releases_the_queued_track();
    malformed_preset_is_a_valid_passive_dsp();
    if (failed) return 1;
    std::puts("tap_callsite_test: all checks passed");
}
