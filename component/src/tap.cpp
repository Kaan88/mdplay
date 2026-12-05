// "mdplay tap" is a pass-through DSP. The owner puts it first in the chain. The playback
// thread copies chunks into the ring while the visualizer requests them.
#ifndef MDPLAY_TAP_CALLSITE_TEST
#include "stdafx.h"
#endif
#include "pure.h"
#include "tap.h"

tap_capture g_tap_ring;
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
    explicit mdplay_tap(unsigned flags = 0)
        : m_capture(tap_playback_context(flags, dsp_entry::flag_playback, dsp_entry::flag_conversion)),
          m_id(m_capture ? tap_next_epoch(g_epochs) : 0), m_run{m_id} {}
    ~mdplay_tap() { g_writer.release(m_id); }
    static GUID g_get_guid() { return g_tap_guid; }
    static void g_get_name(pfc::string_base& out) { out = "mdplay tap"; }

    bool on_chunk(audio_chunk* chunk, abort_callback&) override {
        if (!m_capture) return true;
        try {
            const auto track = get_cur_file();
            auto identity = m_track_lifetime;
            if (track.is_valid() && (!identity || track.get_ptr() != m_track.get_ptr()))
                identity = std::make_shared<metadb_handle_ptr>(track);
            if (m_run.file(reinterpret_cast<uintptr_t>(track.get_ptr()), [] { return tap_next_epoch(g_epochs); })) {
                m_track = track;
                m_track_lifetime = std::move(identity);
                m_have_gain = false;
            }
            const auto frames = static_cast<uint32_t>(chunk->get_sample_count());
            const auto rate = chunk->get_sample_rate();
            if (rate == 0) return true;
            const double start = m_run.seconds;
            m_run.seconds += static_cast<double>(frames) / rate;
            const auto ticket = g_tap_ring.ticket();
            if (!ticket || !g_writer.claim(m_id)) return true;
            g_tap_seen.store(GetTickCount64(), std::memory_order_relaxed);
            if (m_run.reason == k_tap_flush && m_sent_flush != m_run.epoch) publish_flush();

            tap_head head;
            head.epoch = m_run.epoch;
            head.reason = m_run.reason;
            head.writer = m_id;
            head.track = m_run.track;
            tap_hold_track(head, m_track_lifetime);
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
            g_tap_ring.write(ticket, chunk->get_data(), frames, head);
        } catch (...) {
        }
        return true;
    }
    void on_endofplayback(abort_callback&) override {}
    void on_endoftrack(abort_callback&) override {
        if (!m_capture) return;
        m_run.end_track(tap_next_epoch(g_epochs));
        m_have_gain = false;
    }
    void flush() override {
        if (!m_capture) return;
        // The core can flush a freshly created chain before it has any track.
        m_run.reset(tap_next_epoch(g_epochs), m_run.track != 0 ? k_tap_flush : k_tap_start);
        if (m_run.reason == k_tap_flush && g_writer.owns(m_id)) publish_flush();
    }
    double get_latency() override { return 0; }
    bool need_track_change_mark() override { return m_capture; }

private:
    void publish_flush() {
        m_sent_flush = m_run.epoch;
        g_tap_flush.store(m_sent_flush, std::memory_order_release);
    }
    const bool m_capture;
    const uint32_t m_id;
    tap_run m_run;
    uint32_t m_sent_flush = 0;
    metadb_handle_ptr m_track;
    std::shared_ptr<const void> m_track_lifetime;
    float m_gain = 1.0f;
    bool m_have_gain = false;
};

class tap_entry : public dsp_entry_impl_nopreset_t<mdplay_tap, dsp_entry_v4> {
public:
    void show_config_popup_v2(const dsp_preset&, fb2k::hwnd_t, dsp_preset_edit_callback&) override {}
    void get_display_name(const dsp_preset&, pfc::string_base& out) override { mdplay_tap::g_get_name(out); }
    service_ptr show_config_popup_v3(fb2k::hwnd_t, dsp_preset_edit_callback_v2::ptr) override { return {}; }
    dsp::ptr instantiate_v4(const dsp_preset& preset, unsigned flags) override {
        if (preset.get_owner() != mdplay_tap::g_get_guid() || preset.get_data_size() != 0) return new service_impl_t<mdplay_tap>(0);
        return new service_impl_t<mdplay_tap>(flags);
    }
};
service_factory_single_t<tap_entry> g_tap_factory;
}  // namespace
