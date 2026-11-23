#pragma once
// The C ABI between the C++ shim (this component) and the Rust UI staticlib (ui-rs/).
// Strings are UTF-8, NUL-terminated. Every function is called on foobar2000's main thread only.
// Functions that fill a buffer return the number of bytes written (excluding the NUL) or -1.
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef int32_t (__stdcall *mdp_hook_proc)(void* hwnd, uint32_t msg, uintptr_t wp, intptr_t lp, intptr_t* ret);

// ---- implemented by Rust (ui-rs/src/lib.rs), called by the shim ----------------------------
void*   mdp_ui_init(mdp_hook_proc hook, uint32_t flags);   // creates the main window, returns its HWND (NULL on failure)
void    mdp_ui_shutdown(void);                              // saves placement, destroys the window
void    mdp_ui_activate(void);
void    mdp_ui_hide(void);
int32_t mdp_ui_is_visible(void);
void    mdp_ui_override_status(const char* text);           // NULL reverts
void    mdp_ui_show_now_playing(void);

enum mdp_event {
    MDP_EV_NEW_TRACK = 1,
    MDP_EV_STOP      = 2,   // value: stop reason (0 user, 1 eof, 2 starting another)
    MDP_EV_PAUSE     = 3,   // value: 1 paused, 0 resumed
    MDP_EV_SEEK      = 4,   // value: seconds
    MDP_EV_TIME      = 5,   // value: seconds
    MDP_EV_VOLUME    = 6,   // value: dB
    MDP_EV_ORDER     = 7,   // value: new index
    MDP_EV_PLAYLIST  = 8,   // the active playlist's items changed: re-read and re-format the rows
    MDP_EV_SELECTION = 9,   // the active playlist's selection or focus changed
};
void    mdp_ui_event(int32_t kind, double value);

// ---- implemented by the shim (component/src/host.cpp), called by Rust ----------------------
enum mdp_pb_cmd { MDP_PB_STOP = 0, MDP_PB_PLAY = 1, MDP_PB_PAUSE = 2, MDP_PB_PREV = 3, MDP_PB_NEXT = 4, MDP_PB_RANDOM = 5 };
void    mdp_host_pb_command(int32_t cmd);
int32_t mdp_host_pb_state(void);                            // bit0 playing, bit1 paused, bit2 seekable
double  mdp_host_pb_position(void);
double  mdp_host_pb_length(void);
void    mdp_host_pb_seek(double seconds);
float   mdp_host_volume_get(void);                          // dB, -100..0
void    mdp_host_volume_set(float db);

int32_t mdp_host_order_count(void);
int32_t mdp_host_order_name(int32_t index, char* buf, int32_t cap);
int32_t mdp_host_order_get(void);
void    mdp_host_order_set(int32_t index);

// Formats `script` against the now-playing track (compiled scripts are cached). -1: nothing playing.
int32_t mdp_host_format_playing(const char* script, char* buf, int32_t cap);

// ---- the active playlist (the playlist view) -----------------------------------------------
// Read index by index, so the view asks only for the rows it draws. A playlist item's text is
// formatted with that item as the context, which is what gives %list_index% and friends.
int32_t mdp_host_pl_count(void);                            // items in the active playlist, 0 if none
int32_t mdp_host_pl_focus(void);                            // the focused item, -1 when none
int32_t mdp_host_pl_playing(void);                          // the item playing in the active playlist, -1
// Formats `script` against item `index` (compiled scripts are cached). -1: no such item.
int32_t mdp_host_pl_format_item(const char* script, int32_t index, char* buf, int32_t cap);
// One byte per item, 1 selected / 0 not, for up to `cap` items from `first`; returns the active
// playlist's item count (-1 on failure). The view reads only the window it shows.
int32_t mdp_host_pl_selection(int32_t first, uint8_t* buf, int32_t cap);
// Selects item `index` alone, focuses it and makes foobar2000 show it; plays it.
void    mdp_host_pl_select(int32_t index);
void    mdp_host_pl_play(int32_t index);

enum mdp_cmd { MDP_CMD_PREFERENCES = 0, MDP_CMD_EXIT = 1, MDP_CMD_SWITCH_DEFAULT_UI = 2 };
void    mdp_host_cmd(int32_t cmd);
int32_t mdp_host_key(uint32_t vk);                          // 1 if a foobar2000 keyboard shortcut handled it

int32_t mdp_host_cfg_get(char* buf, int32_t cap);           // persisted window placement string
void    mdp_host_cfg_set(const char* value);

// ---- the layout text (Phase 2 slice 2, D-015): its own cfg_var, not the placement above --------
int32_t mdp_host_layout_get(char* buf, int32_t cap);        // the stored tree, "" when none
void    mdp_host_layout_set(const char* value);             // called when a drag ends or a tab changes

void    mdp_host_log(const char* text);                     // foobar2000 console
void    mdp_host_shutdown(void);                            // releases cached service refs (call after mdp_ui_shutdown)

#ifdef __cplusplus
}
#endif
