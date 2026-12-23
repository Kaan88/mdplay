// Main-thread reader of the visualizer's audio (D-141, D-144, D-149).
#include "stdafx.h"
#include "mdplay_abi.h"
#include "pure.h"
#include "vis.h"
#include "timing.h"
#include "shim_guards.h"
#include "tap.h"

namespace {
visualisation_stream::ptr g_vis;
audio_chunk_impl g_chunk;
struct reader {
    bool have = false;
    int64_t last_end = 0;
    uint32_t rate = 0;
    bool gap = false;
};
reader g_rd;
metadb_handle_ptr g_playing;
uint32_t g_track = 1, g_epoch = 1, g_seeks = 0;
double g_seek_to = 0;
bool g_after_seek = false;
vis_gain g_gain;
bool g_vis_logged = false;
int32_t g_requested = -1;

constexpr double k_lead_s = 0.2;
constexpr double k_back_s = 2.5;

void open_stream() {
    if (!g_vis.is_valid()) {
        visualisation_manager::get()->create_stream(g_vis, visualisation_manager::KStreamFlagNewFFT);
        g_vis_logged = false;
    }
}

tap_clock g_tap_clock;
tap_seek_sequence g_tap_seeks;
tap_anchor g_tap_anchor;
tap_drift g_tap_drift;
uint32_t g_tap_bad_epoch = 0;
uint64_t g_tap_probe_at = 0;
uint32_t g_tap_from = 0;  // frames of the front chunk already taken
bool g_tap_enabled = false;
uint64_t g_tap_wait_since = 0;
uint32_t g_tap_wait_run = 0;
bool g_tap_gap = false;
bool g_tap_has_suffix = false;
bool g_keep_stream = false;
bool g_vis_reader_open = false;
int g_tap_place = -1;
size_t g_tap_last_capacity = 0;
double g_tap_end = -1.0, g_stream_end = -1.0;

int chain_tap_place(const dsp_chain_config& chain) {
    g_tap_has_suffix = chain.get_count() > 1;
    for (t_size i = 0; i < chain.get_count(); ++i) {
        if (chain.get_item(i).get_owner() == g_tap_guid) return i == 0 ? 1 : 2;
    }
    return 0;
}

int tap_place() {
    if (g_tap_place == -1) {
        dsp_chain_config_impl chain;
        dsp_config_manager::get()->get_core_settings(chain);
        g_tap_place = chain_tap_place(chain);
    }
    return g_tap_place;
}

// Minimized with the pane in it, nothing reads (D-261): the stream stays, and tap capture, which
// copies every chunk, does not run. Asked each time: a pane at rest closes its reader too.
bool window_away() {
    const HWND wnd = core_api::get_main_window();
    return wnd && IsIconic(wnd);
}

void stop_capture() {
    if (!g_tap_enabled) return;
    g_tap_ring.stop();
    g_tap_enabled = false;
    if (g_tap_last_capacity != 0) mdplay_timing("mdplay: tap released its PCM buffer");
    g_tap_last_capacity = 0;
}

void start_capture() {
    if (g_tap_enabled) return;
    g_tap_ring.start(output_manager::get()->getCoreConfig().m_buffer_length);
    // Keep the accepted run and event counters over a pause. New seeks and tracks still have
    // to retire its queued audio when the reader comes back.
    g_tap_from = 0;
    g_tap_gap = g_tap_clock.tracks == g_track && g_playing.is_valid();
    g_tap_wait_run = 0;
    g_tap_bad_epoch = 0;
    g_tap_anchor = {};
    g_tap_drift = {};
    g_tap_probe_at = 0;
    g_keep_stream = true;
    g_tap_enabled = true;
}

class tap_chain_callback : public dsp_config_callback {
public:
    void on_core_settings_change(const dsp_chain_config& chain) override {
        try {
            g_tap_place = chain_tap_place(chain);
            if (g_tap_place != 1) {
                stop_capture();
                if (g_keep_stream && g_requested < 0) g_vis.release();
                g_keep_stream = false;
            }
            else if (g_requested == MDP_VIS_BEFORE_DSP && !window_away() && playback_control::get()->is_playing())
                start_capture();
        } catch (...) {
        }
    }
};
service_factory_single_t<tap_chain_callback> g_tap_chain_callback;

// The output frontier is on the stream clock, translated here to the playing position.
bool tap_frontier(double clock, double pos, double& end) {
    if (clock < 0) return false;
    audio_chunk_impl probe;
    constexpr double step = 0.005;
    if (!g_vis->get_chunk_absolute(probe, clock, step)) return false;
    const double buffer = output_manager::get()->getCoreConfig().m_buffer_length;
    double lo = step, hi = std::clamp(buffer + 2.0, 2.0, 20.0);
    while (hi - lo > step) {
        const double mid = (lo + hi) * 0.5;
        if (g_vis->get_chunk_absolute(probe, clock + mid - step, step))
            lo = mid;
        else
            hi = mid;
    }
    end = pos + lo;
    return true;
}

void tap_discard(const tap_head& h) {
    g_tap_ring.take(h, g_tap_from, h.frames - g_tap_from);
    g_tap_from = 0;
}

bool tap_rebuild_anchor(const tap_head& tail, uint64_t now, double clock, double pos, double& base) {
    if (now < g_tap_probe_at) return false;
    g_tap_probe_at = now + 20;
    double frontier = 0;
    if (!tap_frontier(clock, pos, frontier)) return false;
    const auto* after = g_tap_ring.back();
    return after && g_tap_anchor.observe(tail, *after, frontier, now, base);
}

bool tap_clock_drifting(const tap_head& f, uint64_t now, double clock, double pos) {
    if (!g_tap_has_suffix || clock < 0 || now < g_tap_probe_at) return false;
    g_tap_probe_at = now + 500;
    // A suffix can read far ahead and release output in blocks. Compare the playing
    // clocks, whose origins may differ, instead of the ends of two buffers.
    return g_tap_drift.observe_clocks(now, pos, clock, static_cast<double>(f.frames) / f.rate);
}

int32_t read_tap(float* out, int32_t cap, mdp_vis_pcm* info, uint64_t now, double clock, double pos) {
    const auto track = reinterpret_cast<uintptr_t>(g_playing.get_ptr());
    if (track == 0) return tap_read_result(0, 0);
    const auto flush = [] { return g_tap_flush.load(std::memory_order_acquire); };
    size_t written = 0;
    tap_head first{};
    double t0 = 0, gain = 1.0;
    bool resumed = false, dropped = false;
    while (const tap_head* f = g_tap_ring.front()) {
        if (written && (f->epoch != first.epoch || f->rate != first.rate ||
                        f->channels != first.channels || f->mask != first.mask ||
                        (f->gap && g_tap_from == 0)))
            break;
        const auto route = tap_route_front(g_tap_clock, *f, track, g_track, g_seeks, flush);
        if (route == tap_action::discard || f->channels == 0 || g_tap_ring.capacity_limited() ||
            f->epoch == g_tap_bad_epoch) {
            tap_discard(*f);
            continue;
        }
        if (route != tap_action::play) {
            const auto* last = g_tap_ring.back();
            if (last && last->epoch != f->epoch && g_tap_ring.superseded(*f)) {
                tap_discard(*f);
                continue;
            }
            if (route == tap_action::wait) {
                if (f->track != track || f->reason != k_tap_flush) break;
                if (g_tap_wait_run != f->epoch) {
                    g_tap_wait_run = f->epoch;
                    g_tap_wait_since = now;
                }
                if (now - g_tap_wait_since < 250) break;
            }
            double base = 0;
            const bool same_track = g_tap_clock.tracks == g_track;
            const bool seek_pending = same_track && g_tap_clock.seeks != g_seeks;
            const bool seek_burst = seek_pending && !g_tap_seeks.direct(g_tap_clock.seeks, g_seeks);
            const bool rebuild = route == tap_action::wait || g_tap_clock.rebase ||
                (f->reason == k_tap_start && (same_track || pos > k_lead_s)) ||
                (f->reason == k_tap_flush && !same_track && pos > k_lead_s) ||
                seek_burst;
            const bool rebase_same_run = g_tap_clock.rebase && f->epoch == g_tap_clock.epoch;
            if (seek_burst && f->reason == k_tap_flush) {
                // Use the actual reset clock once it identifies the requested position.
                // An earlier flush can be at the front while the latest seek is still pending.
                if (f->epoch != flush() || !g_tap_seeks.newer_than_notification(f->epoch) ||
                    !g_tap_seeks.confirmed(now, pos, clock, g_seek_to, base)) break;
            } else if (rebuild && !tap_restart_base(g_tap_clock, *f, pos, clock, base) &&
                       (!last || last->epoch != f->epoch || !tap_rebuild_anchor(*last, now, clock, pos, base))) {
                break;
            }
            if (rebase_same_run) base = std::clamp(g_tap_clock.base, g_tap_anchor.earliest, base);
            if (!tap_adopt(g_tap_clock, *f, g_seeks, g_track, g_seek_to, base, rebuild)) break;
            if (rebase_same_run) {
                g_stream_end = std::max(g_stream_end, pos - 0.02);
                g_tap_gap = true;
            }
            g_tap_drift = {};
            g_tap_probe_at = now + 500;
            mdplay_timing("mdplay: tap run %u writer %u track %u reason %u base %.3f at position %.3f (queue starts %.3f)",
                          f->epoch, f->writer, g_track, f->reason, g_tap_clock.base, pos, f->start);
        }
        if (!written && tap_clock_drifting(*f, now, clock, pos)) {
            g_tap_bad_epoch = f->epoch;
            mdplay_timing("mdplay: tap clock drift, reading after DSP");
            tap_discard(*f);
            continue;
        }
        if (!written && g_stream_end >= 0.0) {
            const auto covered = tap_heard(g_tap_clock, *f, g_tap_from, g_stream_end);
            if (covered == f->frames - g_tap_from) {
                tap_discard(*f);
                continue;
            }
            if (covered != 0) {
                g_tap_ring.take(*f, g_tap_from, covered);
                g_tap_from += covered;
            }
        }
        const uint32_t n = tap_heard(g_tap_clock, *f, g_tap_from, pos);
        if (n == 0 && !written && g_tap_end >= 0 && g_stream_end < 0 &&
            (g_tap_from != 0 || !f->gap)) {
            const double next = g_tap_clock.base + f->start + static_cast<double>(g_tap_from) / f->rate;
            if (std::abs(next - g_tap_end) <= 1.0 / f->rate) {
                // The playhead has not advanced to the next queued sample. A core
                // stream read here could feed a different sample rate to the analyser.
                if (info) info->flags = MDP_VIS_TAP_LIVE;
                return 0;
            }
        }
        const size_t room = (static_cast<size_t>(cap) - written) / f->channels;
        const uint32_t k = static_cast<uint32_t>(std::min<size_t>(n, room));
        if (k == 0) break;
        if (written == 0) {
            first = *f;
            const bool restart = g_gain.restarting();
            gain = g_gain.get(g_track, [&] {
                const double scale = restart ? mdplay_rg_config().query_scale(g_playing) : f->rg_scale;
                mdplay_timing("mdplay: tap ReplayGain scale %.4f at position %.3f", scale, pos);
                return scale;
            });
            t0 = g_tap_clock.base + f->start + static_cast<double>(g_tap_from) / f->rate;
            resumed = g_tap_gap;
            dropped = f->gap && g_tap_from == 0;
            g_tap_gap = false;
        }
        const double inv = 1.0 / gain;
        const uint64_t at = f->at + static_cast<uint64_t>(g_tap_from) * f->channels;
        g_tap_ring.copy(out + written, at, static_cast<size_t>(k) * f->channels, inv);
        written += static_cast<size_t>(k) * f->channels;
        const uint32_t from = g_tap_from;
        g_tap_from = from + k == f->frames ? 0 : from + k;
        g_tap_ring.take(*f, from, k);
        if (k < n) break;
    }
    if (written == 0) return tap_read_result(written, 0);
    const size_t capacity = g_tap_ring.sample_capacity();
    if (capacity != g_tap_last_capacity) {
        g_tap_last_capacity = capacity;
        mdplay_timing("mdplay: tap buffer %zu samples (%u channels, %u Hz)", capacity, first.channels, first.rate);
    }
    const auto analysis = tap_analysis(g_epoch, resumed, dropped, g_stream_end, t0, first.rate);
    if (analysis.gap) mdplay_timing("mdplay: tap gap at %.3f s", t0);
    const uint32_t frames = static_cast<uint32_t>(written / first.channels);
    if (g_stream_end >= 0)
        mdplay_timing("mdplay: tap resumed at position %.3f", pos);
    g_tap_end = t0 + static_cast<double>(frames) / first.rate;
    g_stream_end = -1;
    g_rd.have = false;
    if (info) {
        info->rate = first.rate;
        info->channels = first.channels;
        info->mask = first.mask;
        info->frames = frames;
        info->track = g_track;
        info->epoch = analysis.epoch;
        info->flags = MDP_VIS_TAP | MDP_VIS_TAP_LIVE | (analysis.gap ? MDP_VIS_GAP : 0u);
        info->rg_scale = static_cast<float>(gain);
        info->track_time = t0;
    }
    return tap_read_result(written, first.channels);
}
}  // namespace

