#pragma once
// tap.cpp's ring and signals, shared with vis.cpp (the reader); not part of the C ABI.
#include <atomic>

extern tap_ring g_tap_ring;
extern std::atomic<bool> g_tap_capture;
extern std::atomic<uint64_t> g_tap_seen;
extern std::atomic<uint32_t> g_tap_flush;
extern std::atomic<bool> g_tap_rg_by_track;

extern const GUID g_tap_guid;

t_replaygain_config mdplay_rg_config();
