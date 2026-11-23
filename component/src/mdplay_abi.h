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
    MDP_EV_GROUPS    = 10,  // the groups mdp_host_pl_groups answered -2 for are ready: ask again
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
// ---- columns and album groups (Phase 3 slice 2a, D-017, D-018) --------------------------------
#define MDP_ROW_SCRIPTS_MAX 16      // scripts one mdp_host_pl_format_row call takes at most
#define MDP_CELL_MAX        1024    // bytes one formatted text may take in a row, its NUL included

// Formats `count` scripts (1..MDP_ROW_SCRIPTS_MAX) against item `index`, the item as context (so
// %list_index% works; compiled scripts are cached). `buf` receives the texts in script order, each
// followed by a NUL: "" for a NULL script, one that does not compile or one that formats empty.
// Each text is cut at a UTF-8 boundary to MDP_CELL_MAX - 1 bytes, and to what leaves room for the
// NULs after it; a text never holds a NUL. Unlike the other buffer calls it returns the bytes
// written with every NUL included (so at least `count`), or -1: no such item, `scripts` or `buf`
// NULL, `count` out of range, or `cap` < `count`. One call per row: one handle lookup, then one run
// per script.
int32_t mdp_host_pl_format_row(int32_t index, const char* const* scripts, int32_t count,
                               char* buf, int32_t cap);

// The active playlist's album groups by `script`: item 0 starts a group, and item i starts one when
// `script` formatted from its own static info differs from item i-1's. Returns the number of groups
// and writes the first `cap` start indices, ascending, to `starts` (`starts` NULL or `cap` <= 0
// asks the count only). The first call after a playlist change, or with another script than the
// last call, builds them: on the main thread before returning when the playlist is small enough,
// otherwise on a worker, and then it returns -2 until MDP_EV_GROUPS says they are ready (a playlist
// change on the way cancels the build, and its MDP_EV_PLAYLIST is the signal instead; a change of
// item info only, while a build runs, lets it finish and MDP_EV_GROUPS then asks again). -1: no
// groups (a NULL or empty script, one that does not compile, a build that failed); asked again
// after the next playlist change. 0: an empty playlist, or none active. Calling it again before a
// change reads the groups built, it does not build again.
int32_t mdp_host_pl_groups(const char* script, int32_t* starts, int32_t cap);

// The text a group header shows: `script` formatted for item `index` exactly as the group key is
// (static info, no playlist or playback fields), so the header always reads as its key. Cut at a
// UTF-8 boundary to cap - 1 bytes and NUL-terminated; returns the bytes written without the NUL, or
// -1 (no such item, NULL script or buf, cap <= 0, a script that does not compile).
int32_t mdp_host_pl_group_text(int32_t index, const char* script, char* buf, int32_t cap);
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
