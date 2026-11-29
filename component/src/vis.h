#pragma once
// vis.cpp's hooks for the rest of the shim; not part of the C ABI.
// Lets go of the visualisation stream (shutdown).
void mdplay_vis_shutdown();
// From the play callbacks (main thread, host.cpp): a new track (its ReplayGain scale is read), a
// seek, a stop. Each starts the next read again (D-144).
void mdplay_vis_new_track(const metadb_handle_ptr& track);
void mdplay_vis_seek(double to);
void mdplay_vis_stop();
