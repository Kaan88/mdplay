#pragma once
// The shim's arithmetic, kept out of the SDK so it can be built and run without foobar2000
// (pure_test.cpp, rule 2). host.cpp reaches this arithmetic only through these functions, so what
// the test program proves is the code the component ships.
//
// Nothing here may throw, underflow or read outside the data it is given (rule 10): every bound is
// checked before it is used, and the only byte arithmetic is index arithmetic over the caller's
// sizes. The one exception is `ctx_flatten`, which allocates and calls the node type's methods
// (component code when `N` is `contextmenu_node`); it is only called inside `MDP_TRY`.
#include <cstdint>
#include <cstring>
#include <string>
#include <string_view>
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

// The start item of every group: 0, then every i whose key differs from i - 1's. `out` is
// replaced.
inline void group_starts(const uint64_t* keys, size_t n, std::vector<int32_t>& out) {
    out.clear();
    if (!keys) return;
    for (size_t i = 0; i < n && i <= static_cast<size_t>(INT32_MAX); ++i) {
        if (i == 0 || keys[i] != keys[i - 1]) out.push_back(static_cast<int32_t>(i));
    }
}

// The album-group state (D-018): which generation the built starts belong to, what state the
// groups are in, and whether an info-only change asked for one more build. Main thread only.
struct group_fsm {
    enum state { stale, building, ready, failed };
    enum done { ignore, install, ask_again, fail };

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

// ---- the playlist's right-click menu (Phase 3 slice 2b, D-020) --------------------------------
// The row limits and the SDK's node types and flags as plain integers, so the walk can be tested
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

// Generations: the next one after g, skipping 0; whether a request for `gen` may act on the kept
// menu (held: a menu is kept; cur: its generation).
inline uint32_t ctx_gen_next(uint32_t g) {
    const uint32_t next = g + 1u;
    return next ? next : 1u;
}
inline bool ctx_gen_ok(bool held, uint32_t cur, uint32_t gen) {
    return held && gen != 0 && gen == cur;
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
