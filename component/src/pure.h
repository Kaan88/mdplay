#pragma once
// The shim's arithmetic, kept out of the SDK so it can be built and run without foobar2000
// (pure_test.cpp, rule 2). host.cpp reaches this arithmetic only through these functions, so what
// the test program proves is the code the component ships.
//
// Nothing here may throw, underflow or read outside the data it is given (rule 10): every bound is
// checked before it is used, and the only byte arithmetic is index arithmetic over the caller's
// sizes. `ctx_flatten` and `select_playlist_range` can call SDK methods, so the shim runs them
// inside `MDP_TRY`.
#include <algorithm>
#include <atomic>
#include <condition_variable>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <string_view>
#include <unordered_set>
#include <utility>
#include <vector>

// Copies of MDP_ROW_SCRIPTS_MAX and MDP_CELL_MAX: this header must build without mdplay_abi.h, so
// host.cpp static_asserts that the two agree.
inline constexpr int32_t k_row_scripts_max = 16;
inline constexpr int32_t k_cell_max = 1024;

// How many bytes of the n it is given fit in max, cut at a UTF-8 character boundary: n itself when
// it already fits, else the largest k <= max whose byte does not continue a character. The byte at
// k is read only when max < n, so it is always inside the data.
inline size_t utf8_cut(const char* s, size_t n, size_t max) {
    if (n <= max) return n;
    size_t k = max;
    while (k > 0 && (static_cast<unsigned char>(s[k]) & 0xC0) == 0x80) --k;
    return k;
}

// Packs already-formatted texts into the row buffer: each cut at a character boundary, copied and
// followed by a NUL, leaving room for the NULs of the texts still to come and never taking more
// than k_cell_max - 1 bytes for one text. Returns the bytes written with every NUL included, or -1
// on the argument faults mdplay_abi.h lists. Every byte written is inside [buf, buf + cap).
inline int32_t pack_row(const std::string_view* texts, int32_t count, char* buf, int32_t cap) {
    if (!texts || !buf) return -1;
    if (count < 1 || count > k_row_scripts_max) return -1;
    if (cap < count) return -1;
    int32_t at = 0;
    for (int32_t i = 0; i < count; ++i) {
        // The room left, less one NUL for this text and one for each that follows.
        int32_t room = (cap - at) - (count - i);
        if (room < 0) room = 0;
        if (room > k_cell_max - 1) room = k_cell_max - 1;
        const size_t k = utf8_cut(texts[i].data(), texts[i].size(), static_cast<size_t>(room));
        if (k) memcpy(buf + at, texts[i].data(), k);
        at += static_cast<int32_t>(k);
        buf[at++] = 0;
    }
    return at;
}

// FNV-1a, 64 bits, over n bytes of s. Two adjacent albums whose keys collide merge; the chance is
// 2^-64 per adjacent pair, accepted (D-018).
inline uint64_t key_hash(const char* s, size_t n) {
    uint64_t h = 14695981039346656037ULL;
    if (!s) return h;
    for (size_t i = 0; i < n; ++i) {
        h ^= static_cast<unsigned char>(s[i]);
        h *= 0x100000001b3ULL;
    }
    return h;
}

// The key a group is told apart by (D-018, D-060): 0 for an empty text, exactly and only then, so a
// group whose key is empty is known as such without its text; any other text is its key_hash, with
// the one hash that is 0 moved to 1.
inline constexpr uint64_t k_blank_key = 0;
inline uint64_t group_key_value(const char* s, size_t n) {
    if (!s || n == 0) return k_blank_key;
    const uint64_t h = key_hash(s, n);
    return h == k_blank_key ? 1 : h;
}

// Whether `order` (n entries) is the identity, 0, 1, ..., n - 1: a sort that would change nothing
// (D-058). NULL with n > 0 is not.
inline bool is_identity(const size_t* order, size_t n) {
    if (!order) return n == 0;
    for (size_t i = 0; i < n; ++i) {
        if (order[i] != i) return false;
    }
    return true;
}

// The start item of every group: 0, then every i whose key differs from i - 1's. `out` is
// replaced.
inline void group_starts(const uint64_t* keys, size_t n, std::vector<int32_t>& out) {
    out.clear();
    if (!keys) return;
    for (size_t i = 0; i < n && i <= static_cast<size_t>(INT32_MAX); ++i) {
        if (i == 0 || keys[i] != keys[i - 1]) out.push_back(static_cast<int32_t>(i));
    }
}

// One byte per group of `starts`: 1 when its key (the key of its first item, which every item of
// the group shares) is the blank key, so the view draws no header for it (D-060); 0 otherwise. A
// start outside the n keys is 0. `out` is replaced.
inline void group_blanks(const uint64_t* keys, size_t n, const std::vector<int32_t>& starts,
                         std::vector<uint8_t>& out) {
    out.assign(starts.size(), 0);
    if (!keys) return;
    for (size_t g = 0; g < starts.size(); ++g) {
        const int32_t s = starts[g];
        if (s >= 0 && static_cast<size_t>(s) < n && keys[s] == k_blank_key) out[g] = 1;
    }
}

// Two levels of groups in one pass (D-190): `keys` the group key of every item and `sub`, when not
// NULL, its subgroup key. An item starts a run when either key differs from the item before it.
// `starts` gets the first item of every run, ascending, and `flags` one byte per run: k_group_blank
// where the group key is the blank key (D-060), k_group_sub_only where the run continues the group
// of the run before it (only the subgroup key changed), k_group_sub_blank where the subgroup key is
// the blank key. With `sub` NULL this is group_starts and group_blanks: no other bit is ever set.
// Both are replaced.
inline constexpr uint8_t k_group_blank = 1, k_group_sub_only = 2, k_group_sub_blank = 4;
// What divides the group script from the subgroup script in the one text mdp_host_pl_groups takes.
inline constexpr char k_group_sep = '';
inline void group_levels(const uint64_t* keys, const uint64_t* sub, size_t n,
                         std::vector<int32_t>& starts, std::vector<uint8_t>& flags) {
    starts.clear();
    flags.clear();
    if (!keys) return;
    for (size_t i = 0; i < n && i <= static_cast<size_t>(INT32_MAX); ++i) {
        const bool top = i == 0 || keys[i] != keys[i - 1];
        if (!top && !(sub && sub[i] != sub[i - 1])) continue;
        uint8_t f = 0;
        if (keys[i] == k_blank_key) f |= k_group_blank;
        if (!top) f |= k_group_sub_only;
        if (sub && sub[i] == k_blank_key) f |= k_group_sub_blank;
        starts.push_back(static_cast<int32_t>(i));
        flags.push_back(f);
    }
}

// The album-group state (D-018): which generation the built starts belong to, what state the
// groups are in, and whether an info-only change asked for one more build. Main thread only.
struct group_fsm {
    enum state { stale, building, ready, failed };
    enum done { ignore, install, ask_again, fail };
    static bool notify(done d) { return d != ignore; }

    uint32_t gen = 0;
    state st = stale;
    bool dirty = false;

    // The items changed. A full change aborts a running build: the generation moves, so its late
    // completion cannot match, and the caller clears the starts. An info-only change (a tag or
    // statistics write, a late info read) leaves the running build's item list the playlist's own,
    // so the build is let finish and marked: its completion asks for one more build instead of
    // installing. While nothing is building, an info-only change is a full one.
    // Returns true when the caller must abort the running build and clear the starts.
    bool invalidate(bool info_only) {
        if (st == building && info_only) {
            dirty = true;
            return false;
        }
        ++gen;
        st = stale;
        dirty = false;
        return true;
    }

    // A build starts. Both paths go through this, so a main-thread pass is protected from a
    // reentrant info-only change exactly like a worker's; an asynchronous build also gets a
    // generation of its own, so a completion from any earlier build can never match the current one.
    uint32_t begin(bool async) {
        if (async) ++gen;
        st = building;
        dirty = false;
        return gen;
    }

    // The build with generation `g` finished: install its starts, ask again for one more build
    // because an info-only change came while it ran, fail, or ignore it as out of date.
    done complete(uint32_t g, bool ok) {
        if (g != gen || st != building) return ignore;
        if (!ok) {
            st = failed;
            dirty = false;
            return fail;
        }
        if (dirty) {
            dirty = false;
            st = stale;
            return ask_again;
        }
        st = ready;
        return install;
    }
};

// ---- the playlist's right-click menu (Phase 3 slice 2b, D-020) --------------------------------// The row limits and the SDK's node types and flags as plain integers, so the walk can be tested
// without the SDK; host.cpp static_asserts every one of them against mdplay_abi.h and contextmenu.h.
inline constexpr int32_t k_ctx_rows_max = 4096;
inline constexpr int32_t k_ctx_depth_max = 16;
inline constexpr int32_t k_ctx_label_max = 512;
inline constexpr int k_sdk_group = 0, k_sdk_command = 1, k_sdk_separator = 2;
inline constexpr unsigned k_sdk_checked = 1, k_sdk_disabled = 2, k_sdk_grayed = 4, k_sdk_radio = 8;

// The ABI's own kind and flag bits, named so the walk carries no bare numbers; host.cpp
// static_asserts them against MDP_CTX_*.
inline constexpr int32_t k_ctx_command = 0, k_ctx_popup = 1, k_ctx_separator = 2;
inline constexpr uint32_t k_ctx_checked = 1, k_ctx_disabled = 2, k_ctx_radio = 4;

struct ctx_row {
    int32_t kind = k_ctx_separator, depth = 0;
    uint32_t flags = 0;
    int32_t id = -1;
    std::string label;
};

// The code in http_reply::get_status, or 0. The SDK documents "200 OK", while foobar2000 2.x
// returns the whole status line, "HTTP/1.1 200 OK". Both are read.
inline int32_t http_status(std::string_view line) {
    if (line.starts_with("HTTP/")) {
        const auto space = line.find(' ');
        if (space == std::string_view::npos) return 0;
        line.remove_prefix(space);
        while (line.starts_with(' ')) line.remove_prefix(1);
    }
    if (line.size() < 3 || (line.size() > 3 && line[3] != ' ')) return 0;
    int32_t code = 0;
    for (const char c : line.substr(0, 3)) {
        if (c < '0' || c > '9') return 0;
        code = code * 10 + (c - '0');
    }
    return code >= 100 && code <= 599 ? code : 0;
}

// Names reported by componentversion, compared without regard to ASCII case.
inline int32_t extension_bit(std::string_view name) {
    const auto same = [name](std::string_view expected) {
        return std::equal(name.begin(), name.end(), expected.begin(), expected.end(), [](char a, char b) {
            return (a >= 'A' && a <= 'Z' ? a + ('a' - 'A') : a) == b;
        });
    };
    if (same("foo_playcount")) return 1;
    if (same("foo_scrobbler")) return 2;
    return 0;
}

inline std::wstring popularity_path(std::string_view id, int32_t list) noexcept try {
    if ((list != 0 && list != 1) || id.size() != 36) return {};
    for (size_t i = 0; i < id.size(); ++i) {
        const char c = id[i];
        if (i == 8 || i == 13 || i == 18 || i == 23) {
            if (c != '-') return {};
        } else if (!(('0' <= c && c <= '9') || ('a' <= c && c <= 'f') || ('A' <= c && c <= 'F'))) return {};
    }
    return (list == 0 ? L"/1/popularity/top-recordings-for-artist/" :
        L"/1/popularity/top-release-groups-for-artist/") + std::wstring(id.begin(), id.end());
} catch (...) { return {}; }

// Match an entire enabled menu path, never a caption in some other submenu.
inline int32_t track_command_id(const std::vector<ctx_row>& rows, int32_t command) {
    if (command < 0 || command > 7) return -1;
    const char* names[] = {"<not set>", "1", "2", "3", "4", "5", "Love", "Unlove"};
    const bool rating = command < 6;
    bool root = false, group = false;
    int32_t id = -1;
    for (const auto& row : rows) {
        const bool enabled = !(row.flags & k_ctx_disabled);
        if (row.depth == 0) {
            root = enabled && row.kind == k_ctx_popup && row.label == (rating ? "Playback Statistics" : "Scrobbler");
            group = false;
        } else if (rating && row.depth == 1) {
            group = enabled && row.kind == k_ctx_popup && row.label == "Rating";
        } else if (root && (!rating || group) && row.depth == (rating ? 2 : 1) &&
                   row.kind == k_ctx_command && enabled && row.label == names[command]) {
            if (id >= 0) return -1;
            id = row.id;
        }
    }
    return id;
}

