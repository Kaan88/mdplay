// The audio the visualizer analyses (D-141, D-144). Main thread only. After the DSP chain it is
// foobar2000's visualisation stream, read by timestamp from where the last read ended (D-140: the
// stream's clock is the position since the last start or seek, it holds about 3 s back, and reads
// of consecutive times join sample for sample), so every sample heard is read once. The stream is
// made at the first read and let go when mdplay says it is not shown; while it exists foobar2000
// keeps the last moments of what plays for it, and not otherwise. The ReplayGain scale of the
// playing track (applied before the chain, D-140) is divided out: the owner's loudness is before
// ReplayGain.
#include "stdafx.h"
#include "mdplay_abi.h"
#include "pure.h"
#include "vis.h"
#include "timing.h"
#include "shim_guards.h"
#include "tap.h"

static visualisation_stream::ptr g_vis;
// The first read of each stream is written to the timing log (MDPLAY_LOG_TIMING), so a testbed run
// can see the stream answer.
static bool g_vis_logged = false;

namespace {
struct reader {
    // A read was made since the stream's clock last started; where it ended, in frames.
    bool have = false;
    int64_t last_end = 0;
    // The stream's rate as last read; 0 before the first.
    uint32_t rate = 0;
    // Audio was missed: said with the next frames.
    bool gap = false;
    // Frames read since the clock last started: a read that fails before any is no gap (the
    // stream is still filling at a start).
    uint64_t delivered = 0;
};
reader g_rd;
uint32_t g_track = 1, g_epoch = 1;
double g_rg_scale = 1.0;
audio_chunk_impl g_chunk;

// A read starts this far before now (a first read, after a seek): enough for the analysis's window.
constexpr double k_lead_s = 0.2;
// A last read further back than this is not read on from (the stream holds about 3 s, D-140).
constexpr double k_back_s = 2.5;

// The ReplayGain scale foobar2000 applies to `track` before the DSP chain (D-140), with the source
// mode "by playback order" taken as foobar2000 takes it: the track's gain for random and shuffled
// tracks, the album's otherwise.
double rg_scale_of(const metadb_handle_ptr& track) {
    if (!track.is_valid()) return 1.0;
    t_replaygain_config cfg;
    replaygain_manager::get()->get_core_settings(cfg);
    if (cfg.m_source_mode == t_replaygain_config::source_mode_byPlaybackOrder) {
        auto pm = playlist_manager::get();
        const char* order = pm->playback_order_get_name(pm->playback_order_get_active());
        const bool by_track = order && (strstr(order, "Random") != nullptr ||
                                        strstr(order, "Shuffle (tracks)") != nullptr);
        g_tap_rg_by_track.store(by_track);
        cfg.m_source_mode =
            by_track ? t_replaygain_config::source_mode_track : t_replaygain_config::source_mode_album;
    }
    const double s = cfg.query_scale(track);
    return (s > 0 && s < 1e6) ? s : 1.0;
}
}  // namespace


