//! The Album art and Now playing panes (D-076): the layout's `album-art` and `now-playing` slots,
//! drawn by mdplay in the prototype's `.art` and `.np` shapes.
//!
//! Both read foobar2000 only on its events: a new track, a stop, a pause, a selection or focus
//! change, a tag write, the art worker's answer. The Now playing pane's time line is read again on
//! foobar2000's own once-a-second playback time, and only while the pane shows and a track plays;
//! nothing here has a timer, so a stopped, paused or hidden window costs nothing. A cover is asked
//! of the shim's art worker (`mdp_host_art_request_track`, D-021's fetch and decode off the main
//! thread) when the track changes, when the pane grows past the size it was asked at, and when the
//! window is activated again, so a cover changed on disk shows then (D-077).

use super::*;
use crate::ctxmenu::{Entry, Level, Node as MenuNode};
use crate::host::{ArtTrack, Taken};
use crate::look::{ART_COLUMN_DEFAULT, ArtFollows};
use mdshared_text::image::Image;
use mdshared_ui::picture::Picture;
use std::cell::RefCell;
use std::ffi::CStr;

pub const ART_ELEMENT: &str = "album-art";
pub const NOW_ELEMENT: &str = "now-playing";

/// A track's identity: its album, a tab, its file. The album part says which covers may stand in
/// for each other while the next is on its way, and when the accent is read again (D-077).
pub(super) const KEY_SCRIPT: &str =
    "$replace([%album artist%]|[%album%],$char(9), )$char(9)%path%|%subsong%";
const KEY_ROW: &CStr = c"$replace([%album artist%]|[%album%],$char(9), )$char(9)%path%|%subsong%";
/// How long the window must have been in the background before its activation reads the
/// covers on screen again (D-079): an Alt+Tab there and back reads nothing.
pub const AWAY_REREAD: std::time::Duration = std::time::Duration::from_secs(5);
/// The Album art pane's caption: the album, a tab, its artist.
pub(super) const CAPTION_SCRIPT: &str =
    "$replace([%album%],$char(9), )$char(9)$replace([%album artist%],$char(9), )";
const CAPTION_ROW: &CStr =
    c"$replace([%album%],$char(9), )$char(9)$replace([%album artist%],$char(9), )";
/// The Now playing pane's lines that change with the track: title, artist, and the album with
/// its date and genre.
pub const NOW_SCRIPT: &str = "$replace(%title%,$char(9), )$char(9)$replace([%artist%],$char(9), )\
$char(9)$replace([%album%][  ·  %date%][  ·  %genre%],$char(9), )";
/// Its lines that move while a track plays: the stream (codec, bitrate, rate, channels) and the
/// time with the track's place on its album. Read again every second while the pane shows.
pub const LIVE_SCRIPT: &str = "[%codec%][  ·  %bitrate% kbps][  ·  %samplerate% Hz][  ·  %channels%]\
$char(9)%playback_time%[ / %length%][  ·  Track %tracknumber%[ of %totaltracks%]]";

/// The prototype's `.art`: 16 px in, a square cover, 12 px, then the album and its artist.
const ART_PAD: f32 = 16.0;
const ART_GAP: f32 = 12.0;
const CAPTION_H: f32 = 36.0;
/// The prototype's `.np`: 14 px down, 16 px in, a 110 px cover, 16 px to the text.
const NOW_PAD_X: f32 = 16.0;
const NOW_PAD_Y: f32 = 14.0;
const NOW_COVER: f32 = 110.0;
const NOW_GAP: f32 = 16.0;
/// The text beside the cover is never squeezed below this; the cover goes first.
const NOW_TEXT_MIN: f32 = 140.0;
/// The size a cover is asked at for the accent alone (no pane shows it).
const ACCENT_SIZE: u32 = 64;
/// Sizes are asked in steps of this many device px, so a pane being resized asks a few times,
/// not at every pixel.
const SIZE_STEP: u32 = 64;

/// The prototype's `.art .big` shadow (`0 4px 16px 60%, 0 1px 3px 40%`) and `.np img`'s
/// (`0 3px 12px 60%`), times the look's strength.
const ART_SHADOW: [Shade; 2] = [
    Shade::new(0.0, 4.0, 16.0, 0.6),
    Shade::new(0.0, 1.0, 3.0, 0.4),
];
const NOW_SHADOW: [Shade; 1] = [Shade::new(0.0, 3.0, 12.0, 0.6)];