void mdplay_vis_order(const char* name) {
    g_tap_rg_by_track.store(name && (strstr(name, "Random") || strstr(name, "Shuffle (tracks)")));
}


void mdplay_vis_starting() {
    try {
        g_rd = {};
        g_after_seek = false;
        ++g_epoch;
        g_playing.release();
        g_gain = {};
        g_tap_clock = {};
        g_tap_clock.seeks = g_seeks;
        g_tap_clock.tracks = g_track;
        g_tap_seeks = {};
        g_tap_end = g_stream_end = -1;
        if (g_requested < 0) return;
        if (g_requested == MDP_VIS_BEFORE_DSP && !window_away() && tap_place() == 1) start_capture();
        open_stream();
    } catch (...) {
    }
}

void mdplay_vis_new_track(const metadb_handle_ptr& track) {
    ++g_track;
    g_rd.have = false;
    g_rd.gap = false;
    g_after_seek = false;
    g_playing = track;
    g_gain.forget_clock();
    g_tap_end = g_stream_end = -1;

    try {
        auto pm = playlist_manager::get();
        mdplay_vis_order(pm->playback_order_get_name(pm->playback_order_get_active()));
        // Retain the decoder's initial scale even if the pane is first opened mid-track.
        g_gain.get(g_track, [&] { return track.is_valid() ? mdplay_rg_config().query_scale(track) : 1.0; });
    } catch (...) {
    }
}

