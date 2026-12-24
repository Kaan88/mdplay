#pragma once
// The C ABI between the C++ shim (this component) and the Rust UI staticlib (ui-rs/).
// Strings are UTF-8, NUL-terminated. Every function is called on foobar2000's main thread only,
// except the worker calls below and mdp_ui_art_decode, which the shim calls on its art worker (see its comment).
// Functions that fill a buffer return the number of bytes written (excluding the NUL) or -1.
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef int32_t (__stdcall *mdp_hook_proc)(void* hwnd, uint32_t msg, uintptr_t wp, intptr_t lp, intptr_t* ret);

// ---- implemented by Rust (ui-rs/src/lib.rs), called by the shim ----------------------------
void*   mdp_ui_init(mdp_hook_proc hook, uint32_t flags);   // creates the main window, returns its HWND (NULL on failure)
int32_t mdp_ui_ready(void);                                // once the shim has set the hosted elements' parent
void    mdp_ui_host_initialized(void);                     // initquit::on_init, after the host owns its window
void    mdp_ui_shutdown(void);                              // saves placement, destroys the window
void    mdp_ui_activate(void);
void    mdp_ui_hide(void);
int32_t mdp_ui_is_visible(void);
void    mdp_ui_override_status(const char* text);           // NULL reverts
void    mdp_ui_show_now_playing(void);                      // the playing playlist made active, its row shown (D-050)
// Called by the shim ON ITS WORKER THREAD (not the main thread): decode `len` bytes of a picture
// and fit it inside size x size into `out` (cap >= size*size*4), RGBA straight alpha, packed rows.
// Returns 1 and sets *w, *h; 0 for no art. Thread-safe: no globals, no host calls, no window.
int32_t mdp_ui_art_decode(const uint8_t* bytes, size_t len, int32_t size,
                          uint8_t* out, size_t cap, int32_t* w, int32_t* h);

// On success, invokes mdp_ui_work once on a core-managed worker, then posts EV_LYRICS.
int32_t mdp_host_start_work(void* job);
void mdp_ui_work(void* job);
// Worker only. GET returns byte count or -1. The shim owns the 10 second deadline.
int32_t mdp_host_http_get(const void* token, const char* url, const char* agent, uint8_t* data, int32_t cap, int32_t* status_rate);
// Optional status_rate[4] receives HTTP status, remaining, reset-in and retry-after seconds.
// Worker only. List 0 = recordings, 1 = release groups. No caller-supplied URL.
int32_t mdp_host_popularity(const void* token, const char* agent, const char* artist, int32_t list,
    const uint8_t* secret, int32_t length, uint8_t* data, int32_t cap, int32_t* status_rate);
// Component bits 1 = Playback Statistics, 2 = Scrobbler. Commands 0..5 rate one row,
// 6 and 7 love or unlove the playing handle. No selection changes.
int32_t mdp_host_extensions(void);
int32_t mdp_host_track_command(int32_t row, int32_t command);
int32_t mdp_host_tf_valid(const char* script);
int32_t mdp_ui_http_live(const void* token); // borrowed only during GET
void mdp_host_http_cancel(const void* token); // main thread
int32_t mdp_host_offsets_get(char* buf, int32_t cap);
void mdp_host_offsets_set(const char* text);
// The ListenBrainz token, kept encrypted for the Windows user. get: 0 when there is none or it
// cannot be read here. set: "" forgets it; 0 when it could not be encrypted, and none is kept.
int32_t mdp_host_token_get(char* buf, int32_t cap);
int32_t mdp_host_token_set(const char* text);

enum mdp_event {
    MDP_EV_LYRICS = 19, // worker completed
    MDP_EV_READY = 20, // main loop after init
    MDP_EV_NEW_TRACK = 1,
    MDP_EV_STOP      = 2,   // value: stop reason (0 user, 1 eof, 2 starting another)
    MDP_EV_PAUSE     = 3,   // value: 1 paused, 0 resumed
    MDP_EV_SEEK      = 4,   // value: seconds
    MDP_EV_TIME      = 5,   // value: seconds
    MDP_EV_VOLUME    = 6,   // value: dB
    MDP_EV_ORDER     = 7,   // value: new index
    MDP_EV_PLAYLIST  = 8,   // the active playlist's items changed: re-read and re-format the rows.
                            // value: 0 the items themselves changed (added, removed, reordered,
                            // replaced, another playlist); 1 only their info changed (a tag or
                            // statistics write, the info read after an add)
    MDP_EV_SELECTION = 9,   // the active playlist's selection (value 0) or only its focus (1) changed
    MDP_EV_GROUPS    = 10,  // the groups mdp_host_pl_groups answered -2 for are ready: ask again
    MDP_EV_ART       = 11,  // one or more art jobs finished (or were dropped): ask
                            // mdp_host_art_take for each pending id. MDP_EV_ART_RETRYABLE
                            // drains results without immediately requesting the failed cover.
    MDP_EV_PLAYLISTS = 12,  // the playlists changed: one made, removed, renamed, moved, locked or
                            // unlocked, another made active, or items added to or removed from
                            // any of them. value unused (0)
    MDP_EV_DUI_ACTIVATE = 13, // a hosted element asked to be shown (D-039): value is its handle.
                              // Sent from foobar2000's main loop, never inside an mdp_host call
    MDP_EV_TRACK_INFO = 14, // the playing item's info changed (a tag or statistics write, a stream
                            // title): re-read what is drawn; the item itself is the same one, so
                            // nothing follows it (D-050). value unused (0)
    MDP_EV_STATUS_TOTAL = 15, // a worker completed: read the current count and duration again
    MDP_EV_STATUS_FLAGS = 16, // Stop after current configuration changed
    MDP_EV_QUEUE = 17,      // foobar2000's playback queue changed (playback_queue_callback): read
                            // the queue marks again (D-085). value unused (0)
    MDP_EV_DRAG_ORIGIN = 18, // the outgoing drag's original playlist was edited or removed
};
// MDP_EV_SELECTION's value when only the focus moved (the cursor following playback).
#define MDP_EV_SELECTION_FOCUS 1
#define MDP_EV_ART_RETRYABLE 1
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
// As above, but uses the status editor's own draft and fallback cache slots.
int32_t mdp_host_format_status(const char* script, int32_t fallback, char* buf, int32_t cap);
// As above, with a slot of its own for the window title's script (0) and the icon's tooltip's (1).
int32_t mdp_host_format_own(const char* script, int32_t slot, char* buf, int32_t cap);