// mdp_ctx_flag bits from the SDK's display flags: checked (a radio bit implies checked, as the SDK
// documents it is set together with the checked bit), and disabled for either disabled or grayed.
inline uint32_t ctx_flags(unsigned sdk) {
    uint32_t f = 0;
    if (sdk & (k_sdk_checked | k_sdk_radio)) f |= k_ctx_checked;
    if (sdk & k_sdk_radio) f |= k_ctx_radio;
    if (sdk & (k_sdk_disabled | k_sdk_grayed)) f |= k_ctx_disabled;
    return f;
}

enum ctx_sel { ctx_sel_ignore, ctx_sel_keep, ctx_sel_replace, ctx_sel_clear };

// What mdp_host_pl_context_select does, in this order: count == 0 -> clear (any first, any n);
// first < 0, count < 0, first >= n or count > n - first (no overflow: compared as size_t after the
// sign checks) -> ignore; all_selected -> keep; else replace. `all_selected` is only read for a
// valid range.
inline ctx_sel ctx_select_plan(int32_t first, int32_t count, size_t n, bool all_selected) {
    if (count == 0) return ctx_sel_clear;
    if (first < 0 || count < 0) return ctx_sel_ignore;
    const size_t f = static_cast<size_t>(first), c = static_cast<size_t>(count);
    if (f >= n || c > n - f) return ctx_sel_ignore;
    return all_selected ? ctx_sel_keep : ctx_sel_replace;
}

// The item mdp_host_pl_select_range focuses for the range of `count` items from `first` (both in
// the playlist, `count` > 0): `focus` when it is one of them, else `first`, so the focus is always
// one of the selection (D-052).
inline size_t range_focus(size_t first, size_t count, int32_t focus) {
    if (focus < 0) return first;
    const size_t f = static_cast<size_t>(focus);
    return f >= first && f - first < count ? f : first;
}

// Keep the same playlist for bounds, selection, focus and scroll: a setter can call back into
// foobar2000 and switch the active playlist before it returns.
template<class Playlist, class All, class MakeRange>
void select_playlist_range(Playlist& pm, size_t no_playlist, int32_t first, int32_t count,
                           int32_t focus, const All& all, MakeRange make_range) {
    if (first < 0 || count <= 0) return;
    const size_t pl = pm.get_active_playlist();
    if (pl == no_playlist) return;
    const size_t n = pm.playlist_get_item_count(pl);
    const size_t start = static_cast<size_t>(first);
    if (start >= n) return;
    const size_t len = std::min(static_cast<size_t>(count), n - start);
    const size_t f = range_focus(start, len, focus);
    pm.playlist_set_selection(pl, all, make_range(start, len));
    pm.playlist_set_focus_item(pl, f);
    pm.playlist_ensure_visible(pl, f);
}

// The permutation mdp_host_pl_move_selection hands playlist_reorder_items (order[new] = old): the
// unselected items before `to`, then every selected item in its order, then the unselected items
// from `to` on, as Default UI's list drops a dragged selection. `sel` and `order` hold n entries
// each. False, with `order` left partly written, when `to` > n, nothing is selected, or the order
// is the one there is (a drop beside the selection itself): the caller then does nothing.
inline bool move_order(const uint8_t* sel, size_t n, size_t to, size_t* order) {
    if (!sel || !order || to > n) return false;
    size_t k = 0;
    for (size_t i = 0; i < to; ++i)
        if (!sel[i]) order[k++] = i;
    const size_t before = k;
    for (size_t i = 0; i < n; ++i)
        if (sel[i]) order[k++] = i;
    if (k == before) return false;
    for (size_t i = to; i < n; ++i)
        if (!sel[i]) order[k++] = i;
    for (size_t i = 0; i < n; ++i)
        if (order[i] != i) return true;
    return false;
}

// ---- editing the playlist (D-085) ----
// Copies of mdp_sel_mode (host.cpp static_asserts that they agree).
inline constexpr int32_t k_sel_replace = 0, k_sel_add = 1, k_sel_toggle = 2;

// What mdp_host_pl_select_mod does, in one active playlist read once (a setter can switch it):
// the range clamped to the playlist; REPLACE makes it the whole selection, ADD selects it and keeps
// the rest, TOGGLE selects it when none of it is selected and clears it otherwise (libPPUI's
// ToggleRangeSelection, Default UI's Ctrl+click); then the focus as range_focus says, scrolled to,
// or left alone for a negative `focus`. `make_range(start, len)`, `make_true()` and `make_val(b)`
// build the bit arrays the playlist's setter takes. False when nothing was done.
template<class Playlist, class MakeRange, class MakeTrue, class MakeVal>
bool select_playlist_mode(Playlist& pm, size_t no_playlist, int32_t first, int32_t count, int32_t mode,
                          int32_t focus, MakeRange make_range, MakeTrue make_true, MakeVal make_val) {
    if (first < 0 || count <= 0 || mode < k_sel_replace || mode > k_sel_toggle) return false;
    const size_t pl = pm.get_active_playlist();
    if (pl == no_playlist) return false;
    const size_t n = pm.playlist_get_item_count(pl);
    const size_t start = static_cast<size_t>(first);
    if (start >= n) return false;
    const size_t len = std::min(static_cast<size_t>(count), n - start);
    if (mode == k_sel_replace) {
        pm.playlist_set_selection(pl, make_true(), make_range(start, len));
    } else if (mode == k_sel_add) {
        pm.playlist_set_selection(pl, make_range(start, len), make_true());
    } else {
        bool any = false;
        for (size_t i = start; i < start + len && !any; ++i) any = pm.playlist_is_item_selected(pl, i);
        pm.playlist_set_selection(pl, make_range(start, len), make_val(!any));
    }
    if (focus >= 0) {
        const size_t f = range_focus(start, len, focus);
        pm.playlist_set_focus_item(pl, f);
        pm.playlist_ensure_visible(pl, f);
    }
    return true;
}

// Whether a removal (or a cut, which removes) goes ahead, in this order: nothing to act on (no
// active playlist, nothing selected; for a crop, everything selected: nothing would go) -> 0; the
// playlist locked against removing items -> -1, before anything changes (no undo step); else 1.
inline int32_t remove_plan(bool active, size_t n, size_t selected, bool crop, bool locked) {
    if (!active || selected == 0 || (crop && selected >= n)) return 0;
    return locked ? -1 : 1;
}

// Removes the active playlist's selection (crop: everything else) as mdp_host_pl_remove and a cut
// do, in this order: remove_plan over one active playlist read (0 or -1 returned before anything
// changes, so a locked playlist is left no undo step); then, for a cut, `copy()` (its answer
// returned unless it is 1: nothing removed when the clipboard was not set); then one undo step
// (`playlist_undo_backup`) and the removal. `remove_mask` is the lock bit that refuses it.
template<class Playlist, class Copy>
int32_t remove_selected(Playlist& pm, size_t no_playlist, bool crop, uint32_t remove_mask, Copy copy, bool cut) {
    const size_t pl = pm.get_active_playlist();
    const bool active = pl != no_playlist;
    const size_t n = active ? pm.playlist_get_item_count(pl) : 0;
    const size_t selected = active ? pm.playlist_get_selection_count(pl, n) : 0;
    const bool locked = active && (pm.playlist_lock_get_filter_mask(pl) & remove_mask) != 0;
    const int32_t plan = remove_plan(active, n, selected, crop, locked);
    if (plan != 1) return plan;
    if (cut) {
        const int32_t copied = copy();
        if (copied != 1) return copied;
    }
    pm.playlist_undo_backup(pl);
    pm.playlist_remove_selection(pl, crop);
    return 1;
}

// Resolve the captured GUID on every structural notification. Passing `none` as `changed`
// means playlists were removed, so only a missing origin becomes stale.
template<class Find>
bool invalidate_drag_origin(bool live, bool& unchanged, size_t changed, Find find) noexcept {
    if (!live || !unchanged) return false;
    try {
        if (find() != changed) return false;
    } catch (...) {
        // A source we cannot resolve is unsafe to remove from.
    }
    unchanged = false;
    return true;
}

// The same SDK callback overrides and subscription mask are instantiated with a fake base in
// pure_test.cpp. Count changes still refresh the tabs and playlist manager.
template<class Base, class Mask, class Handles, class Replacements>
class drag_playlist_events : public Base {
protected:
    explicit drag_playlist_events(unsigned other_flags) : Base(other_flags |
        Base::flag_on_items_added | Base::flag_on_items_removed | Base::flag_on_items_reordered |
        Base::flag_on_items_replaced | Base::flag_on_playlists_removed) {}
    virtual void origin_changed(size_t playlist) = 0;
    virtual void origin_added(size_t pl, size_t, Handles) { origin_changed(pl); }
    virtual void origin_maybe_removed() = 0;
    virtual void playlist_counts_changed() = 0;
public:
    void on_items_added(size_t pl, size_t base, Handles items, const Mask&) override {
        origin_added(pl, base, items);
        playlist_counts_changed();
    }
    void on_items_removed(size_t pl, const Mask&, size_t, size_t) override {
        origin_changed(pl);
        playlist_counts_changed();
    }
    void on_items_reordered(size_t pl, const size_t*, size_t) override { origin_changed(pl); }
    void on_items_replaced(size_t pl, const Mask&, const Replacements&) override { origin_changed(pl); }
    void on_playlists_removed(const Mask&, size_t, size_t) override {
        origin_maybe_removed();
        playlist_counts_changed();
    }
};

// A foreign view can synchronously insert the dragged rows back into the
// source during Drop. Only that single, exact insertion has a proven mapping.
template<class Handle, class Get>
bool drag_insert(bool& dropping, size_t base, size_t count, size_t original_size,
                 std::vector<size_t>& at, const std::vector<Handle>& items, Get get) {
    if (!dropping || base > original_size || count != items.size() ||
        count > size_t(-1) - original_size || at.size() != count) return false;
    for (size_t i = 0; i < count; ++i)
        if (at[i] >= original_size || get(i) != items[i]) return false;
    for (auto& i : at) if (i >= base) i += count;
    dropping = false;
    return true;
}

// A successful OLE move removes its rows only if the source still exists, its contents were not
// edited during the drag, and all the captured handles still match. `remove` backs up the playlist
// and applies the complete mask. Returns 1 on success, 0 for a stale source, or -1 on refusal.
template<class Playlist, class Handle, class Remove>
int32_t remove_dragged(Playlist& pm, size_t pl, size_t none, bool unchanged, const std::vector<size_t>& at,
        const std::vector<Handle>& items, uint32_t remove_mask, Remove remove) {
    if (!unchanged || pl == none || at.empty() || at.size() != items.size()) return 0;
    if (pm.playlist_lock_get_filter_mask(pl) & remove_mask) return -1;
    const size_t n = pm.playlist_get_item_count(pl);
    std::vector<uint8_t> mask(n, 0);
    for (size_t i = 0; i < at.size(); ++i) {
        if (at[i] >= n || mask[at[i]] || pm.playlist_get_item_handle(pl, at[i]) != items[i]) return 0;
        mask[at[i]] = 1;
    }
    return remove(pl, mask) ? 1 : -1;
}

// Where a paste goes in a playlist of n items: after the focused item, at the end with no focus
// (Columns UI's paste_at_focused_item).
inline size_t paste_at(size_t focus, size_t n) {
    return focus < n ? focus + 1 : n;
}

// The playback queue's entries in playlist `active`, in queue order: each one's item and its
// place in the queue into `items` and `places` while there is room (`cap`), the count returned.
// `Entry` has m_playlist and m_item, as t_playback_queue_item does; an item past INT32_MAX or an
// entry of another playlist (or of none) is left out.
template<class Entry>
int32_t queue_marks(const Entry* q, size_t n, size_t active, int32_t* items, int32_t* places, int32_t cap) {
    if (!q) return 0;
    int32_t k = 0;
    for (size_t i = 0; i < n && i <= static_cast<size_t>(INT32_MAX); ++i) {
        if (q[i].m_playlist != active || q[i].m_item > static_cast<size_t>(INT32_MAX)) continue;
        if (items && places && k < cap) {
            items[k] = static_cast<int32_t>(q[i].m_item);
            places[k] = static_cast<int32_t>(i);
        }
        if (k == INT32_MAX) break;
        ++k;
    }
    return k;
}

// Generations: the next one after g, skipping 0; whether a request for `gen` may act on the kept
// menu (held: a menu is kept; cur: its generation).
inline uint32_t ctx_gen_next(uint32_t g) {
    const uint32_t next = g + 1u;
    return next ? next : 1u;
}
inline bool ctx_gen_ok(bool held, uint32_t cur, uint32_t gen) {
    return held && gen != 0 && gen == cur;
}