/// Layout menu and pane menu commands (`ui/edit.rs`'s simple ones are under 0x20, its element
/// ones at 0x10000 and up).
pub const CMD_FOLLOW_PLAYING: u32 = 0x100;
pub const CMD_FOLLOW_SELECTION: u32 = 0x101;
pub const CMD_COLUMN_OFF: u32 = 0x110;
/// The cover column's sizes the menu offers, logical px: Small, Medium (the default), Large.
pub const COLUMN_SIZES: [(u16, &str); 3] = [
    (64, "Small"),
    (ART_COLUMN_DEFAULT, "Medium"),
    (128, "Large"),
];
pub const CMD_COLUMN_SIZE: u32 = 0x111;

/// Whether a layout or pane menu command is one of these.
pub fn is_pane_cmd(id: u32) -> bool {
    (CMD_FOLLOW_PLAYING..CMD_COLUMN_SIZE + COLUMN_SIZES.len() as u32).contains(&id)
}

/// A cover as a pane holds it: the picture (shared `Picture`, which owns the only copy of the
/// pixels and keeps them prepared at the size last drawn), its size, the accent it gives, and a
/// sum of its pixels so an answer with the same bytes changes nothing. `pic` is None once the
/// pixels were let go (no pane shows them): the accent stays.
pub struct Held {
    pic: Option<RefCell<Picture>>,
    pub w: u32,
    pub h: u32,
    accent: Option<Rgb>,
    sum: u64,
}

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Held")
            .field("w", &self.w)
            .field("h", &self.h)
            .field("pixels", &self.pic.is_some())
            .finish()
    }
}

impl PartialEq for Held {
    fn eq(&self, o: &Held) -> bool {
        (self.w, self.h, self.sum, self.pic.is_some()) == (o.w, o.h, o.sum, o.pic.is_some())
    }
}

impl Eq for Held {}

impl Held {
    /// Draws the picture into `dst` (prepared once at that size, blitted after).
    fn draw(&self, p: &mut Painter, dst: Rect, radius: f32) {
        if let Some(pic) = &self.pic {
            pic.borrow_mut().draw(p, dst, radius, 1.0);
        }
    }
}

/// A sum of a picture's bytes, to tell an answer with the same pixels from a new one.
fn pixel_sum(rgba: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    rgba.hash(&mut h);
    h.finish()
}

/// The album part of a track's key (`KEY_*`: the album, a tab, the file): what a cover is kept
/// across while the next track's is on its way.
fn album_of(key: &str) -> &str {
    key.split_once('\t').map_or(key, |(a, _)| a)
}

/// One job asked of the shim: its id, the track, the size, and whether it answers a re-read.
type Job = (u32, String, u32, bool);

/// One track's cover as a pane holds it: the track it is about now (`KEY_*`), what the worker
/// last answered and for which track, and the jobs on their way.
#[derive(Default)]
pub struct TrackArt {
    /// The track it is about now; None when there is none (stopped, nothing focused).
    key: Option<String>,
    /// The last answer: the track it was for, and its cover or None for "no art".
    held: Option<(String, Option<Held>)>,
    /// The device size `held` was asked at.
    held_size: u32,
    /// Jobs asked and not answered.
    pending: Vec<Job>,
    /// Ask again even for the track held (a new track's start, the window activated again).
    reread: bool,
    /// Whether a pane shows these pixels: without one, an answer keeps only its accent.
    keep_pixels: bool,
    /// The buffer the answers are read into; let go once no job is on its way.
    scratch: Vec<u8>,
}

/// What a pane draws for a track's cover.
#[derive(Debug, PartialEq, Eq)]
pub enum Shown<'a> {
    Art(&'a Held),
    /// The track has no cover (or none the worker could read).
    NoArt,
    /// Nothing to show yet: the first question is on its way.
    Waiting,
}

impl TrackArt {
    /// The track it is about from now on. The cover held stays until the new one's answer comes
    /// (drawn meanwhile only for a track of the same album); with no track it is let go.
    pub fn set_key(&mut self, key: Option<String>) {
        if key.is_none() {
            self.held = None;
            self.held_size = 0;
        }
        self.key = key;
    }

    /// The next `ask` asks again for the track held: a cover changed on disk shows (D-077).
    /// A job for the track already on its way is that fresh answer, so nothing more is asked.
    pub fn reread(&mut self) {
        let key = self.key.as_deref();
        if !self.pending.iter().any(|j| Some(j.1.as_str()) == key) {
            self.reread = true;
        }
    }

    /// Whether the pixels are wanted (a pane shows them). When not, they are let go now and any
    /// answer keeps only its accent: the memory of a 512 px cover is not held for nothing.
    pub fn keep_pixels(&mut self, keep: bool) {
        self.keep_pixels = keep;
        if !keep && let Some((_, Some(h))) = &mut self.held {
            h.pic = None;
        }
    }