// ---- the active playlist (the playlist view) -----------------------------------------------
// Read index by index, so the view asks only for the rows it draws. A playlist item's text is
// formatted with that item as the context, which is what gives %list_index% and friends.
void    mdp_host_watch_playlists(void);                     // subscribe before the initial playlist snapshot
int32_t mdp_host_pl_count(void);                            // items in the active playlist, 0 if none
int32_t mdp_host_pl_focus(void);                            // the focused item, -1 when none
int32_t mdp_host_pl_playing(void);                          // the item playing in the active playlist, -1
// For the status bar, not the paint path: 1 for a selection of two or more, 0 for the whole
// active playlist, -1 for no active playlist or failure. The count is immediate; seconds is
// -1 until the total is ready (or on failure). A large total runs on a worker.
int32_t mdp_host_status_total(int32_t* count, double* seconds);
// Bit 0: the active playlist has a lock; bit 1: Stop after current is on.
uint32_t mdp_host_status_flags(void);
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
// asks the count only), and when `blank` is not NULL one byte per group to it, 1 where the group's
// key formatted empty (a stream, an untagged file: the view draws no header for it, D-060), else 0. The first call after a playlist change, or with another script than the
// last call, builds them: on the main thread before returning when the playlist is small enough,
// otherwise on a worker, and then it returns -2 until MDP_EV_GROUPS says they are ready (a playlist
// change on the way cancels the build, and its MDP_EV_PLAYLIST is the signal instead; a change of
// item info only, while a build runs, lets it finish and MDP_EV_GROUPS then asks again). -1: no
// groups (a NULL or empty script, one that does not compile, a build that failed); asked again
// after the next playlist change. 0: an empty playlist, or none active. Calling it again before a
// change reads the groups built, it does not build again.
// Two levels (D-190): `script` may hold a second script after one MDP_GROUP_SEP byte, the subgroup
// key. An item then starts a run when either key differs from the item before it, the starts are the
// runs', and each `blank` byte holds bits: MDP_GROUP_BLANK the group key formatted empty,
// MDP_GROUP_SUB_ONLY the run continues the group before it (only the subgroup key changed),
// MDP_GROUP_SUB_BLANK the subgroup key formatted empty. With no separator the byte is 0 or 1 as
// before. A subgroup script that is empty or does not compile is no second level.
#define MDP_GROUP_SEP       ''
#define MDP_GROUP_BLANK     1
#define MDP_GROUP_SUB_ONLY  2
#define MDP_GROUP_SUB_BLANK 4
int32_t mdp_host_pl_groups(const char* script, int32_t* starts, uint8_t* blank, int32_t cap);

// The text a group header shows: `script` formatted for item `index` exactly as the group key is
// (static info, no playlist or playback fields), so the header always reads as its key. Cut at a
// UTF-8 boundary to cap - 1 bytes and NUL-terminated; returns the bytes written without the NUL, or
// -1 (no such item, NULL script or buf, cap <= 0, a script that does not compile).
int32_t mdp_host_pl_group_text(int32_t index, const char* script, char* buf, int32_t cap);
// One byte per item, 1 selected / 0 not, for up to `cap` items from `first`; returns the active
// playlist's item count (-1 on failure). The view reads only the window it shows.
// `selected` optionally receives 1 if the focused row is the playlist's sole selection, else 0.
int32_t mdp_host_pl_selection(int32_t first, uint8_t* buf, int32_t cap, uint8_t* selected);
// The active playlist's selection, packed with item zero at the low bit of word zero.
// Returns the active item count. The caller retries on the next change if the buffer no longer fits.
int32_t mdp_host_pl_selection_mask(uint64_t* words, int32_t cap);
// Selects item `index` alone, focuses it and makes foobar2000 show it.
void    mdp_host_pl_select(int32_t index);
// Make the items `first .. first + count - 1` the whole selection and focus one of them, in one
// call: Shift with the list keys and a Shift click (D-052). `count` is clamped to the end
// of the playlist; an out-of-range `first` or a nonpositive `count` does nothing. `focus`
// is used when it is inside the clamped range and `first` when it is not.
void    mdp_host_pl_select_range(int32_t first, int32_t count, int32_t focus);
void    mdp_host_pl_play(int32_t index);

// ---- the column header (D-058) ----------------------------------------------------------------
// Sorts the active playlist by `script` (a column's sort script, formatted from each item's own
// info as metadb_handle_list_helper sorts), ascending, or descending when `descending` != 0, as one
// undo step. The sort is stable, so items that format the same keep their order. 1 sorted (an order
// that is the one it had changes nothing and leaves no undo step); 0 nothing to sort (no active
// playlist, fewer than two items); -1 refused: the playlist is locked against reordering (checked
// first: nothing changes, no undo step), or foobar2000 refused the reorder itself (the undo step
// taken before it stays, and restores the same order); -2 failed (a NULL or empty script, one that
// does not compile, an exception).
int32_t mdp_host_pl_sort(const char* script, int32_t descending);