// A playlist's lock as the UI reads it (D-037, D-080): what it refuses, and whether a lock is on it
// at all. Copies of MDP_PLS_*; host.cpp static_asserts them.
inline constexpr uint32_t k_pls_no_rename = 1, k_pls_no_remove = 2, k_pls_no_add = 4, k_pls_locked = 8;
inline uint32_t pls_lock_bits(bool present, bool rename, bool remove, bool add) {
    uint32_t out = 0;
    if (rename) out |= k_pls_no_rename;
    if (remove) out |= k_pls_no_remove;
    if (add) out |= k_pls_no_add;
    // A lock that filters nothing is still a lock: the mark and its menu row show it.
    if (present || out) out |= k_pls_locked;
    return out;
}
// How many removed playlists the menu lists, of `n` foobar2000 keeps.
inline constexpr uint32_t k_pls_recycled_max = 64;
inline int32_t pls_recycled_listed(size_t n) {
    return n > k_pls_recycled_max ? (int32_t)k_pls_recycled_max : (int32_t)n;
}

// The depth-first walk: the children of `parent` are appended at `depth`, a popup followed by its
// own children at depth + 1. Every guard below is one the SDK's own win32_build_menu has (a null
// child, a negative command id), plus the unknown-type skip and the two caps. A row's label is cut
// with utf8_cut, so a long name never splits a character. Returns true when a cap cut something
// off, which the caller reports once.
template <class N> bool ctx_flatten(N* parent, int32_t depth, std::vector<ctx_row>& out) {
    bool cut = false;
    // Only a group has children; get_num_children() is never asked of a command or a separator.
    if (!parent || static_cast<int>(parent->get_type()) != k_sdk_group) return cut;
    const size_t count = static_cast<size_t>(parent->get_num_children());
    for (size_t i = 0; i < count; ++i) {
        if (out.size() >= static_cast<size_t>(k_ctx_rows_max)) return true;
        N* child = parent->get_child(i);
        if (!child) continue;
        const int type = static_cast<int>(child->get_type());
        if (type != k_sdk_group && type != k_sdk_command && type != k_sdk_separator) continue;
        const char* name = child->get_name();
        ctx_row row;
        row.depth = depth;
        if (type == k_sdk_separator) {
            // A separator carries a name ("---") that is never shown; its row is its position only.
            row.kind = k_ctx_separator;
        } else {
            row.flags = ctx_flags(child->get_display_flags());
            if (type == k_sdk_command) {
                const int id = static_cast<int>(child->get_id());
                if (id < 0) continue;
                row.kind = k_ctx_command;
                row.id = static_cast<int32_t>(id);
            } else {
                row.kind = k_ctx_popup;
            }
        }
        if (name && type != k_sdk_separator) {
            const size_t n = strlen(name);
            row.label.assign(name, utf8_cut(name, n, static_cast<size_t>(k_ctx_label_max - 1)));
        }
        out.push_back(std::move(row));
        if (type == k_sdk_group) {
            // A popup that would sit at the depth cap is listed with no children.
            if (depth + 1 >= k_ctx_depth_max) cut = true;
            else if (ctx_flatten(child, depth + 1, out)) cut = true;
        }
    }
    return cut;
}

// ---- the main menu's bar (L2, D-028) ---------------------------------------------------------
// foobar2000's main menus (File, Edit, ... and any top-level menu a component adds) as
// mainmenu_manager_v2's tree of menu_tree_items, walked into the same rows as the right-click
// menu. The SDK's item types and menu_flags as plain integers; host.cpp static_asserts them.
inline constexpr int k_mm_separator = 0, k_mm_command = 1, k_mm_submenu = 2;
inline constexpr uint32_t k_mm_disabled = 1, k_mm_checked = 2, k_mm_radio = 4, k_mm_hidden = 8;

// mdp_ctx_flag bits from menu_flags: checked for either check (radio implies checked, as with the
// right-click menu), radio, disabled.
inline uint32_t mm_flags(uint32_t sdk) {
    uint32_t f = 0;
    if (sdk & (k_mm_checked | k_mm_radio)) f |= k_ctx_checked;
    if (sdk & k_mm_radio) f |= k_ctx_radio;
    if (sdk & k_mm_disabled) f |= k_ctx_disabled;
    return f;
}

// The top-level main menus in the order foobar2000 gives them (`priority`, lowest first; equal
// ones keep their order), then at most `cap` of them: sorted before the cut, so a cut keeps the
// first. `T` has a `priority` (mm_top in host.cpp).
template <class T> void mm_order(std::vector<T>& tops, size_t cap) {
    std::stable_sort(tops.begin(), tops.end(),
                     [](const T& a, const T& b) { return a.priority < b.priority; });
    if (tops.size() > cap) tops.resize(cap);
}

// The depth-first walk of a main menu: the children of `parent` at `depth`, a submenu followed by
// its own children at depth + 1, the same caps and label cut as ctx_flatten. A command's row id is
// its index in `items`, where the walk keeps the item itself, so running it needs no lookup by a
// number a component chose. An item marked default-hidden is left out unless `full` (Shift held).
// `P` is a pointer to the item type (service_ptr_t<menu_tree_item> in host.cpp). Returns true when
// a cap cut something off.
template <class P>
bool mm_flatten(const P& parent, int32_t depth, bool full, std::vector<ctx_row>& out,
                std::vector<P>& items) {
    bool cut = false;
    if (!parent || static_cast<int>(parent->type()) != k_mm_submenu) return cut;
    const size_t count = static_cast<size_t>(parent->childCount());
    for (size_t i = 0; i < count; ++i) {
        if (out.size() >= static_cast<size_t>(k_ctx_rows_max)) return true;
        P child = parent->childAt(i);
        if (!child) continue;
        const int type = static_cast<int>(child->type());
        if (type != k_mm_submenu && type != k_mm_command && type != k_mm_separator) continue;
        ctx_row row;
        row.depth = depth;
        if (type == k_mm_separator) {
            row.kind = k_ctx_separator;
        } else {
            const uint32_t sdk = static_cast<uint32_t>(child->flags());
            if ((sdk & k_mm_hidden) && !full) continue;
            row.flags = mm_flags(sdk);
            if (type == k_mm_command) {
                row.kind = k_ctx_command;
                row.id = static_cast<int32_t>(items.size());
            } else {
                row.kind = k_ctx_popup;
            }
            const char* name = child->name();
            if (name) {
                const size_t n = strlen(name);
                row.label.assign(name, utf8_cut(name, n, static_cast<size_t>(k_ctx_label_max - 1)));
            }
        }
        if (type == k_mm_command) items.push_back(child);
        out.push_back(std::move(row));
        if (type == k_mm_submenu) {
            if (depth + 1 >= k_ctx_depth_max) cut = true;
            else if (mm_flatten(child, depth + 1, full, out, items)) cut = true;
        }
    }
    return cut;
}

// Every main menu in one list, for the command palette (D-038): for each top-level menu in
// `tops`, a popup row at depth 0 named by its `name` (std::string), then its contents flattened by
// mm_flatten at depth 1, command ids running on across the menus. `root(top, out)` gives a menu's
// root, or returns false to stop the walk (no manager could be made). A menu is begun only below
// the row cap; returns true when a cap cut something off.
template <class T, class P, class Root>
bool mm_flatten_all(const std::vector<T>& tops, Root root, bool full, std::vector<ctx_row>& out,
                    std::vector<P>& items) {
    bool cut = false;
    for (const T& top : tops) {
        if (out.size() >= static_cast<size_t>(k_ctx_rows_max)) return true;
        P menu{};
        if (!root(top, menu)) break;
        ctx_row head;
        head.kind = k_ctx_popup;
        head.depth = 0;
        head.label.assign(top.name.c_str(), utf8_cut(top.name.c_str(), top.name.size(),
                                                      static_cast<size_t>(k_ctx_label_max - 1)));
        out.push_back(std::move(head));
        if (mm_flatten(menu, 1, full, out, items)) cut = true;
    }
    return cut;
}

// ---- album art (Phase 3 slice 2c, D-021) ------------------------------------------------------
// Copies of MDP_ART_* so this header builds without mdplay_abi.h; host.cpp static_asserts them.
inline constexpr int32_t k_art_size_max = 512;
inline constexpr uint32_t k_art_bytes_max = 16u << 20;
inline constexpr size_t k_art_queue_max = 16;

inline bool art_size_ok(int32_t size) { return size >= 1 && size <= k_art_size_max; }

// Compare the complete scheme, including for opaque URLs and mixed-case playlist entries.
inline bool art_network_url(std::string_view path) {
    // An unpack URL wraps the source after the archive type. Peel nested
    // wrappers iteratively, leaving arbitrary private schemes opaque.
    const auto same = [](std::string_view a, std::string_view b) {
        return std::equal(a.begin(), a.end(), b.begin(), b.end(), [](char c, char lower) {
            return (c >= 'A' && c <= 'Z' ? c - 'A' + 'a' : c) == lower;
        });
    };
    while (same(path.substr(0, 9), "unpack://")) {
        const auto bar = path.find('|');
        if (bar == path.npos) break;
        path.remove_prefix(bar + 1);
        // The SDK stores |byte count|source|member. Also handle the plain
        // |source|member form. No integer conversion or recursive allocation.
        const auto digits = path.find_first_not_of("0123456789");
        if (digits != 0 && digits != path.npos && path[digits] == '|')
            path.remove_prefix(digits + 1);
    }
    const auto colon = path.find(':');
    if (colon == path.npos || colon < 2) return false;
    const auto scheme = path.substr(0, colon);
    for (std::string_view name : {"http", "https", "ftp", "ftps", "sftp", "mms", "mmsh", "mmst",
            "rtsp", "rtsps", "rtp", "rtmp", "rtmps", "rtmpt", "rtmpte", "rtmpts", "rtmpe",
            "icy", "icyx", "udp", "tcp", "smb", "nfs", "ws", "wss", "dav", "davs", "webdav", "webdavs",
            "ssh", "scp", "s3", "smbs", "gopher", "srt", "httpicy"}) {
        if (same(scheme, name)) return true;
    }
    return false;
}

// The kinds of picture a track's job may ask for (D-120), MDP_ART_FRONT.. in mdplay_abi.h: front,
// back, disc, artist, the order a click on the Album art pane cycles through.
inline constexpr int32_t k_art_kinds = 4;

// The kinds a job tries, in order, written to `out` (k_art_kinds at most); their count, 0 for a
// kind or step out of range. Step 0: `kind`, then the front cover when that is not it (a track
// without a back cover shows its front). Step 1 or -1: every kind from `kind` on, forwards or
// backwards, wrapping, so the first the track has is the one shown (a click's or a wheel's cycle).
inline int32_t art_kind_order(int32_t kind, int32_t step, int32_t* out) {
    if (!out || kind < 0 || kind >= k_art_kinds || step < -1 || step > 1) return 0;
    if (step == 0) {
        out[0] = kind;
        if (kind == 0) return 1;
        out[1] = 0;
        return 2;
    }
    for (int32_t i = 0; i < k_art_kinds; ++i)
        out[i] = ((kind + step * i) % k_art_kinds + k_art_kinds) % k_art_kinds;
    return k_art_kinds;
}

// The kind a job answers with (D-120): the first of `kinds` (`n` of them) that `fetch(kind)` finds
// (true: its bytes are kept by the caller) and `decode()` makes a thumbnail of. A kind found that
// does not decode (a broken back cover) is passed over, so the next, the front, is shown. -1 when
// none is.
template <class Fetch, class Decode>
inline int32_t art_first_shown(const int32_t* kinds, int32_t n, Fetch&& fetch, Decode&& decode) {
    if (!kinds) return -1;
    for (int32_t i = 0; i < n; ++i)
        if (fetch(kinds[i]) && decode()) return kinds[i];
    return -1;
}

// Job ids: from 1, never 0, and an int32 wrap goes back to 1 (never 0 or negative).
inline int32_t art_id_next(int32_t id) { return id >= INT32_MAX ? 1 : id + 1; }

// The waiting ids, oldest first, newest last: mdp_host_art_request pushes, the worker's start takes
// the newest, and one id over the cap pushes the oldest out to be dropped.
struct art_queue {
    std::vector<int32_t> ids;  // front = oldest, back = newest

