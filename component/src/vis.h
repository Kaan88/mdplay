#pragma once
// vis.cpp's hooks for the rest of the shim; not part of the C ABI.
// Lets go of the visualisation stream (shutdown).
void mdplay_vis_shutdown();
// Playback and metadata notifications from the main thread (host.cpp).
void mdplay_vis_starting();
void mdplay_vis_order(const char* name);
void mdplay_vis_new_track(const metadb_handle_ptr& track);
void mdplay_vis_resumed();
void mdplay_vis_seek(double to);
void mdplay_vis_stop();