// ---- editing the playlist (D-085) --------------------------------------------------------------
// Changes the selection of items `first .. first + count - 1` (clamped to the playlist's end) as
// Default UI's list does with Ctrl and Shift: MDP_SEL_REPLACE makes the range the whole selection,
// MDP_SEL_ADD selects it and keeps the rest, MDP_SEL_TOGGLE selects it when none of it is selected
// and clears it otherwise, keeping the rest. Then `focus` gets the focus (the range's first item
// when `focus` is outside it), or the focus stays where it is when `focus` < 0. An out-of-range
// `first`, a nonpositive `count`, an unknown mode or no active playlist: nothing changes.
enum mdp_sel_mode { MDP_SEL_REPLACE = 0, MDP_SEL_ADD = 1, MDP_SEL_TOGGLE = 2 };
void    mdp_host_pl_select_mod(int32_t first, int32_t count, int32_t mode, int32_t focus);
// Removes the active playlist's selection (crop != 0: everything but the selection) as one undo
// step. 1 removed; 0 nothing to remove (no active playlist, nothing selected, a crop of everything);
// -1 refused: the playlist is locked against removing items (checked first: no undo step); -2 an
// error inside foobar2000 (an exception the shim caught).
int32_t mdp_host_pl_remove(int32_t crop);
// Puts the active playlist's selection on the Windows clipboard in foobar2000's own item format
// (ole_interaction::create_dataobject: it pastes into other playlists, other UIs and Explorer);
// with `cut` != 0 the selection is then removed as one undo step. 1 done; 0 nothing selected (or
// no active playlist); -1 a cut refused because the playlist is locked against removing items
// (checked first: nothing copied); -2 the clipboard could not be set, or an error inside
// foobar2000.
int32_t mdp_host_pl_copy(int32_t cut);
// Rows dragged out of mdplay (D-200). Begins a drag of the active playlist's selection: `*obj` gets
// foobar2000's own data object of the selected items (ole_interaction::create_dataobject, as the
// clipboard's copy), held by the shim until mdp_host_pl_drag_done (the caller takes no reference);
// `*effects` reports the source playlist's capabilities: Copy, and Move when unlocked. The
// window offers Move only for an explicit Shift-drag (D-205). The items and their places are kept
// for the move. 1 begun; 0 nothing selected (or no active playlist); -2 a foobar2000 error.
int32_t mdp_host_pl_drag_begin(void** obj, uint32_t* effects);
// A Shift-held release before the target's Drop, while the captured rows are still held.
void mdp_host_pl_drag_released(void);
// The drag begun by mdp_host_pl_drag_begin ended; `moved` != 0 when its target moved the items
// (DROPEFFECT_MOVE). If the source playlist still has the same rows at their original positions,
// removes the entire captured selection with one undo step. Forgets the drag either way.
// 1 removed; 0 cancelled, copied, or source became stale; -1 refused; -2 an error in foobar2000.
int32_t mdp_host_pl_drag_done(int32_t moved);
// Accept foobar2000's native track data on an incoming OLE copy, preserving subsongs and streams.
// The caller owns the IDataObject reference for the duration of each call.
int32_t mdp_host_pl_drop_native_probe(void* obj);
int32_t mdp_host_pl_drop_native(void* obj, int32_t to);
// 1 when the clipboard holds something foobar2000 can read as items (its own format, files,
// locations), else 0. Opens the clipboard; called when the playlist's menu is built.
int32_t mdp_host_pl_can_paste(void);
// Pastes what the clipboard holds into the active playlist after its focused item (at the end
// when nothing is focused), as Columns UI does. foobar2000 reads it (at once for its own format,
// in the background for files, with its own progress dialog); the items then go in as one undo
// step, selected, the first focused, if that playlist is still there and takes adds. 1 started;
// 0 nothing to paste (no active playlist, nothing readable on the clipboard); -1 refused: the
// playlist is locked against adding items; -2 an error inside foobar2000.
int32_t mdp_host_pl_paste(void);
// The active playlist's undo (redo != 0: redo), foobar2000's own. 1 when a step was restored.
int32_t mdp_host_pl_undo(int32_t redo);
// The playback queue's entries that are items of the active playlist, in queue order: each one's
// item into `items` and its place in the queue (0 is next) into `places`, the first `cap` of them
// (`cap` <= 0 or NULL arrays: the count only). Returns how many there are; 0 for none or failure.
int32_t mdp_host_pl_queue(int32_t* items, int32_t* places, int32_t cap);

// ---- dragging in the playlist (Phase 3, D-036) ----------------------------------------------
// Moves the active playlist's selection, in its order, to before item `to` as the list is now
// (`to` == the item count: to the end), as one undo step; the selection and focus stay with the
// items. 1 when the order changed; 0 when there is nothing to do (no active playlist, nothing
// selected, `to` < 0 or past the end, a drop that leaves the order as it is); -1 on failure (the
// playlist is locked, an exception).
int32_t mdp_host_pl_move_selection(int32_t to);

// Adds `count` paths (UTF-8, each NUL-terminated, one after another in `paths`: files or folders,
// as Explorer drops them) to the active playlist before item `to` (clamped to its end). foobar2000
// reads them in the background, through its own filter (its sorting, its masks, its progress
// dialog for a long add); when that ends the items go into the playlist that was active at the
// call, if it is still there and not locked against adds, as one undo step, selected and the first focused. 1 when the add was
// started; 0 for nothing to add (no active playlist, count <= 0, NULL paths); -1 on failure.
int32_t mdp_host_pl_add_paths(const char* paths, int32_t count, int32_t to);