    // Adds `id`; returns the id pushed out to keep the queue at k_art_queue_max (0 when none was).
    int32_t push(int32_t id) {
        int32_t dropped = 0;
        while (ids.size() >= k_art_queue_max) {
            dropped = ids.front();
            ids.erase(ids.begin());
        }
        ids.push_back(id);
        return dropped;
    }
    // The newest waiting id, or 0 when nothing waits.
    int32_t pop() {
        if (ids.empty()) return 0;
        const int32_t id = ids.back();
        ids.pop_back();
        return id;
    }
    void clear() { ids.clear(); }
    size_t size() const { return ids.size(); }
    bool empty() const { return ids.empty(); }
    bool waiting(int32_t id) const {
        for (int32_t v : ids)
            if (v == id) return true;
        return false;
    }
};

// A detached extractor still owns its worker. Bound live workers across handoff and
// cancellation, keeping one slot available to another path.
template<typename Worker = void>
struct art_worker_leases {
    struct lease { std::string path; std::weak_ptr<Worker> worker; bool nonlocal; };
    std::vector<lease> live;

    bool acquire(std::string_view path, bool nonlocal, const std::shared_ptr<Worker>& worker) {
        std::erase_if(live, [](const lease& slot) { return slot.worker.expired(); });
        const auto same = std::count_if(live.begin(), live.end(),
            [path](const lease& slot) { return slot.path == path; });

        if (live.size() >= 3 || same >= 2) return false;
        if (nonlocal && std::count_if(live.begin(), live.end(),
                [](const lease& slot) { return slot.nonlocal; }) >= 2) return false;
        live.push_back({std::string(path), worker, nonlocal});
        return true;
    }
};

enum art_state { art_running = 0, art_done_art = 1, art_done_none = 2, art_failed };

// Every id the UI may ask about: queued or running ones (art_running), finished ones with their
// pixels or without, until mdp_host_art_take takes them. Main thread only.
struct art_results {
    struct entry {
        art_state st = art_running;
        std::vector<uint8_t> rgba;  // the thumbnail: rows packed, RGBA, w * h * 4 bytes
        int32_t w = 0, h = 0;
        int32_t kind = 0;           // the kind of picture found (D-120)
    };
    std::map<int32_t, entry> m;

    void running(int32_t id) { m[id] = entry{}; }
    void art(int32_t id, std::vector<uint8_t> rgba, int32_t w, int32_t h, int32_t kind = 0) {
        entry e;
        e.st = art_done_art;
        e.rgba = std::move(rgba);
        e.w = w;
        e.h = h;
        e.kind = kind;
        m[id] = std::move(e);
    }
    void none(int32_t id) {
        entry e;
        e.st = art_done_none;
        m[id] = std::move(e);
    }
    void forget(int32_t id) { m.erase(id); }
    void failed(int32_t id) { m.at(id).st = art_failed; }
    void clear() { m.clear(); }
    bool has(int32_t id) const { return m.find(id) != m.end(); }
    int32_t next_id(int32_t last) const {
        do { last = art_id_next(last); } while (has(last));
        return last;
    }
    size_t size() const { return m.size(); }
    // What mdp_host_art_take answers: 1 art copied, 0 no art, -1 unknown id or a null buffer, -2
    // not finished, -3 cap too small (kept for a bigger one), -4 failed. A taken id is
    // forgotten; a running or refused one is not. `kind`, when given, gets the picture's kind
    // with art (1) and is left alone otherwise.
    int32_t take(int32_t id, uint8_t* out, size_t cap, int32_t* w, int32_t* h,
                 int32_t* kind = nullptr) {
        if (!out || !w || !h) return -1;
        auto it = m.find(id);
        if (it == m.end()) return -1;
        switch (it->second.st) {
        case art_running:
            return -2;
        case art_failed:
            m.erase(it);
            return -4;
        case art_done_none:
            m.erase(it);
            return 0;
        case art_done_art:
            if (it->second.rgba.size() > cap) return -3;
            if (!it->second.rgba.empty()) memcpy(out, it->second.rgba.data(), it->second.rgba.size());
            *w = it->second.w;
            *h = it->second.h;
            if (kind) *kind = it->second.kind;
            m.erase(it);
            return 1;
        }
        return -1;
    }
};

// ---- hosted foobar2000 elements (Phase 4, D-039) ----------------------------------------------
// A GUID as the SDK lays it out, without the SDK.
struct pure_guid {
    uint32_t d1 = 0;
    uint16_t d2 = 0, d3 = 0;
    uint8_t d4[8] = {};
    bool operator==(const pure_guid& o) const {
        return d1 == o.d1 && d2 == o.d2 && d3 == o.d3 && memcmp(d4, o.d4, 8) == 0;
    }
};

// The text of a GUID as mdplay's layout names an element: 36 characters, lower-case hex in the
// usual 8-4-4-4-12 groups, no braces. `out` takes 37 bytes with the NUL.
inline void guid_text(const pure_guid& g, char out[37]) {
    static const char hex[] = "0123456789abcdef";
    uint8_t b[16];
    for (int i = 0; i < 4; ++i) b[i] = static_cast<uint8_t>(g.d1 >> (24 - 8 * i));
    b[4] = static_cast<uint8_t>(g.d2 >> 8);
    b[5] = static_cast<uint8_t>(g.d2);
    b[6] = static_cast<uint8_t>(g.d3 >> 8);
    b[7] = static_cast<uint8_t>(g.d3);
    for (int i = 0; i < 8; ++i) b[8 + i] = g.d4[i];
    size_t k = 0;
    for (int i = 0; i < 16; ++i) {
        if (i == 4 || i == 6 || i == 8 || i == 10) out[k++] = '-';
        out[k++] = hex[b[i] >> 4];
        out[k++] = hex[b[i] & 15];
    }
    out[k] = 0;
}

// The reverse of guid_text, upper or lower case: false for anything but exactly those 36
// characters (NUL-terminated), and then `out` is left as it was.
inline bool guid_parse(const char* s, pure_guid& out) {
    if (!s) return false;
    uint8_t b[16];
    size_t k = 0;
    for (int i = 0; i < 16; ++i) {
        if (i == 4 || i == 6 || i == 8 || i == 10) {
            if (s[k] != '-') return false;
            ++k;
        }
        int v = 0;
        for (int j = 0; j < 2; ++j) {
            const char c = s[k++];
            int d;
            if (c >= '0' && c <= '9') d = c - '0';
            else if (c >= 'a' && c <= 'f') d = c - 'a' + 10;
            else if (c >= 'A' && c <= 'F') d = c - 'A' + 10;
            else return false;
            v = v * 16 + d;
        }
        b[i] = static_cast<uint8_t>(v);
    }
    if (s[k] != 0) return false;
    out.d1 = (uint32_t)b[0] << 24 | (uint32_t)b[1] << 16 | (uint32_t)b[2] << 8 | b[3];
    out.d2 = static_cast<uint16_t>(b[4] << 8 | b[5]);
    out.d3 = static_cast<uint16_t>(b[6] << 8 | b[7]);
    memcpy(out.d4, b + 8, 8);
    return true;
}

// Each hosted element's saved configuration, one per element GUID, as the shim keeps them in one
// cfg_blob: "MDE1", a count, then per element its GUID (d1 d2 d3 little-endian, d4), a size and
// that many bytes. Bounded: at most k_dui_cfg_count elements, k_dui_cfg_max bytes each.
inline constexpr uint32_t k_dui_cfg_count = 256;
inline constexpr uint32_t k_dui_cfg_max = 4u << 20;

struct dui_cfg {
    pure_guid guid;
    std::vector<uint8_t> data;
    // Which instance of the element (D-101): 1 is the one "MDE1" has always held; 2 and up are
    // kept in a second blob as "MDE2", so a build before D-101 reads the first one unchanged.
    uint32_t instance = 1;
};

// The most instances of one element a layout names (mdplay's layout::edit::MAX_INSTANCE).
inline constexpr uint32_t k_dui_instance_max = 99;

inline void dui_put32(std::vector<uint8_t>& o, uint32_t v) {
    for (int i = 0; i < 4; ++i) o.push_back(static_cast<uint8_t>(v >> (8 * i)));
}

inline std::vector<uint8_t> dui_cfgs_write(const std::vector<dui_cfg>& in) {
    std::vector<uint8_t> o{'M', 'D', 'E', '1'};
    uint32_t n = 0;
    for (const dui_cfg& c : in)
        if (n < k_dui_cfg_count && c.data.size() <= k_dui_cfg_max) ++n;
    dui_put32(o, n);
    uint32_t written = 0;
    for (const dui_cfg& c : in) {
        if (written == n) break;
        if (c.data.size() > k_dui_cfg_max) continue;
        dui_put32(o, c.guid.d1);
        o.push_back(static_cast<uint8_t>(c.guid.d2));
        o.push_back(static_cast<uint8_t>(c.guid.d2 >> 8));
        o.push_back(static_cast<uint8_t>(c.guid.d3));
        o.push_back(static_cast<uint8_t>(c.guid.d3 >> 8));
        o.insert(o.end(), c.guid.d4, c.guid.d4 + 8);
        dui_put32(o, static_cast<uint32_t>(c.data.size()));
        o.insert(o.end(), c.data.begin(), c.data.end());
        ++written;
    }
    return o;
}

// The instances past the first (D-101): "MDE2", a count, then per record its GUID as in "MDE1",
// its instance (2 to k_dui_instance_max), a size and that many bytes. Records of instance 1 are
// left out: they are "MDE1"'s.
inline std::vector<uint8_t> dui_cfgs_write_more(const std::vector<dui_cfg>& in) {
    std::vector<uint8_t> o{'M', 'D', 'E', '2'};
    auto fits = [](const dui_cfg& c) {
        return c.instance >= 2 && c.instance <= k_dui_instance_max &&
               c.data.size() <= k_dui_cfg_max;
    };
    uint32_t n = 0;
    for (const dui_cfg& c : in)
        if (n < k_dui_cfg_count && fits(c)) ++n;
    dui_put32(o, n);
    uint32_t written = 0;
    for (const dui_cfg& c : in) {
        if (written == n) break;
        if (!fits(c)) continue;
        dui_put32(o, c.guid.d1);
        o.push_back(static_cast<uint8_t>(c.guid.d2));
        o.push_back(static_cast<uint8_t>(c.guid.d2 >> 8));
        o.push_back(static_cast<uint8_t>(c.guid.d3));
        o.push_back(static_cast<uint8_t>(c.guid.d3 >> 8));
        o.insert(o.end(), c.guid.d4, c.guid.d4 + 8);
        dui_put32(o, c.instance);
        dui_put32(o, static_cast<uint32_t>(c.data.size()));
        o.insert(o.end(), c.data.begin(), c.data.end());
        ++written;
    }
    return o;
}

// Reads what dui_cfgs_write ("MDE1", every record instance 1) or dui_cfgs_write_more ("MDE2")
// wrote. False, with `out` empty, for anything else: a wrong mark, a count, size or instance over
// the bounds, a record running past the end, bytes left over.
inline bool dui_cfgs_parse(const uint8_t* p, size_t n, std::vector<dui_cfg>& out) {
    out.clear();
    if (!p || n < 8) return false;
    const bool more = memcmp(p, "MDE2", 4) == 0;
    if (!more && memcmp(p, "MDE1", 4) != 0) return false;
    const size_t head = more ? 24 : 20;
    auto get32 = [&](size_t at) {
        return (uint32_t)p[at] | (uint32_t)p[at + 1] << 8 | (uint32_t)p[at + 2] << 16 |
               (uint32_t)p[at + 3] << 24;
    };
    const uint32_t count = get32(4);
    if (count > k_dui_cfg_count) return false;
    size_t at = 8;
    for (uint32_t i = 0; i < count; ++i) {
        if (n - at < head) {
            out.clear();
            return false;
        }
        dui_cfg c;
        c.guid.d1 = get32(at);
        c.guid.d2 = static_cast<uint16_t>(p[at + 4] | p[at + 5] << 8);
        c.guid.d3 = static_cast<uint16_t>(p[at + 6] | p[at + 7] << 8);
        memcpy(c.guid.d4, p + at + 8, 8);
        if (more) {
            c.instance = get32(at + 16);
            if (c.instance < 2 || c.instance > k_dui_instance_max) {
                out.clear();
                return false;
            }
        }
        const uint32_t size = get32(at + head - 4);
        at += head;
        if (size > k_dui_cfg_max || n - at < size) {
            out.clear();
            return false;
        }
        c.data.assign(p + at, p + at + size);
        at += size;
        out.push_back(std::move(c));
    }
    if (at != n) {
        out.clear();
        return false;
    }
    return true;
}

