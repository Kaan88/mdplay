// "mdplay tap" is a pass-through DSP. The owner puts it first in the chain. The playback
// thread copies chunks into the ring while the visualizer requests them.
#include "stdafx.h"
#include "pure.h"
#include "tap.h"

tap_ring g_tap_ring;
std::atomic<bool> g_tap_capture{false};
std::atomic<uint64_t> g_tap_seen{0};
std::atomic<uint32_t> g_tap_flush{0};
std::atomic<bool> g_tap_rg_by_track{false};


// {6B1E0D3A-1C4F-4F2B-9E7A-2D9C5A8F3B61}
const GUID g_tap_guid = {0x6b1e0d3a, 0x1c4f, 0x4f2b, {0x9e, 0x7a, 0x2d, 0x9c, 0x5a, 0x8f, 0x3b, 0x61}};

t_replaygain_config mdplay_rg_config() {
    auto cfg = replaygain_manager::get()->get_core_settings();
    if (cfg.m_source_mode == t_replaygain_config::source_mode_byPlaybackOrder)
        cfg.m_source_mode = g_tap_rg_by_track.load() ? t_replaygain_config::source_mode_track
                                                     : t_replaygain_config::source_mode_album;
    return cfg;
}

namespace {
std::atomic<uint32_t> g_epochs{0};
tap_writer g_writer;

class mdplay_tap : public dsp_impl_base {
public:
    ~mdplay_tap() { g_writer.release(m_id); }
    static GUID g_get_guid() { return g_tap_guid; }
    static void g_get_name(pfc::string_base& out) { out = "mdplay tap"; }

    bool on_chunk(audio_chunk* chunk, abort_callback&) override {
        try {
            const auto track = get_cur_file();
            if (track != m_track) {
                if (m_track.is_valid()) new_run(k_tap_track);
                m_track = track;
                m_have_gain = false;
            }
            const auto frames = static_cast<uint32_t>(chunk->get_sample_count());
            const auto rate = chunk->get_sample_rate();
            if (rate == 0) return true;
            const double start = m_seconds;
            m_seconds += static_cast<double>(frames) / rate;
            if (!g_tap_capture.load(std::memory_order_acquire) || !g_writer.claim(m_id)) return true;
            g_tap_seen.store(GetTickCount64(), std::memory_order_relaxed);

            tap_head head;
            head.epoch = m_epoch;
            head.reason = m_reason;
            head.track = reinterpret_cast<uintptr_t>(m_track.get_ptr());
            head.rate = rate;
            head.channels = chunk->get_channels();
            head.mask = chunk->get_channel_config();
            head.start = start;
            if (!m_have_gain) {
                const double gain = m_track.is_valid() ? mdplay_rg_config().query_scale(m_track) : 1.0;
                m_gain = gain > 0 && gain < 1e6 ? static_cast<float>(gain) : 1.0f;
                m_have_gain = true;
            }
            head.rg_scale = m_gain;
            g_tap_ring.write(chunk->get_data(), frames, head);
        } catch (...) {
        }
        return true;
    }
    void on_endofplayback(abort_callback&) override {}
    void on_endoftrack(abort_callback&) override {}
    void flush() override {
        // The core can flush a freshly created chain before it has any track.
        new_run(m_track.is_valid() ? k_tap_flush : k_tap_start);
        if (m_reason == k_tap_flush && g_writer.owns(m_id))
            g_tap_flush.store(m_epoch, std::memory_order_release);
    }
    double get_latency() override { return 0; }
    bool need_track_change_mark() override { return false; }

private:
    void new_run(uint32_t reason) {
        m_epoch = ++g_epochs;
        m_reason = reason;
        m_seconds = 0;
    }
    const uint32_t m_id = ++g_epochs;
    uint32_t m_epoch = m_id, m_reason = k_tap_start;
    double m_seconds = 0;
    metadb_handle_ptr m_track;
    float m_gain = 1.0f;
    bool m_have_gain = false;
};

dsp_factory_nopreset_t<mdplay_tap> g_tap_factory;
}  // namespace
