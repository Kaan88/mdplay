// "mdplay tap" (D-149): a DSP that passes the audio on untouched and, while mdplay's visualizer
// reads before the DSP chain, copies it into a ring for the main thread. The owner adds it first in
// their DSP chain in Preferences; mdplay never edits the chain. It runs on the playback thread:
// a copy into the ring and nothing else (no allocation once the ring exists, no lock).
#include "stdafx.h"
#include "pure.h"
#include "tap.h"

tap_ring g_tap_ring;
std::atomic<uint64_t> g_tap_wanted_until{0};
std::atomic<uint64_t> g_tap_seen{0};
std::atomic<bool> g_tap_rg_by_track{true};

// {6B1E0D3A-1C4F-4F2B-9E7A-2D9C5A8F3B61}
const GUID g_tap_guid = {0x6b1e0d3a, 0x1c4f, 0x4f2b, {0x9e, 0x7a, 0x2d, 0x9c, 0x5a, 0x8f, 0x3b, 0x61}};

namespace {
std::atomic<uint32_t> g_epochs{0};

// The ReplayGain scale the core applied to `track` before the chain (D-140), "by playback order"
// as the main thread last read the order.
float tap_rg_scale(const metadb_handle_ptr& track) {
    try {
        if (!track.is_valid()) return 1.0f;
        t_replaygain_config cfg;
        replaygain_manager::get()->get_core_settings(cfg);
        if (cfg.m_source_mode == t_replaygain_config::source_mode_byPlaybackOrder)
            cfg.m_source_mode = g_tap_rg_by_track.load() ? t_replaygain_config::source_mode_track
                                                         : t_replaygain_config::source_mode_album;
        const double s = cfg.query_scale(track);
        return (s > 0 && s < 1e6) ? static_cast<float>(s) : 1.0f;
    } catch (...) {
        return 1.0f;
    }
}

class mdplay_tap : public dsp_impl_base {
public:
    mdplay_tap() { new_run(k_tap_start); }
    static GUID g_get_guid() { return g_tap_guid; }
    static void g_get_name(pfc::string_base& out) { out = "mdplay tap"; }

    bool on_chunk(audio_chunk* chunk, abort_callback&) override {
        try {
            const uint64_t now = GetTickCount64();
            g_tap_seen.store(now, std::memory_order_relaxed);
            metadb_handle_ptr h;
            if (get_cur_file(h) && h != m_track) {
                if (m_track.is_valid()) new_run(k_tap_track);
                m_track = h;
                m_rg = tap_rg_scale(h);
            }
            const uint32_t frames = static_cast<uint32_t>(chunk->get_sample_count());
            if (now < g_tap_wanted_until.load(std::memory_order_acquire)) {
                tap_head head;
                head.epoch = m_epoch;
                head.reason = m_reason;
                head.rate = chunk->get_sample_rate();
                head.channels = chunk->get_channels();
                head.mask = chunk->get_channel_config();
                head.start = m_frames;
                head.rg_scale = m_rg;
                // Only read: the chunk goes on as it came.
                g_tap_ring.write(chunk->get_data(), frames, head);
            }
            m_frames += frames;
        } catch (...) {
        }
        return true;
    }
    void on_endofplayback(abort_callback&) override {}
    void on_endoftrack(abort_callback&) override {}
    void flush() override { new_run(k_tap_flush); }
    double get_latency() override { return 0; }
    bool need_track_change_mark() override { return false; }

private:
    void new_run(uint32_t reason) {
        m_epoch = ++g_epochs;
        m_reason = reason;
        m_frames = 0;
    }
    uint32_t m_epoch = 0, m_reason = k_tap_start;
    uint64_t m_frames = 0;
    metadb_handle_ptr m_track;
    float m_rg = 1.0f;
};

dsp_factory_nopreset_t<mdplay_tap> g_tap_factory;
}  // namespace
