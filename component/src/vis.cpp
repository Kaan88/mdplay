// The visualisation stream mdplay's own spectrum and peak meter draw from (Phase 4, D-040). Main
// thread only. The stream is made at the first read and let go when mdplay says it is not shown;
// while it exists foobar2000 keeps the last moments of what plays for it, and not otherwise.
#include "stdafx.h"
#include "mdplay_abi.h"
#include "pure.h"
#include "vis.h"
#include "timing.h"

#define MDP_TRY try {
#define MDP_CATCH(dflt) } catch (std::exception const& e) { console::complain("mdplay", e); return dflt; } catch (...) { return dflt; }
#define MDP_CATCH_VOID } catch (std::exception const& e) { console::complain("mdplay", e); } catch (...) {}

static visualisation_stream::ptr g_vis;
// The first read of each stream is written to the timing log (MDPLAY_LOG_TIMING), so a testbed run
// can see the stream answer.
static bool g_vis_logged = false;

int32_t mdp_host_vis_read(float* bins, int32_t cap, float* peaks, uint32_t* rate) { MDP_TRY
	if (!bins || !peaks || !rate || cap <= 0) return 0;
	peaks[0] = peaks[1] = 0.0f;
	*rate = 0;
	if (!g_vis.is_valid()) {
		visualisation_manager::get()->create_stream(g_vis, visualisation_manager::KStreamFlagNewFFT);
		if (!g_vis.is_valid()) return 0;
		g_vis_logged = false;
	}
	double now = 0;
	if (!g_vis->get_absolute_time(now)) return 0;
	audio_chunk_impl spectrum;
	if (!g_vis->get_spectrum_absolute(spectrum, now, MDP_VIS_FFT)) return 0;
	const unsigned sr = spectrum.get_sample_rate();
	if (sr == 0) return 0;
	const size_t n = vis_bins(spectrum.get_data(), spectrum.get_sample_count(), spectrum.get_channels(),
	                          bins, static_cast<size_t>(cap));
	// The peaks of the last moment, ending now.
	audio_chunk_impl pcm;
	if (g_vis->get_chunk_absolute(pcm, now - MDP_VIS_PEAK_S, MDP_VIS_PEAK_S))
		vis_peaks(pcm.get_data(), pcm.get_sample_count(), pcm.get_channels(), peaks);
	*rate = sr;
	if (!g_vis_logged) {
		g_vis_logged = true;
		mdplay_timing("mdplay: spectrum stream: %zu bins at %u Hz, peaks %.3f %.3f", n, sr, peaks[0], peaks[1]);
	}
	return static_cast<int32_t>(n);
MDP_CATCH(0)
}

void mdp_host_vis_close(void) { MDP_TRY
	if (g_vis.is_valid()) mdplay_timing("mdplay: spectrum stream let go");
	g_vis.release();
MDP_CATCH_VOID
}

void mdplay_vis_shutdown() {
	try {
		g_vis.release();
	} catch (...) {
	}
}