// ---- the playlists: the tabs and the manager (Phase 3, D-037) ------------------------------
// Playlists by index, in foobar2000's order, read whole when MDP_EV_PLAYLISTS says they changed.
// Every call takes an index as it is now; an index out of range does nothing (0, or -1 to read).
enum mdp_pls_lock {
    MDP_PLS_NO_RENAME = 1,  // locked against a rename
    MDP_PLS_NO_REMOVE = 2,  // locked against removal
    MDP_PLS_NO_ADD    = 4,  // locked against adding items
    MDP_PLS_LOCKED    = 8,  // a component's playlist_lock is on it, whatever it filters (D-080)
};
int32_t  mdp_host_pls_count(void);                          // playlists, 0 if none
int32_t  mdp_host_pls_active(void);                         // the active one, -1 when none
int32_t  mdp_host_pls_playing(void);                        // the one playback takes items from, -1
// Playlist `i`'s name, cut to cap - 1 bytes (the UI reads a cut sequence as U+FFFD) and
// NUL-terminated; the bytes
// written without the NUL, or -1 (no such playlist, NULL buf, cap <= 0).
int32_t  mdp_host_pls_name(int32_t i, char* buf, int32_t cap);
int32_t  mdp_host_pls_items(int32_t i);                     // its item count, -1 for no such playlist
uint32_t mdp_host_pls_locks(int32_t i);                     // mdp_pls_lock bits, 0 for none or no such
void     mdp_host_pls_activate(int32_t i);                  // makes it the active playlist
// Makes a playlist named as foobar2000 names a new one ("New Playlist", then "New Playlist (2)"...)
// before playlist `at` (< 0 or past the end: at the end) and makes it active. Its index, or -1.
int32_t  mdp_host_pls_create(int32_t at);
// Renames playlist `i` to `name` (UTF-8). 1 renamed; 0 nothing to do (no such playlist, a NULL or
// empty name, the name it has); -1 refused (locked against renames, a failure).
int32_t  mdp_host_pls_rename(int32_t i, const char* name);
// Removes playlist `i` as Default UI does when asked to by the user: another one becomes active,
// and the only playlist, or one locked against removal, stays (foobar2000 beeps). 1 removed, 0 not.
int32_t  mdp_host_pls_remove(int32_t i);
// Moves playlist `from` to before playlist `to` as the list is now (`to` == the count: to the end).
// 1 when the order changed; 0 when there is nothing to do (an index out of range, the same place).
int32_t  mdp_host_pls_move(int32_t from, int32_t to);
// Adds copies of the active playlist's selection, in its order, to the end of playlist `target`,
// as one undo step there; they are its selection afterwards, the first focused, and the active
// playlist is left as it is. 1 added; 0 nothing to add (no active playlist, nothing selected,
// `target` the active one or out of range); -1 refused (locked against adds, a failure).
int32_t  mdp_host_pls_send(int32_t target);

// ---- the playlists' right-click menu (D-080) ------------------------------------------------
// What Default UI's tabs and playlist manager offer beyond rename, remove and new, for mdplay to
// draw: the playlist's contents menu, its lock, the removed playlists, saving and loading.
#define MDP_PLS_RECYCLED_MAX 64  // removed playlists listed at most

// The context menu of every item of playlist `i`, as Default UI's tabs and manager build it
// ("<name> contents": contextmenu_manager::init_context_ex with caller_playlist_manager, so other
// components' items for a playlist are in it), into the kept slot, rows and generation of
// mdp_host_ctx_build, releasing whatever was kept; read with mdp_host_ctx_row, run with
// mdp_host_ctx_run, closed with mdp_host_ctx_close. `view` as there. The row count; 0 for none (no
// such playlist, no items, no rows): nothing is kept; -1 on failure or a NULL `gen`. Runs other
// components' code.
int32_t mdp_host_pls_ctx_build(int32_t i, int32_t view, uint32_t* gen);
// The name of the lock on playlist `i` (playlist_lock::get_lock_name), cut at a UTF-8 boundary to
// cap - 1 bytes and NUL-terminated: the bytes without the NUL, or -1 (no lock, no such playlist,
// NULL buf, cap <= 0). Runs the lock's code.
int32_t mdp_host_pls_lock_name(int32_t i, char* buf, int32_t cap);
// Asks the lock on playlist `i` to show its own interface (playlist_lock::show_ui). 1 when it says
// it did, 0 otherwise. Runs the lock's code, which may be modal.
int32_t mdp_host_pls_lock_show(int32_t i);
// The removed playlists foobar2000 keeps (playlist_manager_v3's recycler), in its order, at most
// MDP_PLS_RECYCLED_MAX.
int32_t mdp_host_pls_recycled_count(void);
// Removed playlist `i`: its id (foobar2000's, kept while the entry is) and its name, cut and
// NUL-terminated as above; the bytes without the NUL, or -1 (no such entry, a NULL pointer, cap <= 0).
int32_t mdp_host_pls_recycled(int32_t i, uint32_t* id, char* buf, int32_t cap);
// Restores the removed playlist whose id is `id`, as Default UI's Restore does. 1 when one was
// restored, 0 when no entry has that id (any more).
int32_t mdp_host_pls_restore(uint32_t id);
// Forgets every removed playlist (Default UI's Restore > Clear history).
void    mdp_host_pls_recycled_clear(void);
// Saves playlist `i`'s items to a playlist file through foobar2000's own dialog (the context
// command "Save as playlist..." over them). 1 when the command ran, 0 for an empty or no playlist.
// Modal.
int32_t mdp_host_pls_save(int32_t i);
// foobar2000's own File > Save all playlists... and File > Load playlist... 1 when the command ran.
// Modal.
int32_t mdp_host_pls_save_all(void);
int32_t mdp_host_pls_load(void);

