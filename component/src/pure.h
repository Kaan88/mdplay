#pragma once
// The shim's arithmetic, kept out of the SDK so it can be built and run without foobar2000
// (pure_test.cpp, rule 2). host.cpp reaches this arithmetic only through these functions, so what
// the test program proves is the code the component ships.
//
// Nothing here may throw, underflow or read outside the data it is given (rule 10): every bound is
// checked before it is used, and the only byte arithmetic is index arithmetic over the caller's
// sizes.
#include <cstdint>
#include <cstring>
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
