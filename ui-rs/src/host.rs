//! The shim's C ABI (component/src/mdplay_abi.h) as safe wrappers. Main thread only.

use std::ffi::{CStr, CString, c_char, c_void};
use std::num::NonZeroIsize;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

#[cfg(test)]
use fake::*;

#[cfg(not(test))]
unsafe extern "C" {
    fn mdp_host_start_work(job: *mut c_void) -> i32;
    fn mdp_host_http_get(
        token: *const c_void,
        url: *const c_char,
        agent: *const c_char,
        data: *mut u8,
        cap: i32,
        status_rate: *mut i32,
    ) -> i32;
    fn mdp_host_tf_valid(script: *const c_char) -> i32;
    fn mdp_host_extensions() -> i32;
    fn mdp_host_track_command(row: i32, command: i32) -> i32;
    fn mdp_host_popularity(
        token: *const c_void,
        agent: *const c_char,
        artist: *const c_char,
        list: i32,
        secret: *const u8,
        length: i32,
        data: *mut u8,
        cap: i32,
        status_rate: *mut i32,
    ) -> i32;
    fn mdp_host_http_cancel(token: *const c_void);
    fn mdp_host_offsets_get(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_offsets_set(value: *const c_char);
    fn mdp_host_token_get(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_token_set(value: *const c_char) -> i32;
    fn mdp_host_pb_command(cmd: i32);
    fn mdp_host_pb_state() -> i32;
    fn mdp_host_pb_position() -> f64;
    fn mdp_host_pb_length() -> f64;
    fn mdp_host_pb_seek(seconds: f64);
    fn mdp_host_volume_get() -> f32;
    fn mdp_host_volume_set(db: f32);
    fn mdp_host_order_count() -> i32;
    fn mdp_host_order_name(index: i32, buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_order_get() -> i32;
    fn mdp_host_order_set(index: i32);
    fn mdp_host_format_playing(script: *const c_char, buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_format_status(
        script: *const c_char,
        fallback: i32,
        buf: *mut c_char,
        cap: i32,
    ) -> i32;
    fn mdp_host_format_own(script: *const c_char, slot: i32, buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_status_total(count: *mut i32, seconds: *mut f64) -> i32;
    fn mdp_host_status_flags() -> u32;
    fn mdp_host_watch_playlists();
    fn mdp_host_pl_count() -> i32;
    fn mdp_host_pl_focus() -> i32;
    fn mdp_host_pl_playing() -> i32;
    fn mdp_host_pl_format_row(
        index: i32,
        scripts: *const *const c_char,
        count: i32,
        buf: *mut c_char,
        cap: i32,
    ) -> i32;
    fn mdp_host_pl_groups(script: *const c_char, starts: *mut i32, blank: *mut u8, cap: i32)
    -> i32;
    fn mdp_host_pl_group_text(index: i32, script: *const c_char, buf: *mut c_char, cap: i32)
    -> i32;
    fn mdp_host_pl_selection(first: i32, buf: *mut u8, cap: i32, selected: *mut u8) -> i32;
    fn mdp_host_pl_selection_mask(words: *mut u64, cap: i32) -> i32;
    fn mdp_host_pl_select(index: i32);
    // Select a range and focus one item of it (D-052).
    fn mdp_host_pl_select_range(first: i32, count: i32, focus: i32);
    fn mdp_host_pl_play(index: i32);
    fn mdp_host_pl_context_select(first: i32, count: i32);
    fn mdp_host_pl_move_selection(to: i32) -> i32;
    // Editing the playlist (D-085).
    fn mdp_host_pl_select_mod(first: i32, count: i32, mode: i32, focus: i32);
    fn mdp_host_pl_remove(crop: i32) -> i32;
    fn mdp_host_pl_copy(cut: i32) -> i32;
    // Rows dragged out of mdplay (D-200).
    fn mdp_host_pl_drag_begin(obj: *mut *mut c_void, effects: *mut u32) -> i32;
    fn mdp_host_pl_drag_released();
    fn mdp_host_pl_drag_done(moved: i32) -> i32;
    fn mdp_host_pl_drop_native_probe(obj: *mut c_void) -> i32;
    fn mdp_host_pl_drop_native(obj: *mut c_void, to: i32) -> i32;
    fn mdp_host_pl_can_paste() -> i32;
    fn mdp_host_pl_paste() -> i32;
    fn mdp_host_pl_undo(redo: i32) -> i32;
    fn mdp_host_pl_queue(items: *mut i32, places: *mut i32, cap: i32) -> i32;
    // Sort the active playlist by a column's script (D-058).
    fn mdp_host_pl_sort(script: *const c_char, descending: i32) -> i32;
    fn mdp_host_pl_add_paths(paths: *const c_char, count: i32, to: i32) -> i32;
    fn mdp_host_pls_count() -> i32;
    fn mdp_host_pls_active() -> i32;
    fn mdp_host_pls_playing() -> i32;
    fn mdp_host_pls_name(i: i32, buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_pls_items(i: i32) -> i32;
    fn mdp_host_pls_locks(i: i32) -> u32;
    fn mdp_host_pls_activate(i: i32);
    fn mdp_host_pls_create(at: i32) -> i32;
    fn mdp_host_pls_rename(i: i32, name: *const c_char) -> i32;
    fn mdp_host_pls_remove(i: i32) -> i32;
    fn mdp_host_pls_move(from: i32, to: i32) -> i32;
    fn mdp_host_pls_send(target: i32) -> i32;
    // The playlists' menu (D-080).
    fn mdp_host_pls_ctx_build(i: i32, view: i32, generation: *mut u32) -> i32;
    fn mdp_host_pls_lock_name(i: i32, buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_pls_lock_show(i: i32) -> i32;
    fn mdp_host_pls_recycled_count() -> i32;
    fn mdp_host_pls_recycled(i: i32, id: *mut u32, buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_pls_restore(id: u32) -> i32;
    fn mdp_host_pls_recycled_clear();
    fn mdp_host_pls_save(i: i32) -> i32;
    fn mdp_host_pls_save_all() -> i32;
    fn mdp_host_pls_load() -> i32;
    fn mdp_host_ctx_build(view: i32, generation: *mut u32) -> i32;
    fn mdp_host_ctx_row(
        i: i32,
        kind: *mut i32,
        depth: *mut i32,
        flags: *mut u32,
        id: *mut i32,
        label: *mut c_char,
        cap: i32,
    ) -> i32;
    fn mdp_host_ctx_run(generation: u32, id: i32) -> i32;
    fn mdp_host_ctx_close(generation: u32);
    fn mdp_host_mm_count() -> i32;
    fn mdp_host_mm_title(i: i32, buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_mm_build(menu: i32, view: i32, generation: *mut u32) -> i32;
    fn mdp_host_mm_build_all(view: i32, generation: *mut u32) -> i32;
    fn mdp_host_original_request(kind: i32) -> i32;
    fn mdp_host_original_take(id: i32, data: *mut u8, cap: i32) -> i32;
    fn mdp_host_original_cancel(id: i32);
    fn mdp_host_playing_path(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_art_request(item: i32, size: i32) -> i32;
    fn mdp_host_art_request_track(which: i32, size: i32) -> i32;
    fn mdp_host_art_take(id: i32, rgba: *mut u8, cap: i32, w: *mut i32, h: *mut i32) -> i32;
    fn mdp_host_art_cancel_all();
    fn mdp_host_art_has_abandoned() -> i32;
    // The kinds of picture and foobar2000's own viewer (D-120).
    fn mdp_host_art_request_track_kind(which: i32, size: i32, kind: i32, step: i32) -> i32;
    fn mdp_host_art_take_kind(
        id: i32,
        rgba: *mut u8,
        cap: i32,
        w: *mut i32,
        h: *mut i32,
        kind: *mut i32,
    ) -> i32;
    fn mdp_host_art_view_track(which: i32, kind: i32) -> i32;
    fn mdp_host_art_view_item(item: i32, kind: i32) -> i32;
    fn mdp_host_cmd(cmd: i32);
    fn mdp_host_main_icon(size: i32) -> HICON;
    fn mdp_host_key(vk: u32) -> i32;
    fn mdp_host_cfg_get(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_cfg_set(value: *const c_char);
    // foobar2000's "cursor follows playback" preference (D-050).
    fn mdp_host_cfg_cursor_follows() -> i32;
    // The layout text (D-015), its own cfg_var, separate from the placement above.
    fn mdp_host_layout_get(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_layout_set(value: *const c_char);
    // The look's text (D-024), its own cfg_var.
    fn mdp_host_look_get(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_look_set(value: *const c_char);
    // The playlist view's own choices (D-059), its own cfg_var.
    fn mdp_host_view_get(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_view_set(value: *const c_char);
    // The column model (D-180), its own cfg_var.
    fn mdp_host_columns_get(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_columns_set(value: *const c_char);
    // F2's tag edit (D-182): the items taken, their value, the write, the end.
    fn mdp_host_pl_field_begin(
        field: *const c_char,
        buf: *mut c_char,
        cap: i32,
        multiple: *mut i32,
    ) -> i32;
    fn mdp_host_pl_field_commit(value: *const c_char) -> i32;
    fn mdp_host_pl_field_end();
    // A look file's open or save dialog (D-042).
    fn mdp_host_profile_path(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_look_file_dialog(
        save: i32,
        folder: *const c_char,
        buf: *mut c_char,
        cap: i32,
    ) -> i32;
    // The saved layouts (D-070), their own cfg_var, and a layout file's dialog.
    fn mdp_host_layout_presets_get(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_layout_presets_set(value: *const c_char);
    fn mdp_host_layout_file_dialog(save: i32, buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_log(text: *const c_char);
    fn mdp_host_timing(text: *const c_char);
    // Default UI elements hosted in the layout (D-039).
    fn mdp_host_dui_count() -> i32;
    fn mdp_host_dui_info(
        i: i32,
        guid: *mut c_char,
        name: *mut c_char,
        group: *mut c_char,
        cap: i32,
    ) -> i32;
    fn mdp_host_dui_create(handle: u32, guid: *const c_char) -> i32;
    // Another instance of an element, and an element's saved settings (D-101, D-102).
    fn mdp_host_dui_create_instance(handle: u32, guid: *const c_char, instance: u32) -> i32;
    fn mdp_host_dui_config_get(guid: *const c_char, instance: u32, buf: *mut u8, cap: i32) -> i32;
    fn mdp_host_dui_create_with(
        handle: u32,
        guid: *const c_char,
        instance: u32,
        data: *const u8,
        len: i32,
    ) -> i32;
    fn mdp_host_dui_config_drop(guid: *const c_char, instance: u32) -> i32;
    fn mdp_host_dui_config_prune(keep: *const c_char) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn mdp_host_dui_place(
        handle: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        shown: i32,
        cuts: *const i32,
        count: i32,
    );
    fn mdp_host_dui_destroy(handle: u32);
    fn mdp_host_dui_destroy_all();
    fn mdp_host_shutdown();
    fn mdp_host_dui_theme(
        text: u32,
        back: u32,
        highlight: u32,
        selection: u32,
        dark: i32,
        font_px: i32,
        compact_font_px: i32,
    ) -> i32;
    fn mdp_host_dui_edit_mode(on: i32) -> i32;
    fn mdp_host_dui_opaque(on: i32);
    fn mdp_host_dui_alpha(handle: u32, alpha: i32) -> i32;
    fn mdp_host_dui_shade(x: i32, y: i32, w: i32, h: i32, px: *const u32) -> i32;
    fn mdp_host_dui_owns(wnd: usize) -> i32;
    fn mdp_host_vis_pcm(out: *mut f32, cap: i32, source: i32, info: *mut RawVisPcm) -> i32;
    fn mdp_host_vis_prepare(source: i32);
    fn mdp_host_vis_close();
}

pub const PB_STOP: i32 = 0;
pub const PB_PLAY: i32 = 1;
pub const PB_PAUSE: i32 = 2;
pub const PB_PREV: i32 = 3;
pub const PB_NEXT: i32 = 4;
pub const PB_RANDOM: i32 = 5;

pub const CMD_PREFERENCES: i32 = 0;
pub const CMD_EXIT: i32 = 1;
pub const CMD_SWITCH_DEFAULT_UI: i32 = 2;

/// A new track started.
pub const EV_NEW_TRACK: i32 = 1;
/// Playback stopped.
pub const EV_STOP: i32 = 2;
pub const EV_SEEK: i32 = 4;
/// The active playlist's items changed: re-read and re-format the rows.
/// The playback time's once-a-second event (`MDP_EV_TIME`): only what moves with time changes.
pub const EV_TIME: i32 = 5;
pub const EV_PLAYLIST: i32 = 8;
/// The `EV_PLAYLIST` value that says only the items' info changed (a tag or statistics write, the
/// info read after an add), not the items: the right-click menu stays open for it (D-020).
pub const EV_PLAYLIST_INFO: f64 = 1.0;
/// The active playlist's selection or focus changed: re-read, keep the formatted rows.
pub const EV_SELECTION: i32 = 9;
/// `EV_SELECTION`'s value when only the focus moved.
pub const EV_SELECTION_FOCUS: f64 = 1.0;
/// The album groups `pl_groups` answered "pending" for are ready: ask again (D-018).
pub const EV_GROUPS: i32 = 10;
/// Scripts one `pl_format_row` call takes at most (`MDP_ROW_SCRIPTS_MAX`).
pub const ROW_SCRIPTS_MAX: usize = 16;
/// Bytes one formatted text may take in a row, its NUL included (`MDP_CELL_MAX`).
pub const CELL_MAX: usize = 1024;

/// The album art event: a job finished (or was dropped); take what is ready.
pub const EV_ART: i32 = 11;
pub const EV_ART_RETRYABLE: f64 = 1.0;
/// The playlists changed (made, removed, renamed, moved, locked, made active, items added or
/// removed): read them again (D-037).
pub const EV_PLAYLISTS: i32 = 12;
/// `mdp_pls_lock`'s bits: a playlist locked against a rename, its removal, adding items.
pub const PLS_NO_RENAME: u32 = 1;
pub const PLS_NO_REMOVE: u32 = 2;
pub const PLS_NO_ADD: u32 = 4;
/// A component's lock is on the playlist, whatever it refuses (D-080).
pub const PLS_LOCKED: u32 = 8;
/// Removed playlists the menu lists at most, `MDP_PLS_RECYCLED_MAX`.
pub const PLS_RECYCLED_MAX: usize = 64;
/// A hosted element asked to be shown (D-039); the value is its handle.
pub const EV_DUI_ACTIVATE: i32 = 13;
/// The playing item's info or stream title changed: the item is the same one, so what is drawn is
/// re-read and nothing follows it (D-050).
pub const EV_TRACK_INFO: i32 = 14;
pub const EV_STATUS_TOTAL: i32 = 15;
pub const EV_STATUS_FLAGS: i32 = 16;
/// foobar2000's playback queue changed: the queue marks are read again (D-085).
pub const EV_QUEUE: i32 = 17;
pub const EV_DRAG_ORIGIN: i32 = 18;
pub const EV_LYRICS: i32 = 19;
pub const EV_READY: i32 = 20;
/// Elements the shim lists at most, `MDP_DUI_MAX`.
pub const DUI_MAX: usize = 256;
/// Bytes an element's name or group may take, its NUL included, `MDP_DUI_NAME_MAX`.
pub const DUI_NAME_MAX: usize = 256;
/// A thumbnail's side at most, `MDP_ART_SIZE_MAX`.
pub const ART_SIZE_MAX: u32 = 512;
/// A picture's bytes at most, `MDP_ART_BYTES_MAX`.
#[cfg_attr(not(test), allow(dead_code))] // mirrored for the ABI-constants test
pub const ART_BYTES_MAX: usize = 16 << 20;
/// Jobs waiting at most, `MDP_ART_QUEUE_MAX`.
#[cfg_attr(not(test), allow(dead_code))] // mirrored for the ABI-constants test
pub const ART_QUEUE_MAX: usize = 16;

/// Rows one playlist menu has at most (`MDP_CTX_ROWS_MAX`).
pub const CTX_ROWS_MAX: usize = 4096;
/// The deepest a popup is listed at before its children are cut (`MDP_CTX_DEPTH_MAX`).
pub const CTX_DEPTH_MAX: usize = 16;
/// Bytes one menu label may take, its NUL included (`MDP_CTX_LABEL_MAX`).
pub const CTX_LABEL_MAX: usize = 512;
/// Top-level main menus listed at most (`MDP_MM_MAX`).
pub const MM_MAX: usize = 32;

pub const CTX_COMMAND: i32 = 0;
pub const CTX_POPUP: i32 = 1;
pub const CTX_SEPARATOR: i32 = 2;
pub const CTX_CHECKED: u32 = 1;
pub const CTX_DISABLED: u32 = 2;
pub const CTX_RADIO: u32 = 4;
pub const CTX_REDUCED: i32 = 0;
pub const CTX_FULL: i32 = 1;

/// What one row of foobar2000's playlist menu is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CtxKind {
    /// A command, with the id `ctx_run` names it by.
    Command(u32),
    /// A submenu: its children are the rows after it at depth + 1.
    Popup,
    /// A rule between items.
    Separator,
}

/// One row of the playlist menu as the shim copied it (D-020).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CtxRow {
    pub kind: CtxKind,
    pub depth: usize,
    pub enabled: bool,
    pub checked: bool,
    pub radio: bool,
    /// The name foobar2000 gives it: `&` is a literal `&` and a tab, when present, is followed by
    /// the shortcut.
    pub label: String,
}

/// The active playlist's album groups, as `pl_groups` found them.
#[derive(Clone, Debug, PartialEq)]
pub enum Groups {
    /// The first item of each run, ascending (empty for an empty playlist), and for each the
    /// shim's bits (`playlist::rows::RUN_*`): its group key formatted empty, which the view draws
    /// no header for (D-060), and with a subgroup script whether it only continues the group
    /// before it and whether its subgroup key is empty (D-190).
    Ready(Vec<usize>, Vec<u8>),
    /// Being built off the main thread: `EV_GROUPS` says when to ask again.
    Pending,
    /// No groups: the script does not work, the build failed, or the answer made no sense.
    Off,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct PlayState {
    pub playing: bool,
    pub paused: bool,
    pub seekable: bool,
}

fn read(f: impl FnOnce(*mut c_char, i32) -> i32) -> Option<String> {
    read_cap(2048, f)
}

/// A buffer of `cap` bytes, filled by `f`; -1 is no answer at all (nothing playing, no value).
fn read_cap(cap: usize, f: impl FnOnce(*mut c_char, i32) -> i32) -> Option<String> {
    let mut buf = vec![0u8; cap.max(1)];
    let n = f(buf.as_mut_ptr().cast(), buf.len() as i32);
    if n < 0 {
        return None;
    }
    buf.truncate((n as usize).min(buf.len()));
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// One of foobar2000's UI elements mdplay can host (D-039): its GUID's text (lowercase
/// 8-4-4-4-12), its name and the group Default UI lists it under.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DuiElement {
    pub guid: String,
    pub name: String,
    pub group: String,
}

/// A GUID's text as the shim writes it: 36 characters, lowercase hex digits and four dashes.
pub fn is_guid_text(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        })
}

/// The elements one can add, in the shim's order (by group, then name). One the shim answers
/// with a GUID that does not read, or no name, is left out.
pub fn dui_catalog() -> Vec<DuiElement> {
    let n = usize::try_from(unsafe { mdp_host_dui_count() })
        .unwrap_or(0)
        .min(DUI_MAX);
    let mut out = Vec::with_capacity(n);
    for i in 0..n as i32 {
        let mut guid = [0u8; 37];
        let mut name = vec![0u8; DUI_NAME_MAX];
        let mut group = vec![0u8; DUI_NAME_MAX];
        let len = unsafe {
            mdp_host_dui_info(
                i,
                guid.as_mut_ptr().cast(),
                name.as_mut_ptr().cast(),
                group.as_mut_ptr().cast(),
                DUI_NAME_MAX as i32,
            )
        };
        let Ok(len) = usize::try_from(len) else {
            continue;
        };
        let text = |b: &[u8]| {
            let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
            String::from_utf8_lossy(&b[..end]).into_owned()
        };
        let guid = text(&guid);
        let name = String::from_utf8_lossy(&name[..len.min(DUI_NAME_MAX - 1)]).into_owned();
        if !is_guid_text(&guid) || name.trim().is_empty() {
            continue;
        }
        out.push(DuiElement {
            guid,
            name,
            group: text(&group),
        });
    }
    out
}

/// What making a hosted element came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DuiMade {
    Made,
    /// Not made: no window, the handle in use, an element foobar2000 does not have.
    Not,
    /// The element's own code failed.
    Failed,
}

pub fn dui_create(handle: u32, guid: &str) -> DuiMade {
    let g = c(guid);
    match unsafe { mdp_host_dui_create(handle, g.as_ptr()) } {
        1 => DuiMade::Made,
        0 => DuiMade::Not,
        _ => DuiMade::Failed,
    }
}

/// Instance `instance` (2 or more) of element `guid`, with that instance's own saved settings
/// (D-101). Instance 1 is `dui_create`'s.
pub fn dui_create_instance(handle: u32, guid: &str, instance: u32) -> DuiMade {
    let g = c(guid);
    match unsafe { mdp_host_dui_create_instance(handle, g.as_ptr(), instance) } {
        1 => DuiMade::Made,
        0 => DuiMade::Not,
        _ => DuiMade::Failed,
    }
}

/// The most bytes of an element's settings read back (D-102): a layout file carries no more.
pub const DUI_CONFIG_MAX: usize = crate::layout::MAX_SETTING;

/// What instance `instance` of element `guid` would start from (D-102): a live one's settings
/// as it gives them now, else the ones saved for it. `None` when there are none, or they are
/// over `DUI_CONFIG_MAX`.
pub fn dui_config_get(guid: &str, instance: u32) -> Option<Vec<u8>> {
    let g = c(guid);
    let mut buf = vec![0u8; DUI_CONFIG_MAX];
    let n = unsafe {
        mdp_host_dui_config_get(
            g.as_ptr(),
            instance,
            buf.as_mut_ptr(),
            DUI_CONFIG_MAX as i32,
        )
    };
    let n = usize::try_from(n).ok().filter(|n| *n <= DUI_CONFIG_MAX)?;
    buf.truncate(n);
    Some(buf)
}

/// Instance `instance` of element `guid` made with settings an import hands over (D-102,
/// D-106): they become its saved settings only once the element was made with them.
pub fn dui_create_with(handle: u32, guid: &str, instance: u32, data: &[u8]) -> DuiMade {
    if data.len() > DUI_CONFIG_MAX {
        return DuiMade::Not;
    }
    let g = c(guid);
    match unsafe {
        mdp_host_dui_create_with(
            handle,
            g.as_ptr(),
            instance,
            data.as_ptr(),
            data.len() as i32,
        )
    } {
        1 => DuiMade::Made,
        0 => DuiMade::Not,
        _ => DuiMade::Failed,
    }
}

/// Forgets instance `instance` (2 or more) of element `guid`'s saved settings (D-106): a new
/// instance of that number starts from the element's default. Whether there were any.
pub fn dui_config_drop(guid: &str, instance: u32) -> bool {
    let g = c(guid);
    unsafe { mdp_host_dui_config_drop(g.as_ptr(), instance) == 1 }
}

/// Forgets the saved settings of every instance past the first that `keep` (each `(guid,
/// instance)` some kept layout names) does not name (D-106). How many went; `None` refused.
pub fn dui_config_prune(keep: &[(&str, u32)]) -> Option<usize> {
    let text = keep
        .iter()
        .filter(|(_, n)| *n >= 2)
        .map(|(g, n)| format!("{g}.{n}"))
        .collect::<Vec<_>>()
        .join(" ");
    let t = c(&text);
    usize::try_from(unsafe { mdp_host_dui_config_prune(t.as_ptr()) }).ok()
}

/// A rect in physical pixels of the client area: x, y, w, h.
pub type PxRect = [i32; 4];

pub fn dui_place(handle: u32, r: PxRect, shown: bool, cuts: &[PxRect]) {
    let flat: Vec<i32> = cuts.iter().flatten().copied().collect();
    let ptr = if flat.is_empty() {
        std::ptr::null()
    } else {
        flat.as_ptr()
    };
    unsafe {
        mdp_host_dui_place(
            handle,
            r[0],
            r[1],
            r[2],
            r[3],
            shown as i32,
            ptr,
            cuts.len() as i32,
        )
    }
}

pub fn dui_destroy(handle: u32) {
    unsafe { mdp_host_dui_destroy(handle) }
}

pub fn dui_destroy_all() {
    unsafe { mdp_host_dui_destroy_all() }
}

pub fn shutdown() {
    unsafe { mdp_host_shutdown() }
}

/// Colours as 0xRRGGBB.
/// The palette and type sizes foobar2000 can report to Default UI elements.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DuiTheme {
    pub text: u32,
    pub back: u32,
    pub highlight: u32,
    pub selection: u32,
    pub dark: bool,
    pub font_px: i32,
    pub compact_font_px: i32,
}

pub fn dui_theme(t: DuiTheme) -> bool {
    unsafe {
        mdp_host_dui_theme(
            t.text,
            t.back,
            t.highlight,
            t.selection,
            t.dark as i32,
            t.font_px,
            t.compact_font_px,
        ) != 0
    }
}

pub fn dui_edit_mode(on: bool) -> bool {
    unsafe { mdp_host_dui_edit_mode(on as i32) != 0 }
}

/// Whether every hosted element's window is made opaque to the compositor (D-057).
pub fn dui_opaque(on: bool) {
    unsafe { mdp_host_dui_opaque(on as i32) }
}

/// How opaque a hosted element's window is while a backdrop is on (D-265): 255 wholly. False when
/// the window does not take it (D-269).
pub fn dui_alpha(handle: u32, alpha: u8) -> bool {
    unsafe { mdp_host_dui_alpha(handle, i32::from(alpha)) != 0 }
}

/// A picture over the hosted elements (D-267): premultiplied pixels, rows of its width from the top.
/// An empty one takes it away. False when the system does not show it.
pub fn dui_shade([x, y, w, h]: PxRect, px: &[u32]) -> bool {
    let fits = w > 0 && h > 0 && px.len() == w as usize * h as usize;
    let (w, h) = if fits { (w, h) } else { (0, 0) };
    unsafe { mdp_host_dui_shade(x, y, w, h, px.as_ptr()) != 0 }
}

/// Whether `wnd` is a hosted element's window or one of its descendants, and enabled (D-057).
pub fn dui_owns(wnd: usize) -> bool {
    unsafe { mdp_host_dui_owns(wnd) != 0 }
}

/// The most samples one read of the visualizer's audio takes (`mdp_host_vis_pcm`'s cap): 85 ms
/// of 192 kHz stereo, far more than a frame's worth at any rate.
pub const VIS_PCM_CAP: usize = 1 << 15;

/// Which audio the visualizer reads (D-141): after the DSP chain (foobar2000's stream) or before it
/// (mdplay's tap, D-146).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VisSource {
    #[default]
    AfterDsp,
    BeforeDsp,
}

/// What came with a read of the visualizer's audio (D-144).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct VisPcm {
    pub frames: usize,
    pub rate: u32,
    pub channels: usize,
    pub mask: u32,
    pub track: u32,
    pub epoch: u32,
    /// Audio just before these frames was missed.
    pub gap: bool,
    /// The frames came from the tap, before the DSP chain.
    pub tap: bool,
    /// The tap is first in the chain and running.
    pub tap_live: bool,
    /// The tap is in the chain, but not first.
    pub tap_late: bool,
    /// The tap is first, but this read used the core stream.
    pub tap_first: bool,
    pub rg_scale: f32,
    pub track_time: f64,
}

#[repr(C)]
#[derive(Default)]
pub struct RawVisPcm {
    rate: u32,
    channels: u32,
    mask: u32,
    frames: u32,
    track: u32,
    epoch: u32,
    flags: u32,
    rg_scale: f32,
    track_time: f64,
}

/// The audio heard since the last read, interleaved, into `out`, opening foobar2000's stream the
/// first time; None with nothing new (stopped, paused, just started). What it says of the source
/// (the tap live or not) comes back with frames or without.
pub fn vis_pcm(out: &mut [f32], source: VisSource) -> (Option<VisPcm>, VisPcm) {
    let mut raw = RawVisPcm::default();
    let cap = out.len().min(i32::MAX as usize) as i32;
    let src = match source {
        VisSource::AfterDsp => 0,
        VisSource::BeforeDsp => 1,
    };
    let n = unsafe { mdp_host_vis_pcm(out.as_mut_ptr(), cap, src, &mut raw) };
    let info = VisPcm {
        frames: raw.frames as usize,
        rate: raw.rate,
        channels: raw.channels as usize,
        mask: raw.mask,
        track: raw.track,
        epoch: raw.epoch,
        gap: raw.flags & 1 != 0,
        tap: raw.flags & 2 != 0,
        tap_live: raw.flags & 4 != 0,
        tap_late: raw.flags & 8 != 0,
        tap_first: raw.flags & 16 != 0,
        rg_scale: raw.rg_scale,
        track_time: raw.track_time,
    };
    let ok = n > 0
        && info.rate > 0
        && info.channels > 0
        && info.frames == n as usize
        && info.frames * info.channels <= out.len();
    (ok.then_some(info), info)
}

/// The visualizer's stream released: foobar2000 stops keeping its data for mdplay, the tap stops
/// copying.
pub fn vis_prepare(source: Option<VisSource>) {
    let source = match source {
        None => -1,
        Some(VisSource::AfterDsp) => 0,
        Some(VisSource::BeforeDsp) => 1,
    };
    unsafe { mdp_host_vis_prepare(source) }
}

pub fn vis_close() {
    unsafe { mdp_host_vis_close() }
}

fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

// SAFETY (all calls below): the shim functions take plain values or NUL-terminated buffers that
// outlive the call, and are only called on foobar2000's main thread, which is where this runs.
pub fn pb_command(cmd: i32) {
    unsafe { mdp_host_pb_command(cmd) }
}
pub fn pb_state() -> PlayState {
    let s = unsafe { mdp_host_pb_state() };
    PlayState {
        playing: s & 1 != 0,
        paused: s & 2 != 0,
        seekable: s & 4 != 0,
    }
}
type Job = Box<dyn FnOnce() + Send>;
pub fn start_work(job: impl FnOnce() + Send + 'static) -> bool {
    let job = Box::into_raw(Box::new(Box::new(job) as Job));
    // SAFETY: on success the core worker takes this allocation exactly once.
    unsafe {
        if mdp_host_start_work(job.cast()) != 0 {
            return true;
        }
        drop(Box::from_raw(job));
        false
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mdp_ui_work(job: *mut c_void) {
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: only called with a successful start_work allocation.
        let task = unsafe { Box::from_raw(job.cast::<Job>()) };
        task();
    });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn mdp_ui_http_live(token: *const c_void) -> i32 {
    std::panic::catch_unwind(|| {
        // SAFETY: the caller borrows this flag for the entire synchronous GET.
        unsafe { token.cast::<AtomicBool>().as_ref() }.is_some_and(|t| t.load(Ordering::Acquire))
            as i32
    })
    .unwrap_or_default()
}
pub fn cancel_http(live: &AtomicBool) {
    live.store(false, Ordering::Release);
    unsafe { mdp_host_http_cancel(std::ptr::from_ref(live).cast()) }
}
pub fn extensions() -> i32 {
    unsafe { mdp_host_extensions() }
}
pub fn tf_valid(script: &CStr) -> bool {
    unsafe { mdp_host_tf_valid(script.as_ptr()) != 0 }
}
pub fn track_command(row: i32, command: i32) -> bool {
    unsafe { mdp_host_track_command(row, command) != 0 }
}

/// A reply in an allocation of its own size. `truncate` would keep the whole receive buffer,
/// 16 MiB for each picture, for as long as the reply lives.
fn received(buffer: &[u8], n: i32) -> Option<Vec<u8>> {
    Some(buffer.get(..usize::try_from(n).ok()?)?.to_vec())
}
pub fn http_get(live: &AtomicBool, url: &str, limit: usize) -> Option<Vec<u8>> {
    http_reply(live, url, limit, None)
}
pub fn http_reply(
    live: &AtomicBool,
    url: &str,
    limit: usize,
    meta: Option<&mut [i32; 4]>,
) -> Option<Vec<u8>> {
    if !(url.starts_with("https://") || cfg!(test) && url.starts_with("http://127.0.0.1:"))
        || !live.load(Ordering::Acquire)
    {
        return None;
    }
    let url = CString::new(url).ok()?;
    let agent = c(concat!(
        "mdplay/",
        env!("CARGO_PKG_VERSION"),
        " (https://github.com/Kaan88/mdplay)"
    ));
    let mut data = vec![0; limit];
    let n = unsafe {
        mdp_host_http_get(
            std::ptr::from_ref(live).cast(),
            url.as_ptr(),
            agent.as_ptr(),
            data.as_mut_ptr(),
            limit.try_into().ok()?,
            meta.map_or(std::ptr::null_mut(), |m| m.as_mut_ptr()),
        )
    };
    received(&data, n)
}
pub const LIST_LIMIT: usize = 4 << 20;
pub fn popularity(
    live: &AtomicBool,
    artist: &str,
    list: i32,
    secret: &str,
    info: &mut [i32; 4],
) -> Option<Vec<u8>> {
    if !live.load(Ordering::Acquire)
        || artist.len() != 36
        || !(0..=1).contains(&list)
        || secret.is_empty()
        || secret.len() > 512
        || !secret.bytes().all(|b| b.is_ascii_graphic())
    {
        return None;
    }
    let agent = c(concat!(
        "mdplay/",
        env!("CARGO_PKG_VERSION"),
        " (https://github.com/Kaan88/mdplay)"
    ));
    let id = CString::new(artist).ok()?;
    let mut data = vec![0u8; LIST_LIMIT];
    // SAFETY: the shim borrows all buffers synchronously and checks the fixed cap.
    let n = unsafe {
        mdp_host_popularity(
            std::ptr::from_ref(live).cast(),
            agent.as_ptr(),
            id.as_ptr(),
            list,
            secret.as_ptr(),
            secret.len() as i32,
            data.as_mut_ptr(),
            data.len() as i32,
            info.as_mut_ptr(),
        )
    };
    received(&data, n)
}
pub fn playing_path() -> Option<String> {
    read_cap(32768, |b, n| unsafe { mdp_host_playing_path(b, n) })
}
pub struct Original {
    id: i32,
    retry: Option<ArtKind>,
}
impl Original {
    pub fn request(kind: ArtKind) -> Option<Self> {
        let id = unsafe { mdp_host_original_request(kind as i32) };
        (id > 0).then_some(Self {
            id,
            retry: Some(kind),
        })
    }
    pub fn take(&mut self) -> Option<Vec<u8>> {
        loop {
            // Only the copy consumes a ready picture. The probe allocates nothing.
            let mut code = unsafe { mdp_host_original_take(self.id, std::ptr::null_mut(), 0) };
            if code > 0 && code as usize <= crate::art::MAX_BYTES {
                let mut data = vec![0; code as usize];
                let copied = unsafe { mdp_host_original_take(self.id, data.as_mut_ptr(), code) };
                if copied == code {
                    self.id = 0;
                    return Some(data);
                }
                code = copied;
            }
            if code == -2 {
                return None;
            }
            if code > 0 {
                unsafe { mdp_host_original_cancel(self.id) }
            }
            self.id = 0;
            if matches!(code, -1 | -4)
                && let Some(kind) = self.retry.take()
            {
                self.id = unsafe { mdp_host_original_request(kind as i32) };
                if self.id > 0 {
                    continue;
                }
            }
            return Some(Vec::new());
        }
    }
}
impl Drop for Original {
    fn drop(&mut self) {
        if self.id > 0 {
            unsafe { mdp_host_original_cancel(self.id) }
        }
    }
}
pub fn offsets_get() -> String {
    read_cap(128 * 1024, |b, n| unsafe { mdp_host_offsets_get(b, n) }).unwrap_or_default()
}
pub fn offsets_set(text: &str) {
    let s = c(text);
    unsafe { mdp_host_offsets_set(s.as_ptr()) }
}
/// The stored ListenBrainz token; empty when there is none this Windows user can read.
pub fn token_get() -> String {
    read_cap(1024, |b, n| unsafe { mdp_host_token_get(b, n) }).unwrap_or_default()
}
/// Stores it encrypted, or forgets it when empty. False: it lasts for this session only.
pub fn token_set(text: &str) -> bool {
    let s = c(text);
    unsafe { mdp_host_token_set(s.as_ptr()) == 1 }
}
pub fn lyric_tag(script: &str) -> Option<String> {
    let s = c(script);
    let read = |b, n| unsafe { mdp_host_format_playing(s.as_ptr(), b, n) };
    let small = read_cap(8192, read);
    let text = match small {
        Some(t) if t.len() < 8188 => t,
        _ => read_cap(1024 * 1024 + 1, read)?,
    };
    (!text.trim().is_empty()).then_some(text)
}

pub fn pb_position() -> f64 {
    unsafe { mdp_host_pb_position() }
}
pub fn pb_length() -> f64 {
    unsafe { mdp_host_pb_length() }
}
pub fn pb_seek(seconds: f64) {
    unsafe { mdp_host_pb_seek(seconds) }
}
pub fn volume_get() -> f32 {
    unsafe { mdp_host_volume_get() }
}
pub fn volume_set(db: f32) {
    unsafe { mdp_host_volume_set(db) }
}
pub fn order_names() -> Vec<String> {
    let n = unsafe { mdp_host_order_count() };
    (0..n)
        .filter_map(|i| read(|b, cap| unsafe { mdp_host_order_name(i, b, cap) }))
        .collect()
}
pub fn order_get() -> i32 {
    unsafe { mdp_host_order_get() }
}
pub fn order_set(index: i32) {
    unsafe { mdp_host_order_set(index) }
}
/// `script` formatted against the playing track; None when nothing plays.
pub fn format_playing(script: &str) -> Option<String> {
    let s = c(script);
    read(|b, cap| unsafe { mdp_host_format_playing(s.as_ptr(), b, cap) })
}

pub fn format_status(script: &str, fallback: bool) -> Option<String> {
    let s = c(script);
    read(|b, cap| unsafe { mdp_host_format_status(s.as_ptr(), i32::from(fallback), b, cap) })
}

/// The look's own scripts, each compiled in a slot of its own in the shim, so a draft typed in
/// the Look dialog never pushes a column's script out of the shared cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnScript {
    Title = 0,
    Tooltip = 1,
}

/// `script` formatted against the playing track in its own slot; None when nothing plays.
pub fn format_own(script: &str, slot: OwnScript) -> Option<String> {
    let s = c(script);
    read(|b, cap| unsafe { mdp_host_format_own(s.as_ptr(), slot as i32, b, cap) })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatusTotal {
    pub count: u32,
    pub selected: bool,
    pub seconds: Option<f64>,
}

pub fn status_total() -> Option<StatusTotal> {
    let (mut count, mut seconds) = (0, -1.0);
    let scope = unsafe { mdp_host_status_total(&mut count, &mut seconds) };
    Some(StatusTotal {
        count: u32::try_from(count).ok()?,
        selected: match scope {
            0 => false,
            1 => true,
            _ => return None,
        },
        seconds: (seconds.is_finite() && seconds >= 0.0).then_some(seconds),
    })
}

pub fn status_flags() -> u32 {
    unsafe { mdp_host_status_flags() }
}
/// The active playlist's item count.
pub fn pl_count() -> i32 {
    unsafe { mdp_host_pl_count() }
}
/// The focused item of the active playlist, -1 when none.
pub fn pl_focus() -> i32 {
    unsafe { mdp_host_pl_focus() }
}
/// The item of the active playlist that is playing, -1 when none.
pub fn pl_playing() -> i32 {
    unsafe { mdp_host_pl_playing() }
}
/// Item `index` of the active playlist formatted by each of `scripts` (at most
/// `ROW_SCRIPTS_MAX`), one host call for the row; None when there is no such item or the answer
/// cannot be read. The scripts are `'static` literals, so a row allocates none of them.
pub fn pl_format_row(index: usize, scripts: &[&CStr]) -> Option<Vec<String>> {
    if scripts.is_empty() || scripts.len() > ROW_SCRIPTS_MAX {
        return None;
    }
    let i = i32::try_from(index).ok()?;
    let mut ptrs = [std::ptr::null::<c_char>(); ROW_SCRIPTS_MAX];
    for (p, s) in ptrs.iter_mut().zip(scripts) {
        *p = s.as_ptr();
    }
    let count = i32::try_from(scripts.len()).ok()?;
    let mut buf = vec![0u8; scripts.len() * CELL_MAX];
    let cap = i32::try_from(buf.len()).ok()?;
    let n =
        unsafe { mdp_host_pl_format_row(i, ptrs.as_ptr(), count, buf.as_mut_ptr().cast(), cap) };
    split_cells(&buf, n, scripts.len())
}

/// The texts of a `pl_format_row` answer: `n` bytes of `buf`, each text followed by a NUL. None
/// unless there are exactly `count` of them and the answer ends on a NUL inside the buffer. No
/// path here can panic, whatever `n` and the bytes are.
pub fn split_cells(buf: &[u8], n: i32, count: usize) -> Option<Vec<String>> {
    let n = usize::try_from(n).ok()?;
    if n < 1 || count > n || n > buf.len() {
        return None;
    }
    let last = n.checked_sub(1)?;
    if *buf.get(last)? != 0 {
        return None;
    }
    let cells: Vec<String> = buf
        .get(..last)?
        .split(|b| *b == 0)
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect();
    (cells.len() == count).then_some(cells)
}

/// The active playlist's album groups by `script` (D-018): asks the count, then the starts and
/// which of them have an empty key (D-060). `script` may hold a subgroup script after one
/// `MDP_GROUP_SEP` byte (D-190): the starts are then the subgroups'.
pub fn pl_groups(script: &CStr) -> Groups {
    let g = unsafe {
        mdp_host_pl_groups(
            script.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    if g == -2 {
        return Groups::Pending;
    }
    let Ok(n) = usize::try_from(g) else {
        return Groups::Off;
    };
    if n == 0 {
        return Groups::Ready(Vec::new(), Vec::new());
    }
    // The count is outside data: a wild one is refused rather than allowed to abort the process.
    let mut starts: Vec<i32> = Vec::new();
    let mut blank: Vec<u8> = Vec::new();
    if starts.try_reserve_exact(n).is_err() || blank.try_reserve_exact(n).is_err() {
        return Groups::Off;
    }
    starts.resize(n, 0);
    blank.resize(n, 0);
    let again =
        unsafe { mdp_host_pl_groups(script.as_ptr(), starts.as_mut_ptr(), blank.as_mut_ptr(), g) };
    if again != g {
        return Groups::Off;
    }
    match starts
        .into_iter()
        .map(|s| usize::try_from(s).ok())
        .collect::<Option<Vec<usize>>>()
    {
        Some(starts) => Groups::Ready(starts, blank),
        None => Groups::Off,
    }
}

/// What sorting the active playlist came to (D-058).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sorted {
    /// foobar2000 sorted it, as one undo step.
    Done,
    /// Nothing to sort: no active playlist, or fewer than two items.
    Nothing,
    /// The playlist is locked against reordering: nothing changed.
    Locked,
    /// The sort failed.
    Failed,
}

/// Sorts the active playlist by `script`, descending when `descending`, as one undo step (D-058).
pub fn pl_sort(script: &CStr, descending: bool) -> Sorted {
    match unsafe { mdp_host_pl_sort(script.as_ptr(), i32::from(descending)) } {
        1 => Sorted::Done,
        0 => Sorted::Nothing,
        -1 => Sorted::Locked,
        _ => Sorted::Failed,
    }
}

/// The text the header of the group starting at item `index` shows: its key, formatted by the
/// shim's own key code. None when there is no such item or the script does not work.
pub fn pl_group_text(index: usize, script: &CStr) -> Option<String> {
    let i = i32::try_from(index).ok()?;
    read_cap(CELL_MAX, |b, cap| unsafe {
        mdp_host_pl_group_text(i, script.as_ptr(), b, cap)
    })
}
/// One byte per item, 1 selected / 0 not, for `count` items from `first`, with the active
/// playlist's item count the shim reports after the read. `None` when the shim could not read it:
/// the caller keeps what it had, so a failure cannot be mistaken for an empty playlist.
pub fn pl_selection(first: usize, count: usize) -> Option<(usize, Vec<bool>, bool)> {
    let mut buf = vec![0u8; count];
    let first = i32::try_from(first).ok()?;
    let cap = i32::try_from(count).ok()?;
    let mut selected = 0;
    let n = unsafe { mdp_host_pl_selection(first, buf.as_mut_ptr(), cap, &mut selected) };
    let total = usize::try_from(n).ok()?;
    Some((
        total,
        buf.into_iter().map(|b| b != 0).collect(),
        selected == 1,
    ))
}
/// A bulk snapshot for folded ranges. An item count change invalidates the snapshot.
pub fn pl_selection_mask(count: usize) -> Option<Vec<u64>> {
    let expected = i32::try_from(count).ok()?;
    let mut words = vec![0; count.div_ceil(64)];
    let cap = i32::try_from(words.len()).ok()?;
    let actual = unsafe { mdp_host_pl_selection_mask(words.as_mut_ptr(), cap) };
    (actual == expected).then_some(words)
}

/// Selects item `index` alone, focuses it and makes foobar2000 show it.
pub fn pl_select(index: usize) {
    if let Ok(i) = i32::try_from(index) {
        unsafe { mdp_host_pl_select(i) }
    }
}
/// Makes the items `first..first + count` the whole selection and focuses `focus` (one of them),
/// in one call: Shift with the list keys and a Shift click (D-052).
pub fn pl_select_range(first: usize, count: usize, focus: usize) {
    if let (Ok(f), Ok(n), Ok(i)) = (
        i32::try_from(first),
        i32::try_from(count),
        i32::try_from(focus),
    ) {
        unsafe { mdp_host_pl_select_range(f, n, i) }
    }
}
/// Plays item `index` through foobar2000's own default action.
pub fn pl_play(index: usize) {
    if let Ok(i) = i32::try_from(index) {
        unsafe { mdp_host_pl_play(i) }
    }
}

/// Moves the active playlist's selection to before item `to` (the item count: the end), as one
/// undo step (D-036). True when the order changed.
pub fn pl_move_selection(to: usize) -> bool {
    i32::try_from(to).is_ok_and(|t| unsafe { mdp_host_pl_move_selection(t) } == 1)
}

/// How `pl_select_mod` changes the selection (`mdp_sel_mode`, D-085).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelMode {
    /// The range becomes the whole selection.
    Replace = 0,
    /// The range is selected, the rest kept: Ctrl+Shift+click, Shift on a header, Select all.
    Add = 1,
    /// The range is selected when none of it is, else cleared; the rest kept: Ctrl+click.
    Toggle = 2,
}

/// Changes the selection of `count` items from `first` by `mode` and focuses `focus` (one of
/// them; `None` leaves the focus where it is), as Default UI's list does with Ctrl and Shift
/// (D-085). One host call.
pub fn pl_select_mod(first: usize, count: usize, mode: SelMode, focus: Option<usize>) {
    let focus = focus.map_or(Some(-1), |f| i32::try_from(f).ok());
    if let (Ok(f), Some(i)) = (i32::try_from(first), focus) {
        let n = i32::try_from(count).unwrap_or(i32::MAX);
        unsafe { mdp_host_pl_select_mod(f, n, mode as i32, i) }
    }
}

/// What an edit of the playlist came to (D-085).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edited {
    /// Done (or, for a paste, started).
    Done,
    /// Nothing to do: nothing selected, nothing readable on the clipboard.
    Nothing,
    /// The playlist is locked against it: nothing changed.
    Locked,
    /// foobar2000 could not do it (the clipboard could not be set).
    Failed,
}

fn edited(code: i32) -> Edited {
    match code {
        1 => Edited::Done,
        0 => Edited::Nothing,
        -1 => Edited::Locked,
        _ => Edited::Failed,
    }
}

/// Removes the active playlist's selection (`crop`: everything else), one undo step (D-085).
pub fn pl_remove(crop: bool) -> Edited {
    edited(unsafe { mdp_host_pl_remove(i32::from(crop)) })
}

/// Copies the selection to the clipboard in foobar2000's item format; `cut` removes it after, one
/// undo step (D-085).
pub fn pl_copy(cut: bool) -> Edited {
    edited(unsafe { mdp_host_pl_copy(i32::from(cut)) })
}

/// foobar2000's own data object of the active playlist's selection, for a drag out of mdplay
/// (D-200), and the drop effects the drag may offer (OLE's `DROPEFFECT` bits). The shim keeps the
/// object, and the items and their places, until [`pl_drag_done`]. None with nothing selected or
/// on an error.
pub fn pl_drag_begin() -> Option<(*mut c_void, u32)> {
    let mut obj = std::ptr::null_mut();
    let mut effects = 0u32;
    let r = unsafe { mdp_host_pl_drag_begin(&mut obj, &mut effects) };
    (r == 1 && !obj.is_null() && effects != 0).then_some((obj, effects))
}

/// Completes the outgoing drag. The shim removes a successful move's captured selection from an
/// index-verified source playlist as one undo step and releases its data object in every case.
pub fn pl_drag_done(moved: bool) -> Edited {
    edited(unsafe { mdp_host_pl_drag_done(i32::from(moved)) })
}

pub fn pl_drag_released() {
    unsafe { mdp_host_pl_drag_released() }
}

/// Owns the shim's reference for a whole row drag, including local handbacks.
pub struct DragPayload {
    object: *mut c_void,
    pub effects: u32,
}
impl DragPayload {
    pub fn begin() -> Option<Self> {
        pl_drag_begin().map(|(object, effects)| Self { object, effects })
    }
    pub fn object(&self) -> *mut c_void {
        self.object
    }
    pub fn finish(mut self, moved: bool) -> Edited {
        self.object = std::ptr::null_mut();
        pl_drag_done(moved)
    }
}
impl Drop for DragPayload {
    fn drop(&mut self) {
        if !self.object.is_null() {
            pl_drag_done(false);
        }
    }
}

/// `obj` is a live IDataObject borrowed from OLE for this call.
pub unsafe fn pl_drop_native_probe(obj: *mut c_void) -> bool {
    unsafe { mdp_host_pl_drop_native_probe(obj) == 1 }
}

/// `obj` is a live native foobar2000 IDataObject borrowed from OLE for this call.
pub unsafe fn pl_drop_native(obj: *mut c_void, to: usize) -> bool {
    unsafe { mdp_host_pl_drop_native(obj, i32::try_from(to).unwrap_or(-1)) == 1 }
}

/// Whether the clipboard holds something foobar2000 can paste as items.
pub fn pl_can_paste() -> bool {
    unsafe { mdp_host_pl_can_paste() == 1 }
}

/// Pastes the clipboard's items after the focused item, one undo step (D-085).
pub fn pl_paste() -> Edited {
    edited(unsafe { mdp_host_pl_paste() })
}

/// The active playlist's undo, or redo; true when a step was restored.
pub fn pl_undo(redo: bool) -> bool {
    unsafe { mdp_host_pl_undo(i32::from(redo)) == 1 }
}

/// The playback queue's entries in the active playlist: (item, place in the queue, 0 next), in
/// queue order (D-085). The count is asked first, then that many read.
pub fn pl_queue() -> Vec<(usize, usize)> {
    let n = unsafe { mdp_host_pl_queue(std::ptr::null_mut(), std::ptr::null_mut(), 0) };
    let Ok(n) = usize::try_from(n) else {
        return Vec::new();
    };
    if n == 0 {
        return Vec::new();
    }
    let mut items: Vec<i32> = Vec::new();
    let mut places: Vec<i32> = Vec::new();
    // The count is outside data: a wild one is refused rather than allowed to abort the process.
    if items.try_reserve_exact(n).is_err() || places.try_reserve_exact(n).is_err() {
        return Vec::new();
    }
    items.resize(n, -1);
    places.resize(n, -1);
    let cap = i32::try_from(n).unwrap_or(i32::MAX);
    let got = unsafe { mdp_host_pl_queue(items.as_mut_ptr(), places.as_mut_ptr(), cap) };
    let got = usize::try_from(got).unwrap_or(0).min(n);
    items
        .into_iter()
        .zip(places)
        .take(got)
        .filter_map(|(i, p)| Some((usize::try_from(i).ok()?, usize::try_from(p).ok()?)))
        .collect()
}

/// Hands foobar2000 dropped files or folders to add to the active playlist before item `to`; it
/// reads them in the background and inserts them when done (D-036). A path with a NUL in it cannot
/// be passed and is left out. True when the add was started.
pub fn pl_add_paths(paths: &[String], to: usize) -> bool {
    let mut buf = Vec::new();
    let mut count = 0i32;
    for p in paths.iter().filter(|p| !p.is_empty() && !p.contains('\0')) {
        buf.extend_from_slice(p.as_bytes());
        buf.push(0);
        count = count.saturating_add(1);
    }
    let to = i32::try_from(to).unwrap_or(i32::MAX);
    count > 0 && unsafe { mdp_host_pl_add_paths(buf.as_ptr().cast(), count, to) } == 1
}

/// One of foobar2000's playlists as the tabs and the manager show it (D-037).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PlaylistInfo {
    pub name: String,
    pub items: usize,
    /// `PLS_NO_*` bits.
    pub locks: u32,
}

/// Every playlist, in foobar2000's order, with the active one and the one playback takes items
/// from. A playlist whose name cannot be read is listed with an empty name, so the indices stay
/// foobar2000's.
pub fn pls_read() -> (Vec<PlaylistInfo>, Option<usize>, Option<usize>) {
    let n = unsafe { mdp_host_pls_count() }.max(0);
    let list = (0..n)
        .map(|i| PlaylistInfo {
            name: read(|b, cap| unsafe { mdp_host_pls_name(i, b, cap) }).unwrap_or_default(),
            items: usize::try_from(unsafe { mdp_host_pls_items(i) }).unwrap_or(0),
            locks: unsafe { mdp_host_pls_locks(i) },
        })
        .collect::<Vec<_>>();
    let index = |v: i32| usize::try_from(v).ok().filter(|&i| i < list.len());
    let active = index(unsafe { mdp_host_pls_active() });
    let playing = index(unsafe { mdp_host_pls_playing() });
    (list, active, playing)
}
/// Makes playlist `i` the active one.
pub fn pls_activate(i: usize) {
    if let Ok(i) = i32::try_from(i) {
        unsafe { mdp_host_pls_activate(i) }
    }
}
/// Makes a new playlist before playlist `at` (past the end: at the end) and makes it active; its
/// index.
pub fn pls_create(at: usize) -> Option<usize> {
    let at = i32::try_from(at).unwrap_or(-1);
    usize::try_from(unsafe { mdp_host_pls_create(at) }).ok()
}
/// Renames playlist `i`; true when it was renamed.
pub fn pls_rename(i: usize, name: &str) -> bool {
    let s = c(name);
    i32::try_from(i).is_ok_and(|i| unsafe { mdp_host_pls_rename(i, s.as_ptr()) } == 1)
}
/// Removes playlist `i` as the user asked for it (the only one stays); true when removed.
pub fn pls_remove(i: usize) -> bool {
    i32::try_from(i).is_ok_and(|i| unsafe { mdp_host_pls_remove(i) } == 1)
}
/// Moves playlist `from` to before playlist `to` (the count: the end); true when the order changed.
pub fn pls_move(from: usize, to: usize) -> bool {
    match (i32::try_from(from), i32::try_from(to)) {
        (Ok(f), Ok(t)) => (unsafe { mdp_host_pls_move(f, t) }) == 1,
        _ => false,
    }
}
/// Adds copies of the active playlist's selection to the end of playlist `target`; true when added.
pub fn pls_send(target: usize) -> bool {
    i32::try_from(target).is_ok_and(|t| unsafe { mdp_host_pls_send(t) } == 1)
}

/// What the playlists' menu shows beyond mdplay's own rows (D-080), read when it opens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlsMenuData {
    /// "<name> contents": foobar2000's menu for the playlist's items, kept by the shim under its
    /// generation; `None` for no playlist, an empty one, or a build that failed.
    pub contents: Option<(u32, Vec<CtxRow>)>,
    /// The name of the lock on the playlist, if one is on it.
    pub lock: Option<String>,
    /// The removed playlists foobar2000 keeps to restore: id and name.
    pub recycled: Vec<(u32, String)>,
}

/// `pls_menu_read` for the playlist a menu was asked for, `(index, name)` when it was clicked:
/// `None`, with nothing built, when foobar2000's playlist at that index is no longer of that
/// name (one was made, removed or moved before the menu could open, D-080).
pub fn pls_menu_read_for(target: Option<(usize, &str)>) -> Option<PlsMenuData> {
    if let Some((i, name)) = target {
        let i32_i = i32::try_from(i).ok()?;
        let now = read(|b, cap| unsafe { mdp_host_pls_name(i32_i, b, cap) })?;
        if now != name {
            return None;
        }
    }
    Some(pls_menu_read(target.map(|(i, _)| i)))
}

/// Reads what the playlists' menu for playlist `target` (none: the empty part) shows. Builds the
/// contents menu, which runs other components' code: never with the app borrowed.
pub fn pls_menu_read(target: Option<usize>) -> PlsMenuData {
    let target = target.and_then(|i| i32::try_from(i).ok());
    let contents = target.and_then(|i| {
        let mut generation: u32 = 0;
        let n = unsafe { mdp_host_pls_ctx_build(i, CTX_REDUCED, &mut generation) };
        read_kept(n, generation).filter(|(g, rows)| *g != 0 && !rows.is_empty())
    });
    let lock = target.and_then(|i| read(|b, cap| unsafe { mdp_host_pls_lock_name(i, b, cap) }));
    let n = usize::try_from(unsafe { mdp_host_pls_recycled_count() })
        .unwrap_or(0)
        .min(PLS_RECYCLED_MAX);
    let mut recycled = Vec::with_capacity(n);
    for i in 0..n as i32 {
        let mut id: u32 = 0;
        match read(|b, cap| unsafe { mdp_host_pls_recycled(i, &mut id, b, cap) }) {
            Some(name) => recycled.push((id, name)),
            None => break,
        }
    }
    PlsMenuData {
        contents,
        lock,
        recycled,
    }
}
/// Asks the lock on playlist `i` to show its own interface; true when it did.
pub fn pls_lock_show(i: usize) -> bool {
    i32::try_from(i).is_ok_and(|i| unsafe { mdp_host_pls_lock_show(i) } == 1)
}
/// Restores the removed playlist with foobar2000's id `id`; true when one was restored.
pub fn pls_restore(id: u32) -> bool {
    unsafe { mdp_host_pls_restore(id) == 1 }
}
/// Forgets every removed playlist.
pub fn pls_recycled_clear() {
    unsafe { mdp_host_pls_recycled_clear() }
}
/// Saves playlist `i` to a file through foobar2000's dialog; true when the command ran.
pub fn pls_save(i: usize) -> bool {
    i32::try_from(i).is_ok_and(|i| unsafe { mdp_host_pls_save(i) } == 1)
}
/// foobar2000's Save all playlists...; true when the command ran.
pub fn pls_save_all() -> bool {
    unsafe { mdp_host_pls_save_all() == 1 }
}
/// foobar2000's Load playlist...; true when the command ran.
pub fn pls_load() -> bool {
    unsafe { mdp_host_pls_load() == 1 }
}

/// The selection a right-click makes in the active playlist: `count` items from `first`, or
/// nothing for `count` 0 (D-020, as Default UI's list does). Values over `i32::MAX` are not called.
pub fn pl_context_select(first: usize, count: usize) {
    if let (Ok(f), Ok(n)) = (i32::try_from(first), i32::try_from(count)) {
        unsafe { mdp_host_pl_context_select(f, n) }
    }
}

/// Builds foobar2000's menu for the active playlist's selection and reads its rows: the kept
/// menu's generation (never 0 while a menu is kept) and its rows, depth first. `None` when the
/// build or a row read failed, a kind is unknown, a command id or a depth is negative; the shim has
/// already released the kept menu then (the wrapper asks it to). `Some((0, vec![]))` is an empty
/// menu: nothing is kept.
pub fn ctx_build(full: bool) -> Option<(u32, Vec<CtxRow>)> {
    let view = if full { CTX_FULL } else { CTX_REDUCED };
    let mut generation: u32 = 0;
    let n = unsafe { mdp_host_ctx_build(view, &mut generation) };
    read_kept(n, generation)
}

/// foobar2000's top-level main menus' titles (File, Edit, ...), at most `MM_MAX`; a title the shim
/// refuses ends the list there.
pub fn mm_titles() -> Vec<String> {
    let n = usize::try_from(unsafe { mdp_host_mm_count() })
        .unwrap_or(0)
        .min(MM_MAX);
    let mut titles = Vec::with_capacity(n);
    for i in 0..n as i32 {
        match read(|b, c| unsafe { mdp_host_mm_title(i, b, c) }) {
            Some(t) => titles.push(t),
            None => break,
        }
    }
    titles
}

/// Builds main menu `menu` (Shift's full one when `full`) and reads its rows, as `ctx_build` does
/// for the playlist's: the same kept slot, generation and row rules.
pub fn mm_build(menu: usize, full: bool) -> Option<(u32, Vec<CtxRow>)> {
    let menu = i32::try_from(menu).ok()?;
    let view = if full { CTX_FULL } else { CTX_REDUCED };
    let mut generation: u32 = 0;
    let n = unsafe { mdp_host_mm_build(menu, view, &mut generation) };
    read_kept(n, generation)
}

/// Builds every main menu at once for the command palette (D-038): each top-level menu a popup at
/// depth 0 named by its title, its rows under it, in the one kept slot and generation.
pub fn mm_build_all(full: bool) -> Option<(u32, Vec<CtxRow>)> {
    let view = if full { CTX_FULL } else { CTX_REDUCED };
    let mut generation: u32 = 0;
    let n = unsafe { mdp_host_mm_build_all(view, &mut generation) };
    read_kept(n, generation)
}

/// The rows of the menu the shim just built, `n` of them under `generation` (or the build's
/// failure, `n` < 0).
fn read_kept(n: i32, generation: u32) -> Option<(u32, Vec<CtxRow>)> {
    let count = usize::try_from(n).ok()?;
    if count == 0 {
        return Some((0, Vec::new()));
    }
    // The shim never says more than the cap; a wild one is cut there rather than trusted.
    let count = count.min(CTX_ROWS_MAX);
    let mut rows: Vec<CtxRow> = Vec::new();
    if rows.try_reserve_exact(count).is_err() {
        ctx_close(generation);
        return None;
    }
    for i in 0..count {
        match read_ctx_row(i) {
            Some(row) => rows.push(row),
            None => {
                // The menu these rows came from is of no use without them.
                ctx_close(generation);
                return None;
            }
        }
    }
    Some((generation, rows))
}

/// Row `i` of the kept menu, or None when the shim refused it or its numbers make no sense.
fn read_ctx_row(i: usize) -> Option<CtxRow> {
    let index = i32::try_from(i).ok()?;
    let (mut kind, mut depth, mut flags, mut id) = (0i32, 0i32, 0u32, 0i32);
    let mut buf = vec![0u8; CTX_LABEL_MAX];
    let n = unsafe {
        mdp_host_ctx_row(
            index,
            &mut kind,
            &mut depth,
            &mut flags,
            &mut id,
            buf.as_mut_ptr().cast(),
            CTX_LABEL_MAX as i32,
        )
    };
    let n = usize::try_from(n).ok()?;
    let label = String::from_utf8_lossy(buf.get(..n)?).into_owned();
    let kind = match kind {
        CTX_COMMAND => CtxKind::Command(u32::try_from(id).ok()?),
        CTX_POPUP => CtxKind::Popup,
        CTX_SEPARATOR => CtxKind::Separator,
        _ => return None,
    };
    Some(CtxRow {
        kind,
        depth: usize::try_from(depth).ok()?,
        enabled: flags & CTX_DISABLED == 0,
        checked: flags & CTX_CHECKED != 0,
        radio: flags & CTX_RADIO != 0,
        label,
    })
}

/// Runs command `id` of the menu of generation `generation`; the shim releases that menu. False when
/// nothing ran (a generation that is not the kept one, or an id that is no command of it).
pub fn ctx_run(generation: u32, id: u32) -> bool {
    i32::try_from(id).is_ok_and(|id| unsafe { mdp_host_ctx_run(generation, id) != 0 })
}

/// Releases the menu of generation `generation` when it is the one kept.
pub fn ctx_close(generation: u32) {
    unsafe { mdp_host_ctx_close(generation) }
}

/// Queues a fetch of item `item`'s front cover, fitted inside `size` x `size` device px; the job's
/// id, or 0 when the shim refused it. The newest job runs first (D-021).
pub fn art_request(item: usize, size: u32) -> Option<u32> {
    let item = i32::try_from(item).ok()?;
    let size = i32::try_from(size).ok()?;
    let id = unsafe { mdp_host_art_request(item, size) };
    u32::try_from(id).ok().filter(|id| *id != 0)
}

/// The track a pane's art is about (`mdp_art_track`): the one playing, or the active playlist's
/// focused item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArtTrack {
    Playing = 0,
    Focus = 1,
}

/// Queues a fetch of `which` track's front cover, fitted inside `size` x `size` device px, as
/// `art_request` does for an item; None when there is no such track or the shim refused it.
pub fn art_request_track(which: ArtTrack, size: u32) -> Option<u32> {
    let size = i32::try_from(size).ok()?;
    let id = unsafe { mdp_host_art_request_track(which as i32, size) };
    u32::try_from(id).ok().filter(|id| *id != 0)
}

/// What `art_take` answers: a thumbnail, none at all, or that the id is not known any more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taken {
    /// A finished job's answer (1 or 0); 0 is "no art".
    Done(i32),
    /// The shim does not know the id (-1): dropped, cancelled or already taken.
    Unknown,
    /// The source or delivery failed. Retry on a change of view.
    Failed,
    /// Not finished (-2).
    Running,
    /// The buffer was too small (-3); the result is kept.
    Small,
}

/// Reads job `id`'s result into `buf`, with its width and height. A job that is still running is
/// left alone; a buffer too small leaves the result with the shim.
pub fn art_take(id: u32, buf: &mut [u8]) -> (Taken, u32, u32) {
    let (mut w, mut h) = (0i32, 0i32);
    let code = i32::try_from(id)
        .ok()
        .map(|id| unsafe {
            mdp_host_art_take(id, buf.as_mut_ptr(), buf.len() as i32, &mut w, &mut h)
        })
        .unwrap_or(-1);
    let taken = match code {
        1 | 0 => Taken::Done(code),
        -2 => Taken::Running,
        -3 => Taken::Small,
        -4 => Taken::Failed,
        _ => Taken::Unknown,
    };
    (taken, w.max(0) as u32, h.max(0) as u32)
}

/// A worker lost its reply after the one-shot watchdog checked it.
pub fn art_has_abandoned() -> bool {
    unsafe { mdp_host_art_has_abandoned() != 0 }
}

/// Drops every waiting job and every untaken result. Called when the window goes.
pub fn art_cancel_all() {
    unsafe { mdp_host_art_cancel_all() }
}

/// A track's pictures by kind (`mdp_art_kind`, D-120), in the order a click on the Album art
/// pane cycles through them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ArtKind {
    #[default]
    Front = 0,
    Back = 1,
    Disc = 2,
    Artist = 3,
}

impl ArtKind {
    /// Every kind, in the cycle's order (`MDP_ART_KINDS` of them).
    pub const ALL: [ArtKind; 4] = [
        ArtKind::Front,
        ArtKind::Back,
        ArtKind::Disc,
        ArtKind::Artist,
    ];

    /// The kind numbered `n` (`mdp_art_kind`); None out of range.
    pub fn from_i32(n: i32) -> Option<ArtKind> {
        usize::try_from(n)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
    }

    /// The kind `step` places on in the cycle, wrapping.
    pub fn offset(self, step: i32) -> ArtKind {
        let n = Self::ALL.len() as i32;
        Self::ALL[(self as i32 + step).rem_euclid(n) as usize]
    }

    /// Its name in the look's text.
    pub fn name(self) -> &'static str {
        match self {
            ArtKind::Front => "front",
            ArtKind::Back => "back",
            ArtKind::Disc => "disc",
            ArtKind::Artist => "artist",
        }
    }
}

/// Queues a fetch of `which` track's picture of `kind`, as `art_request_track` does for the front
/// cover. `step` 0: that kind, else the front cover when the track has none of it; 1 or -1: the
/// first the track has from `kind` on, forwards or backwards, wrapping (a cycle). The kind found
/// comes with [`art_take_kind`].
pub fn art_request_track_kind(which: ArtTrack, size: u32, kind: ArtKind, step: i32) -> Option<u32> {
    let size = i32::try_from(size).ok()?;
    let id = unsafe { mdp_host_art_request_track_kind(which as i32, size, kind as i32, step) };
    u32::try_from(id).ok().filter(|id| *id != 0)
}

/// [`art_take`], and with a thumbnail the kind of picture it is.
pub fn art_take_kind(id: u32, buf: &mut [u8]) -> (Taken, u32, u32, Option<ArtKind>) {
    let (mut w, mut h, mut kind) = (0i32, 0i32, -1i32);
    let code = i32::try_from(id)
        .ok()
        .map(|id| unsafe {
            mdp_host_art_take_kind(
                id,
                buf.as_mut_ptr(),
                buf.len() as i32,
                &mut w,
                &mut h,
                &mut kind,
            )
        })
        .unwrap_or(-1);
    let taken = match code {
        1 | 0 => Taken::Done(code),
        -2 => Taken::Running,
        -3 => Taken::Small,
        -4 => Taken::Failed,
        _ => Taken::Unknown,
    };
    let kind = (code == 1).then(|| ArtKind::from_i32(kind)).flatten();
    (taken, w.max(0) as u32, h.max(0) as u32, kind)
}

/// Opens foobar2000's own picture viewer for `which` track's picture of `kind` (D-120); false
/// when the shim did not (no such track, a path not on this machine, no viewer).
pub fn art_view_track(which: ArtTrack, kind: ArtKind) -> bool {
    unsafe { mdp_host_art_view_track(which as i32, kind as i32) != 0 }
}

/// Opens foobar2000's own picture viewer for item `item` of the active playlist (D-120).
pub fn art_view_item(item: usize, kind: ArtKind) -> bool {
    i32::try_from(item).is_ok_and(|i| unsafe { mdp_host_art_view_item(i, kind as i32) != 0 })
}
pub fn cmd(cmd: i32) {
    unsafe { mdp_host_cmd(cmd) }
}
/// An owned foobar2000 icon. Its handle can move to the tray maker thread.
pub struct MainIcon(NonZeroIsize);

impl MainIcon {
    pub fn handle(&self) -> HICON {
        self.0.get() as HICON
    }
}

impl Drop for MainIcon {
    fn drop(&mut self) {
        // SAFETY: load_main_icon transfers ownership. The toolkit copies the handle.
        unsafe { DestroyIcon(self.handle()) };
    }
}

/// foobar2000's main icon at `size` px square, loaded on the main thread.
pub fn main_icon(size: u32) -> Option<MainIcon> {
    let handle = unsafe { mdp_host_main_icon(size.clamp(1, 256) as i32) };
    NonZeroIsize::new(handle as isize).map(MainIcon)
}
pub fn key(vk: u32) -> bool {
    unsafe { mdp_host_key(vk) != 0 }
}
pub fn cfg_get() -> String {
    read(|b, cap| unsafe { mdp_host_cfg_get(b, cap) }).unwrap_or_default()
}
pub fn cfg_set(value: &str) {
    let s = c(value);
    unsafe { mdp_host_cfg_set(s.as_ptr()) }
}
/// foobar2000's own "cursor follows playback" preference (D-050): whether the playlist keeps the
/// playing row in sight as tracks change. Off unless the user turned it on.
pub fn cursor_follows() -> bool {
    unsafe { mdp_host_cfg_cursor_follows() != 0 }
}
/// The layout text foobar2000 has stored, empty when there is none. Read up to the parser's own
/// limit, so a tree that was written here reads back whole.
pub fn layout_get() -> String {
    read_cap(crate::layout::MAX_TEXT + 1, |b, cap| unsafe {
        mdp_host_layout_get(b, cap)
    })
    .unwrap_or_default()
}
pub fn layout_set(value: &str) {
    let s = c(value);
    unsafe { mdp_host_layout_set(s.as_ptr()) }
}
/// The look's text foobar2000 has stored (D-024), empty when there is none; read up to the
/// parser's own limit.
pub fn look_get() -> String {
    let read = |b, cap| unsafe { mdp_host_look_get(b, cap) };
    let text = read_cap(4097, read);
    if text.as_ref().is_none_or(|s| s.len() >= 4096) {
        read_cap(crate::look::MAX_STORED_TEXT + 1, read).unwrap_or_default()
    } else {
        text.unwrap_or_default()
    }
}
pub fn look_set(value: &str) {
    let s = c(value);
    unsafe { mdp_host_look_set(s.as_ptr()) }
}
/// The playlist view's own choices as foobar2000 has stored them (D-059), empty when none; read up
/// to one byte past the parser's own limit, so a longer stored text arrives longer than it and is
/// refused whole rather than read cut.
pub fn view_get() -> String {
    let read = |b, cap| unsafe { mdp_host_view_get(b, cap) };
    let text = read_cap(8194, read).unwrap_or_default();
    if text.len() > 8192 {
        read_cap(crate::playlist::view::MAX_TEXT + 2, read).unwrap_or_default()
    } else {
        text
    }
}
pub fn view_set(value: &str) {
    let s = c(value);
    unsafe { mdp_host_view_set(s.as_ptr()) }
}
/// The column model's stored text (D-180), empty when none; read one byte past the parser's
/// limit, so a longer stored text is refused whole.
pub fn columns_get() -> String {
    read_cap(crate::playlist::columns::MAX_TEXT + 2, |b, cap| unsafe {
        mdp_host_columns_get(b, cap)
    })
    .unwrap_or_default()
}
pub fn columns_set(value: &str) {
    let s = c(value);
    unsafe { mdp_host_columns_set(s.as_ptr()) }
}
/// What F2 found to edit (D-182): the value of the field over the items taken ("; " between a
/// field's values; empty when they differ), whether those items' values differ, and how many
/// items can be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldRead {
    pub value: String,
    pub multiple: bool,
    pub count: usize,
}
/// The longest field value F2 reads, in bytes.
pub const FIELD_MAX: usize = 64 * 1024;
pub const FIELD_NEEDS_PROPERTIES: i32 = -2;

/// Takes the selection when the focus is in it, else the focused item. A count of zero
/// means an empty or unwritable selection. Commit and cancel both release the snapshot.
pub fn pl_field_begin(field: &str) -> Result<FieldRead, i32> {
    let f = c(field);
    let mut multiple = 0i32;
    let mut count = -1i32;
    let value = read_cap(FIELD_MAX, |b, cap| unsafe {
        count = mdp_host_pl_field_begin(f.as_ptr(), b, cap, &mut multiple);
        // The answer is the count of items, not the text's length: the text is read to its NUL.
        if count < 0 {
            -1
        } else {
            let bytes = std::slice::from_raw_parts(b.cast::<u8>(), cap as usize);
            bytes.iter().position(|x| *x == 0).unwrap_or(0) as i32
        }
    })
    .ok_or(count)?;
    let count = usize::try_from(count).map_err(|_| count)?;
    Ok(FieldRead {
        value: if count == 0 { String::new() } else { value },
        multiple: multiple != 0,
        count,
    })
}
/// Writes `value` to the field taken over the items taken, through foobar2000's tag updater off
/// the main thread; how many files it was given (0 none, -1 a failure).
pub fn pl_field_commit(value: &str) -> i32 {
    let v = c(value);
    unsafe { mdp_host_pl_field_commit(v.as_ptr()) }
}
/// Lets go of the items taken.
pub fn pl_field_end() {
    unsafe { mdp_host_pl_field_end() }
}
/// The longest path [`look_file_dialog`] takes, in bytes: Windows' longest, as UTF-8.
const MAX_PATH_TEXT: usize = 32767 * 3;
/// Asks for a look file to open, or (`save`) a path to save one to (D-042): the path, or None
/// when the dialog was cancelled or failed, or the path was longer than mdplay reads. Modal: it
/// runs a message loop, so it is called with no borrow of the app.
pub fn look_file_dialog(save: bool, folder: Option<&std::path::Path>) -> Option<String> {
    let folder = folder.map(|path| c(&path.to_string_lossy()));
    let mut full = false;
    let path = read_cap(MAX_PATH_TEXT + 1, |b, cap| {
        let initial = folder.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());
        let n = unsafe { mdp_host_look_file_dialog(i32::from(save), initial, b, cap) };
        full = n >= cap - 1;
        n
    })?;
    (!path.is_empty() && !full).then_some(path)
}
/// The host's profile in native filesystem syntax.
pub fn profile_path() -> Option<String> {
    let path = read_cap(MAX_PATH_TEXT + 1, |b, cap| unsafe {
        mdp_host_profile_path(b, cap)
    })?;
    (!path.is_empty() && path.len() < MAX_PATH_TEXT).then_some(path)
}
/// The saved layouts' text foobar2000 has stored (D-070), empty when there is none; read up to
/// the parser's own limit.
pub fn layout_presets_get() -> String {
    read_cap(crate::layout::presets::MAX_TEXT + 1, |b, cap| unsafe {
        mdp_host_layout_presets_get(b, cap)
    })
    .unwrap_or_default()
}
pub fn layout_presets_set(value: &str) {
    let s = c(value);
    unsafe { mdp_host_layout_presets_set(s.as_ptr()) }
}
/// Asks for a layout file to import, or (`save`) a path to export one to (D-070), in Windows'
/// common item dialog: `Ok(Some(path))`, `Ok(None)` when the dialog was cancelled, `Err(())` when
/// it failed (the shim's -1) or the path was longer than mdplay reads. Modal: it runs a message
/// loop, so it is called with no borrow of the app.
pub fn layout_file_dialog(save: bool) -> Result<Option<String>, ()> {
    let mut full = false;
    let path = read_cap(MAX_PATH_TEXT + 1, |b, cap| {
        let n = unsafe { mdp_host_layout_file_dialog(i32::from(save), b, cap) };
        full = n >= cap - 1;
        n
    })
    .ok_or(())?;
    if full {
        return Err(());
    }
    Ok((!path.is_empty()).then_some(path))
}
pub fn watch_playlists() {
    #[cfg(not(test))]
    unsafe {
        mdp_host_watch_playlists()
    };
}

pub fn log(text: &str) {
    let s = c(text);
    unsafe { mdp_host_log(s.as_ptr()) }
}

/// A line in the shim's timing log (MDPLAY_LOG_TIMING, with MDPLAY_LOG_FILE); nothing when it is
/// off. Whether it is on is [`timing_on`].
pub fn timing(text: &str) {
    let s = c(text);
    unsafe { mdp_host_timing(s.as_ptr()) }
}

/// Whether the timing log is on (MDPLAY_LOG_TIMING set and not empty), read once.
pub fn timing_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("MDPLAY_LOG_TIMING").is_some_and(|v| !v.is_empty()))
}

/// The shim replaced by plain state, so the UI can be tested with no foobar2000 and no window. The
/// functions have the shim's names and signatures, so a change to the C ABI that is not mirrored
/// in the wrappers above fails to compile under test. State is per test thread.
#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A menu row as the fake shim keeps it: kind, depth, flags, command id, label.
    pub type FakeRow = (i32, i32, u32, i32, String);

    #[derive(Default)]
    pub struct Host {
        pub extensions: i32,
        pub popularity: Vec<(i32, Vec<u8>)>,
        pub lists: Vec<i32>,
        /// Bits as `mdp_host_pb_state`: 1 playing, 2 paused, 4 seekable.
        pub state: i32,
        pub position: f64,
        pub length: f64,
        pub volume: f32,
        pub orders: Vec<String>,
        pub order: i32,
        /// What the status formatter answers for today's script.
        pub status_text: String,
        pub status_formats: HashMap<String, Option<String>>,
        pub status_format_reads: usize,
        pub status_lengths: Option<Vec<f64>>,
        pub status_pending: bool,
        pub status_reads: usize,
        pub status_flags: u32,
        pub title_text: String,
        /// The active playlist: one already-formatted title per item, and its selection, focus and
        /// playing item. A `pl_*` call records itself in `calls`.
        pub pl: Vec<String>,
        pub pl_selected: Vec<bool>,
        pub pl_focus: i32,
        pub pl_playing: i32,
        /// Makes `pl_selection` answer -1, as the shim does when the read throws.
        pub pl_sel_fails: bool,
        /// Per column script, one text per item; a script not in it answers the item's `pl` entry.
        pub pl_cols: HashMap<String, Vec<String>>,
        /// One group key per item; `None` makes `pl_groups` answer -1 (no groups, drawn flat).
        pub pl_keys: Option<Vec<String>>,
        /// Per group script, one key per item, over `pl_keys` (a grouping preset's own, D-059).
        pub pl_group_keys: HashMap<String, Vec<String>>,
        /// What `pl_sort` answers when it does not sort: `Some(-1)` a locked playlist and so on;
        /// `None` sorts the items by the script's column (`pl_cols`, else `pl`), stably, and
        /// answers 1.
        pub pl_sort_answer: Option<i32>,
        /// The playlist view's stored text (D-059).
        pub view: String,
        /// The column model's stored text (D-180).
        pub columns: String,
        /// Per field, one value per item ("; " between values), for F2 (D-182); an item past the
        /// end has none. Items in `fields_stream` are streams, never taken.
        pub fields: HashMap<String, Vec<String>>,
        pub fields_stream: Vec<usize>,
        pub fields_read_only: Vec<usize>,
        /// The shim refuses the draft because the field requires Properties.
        pub field_needs_properties: bool,
        /// The field and items F2 took, while taken.
        pub field_taken: Option<(String, Vec<usize>)>,
        /// Makes `pl_groups` answer -2: the groups are being built.
        pub pl_groups_pending: bool,
        /// Answered by `pl_groups` verbatim, to feed the view maps that make no sense.
        pub pl_groups_raw: Option<Vec<i32>>,
        /// The script `pl_groups` was last asked with.
        pub pl_group_script: String,
        /// The playlist menu `ctx_build` builds: kind, depth, flags, command id, label.
        pub ctx_rows: Vec<FakeRow>,
        /// The rows of the menu kept in the shim's one slot, whichever build filled it (the
        /// playlist's, a main menu, the palette, a playlist's contents): what `ctx_row` reads and
        /// `ctx_run` runs. The builds' sources (`ctx_rows`, `mm_menus`, `pls_ctx`) are left as set.
        pub ctx_slot: Vec<FakeRow>,
        /// Makes `ctx_build` answer -1 and keep nothing.
        pub ctx_build_fails: bool,
        /// Makes `ctx_row` answer -1 for that row.
        pub ctx_row_fails: Option<usize>,
        /// The generation counter: every build takes the next one, skipping 0.
        pub ctx_gen: u32,
        /// The kept menu's generation, if one is kept.
        pub ctx_kept: Option<u32>,
        /// The main menus' titles, and each one's rows as `ctx_rows` holds them; `mm_build` keeps
        /// the menu asked for in `ctx_slot`, as the shim keeps either kind in the one slot.
        pub mm_titles: Vec<String>,
        pub mm_menus: Vec<Vec<FakeRow>>,
        /// The picture bytes each playlist item answers with (an album's first item carries its
        /// cover); an item not in it has no art. Decoded through `art::decode`, the worker's code.
        pub art: std::collections::HashMap<usize, Vec<u8>>,
        /// Makes `art_request` keep its jobs pending, so `art_take` answers -2.
        pub art_pending: bool,
        /// Makes `art_request` answer a job that `art_take` reports unknown (-1).
        pub art_drop: bool,
        pub art_fail: bool,
        /// Every `art_request` made: (item, size, id).
        pub art_calls: Vec<(i32, i32, i32)>,
        /// The playing track's picture bytes for `art_request_track` (the item playing in the
        /// active playlist answers from `art` when this is None).
        pub np_art: Option<Vec<u8>>,
        pub originals: Vec<i32>,
        pub original_caps: Vec<i32>,
        pub original_errors: Vec<i32>,
        pub playing_path: String,
        /// Every `art_request_track` made: (which, size, id).
        pub track_art_calls: Vec<(i32, i32, i32)>,
        /// The pictures of other kinds than the front (D-120), by kind: the playing track's,
        /// and each playlist item's. The front is `np_art` and `art` as before.
        pub np_art_kinds: HashMap<i32, Vec<u8>>,
        pub art_kinds: HashMap<(usize, i32), Vec<u8>>,
        /// Every `art_request_track_kind` made: (which, size, kind, step, id).
        pub kind_art_calls: Vec<(i32, i32, i32, i32, i32)>,
        /// The kind each `art_request_track_kind` job found, by id.
        pub art_found: HashMap<u32, i32>,
        /// Track jobs made under `art_pending`: running until it goes off.
        pub track_pending: Vec<u32>,
        /// What `format_playing` answers for a script, before the title text.
        pub np_texts: HashMap<String, String>,
        /// Every script `format_playing` was asked for, in order.
        pub formats: Vec<String>,
        /// The scripts formatted in their own slots (`format_own`), with the slot.
        pub own_formats: Vec<(i32, String)>,
        /// The next art job's id.
        pub art_next: u32,
        /// The jobs the fake holds: what each will answer when it is asked for.
        pub art_results: std::collections::HashMap<u32, FakeArt>,
        /// Keys the shortcut manager "handles".
        pub handled_keys: Vec<u32>,
        pub placement: String,
        /// foobar2000's "cursor follows playback" preference (D-050): off unless a test says so.
        pub cursor_follows: bool,
        /// The layout text foobar2000 has stored.
        pub layout: String,
        /// The look's text foobar2000 has stored.
        pub look: String,
        /// The path the look file dialog answers with; empty: cancelled.
        pub look_file: String,
        pub profile_path: String,
        pub offsets: String,
        pub token: String,
        pub token_reads: usize,
        pub jobs: usize,
        pub agents: Vec<String>,
        /// The saved layouts' text foobar2000 has stored (D-070).
        pub layout_presets: String,
        /// The path the layout file dialog answers with; empty: cancelled.
        pub layout_file: String,
        /// The layout file dialog fails (the shim's -1).
        pub layout_file_fails: bool,
        /// foobar2000's playlists (D-037), with the active one and the playing one (-1 for none).
        /// The active playlist's items are `pl` all the same: the fake does not swap them.
        pub pls: Vec<PlaylistInfo>,
        pub pls_active: i32,
        pub pls_playing: i32,
        /// Each playlist's contents menu (D-080), as `ctx_rows` holds a menu; a playlist with no
        /// entry, or no items, has none. `pls_ctx_build` keeps it in `ctx_slot`.
        pub pls_ctx: HashMap<usize, Vec<FakeRow>>,
        /// The locks' names, by playlist.
        pub pls_lock_names: HashMap<usize, String>,
        /// The removed playlists foobar2000 keeps: id and the playlist as it was.
        pub pls_recycled: Vec<(u32, PlaylistInfo)>,
        /// The UI elements foobar2000 offers (D-039): GUID text, name, group.
        pub dui: Vec<(String, String, String)>,
        /// GUIDs whose element fails when made (-1).
        pub dui_fails: Vec<String>,
        /// The hosted instances the fake holds: handle and GUID.
        pub dui_live: Vec<(u32, String)>,
        pub on_dui_theme: Option<fn()>,
        pub fail_dui_theme_once: bool,
        pub fail_dui_edit_once: bool,
        /// Whether a picture can lie over the elements (D-267), the one there, and how often it was
        /// given or taken away.
        pub dui_shade_works: bool,
        /// The elements' windows do not take an alpha (D-269).
        pub dui_alpha_refused: bool,
        pub dui_shade: Option<(super::PxRect, Vec<u32>)>,
        pub dui_shades: usize,
        /// The elements' saved settings: GUID, instance, bytes (D-102).
        pub dui_configs: Vec<(String, u32, Vec<u8>)>,
        /// What each live instance holds now, as the shim's elements do (D-106): handle,
        /// instance, settings. Made from imported bytes, else the saved ones, else empty (its
        /// default); saved into `dui_configs` when it is destroyed or its settings are read.
        pub dui_held: Vec<(u32, u32, Vec<u8>)>,
        /// Settings an element throws on when made with them: it is made from the next ones.
        pub dui_rejects: Vec<Vec<u8>>,
        /// The audio the visualizer reads (D-144): played round and round, `per_read` frames a
        /// read; None while there is nothing.
        pub vis: Option<FakeVis>,
        /// Everything the UI asked of the host, as readable strings.
        pub calls: Vec<String>,
        /// The active playlist is locked against removing and adding items (D-085).
        pub pl_locked: bool,
        /// What the fake clipboard holds: the copied items' titles (D-085). Never the system's.
        pub clip: Vec<String>,
        /// The playback queue's entries in the active playlist: (item, place) (D-085).
        pub queue: Vec<(i32, i32)>,
        /// Run (outside the fake's own borrow) whenever the clipboard is asked about: a test's
        /// probe of where the read happens.
        pub on_can_paste: Option<fn()>,
        /// The effects a drag out offers (D-200); 0 is read as copy and move.
        pub drag_effects: u32,
        /// A drag out has begun and not ended: captured row indices and titles.
        pub dragged: Option<Vec<(usize, String)>>,
        pub native_drop: bool,
    }

    impl Host {
        /// The shim's removal: 0 nothing selected (or a crop of everything), -1 locked, else the
        /// selected items (or the others) go and the focus stays at its index, held in the list.
        fn pl_remove(&mut self, crop: bool) -> i32 {
            let n = self.pl.len();
            self.pl_selected.resize(n, false);
            let picked = self.pl_selected.iter().filter(|s| **s).count();
            if picked == 0 || (crop && picked >= n) {
                return 0;
            }
            if self.pl_locked {
                return -1;
            }
            let keep: Vec<bool> = self.pl_selected.iter().map(|s| *s == crop).collect();
            self.pl_keep(&keep);
            1
        }

        fn pl_keep(&mut self, keep: &[bool]) {
            fn filter<T: Clone>(v: &mut Vec<T>, keep: &[bool]) {
                if v.len() == keep.len() {
                    *v = v
                        .iter()
                        .zip(keep)
                        .filter(|(_, k)| **k)
                        .map(|(x, _)| x.clone())
                        .collect();
                }
            }
            filter(&mut self.pl, keep);
            filter(&mut self.pl_selected, keep);
            for col in self.pl_cols.values_mut() {
                filter(col, keep);
            }
            if let Some(keys) = self.pl_keys.as_mut() {
                filter(keys, keep);
            }
            let left = self.pl.len() as i32;
            if self.pl_focus >= left {
                self.pl_focus = left - 1;
            }
        }
    }

    /// The fake's visualizer audio: interleaved samples read in turn, a loop.
    #[derive(Clone, Debug, Default)]
    pub struct FakeVis {
        pub samples: Vec<f32>,
        pub rate: u32,
        pub channels: usize,
        pub per_read: usize,
        pub at: usize,
        pub track: u32,
        pub epoch: u32,
        /// Said with the next read, then cleared.
        pub gap: bool,
        /// The tap is first in the chain: a read before the DSP chain is the tap's.
        pub tap_live: bool,
        pub tap_first: bool,
        pub tap_late: bool,
        /// A first read gives a fifth of a second, as the shim.s does after a start.
        pub started: bool,
    }

    impl FakeVis {
        /// A stereo sine at `db` dBFS of `hz`, a 60th of a second a read (one second, looped).
        pub fn tone(hz: f64, db: f64) -> FakeVis {
            let rate = 48_000;
            let n = rate as usize;
            let a = 10f64.powf(db / 20.0);
            let samples = (0..n)
                .flat_map(|j| {
                    let v = (a * (2.0 * std::f64::consts::PI * hz * j as f64 / rate as f64).sin())
                        as f32;
                    [v, v]
                })
                .collect();
            FakeVis::of(samples, rate, 2)
        }

        /// White noise, its left channel peaking at `l`, its right at `r`: every bar up.
        pub fn noise(l: f32, r: f32) -> FakeVis {
            let mut s = 0x2545_f491_u32;
            let mut next = || {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                s as f32 / u32::MAX as f32 * 2.0 - 1.0
            };
            let samples = (0..48_000).flat_map(|_| [next() * l, next() * r]).collect();
            FakeVis::of(samples, 48_000, 2)
        }

        /// Silence, stereo.
        pub fn silence() -> FakeVis {
            FakeVis::of(vec![0.0; 9600], 48_000, 2)
        }

        pub fn of(samples: Vec<f32>, rate: u32, channels: usize) -> FakeVis {
            FakeVis {
                samples,
                rate,
                channels,
                per_read: rate as usize / 60,
                at: 0,
                track: 1,
                epoch: 1,
                gap: false,
                tap_live: false,
                tap_first: false,
                tap_late: false,
                started: false,
            }
        }
    }

    /// A stopped player with three playback orders and an empty active playlist.
    fn fresh() -> Host {
        Host {
            volume: -20.0,
            orders: vec!["Default".into(), "Repeat".into(), "Random".into()],
            pl_focus: -1,
            pl_playing: -1,
            pls_active: -1,
            pls_playing: -1,
            // Art job ids start at 1, as the shim's do: 0 is never a job.
            art_next: 1,
            ..Host::default()
        }
    }

    thread_local! {
        static HOST: RefCell<Host> = RefCell::new(fresh());
    }

    /// Runs `f` on this thread's fake host.
    pub fn with<R>(f: impl FnOnce(&mut Host) -> R) -> R {
        HOST.with(|h| f(&mut h.borrow_mut()))
    }

    /// Back to a stopped player with three playback orders.
    pub fn reset() {
        with(|h| *h = fresh());
    }

    /// A playing (or paused) seekable track of `length` seconds at `position`.
    pub fn play(position: f64, length: f64, paused: bool) {
        with(|h| {
            h.state = 1 | 4 | if paused { 2 } else { 0 };
            h.position = position;
            h.length = length;
            h.status_text = "FLAC | 900 kbps | 44100 Hz | stereo | 1:00 / 3:00".into();
            h.title_text = "Artist - Song".into();
        });
    }

    fn put(text: &str, buf: *mut c_char, cap: i32) -> i32 {
        let b = text.as_bytes();
        if b.len() + 1 > cap as usize {
            return -1;
        }
        // SAFETY: the caller passes a writable buffer of `cap` bytes.
        unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), buf.cast::<u8>(), b.len()) };
        b.len() as i32
    }

    pub unsafe fn mdp_host_pb_command(cmd: i32) {
        with(|h| h.calls.push(format!("pb {cmd}")));
    }
    pub unsafe fn mdp_host_pb_state() -> i32 {
        with(|h| h.state)
    }
    pub unsafe fn mdp_host_playing_path(buf: *mut c_char, cap: i32) -> i32 {
        with(|h| put(&h.playing_path, buf, cap))
    }
    pub unsafe fn mdp_host_original_request(kind: i32) -> i32 {
        with(|h| h.originals.push(kind));
        kind + 1
    }
    pub unsafe fn mdp_host_original_take(id: i32, data: *mut u8, cap: i32) -> i32 {
        with(|h| {
            h.original_caps.push(cap);
            if let Some(n) = h.original_errors.pop() {
                return n;
            }
            if h.art_pending {
                return -2;
            }
            let Some(b) = (if id == 1 {
                h.np_art.as_ref()
            } else {
                h.np_art_kinds.get(&(id - 1))
            }) else {
                return 0;
            };
            if data.is_null() && cap == 0 {
                return b.len() as i32;
            }
            if b.len() > cap as usize {
                return -4;
            }
            unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), data, b.len()) }
            b.len() as i32
        })
    }
    pub unsafe fn mdp_host_original_cancel(_: i32) {}
    pub unsafe fn mdp_host_offsets_get(buf: *mut c_char, cap: i32) -> i32 {
        with(|h| put(&h.offsets, buf, cap))
    }
    pub unsafe fn mdp_host_offsets_set(v: *const c_char) {
        with(|h| {
            h.offsets = unsafe { std::ffi::CStr::from_ptr(v) }
                .to_string_lossy()
                .into_owned()
        })
    }
    pub unsafe fn mdp_host_token_get(buf: *mut c_char, cap: i32) -> i32 {
        with(|h| {
            h.token_reads += 1;
            put(&h.token, buf, cap)
        })
    }
    pub unsafe fn mdp_host_token_set(v: *const c_char) -> i32 {
        with(|h| {
            h.token = unsafe { std::ffi::CStr::from_ptr(v) }
                .to_string_lossy()
                .into_owned()
        });
        1
    }
    pub unsafe fn mdp_host_start_work(job: *mut std::ffi::c_void) -> i32 {
        with(|h| h.jobs += 1);
        unsafe { super::mdp_ui_work(job) };
        1
    }
    pub unsafe extern "C" fn mdp_host_popularity(
        _: *const std::ffi::c_void,
        _: *const c_char,
        _: *const c_char,
        list: i32,
        _: *const u8,
        _: i32,
        data: *mut u8,
        cap: i32,
        status_rate: *mut i32,
    ) -> i32 {
        with(|h| {
            h.lists.push(list);
            let Some((status, body)) = h.popularity.pop() else {
                return -1;
            };
            if body.len() > cap as usize {
                return -1;
            }
            unsafe {
                *status_rate = status;
                std::ptr::copy_nonoverlapping(body.as_ptr(), data, body.len());
            }
            body.len() as i32
        })
    }
    pub unsafe fn mdp_host_http_cancel(_: *const std::ffi::c_void) {}
    pub unsafe fn mdp_host_tf_valid(script: *const c_char) -> i32 {
        let s = unsafe { std::ffi::CStr::from_ptr(script) }.to_string_lossy();
        i32::from(!s.is_empty() && !s.contains("$invalid("))
    }
    pub unsafe fn mdp_host_extensions() -> i32 {
        with(|h| h.extensions)
    }
    pub unsafe fn mdp_host_track_command(row: i32, command: i32) -> i32 {
        with(|h| {
            if h.extensions & (if command < 6 { 1 } else { 2 }) == 0 {
                return 0;
            }
            h.calls.push(format!("track command {row} {command}"));
            1
        })
    }
    pub unsafe fn mdp_host_http_get(
        token: *const std::ffi::c_void,
        url: *const c_char,
        agent: *const c_char,
        data: *mut u8,
        cap: i32,
        status_rate: *mut i32,
    ) -> i32 {
        use std::io::{Read, Write};
        if unsafe { super::mdp_ui_http_live(token) } == 0 {
            return -1;
        }
        let url = unsafe { std::ffi::CStr::from_ptr(url) }.to_string_lossy();
        let agent = unsafe { std::ffi::CStr::from_ptr(agent) }.to_string_lossy();
        with(|h| h.agents.push(agent.to_string()));
        let Some((port, path)) = url
            .strip_prefix("http://127.0.0.1:")
            .and_then(|s| s.split_once('/'))
        else {
            return -1;
        };
        let mut stream = std::net::TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(3)))
            .unwrap();
        write!(
            stream,
            "GET /{path} HTTP/1.1\r\nUser-Agent: {agent}\r\n\r\n"
        )
        .unwrap();
        let mut bytes = Vec::new();
        stream
            .take(cap as u64 + 4096)
            .read_to_end(&mut bytes)
            .unwrap();
        let Some(i) = bytes.windows(4).position(|s| s == b"\r\n\r\n") else {
            return -1;
        };
        if !status_rate.is_null() {
            let headers = String::from_utf8_lossy(&bytes[..i]);
            let mut m = [-1; 4];
            m[0] = headers
                .split_whitespace()
                .nth(1)
                .and_then(|v| v.parse().ok())
                .unwrap_or(-1);
            for line in headers.lines() {
                if let Some((key, value)) = line.split_once(':')
                    && let Some(k) = [
                        "x-ratelimit-remaining",
                        "x-ratelimit-reset-in",
                        "retry-after",
                    ]
                    .iter()
                    .position(|s| key.eq_ignore_ascii_case(s))
                {
                    m[k + 1] = value.trim().parse().unwrap_or(-1);
                }
            }
            unsafe {
                std::ptr::copy_nonoverlapping(m.as_ptr(), status_rate, 4);
            }
        }
        let body = &bytes[i + 4..];
        if body.len() > cap as usize {
            return -1;
        }
        unsafe { std::ptr::copy_nonoverlapping(body.as_ptr(), data, body.len()) }
        body.len() as i32
    }
    pub unsafe fn mdp_host_pb_position() -> f64 {
        with(|h| h.position)
    }
    pub unsafe fn mdp_host_pb_length() -> f64 {
        with(|h| h.length)
    }
    pub unsafe fn mdp_host_pb_seek(seconds: f64) {
        with(|h| h.calls.push(format!("seek {seconds}")));
    }
    pub unsafe fn mdp_host_volume_get() -> f32 {
        with(|h| h.volume)
    }
    pub unsafe fn mdp_host_volume_set(db: f32) {
        with(|h| {
            h.volume = db;
            h.calls.push(format!("volume {db}"));
        });
    }
    pub unsafe fn mdp_host_order_count() -> i32 {
        with(|h| h.orders.len() as i32)
    }
    pub unsafe fn mdp_host_order_name(index: i32, buf: *mut c_char, cap: i32) -> i32 {
        let name = with(|h| h.orders.get(index as usize).cloned());
        name.map_or(-1, |n| put(&n, buf, cap))
    }
    pub unsafe fn mdp_host_order_get() -> i32 {
        with(|h| h.order)
    }
    pub unsafe fn mdp_host_order_set(index: i32) {
        with(|h| {
            h.order = index;
            h.calls.push(format!("order {index}"));
        });
    }
    pub unsafe fn mdp_host_format_playing(
        script: *const c_char,
        buf: *mut c_char,
        cap: i32,
    ) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let script = unsafe { std::ffi::CStr::from_ptr(script) }
            .to_string_lossy()
            .into_owned();
        let (playing, text) = with(|h| {
            h.formats.push(script.clone());
            let t = if script == crate::ui::STATUS_PLAYING {
                h.status_text.clone()
            } else if let Some(t) = h.np_texts.get(&script) {
                t.clone()
            } else {
                h.title_text.clone()
            };
            (h.state & 1 != 0, t)
        });
        if playing { put(&text, buf, cap) } else { -1 }
    }
    pub unsafe fn mdp_host_format_own(
        script: *const c_char,
        slot: i32,
        buf: *mut c_char,
        cap: i32,
    ) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let script = unsafe { CStr::from_ptr(script) }
            .to_string_lossy()
            .into_owned();
        let (playing, text) = with(|h| {
            h.own_formats.push((slot, script.clone()));
            let t = h
                .np_texts
                .get(&script)
                .cloned()
                .unwrap_or_else(|| h.title_text.clone());
            (h.state & 1 != 0, t)
        });
        if playing { put(&text, buf, cap) } else { -1 }
    }
    pub unsafe fn mdp_host_format_status(
        script: *const c_char,
        _fallback: i32,
        buf: *mut c_char,
        cap: i32,
    ) -> i32 {
        let script = unsafe { CStr::from_ptr(script) }.to_string_lossy();
        let text = with(|h| {
            h.status_format_reads += 1;
            if h.state & 1 == 0 {
                None
            } else if script == crate::ui::STATUS_PLAYING {
                Some(h.status_text.clone())
            } else {
                h.status_formats.get(script.as_ref()).cloned().flatten()
            }
        });
        text.map_or(-1, |text| put(&text, buf, cap))
    }
    pub unsafe fn mdp_host_status_total(count: *mut i32, seconds: *mut f64) -> i32 {
        with(|h| {
            h.status_reads += 1;
            let Some(lengths) = &h.status_lengths else {
                return -1;
            };
            let is_selected = |i: usize| h.pl_selected.get(i).copied().unwrap_or(false);
            let selected = (0..lengths.len()).filter(|&i| is_selected(i)).count();
            let mut sum = 0.0;
            for (i, &len) in lengths.iter().enumerate() {
                if (selected <= 1 || is_selected(i)) && len > 0.0 && len.is_finite() {
                    sum += len;
                }
            }
            unsafe {
                *count = if selected > 1 {
                    selected
                } else {
                    lengths.len()
                } as i32;
                *seconds = if h.status_pending { -1.0 } else { sum };
            }
            i32::from(selected > 1)
        })
    }
    pub unsafe fn mdp_host_status_flags() -> u32 {
        with(|h| h.status_flags)
    }
    pub unsafe fn mdp_host_cmd(cmd: i32) {
        with(|h| h.calls.push(format!("cmd {cmd}")));
    }
    /// foobar2000's icon in the fake: none, so the notification area takes mdplay's own.
    pub unsafe fn mdp_host_main_icon(_size: i32) -> HICON {
        std::ptr::null_mut()
    }
    pub unsafe fn mdp_host_pl_count() -> i32 {
        with(|h| h.pl.len() as i32)
    }
    pub unsafe fn mdp_host_pl_focus() -> i32 {
        with(|h| h.pl_focus)
    }
    pub unsafe fn mdp_host_pl_playing() -> i32 {
        with(|h| h.pl_playing)
    }
    /// The length of `b` cut to at most `max` bytes on a UTF-8 character boundary, as the shim's
    /// `utf8_cut` does.
    fn utf8_cut(b: &[u8], max: usize) -> usize {
        if b.len() <= max {
            return b.len();
        }
        let mut k = max;
        while k > 0 && b.get(k).is_some_and(|c| c & 0xC0 == 0x80) {
            k -= 1;
        }
        k
    }

    /// A C string from the caller, or None for NULL.
    unsafe fn text_of(p: *const c_char) -> Option<String> {
        // SAFETY: a non-NULL pointer from the wrapper is a NUL-terminated string.
        (!p.is_null()).then(|| {
            unsafe { std::ffi::CStr::from_ptr(p) }
                .to_string_lossy()
                .into_owned()
        })
    }

    /// The shim's `pack_row`: each text cut to what leaves room for every NUL after it, and to
    /// `CELL_MAX - 1` bytes, then its NUL. Returns the bytes written, every NUL included.
    fn pack_row(texts: &[String], buf: *mut u8, cap: usize) -> usize {
        let count = texts.len();
        let mut at = 0usize;
        for (k, t) in texts.iter().enumerate() {
            // A text ends at its first NUL, as the shim's strlen does.
            let b = t.as_bytes();
            let b = &b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())];
            let room = cap
                .saturating_sub(at)
                .saturating_sub(count - k)
                .min(CELL_MAX - 1);
            let n = utf8_cut(b, room);
            // SAFETY: `at + n + 1 <= cap`: the room left a byte for this NUL and every later one.
            unsafe {
                std::ptr::copy_nonoverlapping(b.as_ptr(), buf.add(at), n);
                buf.add(at + n).write(0);
            }
            at += n + 1;
        }
        at
    }

    pub unsafe fn mdp_host_pl_format_row(
        index: i32,
        scripts: *const *const c_char,
        count: i32,
        buf: *mut c_char,
        cap: i32,
    ) -> i32 {
        with(|h| h.calls.push(format!("pl_row {index} {count}")));
        if scripts.is_null()
            || buf.is_null()
            || count < 1
            || count as usize > ROW_SCRIPTS_MAX
            || cap < count
        {
            return -1;
        }
        let Some(item) = usize::try_from(index)
            .ok()
            .filter(|i| with(|h| *i < h.pl.len()))
        else {
            return -1;
        };
        let texts: Vec<String> = (0..count as usize)
            .map(|k| {
                // SAFETY: the caller passes `count` script pointers.
                let script = unsafe { text_of(*scripts.add(k)) };
                script.map_or_else(String::new, |s| {
                    with(|h| {
                        h.pl_cols
                            .get(&s)
                            .and_then(|v| v.get(item))
                            .or_else(|| h.pl.get(item))
                            .cloned()
                            .unwrap_or_default()
                    })
                })
            })
            .collect();
        pack_row(&texts, buf.cast::<u8>(), cap as usize) as i32
    }
    pub unsafe fn mdp_host_pl_groups(
        script: *const c_char,
        starts: *mut i32,
        blank: *mut u8,
        cap: i32,
    ) -> i32 {
        with(|h| h.calls.push(format!("pl_groups {cap}")));
        // SAFETY: the wrapper passes a NUL-terminated string.
        let Some(script) = (unsafe { text_of(script) }).filter(|s| !s.is_empty()) else {
            return -1;
        };
        let answer: Result<Vec<(i32, u8)>, i32> = with(|h| {
            h.pl_group_script = script.clone();
            if h.pl_groups_pending {
                return Err(-2);
            }
            if let Some(raw) = &h.pl_groups_raw {
                return Ok(raw.iter().map(|s| (*s, 0)).collect());
            }
            // The shim's two levels (D-190): the group script, then the subgroup's after the
            // separator; a subgroup script with no keys here formats empty for every item.
            let (top, sub) = match script.split_once('\u{1f}') {
                Some((t, s)) => (t.to_string(), Some(s.to_string())),
                None => (script.clone(), None),
            };
            let keys = match h.pl_group_keys.get(&top) {
                Some(k) => k,
                None => h.pl_keys.as_ref().ok_or(-1)?,
            };
            let none = Vec::new();
            let subs = sub
                .as_ref()
                .map(|s| h.pl_group_keys.get(s).unwrap_or(&none));
            let key = |i: usize| keys.get(i).map_or("", String::as_str);
            let subkey = |i: usize| subs.and_then(|v| v.get(i)).map_or("", String::as_str);
            Ok((0..h.pl.len())
                .filter_map(|i| {
                    let top = i == 0 || key(i) != key(i - 1);
                    if !top && !(subs.is_some() && subkey(i) != subkey(i - 1)) {
                        return None;
                    }
                    let mut f = u8::from(key(i).is_empty());
                    if !top {
                        f |= 2;
                    }
                    if subs.is_some() && subkey(i).is_empty() {
                        f |= 4;
                    }
                    Some((i as i32, f))
                })
                .collect())
        });
        let v = match answer {
            Ok(v) => v,
            Err(code) => return code,
        };
        if cap > 0 {
            for (k, (s, b)) in v.iter().take(cap as usize).enumerate() {
                // SAFETY: the caller passes room for `cap` starts and, when not NULL, `cap` bytes.
                unsafe {
                    if !starts.is_null() {
                        starts.add(k).write(*s);
                    }
                    if !blank.is_null() {
                        blank.add(k).write(*b);
                    }
                }
            }
        }
        v.len() as i32
    }
    /// The shim's sort over the fake playlist: the items in the order of the script's column
    /// texts (`pl_cols`, else the item's `pl` entry), stable, every per-item vector following
    /// them and the focus and the playing item staying on theirs.
    pub unsafe fn mdp_host_pl_sort(script: *const c_char, descending: i32) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let script = unsafe { text_of(script) }.unwrap_or_default();
        with(|h| {
            h.calls.push(format!("pl_sort {script} {descending}"));
            if let Some(code) = h.pl_sort_answer {
                return code;
            }
            if script.is_empty() {
                return -2;
            }
            let n = h.pl.len();
            if n < 2 {
                return 0;
            }
            let texts: Vec<String> = (0..n)
                .map(|i| {
                    h.pl_cols
                        .get(&script)
                        .and_then(|v| v.get(i))
                        .or_else(|| h.pl.get(i))
                        .cloned()
                        .unwrap_or_default()
                })
                .collect();
            let mut order: Vec<usize> = (0..n).collect();
            if descending != 0 {
                order.sort_by(|a, b| texts[*b].cmp(&texts[*a]));
            } else {
                order.sort_by(|a, b| texts[*a].cmp(&texts[*b]));
            }
            fn permute<T: Clone>(v: &mut Vec<T>, order: &[usize]) {
                if v.len() == order.len() {
                    *v = order.iter().map(|&i| v[i].clone()).collect();
                }
            }
            permute(&mut h.pl, &order);
            h.pl_selected.resize(n, false);
            permute(&mut h.pl_selected, &order);
            for col in h.pl_cols.values_mut() {
                permute(col, &order);
            }
            if let Some(keys) = h.pl_keys.as_mut() {
                permute(keys, &order);
            }
            for keys in h.pl_group_keys.values_mut() {
                permute(keys, &order);
            }
            let follow = |x: i32| {
                usize::try_from(x)
                    .ok()
                    .and_then(|old| order.iter().position(|&i| i == old))
                    .map_or(x, |k| k as i32)
            };
            h.pl_focus = follow(h.pl_focus);
            h.pl_playing = follow(h.pl_playing);
            1
        })
    }
    pub unsafe fn mdp_host_pl_group_text(
        index: i32,
        script: *const c_char,
        buf: *mut c_char,
        cap: i32,
    ) -> i32 {
        with(|h| h.calls.push(format!("pl_gtext {index}")));
        // SAFETY: the wrapper passes a NUL-terminated string.
        let Some(script) = (unsafe { text_of(script) }) else {
            return -1;
        };
        if buf.is_null() || cap <= 0 {
            return -1;
        }
        let key = with(|h| {
            let i = usize::try_from(index).ok().filter(|i| *i < h.pl.len())?;
            let keys = match h.pl_group_keys.get(&script) {
                Some(k) => k,
                None => h.pl_keys.as_ref()?,
            };
            Some(keys.get(i).cloned().unwrap_or_default())
        });
        let Some(key) = key else {
            return -1;
        };
        let n = utf8_cut(key.as_bytes(), cap as usize - 1);
        // SAFETY: the caller passes a writable buffer of `cap` bytes, and `n < cap`.
        unsafe {
            std::ptr::copy_nonoverlapping(key.as_ptr(), buf.cast::<u8>(), n);
            buf.cast::<u8>().add(n).write(0);
        }
        n as i32
    }
    pub unsafe fn mdp_host_pl_selection(
        first: i32,
        buf: *mut u8,
        cap: i32,
        selected: *mut u8,
    ) -> i32 {
        with(|h| {
            let first = usize::try_from(first).unwrap_or(0);
            let cap = usize::try_from(cap).unwrap_or(0);
            h.calls.push(format!("pl_sel {first} {cap}"));
            // What the shim answers when the SDK call throws: the caller must not read that as
            // an empty playlist.
            if h.pl_sel_fails {
                return -1;
            }
            let focused_selected = h.pl_selected.get(h.pl_focus as usize) == Some(&true);
            let singleton =
                focused_selected && h.pl_selected.iter().filter(|&&s| s).take(2).count() == 1;
            unsafe { selected.write(u8::from(singleton)) };
            for i in 0..cap {
                let on = h.pl_selected.get(first + i).copied().unwrap_or(false);
                // SAFETY: the caller passes a writable buffer of `cap` bytes.
                unsafe { buf.add(i).write(u8::from(on)) };
            }
            h.pl.len() as i32
        })
    }
    pub unsafe fn mdp_host_pl_selection_mask(words: *mut u64, cap: i32) -> i32 {
        with(|h| {
            h.calls.push("pl_sel_mask".into());
            if h.pl_sel_fails {
                return -1;
            }
            let cap = usize::try_from(cap).unwrap_or(0);
            if cap >= h.pl.len().div_ceil(64) {
                let mask = unsafe { std::slice::from_raw_parts_mut(words, cap) };
                mask.fill(0);
                for (i, &selected) in h.pl_selected.iter().take(h.pl.len()).enumerate() {
                    mask[i / 64] |= u64::from(selected) << (i % 64);
                }
            }
            h.pl.len() as i32
        })
    }
    pub unsafe fn mdp_host_pl_select_range(first: i32, count: i32, focus: i32) {
        with(|h| {
            h.calls
                .push(format!("pl_select_range {first} {count} {focus}"));
            let n = h.pl.len() as i32;
            if first < 0 || count <= 0 || first >= n {
                return;
            }
            let cnt = count.min(n - first);
            for (i, s) in h.pl_selected.iter_mut().enumerate() {
                *s = i as i32 >= first && (i as i32) < first + cnt;
            }
            // As the shim: a focus outside the range takes its first item.
            h.pl_focus = if focus >= first && focus < first + cnt {
                focus
            } else {
                first
            };
        })
    }
    pub unsafe fn mdp_host_pl_select(index: i32) {
        with(|h| {
            h.calls.push(format!("pl_select {index}"));
            if let Ok(i) = usize::try_from(index)
                && i < h.pl.len()
            {
                h.pl_selected.iter_mut().for_each(|s| *s = false);
                h.pl_selected[i] = true;
                h.pl_focus = index;
            }
        });
    }
    /// The shim's `move_order` and reorder over the fake playlist: every per-item vector follows
    /// the items, and the focus stays on its item.
    pub unsafe fn mdp_host_pl_move_selection(to: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pl_move {to}"));
            let n = h.pl.len();
            let Ok(to) = usize::try_from(to) else {
                return 0;
            };
            if to > n {
                return 0;
            }
            h.pl_selected.resize(n, false);
            let sel = h.pl_selected.clone();
            let order: Vec<usize> = (0..to)
                .filter(|&i| !sel[i])
                .chain((0..n).filter(|&i| sel[i]))
                .chain((to..n).filter(|&i| !sel[i]))
                .collect();
            if order.iter().enumerate().all(|(k, &i)| k == i) {
                return 0;
            }
            fn permute<T: Clone>(v: &mut Vec<T>, order: &[usize]) {
                if v.len() == order.len() {
                    *v = order.iter().map(|&i| v[i].clone()).collect();
                }
            }
            permute(&mut h.pl, &order);
            permute(&mut h.pl_selected, &order);
            for col in h.pl_cols.values_mut() {
                permute(col, &order);
            }
            if let Some(keys) = h.pl_keys.as_mut() {
                permute(keys, &order);
            }
            let follow = |x: i32| {
                usize::try_from(x)
                    .ok()
                    .and_then(|old| order.iter().position(|&i| i == old))
                    .map_or(x, |k| k as i32)
            };
            h.pl_focus = follow(h.pl_focus);
            h.pl_playing = follow(h.pl_playing);
            1
        })
    }
    /// `n` playlists named "List 0", "List 1"..., each with `10 * (i + 1)` items, the first active.
    pub fn fake_playlists(n: usize) {
        with(|h| {
            h.pls = (0..n)
                .map(|i| PlaylistInfo {
                    name: format!("List {i}"),
                    items: 10 * (i + 1),
                    locks: 0,
                })
                .collect();
            h.pls_active = if n > 0 { 0 } else { -1 };
        });
    }

    fn pls_at(h: &Host, i: i32) -> Option<usize> {
        usize::try_from(i).ok().filter(|&i| i < h.pls.len())
    }
    pub unsafe fn mdp_host_pls_count() -> i32 {
        with(|h| h.pls.len() as i32)
    }
    pub unsafe fn mdp_host_pls_active() -> i32 {
        with(|h| h.pls_active)
    }
    pub unsafe fn mdp_host_pls_playing() -> i32 {
        with(|h| h.pls_playing)
    }
    pub unsafe fn mdp_host_pls_name(i: i32, buf: *mut c_char, cap: i32) -> i32 {
        with(|h| match pls_at(h, i) {
            Some(i) => put(&h.pls[i].name, buf, cap),
            None => -1,
        })
    }
    pub unsafe fn mdp_host_pls_items(i: i32) -> i32 {
        with(|h| pls_at(h, i).map_or(-1, |i| h.pls[i].items as i32))
    }
    pub unsafe fn mdp_host_pls_locks(i: i32) -> u32 {
        with(|h| pls_at(h, i).map_or(0, |i| h.pls[i].locks))
    }
    pub unsafe fn mdp_host_pls_activate(i: i32) {
        with(|h| {
            h.calls.push(format!("pls_activate {i}"));
            if pls_at(h, i).is_some() {
                h.pls_active = i;
            }
        })
    }
    /// The shim's naming: "New Playlist", then "New Playlist (2)" and on.
    pub unsafe fn mdp_host_pls_create(at: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pls_create {at}"));
            let n = h.pls.len();
            let at = usize::try_from(at).ok().filter(|&a| a <= n).unwrap_or(n);
            let taken = |s: &str| h.pls.iter().any(|p| p.name == s);
            let mut name = "New Playlist".to_string();
            let mut k = 2;
            while taken(&name) {
                name = format!("New Playlist ({k})");
                k += 1;
            }
            h.pls.insert(
                at,
                PlaylistInfo {
                    name,
                    items: 0,
                    locks: 0,
                },
            );
            if h.pls_playing >= at as i32 {
                h.pls_playing += 1;
            }
            h.pls_active = at as i32;
            at as i32
        })
    }
    pub unsafe fn mdp_host_pls_rename(i: i32, name: *const c_char) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let name = unsafe { CStr::from_ptr(name) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            h.calls.push(format!("pls_rename {i} {name}"));
            let Some(i) = pls_at(h, i) else {
                return 0;
            };
            if name.is_empty() || h.pls[i].name == name {
                return 0;
            }
            if h.pls[i].locks & PLS_NO_RENAME != 0 {
                return -1;
            }
            h.pls[i].name = name;
            1
        })
    }
    /// As `remove_playlist_user`: the only playlist and a locked one stay; the next one (or the
    /// one before, for the last) becomes active when the active one goes.
    pub unsafe fn mdp_host_pls_remove(i: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pls_remove {i}"));
            let Some(k) = pls_at(h, i) else {
                return 0;
            };
            if h.pls.len() == 1 || h.pls[k].locks & PLS_NO_REMOVE != 0 {
                return 0;
            }
            // Kept to restore, as foobar2000's recycler keeps it, the newest first.
            let gone = h.pls.remove(k);
            let id = h.pls_recycled.iter().map(|(id, _)| *id).max().unwrap_or(0) + 1;
            h.pls_recycled.insert(0, (id, gone));
            let last = h.pls.len() as i32 - 1;
            let after = |x: i32| match x {
                x if x == i => -2,
                x if x > i => x - 1,
                x => x,
            };
            h.pls_active = match after(h.pls_active) {
                -2 => i.min(last),
                x => x,
            };
            h.pls_playing = match after(h.pls_playing) {
                -2 => -1,
                x => x,
            };
            1
        })
    }
    pub unsafe fn mdp_host_pls_move(from: i32, to: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pls_move {from} {to}"));
            let n = h.pls.len();
            let (Some(f), Ok(t)) = (pls_at(h, from), usize::try_from(to)) else {
                return 0;
            };
            if t > n || t == f || t == f + 1 {
                return 0;
            }
            let order: Vec<usize> = (0..t)
                .filter(|&i| i != f)
                .chain(std::iter::once(f))
                .chain((t..n).filter(|&i| i != f))
                .collect();
            h.pls = order.iter().map(|&i| h.pls[i].clone()).collect();
            let follow = |x: i32| {
                usize::try_from(x)
                    .ok()
                    .and_then(|old| order.iter().position(|&i| i == old))
                    .map_or(x, |k| k as i32)
            };
            h.pls_active = follow(h.pls_active);
            h.pls_playing = follow(h.pls_playing);
            1
        })
    }
    pub unsafe fn mdp_host_pls_send(target: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pls_send {target}"));
            let Some(t) = pls_at(h, target) else {
                return 0;
            };
            let k = h.pl_selected.iter().filter(|&&s| s).count();
            if target == h.pls_active || k == 0 {
                return 0;
            }
            if h.pls[t].locks & PLS_NO_ADD != 0 {
                return -1;
            }
            h.pls[t].items += k;
            1
        })
    }

    pub unsafe fn mdp_host_pls_ctx_build(i: i32, view: i32, generation: *mut u32) -> i32 {
        let rows = with(|h| {
            h.calls.push(format!("pls_ctx_build {i} {view}"));
            pls_at(h, i)
                .filter(|&k| h.pls[k].items > 0)
                .and_then(|k| h.pls_ctx.get(&k).cloned())
                .unwrap_or_default()
        });
        keep(rows, generation)
    }
    pub unsafe fn mdp_host_pls_lock_name(i: i32, buf: *mut c_char, cap: i32) -> i32 {
        let name = with(|h| pls_at(h, i).and_then(|k| h.pls_lock_names.get(&k).cloned()));
        match name {
            Some(n) => put(&n, buf, cap),
            None => -1,
        }
    }
    pub unsafe fn mdp_host_pls_lock_show(i: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pls_lock_show {i}"));
            i32::from(pls_at(h, i).is_some_and(|k| h.pls_lock_names.contains_key(&k)))
        })
    }
    /// Not capped as the shim's is (`pure.h`'s `pls_recycled_listed`, tested by `pure_test`): the
    /// wrapper's own cap is what a long list here tests.
    pub unsafe fn mdp_host_pls_recycled_count() -> i32 {
        with(|h| h.pls_recycled.len() as i32)
    }
    pub unsafe fn mdp_host_pls_recycled(i: i32, id: *mut u32, buf: *mut c_char, cap: i32) -> i32 {
        let entry = with(|h| {
            usize::try_from(i)
                .ok()
                .and_then(|i| h.pls_recycled.get(i).cloned())
        });
        let Some((k, p)) = entry else {
            return -1;
        };
        if id.is_null() {
            return -1;
        }
        // SAFETY: the wrapper passes room for one id.
        unsafe { id.write(k) };
        put(&p.name, buf, cap)
    }
    /// As foobar2000 2.26's recycler did in the testbed: the playlist comes back at the end, and
    /// the active one stays.
    pub unsafe fn mdp_host_pls_restore(id: u32) -> i32 {
        with(|h| {
            h.calls.push(format!("pls_restore {id}"));
            let Some(at) = h.pls_recycled.iter().position(|(k, _)| *k == id) else {
                return 0;
            };
            let (_, p) = h.pls_recycled.remove(at);
            h.pls.push(p);
            1
        })
    }
    pub unsafe fn mdp_host_pls_recycled_clear() {
        with(|h| {
            h.calls.push("pls_recycled_clear".to_string());
            h.pls_recycled.clear();
        })
    }
    pub unsafe fn mdp_host_pls_save(i: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pls_save {i}"));
            i32::from(pls_at(h, i).is_some_and(|k| h.pls[k].items > 0))
        })
    }
    pub unsafe fn mdp_host_pls_save_all() -> i32 {
        with(|h| h.calls.push("pls_save_all".to_string()));
        1
    }
    pub unsafe fn mdp_host_pls_load() -> i32 {
        with(|h| h.calls.push("pls_load".to_string()));
        1
    }

    /// An add the fake finishes at once: each path's file name becomes an item's title, inserted
    /// at `to` (clamped), selected, the first focused.
    pub unsafe fn mdp_host_pl_add_paths(paths: *const c_char, count: i32, to: i32) -> i32 {
        let mut names = Vec::new();
        let mut p = paths;
        for _ in 0..count.max(0) {
            // SAFETY: the wrapper passes `count` NUL-terminated strings one after another.
            let s = unsafe { CStr::from_ptr(p) };
            names.push(s.to_string_lossy().into_owned());
            p = unsafe { p.add(s.to_bytes().len() + 1) };
        }
        with(|h| {
            h.calls
                .push(format!("pl_add {} {to}: {}", count, names.join("|")));
            if names.is_empty() {
                return 0;
            }
            let n = h.pl.len();
            let at = usize::try_from(to).unwrap_or(0).min(n);
            h.pl_selected.resize(n, false);
            h.pl_selected.iter_mut().for_each(|s| *s = false);
            let titles: Vec<String> = names
                .iter()
                .map(|s| s.rsplit(['\\', '/']).next().unwrap_or(s).to_string())
                .collect();
            let k = titles.len();
            h.pl.splice(at..at, titles.iter().cloned());
            h.pl_selected.splice(at..at, std::iter::repeat_n(true, k));
            for col in h.pl_cols.values_mut() {
                if col.len() == n {
                    col.splice(at..at, titles.iter().cloned());
                }
            }
            if let Some(keys) = h.pl_keys.as_mut()
                && keys.len() == n
            {
                keys.splice(at..at, titles.iter().cloned());
            }
            if h.pl_playing >= at as i32 {
                h.pl_playing += k as i32;
            }
            h.pl_focus = at as i32;
            1
        })
    }
    pub unsafe fn mdp_host_pl_play(index: i32) {
        with(|h| {
            h.calls.push(format!("pl_play {index}"));
            if let Ok(i) = usize::try_from(index)
                && i < h.pl.len()
            {
                h.pl_playing = index;
            }
        });
    }
    /// What a fake art job will answer.
    pub enum FakeArt {
        /// Still running: (item, size), decoded when the run is over.
        Pending(i32, i32),
        /// No art at all.
        None,
        /// A decoded picture: (rgba, w, h).
        Art(Vec<u8>, u32, u32),
    }

    pub unsafe fn mdp_host_art_request(item: i32, size: i32) -> i32 {
        with(|h| {
            let id = h.art_next;
            h.art_next += 1;
            h.art_calls.push((item, size, id as i32));
            if size < 1 || size as u32 > ART_SIZE_MAX || item < 0 {
                return 0;
            }
            let item = item as usize;
            if item >= h.pl.len() {
                return 0;
            }
            if h.art_drop {
                h.art_results.insert(id, FakeArt::None);
                return id as i32;
            }
            if h.art_pending {
                // The job runs, but its answer is not in yet: -2 until the flag goes off.
                h.art_results
                    .insert(id, FakeArt::Pending(item as i32, size));
                return id as i32;
            }
            let decoded = h
                .art
                .get(&item)
                .and_then(|bytes| crate::art::decode(bytes, size as u32));
            h.art_results.insert(
                id,
                match decoded {
                    Some((px, w, h)) => FakeArt::Art(px, w, h),
                    None => FakeArt::None,
                },
            );
            id as i32
        })
    }
    /// The shim's track request: the playing track while one plays (paused counts), its bytes
    /// `np_art` or else the playing item's `art`; the focused item's `art`. Answered as
    /// `mdp_host_art_request` answers, `art_pending` and `art_drop` included.
    pub unsafe fn mdp_host_art_request_track(which: i32, size: i32) -> i32 {
        with(|h| {
            let id = h.art_next;
            h.art_next += 1;
            h.track_art_calls.push((which, size, id as i32));
            if size < 1 || size as u32 > ART_SIZE_MAX {
                return 0;
            }
            let bytes = match which {
                0 => {
                    if h.state & 1 == 0 {
                        return 0;
                    }
                    h.np_art.clone().or_else(|| {
                        usize::try_from(h.pl_playing)
                            .ok()
                            .and_then(|i| h.art.get(&i).cloned())
                    })
                }
                1 => {
                    let Some(i) = usize::try_from(h.pl_focus).ok().filter(|i| *i < h.pl.len())
                    else {
                        return 0;
                    };
                    h.art.get(&i).cloned()
                }
                _ => return 0,
            };
            if h.art_drop {
                h.art_results.insert(id, FakeArt::None);
                return id as i32;
            }
            let decoded = bytes.and_then(|b| crate::art::decode(&b, size as u32));
            let result = match decoded {
                Some((px, w, hh)) => FakeArt::Art(px, w, hh),
                None => FakeArt::None,
            };
            h.art_results.insert(id, result);
            // Pending: decoded already, reported running until the flag goes off.
            if h.art_pending {
                h.track_pending.push(id);
            }
            id as i32
        })
    }
    /// The shim's kind request (D-120): the kinds in `art_kind_order`'s order (the kind, then
    /// the front; or all four from the kind, wrapping), the first the track has answering, as
    /// `mdp_host_art_request_track` answers otherwise.
    pub unsafe fn mdp_host_art_request_track_kind(
        which: i32,
        size: i32,
        kind: i32,
        step: i32,
    ) -> i32 {
        with(|h| {
            let id = h.art_next;
            h.art_next += 1;
            h.kind_art_calls.push((which, size, kind, step, id as i32));
            if size < 1 || size as u32 > ART_SIZE_MAX || !(0..4).contains(&kind) {
                return 0;
            }
            let order: Vec<i32> = match step {
                0 if kind == 0 => vec![0],
                0 => vec![kind, 0],
                1 | -1 => (0..4).map(|i| (kind + step * i).rem_euclid(4)).collect(),
                _ => return 0,
            };
            let item = match which {
                0 => {
                    if h.state & 1 == 0 {
                        return 0;
                    }
                    usize::try_from(h.pl_playing).ok()
                }
                1 => match usize::try_from(h.pl_focus).ok().filter(|i| *i < h.pl.len()) {
                    Some(i) => Some(i),
                    None => return 0,
                },
                _ => return 0,
            };
            let picture = |k: i32| -> Option<Vec<u8>> {
                if k == 0 {
                    if which == 0
                        && let Some(b) = &h.np_art
                    {
                        return Some(b.clone());
                    }
                    return item.and_then(|i| h.art.get(&i).cloned());
                }
                if which == 0
                    && let Some(b) = h.np_art_kinds.get(&k)
                {
                    return Some(b.clone());
                }
                item.and_then(|i| h.art_kinds.get(&(i, k)).cloned())
            };
            let found = order.iter().find_map(|k| {
                picture(*k)
                    .and_then(|b| crate::art::decode(&b, size as u32))
                    .map(|d| (*k, d))
            });
            let result = match found {
                Some((k, (px, w, hh))) => {
                    h.art_found.insert(id, k);
                    FakeArt::Art(px, w, hh)
                }
                None => FakeArt::None,
            };
            h.art_results.insert(id, result);
            if h.art_pending {
                h.track_pending.push(id);
            }
            id as i32
        })
    }
    /// `mdp_host_art_take`, and the kind found (the front for a job that asked no kind).
    pub unsafe fn mdp_host_art_take_kind(
        id: i32,
        rgba: *mut u8,
        cap: i32,
        out_w: *mut i32,
        out_h: *mut i32,
        kind: *mut i32,
    ) -> i32 {
        if kind.is_null() {
            return -1;
        }
        let code = unsafe { mdp_host_art_take(id, rgba, cap, out_w, out_h) };
        if code == 1 {
            let k = with(|h| {
                u32::try_from(id)
                    .ok()
                    .and_then(|id| h.art_found.remove(&id))
                    .unwrap_or(0)
            });
            // SAFETY: checked non-null above; the caller passes a writable int.
            unsafe { kind.write(k) };
        }
        code
    }
    /// The viewer opens for a track while it plays or is focused (D-120): noted in `calls`.
    pub unsafe fn mdp_host_art_view_track(which: i32, kind: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("art_view_track {which} {kind}"));
            let there = match which {
                0 => h.state & 1 != 0,
                1 => usize::try_from(h.pl_focus).is_ok_and(|i| i < h.pl.len()),
                _ => false,
            };
            i32::from(there && (0..4).contains(&kind))
        })
    }
    /// The viewer opens for an item of the active playlist (D-120): noted in `calls`.
    pub unsafe fn mdp_host_art_view_item(item: i32, kind: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("art_view_item {item} {kind}"));
            i32::from(usize::try_from(item).is_ok_and(|i| i < h.pl.len()) && (0..4).contains(&kind))
        })
    }
    pub unsafe fn mdp_host_art_take(
        id: i32,
        rgba: *mut u8,
        cap: i32,
        out_w: *mut i32,
        out_h: *mut i32,
    ) -> i32 {
        if rgba.is_null() || out_w.is_null() || out_h.is_null() || cap <= 0 {
            return -1;
        }
        with(|h| {
            let Ok(id) = u32::try_from(id) else {
                return -1;
            };
            // A dropped job is unknown, and a pending one has no answer yet.
            if h.art_fail && h.art_results.remove(&id).is_some() {
                h.track_pending.retain(|p| *p != id);
                return -4;
            }
            if h.art_drop {
                h.art_results.remove(&id);
                return -1;
            }
            // A track's job held running (`art_request_track` under `art_pending`).
            if h.track_pending.contains(&id) {
                if h.art_pending {
                    return -2;
                }
                h.track_pending.retain(|p| *p != id);
            }
            // The job's state, copied out first: the table is written below.
            let found = match h.art_results.get(&id) {
                None => return -1,
                Some(FakeArt::Pending(item, size)) => FakeArt::Pending(*item, *size),
                Some(FakeArt::None) => FakeArt::None,
                Some(FakeArt::Art(px, w, hh)) => FakeArt::Art(px.clone(), *w, *hh),
            };
            let (px, dw, dh) = match found {
                FakeArt::Pending(item, size) => {
                    if h.art_pending {
                        return -2;
                    }
                    // The job finished while it was pending: decode what it was asked for, as the
                    // shim's own worker would have.
                    let decoded = h
                        .art
                        .get(&(item as usize))
                        .and_then(|bytes| crate::art::decode(bytes, size as u32));
                    match decoded {
                        Some((px, w, hh)) => {
                            h.art_results.insert(id, FakeArt::Art(px.clone(), w, hh));
                            (px, w, hh)
                        }
                        None => {
                            h.art_results.remove(&id);
                            return 0;
                        }
                    }
                }
                FakeArt::None => {
                    h.art_results.remove(&id);
                    return 0;
                }
                FakeArt::Art(px, w, hh) => (px, w, hh),
            };
            if px.len() > cap as usize {
                return -3;
            }
            // SAFETY: the caller passes `cap` writable bytes and two writable ints.
            unsafe {
                std::ptr::copy_nonoverlapping(px.as_ptr(), rgba, px.len());
                out_w.write(dw as i32);
                out_h.write(dh as i32);
            }
            h.art_results.remove(&id);
            1
        })
    }
    pub unsafe fn mdp_host_art_has_abandoned() -> i32 {
        0
    }
    pub unsafe fn mdp_host_art_cancel_all() {
        with(|h| {
            h.calls.push("art_cancel_all".to_string());
            h.art_results.clear();
            h.track_pending.clear();
            h.art_pending = false;
            h.art_drop = false;
        });
    }
    /// `mdp_host_pl_select_mod` as the shim's `select_playlist_mode` (D-085).
    pub unsafe fn mdp_host_pl_select_mod(first: i32, count: i32, mode: i32, focus: i32) {
        with(|h| {
            h.calls
                .push(format!("pl_select_mod {first} {count} {mode} {focus}"));
            let n = h.pl.len() as i64;
            if first < 0 || count <= 0 || !(0..=2).contains(&mode) || i64::from(first) >= n {
                return;
            }
            h.pl_selected.resize(h.pl.len(), false);
            let (s, e) = (
                first as usize,
                (i64::from(first) + i64::from(count)).min(n) as usize,
            );
            match mode {
                0 => {
                    for (i, v) in h.pl_selected.iter_mut().enumerate() {
                        *v = i >= s && i < e;
                    }
                }
                1 => h.pl_selected[s..e].iter_mut().for_each(|v| *v = true),
                _ => {
                    let on = !h.pl_selected[s..e].iter().any(|v| *v);
                    h.pl_selected[s..e].iter_mut().for_each(|v| *v = on);
                }
            }
            if focus >= 0 {
                h.pl_focus = if (focus as usize) >= s && (focus as usize) < e {
                    focus
                } else {
                    first
                };
            }
        })
    }
    /// The shim's removal over the fake playlist: `pl_locked` refuses, nothing selected is nothing.
    pub unsafe fn mdp_host_pl_remove(crop: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pl_remove {crop}"));
            h.pl_remove(crop != 0)
        })
    }
    /// A drag out of the fake playlist: its selection, under a stand-in object never read.
    pub unsafe fn mdp_host_pl_drag_begin(obj: *mut *mut c_void, effects: *mut u32) -> i32 {
        with(|h| {
            h.calls.push("pl_drag_begin".into());
            h.pl_selected.resize(h.pl.len(), false);
            let picked: Vec<_> =
                h.pl.iter()
                    .zip(&h.pl_selected)
                    .enumerate()
                    .filter(|(_, (_, selected))| **selected)
                    .map(|(i, (title, _))| (i, title.clone()))
                    .collect();
            if picked.is_empty() {
                return 0;
            }
            h.dragged = Some(picked);
            unsafe {
                *obj = std::ptr::NonNull::<u8>::dangling().as_ptr().cast();
                *effects = if h.drag_effects == 0 {
                    3
                } else {
                    h.drag_effects
                };
            }
            1
        })
    }
    /// Record the release separately from completion, as the shim does.
    pub unsafe fn mdp_host_pl_drag_released() {
        with(|h| h.calls.push("pl_drag_released".into()));
    }
    pub unsafe fn mdp_host_pl_drag_done(moved: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pl_drag_done {moved}"));
            let Some(rows) = h.dragged.take().filter(|_| moved != 0) else {
                return 0;
            };
            if h.pl_locked {
                return -1;
            }
            let mut keep = vec![true; h.pl.len()];
            for (index, title) in rows {
                if h.pl.get(index) != Some(&title) || !keep[index] {
                    return 0;
                }
                keep[index] = false;
            }
            h.pl_selected.resize(h.pl.len(), false);
            h.pl_keep(&keep);
            1
        })
    }
    pub unsafe fn mdp_host_pl_drop_native_probe(obj: *mut c_void) -> i32 {
        i32::from(!obj.is_null() && with(|h| h.native_drop))
    }
    pub unsafe fn mdp_host_pl_drop_native(obj: *mut c_void, to: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pl_drop_native {to}"));
            i32::from(!obj.is_null() && h.native_drop && !h.pl_locked)
        })
    }
    pub unsafe fn mdp_host_pl_copy(cut: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pl_copy {cut}"));
            h.pl_selected.resize(h.pl.len(), false);
            let picked: Vec<String> =
                h.pl.iter()
                    .zip(&h.pl_selected)
                    .filter(|(_, s)| **s)
                    .map(|(t, _)| t.clone())
                    .collect();
            if picked.is_empty() {
                return 0;
            }
            if cut != 0 && h.pl_locked {
                return -1;
            }
            h.clip = picked;
            if cut != 0 {
                h.pl_remove(false);
            }
            1
        })
    }
    pub unsafe fn mdp_host_pl_can_paste() -> i32 {
        if let Some(hook) = with(|h| h.on_can_paste) {
            hook();
        }
        with(|h| {
            h.calls.push("pl_can_paste".into());
            i32::from(!h.clip.is_empty())
        })
    }
    /// Inserts the fake clipboard after the focus (the end without one), selected, the first
    /// focused, as the shim's paste does once foobar2000 has read it.
    pub unsafe fn mdp_host_pl_paste() -> i32 {
        with(|h| {
            h.calls.push("pl_paste".into());
            if h.pl_locked {
                return -1;
            }
            if h.clip.is_empty() {
                return 0;
            }
            let n = h.pl.len();
            let at = usize::try_from(h.pl_focus).map_or(n, |f| if f < n { f + 1 } else { n });
            h.pl_selected.resize(n, false);
            h.pl_selected.iter_mut().for_each(|s| *s = false);
            let clip = h.clip.clone();
            for (k, t) in clip.iter().enumerate() {
                h.pl.insert(at + k, t.clone());
                h.pl_selected.insert(at + k, true);
            }
            h.pl_focus = at as i32;
            1
        })
    }
    pub unsafe fn mdp_host_pl_undo(redo: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pl_undo {redo}"));
            1
        })
    }
    pub unsafe fn mdp_host_pl_queue(items: *mut i32, places: *mut i32, cap: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("pl_queue {cap}"));
            if !items.is_null() && !places.is_null() {
                for (k, (i, p)) in h.queue.iter().take(cap.max(0) as usize).enumerate() {
                    // SAFETY: the wrapper passes `cap` slots in each array.
                    unsafe {
                        *items.add(k) = *i;
                        *places.add(k) = *p;
                    }
                }
            }
            h.queue.len() as i32
        })
    }
    pub unsafe fn mdp_host_key(vk: u32) -> i32 {
        with(|h| {
            h.calls.push(format!("key {vk:#x}"));
            i32::from(h.handled_keys.contains(&vk))
        })
    }
    /// `mdp_host_pl_context_select`'s rule, as the shim's `ctx_select_plan` has it: `count` 0
    /// clears whatever `first` says, an invalid range changes nothing, an all-selected range keeps
    /// its selection, any other becomes exactly the range; a range that acts takes the focus.
    pub unsafe fn mdp_host_pl_context_select(first: i32, count: i32) {
        with(|h| {
            h.calls.push(format!("pl_ctx_select {first} {count}"));
            let n = h.pl.len();
            if h.pl_selected.len() < n {
                h.pl_selected.resize(n, false);
            }
            if count == 0 {
                h.pl_selected.iter_mut().for_each(|s| *s = false);
                return;
            }
            let (Ok(f), Ok(c)) = (usize::try_from(first), usize::try_from(count)) else {
                return;
            };
            if f >= n || c > n - f {
                return;
            }
            if !h.pl_selected[f..f + c].iter().all(|s| *s) {
                h.pl_selected.iter_mut().for_each(|s| *s = false);
                h.pl_selected[f..f + c].iter_mut().for_each(|s| *s = true);
            }
            h.pl_focus = first;
        });
    }
    pub unsafe fn mdp_host_ctx_build(view: i32, generation: *mut u32) -> i32 {
        let rows = with(|h| {
            h.calls.push(format!("ctx_build {view}"));
            h.ctx_rows.clone()
        });
        keep(rows, generation)
    }
    /// Every build's common part, as the shim's: a new generation, the slot released, then filled
    /// with `rows` unless they are none (or `ctx_build_fails`).
    fn keep(rows: Vec<FakeRow>, generation: *mut u32) -> i32 {
        with(|h| {
            h.ctx_gen = h.ctx_gen.wrapping_add(1);
            if h.ctx_gen == 0 {
                h.ctx_gen = 1;
            }
            // A build releases the one kept before, whatever it turns out to keep.
            h.ctx_kept = None;
            if !generation.is_null() {
                // SAFETY: the wrapper passes room for one generation.
                unsafe { generation.write(0) };
            }
            h.ctx_slot.clear();
            if h.ctx_build_fails || rows.is_empty() {
                return if h.ctx_build_fails { -1 } else { 0 };
            }
            if !generation.is_null() {
                // SAFETY: as above.
                unsafe { generation.write(h.ctx_gen) };
            }
            h.ctx_kept = Some(h.ctx_gen);
            h.ctx_slot = rows;
            h.ctx_slot.len() as i32
        })
    }
    pub unsafe fn mdp_host_dui_count() -> i32 {
        with(|h| h.dui.len() as i32)
    }
    pub unsafe fn mdp_host_dui_info(
        i: i32,
        guid: *mut c_char,
        name: *mut c_char,
        group: *mut c_char,
        cap: i32,
    ) -> i32 {
        let Some((g, n, gr)) =
            with(|h| usize::try_from(i).ok().and_then(|i| h.dui.get(i).cloned()))
        else {
            return -1;
        };
        let gb = g.as_bytes();
        let k = gb.len().min(36);
        // SAFETY: `guid` is 37 writable bytes, `name` and `group` `cap` each.
        unsafe {
            std::ptr::copy_nonoverlapping(gb.as_ptr(), guid.cast::<u8>(), k);
            *guid.add(k) = 0;
        }
        let gl = put(&gr, group, cap);
        if gl < 0 {
            return -1;
        }
        // SAFETY: `group` has `cap` bytes and `put` wrote fewer.
        unsafe { *group.add(gl as usize) = 0 };
        put(&n, name, cap)
    }
    /// Makes a fake element as the shim does (D-106): `imported` first, then the instance's
    /// saved settings, then its default; imported bytes saved only once it was made with them.
    fn fake_dui_make(
        h: &mut Host,
        handle: u32,
        g: String,
        instance: u32,
        imported: Option<Vec<u8>>,
    ) -> i32 {
        if handle == 0 || h.dui_live.iter().any(|(k, _)| *k == handle) {
            return 0;
        }
        if h.dui_fails.contains(&g) {
            return -1;
        }
        if !h.dui.iter().any(|(k, _, _)| *k == g) {
            return 0;
        }
        let saved = h
            .dui_configs
            .iter()
            .find(|(k, n, _)| *k == g && *n == instance)
            .map(|(_, _, d)| d.clone());
        let mut held = Vec::new();
        for (from_import, bytes) in [(true, imported), (false, saved)] {
            let Some(bytes) = bytes else { continue };
            if h.dui_rejects.contains(&bytes) {
                continue;
            }
            if from_import {
                fake_dui_keep(h, &g, instance, bytes.clone());
            }
            held = bytes;
            break;
        }
        h.dui_live.push((handle, g));
        h.dui_held.push((handle, instance, held));
        1
    }
    fn fake_dui_keep(h: &mut Host, g: &str, instance: u32, d: Vec<u8>) {
        h.dui_configs
            .retain(|(k, n, _)| !(k == g && *n == instance));
        h.dui_configs.push((g.to_string(), instance, d));
    }
    /// A live instance's settings saved, as the shim's cfg_save.
    fn fake_dui_save(h: &mut Host, handle: u32) {
        let Some((_, g)) = h.dui_live.iter().find(|(k, _)| *k == handle).cloned() else {
            return;
        };
        let Some((_, n, d)) = h.dui_held.iter().find(|(k, _, _)| *k == handle).cloned() else {
            return;
        };
        fake_dui_keep(h, &g, n, d);
    }
    fn fake_dui_close(h: &mut Host, handle: u32) {
        fake_dui_save(h, handle);
        h.dui_live.retain(|(k, _)| *k != handle);
        h.dui_held.retain(|(k, _, _)| *k != handle);
    }
    pub unsafe fn mdp_host_dui_create(handle: u32, guid: *const c_char) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let g = unsafe { CStr::from_ptr(guid) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            h.calls.push(format!("dui_create {handle} {g}"));
            fake_dui_make(h, handle, g, 1, None)
        })
    }
    pub unsafe fn mdp_host_dui_create_instance(
        handle: u32,
        guid: *const c_char,
        instance: u32,
    ) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let g = unsafe { CStr::from_ptr(guid) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            h.calls.push(format!("dui_create {handle} {g} #{instance}"));
            if instance < 2 {
                return 0;
            }
            fake_dui_make(h, handle, g, instance, None)
        })
    }
    pub unsafe fn mdp_host_dui_config_get(
        guid: *const c_char,
        instance: u32,
        buf: *mut u8,
        cap: i32,
    ) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let g = unsafe { CStr::from_ptr(guid) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            h.calls.push(format!("dui_config_get {g} #{instance}"));
            // A live instance's settings as it holds them now: saved first (D-102).
            let live: Vec<u32> = h
                .dui_live
                .iter()
                .filter(|(k, lg)| {
                    *lg == g
                        && h.dui_held
                            .iter()
                            .any(|(hk, n, _)| hk == k && *n == instance)
                })
                .map(|(k, _)| *k)
                .collect();
            for k in live {
                fake_dui_save(h, k);
            }
            let Some((_, _, d)) = h
                .dui_configs
                .iter()
                .find(|(k, n, _)| *k == g && *n == instance)
            else {
                return -1;
            };
            if d.len() > cap as usize {
                return -1;
            }
            // SAFETY: the caller passes a writable buffer of `cap` bytes.
            unsafe { std::ptr::copy_nonoverlapping(d.as_ptr(), buf, d.len()) };
            d.len() as i32
        })
    }
    pub unsafe fn mdp_host_dui_create_with(
        handle: u32,
        guid: *const c_char,
        instance: u32,
        data: *const u8,
        len: i32,
    ) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string and `len` bytes.
        let g = unsafe { CStr::from_ptr(guid) }
            .to_string_lossy()
            .into_owned();
        let d = if len <= 0 {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(data, len as usize) }.to_vec()
        };
        with(|h| {
            h.calls.push(format!(
                "dui_create_with {handle} {g} #{instance} {}",
                d.len()
            ));
            if instance < 1 {
                return 0;
            }
            fake_dui_make(h, handle, g, instance, Some(d))
        })
    }
    pub unsafe fn mdp_host_dui_config_drop(guid: *const c_char, instance: u32) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let g = unsafe { CStr::from_ptr(guid) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            h.calls.push(format!("dui_config_drop {g} #{instance}"));
            let before = h.dui_configs.len();
            h.dui_configs
                .retain(|(k, n, _)| !(instance >= 2 && *k == g && *n == instance));
            i32::from(h.dui_configs.len() != before)
        })
    }
    pub unsafe fn mdp_host_dui_config_prune(keep: *const c_char) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let keep = unsafe { CStr::from_ptr(keep) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            h.calls.push(format!("dui_config_prune [{keep}]"));
            let mut kept: Vec<(String, u32)> = Vec::new();
            for r in keep.split(' ').filter(|r| !r.is_empty()) {
                let Some((g, n)) = r.rsplit_once('.') else {
                    return -1;
                };
                let Ok(n) = n.parse::<u32>() else {
                    return -1;
                };
                kept.push((g.to_string(), n));
            }
            // A live instance's own is kept too, as the shim keeps it.
            for (k, g) in &h.dui_live {
                if let Some((_, n, _)) = h.dui_held.iter().find(|(hk, _, _)| hk == k) {
                    kept.push((g.clone(), *n));
                }
            }
            let before = h.dui_configs.len();
            h.dui_configs
                .retain(|(g, n, _)| *n == 1 || kept.iter().any(|(kg, kn)| kg == g && kn == n));
            (before - h.dui_configs.len()) as i32
        })
    }
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn mdp_host_dui_place(
        handle: u32,
        x: i32,
        y: i32,
        w: i32,
        hh: i32,
        shown: i32,
        cuts: *const i32,
        count: i32,
    ) {
        let cuts: Vec<i32> = if cuts.is_null() || count <= 0 {
            Vec::new()
        } else {
            // SAFETY: the wrapper passes `count` rects of four.
            unsafe { std::slice::from_raw_parts(cuts, count as usize * 4) }.to_vec()
        };
        with(|h| {
            h.calls.push(format!(
                "dui_place {handle} {x},{y},{w},{hh} {shown} {cuts:?}"
            ))
        });
    }
    pub unsafe fn mdp_host_dui_destroy(handle: u32) {
        with(|h| {
            h.calls.push(format!("dui_destroy {handle}"));
            fake_dui_close(h, handle);
        });
    }
    pub unsafe fn mdp_host_dui_destroy_all() {
        with(|h| {
            h.calls.push("dui_destroy_all".to_string());
            let all: Vec<u32> = h.dui_live.iter().map(|(k, _)| *k).collect();
            for k in all {
                fake_dui_close(h, k);
            }
        });
    }
    pub unsafe fn mdp_host_shutdown() {
        with(|h| h.calls.push("shutdown".to_string()));
    }
    pub unsafe fn mdp_host_dui_theme(
        text: u32,
        back: u32,
        highlight: u32,
        selection: u32,
        dark: i32,
        font_px: i32,
        compact_font_px: i32,
    ) -> i32 {
        let (callback, failed) = with(|h| {
            h.calls.push(format!(
                "dui_theme {text:06x} {back:06x} {highlight:06x} {selection:06x} {dark} {font_px} {compact_font_px}"
            ));
            (
                h.on_dui_theme.take(),
                std::mem::take(&mut h.fail_dui_theme_once),
            )
        });
        if let Some(callback) = callback {
            callback();
        }
        i32::from(!failed)
    }
    pub unsafe fn mdp_host_dui_edit_mode(on: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("dui_edit {on}"));
            i32::from(!std::mem::take(&mut h.fail_dui_edit_once))
        })
    }
    pub unsafe fn mdp_host_dui_opaque(on: i32) {
        with(|h| h.calls.push(format!("dui_opaque {on}")));
    }
    pub unsafe fn mdp_host_dui_alpha(handle: u32, alpha: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("dui_alpha {handle} {alpha}"));
            i32::from(!h.dui_alpha_refused)
        })
    }
    pub unsafe fn mdp_host_dui_shade(x: i32, y: i32, w: i32, hh: i32, px: *const u32) -> i32 {
        with(|h| {
            h.dui_shades += 1;
            h.dui_shade = (h.dui_shade_works && w > 0 && hh > 0).then(|| {
                // SAFETY: the wrapper passes w * h pixels.
                let px = unsafe { std::slice::from_raw_parts(px, w as usize * hh as usize) };
                ([x, y, w, hh], px.to_vec())
            });
            i32::from(h.dui_shade_works)
        })
    }
    pub unsafe fn mdp_host_dui_owns(_wnd: usize) -> i32 {
        0
    }
    pub unsafe fn mdp_host_vis_pcm(
        out: *mut f32,
        cap: i32,
        source: i32,
        info: *mut super::RawVisPcm,
    ) -> i32 {
        with(|h| {
            h.calls.push("vis_read".to_string());
            let Some(v) = &mut h.vis else {
                return 0;
            };
            let tap = source == 1 && v.tap_live;
            let flags = u32::from(v.gap)
                | if tap { 2 | 4 } else { 0 }
                | if source == 1 && v.tap_first && !tap {
                    16
                } else {
                    0
                }
                | if source == 1 && v.tap_late { 8 } else { 0 };
            v.gap = false;
            let ch = v.channels.max(1);
            let want = if v.started {
                v.per_read
            } else {
                v.rate as usize / 5
            };
            v.started = true;
            let frames = want.min(cap.max(0) as usize / ch);
            let len = v.samples.len() / ch;
            if len == 0 || frames == 0 {
                return 0;
            }
            for f in 0..frames {
                let at = (v.at + f) % len;
                for c in 0..ch {
                    // SAFETY: frames * ch <= cap.
                    unsafe { *out.add(f * ch + c) = v.samples[at * ch + c] };
                }
            }
            v.at = (v.at + frames) % len;
            unsafe {
                *info = super::RawVisPcm {
                    rate: v.rate,
                    channels: ch as u32,
                    mask: if ch == 2 { 3 } else { 4 },
                    frames: frames as u32,
                    track: v.track,
                    epoch: v.epoch,
                    flags,
                    rg_scale: 1.0,
                    track_time: 0.0,
                };
            }
            frames as i32
        })
    }
    pub unsafe fn mdp_host_vis_prepare(_source: i32) {}

    pub unsafe fn mdp_host_vis_close() {
        with(|h| h.calls.push("vis_close".to_string()));
    }
    pub unsafe fn mdp_host_mm_count() -> i32 {
        with(|h| h.mm_titles.len() as i32)
    }
    pub unsafe fn mdp_host_mm_title(i: i32, buf: *mut c_char, cap: i32) -> i32 {
        let title = with(|h| {
            usize::try_from(i)
                .ok()
                .and_then(|i| h.mm_titles.get(i).cloned())
        });
        match title {
            Some(t) => put(&t, buf, cap),
            None => -1,
        }
    }
    pub unsafe fn mdp_host_mm_build(menu: i32, view: i32, generation: *mut u32) -> i32 {
        let rows = with(|h| {
            h.calls.push(format!("mm_build {menu} {view}"));
            usize::try_from(menu)
                .ok()
                .and_then(|m| h.mm_menus.get(m).cloned())
                .unwrap_or_default()
        });
        keep(rows, generation)
    }
    pub unsafe fn mdp_host_mm_build_all(view: i32, generation: *mut u32) -> i32 {
        let rows = with(|h| {
            h.calls.push(format!("mm_build_all {view}"));
            let mut rows: Vec<FakeRow> = Vec::new();
            let mut base = 0;
            for (title, menu) in h.mm_titles.iter().zip(&h.mm_menus) {
                rows.push((CTX_POPUP, 0, 0, -1, title.clone()));
                for (k, d, f, id, l) in menu {
                    let id = if *k == CTX_COMMAND { base + id } else { *id };
                    rows.push((*k, d + 1, *f, id, l.clone()));
                }
                base += menu.iter().filter(|r| r.0 == CTX_COMMAND).count() as i32;
            }
            rows
        });
        keep(rows, generation)
    }
    pub unsafe fn mdp_host_ctx_row(
        i: i32,
        kind: *mut i32,
        depth: *mut i32,
        flags: *mut u32,
        id: *mut i32,
        label: *mut c_char,
        cap: i32,
    ) -> i32 {
        if kind.is_null() || depth.is_null() || flags.is_null() || id.is_null() || cap <= 0 {
            return -1;
        }
        let row = with(|h| {
            let i = usize::try_from(i).ok()?;
            if h.ctx_row_fails == Some(i) {
                return None;
            }
            h.ctx_slot.get(i).cloned()
        });
        let Some((k, d, f, idv, text)) = row else {
            return -1;
        };
        // SAFETY: the wrapper passes writable scalars and a buffer of `cap` bytes; `utf8_cut`
        // keeps `n` at or under `cap - 1`.
        unsafe {
            kind.write(k);
            depth.write(d);
            flags.write(f);
            id.write(idv);
        }
        let n = utf8_cut(text.as_bytes(), cap as usize - 1);
        // SAFETY: as above, and the NUL lands inside the buffer.
        unsafe {
            std::ptr::copy_nonoverlapping(text.as_ptr(), label.cast::<u8>(), n);
            label.cast::<u8>().add(n).write(0);
        }
        n as i32
    }
    pub unsafe fn mdp_host_ctx_run(generation: u32, id: i32) -> i32 {
        with(|h| {
            h.calls.push(format!("ctx_run {generation} {id}"));
            if h.ctx_kept != Some(generation) {
                return 0;
            }
            h.ctx_kept = None;
            let command = h
                .ctx_slot
                .iter()
                .any(|(k, _, _, i, _)| *k == CTX_COMMAND && *i == id);
            i32::from(command)
        })
    }
    pub unsafe fn mdp_host_ctx_close(generation: u32) {
        with(|h| {
            h.calls.push(format!("ctx_close {generation}"));
            if h.ctx_kept == Some(generation) {
                h.ctx_kept = None;
            }
        });
    }

    /// A Default UI-like playlist menu: commands, submenus two levels deep, separators, a checked
    /// item, a disabled one, a name with a `&` and one with a shortcut after a tab.
    pub fn fake_menu() {
        use CTX_CHECKED as C;
        use CTX_DISABLED as D;
        with(|h| {
            h.ctx_rows = vec![
                (CTX_COMMAND, 0, 0, 0, "Play".into()),
                (CTX_COMMAND, 0, 0, 1, "Remove".into()),
                (CTX_COMMAND, 0, 0, 2, "Crop".into()),
                (CTX_POPUP, 0, 0, -1, "Sort".into()),
                (CTX_COMMAND, 1, 0, 3, "Sort by artist".into()),
                (CTX_COMMAND, 1, 0, 4, "Sort by album".into()),
                (CTX_COMMAND, 1, 0, 5, "Randomize".into()),
                (CTX_SEPARATOR, 0, 0, -1, String::new()),
                (CTX_POPUP, 0, 0, -1, "Utilities".into()),
                (CTX_POPUP, 1, 0, -1, "ReplayGain".into()),
                (CTX_COMMAND, 2, 0, 6, "Scan per-file track gain".into()),
                (CTX_COMMAND, 2, 0, 7, "Apply album gain".into()),
                (CTX_POPUP, 1, 0, -1, "Convert".into()),
                (CTX_POPUP, 1, 0, -1, "Tagging".into()),
                (CTX_SEPARATOR, 0, 0, -1, String::new()),
                (CTX_COMMAND, 0, C, 8, "Repeat one".into()),
                (CTX_COMMAND, 0, D, 9, "Remove duplicates".into()),
                (CTX_COMMAND, 0, 0, 10, "Rock & Roll test".into()),
                (CTX_COMMAND, 0, 0, 11, "Properties\tAlt+Enter".into()),
            ];
        });
    }

    /// foobar2000's six main menus, with a few rows each: File's own submenu and separator, a checked
    /// item in View, a disabled one in Edit, shortcuts after tabs.
    pub fn fake_main_menus() {
        use CTX_CHECKED as C;
        use CTX_DISABLED as D;
        with(|h| {
            h.mm_titles = ["File", "Edit", "View", "Playback", "Library", "Help"]
                .map(String::from)
                .to_vec();
            h.mm_menus = vec![
                vec![
                    (CTX_COMMAND, 0, 0, 0, "Open...\tCtrl+O".into()),
                    (CTX_COMMAND, 0, 0, 1, "Open audio CD...".into()),
                    (CTX_COMMAND, 0, 0, 2, "Add files...".into()),
                    (CTX_COMMAND, 0, 0, 3, "Add folder...".into()),
                    (CTX_SEPARATOR, 0, 0, -1, String::new()),
                    (CTX_POPUP, 0, 0, -1, "Recent".into()),
                    (CTX_COMMAND, 1, 0, 4, "Morning songs.flac".into()),
                    (CTX_COMMAND, 1, 0, 5, "Evening songs.flac".into()),
                    (CTX_SEPARATOR, 0, 0, -1, String::new()),
                    (CTX_COMMAND, 0, 0, 6, "Preferences\tCtrl+P".into()),
                    (CTX_COMMAND, 0, 0, 7, "Exit".into()),
                ],
                vec![
                    (CTX_COMMAND, 0, D, 0, "Undo\tCtrl+Z".into()),
                    (CTX_COMMAND, 0, 0, 1, "Clear".into()),
                    (CTX_COMMAND, 0, 0, 2, "Select all\tCtrl+A".into()),
                ],
                vec![
                    (CTX_COMMAND, 0, C, 0, "Always on top".into()),
                    (CTX_COMMAND, 0, 0, 1, "Console".into()),
                ],
                vec![
                    (CTX_COMMAND, 0, 0, 0, "Play".into()),
                    (CTX_COMMAND, 0, 0, 1, "Stop".into()),
                ],
                vec![(CTX_COMMAND, 0, 0, 0, "Album List".into())],
                vec![(CTX_COMMAND, 0, 0, 0, "About".into())],
            ];
        });
    }

    /// `n` commands in one level, for the full menu's shot and the frame-time case.
    pub fn fake_menu_long(n: usize) {
        with(|h| {
            h.ctx_rows = (0..n)
                .map(|i| (CTX_COMMAND, 0, 0, i as i32, format!("Command {}", i + 1)))
                .collect();
        });
    }
    pub unsafe fn mdp_host_cfg_get(buf: *mut c_char, cap: i32) -> i32 {
        let s = with(|h| h.placement.clone());
        put(&s, buf, cap)
    }
    pub unsafe fn mdp_host_cfg_set(value: *const c_char) {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let v = unsafe { std::ffi::CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        with(|h| h.placement = v);
    }
    pub unsafe fn mdp_host_cfg_cursor_follows() -> i32 {
        with(|h| i32::from(h.cursor_follows))
    }
    pub unsafe fn mdp_host_layout_get(buf: *mut c_char, cap: i32) -> i32 {
        let s = with(|h| h.layout.clone());
        put(&s, buf, cap)
    }
    pub unsafe fn mdp_host_layout_set(value: *const c_char) {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let v = unsafe { std::ffi::CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            h.layout = v.clone();
            h.calls.push(format!("layout set {v}"));
        });
    }
    pub unsafe fn mdp_host_look_get(buf: *mut c_char, cap: i32) -> i32 {
        let s = with(|h| h.look.clone());
        put(&s, buf, cap)
    }
    pub unsafe fn mdp_host_look_set(value: *const c_char) {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let v = unsafe { std::ffi::CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            h.look = v.clone();
            h.calls.push(format!("look set {v}"));
        });
    }
    /// The shim's `copy_out`: cut to `cap - 1` bytes, as foobar2000's stored text is.
    pub unsafe fn mdp_host_view_get(buf: *mut c_char, cap: i32) -> i32 {
        let s = with(|h| h.view.clone());
        if buf.is_null() || cap <= 0 {
            return -1;
        }
        let n = s.len().min(cap as usize - 1);
        // SAFETY: the caller passes a writable buffer of `cap` bytes, and `n < cap`.
        unsafe {
            std::ptr::copy_nonoverlapping(s.as_ptr(), buf.cast::<u8>(), n);
            buf.cast::<u8>().add(n).write(0);
        }
        n as i32
    }
    pub unsafe fn mdp_host_view_set(value: *const c_char) {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let v = unsafe { std::ffi::CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            h.view = v.clone();
            h.calls.push(format!("view set {v}"));
        });
    }
    pub unsafe fn mdp_host_columns_get(buf: *mut c_char, cap: i32) -> i32 {
        let s = with(|h| h.columns.clone());
        put(&s, buf, cap)
    }
    pub unsafe fn mdp_host_columns_set(value: *const c_char) {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let v = unsafe { std::ffi::CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            h.columns = v.clone();
            h.calls.push(format!("columns set {v}"));
        });
    }
    /// Capture the whole selection or the focused row, and refuse streams.
    pub unsafe fn mdp_host_pl_field_begin(
        field: *const c_char,
        buf: *mut c_char,
        cap: i32,
        multiple: *mut i32,
    ) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string and a writable flag.
        let f = unsafe { std::ffi::CStr::from_ptr(field) }
            .to_string_lossy()
            .into_owned();
        let answer = with(|h| {
            let n = h.pl.len();
            let focus = usize::try_from(h.pl_focus).ok().filter(|&i| i < n);
            let sel = |i: usize| h.pl_selected.get(i).copied().unwrap_or(false);
            let items: Vec<usize> = match focus {
                Some(f) if sel(f) => (0..n).filter(|&i| sel(i)).collect(),
                Some(f) => vec![f],
                None => Vec::new(),
            };
            h.field_taken = None;
            if h.field_needs_properties {
                return Err(super::FIELD_NEEDS_PROPERTIES);
            }
            if items.iter().any(|i| h.fields_stream.contains(i)) {
                return Ok((Vec::new(), String::new(), false));
            }
            let vals: Vec<String> = items
                .iter()
                .map(|&i| {
                    h.fields
                        .get(&f)
                        .and_then(|v| v.get(i))
                        .cloned()
                        .unwrap_or_default()
                })
                .collect();
            let differ = vals.windows(2).any(|w| w[0] != w[1]);
            h.calls.push(format!("field begin {f} {items:?}"));
            if !items.is_empty() {
                h.field_taken = Some((f, items.clone()));
            }
            Ok((items, vals.first().cloned().unwrap_or_default(), differ))
        });
        let (items, value, differ) = match answer {
            Ok(answer) => answer,
            Err(reason) => return reason,
        };
        // SAFETY: as above.
        unsafe { *multiple = i32::from(differ) };
        let shown = if differ { "" } else { value.as_str() };
        if put(shown, buf, cap) < 0 {
            return -1;
        }
        items.len() as i32
    }
    pub unsafe fn mdp_host_pl_field_commit(value: *const c_char) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let v = unsafe { std::ffi::CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            let Some((f, items)) = h.field_taken.take() else {
                return -1;
            };
            if h.field_needs_properties {
                return super::FIELD_NEEDS_PROPERTIES;
            }
            if items.iter().any(|i| h.fields_stream.contains(i)) {
                return 0;
            }
            h.calls.push(format!("field commit {f} {items:?} {v}"));
            let col = h.fields.entry(f).or_default();
            for &i in &items {
                if h.fields_read_only.contains(&i) {
                    continue;
                }
                if col.len() <= i {
                    col.resize(i + 1, String::new());
                }
                col[i] = v.clone();
            }
            items.len() as i32
        })
    }
    pub unsafe fn mdp_host_pl_field_end() {
        with(|h| {
            if h.field_taken.take().is_some() {
                h.calls.push("field end".into());
            }
        });
    }
    pub unsafe fn mdp_host_profile_path(buf: *mut c_char, cap: i32) -> i32 {
        let path = with(|h| h.profile_path.clone());
        put(&path, buf, cap)
    }
    pub unsafe fn mdp_host_look_file_dialog(
        save: i32,
        _folder: *const c_char,
        buf: *mut c_char,
        cap: i32,
    ) -> i32 {
        let s = with(|h| {
            h.calls.push(format!("look file dialog {save}"));
            h.look_file.clone()
        });
        // As the shim's `copy_out`: a path too long for the buffer is cut, its length cap - 1.
        let b = s.as_bytes();
        let n = b.len().min((cap.max(1) - 1) as usize);
        // SAFETY: the caller passes a writable buffer of `cap` bytes.
        unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), buf.cast::<u8>(), n) };
        n as i32
    }
    pub unsafe fn mdp_host_layout_presets_get(buf: *mut c_char, cap: i32) -> i32 {
        let s = with(|h| h.layout_presets.clone());
        put(&s, buf, cap)
    }
    pub unsafe fn mdp_host_layout_presets_set(value: *const c_char) {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let v = unsafe { std::ffi::CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        with(|h| {
            h.layout_presets = v.clone();
            h.calls.push(format!("layout presets set {v}"));
        });
    }
    pub unsafe fn mdp_host_layout_file_dialog(save: i32, buf: *mut c_char, cap: i32) -> i32 {
        let (s, fails) = with(|h| {
            h.calls.push(format!("layout file dialog {save}"));
            (h.layout_file.clone(), h.layout_file_fails)
        });
        if fails {
            return -1;
        }
        let b = s.as_bytes();
        let n = b.len().min((cap.max(1) - 1) as usize);
        // SAFETY: the caller passes a writable buffer of `cap` bytes.
        unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), buf.cast::<u8>(), n) };
        n as i32
    }
    pub unsafe fn mdp_host_log(text: *const c_char) {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let t = unsafe { std::ffi::CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned();
        with(|h| h.calls.push(format!("log {t}")));
    }
    pub unsafe fn mdp_host_timing(text: *const c_char) {
        let trace = unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned();
        with(|h| h.calls.push(trace));
    }
}