// ---- the playlist's right-click menu (Phase 3 slice 2b, D-020) ------------------------------
// Built from contextmenu_manager for the active playlist's selection and drawn by mdplay. The shim
// keeps the one menu last built (its manager and a copied table of rows) until mdp_host_ctx_run or
// mdp_host_ctx_close with its generation, the next mdp_host_ctx_build or mdp_host_shutdown,
// whichever comes first. Each build has a new generation (never 0); a run or close carrying any
// other generation does nothing, so a request meant for an older menu never acts on a newer one.
#define MDP_CTX_ROWS_MAX  4096  // rows one menu has at most; the walk stops adding rows there
#define MDP_CTX_DEPTH_MAX 16    // a popup this deep is listed with no children
#define MDP_CTX_LABEL_MAX 512   // bytes one label may take, its NUL included

enum mdp_ctx_kind { MDP_CTX_COMMAND = 0, MDP_CTX_POPUP = 1, MDP_CTX_SEPARATOR = 2 };
enum mdp_ctx_flag { MDP_CTX_CHECKED = 1, MDP_CTX_DISABLED = 2, MDP_CTX_RADIO = 4 };
enum mdp_ctx_view { MDP_CTX_REDUCED = 0, MDP_CTX_FULL = 1 };

// The selection a right-click makes, as Default UI's list does, checked in this order:
// `count` == 0: nothing is selected and the focus stays, whatever `first` is and also on an empty
// playlist. Otherwise, `first` < 0, `count` < 0, `first` >= the item count or `count` > the item
// count - `first` (no active playlist included) changes nothing. Otherwise: if every item of
// [first, first + count) is selected the selection stays, else it becomes exactly that range;
// either way `first` gets the focus. Raises MDP_EV_SELECTION inside the call when the selection
// or focus changes.
void    mdp_host_pl_context_select(int32_t first, int32_t count);

// Builds the menu for the active playlist's selection as it is now (MDP_CTX_FULL: Shift's full
// menu; anything else the reduced one; shortcuts shown), releasing the one built before. Runs
// other components' code. Returns the number of rows; 0 for none (no active playlist, no root, a
// root with no rows): nothing is kept; -1 on failure or a NULL `gen`: nothing is kept. `*gen` is
// the kept menu's generation, 0 when nothing is kept. Rows are the tree depth first: a popup row
// is followed by its children at depth + 1. Separators are rows; their label is "".
int32_t mdp_host_ctx_build(int32_t view, uint32_t* gen);

// Row `i` of the menu last built: its kind (mdp_ctx_kind), depth (0 is the top level), flags
// (mdp_ctx_flag; CHECKED is set with RADIO; DISABLED means disabled or grayed), the command id
// (>= 0 for a command, -1 otherwise) and its name, as foobar2000 gives it ('&' is a literal '&';
// a tab, when present, is followed by the shortcut), cut at a UTF-8 boundary to cap - 1 bytes and
// NUL-terminated. Returns the label's bytes without the NUL, or -1: no menu, `i` out of range, a
// NULL pointer, cap <= 0. Reads the copied table only: no component code runs.
int32_t mdp_host_ctx_row(int32_t i, int32_t* kind, int32_t* depth, uint32_t* flags, int32_t* id,
                         char* label, int32_t cap);

// Runs command `id` of the menu of generation `gen` and releases that menu. A `gen` that is not
// the kept menu's runs nothing and keeps whatever menu is kept. The shim lets go of the menu
// before the command runs, so the command may call back into mdplay, build a new menu, change the
// playlist or show a modal dialog. Returns 1 if a command ran, 0 otherwise. Never called with
// mdplay's own state borrowed.
int32_t mdp_host_ctx_run(uint32_t gen, int32_t id);

// Releases the menu of generation `gen` if it is the one kept (closed without a choice).
void    mdp_host_ctx_close(uint32_t gen);

// ---- the main menu's bar (L2, D-028) -------------------------------------------------------
// foobar2000's main menus, each built from mainmenu_manager_v2 into the same kept slot, rows and
// generation as the right-click menu: read with mdp_host_ctx_row, run with mdp_host_ctx_run,
// closed with mdp_host_ctx_close. Building either kind releases the other. A main menu command's
// id is its index among that menu's commands.
#define MDP_MM_MAX 32   // top-level menus listed at most

// The top-level menus (File, Edit, View, Playback, Library, Help and any a component adds), in
// foobar2000's order, read once at the first ask.
int32_t mdp_host_mm_count(void);
// Menu `i`'s title as foobar2000 names it, cut at a UTF-8 boundary to cap - 1 bytes and
// NUL-terminated; the bytes written without the NUL, or -1 (no such menu, NULL buf, cap <= 0).
int32_t mdp_host_mm_title(int32_t i, char* buf, int32_t cap);
// Builds menu `i` as it is now (MDP_CTX_FULL: Shift's full menu, default-hidden commands shown;
// anything else the reduced one; shortcuts shown), as mdp_host_ctx_build does: the row count, 0
// for none (nothing kept), -1 on failure or a NULL `gen`. Runs other components' code.
int32_t mdp_host_mm_build(int32_t menu, int32_t view, uint32_t* gen);
// The command palette (D-038): every main menu built at once into the same kept slot and
// generation, each top-level menu a popup row at depth 0 named by its title with its rows under
// it; read, run and closed as one menu is. The row count, 0 for none, -1 on failure or a NULL
// `gen`. Runs other components' code.
int32_t mdp_host_mm_build_all(int32_t view, uint32_t* gen);

// ---- Default UI elements hosted in the layout (Phase 4, D-039) ----------------------------
// Other components' UI elements (foobar2000's ui_element services) as child windows of mdplay's
// window, one per layout slot "dui.<guid>". mdplay names each instance by a handle it chooses (never
// 0); the shim keeps the instance, its host callback and its configuration. A GUID's text is
// lowercase 8-4-4-4-12, no braces.
#define MDP_DUI_MAX       256   // elements listed at most
#define MDP_DUI_NAME_MAX  256   // bytes a name or group may take, its NUL included