    /// Asks the shim for the cover at `size` device px when the track has none held (its pixels
    /// when a pane wants them), one of a smaller size, or a re-read is due, and nothing that would
    /// do is already on its way. True when a job was asked.
    pub fn ask(&mut self, which: ArtTrack, size: u32) -> bool {
        let Some(key) = self.key.clone() else {
            return false;
        };
        let size = size.clamp(1, host::ART_SIZE_MAX);
        let held_ok = self.held.as_ref().is_some_and(|(k, a)| {
            *k == key
                && match a {
                    None => true,
                    Some(h) => self.held_size >= size && (h.pic.is_some() || !self.keep_pixels),
                }
        });
        if held_ok && !self.reread {
            return false;
        }
        if self.pending.iter().any(|j| j.1 == key && j.2 >= size) {
            return false;
        }
        let reread = std::mem::take(&mut self.reread);
        match host::art_request_track(which, size) {
            Some(id) => {
                self.pending.push((id, key, size, reread));
                true
            }
            None => {
                self.reread = reread;
                false
            }
        }
    }

    /// Takes every answer that is in (`MDP_EV_ART`). Dropped: an answer for a track it is no
    /// longer about, and one smaller than the cover held for the same track unless it answers a
    /// re-read (the worker runs the newest job first, so a smaller, older one can come last).
    /// An answer with the same pixels as the held cover changes nothing. True when what is drawn
    /// (or the accent it gives) changed.
    pub fn take(&mut self) -> bool {
        let mut changed = false;
        let mut still = Vec::new();
        for (id, key, size, reread) in std::mem::take(&mut self.pending) {
            let need = size as usize * size as usize * 4;
            if self.scratch.len() < need {
                self.scratch.resize(need, 0);
            }
            let (taken, w, h) = host::art_take(id, &mut self.scratch[..need]);
            let current = self.key.as_deref() == Some(key.as_str());
            let larger_held =
                matches!(&self.held, Some((k, Some(_))) if *k == key) && size < self.held_size;
            match taken {
                Taken::Running => still.push((id, key, size, reread)),
                _ if !current || (larger_held && !reread) => {}
                Taken::Done(1) => {
                    let n = w as usize * h as usize * 4;
                    if w == 0 || h == 0 || n > need {
                        continue;
                    }
                    let rgba = &self.scratch[..n];
                    let sum = pixel_sum(rgba);
                    if let Some((k, Some(old))) = &self.held
                        && *k == key
                        && old.sum == sum
                        && (old.pic.is_some() || !self.keep_pixels)
                    {
                        // The same picture again (a re-read of an unchanged file).
                        self.held_size = self.held_size.max(size);
                        continue;
                    }
                    let accent = mdshared_ui::cover::colors(rgba, w, h).map(|c| c.accent);
                    let pic = self
                        .keep_pixels
                        .then(|| Image::new(w, h, rgba.to_vec()))
                        .flatten()
                        .map(|i| RefCell::new(Picture::new(i)));
                    let held = Held {
                        pic,
                        w,
                        h,
                        accent,
                        sum,
                    };
                    self.held = Some((key, Some(held)));
                    self.held_size = size;
                    changed = true;
                }
                Taken::Done(0) => {
                    let had = !matches!(&self.held, Some((k, None)) if *k == key);
                    self.held = Some((key, None));
                    self.held_size = size;
                    changed |= had;
                }
                // One the shim lost: asked again if still wanted.
                _ => {}
            }
        }
        self.pending = still;
        if self.pending.is_empty() {
            self.scratch = Vec::new();
        }
        changed
    }