// ---- before the DSP chain: the tap's ring (D-149) ----------------------------------------------
namespace {
uint32_t g_seeks = 0;
double g_seek_to = 0;
bool g_tap_drain = true;
uint64_t g_tap_last_read = 0;
tap_clock g_tap_clock;
uint32_t g_tap_from = 0;        // frames of the front chunk already taken
uint64_t g_tap_wait_since = 0;  // when a run began to wait for its event
uint32_t g_tap_epoch_out = 0;   // the epoch said to Rust: changes with each run taken up
// Where the tap is in the chain, read at most once a second: 0 not in it, 1 first, 2 later.
int g_tap_place = 0;
uint64_t g_tap_place_at = 0;

int tap_place(uint64_t now) {
    if (g_tap_place_at != 0 && now - g_tap_place_at < 1000) return g_tap_place;
    g_tap_place_at = now;
    g_tap_place = 0;
    dsp_chain_config_impl chain;
    dsp_config_manager::get()->get_core_settings(chain);
    for (t_size i = 0; i < chain.get_count(); ++i) {
        if (chain.get_item(i).get_owner() == g_tap_guid) {
            g_tap_place = i == 0 ? 1 : 2;
            break;
        }
    }
    return g_tap_place;
}

// The tap's audio heard by now into `out`, as `mdp_host_vis_pcm` gives the stream's.
int32_t read_tap(float* out, int32_t cap, mdp_vis_pcm* info, uint64_t now) {
    if (!g_tap_ring.ready()) g_tap_ring.reset_storage(size_t(1) << 20, 1024);
    g_tap_wanted_until.store(now + 2000, std::memory_order_release);
    bool gap = false;
    if (g_tap_drain || now - g_tap_last_read > 1000) {
        // Away (hidden, stopped, just chosen): what is in the ring is not for now.
        g_tap_ring.drain();
        g_tap_clock = tap_clock{};
        g_tap_from = 0;
        g_tap_drain = false;
        gap = g_tap_last_read != 0;
    }
    g_tap_last_read = now;
    const double pos = playback_control::get()->playback_get_position();
    size_t written = 0;
    const tap_head* first = nullptr;
    tap_head h0{};
    double t0 = 0;
    while (const tap_head* f = g_tap_ring.front()) {
        if (!tap_adopt(g_tap_clock, *f, g_seeks, g_track, g_seek_to)) {
            // Not heard yet (its seek or new track not told); after 3 s, taken up anyway.
            if (g_tap_wait_since == 0) g_tap_wait_since = now;
            if (now - g_tap_wait_since < 3000) break;
            g_tap_clock = tap_clock{};
            continue;
        }
        g_tap_wait_since = 0;
        if (first && (f->epoch != h0.epoch || f->rate != h0.rate || f->channels != h0.channels))
            break;  // another run or format: the next read
        if (f->channels == 0) {
            g_tap_ring.take(*f, 0, f->frames);
            continue;
        }
        const uint32_t n = tap_heard(g_tap_clock, *f, g_tap_from, pos);
        const size_t room = (static_cast<size_t>(cap) - written) / f->channels;
        const uint32_t k = static_cast<uint32_t>(n < room ? n : room);
        if (k == 0) break;
        if (!first) {
            first = f;
            h0 = *f;
            t0 = g_tap_clock.base + static_cast<double>(f->start + g_tap_from) / f->rate;
            gap = gap || f->gap;
            if (g_tap_clock.epoch != g_tap_epoch_out) {
                g_tap_epoch_out = g_tap_clock.epoch;
            }
        }
        const double inv = f->rg_scale > 0 ? 1.0 / f->rg_scale : 1.0;
        const uint64_t at = f->at + static_cast<uint64_t>(g_tap_from) * f->channels;
        for (size_t i = 0; i < static_cast<size_t>(k) * f->channels; ++i) {
            const double v = static_cast<double>(g_tap_ring.at(at + i)) * inv;
            out[written + i] = (v == v && v < 1e30 && v > -1e30) ? static_cast<float>(v) : 0.0f;
        }
        written += static_cast<size_t>(k) * f->channels;
        const uint32_t from = g_tap_from;
        g_tap_from = (from + k >= f->frames) ? 0 : from + k;
        g_tap_ring.take(*f, from, k);
        if (k < n) break;  // no more room
    }
    if (!first) return 0;
    const uint32_t frames = static_cast<uint32_t>(written / h0.channels);
    if (info) {
        info->rate = h0.rate;
        info->channels = h0.channels;
        info->mask = h0.mask;
        info->frames = frames;
        info->track = g_track;
        info->epoch = 0x80000000u | g_tap_epoch_out;
        info->flags = MDP_VIS_TAP | MDP_VIS_TAP_LIVE | (gap ? MDP_VIS_GAP : 0u);
        info->rg_scale = h0.rg_scale;
        info->track_time = t0;
    }
    return static_cast<int32_t>(frames);
}
}  // namespace
void mdplay_vis_new_track(const metadb_handle_ptr& track) {
    try {
        ++g_track;
        g_rg_scale = rg_scale_of(track);
    } catch (...) {
        g_rg_scale = 1.0;
    }
}

void mdplay_vis_seek(double to) {
    ++g_epoch;
    g_rd.have = false;
    ++g_seeks;
    g_seek_to = to;
}

void mdplay_vis_stop() {
    ++g_epoch;
    g_rd.have = false;
    g_tap_drain = true;
}

