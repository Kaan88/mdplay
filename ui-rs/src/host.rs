//! The shim's C ABI (component/src/mdplay_abi.h) as safe wrappers. Main thread only.

use std::ffi::{CString, c_char};

#[cfg(test)]
use fake::*;

#[cfg(not(test))]
unsafe extern "C" {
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
    fn mdp_host_pl_count() -> i32;
    fn mdp_host_pl_focus() -> i32;
    fn mdp_host_pl_playing() -> i32;
    fn mdp_host_pl_format_item(
        script: *const c_char,
        index: i32,
        buf: *mut c_char,
        cap: i32,
    ) -> i32;
    fn mdp_host_pl_selection(first: i32, buf: *mut u8, cap: i32) -> i32;
    fn mdp_host_pl_select(index: i32);
    fn mdp_host_pl_play(index: i32);
    fn mdp_host_cmd(cmd: i32);
    fn mdp_host_key(vk: u32) -> i32;
    fn mdp_host_cfg_get(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_cfg_set(value: *const c_char);
    // The layout text (D-015), its own cfg_var, separate from the placement above.
    fn mdp_host_layout_get(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_layout_set(value: *const c_char);
    fn mdp_host_log(text: *const c_char);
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

/// The active playlist's items changed: re-read and re-format the rows.
pub const EV_PLAYLIST: i32 = 8;
/// The active playlist's selection or focus changed: re-read, keep the formatted rows.
pub const EV_SELECTION: i32 = 9;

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
/// `script` formatted with item `index` of the active playlist as its context; None when there is
/// no such item.
pub fn pl_format_item(script: &str, index: usize) -> Option<String> {
    let s = c(script);
    let i = i32::try_from(index).ok()?;
    read(|b, cap| unsafe { mdp_host_pl_format_item(s.as_ptr(), i, b, cap) })
}
/// One byte per item, 1 selected / 0 not, for `count` items from `first`, with the active
/// playlist's item count the shim reports after the read. `None` when the shim could not read it:
/// the caller keeps what it had, so a failure cannot be mistaken for an empty playlist.
pub fn pl_selection(first: usize, count: usize) -> Option<(usize, Vec<bool>)> {
    let mut buf = vec![0u8; count];
    let first = i32::try_from(first).ok()?;
    let cap = i32::try_from(count).ok()?;
    let n = unsafe { mdp_host_pl_selection(first, buf.as_mut_ptr(), cap) };
    let total = usize::try_from(n).ok()?;
    Some((total, buf.into_iter().map(|b| b != 0).collect()))
}
/// Selects item `index` alone, focuses it and makes foobar2000 show it.
pub fn pl_select(index: usize) {
    if let Ok(i) = i32::try_from(index) {
        unsafe { mdp_host_pl_select(i) }
    }
}
/// Plays item `index` through foobar2000's own default action.
pub fn pl_play(index: usize) {
    if let Ok(i) = i32::try_from(index) {
        unsafe { mdp_host_pl_play(i) }
    }
}
pub fn cmd(cmd: i32) {
    unsafe { mdp_host_cmd(cmd) }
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
pub fn log(text: &str) {
    let s = c(text);
    unsafe { mdp_host_log(s.as_ptr()) }
}

/// The shim replaced by plain state, so the UI can be tested with no foobar2000 and no window. The
/// functions have the shim's names and signatures, so a change to the C ABI that is not mirrored
/// in the wrappers above fails to compile under test. State is per test thread.
#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct Host {
        /// Bits as `mdp_host_pb_state`: 1 playing, 2 paused, 4 seekable.
        pub state: i32,
        pub position: f64,
        pub length: f64,
        pub volume: f32,
        pub orders: Vec<String>,
        pub order: i32,
        /// What `format_playing` answers for the status script and for the title script.
        pub status_text: String,
        pub title_text: String,
        /// The active playlist: one already-formatted title per item, and its selection, focus and
        /// playing item. A `pl_*` call records itself in `calls`.
        pub pl: Vec<String>,
        pub pl_selected: Vec<bool>,
        pub pl_focus: i32,
        pub pl_playing: i32,
        /// Makes `pl_selection` answer -1, as the shim does when the read throws.
        pub pl_sel_fails: bool,
        /// Keys the shortcut manager "handles".
        pub handled_keys: Vec<u32>,
        pub placement: String,
        /// The layout text foobar2000 has stored.
        pub layout: String,
        /// Everything the UI asked of the host, as readable strings.
        pub calls: Vec<String>,
    }

    /// A stopped player with three playback orders and an empty active playlist.
    fn fresh() -> Host {
        Host {
            volume: -20.0,
            orders: vec!["Default".into(), "Repeat".into(), "Random".into()],
            pl_focus: -1,
            pl_playing: -1,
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
            let t = if script == crate::ui::STATUS_PLAYING {
                h.status_text.clone()
            } else {
                h.title_text.clone()
            };
            (h.state & 1 != 0, t)
        });
        if playing { put(&text, buf, cap) } else { -1 }
    }
    pub unsafe fn mdp_host_cmd(cmd: i32) {
        with(|h| h.calls.push(format!("cmd {cmd}")));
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
    pub unsafe fn mdp_host_pl_format_item(
        script: *const c_char,
        index: i32,
        buf: *mut c_char,
        cap: i32,
    ) -> i32 {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let script = unsafe { std::ffi::CStr::from_ptr(script) }
            .to_string_lossy()
            .into_owned();
        let text = with(|h| {
            h.calls.push(format!("pl_format {script} {index}"));
            usize::try_from(index)
                .ok()
                .and_then(|i| h.pl.get(i))
                .cloned()
        });
        text.map_or(-1, |t| put(&t, buf, cap))
    }
    pub unsafe fn mdp_host_pl_selection(first: i32, buf: *mut u8, cap: i32) -> i32 {
        with(|h| {
            let first = usize::try_from(first).unwrap_or(0);
            let cap = usize::try_from(cap).unwrap_or(0);
            h.calls.push(format!("pl_sel {first} {cap}"));
            // What the shim answers when the SDK call throws: the caller must not read that as
            // an empty playlist.
            if h.pl_sel_fails {
                return -1;
            }
            for i in 0..cap {
                let on = h.pl_selected.get(first + i).copied().unwrap_or(false);
                // SAFETY: the caller passes a writable buffer of `cap` bytes.
                unsafe { buf.add(i).write(u8::from(on)) };
            }
            h.pl.len() as i32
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
    pub unsafe fn mdp_host_key(vk: u32) -> i32 {
        with(|h| {
            h.calls.push(format!("key {vk:#x}"));
            i32::from(h.handled_keys.contains(&vk))
        })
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
    pub unsafe fn mdp_host_log(text: *const c_char) {
        // SAFETY: the wrapper passes a NUL-terminated string.
        let t = unsafe { std::ffi::CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned();
        with(|h| h.calls.push(format!("log {t}")));
    }
}