// A pause keeps the tap's audio, also over a minimize; playing on with nobody reading does not.
void mdplay_vis_resumed() {
    if (window_away()) stop_capture();
}

void mdplay_vis_seek(double to) {
    ++g_epoch;
    g_rd.have = false;
    g_rd.gap = false;
    ++g_seeks;
    g_tap_seeks.notify(GetTickCount64(), g_tap_flush.load(std::memory_order_acquire));
    g_tap_end = g_stream_end = -1;
    g_seek_to = to;
    g_after_seek = true;
}

void mdplay_vis_stop() {
    ++g_epoch;
    g_rd = {};
    g_after_seek = false;
    g_playing.release();
    stop_capture();
    g_keep_stream = false;
    g_vis_reader_open = false;
    g_tap_end = g_stream_end = -1;
    g_vis.release();
}

void mdp_host_vis_prepare(int32_t source) { MDP_TRY
    if (source == g_requested) return;
    const auto previous = g_requested;
    g_requested = source;
    if (source != MDP_VIS_BEFORE_DSP) stop_capture();
    // The pane went while its reader was closed: no close follows to let the stream go.
    if (source < 0 && !g_vis_reader_open && !g_keep_stream) g_vis.release();
    if (source == MDP_VIS_AFTER_DSP)
        tap_select_after(g_vis_reader_open ? previous : -1, g_keep_stream, [] { g_vis.release(); });
MDP_CATCH_VOID
}

