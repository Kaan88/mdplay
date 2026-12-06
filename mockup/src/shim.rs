//! A fake foobar2000: every `mdp_host_*` function of the C ABI (component/src/mdplay_abi.h),
//! answered from the made-up library in `data.rs`. mdplay's own `host.rs` is compiled unchanged
//! and links against these, so the real UI code runs as it would in the component. Playback is a
//! clock: a playing track's position is the time since it started. Main thread only.

use crate::data::{self, ALBUMS, Item};
use crate::host::{
    CELL_MAX, CTX_CHECKED, CTX_COMMAND, CTX_DISABLED, CTX_POPUP, CTX_SEPARATOR, EV_ART,
    EV_SELECTION, ROW_SCRIPTS_MAX,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, c_char};
use std::time::Instant;

pub struct Shim {
    pub items: Vec<Item>,
    pub selected: Vec<bool>,
    pub focus: i32,
    /// The item playing or paused, if any.
    pub playing: Option<usize>,
    pub paused: bool,
    /// The position when the clock last started, and when that was.
    base: f64,
    since: Instant,
    pub volume: f32,
    pub order: i32,
    covers: Vec<Vec<u8>>,
    art_next: u32,
    art: HashMap<u32, Option<(Vec<u8>, u32, u32)>>,
    ctx: Option<(u32, Vec<MenuRow>)>,
    ctx_gen: u32,
    cfg: String,
    layout: String,
    /// The look's text (D-024), empty until one is saved.
    look: String,
    events: Vec<(i32, f64)>,
}

/// One row of the fake playlist menu: kind, depth, flags, command id, label.
type MenuRow = (i32, i32, u32, i32, String);

const ORDERS: [&str; 7] = [
    "Default",
    "Repeat (playlist)",
    "Repeat (track)",
    "Random",
    "Shuffle (tracks)",
    "Shuffle (albums)",
    "Shuffle (folders)",
];

thread_local! {
    static SHIM: RefCell<Option<Shim>> = const { RefCell::new(None) };
}

/// Makes the fake: the playlist, the covers, and the long mix playing 13 minutes in, so the
/// window opens on something that moves.
pub fn install() {
    let items = data::playlist();
    let mix = items
        .iter()
        .position(|i| data::track(*i).secs > 3000)
        .unwrap_or(0);
    let mut selected = vec![false; items.len()];
    selected[mix] = true;
    let shim = Shim {
        selected,
        focus: mix as i32,
        playing: Some(mix),
        paused: false,
        base: 812.0,
        since: Instant::now(),
        volume: -6.0,
        order: 0,
        covers: (0..ALBUMS.len()).map(crate::covers::png).collect(),
        art_next: 1,
        art: HashMap::new(),
        ctx: None,
        ctx_gen: 0,
        cfg: String::new(),
        layout: String::new(),
        look: String::new(),
        events: Vec::new(),
        items,
    };
    SHIM.with(|s| *s.borrow_mut() = Some(shim));
}

pub fn with<R>(f: impl FnOnce(&mut Shim) -> R) -> R {
    SHIM.with(|s| {
        let mut g = s.borrow_mut();
        let shim = g.as_mut().expect("shim::install runs first");
        shim.advance();
        f(shim)
    })
}

/// The events the fake raised since the last call (foobar2000's callbacks, as the shim posts them).
pub fn take_events() -> Vec<(i32, f64)> {
    with(|s| std::mem::take(&mut s.events))
}

/// What is playing, for the mockup's own elements: the item, the position, the length, paused.
pub fn now_playing() -> Option<(Item, f64, f64, bool)> {
    with(|s| {
        let i = s.playing?;
        let item = *s.items.get(i)?;
        Some((item, s.position(), data::track(item).secs as f64, s.paused))
    })
}

/// The decoded cover of album `album`, full size (300 px).
pub fn cover_rgba(album: usize) -> Option<(Vec<u8>, u32, u32)> {
    (album < ALBUMS.len()).then(|| {
        (
            crate::covers::pixels(album),
            crate::covers::SIDE,
            crate::covers::SIDE,
        )
    })
}

