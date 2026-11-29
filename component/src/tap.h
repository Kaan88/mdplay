#pragma once
// tap.cpp's ring and signals, shared with vis.cpp (the reader); not part of the C ABI (D-149).
#include <atomic>

// The tap's copies, written on the playback thread, read on the main thread.
extern tap_ring g_tap_ring;
// GetTickCount64 until which the tap copies (the reader moves it on with each read).
extern std::atomic<uint64_t> g_tap_wanted_until;
// GetTickCount64 of the last chunk the tap saw: it is in the chain and running.
extern std::atomic<uint64_t> g_tap_seen;
// "By playback order" ReplayGain means the track's gain (random, shuffled tracks), as the main
// thread last read the order.
extern std::atomic<bool> g_tap_rg_by_track;
// The tap's GUID, to find it in the DSP chain.
extern const GUID g_tap_guid;