// The elements one can add, read once at the first ask: every ui_element that is user-addable and
// not a container, by group then name. Their count.
int32_t mdp_host_dui_count(void);
// Element `i`: its GUID's text into `guid` (37 bytes), its name and its group (as Default UI's
// element list groups them: "Playback visualisation", "Utility"...) into `name` and `group`, each
// cut at a UTF-8 boundary to cap - 1 bytes and NUL-terminated. The name's bytes without the NUL, or
// -1 (no such element, a NULL pointer, cap <= 0).
int32_t mdp_host_dui_info(int32_t i, char* guid, char* name, char* group, int32_t cap);
// Makes element `guid` with the configuration last saved for it (its default when none) as handle
// `handle`'s child window of mdplay's window, hidden. 1 made; 0 not (no window, handle 0 or in use,
// an unknown GUID, a GUID text that does not parse); -1 the element failed. Runs its code.
int32_t mdp_host_dui_create(uint32_t handle, const char* guid);
// As mdp_host_dui_create, for instance `instance` (2 to 99) of the element (D-101): another copy
// of it in the same layout, with the configuration saved for that instance (its default when none).
// 0 for an instance under 2 or over 99.
int32_t mdp_host_dui_create_instance(uint32_t handle, const char* guid, uint32_t instance);
// Instance `instance` (1 to 99) of element `guid`'s configuration (D-102): a live instance's as it
// gives it now (saved first), else the one saved for it. Its bytes into `buf` (cap bytes), their
// count, or -1 (none saved, more than `cap`, a GUID text that does not parse, a NULL pointer).
int32_t mdp_host_dui_config_get(const char* guid, uint32_t instance, uint8_t* buf, int32_t cap);
// As mdp_host_dui_create, for instance `instance` (1 to 99), made with `len` bytes of settings an
// import hands over (D-102, D-106): tried first, then the instance's saved ones, then its default.
// The bytes become the instance's saved settings only once the element was made with them, so an
// element that cannot take them never meets them again at the next start. 0 also for `len` over
// the most a configuration may be, or a NULL `data` with `len` > 0.
int32_t mdp_host_dui_create_with(uint32_t handle, const char* guid, uint32_t instance,
                                 const uint8_t* data, int32_t len);
// Forgets instance `instance` (2 to 99) of element `guid`'s saved settings (D-106): a new instance
// that takes the number of one deleted before it starts from the element's default. 1 forgotten;
// 0 none was kept (or a GUID text that does not parse, an instance out of range).
int32_t mdp_host_dui_config_drop(const char* guid, uint32_t instance);
// Forgets every instance past the first whose settings no layout holds (D-106): `keep` is every
// instance 2 to 99 a layout mdplay keeps names, "<guid>.<N>" with spaces between; a live instance
// is kept as well. Instance 1's settings stay, as they always have. How many were forgotten, or -1
// for a `keep` that does not parse (nothing forgotten).
int32_t mdp_host_dui_config_prune(const char* keep);
// Puts handle's window at x, y, w x h (physical pixels, mdplay's client area) and shows it (shown
// != 0) or hides it. `cuts` (count rects of x, y, w, h, the same coordinates; NULL when 0) are cut
// out of it, so mdplay's own popups drawn there show: count 0 is no cut. An unknown handle: nothing.
void    mdp_host_dui_place(uint32_t handle, int32_t x, int32_t y, int32_t w, int32_t h, int32_t shown,
                           const int32_t* cuts, int32_t count);
// Saves handle's configuration and destroys it. An unknown handle: nothing.
void    mdp_host_dui_destroy(uint32_t handle);
// Every hosted element saved and destroyed (before mdplay's window goes).
void    mdp_host_dui_destroy_all(void);
// The colours (0xRRGGBB), dark flag and font sizes (device pixels) reported to foobar2000.
// Tabs and the status bar use the compact size. Returns 1 when the theme is published, 0 to retry.
int32_t mdp_host_dui_theme(uint32_t text, uint32_t back, uint32_t highlight, uint32_t selection,
                           int32_t dark, int32_t font_px, int32_t compact_font_px);
// Layout Editing Mode as queried by elements. Returns 1 when committed, 0 to retry.
int32_t mdp_host_dui_edit_mode(int32_t on);
// Whether the elements' windows must be opaque to the compositor (D-057): on (1) while mdplay's
// window has a backdrop, which makes DWM honour every pixel's alpha, and GDI leaves alpha 0. On,
// each element's own window is made a layered child at full opacity (live ones now, new ones as
// they are made); off, the style mdplay added is taken away again.
void    mdp_host_dui_opaque(int32_t on);
// The constant alpha of handle's window while mdp_host_dui_opaque is on (D-265): 255, as it starts,
// is opaque; less lets mdplay's window under it show, evenly. Kept to 1..255, so the element never
// loses its mouse input. 0 when the window does not take it while that is on: it is layered in its own
// way, which mdplay leaves alone, or the system refused. Otherwise 1, an unknown handle's too.
int32_t mdp_host_dui_alpha(uint32_t handle, int32_t alpha);
// A picture over the hosted elements (D-267), what mdplay's popups draw round their cards: w x h
// premultiplied BGRA pixels, rows from the top, at x, y of mdplay's client area (physical pixels).
// The elements go on drawing under it and get the mouse. An empty one (w or h 0, or NULL `px`)
// takes it away and frees it. 1 done; 0 when the system does not show such a window (Wine), and then
// none is there.
int32_t mdp_host_dui_shade(int32_t x, int32_t y, int32_t w, int32_t h, const uint32_t* px);
// 1 when `wnd` is a hosted element's window or one of its descendants, enabled; else 0. What a
// window kept to give the keyboard back to must still be (D-057).
int32_t mdp_host_dui_owns(void* wnd);