/// Plays item `index` from the start, as a double click would.
pub fn play_item(index: usize) {
    with(|s| s.start(index));
}

impl Shim {
    fn position(&self) -> f64 {
        if self.playing.is_none() {
            0.0
        } else if self.paused {
            self.base
        } else {
            self.base + self.since.elapsed().as_secs_f64()
        }
    }

    fn start(&mut self, index: usize) {
        if index < self.items.len() {
            self.playing = Some(index);
            self.paused = false;
            self.base = 0.0;
            self.since = Instant::now();
            self.events.push((EV_SELECTION, 0.0));
        }
    }

    /// Moves to the next item when the playing one has ended.
    fn advance(&mut self) {
        let Some(i) = self.playing else { return };
        if self.paused {
            return;
        }
        let len = self
            .items
            .get(i)
            .map_or(0.0, |it| data::track(*it).secs as f64);
        if self.position() >= len {
            let next = if i + 1 < self.items.len() { i + 1 } else { 0 };
            self.start(next);
        }
    }

    fn step(&mut self, by: i64) {
        let n = self.items.len() as i64;
        if n == 0 {
            return;
        }
        let at = self.playing.map_or(0, |i| i as i64);
        self.start((at + by).rem_euclid(n) as usize);
    }

    fn cell(&self, item: usize, script: &str) -> String {
        let Some(it) = self.items.get(item).copied() else {
            return String::new();
        };
        let (al, tr) = (data::album(it), data::track(it));
        match script {
            "[%album artist%][ - %album%]" => format!("{} - {}", al.artist, al.title),
            "$if(%tracknumber%,[%discnumber%.]%tracknumber%)" => format!("{:02}", it.track + 1),
            "%title%[ '//' %track artist%]" => match tr.artist {
                Some(a) => format!("{} // {}", tr.title, a),
                None => tr.title.to_string(),
            },
            "[%length%]" => data::length(tr.secs),
            _ => tr.title.to_string(),
        }
    }

    fn group_key(&self, item: usize) -> Option<String> {
        let al = data::album(*self.items.get(item)?);
        Some(format!("{} - [{}] {}", al.artist, al.year, al.title))
    }

    fn menu(full: bool) -> Vec<MenuRow> {
        let c = |depth, id, label: &str| (CTX_COMMAND, depth, 0, id, label.to_string());
        let p = |depth, label: &str| (CTX_POPUP, depth, 0, 0, label.to_string());
        let s = |depth| (CTX_SEPARATOR, depth, 0, 0, String::new());
        let mut rows = vec![
            c(0, 1, "Play"),
            s(0),
            c(0, 2, "Remove\tDel"),
            c(0, 3, "Crop"),
            p(0, "Sort"),
            c(1, 10, "Sort by artist"),
            c(1, 11, "Sort by album"),
            c(1, 12, "Sort by track number"),
            c(1, 13, "Sort by title"),
            s(1),
            c(1, 14, "Randomize"),
            c(1, 15, "Reverse"),
            p(0, "Edit other"),
            c(1, 20, "Cut\tCtrl+X"),
            c(1, 21, "Copy\tCtrl+C"),
            (CTX_COMMAND, 1, CTX_DISABLED, 22, "Paste\tCtrl+V".into()),
            s(0),
            c(0, 30, "Add to playback queue"),
            p(0, "Convert"),
            c(1, 40, "Quick convert"),
            c(1, 41, "Convert..."),
            p(0, "File operations"),
            c(1, 50, "Copy to..."),
            c(1, 51, "Move to..."),
            c(1, 52, "Rename to..."),
            p(0, "Utilities"),
            p(1, "ReplayGain"),
            c(2, 60, "Scan per-file track gain"),
            c(2, 61, "Scan selection as albums (by tags)"),
            s(2),
            c(2, 62, "Remove ReplayGain info from files"),
            c(1, 63, "Reload info"),
            (
                CTX_COMMAND,
                1,
                CTX_CHECKED,
                64,
                "Optimize file layout".into(),
            ),
            s(0),
            c(0, 70, "Properties\tAlt+Enter"),
        ];
        if full {
            rows.insert(17, c(0, 80, "Open containing folder"));
        }
        rows
    }
}