    /// What to draw now. While a new track's cover is on its way, the last one stays if it is of
    /// the same album; another album's shows nothing until its answer.
    pub fn shown(&self) -> Shown<'_> {
        let Some(key) = &self.key else {
            return Shown::Waiting;
        };
        match &self.held {
            Some((k, None)) if k == key => Shown::NoArt,
            Some((k, Some(h)))
                if h.pic.is_some()
                    && (k == key
                        || album_of(k) == album_of(key)
                            && self.pending.iter().any(|j| j.1 == *key)) =>
            {
                Shown::Art(h)
            }
            _ => Shown::Waiting,
        }
    }

    /// The accent once the track's answer is in, by its album (D-025, D-077: read again only when
    /// the album changes): the album's key, and the cover's accent (None: no colourful area, or no
    /// cover).
    pub fn accent(&self) -> Option<(&str, Option<Rgb>)> {
        let key = self.key.as_deref()?;
        match &self.held {
            Some((k, a)) if k == key => Some((album_of(key), a.as_ref().and_then(|h| h.accent))),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    #[cfg(test)]
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Whether pixels are held (a test reads it).
    #[cfg(test)]
    pub fn has_pixels(&self) -> bool {
        matches!(&self.held, Some((_, Some(h))) if h.pic.is_some())
    }

    #[cfg(test)]
    pub fn held_size(&self) -> u32 {
        self.held_size
    }
}

/// The panes' state: the covers they draw and the text they show.
#[derive(Default)]
pub struct Panes {
    /// The playing track's cover at the Album art pane's size: that pane's while it shows the
    /// playing track, else (pixels let go) only the accent's when nothing else gives one (D-025).
    pub playing: TrackArt,
    /// The playing track's cover at the Now playing pane's size (110 px): one small cover of its
    /// own, so neither pane's prepared picture is made again at the other's size each frame.
    pub now_art: TrackArt,
    /// The focused track's cover: the Album art pane's while it shows the selection.
    pub focus: TrackArt,
    /// Which track the Album art pane shows now; None: nothing (stopped, nothing focused).
    pub subject: Option<ArtTrack>,
    /// The Album art pane's album and artist, for `subject`.
    pub caption: (String, String),
    /// The Now playing pane's lines: title, artist, album; the stream; the time. Empty when
    /// nothing plays.
    pub now: [String; 5],
    /// The Now playing pane's text was not read for the playing track (it was hidden): read when
    /// it shows.
    now_stale: bool,
    /// The Album art pane's subject, key and caption were not read (it was hidden): read when it
    /// shows.
    art_stale: bool,
    /// The window is minimized or hidden: the time's event reads nothing for a window nobody
    /// sees (D-079).
    pub window_hidden: bool,
    /// When the window last lost the keyboard: a short trip away re-reads nothing, and the first
    /// report (the window's creation, with no time away) none either (D-079).
    away_since: Option<std::time::Instant>,
}

impl Panes {
    /// The cover of what the Album art pane shows.
    fn art_shown(&self) -> Option<Shown<'_>> {
        match self.subject? {
            ArtTrack::Playing => Some(self.playing.shown()),
            ArtTrack::Focus => Some(self.focus.shown()),
        }
    }

    /// The accent from the playing track's cover: the Now playing pane's answer, else the Album
    /// art pane's (or the accent-only one's).
    pub fn accent(&self) -> Option<(&str, Option<Rgb>)> {
        self.now_art.accent().or_else(|| self.playing.accent())
    }
}

/// `text` split at its tabs into `n` fields, the last ones empty when it has fewer.
fn fields<const N: usize>(text: &str) -> [String; N] {
    let mut out: [String; N] = std::array::from_fn(|_| String::new());
    for (slot, part) in out.iter_mut().zip(text.splitn(N, '\t')) {
        *slot = part.trim().to_string();
    }
    out
}

/// A device size from a logical side: rounded up to the next step, within what the shim takes.
fn ask_size(side: f32, scale: f32) -> u32 {
    let px = (side.max(1.0) * scale.max(0.1)).ceil() as u32;
    px.div_ceil(SIZE_STEP)
        .saturating_mul(SIZE_STEP)
        .clamp(SIZE_STEP, host::ART_SIZE_MAX)
}

/// The Album art pane's square, inside its area (logical px): what is left of the width, and of
/// the height once the caption is under it; the caption's place, or None when there is no room.
fn art_square(r: Rect) -> (Rect, Option<Rect>) {
    let inner_w = (r.w - 2.0 * ART_PAD).max(0.0);
    let inner_h = (r.h - 2.0 * ART_PAD).max(0.0);
    let with_caption = inner_h - ART_GAP - CAPTION_H;
    let (side, caption) = if with_caption >= 48.0 {
        (inner_w.min(with_caption), true)
    } else {
        (inner_w.min(inner_h), false)
    };
    let side = side.max(0.0).floor();
    // Centred across; the square and its caption at the top, as the prototype's column is.
    let x = r.x + ((r.w - side) / 2.0).floor();
    let sq = Rect::new(x, r.y + ART_PAD, side, side);
    let cap = caption.then(|| Rect::new(r.x + ART_PAD, sq.bottom() + ART_GAP, inner_w, CAPTION_H));
    (sq, cap)
}

/// The Now playing pane's cover square, or None when the pane is too small to keep one beside
/// its text.
fn now_cover(r: Rect) -> Option<Rect> {
    let side = NOW_COVER.min(r.h - 2.0 * NOW_PAD_Y).floor();
    (side >= 32.0 && r.w - 2.0 * NOW_PAD_X - side - NOW_GAP >= NOW_TEXT_MIN)
        .then(|| Rect::new(r.x + NOW_PAD_X, r.y + NOW_PAD_Y, side, side))
}

impl App {
    /// The area a pane is drawn in, when the layout shows it (a tab stack's active slot only).
    pub(super) fn pane_rect(&self, element: &str) -> Option<Rect> {
        self.lay
            .element_rect(self.main_rect(), element)
            .filter(|r| r.w > 0.0 && r.h > 0.0)
    }