#[cfg(test)]
mod tests {
    use super::fake;
    use super::*;

    fn calls() -> Vec<String> {
        fake::with(|h| h.calls.clone())
    }

    #[test]
    fn an_edits_answer_reads_minus_two_as_a_failure_not_a_lock() {
        // The shim answers a caught exception with -2 (D-085): never "locked".
        assert_eq!(edited(1), Edited::Done);
        assert_eq!(edited(0), Edited::Nothing);
        assert_eq!(edited(-1), Edited::Locked);
        assert_eq!(edited(-2), Edited::Failed);
        assert_eq!(edited(i32::MIN), Edited::Failed);
    }

    #[test]
    fn ctx_build_refuses_a_failed_row_read_or_an_unknown_kind() {
        fake::reset();
        fake::fake_menu();
        let (generation, rows) = ctx_build(false).expect("a menu");
        assert_eq!(generation, 1);
        assert_eq!(rows.len(), 19);
        assert_eq!(rows[0].kind, CtxKind::Command(0));
        assert_eq!(rows[3].kind, CtxKind::Popup);
        assert_eq!(rows[7].kind, CtxKind::Separator);
        assert!(rows[15].checked, "the checked fixture item");
        assert!(!rows[16].enabled, "the disabled one");
        assert_eq!(fake::with(|h| h.ctx_kept), Some(generation));

        // A row the shim refuses: no menu at all, and the one just built is released with its own
        // generation rather than left to be acted on by a stale request.
        fake::with(|h| h.ctx_row_fails = Some(4));
        assert_eq!(ctx_build(false), None);
        assert_eq!(
            fake::with(|h| h.ctx_kept),
            None,
            "the kept menu was released"
        );
        assert!(
            calls().iter().any(|c| c == "ctx_close 2"),
            "released by generation: {:?}",
            calls()
        );

        // An unknown kind, a negative command id and a negative depth are each refused.
        fake::with(|h| {
            h.ctx_row_fails = None;
            h.ctx_rows[0].0 = 7;
        });
        assert_eq!(ctx_build(false), None);
        fake::fake_menu();
        fake::with(|h| h.ctx_rows[0].3 = -1);
        assert_eq!(ctx_build(false), None, "a command with no id");
        fake::fake_menu();
        fake::with(|h| h.ctx_rows[1].1 = -1);
        assert_eq!(ctx_build(false), None, "a negative depth");

        // A failed build keeps nothing and is no menu; an empty one is an empty menu.
        fake::with(|h| h.ctx_build_fails = true);
        assert_eq!(ctx_build(false), None);
        fake::with(|h| {
            h.ctx_build_fails = false;
            h.ctx_rows.clear();
        });
        assert_eq!(ctx_build(true), Some((0, Vec::new())));
        assert!(
            calls().iter().any(|c| c == "ctx_build 1"),
            "the full menu was asked for: {:?}",
            calls()
        );
    }
}

#[cfg(test)]
mod main_icon_tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CopyIcon, IDI_APPLICATION, LoadIconW};

    #[test]
    fn the_tray_maker_owns_the_native_handle_until_the_toolkit_copies_it() {
        // SAFETY: the system icon is shared. CopyIcon gives us an owned duplicate.
        let handle = unsafe { CopyIcon(LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)) };
        let icon = MainIcon(NonZeroIsize::new(handle as isize).expect("owned icon"));
        std::thread::spawn(move || {
            // SAFETY: the icon is alive throughout the copy, and the duplicate belongs to us.
            let copy = unsafe { CopyIcon(icon.handle()) };
            assert!(!copy.is_null());
            drop(icon);
            assert_ne!(
                unsafe { DestroyIcon(copy) },
                0,
                "the duplicate is still valid"
            );
        })
        .join()
        .unwrap();
        // SAFETY: DestroyIcon rejects the stale handle without using it.
        assert_eq!(
            unsafe { DestroyIcon(handle) },
            0,
            "the original was released"
        );
        assert!(main_icon(16).is_none(), "the fake host provides no icon");
    }
}