// Puts `data` as `guid`'s configuration (instance `instance`, D-101): replaces the one kept, or
// adds it.
inline void dui_cfgs_set(std::vector<dui_cfg>& cfgs, const pure_guid& guid, std::vector<uint8_t> data,
                         uint32_t instance = 1) {
    for (dui_cfg& c : cfgs)
        if (c.guid == guid && c.instance == instance) {
            c.data = std::move(data);
            return;
        }
    cfgs.push_back(dui_cfg{guid, std::move(data), instance});
}

// The records of instance 1 alone, what "MDE1" holds (D-101).
inline std::vector<dui_cfg> dui_cfgs_first(const std::vector<dui_cfg>& in) {
    std::vector<dui_cfg> o;
    for (const dui_cfg& c : in)
        if (c.instance == 1) o.push_back(c);
    return o;
}

// ---- both stores as the shim keeps them (D-101, D-106) -----------------------------------------
// Every saved configuration, read from "MDE1" (instance 1) and "MDE2" (the others) into one list.
// A store that was there and could not be read is never written back (D-106): what it held stays
// in foobar2000's configuration, unread, rather than replaced by nothing at the next save.
struct dui_store {
    std::vector<dui_cfg> cfgs;
    bool first_failed = false;
    bool more_failed = false;
};

// Reads both stores into `s` (nothing read before). An empty or absent store is no failure.
inline void dui_store_read(dui_store& s, const uint8_t* first, size_t first_n, const uint8_t* more,
                           size_t more_n) {
    s.cfgs.clear();
    s.first_failed = first_n > 0 && !dui_cfgs_parse(first, first_n, s.cfgs);
    std::vector<dui_cfg> rest;
    s.more_failed = more_n > 0 && !dui_cfgs_parse(more, more_n, rest);
    for (dui_cfg& c : rest) {
        bool dup = false;
        for (dui_cfg& k : s.cfgs)
            if (k.guid == c.guid && k.instance == c.instance) {
                k.data = std::move(c.data);
                dup = true;
                break;
            }
        if (!dup) s.cfgs.push_back(std::move(c));
    }
}

inline const dui_cfg* dui_store_find(const dui_store& s, const pure_guid& guid, uint32_t instance) {
    for (const dui_cfg& c : s.cfgs)
        if (c.guid == guid && c.instance == instance) return &c;
    return nullptr;
}

// Keeps `data` as instance `instance` of `guid`'s configuration. False, nothing changed, for an
// instance out of range, bytes over k_dui_cfg_max, or a new record where its store already holds
// k_dui_cfg_count (D-106: refused, so the caller says so; never dropped at the write unseen).
inline bool dui_store_set(dui_store& s, const pure_guid& guid, std::vector<uint8_t> data,
                          uint32_t instance) {
    if (instance < 1 || instance > k_dui_instance_max || data.size() > k_dui_cfg_max) return false;
    size_t same_store = 0;
    for (dui_cfg& c : s.cfgs) {
        if (c.guid == guid && c.instance == instance) {
            c.data = std::move(data);
            return true;
        }
        if ((c.instance == 1) == (instance == 1)) ++same_store;
    }
    if (same_store >= k_dui_cfg_count) return false;
    s.cfgs.push_back(dui_cfg{guid, std::move(data), instance});
    return true;
}

// Forgets instance `instance` of `guid`'s configuration: a new instance of that number starts
// from the element's default, not from one deleted before it (D-106). Whether there was one.
inline bool dui_store_drop(dui_store& s, const pure_guid& guid, uint32_t instance) {
    for (size_t i = 0; i < s.cfgs.size(); ++i)
        if (s.cfgs[i].guid == guid && s.cfgs[i].instance == instance) {
            s.cfgs.erase(s.cfgs.begin() + static_cast<std::ptrdiff_t>(i));
            return true;
        }
    return false;
}

// One instance a layout names: an element's GUID and which instance.
struct dui_ref {
    pure_guid guid;
    uint32_t instance = 1;
};

// Reads "<guid>.<N> <guid>.<N> ...": every instance (2 to k_dui_instance_max) some layout names,
// spaces between. False, `out` empty, for anything else; an empty text is an empty list.
inline bool dui_refs_parse(const char* text, std::vector<dui_ref>& out) {
    out.clear();
    if (!text) return false;
    const char* p = text;
    while (*p) {
        if (*p == ' ') {
            ++p;
            continue;
        }
        char g[37];
        size_t k = 0;
        while (p[k] && p[k] != '.' && p[k] != ' ' && k < 36) {
            g[k] = p[k];
            ++k;
        }
        g[k] = 0;
        dui_ref r;
        if (k != 36 || p[k] != '.' || !guid_parse(g, r.guid)) {
            out.clear();
            return false;
        }
        p += k + 1;
        uint32_t n = 0;
        size_t digits = 0;
        while (*p >= '0' && *p <= '9' && digits < 3) {
            n = n * 10 + static_cast<uint32_t>(*p - '0');
            ++p;
            ++digits;
        }
        if (digits == 0 || (*p && *p != ' ') || n < 2 || n > k_dui_instance_max) {
            out.clear();
            return false;
        }
        r.instance = n;
        out.push_back(r);
        if (out.size() > 4096) {
            out.clear();
            return false;
        }
    }
    return true;
}

// Drops every record of an instance past the first that `keep` does not name (D-106): what no
// layout holds any more, nor ever will again, is not kept. Instance 1's records stay, as they
// always have: an element added back starts as it was left. How many went.
inline size_t dui_store_prune(dui_store& s, const std::vector<dui_ref>& keep) {
    size_t gone = 0;
    for (size_t i = s.cfgs.size(); i-- > 0;) {
        const dui_cfg& c = s.cfgs[i];
        if (c.instance == 1) continue;
        bool kept = false;
        for (const dui_ref& r : keep)
            if (r.guid == c.guid && r.instance == c.instance) {
                kept = true;
                break;
            }
        if (!kept) {
            s.cfgs.erase(s.cfgs.begin() + static_cast<std::ptrdiff_t>(i));
            ++gone;
        }
    }
    return gone;
}

// What each store is written as now: false for one that is not written (it failed to read).
inline bool dui_store_write_first(const dui_store& s, std::vector<uint8_t>& out) {
    if (s.first_failed) return false;
    out = dui_cfgs_write(dui_cfgs_first(s.cfgs));
    return true;
}
inline bool dui_store_write_more(const dui_store& s, std::vector<uint8_t>& out) {
    if (s.more_failed) return false;
    out = dui_cfgs_write_more(s.cfgs);
    return true;
}

// What a live instance's settings are read as (D-102): the live one saved into the store first
// (`save_live`), then found, so a configuration read back is never older than the element's own.
template <typename SaveLive>
inline const dui_cfg* dui_store_current(dui_store& s, const pure_guid& guid, uint32_t instance,
                                        SaveLive save_live) {
    save_live();
    return dui_store_find(s, guid, instance);
}

// Where an element being made takes its configuration from, in the order tried (D-106): settings
// an import hands over, then the ones saved for the instance, then its default. Imported bytes
// are only kept once the element was made with them (dui_store_made): an element that cannot
// take them never finds them again at the next start.
enum class dui_from : uint8_t { imported, saved, defaults };

inline std::vector<dui_from> dui_create_order(bool imported, bool saved) {
    std::vector<dui_from> o;
    if (imported) o.push_back(dui_from::imported);
    if (saved) o.push_back(dui_from::saved);
    o.push_back(dui_from::defaults);
    return o;
}

// The element was made from `from`: imported bytes become the instance's saved ones now. Whether
// the store changed (and must be written).
inline bool dui_store_made(dui_store& s, const pure_guid& guid, uint32_t instance, dui_from from,
                           const std::vector<uint8_t>& imported) {
    if (from != dui_from::imported) return false;
    return dui_store_set(s, guid, imported, instance);
}

// ---- the visualisation stream (D-040) ----------------------------------------------------------

// The magnitude of a sample or bin as a number from 0 to 1: its size, 0 for one that is not a
// finite number (NaN, an infinity), 1 for one above 1.
template <typename T>
inline float vis_level(T v) {
    const double a = v < 0 ? -static_cast<double>(v) : static_cast<double>(v);
    if (!(a == a) || a > 1e300) return 0.0f;  // NaN fails a == a; an infinity is past 1e300
    return a > 1.0 ? 1.0f : static_cast<float>(a);
}

// The spectrum of `frames` bins of `channels` interleaved channels into `out`, the loudest channel
// of each bin, `cap` bins at most: how many were written. Nothing for no data, no channels or no
// room.
template <typename T>
inline size_t vis_bins(const T* data, size_t frames, unsigned channels, float* out, size_t cap) {
    if (!data || !out || channels == 0) return 0;
    const size_t n = frames < cap ? frames : cap;
    for (size_t i = 0; i < n; ++i) {
        float m = 0.0f;
        for (unsigned c = 0; c < channels; ++c) {
            const float v = vis_level(data[i * channels + c]);
            if (v > m) m = v;
        }
        out[i] = m;
    }
    return n;
}

// The largest sample of `frames` frames of `channels` interleaved channels: the first channel's into
// out[0], the second's into out[1] (the first's again for one channel). Zeros for no data.
template <typename T>
inline void vis_peaks(const T* data, size_t frames, unsigned channels, float out[2]) {
    out[0] = out[1] = 0.0f;
    if (!data || channels == 0) return;
    for (size_t i = 0; i < frames; ++i) {
        const float l = vis_level(data[i * channels]);
        const float r = channels > 1 ? vis_level(data[i * channels + 1]) : l;
        if (l > out[0]) out[0] = l;
        if (r > out[1]) out[1] = r;
    }
}

// ---- the visualizer's audio (D-144) ------------------------------------------------------------

// Where the next read of the visualisation stream starts and how many frames it takes, in frames
// of the stream's clock (seconds times the rate). `have`: a read was made since the stream's
// clock last started, ending at frame `last_end`. `now`: the clock, seconds. A substantial clock
// regression or no last read starts again `lead` frames before now (not before 0); a last read
// further back than `back` frames, or more frames than `cap`, keeps only the newest and marks a
// gap. Nothing to read: frames 0.
struct vis_window {
    int64_t start = 0;
    int64_t frames = 0;
    bool restart = false;
    bool gap = false;
};
inline vis_window vis_plan(bool have, int64_t last_end, double now, uint32_t rate, int64_t lead,
                           int64_t back, int64_t cap, double begin = -1.0) {
    vis_window w;
    if (rate == 0 || !(now == now) || now < 0 || now > 1e9 || cap <= 0) return w;
    const int64_t now_f = static_cast<int64_t>(now * rate);
    if (!have && begin >= 0 && begin <= now) {
        const int64_t start = static_cast<int64_t>(begin * rate);
        if (now_f - start <= back) {
            // Catch up from the first frame, returning a prefix if one ABI read cannot hold it.
            return {start, std::min(now_f - start, cap), true, false};
        }
    }
    const bool regressed = have && now_f < last_end;
    // The output clock can wobble around the last read, especially on unpause.
    // Wait for a new sample. Larger regressions still start a new window.
    if (regressed && last_end - now_f <= rate / 10) return w;
    if (!have || regressed) {
        w.restart = true;
        w.start = now_f - lead < 0 ? 0 : now_f - lead;
    } else if (now_f - last_end > back) {
        w.gap = true;
        w.start = now_f - lead < 0 ? 0 : now_f - lead;
    } else {
        w.start = last_end;
    }
    w.frames = now_f - w.start;
    if (w.frames > cap) {
        if (begin < 0 || w.restart || w.gap) w.start = now_f - cap;
        w.frames = cap;
        if (!w.restart && begin < 0) w.gap = true;
    }
    if (w.frames < 0) w.frames = 0;
    return w;
}

// `n` samples into `out`, each times `scale`; a sample that is not a finite number, or a scale
// that is not, gives 0.
template <typename T>
inline void vis_convert(const T* in, size_t n, double scale, float* out) {
    if (!out) return;
    const bool ok = scale == scale && scale < 1e300 && scale > -1e300;
    for (size_t i = 0; i < n; ++i) {
        const double v = in ? static_cast<double>(in[i]) * (ok ? scale : 0.0) : 0.0;
        out[i] = (v == v && v < 1e30 && v > -1e30) ? static_cast<float>(v) : 0.0f;
    }
}