    /// Which track the Album art pane shows: the playing one, else the focused one; or the
    /// focused one always, as the look says (D-076).
    fn art_subject(&self, playing: bool, focus: bool) -> Option<ArtTrack> {
        match (self.look.art_follows, playing) {
            (ArtFollows::Playing, true) => Some(ArtTrack::Playing),
            _ => focus.then_some(ArtTrack::Focus),
        }
    }

    /// The panes' read after a foobar2000 event (not the timer's tick): which tracks they are
    /// about and their text while they show; a hidden pane's is read when it shows
    /// (`panes_ask`). The covers are asked for by the playlist's load that follows
    /// (`panes_ask`), once the panes' sizes are known.
    pub(super) fn panes_read(&mut self, playing: bool) {
        // The playing track: for the Now playing pane, the Album art pane, and the accent.
        let key = playing.then(|| host::format_playing(KEY_SCRIPT)).flatten();
        self.panes.playing.set_key(key.clone());
        self.panes.now_art.set_key(key);
        if self.pane_rect(ART_ELEMENT).is_some() {
            self.read_art(playing);
        } else {
            self.panes.art_stale = true;
        }
        // The Now playing pane's text, while it shows; a hidden one is read when it comes back.
        if self.pane_rect(NOW_ELEMENT).is_some() {
            self.read_now(playing, true);
        } else {
            self.panes.now_stale = true;
        }
    }

    /// The Album art pane's subject, its focused track's key and the caption.
    fn read_art(&mut self, playing: bool) {
        self.panes.art_stale = false;
        let focus = usize::try_from(host::pl_focus()).ok();
        let subject = self.art_subject(playing, focus.is_some());
        let focus_key = (subject == Some(ArtTrack::Focus))
            .then_some(focus)
            .flatten()
            .and_then(|i| host::pl_format_row(i, &[KEY_ROW]))
            .and_then(|v| v.into_iter().next());
        self.panes.focus.set_key(focus_key);
        let caption = match subject {
            Some(ArtTrack::Playing) => host::format_playing(CAPTION_SCRIPT),
            Some(ArtTrack::Focus) => focus
                .and_then(|i| host::pl_format_row(i, &[CAPTION_ROW]))
                .and_then(|v| v.into_iter().next()),
            None => None,
        }
        .map(|t| {
            let [album, artist] = fields::<2>(&t);
            (album, artist)
        })
        .unwrap_or_default();
        if subject != self.panes.subject || caption != self.panes.caption {
            self.panes.subject = subject;
            self.panes.caption = caption;
            self.dirty = true;
        }
    }

    /// The Now playing pane's lines: all of them (`all`), or only those that move while a track
    /// plays (the time's event).
    fn read_now(&mut self, playing: bool, all: bool) {
        let mut now = self.panes.now.clone();
        if !playing {
            now = Default::default();
        } else {
            if all {
                let [t, a, al] = fields::<3>(&host::format_playing(NOW_SCRIPT).unwrap_or_default());
                now[0] = t;
                now[1] = a;
                now[2] = al;
            }
            let [s, tm] = fields::<2>(&host::format_playing(LIVE_SCRIPT).unwrap_or_default());
            now[3] = s;
            now[4] = tm;
        }
        self.panes.now_stale = false;
        if now != self.panes.now {
            self.panes.now = now;
            self.dirty = true;
        }
    }

    /// foobar2000's once-a-second playback time: the Now playing pane's moving lines, only while
    /// it shows, the window can be seen and a track plays (no timer of its own: a stop or pause
    /// sends none). Minimized or hidden, nothing is read and nothing repaints; the lines are read
    /// when the window shows again (D-079).
    pub(super) fn panes_time(&mut self) {
        let play = self.st.play;
        if !play.playing || self.pane_rect(NOW_ELEMENT).is_none() {
            return;
        }
        if self.panes.window_hidden {
            self.panes.now_stale = true;
            return;
        }
        self.read_now(true, self.panes.now_stale);
    }

    /// The window was minimized, hidden or shown again (win.rs, before each event and on a size
    /// change): what the time's event reads follows it.
    pub fn set_window_hidden(&mut self, hidden: bool) {
        self.panes.window_hidden = hidden;
    }