fn put(text: &str, buf: *mut c_char, cap: i32) -> i32 {
    let b = text.as_bytes();
    if buf.is_null() || cap <= 0 || b.len() + 1 > cap as usize {
        return -1;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(b.as_ptr(), buf.cast::<u8>(), b.len());
        buf.cast::<u8>().add(b.len()).write(0);
    }
    b.len() as i32
}

/// The longest prefix of `b` within `max` bytes that ends on a character boundary.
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

unsafe fn text_of(p: *const c_char) -> Option<String> {
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

// ---- the C ABI ----
// SAFETY (all below): called only by host.rs's wrappers, with the buffers and sizes it passes.

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pb_command(cmd: i32) {
    with(|s| match cmd {
        crate::host::PB_STOP => {
            s.playing = None;
            s.paused = false;
            s.base = 0.0;
        }
        crate::host::PB_PLAY => match s.playing {
            Some(_) if s.paused => {
                s.paused = false;
                s.since = Instant::now();
            }
            Some(i) => s.start(i),
            None => {
                let at = usize::try_from(s.focus).unwrap_or(0);
                s.start(at);
            }
        },
        crate::host::PB_PAUSE => {
            if s.playing.is_some() {
                if s.paused {
                    s.paused = false;
                    s.since = Instant::now();
                } else {
                    s.base = s.position();
                    s.paused = true;
                }
            }
        }
        crate::host::PB_PREV => s.step(-1),
        crate::host::PB_NEXT => s.step(1),
        crate::host::PB_RANDOM => {
            let n = s.items.len().max(1) as u128;
            // Any item but the one playing; the clock's nanoseconds are random enough here.
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let r = (nanos ^ 0x9e37_79b9) % n;
            s.start(r as usize);
        }
        _ => {}
    });
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pb_state() -> i32 {
    with(|s| match s.playing {
        Some(_) => 1 | 4 | if s.paused { 2 } else { 0 },
        None => 0,
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pb_position() -> f64 {
    with(|s| s.position())
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pb_length() -> f64 {
    with(|s| {
        s.playing
            .and_then(|i| s.items.get(i))
            .map_or(0.0, |it| data::track(*it).secs as f64)
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pb_seek(seconds: f64) {
    with(|s| {
        if s.playing.is_some() && seconds.is_finite() {
            s.base = seconds.max(0.0);
            s.since = Instant::now();
        }
    });
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_volume_get() -> f32 {
    with(|s| s.volume)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_volume_set(db: f32) {
    with(|s| s.volume = db.clamp(-100.0, 0.0));
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_order_count() -> i32 {
    ORDERS.len() as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_order_name(index: i32, buf: *mut c_char, cap: i32) -> i32 {
    usize::try_from(index)
        .ok()
        .and_then(|i| ORDERS.get(i))
        .map_or(-1, |n| put(n, buf, cap))
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_order_get() -> i32 {
    with(|s| s.order)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_order_set(index: i32) {
    with(|s| s.order = index);
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_format_playing(
    script: *const c_char,
    buf: *mut c_char,
    cap: i32,
) -> i32 {
    let script = unsafe { text_of(script) }.unwrap_or_default();
    let text = with(|s| {
        let i = s.playing?;
        let it = *s.items.get(i)?;
        let (al, tr) = (data::album(it), data::track(it));
        Some(if script == crate::ui::STATUS_PLAYING {
            format!(
                "FLAC | {} kbps | 44100 Hz | stereo | {} / {}",
                880 + (it.track as u32 * 37) % 200,
                crate::ui::fmt_time(s.position()),
                data::length(tr.secs)
            )
        } else {
            format!("{} - {}", tr.artist.unwrap_or(al.artist), tr.title)
        })
    });
    text.map_or(-1, |t| put(&t, buf, cap))
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_count() -> i32 {
    with(|s| s.items.len() as i32)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_focus() -> i32 {
    with(|s| s.focus)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_playing() -> i32 {
    with(|s| s.playing.map_or(-1, |i| i as i32))
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_format_row(
    index: i32,
    scripts: *const *const c_char,
    count: i32,
    buf: *mut c_char,
    cap: i32,
) -> i32 {
    if scripts.is_null() || buf.is_null() || count < 1 || count as usize > ROW_SCRIPTS_MAX {
        return -1;
    }
    let Ok(item) = usize::try_from(index) else {
        return -1;
    };
    let texts = with(|s| {
        (item < s.items.len()).then(|| {
            (0..count as usize)
                .map(|k| {
                    let script = unsafe { text_of(*scripts.add(k)) }.unwrap_or_default();
                    s.cell(item, &script)
                })
                .collect::<Vec<_>>()
        })
    });
    let Some(texts) = texts else { return -1 };
    let (buf, cap) = (buf.cast::<u8>(), cap.max(0) as usize);
    let mut at = 0usize;
    for (k, t) in texts.iter().enumerate() {
        let room = cap
            .saturating_sub(at)
            .saturating_sub(texts.len() - k)
            .min(CELL_MAX - 1);
        let n = utf8_cut(t.as_bytes(), room);
        if at + n >= cap {
            return -1;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(t.as_ptr(), buf.add(at), n);
            buf.add(at + n).write(0);
        }
        at += n + 1;
    }
    at as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_groups(
    _script: *const c_char,
    starts: *mut i32,
    blank: *mut u8,
    cap: i32,
) -> i32 {
    let v: Vec<i32> = with(|s| {
        (0..s.items.len())
            .filter(|i| *i == 0 || s.items[*i].album != s.items[i - 1].album)
            .map(|i| i as i32)
            .collect()
    });
    if cap > 0 {
        for (k, st) in v.iter().take(cap as usize).enumerate() {
            // Every mockup album is tagged: no blank group (D-058).
            unsafe {
                if !starts.is_null() {
                    starts.add(k).write(*st);
                }
                if !blank.is_null() {
                    blank.add(k).write(0);
                }
            }
        }
    }
    v.len() as i32
}
/// The mockup does not sort (D-058): its playlist is fixed data. Answers "nothing to sort".
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_sort(_script: *const c_char, _descending: i32) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_group_text(
    index: i32,
    _script: *const c_char,
    buf: *mut c_char,
    cap: i32,
) -> i32 {
    let key = usize::try_from(index)
        .ok()
        .and_then(|i| with(|s| s.group_key(i)));
    let Some(key) = key else { return -1 };
    if buf.is_null() || cap <= 0 {
        return -1;
    }
    let n = utf8_cut(key.as_bytes(), cap as usize - 1);
    unsafe {
        std::ptr::copy_nonoverlapping(key.as_ptr(), buf.cast::<u8>(), n);
        buf.cast::<u8>().add(n).write(0);
    }
    n as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_selection(
    first: i32,
    buf: *mut u8,
    cap: i32,
    selected: *mut u8,
) -> i32 {
    with(|s| {
        let first = usize::try_from(first).unwrap_or(0);
        if !selected.is_null() {
            let focused_selected = s.selected.get(s.focus as usize) == Some(&true);
            let singleton =
                focused_selected && s.selected.iter().filter(|&&on| on).take(2).count() == 1;
            unsafe { selected.write(u8::from(singleton)) };
        }
        for i in 0..usize::try_from(cap).unwrap_or(0) {
            let on = s.selected.get(first + i).copied().unwrap_or(false);
            unsafe { buf.add(i).write(u8::from(on)) };
        }
        s.items.len() as i32
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_selection_mask(words: *mut u64, cap: i32) -> i32 {
    with(|s| {
        let cap = usize::try_from(cap).unwrap_or(0);
        if cap >= s.items.len().div_ceil(64) {
            let mask = unsafe { std::slice::from_raw_parts_mut(words, cap) };
            mask.fill(0);
            for (i, &selected) in s.selected.iter().take(s.items.len()).enumerate() {
                mask[i / 64] |= u64::from(selected) << (i % 64);
            }
        }
        s.items.len() as i32
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_select(index: i32) {
    with(|s| {
        if let Ok(i) = usize::try_from(index)
            && i < s.items.len()
        {
            s.selected.iter_mut().for_each(|x| *x = false);
            s.selected[i] = true;
            s.focus = index;
            s.events.push((EV_SELECTION, 0.0));
        }
    });
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_select_range(first: i32, count: i32, focus: i32) {
    with(|s| {
        let (Ok(start), Ok(len)) = (usize::try_from(first), usize::try_from(count)) else {
            return;
        };
        if len == 0 || start >= s.selected.len() {
            return;
        }
        let range = start..start + len.min(s.selected.len() - start);
        for (i, selected) in s.selected.iter_mut().enumerate() {
            *selected = range.contains(&i);
        }
        s.focus = if usize::try_from(focus).is_ok_and(|i| range.contains(&i)) {
            focus
        } else {
            first
        };
        s.events.push((EV_SELECTION, 0.0));
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_play(index: i32) {
    if let Ok(i) = usize::try_from(index) {
        play_item(i);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_context_select(first: i32, count: i32) {
    with(|s| {
        let (f, n) = (first.max(0) as usize, count.max(0) as usize);
        for (i, x) in s.selected.iter_mut().enumerate() {
            *x = i >= f && i < f + n;
        }
        if n > 0 {
            s.focus = first;
        }
        s.events.push((EV_SELECTION, 0.0));
    });
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_ctx_build(view: i32, generation: *mut u32) -> i32 {
    with(|s| {
        s.ctx_gen = s.ctx_gen.wrapping_add(1).max(1);
        let rows = Shim::menu(view == crate::host::CTX_FULL);
        let n = rows.len() as i32;
        s.ctx = Some((s.ctx_gen, rows));
        if !generation.is_null() {
            unsafe { generation.write(s.ctx_gen) };
        }
        n
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_ctx_row(
    i: i32,
    kind: *mut i32,
    depth: *mut i32,
    flags: *mut u32,
    id: *mut i32,
    label: *mut c_char,
    cap: i32,
) -> i32 {
    let row = with(|s| {
        let (_, rows) = s.ctx.as_ref()?;
        rows.get(usize::try_from(i).ok()?).cloned()
    });
    let Some((k, d, f, c, text)) = row else {
        return -1;
    };
    if label.is_null() || cap <= 0 {
        return -1;
    }
    let n = utf8_cut(text.as_bytes(), cap as usize - 1);
    unsafe {
        kind.write(k);
        depth.write(d);
        flags.write(f);
        id.write(c);
        std::ptr::copy_nonoverlapping(text.as_ptr(), label.cast::<u8>(), n);
    }
    n as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_ctx_run(generation: u32, id: i32) -> i32 {
    with(|s| {
        let Some((g, _)) = &s.ctx else { return 0 };
        if *g != generation {
            return 0;
        }
        s.ctx = None;
        if id == 1 {
            let first = s.selected.iter().position(|x| *x);
            if let Some(i) = first {
                s.start(i);
            }
        }
        1
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_ctx_close(generation: u32) {
    with(|s| {
        if s.ctx.as_ref().is_some_and(|(g, _)| *g == generation) {
            s.ctx = None;
        }
    });
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_art_request(item: i32, size: i32) -> i32 {
    with(|s| {
        let Ok(item) = usize::try_from(item) else {
            return 0;
        };
        if size < 1 || size as u32 > crate::host::ART_SIZE_MAX || item >= s.items.len() {
            return 0;
        }
        let id = s.art_next;
        s.art_next += 1;
        let album = s.items[item].album;
        let decoded = s
            .covers
            .get(album)
            .and_then(|b| crate::art::decode(b, size as u32));
        s.art.insert(id, decoded);
        s.events.push((EV_ART, 0.0));
        id as i32
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_art_take(
    id: i32,
    rgba: *mut u8,
    cap: i32,
    out_w: *mut i32,
    out_h: *mut i32,
) -> i32 {
    if rgba.is_null() || out_w.is_null() || out_h.is_null() || cap <= 0 {
        return -1;
    }
    with(|s| {
        let Ok(id) = u32::try_from(id) else { return -1 };
        let Some(found) = s.art.get(&id) else {
            return -1;
        };
        let Some((px, w, h)) = found else {
            s.art.remove(&id);
            return 0;
        };
        if px.len() > cap as usize {
            return -3;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(px.as_ptr(), rgba, px.len());
            out_w.write(*w as i32);
            out_h.write(*h as i32);
        }
        s.art.remove(&id);
        1
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_art_cancel_all() {
    with(|s| s.art.clear());
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_cmd(cmd: i32) {
    if cmd == crate::host::CMD_EXIT {
        crate::quit();
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_key(_vk: u32) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_cfg_get(buf: *mut c_char, cap: i32) -> i32 {
    let v = with(|s| s.cfg.clone());
    if v.is_empty() { -1 } else { put(&v, buf, cap) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_cfg_set(value: *const c_char) {
    let v = unsafe { text_of(value) }.unwrap_or_default();
    with(|s| s.cfg = v);
}
/// foobar2000's "cursor follows playback" (D-050): the mockup has no Preferences, so it is off
/// unless the environment asks for it (`MDPLAY_CURSOR_FOLLOWS=1`), which is how it is seen by eye.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_cfg_cursor_follows() -> i32 {
    i32::from(std::env::var_os("MDPLAY_CURSOR_FOLLOWS").is_some_and(|v| v == "1"))
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_layout_get(buf: *mut c_char, cap: i32) -> i32 {
    let v = with(|s| s.layout.clone());
    if v.is_empty() { -1 } else { put(&v, buf, cap) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_layout_set(value: *const c_char) {
    let v = unsafe { text_of(value) }.unwrap_or_default();
    with(|s| s.layout = v);
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_look_get(buf: *mut c_char, cap: i32) -> i32 {
    let v = with(|s| s.look.clone());
    if v.is_empty() { -1 } else { put(&v, buf, cap) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_look_set(value: *const c_char) {
    let v = unsafe { text_of(value) }.unwrap_or_default();
    with(|s| s.look = v);
}
/// The playlist view's choices (D-058): not kept by the mockup, so every run starts grouped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_view_get(buf: *mut c_char, cap: i32) -> i32 {
    if buf.is_null() || cap <= 0 {
        return -1;
    }
    unsafe { buf.write(0) };
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_view_set(_value: *const c_char) {}
/// The column model (D-180): not kept by the mockup, so every run shows the stock columns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_columns_get(buf: *mut c_char, cap: i32) -> i32 {
    if buf.is_null() || cap <= 0 {
        return -1;
    }
    unsafe { buf.write(0) };
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_columns_set(_value: *const c_char) {}
/// F2's tag edit (D-182): the mockup has no tags to write, so nothing is taken.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_field_begin(
    _field: *const c_char,
    buf: *mut c_char,
    cap: i32,
    multiple: *mut i32,
) -> i32 {
    if buf.is_null() || cap <= 0 || multiple.is_null() {
        return -1;
    }
    unsafe {
        buf.write(0);
        multiple.write(0);
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_field_commit(_value: *const c_char) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_pl_field_end() {}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_host_log(text: *const c_char) {
    if let Some(t) = unsafe { text_of(text) } {
        eprintln!("{t}");
    }
}

#[cfg(test)]
mod selection_tests {
    use super::*;

    #[test]
    fn a_range_is_clipped_to_the_playlist_and_never_focuses_outside_it() {
        install();
        with(|s| s.selected = vec![false; 6]);
        unsafe { mdp_host_pl_select_range(3, i32::MAX, 2) };
        with(|s| {
            assert_eq!(s.selected, [false, false, false, true, true, true]);
            assert_eq!(s.focus, 3, "out-of-range focus falls back to first");
        });
        assert_eq!(take_events(), [(EV_SELECTION, 0.0)]);
        unsafe { mdp_host_pl_select_range(3, 2, 4) };
        assert_eq!(with(|s| s.focus), 4, "in-range focus is kept");
    }

    #[test]
    fn invalid_ranges_keep_the_selection_and_focus_and_post_no_event() {
        install();
        let before = with(|s| (s.selected.clone(), s.focus));
        for (first, count) in [(before.0.len() as i32, 1), (-1, 2), (0, 0), (0, -1)] {
            unsafe { mdp_host_pl_select_range(first, count, 0) };
            assert_eq!(with(|s| (s.selected.clone(), s.focus)), before);
            assert!(take_events().is_empty());
        }
    }
}
