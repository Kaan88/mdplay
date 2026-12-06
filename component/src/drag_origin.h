#pragma once

#include "mdplay_abi.h"
#include "pure.h"

// A source playlist becomes stale once. The same notification path is used by the shim and
// by its callback tests, which provide a recording implementation of the Rust ABI function.
template<class Find>
void notify_drag_origin_change(bool live, bool& unchanged, size_t changed, Find find) noexcept {
    if (invalidate_drag_origin(live, unchanged, changed, find)) {
        mdp_ui_event(MDP_EV_DRAG_ORIGIN, 0);
    }
}