    /// Asks for the covers the panes and the accent need at the sizes the panes are now: after
    /// an event, a resize, a tab or layout change. A pane that has come into view with its text
    /// unread reads it here. A cover no pane shows is let go (its accent kept).
    pub(super) fn panes_ask(&mut self) {
        let scale = self.scale;
        let playing = self.st.play.playing;
        let art_rect = self.pane_rect(ART_ELEMENT);
        let now_rect = self.pane_rect(NOW_ELEMENT);
        if art_rect.is_some() && self.panes.art_stale {
            self.read_art(playing);
        }
        if now_rect.is_some() && self.panes.now_stale {
            self.read_now(playing, true);
        }
        let art_side = art_rect.map(|r| art_square(r).0.w).filter(|s| *s >= 1.0);
        let now_side = now_rect.and_then(now_cover).map(|c| c.w);
        let subject = if art_side.is_some() {
            self.panes.subject
        } else {
            None
        };
        let art_size = art_side.map(|s| ask_size(s, scale)).unwrap_or(0);
        // The accent from the cover with nothing else to give it (D-025): a small one, its pixels
        // not kept. Not while the column's own cover of the playing album is on its way, nor
        // while the Now playing pane's gives it.
        let accent_only = subject != Some(ArtTrack::Playing)
            && now_side.is_none()
            && self.look.uses_cover()
            && self.playlist.playing_cover().is_none()
            && !self.playlist.playing_cover_asked();
        let p = &mut self.panes;
        p.playing.keep_pixels(subject == Some(ArtTrack::Playing));
        p.focus.keep_pixels(subject == Some(ArtTrack::Focus));
        p.now_art.keep_pixels(now_side.is_some());
        if subject == Some(ArtTrack::Playing) {
            p.playing.ask(ArtTrack::Playing, art_size);
        } else if accent_only {
            p.playing.ask(ArtTrack::Playing, ACCENT_SIZE);
        }
        if subject == Some(ArtTrack::Focus) {
            p.focus.ask(ArtTrack::Focus, art_size);
        }
        if let Some(s) = now_side {
            p.now_art.ask(ArtTrack::Playing, ask_size(s, scale));
        }
    }

    /// The art worker's answers for the panes (`MDP_EV_ART`); true when a pane's picture changed.
    pub(super) fn panes_art_finished(&mut self) -> bool {
        let a = self.panes.playing.take();
        let b = self.panes.focus.take();
        let c = self.panes.now_art.take();
        a || b || c
    }

    /// A new track started: its cover is read again even when it is the same file, so a cover
    /// changed on disk shows with the next play (D-077).
    pub(super) fn panes_new_track(&mut self) {
        self.panes.playing.reread();
        self.panes.now_art.reread();
    }

    /// The window gained or lost the keyboard (`WM_ACTIVATE`): the backdrop's focus, and every
    /// cover on screen read again, the panes' and the art column's, so one changed on disk while
    /// mdplay was in the background shows now (D-077). Not the window's first report (its
    /// creation), and not after less than [`AWAY_REREAD`] away (D-079).
    pub fn focus_changed(&mut self, on: bool) {
        self.focus_changed_at(on, std::time::Instant::now());
    }

    pub(super) fn focus_changed_at(&mut self, on: bool, now: std::time::Instant) {
        let gained = on && !self.focused;
        self.set_focused(on);
        if !on {
            if self.panes.away_since.is_none() {
                self.panes.away_since = Some(now);
            }
            return;
        }
        let away = self.panes.away_since.take();
        let long = away.is_some_and(|t| now.saturating_duration_since(t) >= AWAY_REREAD);
        if gained && long {
            self.panes.playing.reread();
            self.panes.now_art.reread();
            self.panes.focus.reread();
            self.playlist.art_reread();
            if self.reload_playlist() {
                self.dirty = true;
            }
        }
    }

    /// The accent's cover when the playlist's art column has none to give (D-025): the playing
    /// track's, by its album, once its answer is in.
    pub(super) fn pane_accent(&self) -> Option<(&str, Option<Rgb>)> {
        self.panes.accent()
    }

    /// The look's cover column applied to the playlist view (D-076); true when it changed.
    pub(super) fn apply_art_column(&mut self) -> bool {
        let changed = self.playlist.set_art_side(f32::from(self.look.art_column));
        if changed {
            if self.reload_playlist() {
                self.dirty = true;
            }
            self.dirty = true;
        }
        changed
    }

    // ---- the menus ----

    /// The pane-specific rows of the layout menu for `element`'s pane: the Album art pane's
    /// track, and the playlist's cover column (D-076). Empty for other panes.
    pub(super) fn pane_menu_nodes(&self, element: &str) -> Vec<MenuNode> {
        let cmd = |label: &str, checked: bool, id: u32, sep: bool| MenuNode {
            label: label.to_string(),
            hint: String::new(),
            enabled: true,
            checked,
            // One of several: the toolkit's radio dot (D-063).
            radio: true,
            sep_before: sep,
            kind: Entry::Command(id),
        };
        let sub = |label: &str, nodes: Vec<MenuNode>, sep: bool| MenuNode {
            label: label.to_string(),
            hint: String::new(),
            enabled: true,
            checked: false,
            radio: false,
            sep_before: sep,
            kind: Entry::Sub(Level { nodes }),
        };
        match element {
            ART_ELEMENT => {
                let f = self.look.art_follows;
                vec![sub("Album art shows", self.follow_nodes(f, &cmd), true)]
            }
            playlist::ELEMENT => {
                let col = self.look.art_column;
                let mut nodes = vec![cmd("Hidden", col == 0, CMD_COLUMN_OFF, false)];
                for (k, (side, name)) in COLUMN_SIZES.iter().enumerate() {
                    nodes.push(cmd(
                        &format!("{name} ({side} px)"),
                        col == *side,
                        CMD_COLUMN_SIZE + k as u32,
                        k == 0,
                    ));
                }
                vec![sub("Album art column", nodes, true)]
            }
            _ => Vec::new(),
        }
    }