int32_t mdp_host_vis_pcm(float* out, int32_t cap, int32_t source, mdp_vis_pcm* info) { MDP_TRY
	if (info) {
		*info = mdp_vis_pcm{};
		info->rg_scale = 1.0f;
	}
	if (!out || cap <= 0) return -1;
	if (source == MDP_VIS_BEFORE_DSP) {
		// The tap when it is first in the chain and running (D-149); the stream otherwise, said.
		const uint64_t now = GetTickCount64();
		const int place = tap_place(now);
		const bool live = place == 1 && now - g_tap_seen.load(std::memory_order_relaxed) < 2000;
		if (live) {
			const int32_t n = read_tap(out, cap, info, now);
			if (info) info->flags |= MDP_VIS_TAP_LIVE;
			return n;
		}
		if (place == 1) g_tap_wanted_until.store(now + 2000, std::memory_order_release);
		g_tap_drain = true;
		if (info && place == 2) info->flags |= MDP_VIS_TAP_LATE;
	}
	if (!g_vis.is_valid()) {
		visualisation_manager::get()->create_stream(g_vis, visualisation_manager::KStreamFlagNewFFT);
		if (!g_vis.is_valid()) return 0;
		g_vis_logged = false;
	}
	double now = 0;
	if (!g_vis->get_absolute_time(now)) return 0;
	if (g_rd.rate == 0) {
		// The rate is not known before a first read: a moment of audio says it.
		if (!g_vis->get_chunk_absolute(g_chunk, now > 0.02 ? now - 0.02 : 0, 0.01)) return 0;
		g_rd.rate = g_chunk.get_sample_rate();
		if (g_rd.rate == 0) return 0;
	}
	const uint32_t rate = g_rd.rate;
	const unsigned guess_ch = g_chunk.get_channels() ? g_chunk.get_channels() : 2;
	const vis_window w = vis_plan(g_rd.have, g_rd.last_end, now, rate, static_cast<int64_t>(k_lead_s * rate),
	                              static_cast<int64_t>(k_back_s * rate), cap / static_cast<int64_t>(guess_ch));
	if (w.restart && g_rd.have) ++g_epoch;  // the clock went back with no seek said (a new start)
	if (w.gap) g_rd.gap = true;
	if (w.frames <= 0) return 0;
	if (!g_vis->get_chunk_absolute(g_chunk, static_cast<double>(w.start) / rate, static_cast<double>(w.frames) / rate)) {
		// Not there: a first read tries again at the next frame; a read on from the last is a gap.
		if (!w.restart) {
			g_rd.have = false;
			g_rd.gap = g_rd.delivered > 0;
		}
		return 0;
	}
	const uint32_t got_rate = g_chunk.get_sample_rate();
	const unsigned ch = g_chunk.get_channels();
	if (got_rate == 0 || ch == 0) return 0;
	if (got_rate != rate) {
		// A new rate: the plan was made in the old one's frames; read again by the new.
		g_rd.rate = got_rate;
		g_rd.have = false;
		return 0;
	}
	size_t n = g_chunk.get_sample_count();
	size_t skip = 0;
	if (n * ch > static_cast<size_t>(cap)) {
		skip = n - static_cast<size_t>(cap) / ch;
		g_rd.gap = true;
	}
	const size_t frames = n - skip;
	vis_convert(g_chunk.get_data() + skip * ch, frames * ch, 1.0 / g_rg_scale, out);
	if (w.restart) g_rd.delivered = 0;
	g_rd.delivered += frames;
	g_rd.have = true;
	g_rd.last_end = w.start + static_cast<int64_t>(n);
	if (info) {
		info->rate = rate;
		info->channels = ch;
		info->mask = g_chunk.get_channel_config();
		info->frames = static_cast<uint32_t>(frames);
		info->track = g_track;
		info->epoch = g_epoch;
		info->flags |= g_rd.gap ? MDP_VIS_GAP : 0u;
		info->rg_scale = static_cast<float>(g_rg_scale);
		const double first = static_cast<double>(w.start + static_cast<int64_t>(skip)) / rate;
		info->track_time = playback_control::get()->playback_get_position() - (now - first);
	}
	g_rd.gap = false;
	if (!g_vis_logged) {
		g_vis_logged = true;
		mdplay_timing("mdplay: visualizer stream: %zu frames of %u channels at %u Hz from %.3f s, ReplayGain %.3f",
		              frames, ch, rate, now, g_rg_scale);
	}
	return static_cast<int32_t>(frames);
MDP_CATCH(0)
}

void mdp_host_vis_close(void) { MDP_TRY
	if (g_vis.is_valid()) mdplay_timing("mdplay: visualizer stream let go");
	g_vis.release();
	// A stream made again reads on from here if its audio is still there (a pause), else marks a gap.
MDP_CATCH_VOID
}

void mdplay_vis_shutdown() {
	try {
		g_vis.release();
		g_chunk = audio_chunk_impl();
	} catch (...) {
	}
}