// ---- the visualizer's audio (Phase 4, D-141, D-144) ----------------------------------------
#define MDP_VIS_AFTER_DSP  0           // source: foobar2000's visualisation stream (after the DSP chain)
#define MDP_VIS_BEFORE_DSP 1           // source: mdplay's tap, first in the DSP chain (D-146)
#define MDP_VIS_GAP        1u          // flags: audio just before these frames was missed
#define MDP_VIS_TAP        2u          // flags: these frames came from the tap (before the DSP chain)
#define MDP_VIS_TAP_LIVE   4u          // flags: the tap is first in the chain and running
#define MDP_VIS_TAP_LATE   8u          // flags: the tap is in the chain, not first
#define MDP_VIS_TAP_FIRST  16u         // flags: the tap is first but this read fell back

// What a read of the audio heard gives with its frames.
typedef struct mdp_vis_pcm {
    uint32_t rate;       // frames a second
    uint32_t channels;   // interleaved
    uint32_t mask;       // foobar2000's channel bits (audio_chunk::channel_*)
    uint32_t frames;     // frames written
    uint32_t track;      // changes with each new track
    uint32_t epoch;      // changes with each jump in the same track (a seek, a playback start)
    uint32_t flags;      // MDP_VIS_*
    float    rg_scale;   // the ReplayGain scale divided out of the frames (1: none)
    double   track_time; // the track's position at the first frame, seconds
} mdp_vis_pcm;

// Main thread. The audio heard since the last call, from `source` (MDP_VIS_*_DSP; the tap's falls
// back to the stream when the tap is not live), interleaved floats into `out` (at most `cap`
// samples), with ReplayGain divided out. A missed interval is marked as a gap. The
// frames written (0 with nothing new: stopped, paused, just started), `info` filled whenever it is
// not NULL; -1 for a NULL `out` or cap <= 0.
int32_t mdp_host_vis_pcm(float* out, int32_t cap, int32_t source, mdp_vis_pcm* info);
// Main thread. Remember the visible pane's source before playback starts; -1 means hidden.
void    mdp_host_vis_prepare(int32_t source);
// Main thread. Close the pane's reader (minimized, paused). The stream stays, unread, while a
// source is prepared, so a resume has the audio already queued; with -1 prepared it goes.
void    mdp_host_vis_close(void);

// ---- album art (Phase 3 slice 2c, D-021) ---------------------------------------------------
#define MDP_ART_SIZE_MAX   512          // a thumbnail's side in pixels at most
#define MDP_ART_BYTES_MAX  (16u << 20)  // largest picture sent to the decoder
#define MDP_ART_QUEUE_MAX  16           // jobs waiting at most; the oldest waiting one is dropped

// Main thread. Queue a fetch of the front cover of item `item` of the active playlist, to be
// fitted inside a `size` x `size` square (1..MDP_ART_SIZE_MAX). Returns the job's id (> 0), or 0
// for an invalid item or size. Unsupported remote paths return an ID with an immediate no-art
// answer. The newest eligible job runs first.
int32_t mdp_host_art_request(int32_t item, int32_t size);

// Main thread. The same job for a track rather than a playlist item (the Album art and Now playing
// panes, and the cover accent): MDP_ART_PLAYING the track playing now (paused counts),
// MDP_ART_FOCUS the active playlist's focused item. The job's id, answered and taken as
// mdp_host_art_request's are; 0 when there is no such track, `which` is neither, or size is out
// of range.
enum mdp_art_track { MDP_ART_PLAYING = 0, MDP_ART_FOCUS = 1 };
int32_t mdp_host_art_request_track(int32_t which, int32_t size);
// One exact kind for Artwork. Take returns original byte count, 0 missing,
// -2 pending, or another negative code for a lost or failed request.
int32_t mdp_host_original_request(int32_t kind);
// A null buffer with cap zero consumes only terminal errors and misses. Positive size is retained for copying.
int32_t mdp_host_original_take(int32_t id, uint8_t* data, int32_t cap);
void mdp_host_original_cancel(int32_t id);
int32_t mdp_host_playing_path(char* buf, int32_t cap);

// ---- the kinds of picture, and foobar2000's own viewer (D-120) ----
// A track's pictures by kind, in the order a click on the Album art pane cycles through them.
enum mdp_art_kind { MDP_ART_FRONT = 0, MDP_ART_BACK = 1, MDP_ART_DISC = 2, MDP_ART_ARTIST = 3 };
#define MDP_ART_KINDS 4
// Main thread. mdp_host_art_request_track for a kind of picture. `step` 0: `kind`, else the front
// cover when the track has none of that kind. `step` 1 or -1: the first the track has of `kind`,
// `kind` + step, ... (wrapping, all four tried): a cycle. The kind found comes with
// mdp_host_art_take_kind. 0 as mdp_host_art_request_track, and for a kind or step out of range.
int32_t mdp_host_art_request_track_kind(int32_t which, int32_t size, int32_t kind, int32_t step);
// Main thread. mdp_host_art_take, and with art (1) the kind of the picture in *kind (else left).
int32_t mdp_host_art_take_kind(int32_t id, uint8_t* rgba, int32_t cap, int32_t* w, int32_t* h,
                               int32_t* kind);
// Main thread. foobar2000's own picture viewer (fb2k::imageViewer, what Default UI opens on a
// double click) for the picture of `kind` of `which` track, or of item `item` of the active
// playlist; it loads the picture itself. 1 when asked to open; 0 for no such track or item, a
// kind out of range, a path that is not on this machine (D-079), or no viewer in this foobar2000.
int32_t mdp_host_art_view_track(int32_t which, int32_t kind);
int32_t mdp_host_art_view_item(int32_t item, int32_t kind);