    fn follow_nodes(
        &self,
        f: ArtFollows,
        cmd: &dyn Fn(&str, bool, u32, bool) -> MenuNode,
    ) -> Vec<MenuNode> {
        vec![
            cmd(
                "Playing track (selected when stopped)",
                f == ArtFollows::Playing,
                CMD_FOLLOW_PLAYING,
                false,
            ),
            cmd(
                "Selected track",
                f == ArtFollows::Selection,
                CMD_FOLLOW_SELECTION,
                false,
            ),
        ]
    }

    /// Runs a pane command from either menu: the look changes, is saved and applied.
    pub(super) fn pane_command(&mut self, id: u32) {
        // The visualizer's menu runs through here too (D-147).
        if id >= super::vismenu::BASE {
            self.vis_command(id);
            return;
        }
        let before = (self.look.art_follows, self.look.art_column);
        match id {
            CMD_FOLLOW_PLAYING => self.look.art_follows = ArtFollows::Playing,
            CMD_FOLLOW_SELECTION => self.look.art_follows = ArtFollows::Selection,
            CMD_COLUMN_OFF => self.look.art_column = 0,
            _ => {
                if let Some((side, _)) = id
                    .checked_sub(CMD_COLUMN_SIZE)
                    .and_then(|k| COLUMN_SIZES.get(k as usize))
                {
                    self.look.art_column = *side;
                }
            }
        }
        if (self.look.art_follows, self.look.art_column) == before {
            return;
        }
        host::look_set(&self.look.to_text());
        self.apply_art_column();
        let playing = self.st.play.playing;
        self.panes_read(playing);
        self.panes_ask();
        self.dirty = true;
    }

    /// A right press on the Album art pane: kept for its release. True when it was the pane's.
    pub(super) fn pane_right_down(&mut self, x: f32, y: f32) -> bool {
        let on = self
            .pane_rect(ART_ELEMENT)
            .is_some_and(|r| r.contains(x, y))
            && self.tab_at(x, y).is_none();
        self.pane_right = on;
        on
    }

    /// The right release: the pane's menu, if it is still over the pane. True when the press
    /// was the pane's.
    pub(super) fn pane_right_up(&mut self, x: f32, y: f32) -> bool {
        if !std::mem::take(&mut self.pane_right) {
            return false;
        }
        if self
            .pane_rect(ART_ELEMENT)
            .is_some_and(|r| r.contains(x, y))
        {
            self.open_pane_menu(x, y);
        }
        true
    }

    /// The Album art pane's own menu: which track it shows (Default UI's album art element has
    /// the same choice in its menu).
    fn open_pane_menu(&mut self, x: f32, y: f32) {
        let cmd = |label: &str, checked: bool, id: u32, sep: bool| MenuNode {
            label: label.to_string(),
            hint: String::new(),
            enabled: true,
            checked,
            // One of several: the toolkit's radio dot (D-063).
            radio: true,
            sep_before: sep,
            kind: Entry::Command(id),
        };
        let nodes = self.follow_nodes(self.look.art_follows, &cmd);
        let Some(cascade) = ctxmenu::Cascade::new(Level { nodes }, x, y, false)
            .map(|c| c.with_look(self.skin.menu))
        else {
            return;
        };
        self.menu = None;
        self.bar_menu = None;
        self.pls_menu = None;
        self.tool_menu = None;
        self.head_menu = None;
        self.ctx = Some(cascade);
        self.pane_menu_gen = self.pane_menu_gen.wrapping_add(1);
        self.pane_menu = true;
        self.dirty = true;
    }
}

// ---- painting ----

