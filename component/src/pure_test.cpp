// The shim's pure arithmetic, tested without foobar2000: pure.h is the code host.cpp ships, so a
// check that fails here is a fault in the component. Never part of the DLL (not in the vcxproj);
// built and run by our own step: cl /std:c++20 /EHsc /W4 /WX pure_test.cpp.
//
// Each check fails if the fix it covers in pure.h is reverted: the cut without the boundary walk
// returns 1023, the one without the k > 0 guard underflows, the packing without the NUL room
// overruns the buffer, and the state machine's generation, dirty and failure rules each have a
// check of their own. The art queue's newest-first order, its 16-job cap, the results table's
// take-once rule and the id wrap each have one too.
#include <cmath>
#include <chrono>
#include <limits>
#define MDPLAY_TAP_TEST_HOOK
#include "pure.h"
#include "drag_origin.h"
#include "status_totals.h"
#include "titleformat_cache.h"
#include <cstdio>
#include <stdexcept>
#include <string>
#include <utility>
#include <thread>
#include <vector>

namespace console {
    static bool fail_report = false;
    static int reports = 0;

    inline void complain(const char*, const std::exception&) {
        ++reports;
        if (fail_report) throw std::runtime_error("console failed");
    }
}

#include "shim_guards.h"

static int g_failed = 0;