// foobar2000 applies ReplayGain when it opens the playback decoder. A settings edit and an
// ordinary seek leave that decoder's gain in effect. A restart without a seek notification
// resets the core stream clock while the track position continues.
class vis_gain {
    uint32_t track = 0, seeks = 0;
    double last_clock = -1.0, scale = 1.0;
    bool valid = false, restart = false;
public:
    bool observe(double clock, uint32_t seek) {
        if (!(clock >= 0)) return false;
        const bool reset = seek == seeks && last_clock >= 0 && clock + 0.1 < last_clock;
        restart = restart || reset;
        last_clock = clock;
        seeks = seek;
        return reset;
    }
    bool restarting() const { return restart; }
    void forget_clock() { last_clock = -1.0; }
    template <typename Query>
    double get(uint32_t playing, Query query) {
        if (!valid || playing != track || restart) {
            const double gain = query();
            scale = gain > 0 && gain < 1e6 ? gain : 1.0;
            track = playing;
            valid = true;
            restart = false;
        }
        return scale;
    }
};

// ---- the tap: audio before the DSP chain (D-149) -------------------------------------------------

// Why a run of the tap's audio began.
enum tap_reason : uint32_t {
    k_tap_start = 0,  // a new chain (a playback start)
    k_tap_track = 1,  // a new track without a flush (gapless)
    k_tap_flush = 2,  // a flush (a seek)
};

inline uint32_t tap_next_epoch(std::atomic<uint32_t>& epochs) {
    uint32_t next;
    do { next = ++epochs; } while (next == 0);
    return next;
}

inline bool tap_playback_context(unsigned flags, unsigned playback, unsigned conversion) {
    return (flags & playback) != 0 && (flags & conversion) == 0;
}

// One chunk the tap copied: its place in the ring and in its run.
struct tap_head {
    uint32_t epoch = 0;     // the run (changes with each start, track or flush)
    uint32_t reason = 0;    // tap_reason of the run
    uint32_t writer = 0;    // identity of the DSP instance
    uintptr_t track = 0;    // identity only, never dereferenced by the reader
    std::shared_ptr<const void> track_lifetime; // keeps that identity alive while queued
    double start = 0;       // seconds of the run before this chunk, including format changes
    uint32_t rate = 0, channels = 0, mask = 0;

    uint32_t frames = 0;
    uint64_t at = 0;        // the ring's sample index of its first sample
    float rg_scale = 1.0f;  // the ReplayGain scale applied before the chain (divided out on reading)
    bool gap = false;       // chunks were dropped just before this one (the ring was full)
};

inline void tap_hold_track(tap_head& head, const std::shared_ptr<const void>& identity) {
    head.track_lifetime = identity;
}

// Request an end marker even when two successive plays share a metadb handle.
struct tap_run {
    uint32_t epoch, reason = k_tap_start;
    uintptr_t track = 0;
    double seconds = 0;

    void reset(uint32_t next, tap_reason why) {
        epoch = next;
        reason = why;
        seconds = 0;
    }
    void end_track(uint32_t next) {
        reset(next, k_tap_track);
        track = 0;
    }
    template <typename Next>
    bool file(uintptr_t id, Next next) {
        if (id == track) return false;
        if (track != 0) reset(next(), k_tap_track);
        track = id;
        return true;
    }
};

inline bool tap_superseded(const tap_head& front, const tap_head& back) {
    return front.epoch != back.epoch && front.track == back.track && back.reason != k_tap_track;
}

// A ring of the tap's samples and their chunks: one writer (the playback thread), one reader (the
// main thread). The writer publishes a chunk's head after its samples; the reader takes heads in
// order. Indices only grow; positions are them modulo the capacities.
// Give the device's queued audio room for a scheduling delay and an in-flight chunk.
// The producer can open a second section if the actual queue briefly exceeds this.
inline double tap_buffer_seconds(double device_seconds) {
    return (device_seconds > 0 && device_seconds < 60 ? device_seconds : 1.0) + 0.75;
}

inline size_t tap_sample_capacity(double seconds, uint32_t rate, uint32_t channels, uint32_t frames) {
    if (!(seconds > 0 && seconds <= 61) || rate == 0 || rate > 768000 ||
        channels == 0 || channels > 32 || frames == 0 || frames > rate * 10) return 0;
    return std::max<size_t>(static_cast<size_t>(seconds * rate + 0.999999), frames) * channels;
}
constexpr size_t k_tap_heads = 4096;
constexpr size_t k_tap_pcm_limit = (64u << 20) / sizeof(float);

#ifdef MDPLAY_TAP_TEST_HOOK
inline void (*tap_test_stop_before_wait)() = nullptr;
inline void (*tap_test_before_notify)() = nullptr;
#endif

// Only the first active instance owns the writer end. Release in the DSP destructor publishes
// its last write to the next owner, including the writer's non-atomic state.
class tap_writer {
    std::atomic<uint32_t> owner{0};
public:
    bool claim(uint32_t id) {
        uint32_t current = owner.load(std::memory_order_acquire);
        return current == id || (current == 0 && owner.compare_exchange_strong(current, id));
    }
    bool owns(uint32_t id) const { return owner.load(std::memory_order_acquire) == id; }
    void release(uint32_t id) {
        owner.compare_exchange_strong(id, 0, std::memory_order_release, std::memory_order_relaxed);
    }
};

struct tap_ring {
private:
    std::atomic<bool> published{false};
public:
    std::unique_ptr<float[]> samples;
    size_t sample_count = 0;
    std::vector<tap_head> heads;
    std::atomic<uint64_t> s_write{0}, s_read{0};
    std::atomic<uint64_t> h_write{0}, h_read{0};
    bool dropped = false;  // writer's: a chunk was dropped since the last written

    void provision(size_t sample_cap, size_t head_cap) {
        // Provision before publishing a section. A standalone ring refuses writes until ready,
        // including on allocation failure. The arrays never move after publication.
        if (ready() || sample_cap == 0 || head_cap == 0) return;
        // Only written samples are read. Avoid initializing the unused pages on playback.
        auto pcm = std::make_unique_for_overwrite<float[]>(sample_cap);
        heads.resize(head_cap);
        samples = std::move(pcm);
        sample_count = sample_cap;
        published.store(true, std::memory_order_release);
    }
    bool ready() const { return published.load(std::memory_order_acquire); }

    // The writer: a chunk of `frames` interleaved frames copied in, or dropped (and the next marked
    // a gap) when there is no room. `in` is only read.
    template <typename T>
    bool write(const T* in, uint32_t frames, tap_head h) {
        if (!ready() || !in) return false;
        const uint64_t n = static_cast<uint64_t>(frames) * h.channels;
        const uint64_t sw = s_write.load(std::memory_order_relaxed);
        const uint64_t hw = h_write.load(std::memory_order_relaxed);
        if (n == 0 || n > sample_count || sw + n - s_read.load(std::memory_order_acquire) > sample_count ||
            hw - h_read.load(std::memory_order_acquire) >= heads.size()) {
            dropped = true;
            return false;
        }
        const size_t pos = sw % sample_count;
        const size_t first = std::min<size_t>(n, sample_count - pos);
        auto narrow = [](const T& sample) { return static_cast<float>(sample); };
        std::transform(in, in + first, samples.get() + pos, narrow);
        std::transform(in + first, in + n, samples.get(), narrow);
        h.at = sw;
        h.frames = frames;
        h.gap = h.gap || dropped;
        dropped = false;
        heads[hw % heads.size()] = h;
        s_write.store(sw + n, std::memory_order_release);
        h_write.store(hw + 1, std::memory_order_release);
        return true;
    }

    // The reader: the oldest head not yet taken, or none.
    const tap_head* front() const {
        const uint64_t hr = h_read.load(std::memory_order_relaxed);
        if (hr == h_write.load(std::memory_order_acquire)) return nullptr;
        return &heads[hr % heads.size()];
    }
    // `frames` frames of the front chunk taken: the chunk goes when it is all taken.
    void take(const tap_head& h, uint32_t from, uint32_t frames) {
        const uint64_t end = h.at + static_cast<uint64_t>(from + frames) * h.channels;
        s_read.store(end, std::memory_order_release);
        if (from + frames >= h.frames) {
            const auto read = h_read.load(std::memory_order_relaxed);
            heads[read % heads.size()].track_lifetime.reset();
            h_read.store(read + 1, std::memory_order_release);
        }
    }
    // Everything written so far dropped (a stop, a reader that was away).
    void drain() {
        // Use one published head boundary for both indices. A writer may publish another
        // chunk between these stores, and that chunk must remain readable.
        const uint64_t end = h_write.load(std::memory_order_acquire);
        if (end == h_read.load(std::memory_order_relaxed)) return;
        const tap_head& last = heads[(end - 1) % heads.size()];
        s_read.store(last.at + static_cast<uint64_t>(last.frames) * last.channels, std::memory_order_release);
        for (auto i = h_read.load(std::memory_order_relaxed); i != end; ++i)
            heads[i % heads.size()].track_lifetime.reset();
        h_read.store(end, std::memory_order_release);
    }
    const tap_head* back() const {
        const uint64_t end = h_write.load(std::memory_order_acquire);
        if (end == h_read.load(std::memory_order_relaxed)) return nullptr;
        return &heads[(end - 1) % heads.size()];
    }
    float at(uint64_t i) const { return samples[i % sample_count]; }
    bool sample_space(size_t n) const {
        return s_write.load(std::memory_order_relaxed) + n - s_read.load(std::memory_order_acquire) <= sample_count;
    }
    void copy(float* out, uint64_t at, size_t n, double scale) const {
        const size_t pos = at % sample_count;
        const size_t first = std::min(n, sample_count - pos);
        vis_convert(samples.get() + pos, first, scale, out);
        vis_convert(samples.get(), n - first, scale, out + first);
    }
};

// Sections of the tap's FIFO. A growing producer publishes a new section without moving old
// samples. The reader retires sealed sections after their last head has been taken. Only start
// and stop use the lifetime gate. While a stop waits on the main thread, the producer only copies
// or allocates ordinary memory and calls no host code.
class tap_capture {
    struct section {
        tap_ring ring;
        std::atomic<section*> next{nullptr};
        uint32_t rate = 0, channels = 0;  // writer's last successfully copied format
    };
    enum state : uint64_t { off, ready, writing, stopping };
    static constexpr uint64_t state_mask = 3;
    std::atomic<uint64_t> life{off};
    std::mutex completion_lock;
    std::condition_variable completion;
    std::atomic<section*> first{nullptr};
    section* reader = nullptr;
    section* writer = nullptr;
    std::atomic<size_t> allocated{0};
    std::atomic<unsigned> sections{0};
    double seconds = 0;
    bool dropped = false;  // producer's
    uint32_t last_epoch = 0;
    std::atomic<bool> limited{false};
    uint32_t blocked_epoch = 0;
    uint32_t blocked_rate = 0, blocked_channels = 0;
    static constexpr unsigned max_sections = 4;
    static constexpr unsigned max_batch_sections = 8;

    void finish_write(uint64_t ticket) {
        auto was = (ticket & ~state_mask) | writing;
        if (!life.compare_exchange_strong(was, ticket, std::memory_order_release, std::memory_order_relaxed)) {
            std::lock_guard lock(completion_lock);
            life.store(ticket & ~state_mask, std::memory_order_release);
#ifdef MDPLAY_TAP_TEST_HOOK
            if (tap_test_before_notify) tap_test_before_notify();
#endif
            completion.notify_one();
        }
    }

public:
    ~tap_capture() { stop(); }
    bool active() const {
        const auto current = life.load(std::memory_order_acquire) & state_mask;
        return current == ready || current == writing;
    }
    uint64_t ticket() const {
        const auto current = life.load(std::memory_order_acquire);
        return (current & state_mask) == ready ? current : 0;
    }
    size_t sample_capacity() const { return allocated.load(std::memory_order_relaxed); }
    bool capacity_limited() const { return limited.load(std::memory_order_acquire); }

    void start(double device_seconds) {
        if (active()) return;
        seconds = tap_buffer_seconds(device_seconds);
        const auto generation = (life.load(std::memory_order_relaxed) & ~state_mask) + 4;
        life.store(generation | ready, std::memory_order_release);
    }

    void stop() {
        const auto generation = life.load(std::memory_order_relaxed) & ~state_mask;
        const auto closed = generation | stopping;
        if ((life.exchange(closed, std::memory_order_acq_rel) & state_mask) == writing) {
#ifdef MDPLAY_TAP_TEST_HOOK
            if (tap_test_stop_before_wait) tap_test_stop_before_wait();
#endif
            std::unique_lock lock(completion_lock);
            completion.wait(lock, [&] { return life.load(std::memory_order_acquire) != closed; });
        }
        auto* head = reader ? reader : first.load(std::memory_order_relaxed);
        while (head) {
            auto* next = head->next.load(std::memory_order_relaxed);
            delete head;
            head = next;
        }
        reader = writer = nullptr;
        first.store(nullptr, std::memory_order_relaxed);
        allocated.store(0, std::memory_order_relaxed);
        sections.store(0, std::memory_order_relaxed);
        dropped = false;
        limited.store(false, std::memory_order_relaxed);
        life.store(generation, std::memory_order_release);
    }