/// The Album art pane: the cover fitted to a square at its top (a small one scaled up, D-078),
/// rounded and shadowed as the prototype's `.art .big`, the album and its artist under it. With
/// no cover the square is a plain field with a note; with no track, the note alone and what
/// would be shown.
pub(super) fn paint_art(p: &mut Painter, r: Rect, panes: &Panes, skin: &Skin) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    // The bars' tone, as every pane but the playlist has: the backdrop keys it (D-034).
    panel(p, skin, r, "");
    let pal = &skin.pal;
    let clip = p.clip(r);
    let (sq, cap) = art_square(r);
    let radius = if skin.radius.is_finite() {
        skin.radius.max(0.0) + 2.0
    } else {
        2.0
    };
    match panes.art_shown() {
        None => {
            // Nothing playing and nothing focused.
            empty_note(p, r, "No track", pal);
        }
        Some(shown) => {
            if sq.w >= 1.0 {
                cover(p, sq, shown, radius, &ART_SHADOW, skin);
            }
            if let Some(c) = cap {
                let (album, artist) = &panes.caption;
                p.text(Face::Semibold, 14.0, c.x, c.y + 9.0, album, pal.text, c.w);
                p.text(Face::Ui, 12.5, c.x, c.y + 27.0, artist, pal.muted, c.w);
            }
        }
    }
    p.restore(clip);
}

/// A cover in its square: the picture fitted and centred, its shadow and corners; a field with
/// a note when the track has none; nothing while the first answer is on its way.
fn cover(p: &mut Painter, sq: Rect, shown: Shown, radius: f32, shade: &[Shade], skin: &Skin) {
    let k = skin.shadow
        * if skin.pal.dark {
            1.0
        } else {
            mdshared_ui::gfx::LIGHT_SHADOW
        };
    match shown {
        Shown::Art(a) => {
            let (w, h) = crate::art::contain(a.w, a.h, sq.w);
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            let dst = Rect::new(
                (sq.x + (sq.w - w) / 2.0).round(),
                (sq.y + (sq.h - h) / 2.0).round(),
                w.round(),
                h.round(),
            );
            p.soft_shadow(dst, radius, shade, k);
            // Prepared once at this size, blitted after.
            a.draw(p, dst, radius);
        }
        Shown::NoArt => {
            p.rbox(sq, radius, skin.pal.field);
            let size = (sq.w * 0.4).clamp(12.0, 64.0);
            p.icon(glyph::MUSIC, size, sq.cx(), sq.cy(), skin.pal.faint);
        }
        Shown::Waiting => {}
    }
}

/// A pane with nothing to show: a faint note and a muted line, centred.
fn empty_note(p: &mut Painter, r: Rect, text: &str, pal: &Palette) {
    let size = (r.w.min(r.h) * 0.2).clamp(14.0, 32.0);
    let cy = r.cy() - 10.0;
    if r.h >= size + 40.0 {
        p.icon(glyph::MUSIC, size, r.cx(), cy - size / 2.0, pal.faint);
        p.text_center(
            Face::Ui,
            13.0,
            Rect::new(r.x, cy + 8.0, r.w, 20.0),
            text,
            pal.muted,
        );
    } else {
        p.text_center(Face::Ui, 13.0, r, text, pal.muted);
    }
}

/// The Now playing pane (the prototype's `.np`): the playing track's cover at the left, then its
/// title (17 px semibold), artist (13), album (12, muted), stream and time (12, muted). Nothing
/// playing: a note.
pub(super) fn paint_now(p: &mut Painter, r: Rect, panes: &Panes, playing: bool, skin: &Skin) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let pal = &skin.pal;
    p.fill(r, pal.page);
    let clip = p.clip(r);
    if !playing || panes.now[0].is_empty() && panes.now[1].is_empty() {
        empty_note(p, r, "Nothing playing", pal);
        p.restore(clip);
        return;
    }
    let mut x = r.x + NOW_PAD_X;
    if let Some(c) = now_cover(r) {
        let radius = if skin.radius.is_finite() {
            skin.radius.max(0.0) + 1.0
        } else {
            1.0
        };
        cover(p, c, panes.now_art.shown(), radius, &NOW_SHADOW, skin);
        x = c.right() + NOW_GAP;
    }
    let w = (r.right() - NOW_PAD_X - x).max(0.0);
    // The prototype's lines: 17 px, then 13 and three of 12, 2 px apart.
    let lines: [(Face, f32, Rgb, f32); 5] = [
        (Face::Semibold, 17.0, pal.text, 24.0),
        (Face::Ui, 13.0, pal.text, 19.0),
        (Face::Ui, 12.0, pal.muted, 18.0),
        (Face::Ui, 12.0, pal.muted, 18.0),
        (Face::Ui, 12.0, pal.muted, 18.0),
    ];
    let mut y = r.y + NOW_PAD_Y;
    for (text, (face, size, colour, h)) in panes.now.iter().zip(lines) {
        if y + h > r.bottom() {
            break;
        }
        p.text(face, size, x, y + h / 2.0, text, colour, w);
        y += h;
    }
    p.restore(clip);
}

#[cfg(test)]
#[path = "panes_tests.rs"]
mod tests;