#define CHECK(cond)                                                              \
    do {                                                                         \
        if (!(cond)) {                                                           \
            std::printf("FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond);          \
            ++g_failed;                                                          \
        }                                                                        \
    } while (0)

static void check_utf8_cut() {
    std::string e;  // 2000 bytes of the two-byte character é
    for (int i = 0; i < 1000; ++i) e += "\xC3\xA9";
    CHECK(utf8_cut(e.data(), e.size(), 1023) == 1022);
    CHECK(utf8_cut("\x80" "abc", 4, 0) == 0);          // max 0, no underflow
    CHECK(utf8_cut("\x80\x80\x80\x80", 4, 3) == 0);    // continuation bytes down to 0
    CHECK(utf8_cut("abc", 3, 10) == 3);                // already fits
    CHECK(utf8_cut("abc", 3, 3) == 3);
    CHECK(utf8_cut("", 0, 0) == 0);
    CHECK(utf8_cut(e.data(), e.size(), 1024) == 1024);  // a cut before the next character
}

static void check_pack_row() {
    char buf[4096];
    std::string big(2000, 'a');
    std::string_view three[3] = {std::string_view(big), std::string_view("b"), std::string_view("c")};
    std::string_view one[1] = {std::string_view(big)};

    // cap == count: one empty text each, every byte a NUL, count returned
    std::string_view empty[2] = {std::string_view(), std::string_view()};
    memset(buf, 'x', sizeof buf);
    CHECK(pack_row(empty, 2, buf, 2) == 2);
    CHECK(buf[0] == 0 && buf[1] == 0 && buf[2] == 'x');

    // a long first text leaves room for the NUL of every text after it
    memset(buf, 'x', sizeof buf);
    CHECK(pack_row(three, 3, buf, 1000) == 1000);
    CHECK(buf[996] == 'a' && buf[997] == 0 && buf[998] == 0 && buf[999] == 0);

    // with room to spare the later texts are there, each after its own NUL
    memset(buf, 'x', sizeof buf);
    CHECK(pack_row(three, 3, buf, 2048) == 1028);
    CHECK(buf[1022] == 'a' && buf[1023] == 0 && buf[1024] == 'b' && buf[1025] == 0);
    CHECK(buf[1026] == 'c' && buf[1027] == 0);

    // each text is capped at k_cell_max - 1 bytes, however large the buffer
    memset(buf, 'x', sizeof buf);
    CHECK(pack_row(one, 1, buf, 4096) == 1024);
    CHECK(buf[1022] == 'a' && buf[1023] == 0 && buf[1024] == 'x');

    // argument faults
    CHECK(pack_row(three, 3, buf, 2) == -1);  // cap < count
    CHECK(pack_row(three, 0, buf, 8) == -1);
    std::string_view many[17] = {};
    CHECK(pack_row(many, 17, buf, 4096) == -1);
    CHECK(pack_row(many, 16, buf, 4096) == 16);
    CHECK(pack_row(nullptr, 1, buf, 8) == -1);
    CHECK(pack_row(one, 1, nullptr, 8) == -1);
}

static void check_group_starts() {
    std::vector<int32_t> out;
    const uint64_t keys[6] = {1, 1, 2, 2, 2, 1};
    group_starts(keys, 6, out);
    CHECK((out == std::vector<int32_t>{0, 2, 5}));

    group_starts(nullptr, 0, out);
    CHECK(out.empty());

    const uint64_t one[1] = {7};
    group_starts(one, 1, out);
    CHECK((out == std::vector<int32_t>{0}));
}

static void check_is_identity() {
    const size_t same[4] = {0, 1, 2, 3};
    const size_t moved[4] = {0, 2, 1, 3};
    CHECK(is_identity(same, 4));
    CHECK(!is_identity(moved, 4));
    CHECK(is_identity(nullptr, 0));
    CHECK(!is_identity(nullptr, 2));
    CHECK(is_identity(moved, 1));
}

static void check_group_blanks() {
    // An empty key is the blank key, and only an empty one: no text hashes to it.
    CHECK(group_key_value("", 0) == k_blank_key);
    CHECK(group_key_value(nullptr, 3) == k_blank_key);
    CHECK(group_key_value("?", 1) != k_blank_key);
    CHECK(group_key_value("a", 1) == key_hash("a", 1));
    CHECK(group_key_value("ab", 1) == group_key_value("a", 1));

    // Two streams, an album of two, one untagged file: the blank runs are groups of their own.
    const uint64_t keys[5] = {0, 0, 9, 9, 0};
    std::vector<int32_t> starts;
    group_starts(keys, 5, starts);
    CHECK((starts == std::vector<int32_t>{0, 2, 4}));
    std::vector<uint8_t> blank;
    group_blanks(keys, 5, starts, blank);
    CHECK((blank == std::vector<uint8_t>{1, 0, 1}));

    // A start outside the keys is not blank; no keys, nothing blank.
    group_blanks(keys, 5, std::vector<int32_t>{0, 7, -1}, blank);
    CHECK((blank == std::vector<uint8_t>{1, 0, 0}));
    group_blanks(nullptr, 0, starts, blank);
    CHECK((blank == std::vector<uint8_t>{0, 0, 0}));
}

static void check_group_levels() {
    std::vector<int32_t> starts;
    std::vector<uint8_t> flags;
    // One level: exactly group_starts and group_blanks, no other bit.
    const uint64_t keys[6] = {0, 0, 9, 9, 9, 4};
    group_levels(keys, nullptr, 6, starts, flags);
    std::vector<int32_t> s1;
    std::vector<uint8_t> b1;
    group_starts(keys, 6, s1);
    group_blanks(keys, 6, s1, b1);
    CHECK(starts == s1);
    CHECK(flags == b1);

    // Two levels: an artist (7) with two albums (1, 2), the second in two runs of a blank and a
    // named subkey; then another artist whose first album has the same subkey as the one before.
    const uint64_t top[7] = {7, 7, 7, 7, 7, 8, 8};
    const uint64_t sub[7] = {1, 1, 2, 0, 0, 0, 3};
    group_levels(top, sub, 7, starts, flags);
    CHECK((starts == std::vector<int32_t>{0, 2, 3, 5, 6}));
    CHECK((flags == std::vector<uint8_t>{0, k_group_sub_only,
        static_cast<uint8_t>(k_group_sub_only | k_group_sub_blank), k_group_sub_blank,
        k_group_sub_only}));

    // A blank group key with a named subkey keeps both facts.
    const uint64_t t2[2] = {0, 0};
    const uint64_t u2[2] = {5, 6};
    group_levels(t2, u2, 2, starts, flags);
    CHECK((starts == std::vector<int32_t>{0, 1}));
    CHECK((flags == std::vector<uint8_t>{k_group_blank,
        static_cast<uint8_t>(k_group_blank | k_group_sub_only)}));

    group_levels(nullptr, sub, 7, starts, flags);
    CHECK(starts.empty() && flags.empty());
}

static void check_group_fsm() {
    {   // a completion with an older generation is ignored
        group_fsm f;
        const uint32_t g1 = f.begin(true);
        f.invalidate(false);
        const uint32_t g2 = f.begin(true);
        CHECK(g1 != g2);
        CHECK(f.complete(g1, true) == group_fsm::ignore);
        CHECK(f.st == group_fsm::building);
        CHECK(f.complete(g2, true) == group_fsm::install);
        CHECK(f.st == group_fsm::ready);
    }
    {   // invalidate while building bumps the generation and the late completion is ignored
        group_fsm f;
        const uint32_t g = f.begin(true);
        CHECK(f.invalidate(false));
        CHECK(f.gen != g);
        CHECK(f.st == group_fsm::stale);
        CHECK(f.complete(g, true) == group_fsm::ignore);
    }
    {   // an info-only invalidate while building keeps the generation and asks for one more build
        group_fsm f;
        const uint32_t g = f.begin(true);
        CHECK(!f.invalidate(true));
        CHECK(f.gen == g);
        CHECK(f.dirty);
        CHECK(f.st == group_fsm::building);
        CHECK(f.complete(g, true) == group_fsm::ask_again);
        CHECK(!f.dirty);
        CHECK(f.st == group_fsm::stale);
        CHECK(f.gen == g);
    }
    {   // an info-only invalidate when nothing is building is a full one
        group_fsm f;
        const uint32_t g = f.begin(true);
        CHECK(f.complete(g, true) == group_fsm::install);
        CHECK(f.invalidate(true));
        CHECK(f.gen == g + 1);
        CHECK(f.st == group_fsm::stale);
    }
    {   // a failed completion goes to failed
        group_fsm f;
        const uint32_t g = f.begin(true);
        CHECK(f.complete(g, false) == group_fsm::fail);
        CHECK(group_fsm::notify(group_fsm::fail));
        CHECK(!group_fsm::notify(f.complete(g, true)));
        CHECK(f.st == group_fsm::failed);
    }
    {   // a full invalidate clears dirty
        group_fsm f;
        f.begin(true);
        CHECK(!f.invalidate(true));
        CHECK(f.dirty);
        CHECK(f.invalidate(false));
        CHECK(!f.dirty);
        CHECK(f.st == group_fsm::stale);
    }
    {   // the main-thread build runs through the same machine and installs
        group_fsm f;
        const uint32_t g = f.begin(false);
        CHECK(f.st == group_fsm::building);
        CHECK(f.gen == g);
        CHECK(f.complete(g, true) == group_fsm::install);
        CHECK(f.st == group_fsm::ready);
    }
    {   // an info-only change during a main-thread build is not lost: the state goes stale and the
        // next ask rebuilds, instead of the completion silently installing
        group_fsm f;
        const uint32_t g = f.begin(false);
        CHECK(!f.invalidate(true));
        CHECK(f.gen == g);
        CHECK(f.dirty);
        CHECK(f.st == group_fsm::building);
        CHECK(f.complete(g, true) == group_fsm::ask_again);
        CHECK(f.st == group_fsm::stale);
        CHECK(!f.dirty);
        CHECK(f.gen == g);
    }
    {   // a completion that does not belong to a running build is ignored
        group_fsm f;
        CHECK(f.complete(0, true) == group_fsm::ignore);
    }
}

// A menu node for the walk test: the shape contextmenu_node has, with the calls it receives
// counted, so the test can assert which methods the walk must not touch.
struct test_node {
    int type = k_sdk_command;
    const char* name = "command";
    unsigned display_flags = 0;
    unsigned command_id = 0;
    std::vector<test_node*> children;
    int id_calls = 0;
    int kid_calls = 0;
    int flag_calls = 0;

    int get_type() { return type; }
    const char* get_name() { return name; }
    size_t get_num_children() {
        ++kid_calls;
        return children.size();
    }
    test_node* get_child(size_t i) { return children[i]; }
    unsigned get_display_flags() {
        ++flag_calls;
        return display_flags;
    }
    unsigned get_id() {
        ++id_calls;
        return command_id;
    }
};

static void check_ctx_flags() {
    CHECK(ctx_flags(0) == 0);
    CHECK(ctx_flags(k_sdk_checked) == k_ctx_checked);
    CHECK(ctx_flags(k_sdk_checked | k_sdk_radio) == (k_ctx_checked | k_ctx_radio));
    CHECK(ctx_flags(k_sdk_radio) == (k_ctx_checked | k_ctx_radio));
    CHECK(ctx_flags(k_sdk_disabled) == k_ctx_disabled);
    CHECK(ctx_flags(k_sdk_grayed) == k_ctx_disabled);
    CHECK(ctx_flags(k_sdk_disabled | k_sdk_grayed) == k_ctx_disabled);
}

static void check_ctx_select_plan() {
    // the clear plans win outright
    CHECK(ctx_select_plan(0, 0, 10, true) == ctx_sel_clear);
    CHECK(ctx_select_plan(-1, 0, 10, true) == ctx_sel_clear);
    CHECK(ctx_select_plan(3, 0, 0, false) == ctx_sel_clear);
    // a valid range keeps an all-selected one and replaces any other
    CHECK(ctx_select_plan(3, 1, 10, false) == ctx_sel_replace);
    CHECK(ctx_select_plan(3, 1, 10, true) == ctx_sel_keep);
    CHECK(ctx_select_plan(0, 10, 10, false) == ctx_sel_replace);
    CHECK(ctx_select_plan(9, 1, 10, true) == ctx_sel_keep);
    // invalid ranges: signs first, then the range, compared without overflowing
    CHECK(ctx_select_plan(-1, 1, 10, false) == ctx_sel_ignore);
    CHECK(ctx_select_plan(3, -1, 10, false) == ctx_sel_ignore);
    CHECK(ctx_select_plan(10, 1, 10, false) == ctx_sel_ignore);
    CHECK(ctx_select_plan(8, 3, 10, false) == ctx_sel_ignore);
    CHECK(ctx_select_plan(5, INT32_MAX, 10, false) == ctx_sel_ignore);
    CHECK(ctx_select_plan(9, INT32_MAX, 10, false) == ctx_sel_ignore);
    CHECK(ctx_select_plan(INT32_MAX, INT32_MAX, 10, false) == ctx_sel_ignore);
}

static void check_range_focus() {
    // a focus inside the range is kept, at either end too
    CHECK(range_focus(10, 3, 11) == 11);
    CHECK(range_focus(10, 3, 10) == 10);
    CHECK(range_focus(10, 3, 12) == 12);
    // one outside it, on either side, or none at all, takes the first item
    CHECK(range_focus(10, 3, 13) == 10);
    CHECK(range_focus(10, 3, 9) == 10);
    CHECK(range_focus(10, 3, -1) == 10);
    CHECK(range_focus(0, 1, INT32_MAX) == 0);
    CHECK(range_focus(0, 1, 0) == 0);
}

static void check_range_stays_in_the_playlist_it_started_in() {
    constexpr size_t no_playlist = std::numeric_limits<size_t>::max();
    struct fake_playlist {
        size_t active = 0;
        int active_reads = 0;
        std::vector<size_t> counts, selections, focuses, scrolls;
        std::pair<size_t, size_t> selected_range{};
        size_t focused = 0, scrolled = 0;

        size_t get_active_playlist() { ++active_reads; return active; }
        size_t playlist_get_item_count(size_t pl) {
            counts.push_back(pl);
            return pl == 0 ? 12 : 1; // The chosen item is not even valid in B.
        }
        void playlist_set_selection(size_t pl, bool, std::pair<size_t, size_t> range) {
            selections.push_back(pl);
            selected_range = range;
            active = 1; // A synchronous callback switches A to B.
        }
        void playlist_set_focus_item(size_t pl, size_t item) { focuses.push_back(pl); focused = item; }
        void playlist_ensure_visible(size_t pl, size_t item) { scrolls.push_back(pl); scrolled = item; }
    } pm;
    const auto range = [](size_t first, size_t len) { return std::pair{first, len}; };
    select_playlist_range(pm, no_playlist, 9, 9, 11, true, range);
    CHECK(pm.active == 1);
    CHECK(pm.active_reads == 1);
    CHECK(pm.counts == std::vector<size_t>{0});
    CHECK(pm.selections == std::vector<size_t>{0});
    CHECK(pm.focuses == std::vector<size_t>{0});
    CHECK(pm.scrolls == std::vector<size_t>{0});
    CHECK(pm.selected_range.first == 9 && pm.selected_range.second == 3);
    CHECK(pm.focused == 11 && pm.scrolled == 11);

    pm = {};
    select_playlist_range(pm, no_playlist, 9, 1, 9, true, range);
    CHECK(pm.selections == std::vector<size_t>{0});
    CHECK(pm.selected_range.first == 9 && pm.selected_range.second == 1);
    CHECK(pm.focused == 9 && pm.scrolled == 9);

    pm = {};
    select_playlist_range(pm, no_playlist, 12, 1, 12, true, range);
    CHECK(pm.counts == std::vector<size_t>{0});
    CHECK(pm.selections.empty() && pm.focuses.empty() && pm.scrolls.empty());
    pm = {};
    pm.active = no_playlist;
    select_playlist_range(pm, no_playlist, 0, 1, 0, true, range);
    CHECK(pm.counts.empty());
    CHECK(pm.selections.empty() && pm.focuses.empty() && pm.scrolls.empty());
}

static int failing_value_entry() { MDP_TRY
    throw std::runtime_error("setter failed");
MDP_CATCH(-1)
}

static void failing_void_entry() { MDP_TRY
    throw std::runtime_error("setter failed");
MDP_CATCH_VOID
}

static void check_throwing_console_does_not_escape_shim_guards() {
    for (bool fail_report : {false, true}) {
        console::reports = 0;
        console::fail_report = fail_report;
        bool value_fell_back = false;
        bool void_returned = false;
        try { value_fell_back = failing_value_entry() == -1; } catch (...) {}
        try { failing_void_entry(); void_returned = true; } catch (...) {}
        CHECK(value_fell_back);
        CHECK(void_returned);
        CHECK(console::reports == 2);
    }
}

static bool order_is(const std::vector<uint8_t>& sel, size_t to, std::vector<size_t> want) {
    std::vector<size_t> got(sel.size(), 99);
    return move_order(sel.data(), sel.size(), to, got.data()) && got == want;
}

static void check_pls_lock_bits() {
    CHECK(pls_lock_bits(false, false, false, false) == 0);
    // A lock that refuses nothing the UI asks about is still marked.
    CHECK(pls_lock_bits(true, false, false, false) == k_pls_locked);
    CHECK(pls_lock_bits(true, true, false, true) == (k_pls_no_rename | k_pls_no_add | k_pls_locked));
    CHECK(pls_lock_bits(true, true, true, true) == 15u);
    // A filter answered while no lock is reported present still marks the playlist.
    CHECK(pls_lock_bits(false, false, false, true) == (k_pls_no_add | k_pls_locked));
    CHECK(pls_recycled_listed(0) == 0 && pls_recycled_listed(3) == 3);
    CHECK(pls_recycled_listed(64) == 64 && pls_recycled_listed(65) == 64);
    CHECK(pls_recycled_listed((size_t)-1) == 64);
}

static void check_move_order() {
    // One item down and up; the drop index counts in the list as it is before the move.
    CHECK(order_is({1, 0, 0, 0}, 3, {1, 2, 0, 3}));
    CHECK(order_is({1, 0, 0, 0}, 4, {1, 2, 3, 0}));
    CHECK(order_is({0, 0, 0, 1}, 0, {3, 0, 1, 2}));
    CHECK(order_is({0, 0, 0, 1}, 1, {0, 3, 1, 2}));
    // A scattered selection lands together, in its own order, the rest keeping theirs.
    CHECK(order_is({1, 0, 1, 0, 1}, 2, {1, 0, 2, 4, 3}));
    CHECK(order_is({0, 1, 0, 1, 0}, 5, {0, 2, 4, 1, 3}));
    CHECK(order_is({0, 1, 0, 1, 0}, 0, {1, 3, 0, 2, 4}));
    // A drop inside or beside the selection that leaves the order as it is: nothing to do.
    std::vector<size_t> o(4, 99);
    const uint8_t mid[] = {0, 1, 1, 0};
    CHECK(!move_order(mid, 4, 1, o.data()));
    CHECK(!move_order(mid, 4, 2, o.data()));
    CHECK(!move_order(mid, 4, 3, o.data()));
    // Nothing selected, a drop past the end, no buffers, an empty list.
    const uint8_t none[] = {0, 0, 0, 0};
    CHECK(!move_order(none, 4, 0, o.data()));
    CHECK(!move_order(mid, 4, 5, o.data()));
    CHECK(!move_order(nullptr, 4, 0, o.data()));
    CHECK(!move_order(mid, 4, 0, nullptr));
    CHECK(!move_order(none, 0, 0, o.data()));
    // Everything selected moves nowhere.
    const uint8_t all[] = {1, 1, 1};
    CHECK(!move_order(all, 3, 0, o.data()));
    CHECK(!move_order(all, 3, 3, o.data()));
}

static void check_ctx_gen() {
    CHECK(ctx_gen_next(0) == 1);
    CHECK(ctx_gen_next(5) == 6);
    CHECK(ctx_gen_next(UINT32_MAX) == 1);
    CHECK(ctx_gen_ok(true, 4, 4));
    CHECK(!ctx_gen_ok(true, 4, 3));
    CHECK(!ctx_gen_ok(false, 4, 4));
    CHECK(!ctx_gen_ok(true, 0, 0));
    CHECK(!ctx_gen_ok(false, 0, 5));
}

static void check_ctx_flatten() {
    // depth first, a popup followed by its own children at depth + 1
    test_node leaf;
    leaf.name = "Play";
    test_node popup;
    popup.type = k_sdk_group;
    popup.name = "Sort";
    test_node inner;
    inner.name = "Sort by artist";
    test_node sep;
    sep.type = k_sdk_separator;
    sep.name = "---";
    test_node second;
    second.name = "Properties";
    second.command_id = 7;
    popup.children = {&inner};
    test_node root;
    root.type = k_sdk_group;
    root.children = {&leaf, &popup, &sep, &second};
    std::vector<ctx_row> rows;
    CHECK(!ctx_flatten(&root, 0, rows));
    CHECK(rows.size() == 5);
    CHECK(rows[0].kind == k_ctx_command && rows[0].depth == 0 && rows[0].label == "Play");
    CHECK(rows[1].kind == k_ctx_popup && rows[1].depth == 0 && rows[1].label == "Sort");
    CHECK(rows[2].kind == k_ctx_command && rows[2].depth == 1 && rows[2].label == "Sort by artist");
    CHECK(rows[3].kind == k_ctx_separator && rows[3].depth == 0 && rows[3].label.empty());
    CHECK(rows[3].id == -1);
    CHECK(rows[4].kind == k_ctx_command && rows[4].depth == 0 && rows[4].id == 7);
    // what the walk must not touch
    CHECK(popup.id_calls == 0);    // get_id is a command's only
    CHECK(sep.id_calls == 0);      // nor a separator's
    CHECK(sep.flag_calls == 0);    // and a separator has no display flags
    CHECK(leaf.kid_calls == 0);    // get_num_children is a popup's only
    CHECK(sep.kid_calls == 0);
    CHECK(leaf.id_calls == 1 && leaf.flag_calls == 1);
    CHECK(popup.flag_calls == 1 && popup.kid_calls == 1);

    // a null child, a negative id and an unknown type are all skipped
    test_node negative;
    negative.name = "negative";
    negative.command_id = 0xFFFFFFFFu;  // (int)get_id() is -1
    test_node unknown;
    unknown.type = 9;
    unknown.name = "unknown";
    test_node kept;
    kept.name = "kept";
    test_node root2;
    root2.type = k_sdk_group;
    root2.children = {nullptr, &negative, &kept, &unknown};
    rows.clear();
    CHECK(!ctx_flatten(&root2, 0, rows));
    CHECK(rows.size() == 1 && rows[0].label == "kept");
    CHECK(negative.id_calls == 1);  // asked, then refused
    CHECK(unknown.id_calls == 0 && unknown.flag_calls == 0 && unknown.kid_calls == 0);

    // a null name is ""
    test_node anonymous;
    anonymous.name = nullptr;
    test_node root3;
    root3.type = k_sdk_group;
    root3.children = {&anonymous};
    rows.clear();
    CHECK(!ctx_flatten(&root3, 0, rows));
    CHECK(rows.size() == 1 && rows[0].label.empty());

    // a long multibyte name is cut on a character boundary, never mid-character
    std::string long_name;
    for (int i = 0; i < 300; ++i) long_name += "\xC3\xA9";  // 600 bytes
    test_node long_node;
    long_node.name = long_name.c_str();
    test_node root4;
    root4.type = k_sdk_group;
    root4.children = {&long_node};
    rows.clear();
    CHECK(!ctx_flatten(&root4, 0, rows));
    CHECK(rows.size() == 1);
    CHECK(rows[0].label.size() == 510);  // <= 511, and a whole two-byte character
    CHECK(rows[0].label == long_name.substr(0, 510));

    // a popup at the depth cap is listed with no children and the walk says it cut
    test_node top;
    top.type = k_sdk_group;
    std::vector<test_node> chain(17);
    for (auto& n : chain) {
        n.type = k_sdk_group;
        n.name = "popup";
    }
    top.children = {&chain[0]};
    for (size_t i = 0; i + 1 < chain.size(); ++i) chain[i].children = {&chain[i + 1]};
    rows.clear();
    CHECK(ctx_flatten(&top, 0, rows));
    CHECK(rows.size() == 16);
    CHECK(rows.back().depth == 15 && rows.back().kind == k_ctx_popup);
    CHECK(chain[15].kid_calls == 0);  // the deepest one was not walked

    // the row cap stops at 4096 and says so
    std::vector<test_node> many(5000);
    test_node wide;
    wide.type = k_sdk_group;
    for (auto& n : many) {
        n.name = "command";
        wide.children.push_back(&n);
    }
    rows.clear();
    CHECK(ctx_flatten(&wide, 0, rows));
    CHECK(rows.size() == 4096);

    // and a tree that is not a group has no children at all
    rows.clear();
    CHECK(!ctx_flatten(&leaf, 0, rows));
    CHECK(rows.empty() && leaf.kid_calls == 0);
    CHECK(!ctx_flatten<test_node>(nullptr, 0, rows));
    CHECK(rows.empty());
}

// A menu_tree_item stand-in for mm_flatten: the three types, menu_flags, and a count of the calls
// the walk must not make (childCount of a command or a separator).
struct test_item {
    int kind = k_mm_command;
    const char* label = "command";
    uint32_t fl = 0;
    std::vector<test_item*> kids;
    int kid_calls = 0;
    int type() { return kind; }
    size_t childCount() {
        ++kid_calls;
        return kids.size();
    }
    test_item* childAt(size_t i) { return kids[i]; }
    const char* name() { return label; }
    uint32_t flags() { return fl; }
};

struct test_top {
    uint32_t priority;
    int name;
};

// The top-level menus are sorted by priority, equal ones kept in order, before the cap cuts.
static void check_mm_order() {
    std::vector<test_top> tops{{5, 0}, {1, 1}, {5, 2}, {0, 3}, {9, 4}};
    mm_order(tops, 3);
    CHECK(tops.size() == 3);
    CHECK(tops[0].name == 3 && tops[1].name == 1 && tops[2].name == 0);
    std::vector<test_top> few{{2, 0}, {1, 1}};
    mm_order(few, 32);
    CHECK(few.size() == 2 && few[0].name == 1 && few[1].name == 0);
}

static void check_mm() {
    CHECK(mm_flags(0) == 0);
    CHECK(mm_flags(k_mm_checked) == k_ctx_checked);
    CHECK(mm_flags(k_mm_radio) == (k_ctx_checked | k_ctx_radio));
    CHECK(mm_flags(k_mm_disabled) == k_ctx_disabled);
    CHECK(mm_flags(k_mm_hidden) == 0);

    // depth first; a command's id is its index among the commands, kept with the item
    test_item open, recent, a, sep, hidden, exit;
    open.label = "Open...";
    recent.kind = k_mm_submenu;
    recent.label = "Recent";
    a.label = "a.flac";
    a.fl = k_mm_radio;
    recent.kids = {&a};
    sep.kind = k_mm_separator;
    sep.label = "---";
    hidden.label = "Hidden";
    hidden.fl = k_mm_hidden;
    exit.label = "Exit";
    exit.fl = k_mm_disabled;
    test_item root;
    root.kind = k_mm_submenu;
    root.kids = {&open, nullptr, &recent, &sep, &hidden, &exit};
    std::vector<ctx_row> rows;
    std::vector<test_item*> items;
    CHECK(!mm_flatten(&root, 0, false, rows, items));
    CHECK(rows.size() == 5);
    CHECK(rows[0].kind == k_ctx_command && rows[0].id == 0 && rows[0].label == "Open...");
    CHECK(rows[1].kind == k_ctx_popup && rows[1].id == -1 && rows[1].label == "Recent");
    CHECK(rows[2].kind == k_ctx_command && rows[2].depth == 1 && rows[2].id == 1);
    CHECK(rows[2].flags == (k_ctx_checked | k_ctx_radio));
    CHECK(rows[3].kind == k_ctx_separator && rows[3].label.empty());
    CHECK(rows[4].label == "Exit" && rows[4].id == 2 && rows[4].flags == k_ctx_disabled);
    CHECK(items.size() == 3 && items[0] == &open && items[1] == &a && items[2] == &exit);
    CHECK(open.kid_calls == 0 && sep.kid_calls == 0);

    // Shift's full menu shows the default-hidden command
    rows.clear();
    items.clear();
    CHECK(!mm_flatten(&root, 0, true, rows, items));
    CHECK(rows.size() == 6 && rows[4].label == "Hidden" && items.size() == 4);

    // the depth cap: a submenu at depth 15 is listed without its children
    std::vector<test_item> chain(17);
    for (auto& n : chain) n.kind = k_mm_submenu;
    for (size_t i = 0; i + 1 < chain.size(); ++i) chain[i].kids = {&chain[i + 1]};
    test_item top;
    top.kind = k_mm_submenu;
    top.kids = {&chain[0]};
    rows.clear();
    items.clear();
    CHECK(mm_flatten(&top, 0, false, rows, items));
    CHECK(rows.size() == 16 && chain[15].kid_calls == 0);

    // the row cap
    std::vector<test_item> many(5000);
    test_item wide;
    wide.kind = k_mm_submenu;
    for (auto& n : many) wide.kids.push_back(&n);
    rows.clear();
    items.clear();
    CHECK(mm_flatten(&wide, 0, false, rows, items));
    CHECK(rows.size() == 4096 && items.size() == 4096);

    // a command or a null pointer has no children
    rows.clear();
    items.clear();
    CHECK(!mm_flatten(&open, 0, false, rows, items));
    CHECK(!mm_flatten<test_item*>(nullptr, 0, false, rows, items));
    CHECK(rows.empty() && items.empty());
}

// The command palette's list (D-038): each menu's title a popup at depth 0, its rows under it, the
// ids running on across menus; a menu with no command keeps its title; the walk stops where no
// root is given; a title begun at the row cap has its rows cut.
struct test_menu {
    std::string name;
    test_item* root;
};

static void check_mm_all() {
    test_item open, exit, play;
    open.label = "Open...";
    exit.label = "Exit";
    play.label = "Play";
    test_item file, view, playback;
    for (test_item* t : {&file, &view, &playback}) t->kind = k_mm_submenu;
    file.kids = {&open, &exit};
    playback.kids = {&play};
    std::vector<test_menu> tops{{"File", &file}, {"View", &view}, {"Playback", &playback}};
    auto give = [](const test_menu& t, test_item*& out) {
        out = t.root;
        return true;
    };
    std::vector<ctx_row> rows;
    std::vector<test_item*> items;
    CHECK(!mm_flatten_all(tops, give, false, rows, items));
    CHECK(rows.size() == 6);
    CHECK(rows[0].kind == k_ctx_popup && rows[0].depth == 0 && rows[0].label == "File");
    CHECK(rows[1].depth == 1 && rows[1].id == 0 && rows[2].id == 1);
    CHECK(rows[3].kind == k_ctx_popup && rows[3].label == "View");
    CHECK(rows[4].label == "Playback" && rows[5].id == 2 && rows[5].depth == 1);
    CHECK(items.size() == 3 && items[2] == &play);

    // no root for View (no manager): the walk stops there
    rows.clear();
    items.clear();
    auto stop = [](const test_menu& t, test_item*& out) {
        out = t.root;
        return t.name != "View";
    };
    CHECK(!mm_flatten_all(tops, stop, false, rows, items));
    CHECK(rows.size() == 3 && items.size() == 2);

    // the row cap: 4095 rows in the first menu, so the second's title is row 4096 with its rows cut
    // and a third is not begun
    std::vector<test_item> many(4094);
    test_item big;
    big.kind = k_mm_submenu;
    for (auto& n : many) big.kids.push_back(&n);
    std::vector<test_menu> capped{{"Big", &big}, {"File", &file}, {"Playback", &playback}};
    rows.clear();
    items.clear();
    CHECK(mm_flatten_all(capped, give, false, rows, items));
    CHECK(rows.size() == 4096 && rows[4095].label == "File" && items.size() == 4094);
}

static void check_http_status() {
    CHECK(http_status("HTTP/1.1 200 OK") == 200); // as foobar2000 returns it
    CHECK(http_status("HTTP/1.1 503 Service Temporarily Unavailable") == 503);
    CHECK(http_status("HTTP/2 404") == 404);
    CHECK(http_status("200 OK") == 200); // as the SDK documents it
    CHECK(http_status("204") == 204);
    for (const char* bad : {"", "HTTP/1.1", "HTTP/1.1 ", "20", "2000 OK", "OK", "099 No", "600 No", "-20 No", "HTTP/1.1 2x0"})
        CHECK(http_status(bad) == 0);
}

static void check_track_commands() {
    CHECK(extension_bit("foo_playcount") == 1);
    CHECK(extension_bit("foo_scrobbler") == 2);
    CHECK(extension_bit("Foo_PlayCount") == 1);
    CHECK(extension_bit("foo_scrobbler_other") == 0);
    CHECK(extension_bit("") == 0);
    const std::string id = "00112233-4455-6677-8899-aabbccddeeff";
    CHECK(popularity_path(id, 0) == L"/1/popularity/top-recordings-for-artist/00112233-4455-6677-8899-aabbccddeeff");
    CHECK(popularity_path(id, 1) == L"/1/popularity/top-release-groups-for-artist/00112233-4455-6677-8899-aabbccddeeff");
    CHECK(popularity_path(id, 2).empty());
    CHECK(popularity_path("/" + id.substr(1), 0).empty());
    std::vector<ctx_row> rows{
        {k_ctx_popup,0,0,-1,"Playback Statistics"}, {k_ctx_popup,1,0,-1,"Rating"},
        {k_ctx_command,2,0,4,"4"}, {k_ctx_command,2,0,9,"<not set>"},
        {k_ctx_popup,0,0,-1,"Scrobbler"}, {k_ctx_command,1,0,8,"Love"},
        {k_ctx_command,1,k_ctx_disabled,7,"Unlove"}};
    CHECK(track_command_id(rows,4)==4 && track_command_id(rows,0)==9);
    CHECK(track_command_id(rows,6)==8 && track_command_id(rows,7)==-1);
    rows.push_back({k_ctx_command,1,0,10,"Love"});
    CHECK(track_command_id(rows,6)==-1);
    rows.pop_back();
    rows[1].label = "Other";
    CHECK(track_command_id(rows,4)==-1);
    rows[4].label = "Other";
    CHECK(track_command_id(rows,6)==-1);
    CHECK(track_command_id({},0)==-1);
}

// The art queue, its results table and the id rule (D-021 §3.1): LIFO order, the drop at 17, a
// dropped id answering -1, a taken id forgotten, -2 while running, clear, and the int32 wrap.
static void check_art() {
    CHECK(art_network_url("WebDAV://host/a.mp3"));
    CHECK(art_network_url("unpack://zip|18|https://host/a.zip|song.mp3"));
    CHECK(art_network_url("unpack://zip|unpack://tar|webdavs://host/a.tar|b.zip|song.mp3"));
    CHECK(!art_network_url("private://source|https://host/a.zip|song.mp3"));
    CHECK(art_network_url("unpack://zip|https://host/a.zip|song.mp3"));
    CHECK(!art_network_url("unpack://zip|file://C:/local.zip|song.mp3"));
    for (auto path : {"HTTP://host/cover.mp3", "https:track", "ftp://x", "FtPs://x", "sftp://x",
             "mms://x", "rtsp://x", "RTMPTS://x", "icy://x", "udp://x", "smb://x"})
        CHECK(art_network_url(path));
    for (auto path : {"", "http", "http-local://x", "file://C:/http:/x", "C:\\x", "fixture:track:id"})
        CHECK(!art_network_url(path));
    CHECK(art_size_ok(1) && art_size_ok(88) && art_size_ok(512));
    CHECK(!art_size_ok(0) && !art_size_ok(-1) && !art_size_ok(513) && !art_size_ok(INT32_MAX));

    CHECK(art_id_next(0) == 1);
    CHECK(art_id_next(1) == 2);
    CHECK(art_id_next(INT32_MAX - 1) == INT32_MAX);
    CHECK(art_id_next(INT32_MAX) == 1);  // wrap skips 0 and the negatives

    art_queue q;
    CHECK(q.empty() && q.pop() == 0);
    CHECK(q.push(1) == 0);
    CHECK(q.push(2) == 0);
    CHECK(q.pop() == 2);  // the newest first: LIFO
    CHECK(q.pop() == 1);
    CHECK(q.pop() == 0);
    q.clear();
    CHECK(q.empty());

    // 17 waiting: the oldest is pushed out and returned to be dropped.
    for (int32_t i = 1; i <= 16; ++i) CHECK(q.push(i) == 0);
    CHECK(q.size() == 16);
    CHECK(q.push(17) == 1);
    CHECK(q.size() == 16);
    CHECK(!q.waiting(1) && q.waiting(2) && q.waiting(17));
    CHECK(q.pop() == 17);
    CHECK(q.pop() == 16);
    // and the one after that is the oldest still waiting
    q.clear();
    CHECK(q.empty());

    art_results r;
    CHECK(r.take(9, nullptr, 0, nullptr, nullptr) == -1);  // never queued
    int32_t w = -1, h = -1;
    uint8_t buf[16];
    CHECK(r.take(1, buf, sizeof buf, &w, &h) == -1);
    r.running(1);
    CHECK(r.next_id(INT32_MAX) == 2);  // a detached job can survive ID wrap
    CHECK(r.has(1));
    CHECK(r.take(1, buf, sizeof buf, &w, &h) == -2);  // not finished yet, and kept
    CHECK(r.has(1));
    r.art(1, std::vector<uint8_t>{1, 2, 3, 4, 5, 6, 7, 8}, 2, 1);
    CHECK(r.take(1, buf, 4, &w, &h) == -3);  // too small a buffer: the result is kept
    CHECK(r.has(1));
    CHECK(r.take(1, buf, sizeof buf, &w, &h) == 1);
    CHECK(w == 2 && h == 1);
    CHECK(buf[0] == 1 && buf[7] == 8);
    CHECK(!r.has(1));  // a taken id is forgotten
    CHECK(r.take(1, buf, sizeof buf, &w, &h) == -1);

    r.running(2);
    r.none(2);
    CHECK(r.take(2, buf, sizeof buf, &w, &h) == 0);
    CHECK(!r.has(2));
    // a null buffer answers -1 and keeps whatever is there
    r.art(3, std::vector<uint8_t>{9}, 1, 1);
    CHECK(r.take(3, nullptr, 4, &w, &h) == -1);
    CHECK(r.has(3));
    CHECK(r.size() == 1);
    r.clear();
    CHECK(!r.has(3) && r.size() == 0);
}

// The kinds a track's job tries (D-120): the kind asked then the front cover; a cycle through
// all four from the kind asked, forwards or backwards, wrapping; nothing for a kind or a step out
// of range. And the kind found travels with the result.
static void check_art_kinds() {
    int32_t o[k_art_kinds] = {-1, -1, -1, -1};
    CHECK(art_kind_order(0, 0, o) == 1 && o[0] == 0);
    CHECK(art_kind_order(1, 0, o) == 2 && o[0] == 1 && o[1] == 0);
    CHECK(art_kind_order(3, 0, o) == 2 && o[0] == 3 && o[1] == 0);
    CHECK(art_kind_order(2, 1, o) == 4 && o[0] == 2 && o[1] == 3 && o[2] == 0 && o[3] == 1);
    CHECK(art_kind_order(1, -1, o) == 4 && o[0] == 1 && o[1] == 0 && o[2] == 3 && o[3] == 2);
    CHECK(art_kind_order(0, -1, o) == 4 && o[0] == 0 && o[1] == 3);
    CHECK(art_kind_order(4, 0, o) == 0 && art_kind_order(-1, 1, o) == 0);
    CHECK(art_kind_order(0, 2, o) == 0 && art_kind_order(0, -2, o) == 0);
    CHECK(art_kind_order(0, 0, nullptr) == 0);

    // The first kind found that decodes: a back cover that does not decode gives the front.
    {
        const int32_t back_then_front[2] = {1, 0};
        int32_t fetched = -1, tried = 0;
        auto all = [&](int32_t k) { fetched = k; ++tried; return true; };
        auto front_only = [&] { return fetched == 0; };
        CHECK(art_first_shown(back_then_front, 2, all, front_only) == 0 && tried == 2);
        auto none = [&] { return false; };
        CHECK(art_first_shown(back_then_front, 2, all, none) == -1);
        auto any = [&] { return true; };
        tried = 0;
        CHECK(art_first_shown(back_then_front, 2, all, any) == 1 && tried == 1);
        auto missing_back = [&](int32_t k) { fetched = k; return k == 0; };
        CHECK(art_first_shown(back_then_front, 2, missing_back, any) == 0);
        CHECK(art_first_shown(nullptr, 2, all, any) == -1);
    }

    art_results r;
    int32_t w = 0, h = 0, kind = -1;
    uint8_t buf[4];
    r.art(5, std::vector<uint8_t>{1, 2, 3, 4}, 1, 1, 2);
    CHECK(r.take(5, buf, sizeof buf, &w, &h, &kind) == 1 && kind == 2);
    r.none(6);
    kind = -1;
    CHECK(r.take(6, buf, sizeof buf, &w, &h, &kind) == 0 && kind == -1);  // left alone
    r.art(7, std::vector<uint8_t>{1, 2, 3, 4}, 1, 1);
    CHECK(r.take(7, buf, sizeof buf, &w, &h, &kind) == 1 && kind == 0);   // the front by default
}

// A GUID's text both ways (D-039): the Default UI's Console as a sample; upper case read too;
// braces, a missing dash, a short or long text and a bad digit refused and `out` left alone.
static void check_guid_text() {
    pure_guid g;
    g.d1 = 0x5b652d25;
    g.d2 = 0xce44;
    g.d3 = 0x4737;
    const uint8_t d4[8] = {0x99, 0xbb, 0xa3, 0xab, 0x2c, 0x05, 0x06, 0xff};
    memcpy(g.d4, d4, 8);
    char t[37];
    guid_text(g, t);
    CHECK(std::string(t) == "5b652d25-ce44-4737-99bb-a3ab2c0506ff");
    pure_guid back;
    CHECK(guid_parse(t, back) && back == g);
    CHECK(guid_parse("5B652D25-CE44-4737-99BB-A3AB2C0506FF", back) && back == g);
    pure_guid kept;
    kept.d1 = 7;
    for (const char* bad : {"{5b652d25-ce44-4737-99bb-a3ab2c0506ff}", "5b652d25ce44-4737-99bb-a3ab2c0506ff",
                            "5b652d25-ce44-4737-99bb-a3ab2c0506f", "5b652d25-ce44-4737-99bb-a3ab2c0506ff0",
                            "5b652d25-ce44-4737-99bb-a3ab2c0506fg", ""}) {
        CHECK(!guid_parse(bad, kept));
        CHECK(kept.d1 == 7);
    }
    CHECK(!guid_parse(nullptr, kept));
}

// The visualisation stream's numbers (D-040): the loudest channel per bin, NaN and infinities as 0,
// above 1 as 1, the cap kept; the peaks of left and right, a mono track's twice; nothing from
// nothing.
static void check_vis() {
    const double bins[] = {0.5, -0.25, 0.1, 0.9, 2.0, 0.0, std::nan(""), 0.3,
                           -std::numeric_limits<double>::infinity(), 0.0};
    float out[8] = {};
    CHECK(vis_bins(bins, 5, 2, out, 8) == 5);
    CHECK(out[0] == 0.5f && out[1] == 0.9f && out[2] == 1.0f && out[3] == 0.3f && out[4] == 0.0f);
    CHECK(vis_bins(bins, 5, 2, out, 3) == 3);
    CHECK(vis_bins(bins, 5, 0, out, 8) == 0);
    CHECK(vis_bins<double>(nullptr, 5, 2, out, 8) == 0);
    const float mono[] = {0.1f, -0.7f, 0.2f};
    CHECK(vis_bins(mono, 3, 1, out, 8) == 3 && out[1] == 0.7f);
    float pk[2] = {9, 9};
    vis_peaks(bins, 5, 2, pk);
    CHECK(pk[0] == 1.0f && pk[1] == 0.9f);
    vis_peaks(mono, 3, 1, pk);
    CHECK(pk[0] == 0.7f && pk[1] == 0.7f);
    vis_peaks<float>(nullptr, 3, 2, pk);
    CHECK(pk[0] == 0.0f && pk[1] == 0.0f);
    const double six[] = {0.1, 0.2, 0.6, 0.4, 0.3, 0.5};
    vis_peaks(six, 2, 3, pk);  // a third channel is left out
    CHECK(pk[0] == 0.4f && pk[1] == 0.3f);
}

// The instances past the first (D-101): kept apart from instance 1, "MDE1" written as before with
// instance 1 alone, "MDE2" with the rest, both read back with their instances; an instance out of
// range, in either direction, refused.
static void check_dui_cfgs_more() {
    pure_guid a;
    a.d1 = 7;
    std::vector<dui_cfg> cfgs;
    dui_cfgs_set(cfgs, a, {1});
    dui_cfgs_set(cfgs, a, {2, 2}, 2);
    dui_cfgs_set(cfgs, a, {3, 3, 3}, 3);
    dui_cfgs_set(cfgs, a, {9}, 2);  // replaces instance 2's only
    CHECK(cfgs.size() == 3 && cfgs[0].data == std::vector<uint8_t>({1}));
    CHECK(cfgs[1].instance == 2 && cfgs[1].data == std::vector<uint8_t>({9}));
    // "MDE1" holds instance 1 alone, byte for byte as before D-101.
    const std::vector<uint8_t> first = dui_cfgs_write(dui_cfgs_first(cfgs));
    CHECK(first.size() == 8 + 20 + 1 && memcmp(first.data(), "MDE1", 4) == 0);
    std::vector<dui_cfg> back;
    CHECK(dui_cfgs_parse(first.data(), first.size(), back));
    CHECK(back.size() == 1 && back[0].instance == 1 && back[0].guid == a);
    // "MDE2" holds the others.
    const std::vector<uint8_t> more = dui_cfgs_write_more(cfgs);
    CHECK(more.size() == 8 + 24 + 1 + 24 + 3 && memcmp(more.data(), "MDE2", 4) == 0);
    CHECK(dui_cfgs_parse(more.data(), more.size(), back));
    CHECK(back.size() == 2 && back[0].instance == 2 && back[1].instance == 3);
    CHECK(back[0].data == std::vector<uint8_t>({9}) && back[1].data.size() == 3);
    // An instance of 1, or past the most, is not "MDE2"'s.
    std::vector<uint8_t> bad = more;
    bad[8 + 16] = 1;
    CHECK(!dui_cfgs_parse(bad.data(), bad.size(), back) && back.empty());
    bad = more;
    bad[8 + 16] = 100;
    CHECK(!dui_cfgs_parse(bad.data(), bad.size(), back) && back.empty());
    // A record cut short.
    bad = more;
    bad.pop_back();
    CHECK(!dui_cfgs_parse(bad.data(), bad.size(), back) && back.empty());
}

// Both stores as the shim keeps them (D-101, D-106): read into one list with their instances, found
// by GUID and instance, a store that failed to read never written back, a full store refusing a
// new record, a dropped or pruned instance gone, a live element saved before it is read, and
// imported settings kept only once the element was made with them.
static void check_dui_store() {
    pure_guid a, b;
    a.d1 = 1;
    b.d1 = 2;
    std::vector<dui_cfg> cfgs;
    dui_cfgs_set(cfgs, a, {1});
    dui_cfgs_set(cfgs, a, {2}, 2);
    dui_cfgs_set(cfgs, b, {3}, 3);
    const std::vector<uint8_t> first = dui_cfgs_write(dui_cfgs_first(cfgs));
    const std::vector<uint8_t> more = dui_cfgs_write_more(cfgs);

    // cfgs_read: "MDE2" merged after "MDE1", each record with its instance.
    dui_store s;
    dui_store_read(s, first.data(), first.size(), more.data(), more.size());
    CHECK(!s.first_failed && !s.more_failed && s.cfgs.size() == 3);
    // cfg_find(guid, instance): the instance asked, no other.
    CHECK(dui_store_find(s, a, 1) && dui_store_find(s, a, 1)->data == std::vector<uint8_t>({1}));
    CHECK(dui_store_find(s, a, 2) && dui_store_find(s, a, 2)->data == std::vector<uint8_t>({2}));
    CHECK(dui_store_find(s, b, 3) && !dui_store_find(s, b, 1) && !dui_store_find(s, a, 3));
    // Written back as they were read.
    std::vector<uint8_t> w1, w2;
    CHECK(dui_store_write_first(s, w1) && w1 == first);
    CHECK(dui_store_write_more(s, w2) && w2 == more);
    // No store at all is no failure.
    dui_store none;
    dui_store_read(none, nullptr, 0, nullptr, 0);
    CHECK(!none.first_failed && !none.more_failed && none.cfgs.empty());

    // "MDE2" unreadable: instance 1 still read, and "MDE2" never rewritten (empty) by a save.
    std::vector<uint8_t> bad = more;
    bad.pop_back();
    dui_store f;
    dui_store_read(f, first.data(), first.size(), bad.data(), bad.size());
    CHECK(!f.first_failed && f.more_failed && f.cfgs.size() == 1);
    CHECK(dui_store_set(f, a, {9}, 1));
    CHECK(dui_store_write_first(f, w1) && !dui_store_write_more(f, w2));
    // "MDE1" unreadable: the others still read, "MDE1" never rewritten.
    bad = first;
    bad[0] = 'X';
    dui_store g;
    dui_store_read(g, bad.data(), bad.size(), more.data(), more.size());
    CHECK(g.first_failed && !g.more_failed && g.cfgs.size() == 2);
    CHECK(!dui_store_write_first(g, w1) && dui_store_write_more(g, w2));

    // A full store refuses a new record (never dropped at the write unseen); a record it holds
    // is still replaced, and the other store is not full.
    dui_store full;
    for (uint32_t i = 0; i < k_dui_cfg_count; ++i) {
        pure_guid k;
        k.d1 = 1000 + i;
        CHECK(dui_store_set(full, k, {1}, 2));
    }
    pure_guid extra;
    extra.d1 = 99;
    CHECK(!dui_store_set(full, extra, {1}, 2));
    CHECK(full.cfgs.size() == k_dui_cfg_count);
    pure_guid first_k;
    first_k.d1 = 1000;
    CHECK(dui_store_set(full, first_k, {7}, 2) && full.cfgs[0].data == std::vector<uint8_t>({7}));
    CHECK(dui_store_set(full, extra, {1}, 1));
    CHECK(!dui_store_set(full, extra, {1}, 0) && !dui_store_set(full, extra, {1}, 100));

    // A dropped instance is gone; instance 1 of the same element is not.
    dui_store d = s;
    CHECK(dui_store_drop(d, a, 2) && !dui_store_find(d, a, 2) && dui_store_find(d, a, 1));
    CHECK(!dui_store_drop(d, a, 2));

    // Prune: what the kept layouts name stays, instance 1 always stays.
    char ta[37], tb[37];
    guid_text(a, ta);
    guid_text(b, tb);
    std::vector<dui_ref> keep;
    const std::string list = std::string(tb) + ".3  " + ta + ".7";
    CHECK(dui_refs_parse(list.c_str(), keep) && keep.size() == 2 && keep[0].instance == 3);
    dui_store p = s;
    CHECK(dui_store_prune(p, keep) == 1);
    CHECK(dui_store_find(p, a, 1) && !dui_store_find(p, a, 2) && dui_store_find(p, b, 3));
    CHECK(dui_refs_parse("", keep) && keep.empty());
    CHECK(dui_store_prune(p, keep) == 1 && p.cfgs.size() == 1);
    for (const std::string& t : {std::string(ta) + ".1", std::string(ta) + ".100", std::string(ta),
                                 std::string(ta) + ".", std::string(ta) + ".2x", std::string("zz.2")}) {
        CHECK(!dui_refs_parse(t.c_str(), keep) && keep.empty());
    }
    CHECK(!dui_refs_parse(nullptr, keep));

    // config_get: the live element saved first, so what is read is what it holds now.
    dui_store c = s;
    int saves = 0;
    const dui_cfg* now = dui_store_current(c, a, 2, [&] {
        ++saves;
        dui_store_set(c, a, {0x22}, 2);
    });
    CHECK(saves == 1 && now && now->data == std::vector<uint8_t>({0x22}));

    // Making an element: imported bytes first, then saved, then the default; kept only once made
    // with them.
    const std::vector<dui_from> order = dui_create_order(true, true);
    CHECK(order.size() == 3 && order[0] == dui_from::imported && order[1] == dui_from::saved &&
          order[2] == dui_from::defaults);
    CHECK(dui_create_order(false, false).size() == 1);
    CHECK(dui_create_order(false, true)[0] == dui_from::saved);
    dui_store m = s;
    const std::vector<uint8_t> imported{0xBA, 0xD0};
    CHECK(!dui_store_made(m, a, 2, dui_from::saved, imported));
    CHECK(dui_store_find(m, a, 2)->data == std::vector<uint8_t>({2}));
    CHECK(!dui_store_made(m, a, 2, dui_from::defaults, imported));
    CHECK(dui_store_find(m, a, 2)->data == std::vector<uint8_t>({2}));
    CHECK(dui_store_made(m, a, 2, dui_from::imported, imported));
    CHECK(dui_store_find(m, a, 2)->data == imported);
}

// The saved configurations (D-039): written and read back, one per GUID, an empty one kept; a
// wrong mark, a count over the bound, a size running past the end, a cut record and bytes left
// over all refused with nothing read.
static void check_dui_cfgs() {
    pure_guid a, b;
    a.d1 = 1;
    a.d4[7] = 9;
    b.d1 = 0x01020304;
    b.d2 = 0x0506;
    b.d3 = 0x0708;
    std::vector<dui_cfg> cfgs;
    dui_cfgs_set(cfgs, a, {1, 2, 3});
    dui_cfgs_set(cfgs, b, {});
    dui_cfgs_set(cfgs, a, {4, 5});  // replaces a's
    CHECK(cfgs.size() == 2 && cfgs[0].data == std::vector<uint8_t>({4, 5}));
    const std::vector<uint8_t> bytes = dui_cfgs_write(cfgs);
    CHECK(bytes.size() == 8 + 20 + 2 + 20);
    std::vector<dui_cfg> back;
    CHECK(dui_cfgs_parse(bytes.data(), bytes.size(), back));
    CHECK(back.size() == 2 && back[0].guid == a && back[1].guid == b);
    CHECK(back[0].data == std::vector<uint8_t>({4, 5}) && back[1].data.empty());
    // the empty list
    const std::vector<uint8_t> none = dui_cfgs_write({});
    CHECK(dui_cfgs_parse(none.data(), none.size(), back) && back.empty());
    // faults
    std::vector<uint8_t> bad = bytes;
    bad[0] = 'X';
    CHECK(!dui_cfgs_parse(bad.data(), bad.size(), back) && back.empty());
    bad = bytes;
    bad[4] = 0xFF;  // a count of 255 records, past the end
    CHECK(!dui_cfgs_parse(bad.data(), bad.size(), back) && back.empty());
    bad = bytes;
    bad[7] = 1;  // a count over k_dui_cfg_count
    CHECK(!dui_cfgs_parse(bad.data(), bad.size(), back));
    bad = bytes;
    bad[8 + 16] = 200;  // a's size runs past the end
    CHECK(!dui_cfgs_parse(bad.data(), bad.size(), back) && back.empty());
    CHECK(!dui_cfgs_parse(bytes.data(), bytes.size() - 1, back) && back.empty());  // cut
    bad = bytes;
    bad.push_back(0);  // a byte left over
    CHECK(!dui_cfgs_parse(bad.data(), bad.size(), back) && back.empty());
    CHECK(!dui_cfgs_parse(nullptr, 0, back));
    // an oversized configuration is not written
    std::vector<dui_cfg> big{{a, std::vector<uint8_t>(k_dui_cfg_max + 1, 0)}, {b, {7}}};
    const std::vector<uint8_t> w = dui_cfgs_write(big);
    CHECK(dui_cfgs_parse(w.data(), w.size(), back) && back.size() == 1 && back[0].guid == b);
}

struct test_abort {
    bool stopped = false;
    void abort() { stopped = true; }
};

using test_status = status_totals<test_abort>;

static void check_status_totals() {
    test_status totals;
    const auto playlist = totals.all.version;
    const auto selection = totals.selected.version;
    CHECK(totals.finish(false, playlist, 100.0));
    totals.invalidate(false);
    CHECK(totals.all.ready && totals.all.seconds == 100.0);
    CHECK(!totals.finish(true, selection, 89.0));
    CHECK(!totals.selected.ready);
    CHECK(totals.finish(true, totals.selected.version, 70.0));
    totals.invalidate(true);
    CHECK(!totals.all.ready && !totals.selected.ready);
    CHECK(!totals.finish(false, playlist, 100.0));
    CHECK(status_duration(7.0, 4.0) == 11.0);
    CHECK(status_duration(7.0, -1.0) == 7.0);
    CHECK(status_duration(7.0, std::numeric_limits<double>::infinity()) == 7.0);
    CHECK(status_duration(7.0, std::numeric_limits<double>::quiet_NaN()) == 7.0);
    CHECK(!status_uses_selection(0) && !status_uses_selection(1) && status_uses_selection(2));
    CHECK(status_sums_inline(256) && !status_sums_inline(257) && !status_sums_inline(20000));
}

static void check_status_jobs() {
    using action = test_status::action;
    test_status totals;
    CHECK(totals.request(false, 100000) == action::start);
    auto lost = totals.start(false);
    CHECK(totals.request(false, 100000) == action::wait);
    CHECK(totals.request(true, 3) == action::inline_sum);
    CHECK(totals.finish(true, totals.selected.version, 720.0));
    CHECK(totals.request(true, 3) == action::cached);
    CHECK(totals.request(false, 100000) == action::wait);
    lost->failed_to_post();
    CHECK(totals.request(false, 100000) == action::start);
    auto retry = totals.start(false);
    CHECK(!totals.complete(lost, 123.0).installed);
    CHECK(totals.request(false, 100000) == action::wait);
    const auto failed = totals.complete(retry, -1);
    CHECK(!failed.installed && !failed.notify);
    CHECK(!totals.all.ready && totals.request(false, 100000) == action::start);
    auto other_scope = totals.start(false);
    totals.invalidate(false);
    CHECK(totals.request(true, 1000) == action::wait);
    const auto other_failed = totals.complete(other_scope, -1);
    CHECK(!other_failed.installed && other_failed.notify);
    auto cancelled_launch = totals.start(false);
    totals.abandon(cancelled_launch);
    CHECK(totals.request(false, 100000) == action::start);
    auto obsolete = totals.start(false);
    totals.invalidate(true);
    CHECK(obsolete->abort.stopped);
    CHECK(!totals.selected.ready);
    CHECK(totals.request(true, 1000) == action::wait);
    const auto stale = totals.complete(obsolete, -1);
    CHECK(!stale.installed && stale.notify);
    CHECK(totals.request(true, 1000) == action::start);
    auto live = totals.start(true);
    const auto good = totals.complete(live, 42.0);
    CHECK(good.installed && good.notify);
    CHECK(totals.selected.ready && totals.selected.seconds == 42.0);
    CHECK(!totals.finish(false, totals.all.version, std::numeric_limits<double>::quiet_NaN()));
    auto in_flight = totals.start(false);
    totals.shutdown();
    CHECK(in_flight->abort.stopped && !totals.complete(in_flight, 1000.0).notify);
}

struct test_playlist_base {
    virtual void on_items_removed(const int&, std::size_t, std::size_t) = 0;
    virtual void on_playlist_switch() = 0;
    virtual void on_items_selection_change(const int&, const int&) = 0;
};

struct test_playlist_events final : status_playlist_events<test_playlist_base, int, std::size_t> {
    test_status totals;
    int relay = 0;
    void status_invalidate(bool content) override { totals.invalidate(content); }
    void playlist_changed() override {
        CHECK(!totals.all.ready && !totals.selected.ready);
        relay = 1;
    }
    void selection_changed() override {
        CHECK(totals.all.ready && !totals.selected.ready);
        relay = 2;
    }
};

static void check_status_playlist_events() {
    for (int i = 0; i < 3; ++i) {
        test_playlist_events events;
        CHECK(events.totals.finish(false, 0, 123));
        CHECK(events.totals.finish(true, 0, 45));
        if (i == 0) events.on_playlist_switch();
        if (i == 1) events.on_items_removed(0, 4, 3);
        if (i == 2) events.on_items_selection_change(0, 0);
        CHECK(events.relay == (i == 2 ? 2 : 1));
        CHECK(events.totals.selected.version == 1);
        CHECK(events.totals.all.version == (i == 2 ? 0 : 1));
    }
}

static void check_status_script_cache_and_flags() {
    titleformat_cache<int> cache;
    int compiled = 0;
    auto compile = [&](const char* text) { ++compiled; return text[0] == '!' ? 0 : compiled; };
    const auto column = cache.get_shared("%title%", compile);
    const auto fallback = cache.get_status("default", true, compile);
    for (int i = 0; i < 300; ++i) {
        const auto draft = "!" + std::to_string(i);
        CHECK(cache.get_status(draft.c_str(), false, compile) == 0);
        CHECK(cache.get_status("default", true, compile) == fallback);
    }
    CHECK(compiled == 302);
    CHECK(cache.get_shared("%title%", compile) == column && compiled == 302);
    CHECK(cache.get_status("!299", false, compile) == 0 && compiled == 302);
    // The title's and the tooltip's drafts keep to their own slots: the column and the status
    // fallback stay compiled, and each slot keeps its last script.
    const auto tip = cache.get_own("%artist%", 1, compile);
    for (int i = 0; i < 300; ++i) {
        const auto draft = "t" + std::to_string(i);
        cache.get_own(draft.c_str(), 0, compile);
    }
    CHECK(compiled == 603);
    CHECK(cache.get_own("%artist%", 1, compile) == tip && compiled == 603);
    CHECK(cache.get_own("t299", 0, compile) != 0 && compiled == 603);
    CHECK(cache.get_shared("%title%", compile) == column && compiled == 603);
    CHECK(cache.get_status("default", true, compile) == fallback && compiled == 603);
    struct playback {
        bool stop = false;
        bool get_stop_after_current() { return stop; }
    } pb;
    CHECK(status_flags(false, &pb) == 0);
    CHECK(status_flags(true, &pb) == 1);
    pb.stop = true;
    CHECK(status_flags(false, &pb) == 2);
    CHECK(status_flags(true, &pb) == 3);
}

static void check_dui_cuts() {
    using list = std::vector<px_rect>;
    const px_rect at{100, 100, 300, 400};
    // A popup over a panel that stays put: the cuts alone. Moved, sized, shown or hidden: all of it.
    CHECK(dui_cuts_only({at, true, {}}, {at, true, {{120, 90, 50, 80}}}));
    CHECK(dui_cuts_only({at, true, {{120, 90, 50, 80}}}, {at, true, {}}));
    CHECK(!dui_cuts_only({at, true, {}}, {{101, 100, 300, 400}, true, {}}));
    CHECK(!dui_cuts_only({at, true, {}}, {{100, 100, 300, 401}, true, {}}));
    CHECK(!dui_cuts_only({at, false, {}}, {at, true, {}}));
    CHECK(!dui_cuts_only({at, true, {}}, {at, false, {}}));

    CHECK(rects_minus({{0, 0, 10, 10}}, {}) == (list{{0, 0, 10, 10}}));
    CHECK(rects_minus({{0, 0, 10, 10}}, {{10, 0, 5, 10}}) == (list{{0, 0, 10, 10}}));
    CHECK(rects_minus({{0, 0, 10, 10}}, {{-5, -5, 30, 30}}).empty());
    // One menu taking another's place: each pixel of the old one outside the new one, once.
    const list old_cuts{{0, 0, 20, 30}}, new_cuts{{5, 10, 10, 40}, {12, 5, 20, 8}};
    const list left = rects_minus(old_cuts, new_cuts);
    const auto in = [](const list& l, int32_t x, int32_t y) {
        int n = 0;
        for (const px_rect& r : l) n += x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
        return n;
    };
    bool right = true;
    for (int32_t y = -2; y < 55; ++y)
        for (int32_t x = -2; x < 40; ++x)
            right &= in(left, x, y) == (in(old_cuts, x, y) > 0 && in(new_cuts, x, y) == 0 ? 1 : 0);
    CHECK(right);
}

static void check_shade_fits() {
    CHECK(shade_fits(1, 1));
    CHECK(shade_fits(3840, 2160));
    CHECK(!shade_fits(0, 10));
    CHECK(!shade_fits(10, -1));
    CHECK(!shade_fits(32768, 1));
}

static void check_layer_alpha() {
    CHECK(layer_alpha(255) == 255);
    CHECK(layer_alpha(219) == 219);
    CHECK(layer_alpha(300) == 255);
    // Never 0: Windows would send the window's mouse input to what is under it.
    CHECK(layer_alpha(0) == 1);
    CHECK(layer_alpha(-5) == 1);
    // Mdplay's own setting at whatever alpha it gave; another alpha or a colour key is not.
    CHECK(layer_mine(255, 2, 255));
    CHECK(layer_mine(219, 2, 219));
    CHECK(!layer_mine(255, 2, 219));
    CHECK(!layer_mine(219, 1, 219));
    CHECK(!layer_mine(219, 3, 219));
    // Only a window that was to get it now and did not is said not to take it.
    CHECK(alpha_taken(true, true) == 1);
    CHECK(alpha_taken(true, false) == 0);
    CHECK(alpha_taken(false, false) == 1);
}

static void check_opaque_decide() {
    using op = opaque_op;
    // Backdrop on: a plain window is made layered; one mdplay made stays; one the element made
    // plain again (its extended style replaced) is made layered again.
    CHECK(opaque_decide(true, false, false, false, false) == op::set);
    CHECK(opaque_decide(true, true, true, true, true) == op::none);
    CHECK(opaque_decide(true, true, true, false, false) == op::set);
    // A window layered of its own accord is not touched; a recorded window that is no longer the
    // element's is forgotten when the new one is layered by itself, and the new one is marked when not.
    CHECK(opaque_decide(true, false, false, true, false) == op::none);
    CHECK(opaque_decide(true, true, false, true, false) == op::forget);
    CHECK(opaque_decide(true, true, false, false, false) == op::set);
    // Backdrop off: only mdplay's own setting, still as mdplay left it, is taken away.
    CHECK(opaque_decide(false, true, true, true, true) == op::clear);
    CHECK(opaque_decide(false, true, true, true, false) == op::forget);   // the element's alpha or key now
    CHECK(opaque_decide(false, true, true, false, false) == op::forget);  // already plain
    CHECK(opaque_decide(false, true, false, true, true) == op::forget);   // another window now
    CHECK(opaque_decide(false, false, false, true, true) == op::none);    // never ours
    CHECK(opaque_decide(false, false, false, false, false) == op::none);
}

// A listener for cfg_listeners: notes each call; may remove or add another while it is called.
struct cfg_probe {
    int id;
    std::vector<int>* log;
    cfg_listeners<cfg_probe>* reg;
    cfg_probe* remove_on_call = nullptr;
    cfg_probe* add_on_call = nullptr;
};

static void check_cfg_listeners() {
    std::vector<int> log;
    cfg_listeners<cfg_probe> reg;
    cfg_probe a{1, &log, &reg}, b{2, &log, &reg}, c{3, &log, &reg}, d{4, &log, &reg};
    reg.add(&a);
    reg.add(&b);
    reg.add(&a);          // once only
    reg.add(nullptr);     // never
    reg.add(&c);
    CHECK(reg.list.size() == 3);
    auto call = [](cfg_probe* p) {
        p->log->push_back(p->id);
        if (p->remove_on_call) p->reg->remove(p->remove_on_call);
        if (p->add_on_call) p->reg->add(p->add_on_call);
    };
    reg.each(call);
    CHECK((log == std::vector<int>{1, 2, 3}));
    // A removes C during the cycle: C is not called; A adds D: D waits for the next cycle.
    log.clear();
    a.remove_on_call = &c;
    a.add_on_call = &d;
    reg.each(call);
    CHECK((log == std::vector<int>{1, 2}));
    a.remove_on_call = nullptr;
    a.add_on_call = nullptr;
    log.clear();
    reg.each(call);
    CHECK((log == std::vector<int>{1, 2, 4}));
    reg.remove(&b);
    reg.remove(&b);       // absent: nothing
    CHECK(!reg.has(&b) && reg.list.size() == 2);
}

static void check_theme_cycle() {
    using s = cfg_step;
    CHECK((theme_cycle(true, true) == std::vector<cfg_step>{s::listeners_fonts, s::elements_fonts,
        s::listeners_colors, s::elements_colors, s::drop_old_fonts}));
    CHECK((theme_cycle(true, false) == std::vector<cfg_step>{s::listeners_colors, s::elements_colors}));
    CHECK((theme_cycle(false, true) == std::vector<cfg_step>{s::listeners_fonts, s::elements_fonts,
        s::drop_old_fonts}));
    CHECK(theme_cycle(false, false).empty());
}

// The visualizer's reads (D-144): a first read and a clock gone back start again a lead before
// now, not before 0; reads follow on from the last, sample for sample; one too far back, or more
// than the cap, keeps the newest and marks a gap; no rate, a clock that is not a number or no room
// read nothing. The samples are scaled, and what is not a number is 0.
static void check_vis_plan() {
    const uint32_t r = 48000;
    vis_window w = vis_plan(false, 0, 1.0, r, 9600, 120000, 100000);
    CHECK(w.restart && !w.gap && w.start == 48000 - 9600 && w.frames == 9600);
    w = vis_plan(false, 0, 0.05, r, 9600, 120000, 100000);
    CHECK(w.restart && w.start == 0 && w.frames == 2400);
    w = vis_plan(true, 48000, 1.0 + 800.0 / r, r, 9600, 120000, 100000);
    CHECK(!w.restart && !w.gap && w.start == 48000 && w.frames == 800);
    w = vis_plan(true, 48000, 1.0, r, 9600, 120000, 100000);
    const auto jitter = vis_plan(true, 48000, 0.98, r, 9600, 120000, 100000);
    CHECK(jitter.frames == 0 && !jitter.restart);
    CHECK(!w.restart && w.frames == 0);
    w = vis_plan(true, 96000, 0.5, r, 9600, 120000, 100000);  // a seek: the clock went back
    CHECK(w.restart && !w.gap && w.start == 24000 - 9600);
    w = vis_plan(true, 48000, 4.0, r, 9600, 120000, 100000);  // 3 s since: too far back
    CHECK(w.gap && !w.restart && w.start == 192000 - 9600 && w.frames == 9600);
    w = vis_plan(true, 48000, 2.0, r, 9600, 120000, 1000);    // more than the cap
    CHECK(w.gap && w.start == 96000 - 1000 && w.frames == 1000);
    CHECK(vis_plan(true, 0, 1.0, 0, 9600, 120000, 1000).frames == 0);
    CHECK(vis_plan(true, 0, std::nan(""), r, 9600, 120000, 1000).frames == 0);
    CHECK(vis_plan(true, 0, -1.0, r, 9600, 120000, 1000).frames == 0);
    CHECK(vis_plan(true, 0, 1.0, r, 9600, 120000, 0).frames == 0);
    const double in[] = {0.5, -1.0, std::nan(""), std::numeric_limits<double>::infinity(), 1e40};
    float out[5] = {9, 9, 9, 9, 9};
    vis_convert(in, 5, 2.0, out);
    CHECK(out[0] == 1.0f && out[1] == -2.0f && out[2] == 0.0f && out[3] == 0.0f && out[4] == 0.0f);
    vis_convert(in, 2, std::nan(""), out);
    CHECK(out[0] == 0.0f && out[1] == 0.0f);
    vis_convert<double>(nullptr, 2, 1.0, out);
    CHECK(out[0] == 0.0f);
}

// The tap (D-149): what it copies leaves its input as it was, bit for bit; the ring keeps chunks in
// order across its end, drops one it has no room for and marks the next a gap; a run is heard from
// its base by the position, a flush's from the seek the main thread was told of, a track's once a
// new track was told.
static void check_tap() {
    CHECK(tap_playback_context(1, 1, 2));
    CHECK(!tap_playback_context(2, 1, 2));
    CHECK(!tap_playback_context(0, 1, 2));
    CHECK(!tap_playback_context(3, 1, 2));
    auto identity = std::make_shared<int>(7);
    std::weak_ptr<int> weak = identity;
    tap_head held;
    tap_hold_track(held, identity);
    held.rate = 1000;
    held.channels = 1;
    tap_ring queue;
    queue.provision(4, 4);
    const float one = 1.0f;
    const float pair[] = {one, one};
    CHECK(queue.write(pair, 2, held));
    held = {};
    identity.reset();
    CHECK(!weak.expired());
    const auto* item = queue.front();
    if (item) queue.take(*item, 0, 1);
    CHECK(!weak.expired());
    item = queue.front();
    if (item) queue.take(*item, 1, 1);
    CHECK(weak.expired());

    // Bit for bit: the input after a write is the input before, every bit of every double,
    // NaN and infinities and negative zero included.
    std::vector<double> in = {0.5, -0.25, std::nan(""), -0.0, std::numeric_limits<double>::infinity(),
                              1e-300, -1.0, 0.123456789012345678};
    const std::vector<double> before = in;
    tap_ring ring;
    ring.provision(16, 4);
    tap_head h;
    h.epoch = 1;
    h.rate = 48000;
    h.channels = 2;
    CHECK(ring.write(in.data(), 4, h));
    CHECK(std::memcmp(in.data(), before.data(), in.size() * sizeof(double)) == 0);
    // In order, across the ring's end.
    const tap_head* f = ring.front();
    CHECK(f && f->frames == 4 && f->at == 0 && !f->gap);
    CHECK(ring.at(0) == 0.5f && ring.at(1) == -0.25f);
    ring.take(*f, 0, 3);
    CHECK(ring.front() == f);  // a frame of it is left
    ring.take(*f, 3, 1);
    CHECK(ring.front() == nullptr);
    std::vector<double> six(12, 0.75);
    h.start = 4.0 / h.rate;
    CHECK(ring.write(six.data(), 6, h));  // samples 8..19: past the end of 16
    f = ring.front();
    CHECK(f && f->at == 8 && ring.at(f->at + 11) == 0.75f);
    float wrap[12]{};
    ring.copy(wrap, f->at, 12, 0.5);
    CHECK(std::all_of(std::begin(wrap), std::end(wrap), [](float sample) { return sample == 0.375f; }));
    // No room for 6 more frames (12 samples while 12 are unread): dropped, the next marked a gap.
    CHECK(!ring.write(six.data(), 6, h));
    ring.take(*f, 0, 6);
    CHECK(ring.write(six.data(), 2, h));
    f = ring.front();
    CHECK(f && f->gap);
    ring.drain();
    CHECK(ring.front() == nullptr);
    tap_ring empty;
    CHECK(!empty.write(in.data(), 1, h));

    // The clock.
    tap_clock c;
    tap_head run;
    run.epoch = 5;
    run.reason = k_tap_flush;
    run.rate = 1000;
    run.frames = 100;
    run.start = 0;
    CHECK(tap_adopt(c, run, 1, 1, 12.0));  // the first seen: from the last seek
    CHECK(c.base == 12.0);
    CHECK(tap_heard(c, run, 0, 11.9) == 0);
    CHECK(tap_heard(c, run, 0, 12.05) == 50);
    CHECK(tap_heard(c, run, 50, 13.0) == 50);
    CHECK(tap_heard(c, run, 100, 13.0) == 0);
    tap_head next = run;
    next.epoch = 6;
    next.reason = k_tap_flush;
    CHECK(!tap_adopt(c, next, 1, 1, 12.0));  // no seek told yet: not heard
    CHECK(tap_adopt(c, next, 2, 1, 40.0));
    CHECK(c.base == 40.0 && c.epoch == 6);
    tap_head gapless = run;
    gapless.epoch = 7;
    gapless.reason = k_tap_track;
    CHECK(!tap_adopt(c, gapless, 2, 1, 40.0));  // the new track not told yet
    CHECK(tap_adopt(c, gapless, 2, 2, 40.0));
    CHECK(c.base == 0.0);
    tap_head none;
    CHECK(tap_heard(c, none, 0, 5.0) == 0);  // no rate
}

static tap_action tap_route(const tap_clock& c, const tap_head& h, uintptr_t track,
                            uint32_t tracks, uint32_t seeks, uint32_t flush) {
    return tap_route_front(c, h, track, tracks, seeks, [=] { return flush; });
}

static void check_tap_regressions() {
    std::atomic<uint32_t> epochs{UINT32_MAX - 1};
    CHECK(tap_next_epoch(epochs) == UINT32_MAX);
    CHECK(tap_next_epoch(epochs) == 1);
    tap_clock wrap_clock;
    wrap_clock.have = true;
    wrap_clock.epoch = UINT32_MAX - 1;
    wrap_clock.tracks = 1;
    tap_head wrap_head;
    wrap_head.track = 10;
    wrap_head.epoch = UINT32_MAX;
    CHECK(tap_route(wrap_clock, wrap_head, 10, 1, 1, 1) == tap_action::discard);
    wrap_head.epoch = 1;
    wrap_head.reason = k_tap_flush;
    CHECK(tap_route(wrap_clock, wrap_head, 10, 1, 1, 1) == tap_action::anchor);

    bool keep = true;
    bool released = false;
    tap_select_after(-1, keep, [&] { released = true; });
    CHECK(released && !keep);
    keep = true;
    released = false;
    tap_select_after(1, keep, [&] { released = true; });
    CHECK(!released && !keep);

    // A seek must get past the unheard suffix of a partially read chunk from the old run.
    tap_clock clock;
    tap_head old;
    old.track = 10;
    old.epoch = 20;
    old.reason = k_tap_start;
    old.rate = 1000;
    old.frames = 1000;
    old.start = 60.0;
    CHECK(tap_adopt(clock, old, 0, 1, 0));
    CHECK(tap_heard(clock, old, 100, 10.0) == 0);
    CHECK(tap_route(clock, old, 10, 1, 1, 21) == tap_action::discard);
    auto seek = old;
    seek.epoch = 21;
    seek.reason = k_tap_flush;
    seek.start = 0;
    CHECK(tap_route(clock, seek, 10, 1, 0, 21) == tap_action::wait);
    CHECK(tap_route(clock, seek, 10, 1, 1, 21) == tap_action::anchor);
    CHECK(tap_adopt(clock, seek, 1, 1, 10.0));
    CHECK(tap_heard(clock, seek, 0, 10.25) == 250);
    CHECK(tap_route(clock, seek, 10, 1, 2, 22) == tap_action::discard);

    // Upcoming gapless samples wait for their own track, then replace the stale front.
    auto gapless = seek;
    gapless.epoch = 23;
    gapless.track = 11;
    gapless.reason = k_tap_track;
    CHECK(tap_route(clock, gapless, 10, 1, 1, 21) == tap_action::wait);
    CHECK(tap_route(clock, seek, 11, 2, 1, 21) == tap_action::discard);
    CHECK(tap_route(clock, gapless, 11, 2, 1, 21) == tap_action::anchor);
    CHECK(tap_adopt(clock, gapless, 1, 2, 10.0));
    CHECK(clock.base == 0);
    CHECK(tap_heard(clock, gapless, 0, 0.25) == 250);

    // The first copied frame of a mid-track chain rebuild is still in the output buffer.
    auto rebuild = gapless;
    rebuild.epoch = 24;
    rebuild.reason = k_tap_start;
    CHECK(tap_route(clock, rebuild, 11, 2, 1, 21) == tap_action::anchor);
    const double base = tap_rebuild_base(45.0, 2.5, 1.0);
    CHECK(tap_adopt(clock, rebuild, 1, 2, 10.0, base));
    CHECK(clock.base == 46.5);
    CHECK(tap_heard(clock, rebuild, 0, 45.25) == 0);
    CHECK(tap_heard(clock, rebuild, 0, 46.75) == 250);

    // A delayed first read catches up from the track boundary over several ABI calls.
    const auto first = vis_plan(false, 0, 11.25, 48000, 9600, 120000, 8000, 10.0);
    CHECK(first.start == 480000 && first.frames == 8000 && !first.gap);
    const auto next = vis_plan(true, first.start + first.frames, 11.25, 48000, 9600, 120000, 8000, 10.0);
    CHECK(next.start == 488000);

    // A write before release publication must never touch the backing arrays. After
    // publication, another prepare with a different size cannot touch unread storage.
    tap_ring ring;
    // Model a main thread partway through provisioning.
    ring.samples = std::make_unique_for_overwrite<float[]>(32);
    ring.sample_count = 32;
    ring.heads.resize(2);
    const double value = 0.25;
    old.channels = 1;
    CHECK(!ring.write(&value, 1, old));
    ring.provision(32, 2);
    CHECK(ring.write(&value, 1, old));
    ring.provision(1, 1);
    CHECK(ring.front() && ring.at(ring.front()->at) == 0.25f);

    tap_writer writer;
    CHECK(writer.claim(1));
    CHECK(writer.claim(1));
    CHECK(!writer.claim(2));
    writer.release(2);
    CHECK(!writer.claim(2));
    writer.release(1);
    CHECK(writer.claim(2));

    // A full device buffer of 8-channel 192 kHz audio fits before the reader moves.
    tap_ring surround;
    surround.provision(tap_sample_capacity(5.0, 192000, 8, 19200), k_tap_heads);
    constexpr uint32_t frames = 192000 / 10;
    std::vector<float> chunk(frames * 8, 0.5f);
    tap_head hd;
    hd.rate = 192000;
    hd.channels = 8;
    for (unsigned i = 0; i < 40; ++i) CHECK(surround.write(chunk.data(), frames, hd));
    CHECK(surround.front() && surround.back() && !surround.back()->gap);

    // The testbed's core kept the old gain through a settings edit and a seek, then
    // adopted the setting when restarting the same track without a seek notification.
    vis_gain gain;
    double configured = 1.0;
    unsigned reads = 0;
    auto query = [&] { ++reads; return configured; };
    gain.observe(3.125, 0);
    CHECK(gain.get(2, query) == 1.0);
    configured = 0.5012;
    gain.observe(8.506, 0);
    CHECK(gain.get(2, query) == 1.0 && reads == 1);
    gain.observe(0.025, 1);
    CHECK(gain.get(2, query) == 1.0 && reads == 1);
    gain.observe(3.159, 1);
    gain.observe(0.02, 1);
    CHECK(gain.restarting());
    CHECK(gain.get(2, query) == 0.5012 && reads == 2);
    configured = 0.25;
    CHECK(gain.get(3, query) == 0.25 && reads == 3);
}

static void check_tap_capture_budget() {
    tap_capture capture;
    capture.start(1.0);
    CHECK(capture.sample_capacity() == 0);
    tap_head stereo;
    stereo.rate = 48000;
    stereo.channels = 2;
    stereo.track = 1;
    std::vector<float> track(4800 * 2, 0.125f);
    CHECK(capture.write(capture.ticket(), track.data(), 4800, stereo));
    const auto stereo_size = capture.sample_capacity();
    CHECK(stereo_size == 168000);

    // The next track changes rate and channel count while the previous one still has a tail.
    tap_head multichannel;
    multichannel.rate = 192000;
    multichannel.channels = 8;
    multichannel.track = 2;
    std::vector<float> wide(19200 * 8, 0.75f);
    for (unsigned i = 0; i < 40; ++i) CHECK(capture.write(capture.ticket(), wide.data(), 19200, multichannel));
    CHECK(capture.sample_capacity() > stereo_size);
    const tap_head* oldest = capture.front();
    CHECK(oldest && oldest->track == 1 && !oldest->gap);
    CHECK(capture.back() && capture.back()->track == 2);
    float frame[8]{};
    if (oldest) {
        capture.copy(frame, oldest->at, 2, 1.0);
        CHECK(frame[0] == 0.125f);
        capture.take(*oldest, 0, oldest->frames);
    }
    unsigned chunks = 0;
    while (const auto* next = capture.front()) {
        CHECK(!next->gap && next->track == 2);
        capture.copy(frame, next->at, 8, 0.5);
        CHECK(frame[7] == 0.375f);
        capture.take(*next, 0, next->frames);
        ++chunks;
    }
    CHECK(chunks == 40 && capture.sample_capacity() == 4032000);
    const auto stale = capture.ticket();
    capture.stop();
    CHECK(capture.sample_capacity() == 0 && capture.front() == nullptr);
    CHECK(!capture.write(capture.ticket(), track.data(), 4800, stereo));
    capture.start(1.0);
    CHECK(!capture.write(stale, track.data(), 4800, stereo));
    CHECK(capture.sample_capacity() == 0);
    CHECK(capture.write(capture.ticket(), track.data(), 4800, stereo));
    CHECK(capture.sample_capacity() == stereo_size && capture.front()->track == 1);
}

static void check_tap_repeat_track() {
    uint32_t epoch = 10;
    tap_run producer{epoch};
    auto next = [&] { return ++epoch; };
    CHECK(producer.file(123, next));
    tap_head first;
    first.epoch = producer.epoch;
    first.track = producer.track;
    producer.seconds = 32;
    producer.end_track(next());
    CHECK(producer.file(123, next));
    CHECK(producer.epoch != first.epoch && producer.reason == k_tap_track && producer.seconds == 0);
    tap_head repeat = first;
    repeat.epoch = producer.epoch;
    repeat.reason = producer.reason;
    tap_clock clock;
    CHECK(tap_adopt(clock, first, 0, 1, 0));
    CHECK(tap_route(clock, repeat, 123, 1, 0, 0) == tap_action::wait);
    CHECK(tap_route(clock, first, 123, 2, 0, 0) == tap_action::discard);
    CHECK(tap_route(clock, repeat, 123, 2, 0, 0) == tap_action::anchor);
    CHECK(tap_adopt(clock, repeat, 0, 2, 0) && clock.base == 0);
}

static void check_tap_restart_and_output_clock() {
    tap_head first;
    first.epoch = 10;
    first.track = 23;
    tap_clock clock;
    CHECK(tap_adopt(clock, first, 0, 1, 0));
    tap_head flush = first;
    flush.epoch = 11;
    flush.reason = k_tap_flush;
    CHECK(tap_route(clock, flush, 23, 1, 0, 11) == tap_action::wait);
    CHECK(!tap_adopt(clock, flush, 0, 1, 0));
    // Restart of a live DSP is independent of a user seek.
    vis_gain gain;
    CHECK(!gain.observe(4, 0));
    tap_output_reset(clock, gain.observe(0.1, 0));
    CHECK(tap_route(clock, flush, 23, 1, 0, 11) == tap_action::anchor);
    double base = 0;
    CHECK(tap_restart_base(clock, flush, 41.5, 0.25, base) && base == 41.25);
    CHECK(tap_adopt(clock, flush, 0, 1, 0, base, true) && clock.base == 41.25);
    // Reopen with no DSP run change. Another reader can consume the RG update first.
    gain.get(1, [] { return 1.0; });
    CHECK(!gain.observe(12, 0));
    tap_output_reset(clock, gain.observe(0.2, 0));
    gain.get(1, [] { return 0.5; });
    CHECK(tap_route(clock, flush, 23, 1, 0, 11) == tap_action::anchor);
    CHECK(!tap_restart_base(clock, flush, 41.5, 0.25, base));
    CHECK(tap_adopt(clock, flush, 0, 1, 0, 40.9, true) && clock.base == 40.9);
    // Starting the playing file over can also establish a new track with a reused DSP.
    flush.epoch = 12;
    CHECK(tap_adopt(clock, flush, 0, 2, 41.0) && clock.base == 0);
    tap_clock starting;
    starting.seeks = 3;  // seeks from earlier playback are already accounted for
    CHECK(tap_adopt(starting, flush, 3, 2, 41.0) && starting.base == 0);
}

static void check_tap_resume_and_anchor() {
    CHECK(tap_keep_paused(true, true));
    CHECK(!tap_keep_paused(false, true) && !tap_keep_paused(true, false));
    CHECK(!tap_new_stream_sample(3.000001, 3.0, 44100));
    CHECK(tap_new_stream_sample(3.0001, 3.0, 44100));
    tap_head head;
    head.epoch = 1;
    head.rate = 1000;
    head.frames = 100;
    for (const double seconds : {1.0, 5.0}) {
        head.start = 30 + seconds;  // the tab was away while this audio was being queued
        CHECK(tap_read_result(tap_heard({}, head, 0, 30), 1) == -1);
        CHECK(tap_read_result(tap_heard({}, head, 0, 30 + seconds + 0.25), 1) == 100);
    }
    head.start = 0.5;
    tap_anchor anchor;
    double base = 0;
    CHECK(!anchor.observe(head, head, 31.5, 1000, base));
    auto next = head;
    next.start += 0.1;
    CHECK(!anchor.observe(head, next, 31.7, 1100, base));
    CHECK(anchor.observe(next, next, 31.7, 1120, base));
    CHECK(base >= 31.0 && base < 31.006);  // one chunk later than the first, in-flight estimate

    for (const double error : {-0.8, 0.8}) {
        tap_drift drift;
        CHECK(!drift.observe(1000, error, 0.1));
        CHECK(!drift.observe(1500, error, 0.1));
        CHECK(drift.observe(2000, error, 0.1));
        CHECK(!drift.observe(2100, 0.1, 0.1)); // a single chunk of jitter doesn't count
    }
}

static void check_tap_analysis_handoff() {
    constexpr uint32_t rate = 48000;
    const auto before = tap_analysis(8, false, false, -1, 15.0, rate);
    const auto after_seek = tap_analysis(9, true, false, 2.1, 2.115, rate);
    CHECK(before.epoch == 8 && !before.gap);
    // The core stream already delivered epoch 9 at the seek. Returning to the
    // tap at its frontier must not reset the analysis a second time.
    CHECK(after_seek.epoch == 9 && !after_seek.gap);
    CHECK(tap_analysis(9, true, false, 2.1, 2.2, rate).gap);
    CHECK(tap_analysis(9, true, true, 2.1, 2.115, rate).gap);
    CHECK(tap_analysis(9, true, false, -1, 2.1, rate).gap);
}

static void check_tap_racing_seeks_and_stale_front() {
    tap_seek_sequence seeks;
    seeks.notify(1000, 10);
    CHECK(seeks.direct(0, 1));
    seeks.notify(1010, 11);
    CHECK(!seeks.newer_than_notification(11));
    CHECK(seeks.newer_than_notification(12));
    CHECK(!seeks.newer_than_notification(10));
    CHECK(!seeks.direct(0, 2) && !seeks.direct(1, 2));
    double base = 0;
    CHECK(!seeks.confirmed(1020, 7.0, 0.0, 7.0, base));
    CHECK(!seeks.confirmed(1070, 20.125, 0.125, 7.0, base));
    CHECK(seeks.confirmed(1090, 7.100, 0.125, 7.0, base) && base == 7.0);
    seeks.notify(2000, UINT32_MAX);
    CHECK(seeks.direct(2, 3));
    CHECK(seeks.newer_than_notification(1));
    CHECK(!seeks.newer_than_notification(UINT32_MAX));

    tap_head front;
    front.epoch = 10;
    front.track = 12;
    tap_clock clock;
    CHECK(tap_adopt(clock, front, 0, 1, 0));
    uint32_t flush = 0;
    auto read_flush = [&] { return flush; };
    CHECK(tap_route_front(clock, front, 12, 1, 1, read_flush) == tap_action::discard);
    auto next = front;
    next.epoch = flush = 11;  // publication happened during the drain of the previous head
    next.reason = k_tap_flush;
    CHECK(tap_route_front(clock, next, 12, 1, 1, read_flush) == tap_action::anchor);
    flush = 12;
    CHECK(tap_route_front(clock, next, 12, 1, 2, read_flush) == tap_action::discard);
    CHECK(tap_superseded(front, next));
    tap_capture capture;
    capture.start(1);
    tap_head queued = front;
    queued.rate = 1000;
    queued.channels = 1;
    const float sample = 0.5f;
    CHECK(capture.write(capture.ticket(), &sample, 1, queued));
    queued.epoch = 11;
    CHECK(capture.write(capture.ticket(), &sample, 1, queued));
    queued.track = 13;
    queued.epoch = 12;
    queued.reason = k_tap_track;
    CHECK(capture.write(capture.ticket(), &sample, 1, queued));
    const auto* oldest = capture.front();
    CHECK(oldest && capture.superseded(*oldest));
    next.reason = k_tap_track;
    CHECK(!tap_superseded(front, next));  // even if the queued track repeats the same handle
}

static void check_tap_pcm_limit() {
    {
        tap_capture growing;
        growing.start(3.25);
        tap_head h;
        h.rate = 524287;
        h.channels = 8;
        float samples[64] = {};
        CHECK(growing.write(growing.ticket(), samples, 8, h));
        h.rate++;
        CHECK(growing.write(growing.ticket(), samples, 8, h));
        CHECK(growing.sample_capacity() <= k_tap_pcm_limit);
        if (auto* old = growing.front()) growing.take(*old, 0, old->frames);
        CHECK(growing.front() && growing.front()->rate == h.rate && !growing.front()->gap);
    }
    tap_capture capture;
    tap_head wide;
    wide.rate = 192000;
    wide.channels = 8;
    const uint32_t frames = wide.rate / 10;
    std::vector<float> chunk(frames * wide.channels, 0.25f);
    capture.start(30);
    CHECK(!capture.write(capture.ticket(), chunk.data(), frames, wide));
    CHECK(capture.capacity_limited() && capture.sample_capacity() == 0);
    capture.stop();
    capture.start(5);
    // A modest burst beyond 5.75 s can spill. It never reserves a second full buffer
    // while the first section is still queued.
    for (unsigned i = 0; i < 108; ++i)
        CHECK(capture.write(capture.ticket(), chunk.data(), frames, wide));
    CHECK(!capture.write(capture.ticket(), chunk.data(), frames, wide));
    CHECK(!capture.capacity_limited() && capture.sample_capacity() <= k_tap_pcm_limit); // D-240: spill is transient
    while (const auto* front = capture.front()) capture.take(*front, 0, front->frames);
    CHECK(capture.write(capture.ticket(), chunk.data(), frames, wide)); // D-240: same-run recovery
    ++wide.epoch;
    CHECK(capture.write(capture.ticket(), chunk.data(), frames, wide) && !capture.capacity_limited());
}

static void check_tap_learns_buffer_depth() {
    tap_capture capture;
    capture.start(1.0);
    tap_head h;
    h.rate = 48000;
    h.channels = 2;
    std::vector<float> chunk(4800 * 2, 0.5f);
    for (unsigned cycle = 0; cycle < 4; ++cycle) {
        for (unsigned i = 0; i < 25; ++i)
            CHECK(capture.write(capture.ticket(), chunk.data(), 4800, h));
        unsigned chunks = 0;
        while (const auto* next = capture.front()) {
            CHECK(!next->gap);
            capture.take(*next, 0, next->frames);
            ++chunks;
        }
        CHECK(chunks == 25 && capture.sample_capacity() == 252000);
    }
}

static void check_tap_spill_recovers_without_new_epoch() {
    tap_capture capture;
    capture.start(5);
    tap_head h;
    h.rate = 192000;
    h.channels = 8;
    const uint32_t frames = h.rate / 10;
    std::vector<float> samples(size_t(frames) * h.channels, 0.25f);
    for (unsigned i = 0; i < 108; ++i)
        CHECK(capture.write(capture.ticket(), samples.data(), frames, h));
    CHECK(!capture.write(capture.ticket(), samples.data(), frames, h));
    CHECK(!capture.capacity_limited() && capture.sample_capacity() <= k_tap_pcm_limit);
    while (const auto* front = capture.front()) capture.take(*front, 0, front->frames);
    CHECK(capture.write(capture.ticket(), samples.data(), frames, h));
    CHECK(!capture.capacity_limited());
}

static void check_tap_keeps_a_deep_single_format_batch() {
    tap_capture capture;
    capture.start(1);
    tap_head h;
    h.rate = 44100;
    h.channels = 2;
    const uint32_t frames = h.rate / 10;
    std::vector<float> samples(size_t(frames) * h.channels, 0.25f);
    unsigned queued = 0;
    for (unsigned i = 0; i < 250; ++i) {
        h.start = i / 10.0;
        queued += capture.write(capture.ticket(), samples.data(), frames, h);
    }
    CHECK(queued == 250);
    CHECK(!capture.capacity_limited() && capture.sample_capacity() <= k_tap_pcm_limit);
    unsigned drained = 0;
    while (const auto* front = capture.front()) {
        CHECK(!front->gap && front->start == drained / 10.0);
        capture.take(*front, 0, front->frames);
        ++drained;
    }
    CHECK(drained == 250);
}

static void check_tap_stop_during_write() {
    tap_capture capture;
    capture.start(1.0);
    std::atomic<bool> copying{false}, finish{false}, stopped{false}, written{false};
    struct blocked_sample {
        std::atomic<bool>& copying;
        std::atomic<bool>& finish;
        operator float() const {
            copying.store(true, std::memory_order_release);
            while (!finish.load(std::memory_order_acquire)) std::this_thread::yield();
            return 0.5f;
        }
    };
    const blocked_sample sample{copying, finish};
    tap_head h;
    h.rate = 44100;
    h.channels = 1;
    std::thread writer([&] { written.store(capture.write(capture.ticket(), &sample, 1, h)); });
    while (!copying.load(std::memory_order_acquire)) std::this_thread::yield();
    std::thread reader([&] {
        capture.stop();
        stopped.store(true, std::memory_order_release);
    });
    while (capture.active()) std::this_thread::yield();
    CHECK(!stopped.load(std::memory_order_acquire));
    finish.store(true, std::memory_order_release);
    writer.join();
    reader.join();
    CHECK(written.load() && capture.sample_capacity() == 0 && capture.front() == nullptr);
}

static std::atomic<bool> tap_stop_entered{false}, tap_writer_published{false}, tap_notify_allowed{false};
static void tap_test_stop_hook() {
    tap_stop_entered.store(true, std::memory_order_release);
    while (!tap_writer_published.load(std::memory_order_acquire)) std::this_thread::yield();
}
static void tap_test_notify_hook() {
    tap_writer_published.store(true, std::memory_order_release);
    while (!tap_notify_allowed.load(std::memory_order_acquire)) std::this_thread::yield();
}
static void check_tap_stop_waits_for_writer_notification() {
    tap_capture capture;
    capture.start(1);
    std::atomic<bool> copying{false}, finish{false}, stopped{false};
    struct delayed {
        std::atomic<bool>& copying;
        std::atomic<bool>& finish;
        operator float() const {
            copying.store(true, std::memory_order_release);
            while (!finish.load(std::memory_order_acquire)) std::this_thread::yield();
            throw 1;
        }
    } sample{copying, finish};
    tap_head h;
    h.rate = 44100;
    h.channels = 1;
    tap_test_stop_before_wait = tap_test_stop_hook;
    tap_test_before_notify = tap_test_notify_hook;
    std::thread writer([&] { try { capture.write(capture.ticket(), &sample, 1, h); } catch (...) {} });
    while (!copying.load(std::memory_order_acquire)) std::this_thread::yield();
    std::thread stopper([&] { capture.stop(); stopped.store(true, std::memory_order_release); });
    while (!tap_stop_entered.load(std::memory_order_acquire)) std::this_thread::yield();
    finish.store(true, std::memory_order_release);
    while (!tap_writer_published.load(std::memory_order_acquire)) std::this_thread::yield();
    const auto until = std::chrono::steady_clock::now() + std::chrono::milliseconds(100);
    while (!stopped.load(std::memory_order_acquire) && std::chrono::steady_clock::now() < until)
        std::this_thread::yield();
    CHECK(!stopped.load(std::memory_order_acquire));
    tap_notify_allowed.store(true, std::memory_order_release);
    writer.join();
    stopper.join();
    tap_test_stop_before_wait = nullptr;
    tap_test_before_notify = nullptr;
}

// ---- editing the playlist (D-085) ----
static void check_select_playlist_mode() {
    constexpr size_t no_playlist = std::numeric_limits<size_t>::max();
    // A playlist of 10 whose setter applies (affected, value) masks, as playlist_set_selection does.
    struct mask { size_t first = 0, len = 0; bool all = false; bool val = false; bool is_range = false;
        bool at(size_t i, const std::vector<bool>&) const { return all || (i >= first && i - first < len); } };
    struct fake_playlist {
        size_t active = 0;
        std::vector<bool> sel = std::vector<bool>(10, false);
        size_t focused = 99, scrolled = 99;
        size_t get_active_playlist() { return active; }
        size_t playlist_get_item_count(size_t) { return sel.size(); }
        bool playlist_is_item_selected(size_t, size_t i) { return sel[i]; }
        void playlist_set_selection(size_t, const mask& affected, const mask& status) {
            for (size_t i = 0; i < sel.size(); ++i)
                if (affected.at(i, sel)) sel[i] = status.is_range ? status.at(i, sel) : status.val;
        }
        void playlist_set_focus_item(size_t, size_t i) { focused = i; }
        void playlist_ensure_visible(size_t, size_t i) { scrolled = i; }
    };
    const auto range = [](size_t f, size_t l) { mask m; m.first = f; m.len = l; m.is_range = true; return m; };
    const auto all = [] { mask m; m.all = true; m.val = true; return m; };
    const auto val = [](bool v) { mask m; m.val = v; return m; };
    fake_playlist pm;
    pm.sel[0] = true;
    // Replace: the range alone, the focus inside it.
    CHECK(select_playlist_mode(pm, no_playlist, 2, 3, k_sel_replace, 3, range, all, val));
    CHECK(!pm.sel[0] && pm.sel[2] && pm.sel[3] && pm.sel[4] && !pm.sel[5] && pm.focused == 3 && pm.scrolled == 3);
    // Add keeps the rest; a focus outside the range takes its first item.
    CHECK(select_playlist_mode(pm, no_playlist, 7, 9, k_sel_add, 0, range, all, val));
    CHECK(pm.sel[2] && pm.sel[7] && pm.sel[8] && pm.sel[9] && pm.focused == 7);
    // Toggle: a range with something selected in it is cleared, the rest kept.
    CHECK(select_playlist_mode(pm, no_playlist, 4, 2, k_sel_toggle, 5, range, all, val));
    CHECK(pm.sel[2] && pm.sel[3] && !pm.sel[4] && !pm.sel[5] && pm.sel[7] && pm.focused == 5);
    // ... and one with nothing selected is selected (a Ctrl+click on an unselected row).
    CHECK(select_playlist_mode(pm, no_playlist, 5, 1, k_sel_toggle, 5, range, all, val));
    CHECK(pm.sel[5] && pm.sel[2] && pm.sel[7]);
    CHECK(select_playlist_mode(pm, no_playlist, 5, 1, k_sel_toggle, 5, range, all, val));
    CHECK(!pm.sel[5] && pm.sel[2]);
    // A negative focus leaves the focus where it is (select all).
    pm.focused = 3;
    CHECK(select_playlist_mode(pm, no_playlist, 0, INT32_MAX, k_sel_add, -1, range, all, val));
    CHECK(pm.focused == 3);
    for (bool b : pm.sel) CHECK(b);
    // Nothing for an out-of-range start, no count, an unknown mode or no playlist.
    CHECK(!select_playlist_mode(pm, no_playlist, 10, 1, k_sel_add, 0, range, all, val));
    CHECK(!select_playlist_mode(pm, no_playlist, -1, 1, k_sel_add, 0, range, all, val));
    CHECK(!select_playlist_mode(pm, no_playlist, 0, 0, k_sel_add, 0, range, all, val));
    CHECK(!select_playlist_mode(pm, no_playlist, 0, 1, 3, 0, range, all, val));
    pm.active = no_playlist;
    CHECK(!select_playlist_mode(pm, no_playlist, 0, 1, k_sel_replace, 0, range, all, val));
}

static void check_remove_plan() {
    CHECK(remove_plan(true, 5, 2, false, false) == 1);
    CHECK(remove_plan(true, 5, 2, false, true) == -1);   // locked: refused before anything
    CHECK(remove_plan(true, 5, 0, false, true) == 0);    // nothing selected: nothing, no note
    CHECK(remove_plan(false, 0, 0, false, false) == 0);  // no active playlist
    CHECK(remove_plan(true, 5, 5, true, false) == 0);    // a crop of everything removes nothing
    CHECK(remove_plan(true, 5, 4, true, true) == -1);
    CHECK(remove_plan(true, 5, 5, false, false) == 1);
}

static void check_paste_at() {
    CHECK(paste_at(0, 5) == 1);
    CHECK(paste_at(4, 5) == 5);
    CHECK(paste_at(std::numeric_limits<size_t>::max(), 5) == 5);  // no focus: the end
    CHECK(paste_at(0, 0) == 0);
}

static void check_queue_marks() {
    struct entry { size_t m_playlist, m_item; };
    const entry q[] = {{1, 4}, {0, 2}, {1, 0}, {1, 4}, {std::numeric_limits<size_t>::max(), 3}};
    int32_t items[8] = {}, places[8] = {};
    CHECK(queue_marks(q, 5, 1, items, places, 8) == 3);
    CHECK(items[0] == 4 && places[0] == 0 && items[1] == 0 && places[1] == 2 && items[2] == 4 && places[2] == 3);
    // The count alone, and a short buffer written only to its room.
    CHECK(queue_marks(q, 5, 1, nullptr, nullptr, 0) == 3);
    int32_t one[1] = {-7}, onep[1] = {-7};
    CHECK(queue_marks(q, 5, 1, one, onep, 1) == 3 && one[0] == 4 && onep[0] == 0);
    CHECK(queue_marks(q, 5, 2, items, places, 8) == 0);
    CHECK(queue_marks<entry>(nullptr, 5, 1, items, places, 8) == 0);
}

static void check_remove_selected() {
    constexpr size_t none = std::numeric_limits<size_t>::max();
    struct fake_playlist {
        size_t active = 0, n = 5, selected = 2;
        uint32_t mask = 0;
        std::vector<std::string> calls;
        size_t get_active_playlist() { return active; }
        size_t playlist_get_item_count(size_t) { return n; }
        size_t playlist_get_selection_count(size_t, size_t) { return selected; }
        uint32_t playlist_lock_get_filter_mask(size_t) { return mask; }
        void playlist_undo_backup(size_t) { calls.push_back("backup"); }
        void playlist_remove_selection(size_t, bool crop) { calls.push_back(crop ? "crop" : "remove"); }
    };
    int copies = 0;
    auto copy_ok = [&] { ++copies; return 1; };
    // Removal: one undo step, then the removal.
    fake_playlist pm;
    CHECK(remove_selected(pm, none, false, 4u, copy_ok, false) == 1);
    CHECK((pm.calls == std::vector<std::string>{"backup", "remove"}) && copies == 0);
    // Locked: refused before any undo step, and a cut copies nothing.
    pm = {};
    pm.mask = 4;
    CHECK(remove_selected(pm, none, false, 4u, copy_ok, false) == -1);
    CHECK(remove_selected(pm, none, false, 4u, copy_ok, true) == -1);
    CHECK(pm.calls.empty() && copies == 0);
    // Another lock bit does not refuse it.
    pm = {};
    pm.mask = 2;
    CHECK(remove_selected(pm, none, true, 4u, copy_ok, false) == 1);
    CHECK((pm.calls == std::vector<std::string>{"backup", "crop"}));
    // A cut copies first, then the undo step and the removal.
    pm = {};
    std::vector<std::string>* log = &pm.calls;
    auto copy_logged = [&] { log->push_back("copy"); return 1; };
    CHECK(remove_selected(pm, none, false, 4u, copy_logged, true) == 1);
    CHECK((pm.calls == std::vector<std::string>{"copy", "backup", "remove"}));
    // A clipboard that was not set: nothing removed, no undo step, its answer returned.
    pm = {};
    CHECK(remove_selected(pm, none, false, 4u, [] { return -2; }, true) == -2);
    CHECK(pm.calls.empty());
    // Nothing selected, a crop of everything, no playlist: nothing.
    pm = {};
    pm.selected = 0;
    CHECK(remove_selected(pm, none, false, 4u, copy_ok, true) == 0);
    pm = {};
    pm.selected = 5;
    CHECK(remove_selected(pm, none, true, 4u, copy_ok, false) == 0);
    pm = {};
    pm.active = none;
    CHECK(remove_selected(pm, none, false, 4u, copy_ok, false) == 0);
    CHECK(pm.calls.empty() && copies == 0);
}

static int g_drag_origin_events = 0;

void mdp_ui_event(int32_t kind, double value) {
    CHECK(kind == MDP_EV_DRAG_ORIGIN && value == 0.0);
    ++g_drag_origin_events;
}

static void check_drag_origin_callbacks() {
    bool unchanged = true;
    const auto find_origin = [] { return size_t{2}; };
    CHECK(!invalidate_drag_origin(true, unchanged, 1, find_origin) && unchanged);
    CHECK(invalidate_drag_origin(true, unchanged, 2, find_origin) && !unchanged);
    CHECK(!invalidate_drag_origin(true, unchanged, 2, find_origin));

    struct FakeBase {
        enum : unsigned {
            flag_on_items_added = 1, flag_on_items_removed = 2, flag_on_items_reordered = 4,
            flag_on_items_replaced = 8, flag_on_playlists_removed = 16,
        };
        const unsigned subscribed;
        explicit FakeBase(unsigned flags) : subscribed(flags) {}
        virtual ~FakeBase() = default;
        virtual void on_items_added(size_t, size_t, int, const int&) = 0;
        virtual void on_items_removed(size_t, const int&, size_t, size_t) = 0;
        virtual void on_items_reordered(size_t, const size_t*, size_t) = 0;
        virtual void on_items_replaced(size_t, const int&, const int&) = 0;
        virtual void on_playlists_removed(const int&, size_t, size_t) = 0;
    };
    struct Callbacks final : drag_playlist_events<FakeBase, int, int, int> {
        size_t current = 2;
        bool live = true;
        bool unchanged = true;
        bool fail_lookup = false;
        int lookups = 0;
        int counts_changed = 0;
        Callbacks() : drag_playlist_events(32) {}
        void origin_changed(size_t pl) override {
            notify_drag_origin_change(live, unchanged, pl, [&] {
                ++lookups;
                if (fail_lookup) throw std::runtime_error("no playlist manager");
                return current;
            });
        }
        void origin_maybe_removed() override { origin_changed(static_cast<size_t>(-1)); }
        void playlist_counts_changed() override { ++counts_changed; }
    };
    struct Probe {
        unsigned flag;
        void (*notify)(FakeBase&, size_t);
        bool counts;
    };
    const Probe probes[] = {
        {FakeBase::flag_on_items_added, [](FakeBase& cb, size_t i) { cb.on_items_added(i, 0, 0, 0); }, true},
        {FakeBase::flag_on_items_removed, [](FakeBase& cb, size_t i) { cb.on_items_removed(i, 0, 2, 1); }, true},
        {FakeBase::flag_on_items_reordered, [](FakeBase& cb, size_t i) { cb.on_items_reordered(i, nullptr, 0); }, false},
        {FakeBase::flag_on_items_replaced, [](FakeBase& cb, size_t i) { cb.on_items_replaced(i, 0, 0); }, false},
    };
    for (const auto& probe : probes) {
        Callbacks cb;
        const int before = g_drag_origin_events;
        CHECK((cb.subscribed & probe.flag) != 0);
        if (cb.subscribed & probe.flag) {
            probe.notify(cb, 1);
            CHECK(cb.unchanged);
            CHECK(g_drag_origin_events == before);
            probe.notify(cb, 2);
            CHECK(!cb.unchanged);
            CHECK(g_drag_origin_events == before + 1);
            probe.notify(cb, 2);
            CHECK(g_drag_origin_events == before + 1);
            CHECK(cb.lookups == 2);
            CHECK(cb.counts_changed == (probe.counts ? 3 : 0));
        }
    }

    Callbacks removed;
    const int before_removal = g_drag_origin_events;
    CHECK((removed.subscribed & FakeBase::flag_on_playlists_removed) != 0);
    if (removed.subscribed & FakeBase::flag_on_playlists_removed) {
        removed.on_playlists_removed(0, 3, 2);
        CHECK(removed.unchanged);
        CHECK(g_drag_origin_events == before_removal);
        removed.current = static_cast<size_t>(-1);
        removed.on_playlists_removed(0, 2, 1);
        CHECK(!removed.unchanged);
        CHECK(g_drag_origin_events == before_removal + 1);
        CHECK(removed.counts_changed == 2);
    }

    Callbacks idle;
    const int before_idle = g_drag_origin_events;
    idle.live = false;
    idle.on_items_reordered(2, nullptr, 0);
    CHECK(idle.unchanged && idle.lookups == 0);
    CHECK(g_drag_origin_events == before_idle);
    Callbacks unresolved;
    unresolved.fail_lookup = true;
    unresolved.on_items_replaced(2, 0, 0);
    CHECK(!unresolved.unchanged);
    CHECK(g_drag_origin_events == before_idle + 1);
}

static void check_remove_dragged() {
    const size_t none = static_cast<size_t>(-1);
    struct fake_playlist {
        std::vector<int> items{10, 11, 12, 13, 14};
        uint32_t mask = 0;
        std::vector<std::string> calls;
        size_t playlist_get_item_count(size_t) { return items.size(); }
        int playlist_get_item_handle(size_t, size_t i) { return items[i]; }
        uint32_t playlist_lock_get_filter_mask(size_t) { return mask; }
        void playlist_undo_backup(size_t) { calls.push_back("backup"); }
    };
    std::vector<uint8_t> removed;
    fake_playlist pm;
    auto remove = [&](size_t, const std::vector<uint8_t>& m) {
        pm.playlist_undo_backup(0);
        removed = m;
        return true;
    };
    // A foreign view inserted an identical pair before the second original.
    {
        std::vector<size_t> at{1, 3};
        const std::vector<int> payload{11,13};
        bool dropping = false;
        auto add = [&](int first) {
            return drag_insert(dropping, 2, 2, 5, at, payload, [&](size_t i) { return i ? 13 : first; });
        };
        CHECK(!add(11));
        dropping = true;
        CHECK(!add(14));
        CHECK(add(11) && !add(11));
        pm.items = {10,11,11,13,12,13,14};
        CHECK(remove_dragged(pm, 0, none, true, at, payload, 4u, remove) == 1);
        CHECK((removed == std::vector<uint8_t>{0,1,0,0,0,1,0}));
        pm = {};
        removed.clear();
    }
    // A move: the items carried go, one undo step first.
    CHECK(remove_dragged(pm, 0, none, true, {1, 3}, std::vector<int>{11, 13}, 4u, remove) == 1);
    CHECK((pm.calls == std::vector<std::string>{"backup"}));
    CHECK((removed == std::vector<uint8_t>{0, 1, 0, 1, 0}));
    // A changed origin can leave identical duplicate handles at the same indices.
    pm = {};
    removed.clear();
    CHECK(remove_dragged(pm, 0, none, false, {1, 3}, std::vector<int>{11, 13}, 4u, remove) == 0);
    CHECK(pm.calls.empty() && removed.empty());
    // A single mismatched or missing item prevents any partial removal.
    pm.items = {10, 13, 12, 11};
    CHECK(remove_dragged(pm, 0, none, true, {1, 3, 7}, std::vector<int>{11, 13, 17}, 4u, remove) == 0);
    CHECK(pm.calls.empty() && removed.empty());
    pm.items = {10, 11, 12};
    CHECK(remove_dragged(pm, 0, none, true, {1, 3}, std::vector<int>{11, 13}, 4u, remove) == 0);
    CHECK(pm.calls.empty() && removed.empty());
    // Locked against removals since the drag began: refused, no undo step.
    pm = {};
    removed.clear();
    pm.mask = 4;
    CHECK(remove_dragged(pm, 0, none, true, {0}, std::vector<int>{10}, 4u, remove) == -1);
    CHECK(pm.calls.empty() && removed.empty());
    // Another lock bit does not refuse it.
    pm.mask = 2;
    CHECK(remove_dragged(pm, 0, none, true, {0}, std::vector<int>{10}, 4u, remove) == 1);
    CHECK(remove_dragged(pm, 0, none, true, {0}, std::vector<int>{10}, 4u,
        [](size_t, const std::vector<uint8_t>&) { return false; }) == -1);
    // The playlist gone, or nothing carried: nothing.
    pm = {};
    removed.clear();
    CHECK(remove_dragged(pm, none, none, true, {0}, std::vector<int>{10}, 4u, remove) == 0);
    CHECK(remove_dragged(pm, 0, none, true, {}, std::vector<int>{}, 4u, remove) == 0);
    CHECK(pm.calls.empty() && removed.empty());
}

static void check_tag_values() {
    const std::string_view fields = "ARTIST; ALBUM ARTIST ;Genre";
    CHECK(tag_values("Allegro; Adagio", is_multivalue_field(fields, "TITLE")) ==
        std::vector<std::string>{"Allegro; Adagio"});
    CHECK(tag_values("Allegro; Adagio", is_multivalue_field("TITLE", "title")) ==
        (std::vector<std::string>{"Allegro", "Adagio"}));
    CHECK(tag_values("a; b", is_multivalue_field("", "artist")) == std::vector<std::string>{"a; b"});
    CHECK(tag_values("Rock; Pop", is_multivalue_field(fields, "genre")) ==
        (std::vector<std::string>{"Rock", "Pop"}));
    CHECK(tag_values("Alpha;Beta ; Gamma;;  Delta", is_multivalue_field(fields, "artist")) ==
        (std::vector<std::string>{"Alpha", "Beta ", "Gamma", "Delta"}));
    CHECK(tag_values(" spaced ; x", is_multivalue_field(fields, "album artist")) ==
        (std::vector<std::string>{" spaced ", "x"}));
    CHECK(tag_values("", false).empty());
    CHECK(tag_values("; ", true).empty());
    CHECK(tag_values("a; ; b; ", true) == (std::vector<std::string>{"a", "b"}));
}

static void check_unlisted_fields_keep_multiple_values() {
    CHECK(field_values_editable(false, 0));
    CHECK(field_values_editable(false, 1));
    CHECK(!field_values_editable(is_multivalue_field("ARTIST;GENRE", "TITLE"), 2));
    CHECK(!field_values_editable(is_multivalue_field("", "ARTIST"), 2));
    CHECK(field_values_editable(is_multivalue_field("ARTIST;GENRE", "ARTIST"), 2));
}

static void check_field_update_replaces_values_in_order() {
    std::vector<std::string> stored = {"old", "second old"};
    const std::vector<std::string> expected = {"Alpha", "Beta"};
    std::vector<std::string> operations;
    const auto read = [&](size_t i) { return stored[i].c_str(); };
    const auto remove = [&] { operations.push_back("remove"); stored.clear(); };
    const auto add = [&](const std::string& value) {
        operations.push_back("add " + value);
        stored.push_back(value);
    };
    // A fresh multi-value field can appear after F2. The updater must leave it alone.
    CHECK(!apply_field_values(false, expected, stored.size(), read, remove, add));
    CHECK(operations.empty());
    CHECK(stored == (std::vector<std::string>{"old", "second old"}));
    CHECK(apply_field_values(true, expected, stored.size(), read, remove, add));
    CHECK(operations == (std::vector<std::string>{"remove", "add Alpha", "add Beta"}));
    CHECK(stored == expected);
    operations.clear();
    CHECK(!apply_field_values(true, expected, stored.size(), read, remove, add));
    CHECK(operations.empty());
}

static void check_local_field_target() {
    CHECK(is_local_field_target("file://C:/tracks/a.wav"));
    CHECK(is_local_field_target("file-relative://tracks/a.wav"));
    CHECK(!is_local_field_target("https://example.invalid/stream"));
}

static void check_field_targets_are_unique() {
    const int first = 0, second = 0, third = 0;
    const int* entries[] = {&first, &second, &first, &third, &second};
    std::vector<size_t> targets;
    copy_unique_field_targets(std::size(entries), [&](size_t i) { return entries[i]; },
        [&](size_t i) { targets.push_back(i); });
    CHECK(targets == (std::vector<size_t>{0, 1, 3}));
}

static void check_field_edit_scope() {
    const bool selected[] = { false, true, true };
    size_t asked = 0;
    const auto is_selected = [&](size_t i) { ++asked; return selected[i]; };
    CHECK(field_edit_scope(3, 1, is_selected) == field_scope::selection);
    CHECK(field_edit_scope(3, 0, is_selected) == field_scope::focus);
    CHECK(field_edit_scope(3, SIZE_MAX, is_selected) == field_scope::none);
    CHECK(asked == 2);
}

static void check_field_length() {
    const auto read = [](size_t n) { return n == 0 ? "ab" : "cde"; };
    std::vector<std::string> values;
    CHECK(read_field_values(2, 8, read, values));
    CHECK(values == (std::vector<std::string>{"ab", "cde"}));
    values.clear();
    CHECK(!read_field_values(2, 7, read, values));
}

static void check_field_newlines() {
    std::vector<std::string> values;
    CHECK(!read_field_values(1, 64, [](size_t) { return "line\nline"; }, values));
    CHECK(!read_field_values(1, 64, [](size_t) { return "line\rline"; }, values));
}

static void check_field_draft_values() {
    field_draft_values draft;
    draft.add({"Allegro", "Adagio"});
    draft.add({"Allegro", "Adagio"});
    CHECK(!draft.multiple);
    CHECK(draft.text() == "Allegro; Adagio");
    // The displayed text can be identical while the raw arrays differ.
    draft.add({"Allegro; Adagio"});
    draft.add({"Allegro", "Adagio"});
    CHECK(draft.multiple);
    CHECK(draft.text().empty());
}

static void check_field_same_value_no_write() {
    const std::vector<std::string> expected = {"Allegro", "Adagio"};
    const auto read = [&](size_t i) { return expected[i].c_str(); };
    CHECK(field_values_match(expected, expected.size(), read));
    CHECK(!field_values_match(expected, 1, read));
    CHECK(!field_values_match(expected, 2, [&](size_t i) { return read(1 - i); }));
    CHECK(field_values_match({}, 0, read));
}

static void check_field_update_rechecks_local_targets() {
    std::string_view paths[] = {"file://first.wav", "file://second.wav"};
    const auto writable = [&](size_t i) { return is_local_field_target(paths[i]); };
    const auto captured_count = std::size(paths);
    CHECK(writable(0) && writable(1));
    bool submitted = false;
    const auto submit = [&] { submitted = true; };
    paths[1] = "https://example.invalid/stream";
    CHECK(submit_field_update(captured_count, writable, submit) == 0);
    CHECK(!submitted);
    paths[1] = "file://second.wav";
    CHECK(submit_field_update(captured_count, writable, submit) == captured_count);
    CHECK(submitted);
}

static void check_timed_out_art_workers_stay_bounded() {
    art_worker_leases leases;
    auto slow = std::make_shared<int>(0);
    auto retry = std::make_shared<int>(0);
    auto other = std::make_shared<int>(0);
    CHECK(leases.acquire("slow", false, slow));
    CHECK(leases.acquire("slow", false, retry));
    CHECK(!leases.acquire("slow", false, other));
    CHECK(leases.acquire("another album", false, other));
    CHECK(!leases.acquire("over limit", false, other));
    slow.reset();
    CHECK(leases.acquire("after worker exit", false, other));

    art_worker_leases mixed;
    CHECK(mixed.acquire("source-a://first", true, retry));
    CHECK(mixed.acquire("source-b://second", true, other));
    CHECK(!mixed.acquire("source-c://third", true, other));
    CHECK(mixed.acquire("local album", false, other));
    retry.reset();
    CHECK(mixed.acquire("source-c://third", true, other));
}

static void check_http_gate() {
    struct signal { bool set = false; void abort() { set = true; } };
    signal lyrics, art, late;
    http_gate<signal> gate;
    bool first = true, second = true;
    CHECK(gate.enter(&first, lyrics, [&] { return first; }));
    CHECK(gate.enter(&second, art, [&] { return second; }));
    first = false;
    gate.cancel(&first);
    CHECK(lyrics.set && !art.set);
    gate.leave(lyrics);
    CHECK(!gate.enter(&first, late, [&] { return first; }));
    gate.cancel(nullptr);
    CHECK(art.set);
    gate.leave(art);
    CHECK(!gate.enter(&second, late, [&] { return second; }));
}

int main() {
    check_http_gate();
    check_timed_out_art_workers_stay_bounded();
    check_status_totals();
    check_status_jobs();
    check_status_playlist_events();
    check_status_script_cache_and_flags();
    check_utf8_cut();
    check_pack_row();
    check_group_starts();
    check_group_blanks();
    check_group_levels();
    check_is_identity();
    check_group_fsm();
    check_ctx_flags();
    check_ctx_select_plan();
    check_range_focus();
    check_range_stays_in_the_playlist_it_started_in();
    check_throwing_console_does_not_escape_shim_guards();
    check_ctx_gen();
    check_move_order();
    check_pls_lock_bits();
    check_ctx_flatten();
    check_mm();
    check_mm_all();
    check_guid_text();
    check_dui_cfgs();
    check_dui_cfgs_more();
    check_dui_store();
    check_vis();
    check_vis_plan();
    check_tap();
    check_tap_regressions();
    check_tap_capture_budget();
    check_tap_repeat_track();
    check_tap_restart_and_output_clock();
    check_tap_resume_and_anchor();
    check_tap_analysis_handoff();
    check_tap_racing_seeks_and_stale_front();
    check_tap_pcm_limit();
    check_tap_learns_buffer_depth();
    check_tap_spill_recovers_without_new_epoch();
    check_tap_keeps_a_deep_single_format_batch();
    check_tap_stop_during_write();
    check_tap_stop_waits_for_writer_notification();
    check_mm_order();
    check_http_status();
    check_track_commands();
    check_art();
    check_art_kinds();
    check_dui_cuts();
    check_opaque_decide();
    check_shade_fits();
    check_layer_alpha();
    check_cfg_listeners();
    check_theme_cycle();
    check_select_playlist_mode();
    check_remove_plan();
    check_paste_at();
    check_queue_marks();
    check_remove_selected();
    check_drag_origin_callbacks();
    check_remove_dragged();
    check_tag_values();
    check_unlisted_fields_keep_multiple_values();
    check_field_update_replaces_values_in_order();
    check_local_field_target();
    check_field_targets_are_unique();
    check_field_edit_scope();
    check_field_length();
    check_field_newlines();
    check_field_draft_values();
    check_field_same_value_no_write();
    check_field_update_rechecks_local_targets();
    if (g_failed) {
        std::printf("pure_test: %d check(s) failed\n", g_failed);
        return 1;
    }
    std::printf("pure_test: all checks passed\n");
    return 0;
}