    template <typename T>
    bool write(uint64_t ticket, const T* in, uint32_t frames, tap_head h) {
        // A packet prepared before a stop must not be accepted into a freshly armed capture.
        if ((ticket & state_mask) != ready) return false;
        auto was = ticket;
        const auto busy = (ticket & ~state_mask) | writing;
        if (!life.compare_exchange_strong(was, busy, std::memory_order_acquire, std::memory_order_relaxed))
            return false;
        struct release {
            tap_capture& capture;
            uint64_t ticket;
            ~release() { capture.finish_write(ticket); }
        } guard{*this, ticket};
        size_t capacity = tap_sample_capacity(seconds, h.rate, h.channels, frames);
        if (capacity == 0 || !in) return false;
        if (limited.load(std::memory_order_relaxed) && blocked_epoch == h.epoch &&
            blocked_rate == h.rate && blocked_channels == h.channels) return false;
        const auto reject_capacity = [&] {
            blocked_epoch = h.epoch;
            blocked_rate = h.rate;
            blocked_channels = h.channels;
            limited.store(true, std::memory_order_release);
            dropped = true;
            return false;
        };
        if (capacity > k_tap_pcm_limit) return reject_capacity();
        unsigned section_limit = max_sections;
        h.gap = dropped;
        // A larger format normally starts a new section. If even one packet
        // will not fit beside the current ring, use its free frames instead.
        // The reader retains the last ring even when empty, so waiting for
        // that allocation to disappear would drop the whole new format.
        if (writer && (capacity <= writer->ring.sample_count ||
                       (writer->rate == h.rate && writer->channels == h.channels) ||
                       size_t(frames) * h.channels > k_tap_pcm_limit - allocated.load(std::memory_order_relaxed) ||
                       sections.load(std::memory_order_acquire) >= max_sections)) {
            if (writer->ring.write(in, frames, h)) {
                writer->rate = h.rate;
                writer->channels = h.channels;
                last_epoch = h.epoch;
                dropped = false;
                if (limited.load(std::memory_order_relaxed))
                    limited.store(false, std::memory_order_release);
                return true;
            }
            // A device can queue more than the configured duration. Learn from sample pressure
            // within a run so its FIFO stops rotating between equally small sections. A seek
            // can leave old samples in the queue briefly, so it keeps the learned capacity.
            capacity = std::max(capacity, writer->ring.sample_count);
            if (last_epoch == h.epoch && !writer->ring.sample_space(size_t(frames) * h.channels)) {
                const size_t limit = tap_sample_capacity(std::min(seconds + 6.0, 61.0), h.rate, h.channels, frames);
                capacity = std::max(capacity, std::min(limit, capacity + capacity / 2));
                // A downstream DSP can consume several device buffers before releasing a
                // block. Allow extra same-format spills without raising the PCM byte cap.
                if (writer->rate == h.rate && writer->channels == h.channels)
                    section_limit = max_batch_sections;
            }
        }
        // Fit a spill section beside unread audio already charged to the cap. A short
        // burst at a supported rate need not fit a second full device buffer.
        capacity = std::min(capacity, k_tap_pcm_limit - allocated.load(std::memory_order_relaxed));
        if (capacity < size_t(frames) * h.channels) {
            // The cap is occupied by unread sections, not by this format's required buffer.
            // Drop this chunk and retry after the reader has made room.
            dropped = true;
            return false;
        }
        if (sections.load(std::memory_order_acquire) >= section_limit) {
            dropped = true;
            return false;
        }
        try {
            auto next = std::make_unique<section>();
            next->ring.provision(capacity, k_tap_heads);
            next->rate = h.rate;
            next->channels = h.channels;
            if (!next->ring.write(in, frames, h)) {
                dropped = true;
                return false;
            }
            allocated.fetch_add(capacity, std::memory_order_relaxed);
            sections.fetch_add(1, std::memory_order_relaxed);
            auto* newest = next.release();
            if (writer) writer->next.store(newest, std::memory_order_release);
            else first.store(newest, std::memory_order_release);
            writer = newest;
            last_epoch = h.epoch;
            dropped = false;
            if (limited.load(std::memory_order_relaxed))
                limited.store(false, std::memory_order_release);
            return true;
        } catch (...) {
            dropped = true;
            return false;
        }
    }

    const tap_head* front() {
        if (!reader) reader = first.load(std::memory_order_acquire);
        while (reader) {
            if (const auto* h = reader->ring.front()) return h;
            auto* next = reader->next.load(std::memory_order_acquire);
            if (!next) break;
            // Acquiring the link also publishes any final writes to the sealed section.
            if (const auto* h = reader->ring.front()) return h;
            allocated.fetch_sub(reader->ring.sample_count, std::memory_order_relaxed);
            delete reader;
            reader = next;
            sections.fetch_sub(1, std::memory_order_release);
        }
        return nullptr;
    }

    const tap_head* back() const {
        const tap_head* last = nullptr;
        for (auto* node = reader; node; node = node->next.load(std::memory_order_acquire)) {
            if (const auto* h = node->ring.back()) last = h;
        }
        return last;
    }

    // A stale unadopted run can precede its replacement and an already queued next track.
    bool superseded(const tap_head& front) const {
        for (auto* node = reader; node; node = node->next.load(std::memory_order_acquire)) {
            const auto& ring = node->ring;
            const auto end = ring.h_write.load(std::memory_order_acquire);
            for (auto i = ring.h_read.load(std::memory_order_relaxed); i != end; ++i) {
                const auto& h = ring.heads[i % ring.heads.size()];
                if (h.epoch == front.epoch) continue;
                return tap_superseded(front, h);
            }
        }
        return false;
    }

    void take(const tap_head& h, uint32_t from, uint32_t frames) { reader->ring.take(h, from, frames); }
    void copy(float* out, uint64_t at, size_t n, double scale) const {
        reader->ring.copy(out, at, n, scale);
    }
};

// When a run of the tap's audio is heard (D-149): a run begun by a flush from the position of the
// seek the main thread was told of after the run before was taken up; one begun by a start or a
// track from 0, once the main thread was told of a new track. Until then it is not heard yet.
struct tap_clock {
    bool have = false;
    uint32_t epoch = 0;
    double base = 0;          // the track's time at the run's frame 0
    uint32_t seeks = 0, tracks = 0;  // the main thread's counts when the run was taken up
    bool rebase = false;      // the output clock reset independently of the DSP
};

inline void tap_output_reset(tap_clock& c, bool reset) {
    if (reset) c.rebase = true;
}

// A fresh DSP after a core restart starts with the new stream clock. A retained DSP
// still counts from its old run, so it needs a buffered-frontier measurement instead.
inline bool tap_restart_base(const tap_clock& c, const tap_head& h, double pos, double clock, double& base) {
    if (!c.rebase || (c.have && c.epoch == h.epoch) || h.reason == k_tap_track || !(clock >= 0))
        return false;
    base = std::max(0.0, pos - clock);
    return true;
}

inline bool tap_keep_paused(bool requested, bool paused) {
    return requested && paused;
}

template <typename Release>
inline void tap_select_after(int previous, bool& keep, Release release) {
    if (previous < 0 && keep) release();
    keep = false;
}

// Whether the run of `h` can be taken up now, given the main thread's counts of seeks and new
// tracks and the last seek's target; sets the clock's base when it can.
inline bool tap_adopt(tap_clock& c, const tap_head& h, uint32_t seeks, uint32_t tracks,
                      double seek_to, double start_at = 0.0, bool rebuilt = false) {
    if (c.have && c.epoch == h.epoch && !c.rebase) return true;
    const bool track_changed = c.tracks != tracks;
    if (!rebuilt && c.rebase) return false;
    if (!rebuilt && c.have && !track_changed &&
        (h.reason == k_tap_track || (h.reason == k_tap_flush && seeks == c.seeks))) return false;
    const bool matching_seek = seeks != c.seeks && (!track_changed || !c.have);
    const double base = rebuilt || h.reason == k_tap_start ? start_at :
                        h.reason == k_tap_flush && matching_seek ? seek_to : 0.0;
    c = {true, h.epoch, base, seeks, tracks, false};
    return true;
}

enum class tap_action { discard, wait, play, anchor };

// Acquiring a post-flush head publishes the signal. Refresh it after acquiring each head
// so an earlier snapshot cannot cause the first new chunk to be dropped.
template <typename ReadFlush>
inline tap_action tap_route_front(const tap_clock& c, const tap_head& h, uintptr_t track,
                                  uint32_t tracks, uint32_t seeks, ReadFlush read_flush) {
    const uint32_t flush = read_flush();
    const bool track_changed = c.tracks != tracks;
    const bool seek_pending = !track_changed && c.seeks != seeks;
    // Live queued runs are separated by far fewer than half the sequence space.
    const uint32_t behind = flush - h.epoch;
    if (seek_pending && flush != 0 && behind != 0 && behind < 0x80000000u)
        return tap_action::discard;
    if ((track_changed || seek_pending) && c.have && h.epoch == c.epoch) return tap_action::discard;
    if (h.track != track) return track_changed ? tap_action::discard : tap_action::wait;
    if (c.have && c.epoch == h.epoch) return c.rebase ? tap_action::anchor : tap_action::play;
    if (seek_pending && h.reason == k_tap_track) return tap_action::wait;
    if (seek_pending && h.reason == k_tap_flush && h.epoch != flush) return tap_action::wait;
    if (!track_changed && (h.reason == k_tap_track ||
        (h.reason == k_tap_flush && !seek_pending && !c.rebase))) return tap_action::wait;
    return tap_action::anchor;
}

struct tap_seek_sequence {
    uint64_t last = 0;
    bool close = false;
    uint32_t flush_at_notification = 0;

    void notify(uint64_t now, uint32_t flush = 0) {
        flush_at_notification = flush;
        close = last != 0 && now - last < 250;
        last = now;
    }
    bool direct(uint32_t adopted, uint32_t requested) const {
        return requested - adopted == 1 && !close;
    }
    bool confirmed(uint64_t now, double position, double clock, double target, double& base) const {
        if (last == 0 || now - last < 40 || !(clock >= 0.02)) return false;
        const double origin = position - clock;
        if (origin < target - 0.125 || origin > target + 0.125) return false;
        base = target;
        return true;
    }
    bool newer_than_notification(uint32_t epoch) const {
        if (epoch == 0) return false;
        if (flush_at_notification == 0) return true;
        const uint32_t ahead = epoch - flush_at_notification;
        return ahead != 0 && ahead < 0x80000000u;
    }
};

inline double tap_rebuild_base(double position, double queued, double run_end) {
    return std::max(0.0, position + queued - run_end);
}

inline double tap_end(const tap_head& h) {
    return h.start + static_cast<double>(h.frames) / h.rate;
}

// The tap publishes before the output has the chunk. Intersect origin bounds from stable
// tail samples, allowing one in-flight chunk and the frontier search's 5 ms resolution.
// Use the later bound if the whole chunk could still be in flight.
struct tap_anchor {
    uint32_t epoch = 0;
    uint64_t since = 0;
    double earliest = 0, latest = 0;

    bool observe(const tap_head& before, const tap_head& after, double frontier,
                 uint64_t now, double& base) {
        if (before.epoch != after.epoch || tap_end(before) != tap_end(after)) return false;
        const double low = tap_rebuild_base(frontier, 0, tap_end(after));
        const double high = tap_rebuild_base(frontier, 0.005, after.start);
        if (since == 0 || epoch != after.epoch || low > latest || high < earliest) {
            epoch = after.epoch;
            since = now;
            earliest = low;
            latest = high;
        }
        earliest = std::max(earliest, low);
        latest = std::min(latest, high);
        base = latest;
        return now - since >= 100;
    }
};

struct tap_drift {
    uint64_t since = 0;
    std::optional<double> origin;

    bool observe_clocks(uint64_t now, double position, double clock, double chunk_seconds) {
        const double offset = position - clock;
        if (!origin) origin = offset;
        return observe(now, offset - *origin, chunk_seconds);
    }

    bool observe(uint64_t now, double error, double chunk_seconds) {
        if (error >= -0.25 - chunk_seconds && error <= 0.25 + chunk_seconds) {
            since = 0;
            return false;
        }
        if (since == 0) since = now;
        return now - since >= 1000;
    }
};