int32_t mdp_host_vis_pcm(float* out, int32_t cap, int32_t source, mdp_vis_pcm* info) { MDP_TRY
    if (info) {
        *info = mdp_vis_pcm{};
        info->rg_scale = 1.0f;
    }
    if (!out || cap <= 0) return -1;
    open_stream();
    g_vis_reader_open = g_vis.is_valid();
    double now = -1.0;
    const bool have_clock = g_vis.is_valid() && g_vis->get_absolute_time(now);
    // Both readers use the same playhead. Sampling it again on fallback could cross a
    // playback tick and report a fictitious hole every time the tap had caught up.
    const double position = playback_control::get()->playback_get_position();
    if (have_clock && g_gain.observe(now, g_seeks)) {
        tap_output_reset(g_tap_clock, true);
        g_tap_anchor = {};
        g_tap_probe_at = 0;
        g_rd.have = false;
        g_rd.gap = true;
        g_tap_end = g_stream_end = -1;
        ++g_epoch;
        mdplay_timing("mdplay: output clock reset at %.3f s", now);
    }
    if (source == MDP_VIS_BEFORE_DSP) {
        const uint64_t tick = GetTickCount64();
        const int place = tap_place();
        if (place == 1) {
            start_capture();
            // A buffered DSP may go seconds without calling the writer while its
            // already queued tap PCM is still reaching the playhead.
            const int32_t n = read_tap(out, cap, info, tick, have_clock ? now : -1.0, position);
            if (n >= 0) return n;
        } else {
            stop_capture();
        }
        if (info && place == 2) info->flags |= MDP_VIS_TAP_LATE;
        if (info && place == 1) info->flags |= MDP_VIS_TAP_FIRST;
    }
    if (!have_clock) return 0;
    if (g_rd.rate == 0) {
        if (!g_vis->get_chunk_absolute(g_chunk, now > 0.02 ? now - 0.02 : 0, 0.01)) return 0;
        g_rd.rate = g_chunk.get_sample_rate();
        if (g_rd.rate == 0) return 0;
    }
    const uint32_t rate = g_rd.rate;
    const unsigned guess_ch = g_chunk.get_channels() ? g_chunk.get_channels() : 2;
    double begin = (g_after_seek || g_gain.restarting()) ? 0.0 : std::clamp(now - position, 0.0, std::max(0.0, now));
    if (g_tap_end >= 0.0) {
        if (!g_rd.have && !tap_new_stream_sample(position, g_tap_end, rate)) return 0;
        begin = std::max(begin, std::clamp(now + g_tap_end - position, 0.0, now));
    }
    const int64_t lead = static_cast<int64_t>(k_lead_s * rate);
    const int64_t back = static_cast<int64_t>(k_back_s * rate);
    const int64_t room = cap / static_cast<int64_t>(guess_ch);
    auto w = vis_plan(g_rd.have, g_rd.last_end, now, rate, lead, back, room, begin);
    if (w.restart && g_rd.have) ++g_epoch;
    const auto read = [&](const vis_window& window) {
        return window.frames > 0 && g_vis->get_chunk_absolute(g_chunk,
            static_cast<double>(window.start) / rate, static_cast<double>(window.frames) / rate);
    };
    if (w.frames <= 0) return 0;
    if (!read(w)) {
        auto recent = vis_plan(false, 0, now, rate, lead, back, room);
        if (recent.start <= w.start || !read(recent)) return 0;
        w = recent;
        g_rd.gap = true;
    }
    const uint32_t got_rate = g_chunk.get_sample_rate();
    const unsigned ch = g_chunk.get_channels();
    if (got_rate == 0 || ch == 0) return 0;
    if (got_rate != rate) {
        g_rd.rate = got_rate;
        g_rd.have = false;
        g_rd.gap = true;
        return 0;
    }
    const size_t n = g_chunk.get_sample_count();
    const size_t frames = std::min(n, static_cast<size_t>(cap) / ch);
    if (frames == 0) return 0;
    if (!g_playing.is_valid()) playback_control::get()->get_now_playing(g_playing);
    const double gain = g_gain.get(g_track, [&] {
        const double scale = g_playing.is_valid() ? mdplay_rg_config().query_scale(g_playing) : 1.0;
        mdplay_timing("mdplay: stream ReplayGain scale %.4f at position %.3f", scale, position);
        return scale;
    });
    vis_convert(g_chunk.get_data(), frames * ch, 1.0 / gain, out);
    g_rd.have = true;
    g_rd.last_end = w.start + static_cast<int64_t>(frames);
    const double start = static_cast<double>(w.start) / rate;
    if (source == MDP_VIS_BEFORE_DSP) {
        if (g_stream_end < 0 && tap_place() == 1)
            mdplay_timing("mdplay: tap fallback, stream audio at position %.3f", position);
        g_stream_end = std::max(0.0, position - now + static_cast<double>(g_rd.last_end) / rate);
    }
    if (info) {
        info->rate = rate;
        info->channels = ch;
        info->mask = g_chunk.get_channel_config();
        info->frames = static_cast<uint32_t>(frames);
        info->track = g_track;
        info->epoch = g_epoch;
        info->flags |= (g_rd.gap || w.gap) ? MDP_VIS_GAP : 0u;
        info->rg_scale = static_cast<float>(gain);
        info->track_time = std::max(0.0, position - (now - start));
    }
    g_rd.gap = false;
    if (!g_vis_logged) {
        g_vis_logged = true;
        mdplay_timing("mdplay: visualizer stream: %zu frames of %u channels at %u Hz from %.3f s, ReplayGain %.3f",
                      frames, ch, rate, start, gain);
    }
    return static_cast<int32_t>(frames);
MDP_CATCH(0)
}

void mdp_host_vis_close(void) { MDP_TRY
    g_vis_reader_open = false;
    // Keep the core's backlog while the pane is only away (minimized, paused). A new stream is
    // given nothing but newly decoded audio, which is the whole output buffer behind what plays:
    // the pane stood still that long after a restore (D-261). Unread, a stream costs no CPU. A
    // pane out of the layout lets it go, and so does a stop.
    if (!g_keep_stream && g_requested < 0) {
        if (g_vis.is_valid()) mdplay_timing("mdplay: visualizer stream let go");
        g_vis.release();
    }
    if (!tap_keep_paused(g_requested == MDP_VIS_BEFORE_DSP, playback_control::get()->is_paused()))
        stop_capture();
MDP_CATCH_VOID
}

void mdplay_vis_shutdown() {
    try {
        mdplay_vis_stop();
        g_chunk = audio_chunk_impl();
    } catch (...) {
    }
}