// Main thread. A finished job's result, then forgotten. 1: the thumbnail, `*w` x `*h` (each 1..size,
// at least one of them == size unless the picture is smaller), RGBA straight alpha, rows packed
// (stride w*4), copied into `rgba` (cap bytes, at least size*size*4). 0: source confirmed no art.
// -1: unknown id (dropped, cancelled or already taken). -2: not finished yet.
// -3: cap too small (result kept). -4: failed or abandoned (retry on a real view change).
int32_t mdp_host_art_take(int32_t id, uint8_t* rgba, int32_t cap, int32_t* w, int32_t* h);

// Main thread. Whether a reply was lost after its watchdog fired. Checked on a view change.
int32_t mdp_host_art_has_abandoned(void);
// Main thread. Signal every live worker to abort and discard all requests, timers and results.
// Called by the UI on shutdown of the window and by the shim in shutdown/on_quit.
void    mdp_host_art_cancel_all(void);

enum mdp_cmd { MDP_CMD_PREFERENCES = 0, MDP_CMD_EXIT = 1, MDP_CMD_SWITCH_DEFAULT_UI = 2 };
void    mdp_host_cmd(int32_t cmd);
int32_t mdp_host_key(uint32_t vk);                          // 1 if a foobar2000 keyboard shortcut handled it
// foobar2000's main icon at size x size (ui_control::load_main_icon), or NULL. The caller
// owns the HICON and releases it with DestroyIcon.
void*   mdp_host_main_icon(int32_t size);

int32_t mdp_host_cfg_get(char* buf, int32_t cap);           // persisted window placement string
void    mdp_host_cfg_set(const char* value);
// foobar2000's own "cursor follows playback" preference (standard_config_objects::
// bool_cursor_follows_playback, off unless the user turned it on): 1 on, 0 off. The playlist view
// keeps the playing row in sight on a new track when this is on, and only when the row that was
// playing was visible otherwise (D-050).
int32_t mdp_host_cfg_cursor_follows(void);

// ---- the layout text (Phase 2 slice 2, D-015): its own cfg_var, not the placement above --------
int32_t mdp_host_layout_get(char* buf, int32_t cap);        // the stored tree, "" when none
void    mdp_host_layout_set(const char* value);             // called when a drag ends or a tab changes

// ---- the look (D-024): colours, shapes and their choices as text, its own cfg_var ---------------
int32_t mdp_host_look_get(char* buf, int32_t cap);          // the stored look, "" when none
void    mdp_host_look_set(const char* value);               // called when a choice changes
// ---- the playlist view's own choices (D-059): its grouping, as text, its own cfg_var ------------
int32_t mdp_host_view_get(char* buf, int32_t cap);          // the stored text, "" when none
void    mdp_host_view_set(const char* value);               // called when a choice changes
// ---- the column model (D-180): the playlist's columns as text, its own cfg_var ------------------
int32_t mdp_host_columns_get(char* buf, int32_t cap);       // the stored text, "" when none
void    mdp_host_columns_set(const char* value);            // called when a column changes
// ---- F2's tag edit (D-182, D-188) ------------------------------------------------------------
#define MDP_FIELD_NEEDS_PROPERTIES (-2) // The field has several values and the setting treats it as single.
// Takes the distinct track handles an edit of `field` writes (the selection when its focused item
// is selected, else the focused item) and answers how many, 0 for an empty or unwritable selection,
// -1 on a failure, or MDP_FIELD_NEEDS_PROPERTIES for a refused multi-value field.
// `buf` gets their common value ("; " between values), "" with *multiple 1 when
// the items' values differ. The handles stay taken until commit, cancel or the next begin.
int32_t mdp_host_pl_field_begin(const char* field, char* buf, int32_t cap, int32_t* multiple);
// Writes `value` (split at ';' for fields configured as multi-value) to the items taken through
// metadb_io_v2::update_info_async after rechecking the local targets. Returns the number queued,
// 0 for an unwritable selection, -1 on failure or MDP_FIELD_NEEDS_PROPERTIES for multiple values.
// Consumes the captured handles even when refused.
int32_t mdp_host_pl_field_commit(const char* value);
void    mdp_host_pl_field_end(void);
// The open (save 0) or save (save 1) dialog for a look file (D-042), modal over foobar2000's
// window: the chosen path in UTF-8 and its length, 0 when cancelled, -1 on failure.
int32_t mdp_host_profile_path(char* buf, int32_t cap);
int32_t mdp_host_look_file_dialog(int32_t save, const char* folder, char* buf, int32_t cap);

// ---- saved layouts (D-070): named copies of the layout text, their own cfg_var ---------------
int32_t mdp_host_layout_presets_get(char* buf, int32_t cap); // the stored list, "" when none
void    mdp_host_layout_presets_set(const char* value);      // called when a preset is saved,
                                                             // renamed or deleted
// The import (save 0) or export (save 1) dialog for a layout file (D-070): Windows' common item
// dialog, modal over foobar2000's window. The chosen path in UTF-8 and its length, 0 when
// cancelled, -1 on failure.
int32_t mdp_host_layout_file_dialog(int32_t save, char* buf, int32_t cap);

void    mdp_host_log(const char* text);                     // foobar2000 console
// A line in the timing log (MDPLAY_LOG_TIMING, with MDPLAY_LOG_FILE), nothing when it is off.
void    mdp_host_timing(const char* text);
void    mdp_host_shutdown(void);                            // called by Rust after window teardown

#ifdef __cplusplus
}
#endif