// Give the core stream a chance on every empty tap read, including a future-only queue.
inline int32_t tap_read_result(size_t samples, uint32_t channels) {
    return samples == 0 ? -1 : static_cast<int32_t>(samples / channels);
}

inline bool tap_new_stream_sample(double position, double delivered, uint32_t rate) {
    return delivered < 0 || position - delivered >= 1.0 / rate;
}

struct tap_analysis_stamp {
    uint32_t epoch;
    bool gap;
};

// The transport owns the analysis epoch. A source handoff only drops history if
// there is missing audio, including a hole the core stream did not already cover.
inline tap_analysis_stamp tap_analysis(uint32_t epoch, bool resumed, bool dropped,
                                       double stream_end, double start, uint32_t rate) {
    // On rejoining the tap, the core clock and the playback position can differ
    // by an output tick. A marked drop still needs sample-accurate coverage.
    const double skew = resumed && !dropped ? 0.025 : 0.0;
    const bool covered = stream_end >= 0 && rate != 0 && start <= stream_end + 1.0 / rate + skew;
    return {epoch, (resumed || dropped) && !covered};
}

// How many frames of `h`, from frame `from`, are heard at track time `now` under clock `c`.
inline uint32_t tap_heard(const tap_clock& c, const tap_head& h, uint32_t from, double now) {
    if (h.rate == 0 || from >= h.frames) return 0;
    const double t0 = c.base + (h.start + static_cast<double>(from) / h.rate);
    if (now <= t0) return 0;
    const double n = (now - t0) * h.rate;
    const uint32_t left = h.frames - from;
    return n >= left ? left : static_cast<uint32_t>(n);
}

// Where a hosted element was last put, in the main window's pixels, and what of mdplay's popups was
// cut out of it (D-266).
struct px_rect {
    int32_t x = 0, y = 0, w = 0, h = 0;
    bool operator==(const px_rect& o) const { return x == o.x && y == o.y && w == o.w && h == o.h; }
};
struct dui_placed {
    px_rect at;
    bool shown = false;
    std::vector<px_rect> cuts;
};

// Whether only the cuts changed: the element stays shown where it is, so what it has drawn is still
// right and only what the cuts leave is drawn again. Drawing all of it showed it half made for a
// frame at each menu and tooltip.
inline bool dui_cuts_only(const dui_placed& was, const dui_placed& now) {
    return was.shown && now.shown && was.at == now.at;
}

// The most rectangles cut out of an element at once: a rounded card is a dozen or two.
inline constexpr int32_t k_dui_cuts_max = 512;

// Whether a picture of w x h can lie over the elements (D-267): not empty, and no larger than any
// window is.
inline bool shade_fits(int32_t w, int32_t h) { return w > 0 && h > 0 && w <= 32767 && h <= 32767; }

// `from` less every one of `cut`, as rectangles; those of `from` may overlap.
inline std::vector<px_rect> rects_minus(std::vector<px_rect> from, const std::vector<px_rect>& cut) {
    for (const px_rect& c : cut) {
        std::vector<px_rect> left;
        for (const px_rect& r : from) {
            const int32_t x0 = std::max(r.x, c.x), y0 = std::max(r.y, c.y);
            const int32_t x1 = std::min(r.x + r.w, c.x + c.w), y1 = std::min(r.y + r.h, c.y + c.h);
            if (x0 >= x1 || y0 >= y1) {
                left.push_back(r);
                continue;
            }
            const px_rect parts[] = {{r.x, r.y, r.w, y0 - r.y},
                                     {r.x, y1, r.w, r.y + r.h - y1},
                                     {r.x, y0, x0 - r.x, y1 - y0},
                                     {x1, y0, r.x + r.w - x1, y1 - y0}};
            for (const px_rect& p : parts)
                if (p.w > 0 && p.h > 0) left.push_back(p);
        }
        from = std::move(left);
    }
    return from;
}

// What to do with a hosted element's window for the compositor (D-057), from what is known now:
// `want` the backdrop is on; `marked` mdplay recorded a window it made layered; `same` that window
// is the element's window now; `layered` the window has WS_EX_LAYERED now; `mine` its layered
// attributes are still mdplay's (alpha 255, LWA_ALPHA alone). Only a window mdplay made layered is
// ever made plain again, and only while nothing else has changed its layering since; a window that
// is layered of its own accord is never touched.
enum class opaque_op { none, set, clear, forget };
inline opaque_op opaque_decide(bool want, bool marked, bool same, bool layered, bool mine) {
    if (want) {
        if (marked && same) return layered ? opaque_op::none : opaque_op::set;
        // Not ours (a new window, or none recorded): its own layering is left alone.
        if (layered) return marked ? opaque_op::forget : opaque_op::none;
        return opaque_op::set;
    }
    if (!marked) return opaque_op::none;
    if (same && layered && mine) return opaque_op::clear;
    return opaque_op::forget;
}

// The constant alpha mdplay gives an element's layered window (D-265), kept to 1..255: at 0 Windows
// gives the window no mouse input at all, so an element could be seen through and not clicked.
inline uint8_t layer_alpha(int32_t asked) {
    return static_cast<uint8_t>(std::clamp(asked, 1, 255));
}

// Whether a layered window's attributes are still the ones mdplay set: constant alpha alone
// (`flags` LWA_ALPHA, 2; a colour key is the element's own) at the alpha last given it.
inline bool layer_mine(uint8_t alpha, uint32_t flags, uint8_t given) {
    return flags == 2u && alpha == given;
}

// The answer to an alpha asked for an element's window (D-269): 0 when a backdrop is on (`opaque`)
// and the window did not get it (`set`), so what is under it must not count on it. With none on, the
// window gets it when it is made layered.
inline int32_t alpha_taken(bool opaque, bool set) {
    return !opaque || set ? 1 : 0;
}

// The listeners of foobar2000's UI configuration that mdplay answers (D-057): each registered once,
// in the order they came. `each` calls f on the listeners registered when a cycle starts, in that
// order, skipping one removed meanwhile (by an earlier listener of the same cycle); one added during
// the cycle waits for the next. Nothing here calls a listener but `f`.
template <typename T> struct cfg_listeners {
    std::vector<T*> list;
    void add(T* cb) {
        if (cb && !has(cb)) list.push_back(cb);
    }
    void remove(T* cb) { list.erase(std::remove(list.begin(), list.end(), cb), list.end()); }
    bool has(T* cb) const { return std::find(list.begin(), list.end(), cb) != list.end(); }
    template <typename F> void each(F f) {
        const std::vector<T*> all = list;
        for (T* cb : all)
            if (has(cb)) f(cb);
    }
};

// The steps of a theme change, in order: foobar2000's listeners before the elements (a dark mode
// hook puts a control back to its theme's colours, and the element's own must come after it), fonts
// before colours, and the old fonts let go only once everyone has heard of the new ones.
enum class cfg_step { listeners_fonts, elements_fonts, listeners_colors, elements_colors, drop_old_fonts };
inline std::vector<cfg_step> theme_cycle(bool colors, bool fonts) {
    std::vector<cfg_step> out;
    if (fonts) {
        out.push_back(cfg_step::listeners_fonts);
        out.push_back(cfg_step::elements_fonts);
    }
    if (colors) {
        out.push_back(cfg_step::listeners_colors);
        out.push_back(cfg_step::elements_colors);
    }
    if (fonts) out.push_back(cfg_step::drop_old_fonts);
    return out;
}

// ---- F2's tag edit (D-182) ---------------------------------------

inline bool is_multivalue_field(std::string_view fields, std::string_view field) {
    const auto upper = [](char c) { return c >= 'a' && c <= 'z' ? c - 'a' + 'A' : c; };
    while (!fields.empty()) {
        const size_t end = fields.find(';');
        auto name = fields.substr(0, end);
        const size_t first = name.find_first_not_of(" \t");
        if (first != std::string_view::npos) {
            name = name.substr(first, name.find_last_not_of(" \t") - first + 1);
            if (std::equal(name.begin(), name.end(), field.begin(), field.end(),
                    [&](char a, char b) { return upper(a) == upper(b); })) return true;
        }
        if (end == std::string_view::npos) break;
        fields.remove_prefix(end + 1);
    }
    return false;
}

// Only configured multi-value fields use the Properties separator. An empty draft removes a field.
inline std::vector<std::string> tag_values(std::string_view text, bool split) {
    if (text.empty()) return {};
    if (!split) return {std::string(text)};
    std::vector<std::string> out;
    size_t at = 0;
    while (at <= text.size()) {
        const size_t end = text.find(';', at);
        const size_t stop = end == std::string_view::npos ? text.size() : end;
        if (stop > at) out.emplace_back(text.substr(at, stop - at));
        if (end == std::string_view::npos) break;
        at = end + 1;
        while (at < text.size() && text[at] == ' ') ++at;
    }
    return out;
}

inline bool field_values_editable(bool split, size_t count) {
    return split || count < 2;
}

inline bool is_local_field_target(std::string_view path) {
    return path.starts_with("file://") || path.starts_with("file-relative://");
}

template <typename HandleAt, typename Add>
void copy_unique_field_targets(size_t count, HandleAt handle_at, Add add) {
    std::unordered_set<decltype(handle_at(size_t{}))> seen;
    for (size_t i = 0; i < count; ++i) {
        if (seen.insert(handle_at(i)).second) add(i);
    }
}

enum class field_scope { none, focus, selection };

template <typename IsSelected>
field_scope field_edit_scope(size_t count, size_t focus, IsSelected is_selected) {
    if (focus >= count) return field_scope::none;
    return is_selected(focus) ? field_scope::selection : field_scope::focus;
}

// Keep enough room for the display separators and the final NUL. The editor is single-line.
template <typename Read>
bool read_field_values(size_t count, size_t cap, Read read, std::vector<std::string>& out) {
    size_t bytes = 0;
    for (size_t i = 0; i < count; ++i) {
        const std::string_view value = read(i);
        const size_t separator = i == 0 ? 0 : 2;
        if (separator >= cap - bytes || value.size() >= cap - bytes - separator
                || value.find_first_of("\r\n") != std::string_view::npos) return false;
        bytes += value.size() + separator;
        out.emplace_back(value);
    }
    return true;
}

struct field_draft_values {
    std::optional<std::vector<std::string>> first;
    bool multiple = false;

    void add(std::vector<std::string> values) {
        if (first) multiple |= *first != values;
        else first.emplace(std::move(values));
    }

    std::string text() const {
        std::string shown;
        if (!first || multiple) return shown;
        for (size_t i = 0; i < first->size(); ++i) {
            if (i) shown += "; ";
            shown += (*first)[i];
        }
        return shown;
    }
};

template <typename Read>
bool field_values_match(const std::vector<std::string>& expected, size_t count, Read read) {
    if (expected.size() != count) return false;
    for (size_t i = 0; i < count; ++i) {
        if (expected[i] != read(i)) return false;
    }
    return true;
}

template <typename Read, typename Remove, typename Add>
bool apply_field_values(bool split, const std::vector<std::string>& expected, size_t count,
        Read read, Remove remove, Add add) {
    if (!field_values_editable(split, count) || field_values_match(expected, count, read))
        return false;
    remove();
    for (const auto& value : expected) add(value);
    return true;
}

// Check each captured target again immediately before handing the batch to the updater.
template <typename Writable, typename Submit>
size_t submit_field_update(size_t count, Writable writable, Submit submit) {
    if (count == 0) return 0;
    for (size_t i = 0; i < count; ++i) {
        if (!writable(i)) return 0;
    }
    submit();
    return count;
}

// Register and cancel under one lock. The caller keeps the token alive throughout
// enter/leave and clears its live flag BEFORE calling cancel. A late arrival or
// a waiter therefore sees cancellation even if no abort was registered yet.
template<class Abort>
class http_gate {
    std::mutex mutex;
    std::condition_variable changed;
    std::map<Abort*, const void*> active;
    bool stopped = false;
public:
    template<class Live>
    bool enter(const void* token, Abort& abort, Live live) {
        std::unique_lock lock(mutex);
        changed.wait(lock, [&] { return stopped || !live() || active.size() < 2; });
        if (stopped || !live()) return false;
        active.emplace(&abort, token);
        return true;
    }
    void leave(Abort& abort) {
        std::lock_guard lock(mutex);
        active.erase(&abort);
        changed.notify_all();
    }
    void cancel(const void* token) {
        std::lock_guard lock(mutex);
        if (!token) stopped = true;
        for (const auto& [abort, owner] : active)
            if (!token || token == owner) abort->abort();
        changed.notify_all();
    }
};
