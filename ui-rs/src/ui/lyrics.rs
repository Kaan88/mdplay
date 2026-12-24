//! The visible Lyrics slot. The core runs the job, this side only posts owned
//! snapshots and accepts the answer for the current generation.
use super::*;
use crate::lyrics::{self, Mode, Request, Song, Sources, Track, Version};
use crate::network::Work;
use mdshared_ui::anim::Clock;
use mdshared_ui::{scroll, viewport::Viewport};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, atomic::Ordering};
use std::time::Duration;

pub const ELEMENT: &str = "lyrics";
const BASE: u32 = 0x5100;
const FOLLOW: u32 = BASE;
const EARLIER: u32 = BASE + 1;
const LATER: u32 = BASE + 2;
const RESET: u32 = BASE + 3;
const SYNC: u32 = BASE + 4;
const PLAIN: u32 = BASE + 5;
const SEARCH: u32 = BASE + 6;
const SAVE: u32 = BASE + 7;
const AGAIN: u32 = BASE + 8;
const REPLACE: u32 = BASE + 9;
const PICK: u32 = BASE + 10;
const RESUME: Duration = Duration::from_secs(5);

type Answer = Result<Vec<Version>, ()>;
fn lyric_tags() -> Vec<String> {
    [
        "[$meta(SYNCED LYRICS)]",
        "[$meta(SYNCEDLYRICS)]",
        "[$meta(LYRICS)]",
        "[$meta(UNSYNCED LYRICS)]",
        "[$meta(UNSYNCEDLYRICS)]",
    ]
    .iter()
    .filter_map(|s| host::lyric_tag(s))
    .collect()
}
fn tag_key(tags: &[String]) -> u64 {
    lyrics::fingerprint(&tags.iter().map(|s| s.as_bytes()).collect::<Vec<_>>())
}
#[derive(Default)]
pub(super) struct Lyrics {
    pub ready: bool,
    sources: Option<Arc<Mutex<Sources>>>,
    pending: Option<Work<Answer>>,
    pub info_dirty: bool,
    tags: u64,
    checking: Option<Work<Option<PathBuf>>>,
    saving: Option<Work<bool>>,
    identity: Option<String>,
    online: bool,
    track: Track,
    mode: Option<Mode>,
    pub song: Song,
    choices: Vec<Version>,
    pub note: &'static str,
    pub due: Option<Instant>,
    offset: i32,
    manual: bool,
    chosen: bool,
    plain: bool,
    active: Option<usize>,
    resume: Option<Instant>,
    pub right: bool,
    menu_at: Option<(f32, f32)>,
    menu_key: Option<(String, Track)>,
    replace_target: Option<PathBuf>,
    local: Option<PathBuf>,
    view: RefCell<View>,
}

#[derive(Default)]
struct View {
    rows: Vec<Row>,
    width: f32,
    scale: f32,
    area: Option<Rect>,
    content: f32,
    scroll: scroll::SmoothScroll,
    bar: scroll::BarPointer,
    offset: f32,
}
struct Row {
    y: f32,
    h: f32,
    parts: Vec<std::ops::Range<usize>>,
}

fn folder() -> Option<PathBuf> {
    host::profile_path().map(|p| PathBuf::from(p).join(ELEMENT))
}
fn track() -> Track {
    let field = |script| {
        host::format_playing(script)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    Track {
        artist: field("[$meta(artist)]"),
        title: field("[$meta(title)]"),
        album: field("[$meta(album)]"),
        seconds: host::pb_length().round() as u32,
    }
}
fn offset_key(identity: &str, track: &Track) -> String {
    track.id(identity)
}
impl Lyrics {
    pub fn invalidate(&mut self) {
        self.mode = None;
        self.chosen = false;
        self.cancel()
    }
    fn synced(&self) -> bool {
        self.song.synced && !self.plain
    }
    fn cancel(&mut self) {
        self.pending = None;
        self.checking = None;
        self.due = None;
    }
    fn set_song(&mut self, song: Song) {
        if song.local.is_some() {
            self.local = song.local.clone()
        }
        self.saving = None;
        self.song = song;
        self.note = "";
        self.active = None;
        self.resume = None;
        *self.view.get_mut() = View::default();
    }
    fn change_offset(&mut self, value: i32) {
        self.offset = value.clamp(-3600000, 3600000);
        let Some(identity) = &self.identity else {
            return;
        };
        let id = offset_key(identity, &self.track);
        let old = host::offsets_get();
        let mut lines = String::new();
        if self.offset != 0 {
            lines.push_str(&format!("{id} {}\n", self.offset))
        }
        for line in old.lines().filter(|l| !l.starts_with(&id)).take(4095) {
            lines.push_str(line);
            lines.push('\n');
        }
        host::offsets_set(&lines);
    }
    fn request(&mut self, mode: Mode) {
        self.cancel();
        self.choices.clear();
        self.mode = Some(mode);
        let tags = if mode == Mode::Search {
            Vec::new()
        } else {
            let tags = lyric_tags();
            self.tags = tag_key(&tags);
            tags
        };
        let req = Request {
            track: self.track.clone(),
            tags,
            dir: folder(),
            online: self.online,
            mode,
        };
        let sources = self.sources.get_or_insert_with(Default::default).clone();
        self.pending = Work::start_or(
            move |live| {
                let mut source = sources.lock().unwrap_or_else(|e| e.into_inner());
                if !live.load(Ordering::Acquire) {
                    return Err(());
                }
                source.load(&req, live)
            },
            || Err(()),
        );
        self.note = if self.pending.is_some() {
            "Searching…"
        } else {
            "Lookup failed"
        };
    }
    fn answer(&mut self) -> bool {
        let Some(result) = self.pending.as_ref().and_then(Work::take) else {
            return false;
        };
        self.pending = None;
        let Ok(mut result) = result else {
            self.note = "Lookup failed";
            return true;
        };
        if self.mode == Some(Mode::Search) {
            self.note = if result.is_empty() {
                "No matching versions"
            } else {
                "Choose a version"
            };
            self.choices = result;
        } else if let Some(v) = result.pop() {
            self.note = "";
            if self.song != v.song {
                self.set_song(v.song)
            }
        } else {
            self.set_song(Song::default());
            self.note = "No lyrics"
        }
        true
    }
    fn update(&mut self, now: Instant, position: f64, running: bool) {
        self.due = None;
        self.active = None;
        if !self.synced() {
            return;
        }
        let elapsed = (position * 1000.0) as i64;
        for (i, (stamp, _)) in self.song.lines.iter().enumerate() {
            let Some(ms) = stamp else { continue };
            let delta = *ms - i64::from(self.offset) - elapsed;
            if delta > 0 {
                if running {
                    self.due = now.checked_add(Duration::from_millis(delta as u64))
                }
                break;
            }
            self.active = Some(i);
        }
        if self.resume.is_some_and(|at| at <= now) {
            self.resume = None
        }
        if running
            && !self.manual
            && let Some(at) = self.resume
        {
            self.due = Some(self.due.map_or(at, |t| t.min(at)))
        }
    }
    fn path(&self) -> Option<PathBuf> {
        let root = folder()?;
        let suggested = lyrics::destination(&root, &self.track, self.song.synced)?;
        if let Some(local) = &self.local
            && local.parent() == Some(&root)
            && (self.song.local.is_some()
                || local.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case(suggested.extension().unwrap_or_default())
                }))
        {
            return Some(local.clone());
        }
        Some(suggested)
    }
    pub fn nodes(&self) -> Vec<ctxmenu::Node> {
        use super::vismenu::{cmd, sub};
        let mut rows = vec![
            cmd("Follow playback", !self.manual, FOLLOW, false),
            cmd("Synced", self.synced(), SYNC, true),
            cmd("Plain", !self.synced(), PLAIN, true),
            cmd("Offset −0.5 s", false, LATER, false),
            cmd("Offset +0.5 s", false, EARLIER, false),
            cmd(
                &format!("Reset offset ({:+.1} s)", self.offset as f32 / 1000.0),
                false,
                RESET,
                false,
            ),
            cmd("Search online…", false, SEARCH, false),
        ];
        rows[1].sep_before = true;
        rows[1].enabled = self.song.synced;
        rows[3].sep_before = true;
        for row in &mut rows[3..6] {
            row.enabled = self.song.synced
        }
        rows[6].sep_before = true;
        rows[6].enabled = self.online
            && self.track.seconds > 0
            && !self.track.artist.is_empty()
            && !self.track.title.is_empty();
        for (i, v) in self.choices.iter().enumerate() {
            rows.push(cmd(&v.label, false, PICK + i as u32, false))
        }
        let mut save = cmd("Save to lyrics folder", false, SAVE, false);
        save.enabled = !self.song.raw.is_empty() && self.path().is_some();
        if save.enabled
            && let Some(p) = &self.replace_target
            && self.path().as_ref() == Some(p)
        {
            let mut replace = cmd(
                &format!(
                    "Replace {}?",
                    p.file_name().unwrap_or_default().to_string_lossy()
                ),
                false,
                REPLACE,
                false,
            );
            replace.danger = true;
            save = sub("Save to lyrics folder", vec![replace], true)
        }
        rows.push(save);
        rows.push(cmd("Look up again", false, AGAIN, false));
        rows
    }
}

impl App {
    pub(super) fn lyrics_sync(&mut self, refresh: bool) {
        if !self.panes.lyrics.ready {
            return;
        }
        let visible = !self.panes.window_hidden
            && self.st.play.playing
            && self.lay.contains(ELEMENT)
            && self.pane_rect(ELEMENT).is_some();
        self.gallery_sync(visible);
        let l = &mut self.panes.lyrics;
        if !visible || !self.look.show_lyrics {
            l.view.get_mut().bar.cancel();
            if l.pending.is_some() {
                l.mode = None
            }
            l.cancel();
            if !self.st.play.playing && l.identity.is_some() {
                l.mode = None;
                l.identity = None;
                l.chosen = false;
                l.set_song(Song::default());
                l.choices.clear()
            }
            return;
        }
        let identity = self.panes.playing.identity();
        let info = std::mem::take(&mut l.info_dirty);
        if !refresh
            && !info
            && l.mode.is_some()
            && l.online == self.look.lrclib
            && l.identity.as_deref() == identity
        {
            return;
        }
        let t = track();
        let changed = l.track != t || l.identity.as_deref() != identity;
        if !changed && l.chosen {
            l.online = self.look.lrclib;
            if !l.online {
                l.cancel();
                l.choices.clear();
            }
            return;
        }
        if info && !changed && l.online == self.look.lrclib && l.mode.is_some() {
            if tag_key(&lyric_tags()) == l.tags && !refresh {
                return;
            }
            // Re-read changed embedded lyrics without blanking the current view.
            if !refresh {
                let note = l.note;
                l.request(Mode::Auto);
                if l.pending.is_some() {
                    l.note = note;
                }
                return;
            }
        }
        if refresh && !changed && l.online == self.look.lrclib {
            if l.pending.is_none() && l.choices.is_empty() {
                let note = l.note;
                l.request(Mode::Auto);
                if l.pending.is_some() {
                    l.note = note
                }
            }
            return;
        }
        if changed || l.online != self.look.lrclib || l.mode.is_none() || refresh {
            l.cancel();
            l.online = self.look.lrclib;
            l.identity = identity.map(str::to_owned);
            l.track = t;
            l.chosen = false;
            l.local = None;
            l.set_song(Song::default());
            let id = offset_key(identity.unwrap_or_default(), &l.track);
            l.offset = host::offsets_get()
                .lines()
                .find_map(|line| {
                    let (k, value) = line.split_once(' ')?;
                    (k == id).then(|| value.parse::<i32>().ok()).flatten()
                })
                .unwrap_or(0)
                .clamp(-3600000, 3600000);
            l.request(Mode::Auto);
            self.dirty = true;
        }
    }
    pub(super) fn lyrics_answer(&mut self) {
        let l = &mut self.panes.lyrics;
        if let Some(saved) = l.saving.as_ref().and_then(Work::take) {
            l.saving = None;
            l.note = if saved {
                "Saved to lyrics folder"
            } else {
                "Could not save"
            };
            self.dirty = true;
        }
        if let Some(target) = l.checking.as_ref().and_then(Work::take) {
            l.checking = None;
            l.replace_target = target;
            let at = l.menu_at;
            if let Some((x, y)) = at
                && !self.popup_open()
                && !self.modal_form_open()
            {
                self.show_lyrics_menu(x, y);
            }
        }
        let l = &mut self.panes.lyrics;
        if !l.answer() {
            return;
        }
        self.dirty = true;
        if !l.choices.is_empty()
            && let Some((x, y)) = l.menu_at.take()
            && !self.popup_open()
            && !self.modal_form_open()
        {
            self.open_lyrics_menu(x, y)
        }
    }
    pub(super) fn open_lyrics_menu(&mut self, x: f32, y: f32) {
        let l = &mut self.panes.lyrics;
        l.menu_at = Some((x, y));
        l.menu_key = l.identity.clone().map(|id| (id, l.track.clone()));
        l.replace_target = None;
        if self.look.show_lyrics
            && !l.song.raw.is_empty()
            && let Some(path) = l.path()
        {
            l.checking = Work::start(move |_| path.is_file().then_some(path));
            if l.checking.is_some() {
                self.lyrics_answer();
                return;
            }
        }
        self.show_lyrics_menu(x, y)
    }
    fn show_lyrics_menu(&mut self, x: f32, y: f32) {
        let mut nodes = if self.look.show_lyrics {
            self.panes.lyrics.nodes()
        } else {
            Vec::new()
        };
        nodes.extend(self.panes.gallery.nodes());
        self.open_pane_nodes(x, y, nodes);
    }
    pub(super) fn lyrics_command(&mut self, id: u32) -> bool {
        if !(BASE..BASE + 64).contains(&id) {
            return false;
        }
        let l = &mut self.panes.lyrics;
        if !self.st.play.playing
            || l.menu_key
                .as_ref()
                .is_none_or(|(id, t)| Some(id) != l.identity.as_ref() || t != &l.track)
        {
            return true;
        }
        match id {
            FOLLOW => {
                l.manual = !l.manual;
                l.resume = None
            }
            EARLIER => l.change_offset(l.offset + 500),
            LATER => l.change_offset(l.offset - 500),
            RESET => l.change_offset(0),
            SYNC | PLAIN => {
                l.plain = id == PLAIN;
                l.resume = None;
                *l.view.get_mut() = View::default()
            }
            SEARCH if l.online && self.look.lrclib => l.request(Mode::Search),
            AGAIN if self.look.lrclib == l.online => {
                l.chosen = false;
                l.request(Mode::Retry)
            }
            SAVE | REPLACE if !l.song.raw.is_empty() => {
                if let Some(path) = l.path()
                    && (id == SAVE || l.replace_target.as_ref() == Some(&path))
                {
                    let raw = l.song.raw.clone();
                    l.saving =
                        Work::start(move |_| lyrics::save(&path, &raw, id == REPLACE).is_ok());
                    l.note = if l.saving.is_some() {
                        "Saving…"
                    } else {
                        "Could not save"
                    };
                }
            }
            _ => {
                if let Some(i) = id.checked_sub(PICK).map(|n| n as usize)
                    && i < l.choices.len()
                {
                    let v = l.choices.remove(i);
                    l.choices.clear();
                    l.set_song(v.song.clone());
                    l.chosen = true;
                    l.plain = false;
                    if let Some(sources) = l.sources.clone() {
                        let track = l.track.clone();
                        host::start_work(move || {
                            sources
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .remember(&track, &v);
                        });
                    }
                }
            }
        }
        self.dirty = true;
        true
    }
    pub(super) fn lyrics_clock(&mut self, now: Instant) {
        if !self.look.show_lyrics
            || !self.panes.lyrics.synced()
            || self.panes.window_hidden
            || self.pane_rect(ELEMENT).is_none()
        {
            self.panes.lyrics.due = None;
            return;
        }
        let pos = self.shown_position(now);
        self.panes.lyrics.update(
            now,
            pos,
            self.st.play.playing && !self.st.play.paused && self.seek_drag.is_none(),
        )
    }
}

impl View {
    fn bars(&self) -> scroll::Bars {
        (
            self.area
                .and_then(|r| scroll::scrollbar(r, self.content, r.h, self.offset)),
            None,
        )
    }
    fn viewport(&self) -> Viewport {
        let mut v = Viewport::new(
            (0., self.content.into()),
            (0., self.area.map_or(0., |r| r.h.into())),
        );
        v.offset.1 = self.offset.into();
        v
    }
    fn layout(&mut self, p: &mut Painter, r: Rect, song: &Song, synced: bool, pal: &Palette) {
        let width = (r.w - 48.).max(1.);
        if self.width == width && self.scale == p.scale && self.area.is_some_and(|a| a.h == r.h) {
            self.area = Some(r);
            return;
        }
        if self.width != width || self.scale != p.scale {
            self.rows.clear();
            self.width = width;
            self.scale = p.scale;
            for (_, text) in &song.lines {
                let parts: Vec<_> = p
                    .paragraph_lines_wrapped(
                        Face::Semibold,
                        17.,
                        width,
                        text,
                        pal.text,
                        mdshared_ui::gfx::Wrap::Anywhere,
                    )
                    .into_iter()
                    .map(|l| l.range)
                    .collect();
                self.rows.push(Row {
                    y: 0.,
                    h: parts.len().max(1) as f32 * 24. + 12.,
                    parts,
                })
            }
        }
        let padding = if synced { r.h / 2. } else { 10. };
        let mut y = padding;
        for row in &mut self.rows {
            row.y = y;
            y += row.h
        }
        self.content = y + padding;
        self.area = Some(r);
    }
}

impl Lyrics {
    pub fn paint(
        &self,
        p: &mut Painter,
        r: Rect,
        panes: &panes::Panes,
        skin: &Skin,
        m: &mut Moved,
    ) {
        let pal = &skin.pal;
        let clip = p.clip(r);
        p.fill(r, pal.page);
        panes.gallery.paint(
            p,
            r,
            pal,
            m,
            !panes.gallery.off && !self.song.lines.is_empty(),
        );
        if panes.gallery.off {
            p.restore(clip);
            return;
        }
        let mut v = self.view.borrow_mut();
        if self.song.lines.is_empty() {
            let text = if self.note.is_empty() {
                "No lyrics"
            } else {
                self.note
            };
            if panes.gallery.notice.is_empty() {
                super::gallery::note(p, r, pal, text);
            }
            p.restore(clip);
            return;
        }
        let footer = Rect::new(r.x, r.bottom() - 34., (r.w - 100.).max(0.), 34.);
        let body = Rect::new(r.x, r.y, r.w, (r.h - 34.).max(0.));
        let label = if !panes.gallery.notice.is_empty() {
            panes.gallery.notice.to_owned()
        } else if self.note.is_empty() {
            format!(
                "{}  ·  {}",
                self.song.source,
                if self.synced() { "Synced" } else { "Plain" }
            )
        } else {
            format!("{}  ·  {}", self.song.source, self.note)
        };
        let label = p.elide(Face::Ui, 12., &label, (footer.w - 20.).max(0.));
        p.text_center(Face::Ui, 12., footer, &label, pal.muted);
        let cut = p.clip(body);
        v.layout(p, body, &self.song, self.synced(), pal);
        let content = v.content;
        if self.synced() && !self.manual && self.resume.is_none() && v.bar.held().is_none() {
            let to = self
                .active
                .and_then(|i| v.rows.get(i))
                .map_or(0., |row| row.y + row.h / 2. - body.h / 2.);
            v.scroll.scroll_to(to, content, body.h);
        }
        v.offset = v.scroll.offset(m.anim, "lyrics.scroll", content, body.h);
        let first = v.rows.partition_point(|row| row.y + row.h <= v.offset);
        for (i, row) in v.rows.iter().enumerate().skip(first) {
            let y = body.y + row.y - v.offset;
            if y >= body.bottom() {
                break;
            }
            let text = &self.song.lines[i].1;
            let active = self.active == Some(i) && !text.is_empty();
            if active {
                p.rbox(
                    Rect::new(body.x + 12., y, (body.w - 24.).max(0.), row.h),
                    8.,
                    mix(pal.page, pal.accent, 0.20),
                );
                p.rbox(
                    Rect::new(body.x + 12., y + 6., 3., row.h - 12.),
                    1.5,
                    pal.accent,
                );
            }
            let color = if active || !self.synced() {
                pal.text
            } else {
                mix(pal.text, pal.muted, 0.65)
            };
            for (j, range) in row.parts.iter().enumerate() {
                let line = Rect::new(body.x, y + 6. + j as f32 * 24., body.w, 24.);
                if body.h >= 48. && (line.cy() < body.y + 8. || line.cy() > body.bottom() - 8.) {
                    continue;
                }
                if let Some(s) = text.get(range.clone()) {
                    p.text_center(Face::Semibold, 17., line, s.trim(), color)
                }
            }
        }
        if let (Some((track, thumb)), _) = v.bars() {
            scroll::draw_scrollbar(p, pal, track, thumb, v.bar.active().0)
        }
        p.restore(cut);
        p.restore(clip);
    }
    pub fn bar_deadline(&self) -> Option<Instant> {
        self.view.borrow().bar.deadline()
    }
    pub fn cancel_bar(&mut self) -> bool {
        self.view.get_mut().bar.cancel()
    }

    pub fn drag(&mut self, at: Option<(f32, f32)>, now: Instant) -> bool {
        let v = self.view.get_mut();
        if v.bar.held().is_none() {
            return false;
        }
        let mut view = v.viewport();
        let bars = v.bars();
        let out = if let Some((x, y)) = at {
            v.bar.pointer_move(&mut view, bars, x, y)
        } else {
            v.bar.tick(&mut view, bars, now)
        };
        if out.scrolled {
            self.resume = Some(now + RESUME);
            v.scroll
                .jump_to(view.at().1, v.content, v.area.map_or(0., |r| r.h));
        }
        true
    }
    pub fn release(&mut self, x: f32, y: f32, now: Instant) -> bool {
        let v = self.view.get_mut();
        if v.bar.held().is_none() {
            return false;
        }
        let _ = v.bar.release(v.bars(), x, y);
        self.resume = Some(now + RESUME);
        true
    }
}
impl App {
    pub(super) fn lyrics_at(&self, x: f32, y: f32) -> bool {
        self.pane_rect(ELEMENT).is_some_and(|r| r.contains(x, y)) && self.tab_at(x, y).is_none()
    }
    pub(super) fn lyric_scroll(&mut self, x: f32, y: f32, notches: f32) -> bool {
        if !self.lyrics_at(x, y) {
            return false;
        }
        if !self.look.show_lyrics {
            return true;
        }
        let l = &mut self.panes.lyrics;
        let v = l.view.get_mut();
        v.bar.cancel();
        if let Some(area) = v.area {
            v.scroll.scroll_by(-notches * 86., v.content, area.h);
            l.resume = Some(self.moving.clock.now() + RESUME);
            self.dirty = true;
        }
        true
    }
    pub(super) fn lyric_press(&mut self, x: f32, y: f32) -> bool {
        if !self.lyrics_at(x, y) {
            return false;
        }
        if self.gallery_hit(x, y) {
            self.panes.gallery.armed.press(());
            self.dirty = true;
            return true;
        }
        if !self.look.show_lyrics {
            return true;
        }
        let l = &mut self.panes.lyrics;
        let now = self.moving.clock.now();
        let synced = l.synced();
        let v = l.view.get_mut();
        let Some(r) = v.area.filter(|r| r.contains(x, y)) else {
            return true;
        };
        let mut view = v.viewport();
        let bars = v.bars();
        if v.bar.press(&mut view, bars, x, y, now).taken() {
            v.scroll.jump_to(view.at().1, v.content, r.h);
            l.resume = Some(now + RESUME);
            self.dirty = true;
        } else if synced && self.st.play.seekable {
            let point = y - r.y + v.offset;
            let i = v.rows.partition_point(|row| row.y + row.h <= point);
            if let Some(row) = v.rows.get(i)
                && row.y <= point
                && let Some((Some(t), text)) = l.song.lines.get(i)
                && !text.is_empty()
            {
                self.pending.push(Action::Seek(
                    ((*t - i64::from(l.offset)) as f64 / 1000.).max(0.),
                ));
                l.resume = None;
            }
        }
        true
    }
}

#[cfg(test)]
impl Lyrics {
    pub(super) fn sample_choices(&mut self) {
        self.online = true;
        self.choices = [
            "Signal Paper · Rooftop Atlas · North · 2:08 · Synced",
            "Signal Paper · Rooftop Atlas · Glass · 2:10 · Plain",
        ]
        .map(|label| {
            let mut v = Version::local(self.song.clone());
            v.label = label.into();
            v
        })
        .to_vec();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake;
    fn app() -> App {
        fake::reset();
        fake::play(4., 90., false);
        fake::with(|h| {
            h.np_texts.insert(
                "[$meta(SYNCED LYRICS)]".into(),
                "[00:01]Aerial\n[00:03]Bells\n[00:06]Dawn".into(),
            );
        });
        let mut a = App::new(1., 900, 560);
        a.set_layout(Layout::parse("(mdplay-layout 1 (slot lyrics))").unwrap());
        assert!(a.panes.lyrics.pending.is_none());
        a.event(host::EV_READY, 0.);
        a.event(host::EV_LYRICS, 0.);
        a.paint();
        a
    }
    #[test]
    fn playback() {
        let mut a = app();
        assert_eq!(a.panes.lyrics.active, Some(1));
        assert_eq!(
            a.panes.lyrics.due,
            Some(a.moving.clock.now() + Duration::from_secs(2))
        );
        let r = a.pane_rect(ELEMENT).unwrap();
        let y = {
            let v = a.panes.lyrics.view.borrow();
            v.area.unwrap().y + v.rows[0].y - v.offset + 12.
        };
        a.mouse_down(r.cx() as i32, y as i32);
        assert!(matches!(a.pending.last(),Some(Action::Seek(t)) if *t==1.));
        fake::play(1.5, 90., true);
        a.event(host::EV_SEEK, 1.5);
        a.paint();
        assert_eq!(a.panes.lyrics.active, Some(0));
        assert!(a.panes.lyrics.due.is_none());
        a.moving.clock.advance_ms(8000);
        a.paint();
        assert_eq!(a.panes.lyrics.active, Some(0));
        fake::play(6.1, 90., false);
        a.event(host::EV_SEEK, 6.1);
        a.paint();
        assert_eq!(a.panes.lyrics.active, Some(2));
        a.set_window_hidden(true);
        assert!(a.panes.lyrics.due.is_none());
    }
    #[test]
    fn clock_correction_and_stop() {
        let mut a = app();
        a.moving.clock.advance_ms(500);
        fake::play(6.5, 90., false);
        a.tick();
        a.paint();
        assert_eq!(a.panes.lyrics.active, Some(2));
        fake::reset();
        a.event(host::EV_STOP, 0.);
        a.paint();
        assert!(a.panes.lyrics.song.lines.is_empty());
        assert!(a.panes.lyrics.due.is_none());
    }
    #[test]
    fn resumes() {
        let mut a = app();
        let r = a.pane_rect(ELEMENT).unwrap();
        a.wheel(r.cx() as i32, r.cy() as i32, -2.);
        a.paint();
        assert!(a.panes.lyrics.resume.is_some());
        a.moving.clock.advance_ms(5100);
        a.frame_due();
        a.paint();
        assert!(a.panes.lyrics.resume.is_none());
        assert_eq!(a.panes.lyrics.active, Some(2));
        let (track, thumb) = a.panes.lyrics.view.borrow().bars().0.unwrap();
        a.mouse_down(thumb.cx() as i32, thumb.cy() as i32);
        a.mouse_move(track.cx() as i32, track.y as i32, true);
        assert!(a.panes.lyrics.view.borrow().bar.held().is_some());
        a.cancel_drag();
        assert!(a.panes.lyrics.view.borrow().bar.held().is_none());
    }
    #[test]
    fn menu() {
        let mut a = app();
        let r = a.pane_rect(ELEMENT).unwrap();
        a.right_down(r.cx() as i32, r.cy() as i32);
        a.right_up(r.cx() as i32, r.cy() as i32, false);
        assert!(a.pane_menu);
        let nodes = a.panes.lyrics.nodes();
        assert_eq!(nodes.len(), 9);
        assert!(!nodes[6].enabled);
        a.pane_command(FOLLOW);
        assert!(a.panes.lyrics.manual);
        a.pane_command(PLAIN);
        assert!(!a.panes.lyrics.synced());
        a.pane_command(SYNC);
        assert!(a.panes.lyrics.synced());
        a.pane_command(EARLIER);
        assert_eq!(a.panes.lyrics.offset, 500);
        let id = a.panes.lyrics.identity.clone().unwrap();
        fake::with(|h| {
            h.np_texts
                .insert(panes::KEY_SCRIPT.into(), "another".into());
        });
        a.event(host::EV_NEW_TRACK, 0.);
        assert_eq!(a.panes.lyrics.offset, 0);
        fake::with(|h| {
            h.np_texts.insert(panes::KEY_SCRIPT.into(), id);
        });
        a.event(host::EV_NEW_TRACK, 0.);
        assert_eq!(a.panes.lyrics.offset, 500);
        a.pane_command(RESET);
        assert!(host::offsets_get().is_empty());
    }
    #[test]
    fn save_asks_before_replacing_the_matched_name() {
        let mut a = app();
        let dir = std::env::temp_dir().join(format!("mdplay-save-pane-{}", std::process::id()));
        let folder = dir.join(ELEMENT);
        std::fs::create_dir_all(&folder).unwrap();
        fake::with(|h| h.profile_path = dir.to_string_lossy().into_owned());
        let l = &mut a.panes.lyrics;
        let path = folder.join("Cloud -Map.lrc");
        std::fs::write(&path, "previous").unwrap();
        l.track.artist = "Cloud".into();
        l.track.title = "Map".into();
        l.local = Some(path.clone());
        assert_eq!(l.path(), Some(path.clone()));
        a.open_lyrics_menu(50., 140.);
        assert!(matches!(
            a.panes.lyrics.nodes()[7].kind,
            ctxmenu::Entry::Sub(_)
        ));
        a.pane_command(SAVE);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "previous");
        a.pane_command(REPLACE);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            a.panes.lyrics.song.raw
        );
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn choose_an_alternative() {
        let mut a = app();
        a.panes.lyrics.sample_choices();
        a.panes.lyrics.choices[1].song = Song::parse("Silver sails".into(), "LRCLIB").unwrap();
        a.open_lyrics_menu(50., 140.);
        a.pane_command(PICK + 1);
        assert_eq!(a.panes.lyrics.song.source, "LRCLIB");
        assert_eq!(a.panes.lyrics.song.raw, "Silver sails");
        assert!(a.panes.lyrics.choices.is_empty());
        a.paint();
        assert!(a.panes.lyrics.due.is_none());
    }
    #[test]
    fn stale() {
        let mut a = app();
        a.panes.lyrics.request(Mode::Retry);
        let old = a.panes.lyrics.pending.as_ref().unwrap().live.clone();
        fake::with(|h| {
            h.np_texts
                .insert("[$meta(SYNCED LYRICS)]".into(), "[00:01]Kites".into());
        });
        a.event(host::EV_NEW_TRACK, 0.);
        assert!(!old.load(Ordering::Acquire));
        a.event(host::EV_LYRICS, 0.);
        assert_eq!(a.panes.lyrics.song.lines[0].1, "Kites");
    }
    #[test]
    fn opt_in() {
        use crate::look::{ID_LRCLIB, Look};
        let mut look = Look::default();
        assert!(!look.lrclib);
        look.set(ID_LRCLIB, &mdshared_ui::settings::Value::Bool(true));
        assert!(Look::parse(&look.to_text()).lrclib);
        assert!(
            !Look::preset_from_text(&look.to_text(), &Look::default())
                .unwrap()
                .lrclib
        );
    }

    #[test]
    fn focus_recheck_preserves_the_view() {
        let mut a = app();
        let resume = a.moving.clock.now() + RESUME;
        a.panes.lyrics.resume = Some(resume);
        a.lyrics_sync(true);
        assert_eq!(a.panes.lyrics.song.source, "Track tags");
        assert_eq!(a.panes.lyrics.note, "");
        a.event(host::EV_LYRICS, 0.);
        assert_eq!(a.panes.lyrics.resume, Some(resume));
        fake::with(|h| {
            h.np_texts
                .insert("[$meta(SYNCED LYRICS)]".into(), "Chimes".into());
        });
        a.lyrics_sync(true);
        a.event(host::EV_LYRICS, 0.);
        assert_eq!(a.panes.lyrics.song.raw, "Chimes");
    }
    #[test]
    fn chosen_version_survives_focus() {
        let mut a = app();
        a.panes.lyrics.sample_choices();
        a.panes.lyrics.choices[0].song = Song::parse("Sails".into(), "LRCLIB").unwrap();
        a.look.lrclib = true;
        a.open_lyrics_menu(50., 140.);
        a.pane_command(PICK);
        a.lyrics_sync(true);
        a.event(host::EV_LYRICS, 0.);
        assert_eq!(a.panes.lyrics.song.raw, "Sails");
    }
    #[test]
    fn persistent_key_has_a_fixed_encoding() {
        assert_eq!(offset_key("slot", &Track::default()), "8917a5049555b0f1");
    }
    fn failed_search() -> App {
        let mut a = app();
        let l = &mut a.panes.lyrics;
        l.track.artist = "Paper Spring".into();
        l.track.title = "Porch".into();
        l.online = true;
        l.request(Mode::Search);
        a.event(host::EV_LYRICS, 0.);
        a
    }
    #[test]
    fn user_agent_tracks_the_crate() {
        failed_search();
        fake::with(|h| {
            assert!(h.agents[0].starts_with(concat!("mdplay/", env!("CARGO_PKG_VERSION"), " ")))
        });
    }
    #[test]
    fn transport_error_is_not_a_miss() {
        assert_eq!(failed_search().panes.lyrics.note, "Lookup failed");
    }
    #[test]
    fn no_slot_does_no_lyrics_work() {
        fake::reset();
        fake::play(4., 90., false);
        let mut a = App::new(1., 900, 560);
        a.look.lrclib = true;
        a.event(host::EV_READY, 0.);
        a.tick();
        a.paint();
        fake::with(|h| h.formats.clear());
        a.lyrics_sync(true);
        a.lyrics_clock(a.moving.clock.now());
        let l = &a.panes.lyrics;
        assert!(l.due.is_none() && l.bar_deadline().is_none());
        assert!(l.sources.is_none() && l.pending.is_none());
        fake::with(|h| {
            assert!(
                h.formats.is_empty()
                    && h.jobs == 0
                    && h.agents.is_empty()
                    && h.originals.is_empty()
            )
        });
    }

    #[test]
    fn unrelated_info_keeps_lyrics_and_position() {
        let mut a = app();
        let resume = a.moving.clock.now() + RESUME;
        a.panes.lyrics.resume = Some(resume);
        let jobs = fake::with(|h| h.jobs);
        a.event(host::EV_TRACK_INFO, 0.);
        assert_eq!(a.panes.lyrics.song.source, "Track tags");
        assert_eq!(a.panes.lyrics.resume, Some(resume));
        assert_eq!(fake::with(|h| h.jobs), jobs);
        fake::with(|h| {
            h.np_texts
                .insert("[$meta(title)]".into(), "A second song".into());
        });
        a.event(host::EV_TRACK_INFO, 0.);
        assert_eq!(a.panes.lyrics.track.title, "A second song");
        assert!(a.panes.lyrics.pending.is_some());
        a.event(host::EV_LYRICS, 0.);
        fake::with(|h| {
            h.np_texts
                .insert("[$meta(LYRICS)]".into(), "new tag".into());
        });
        a.event(host::EV_TRACK_INFO, 0.);
        assert!(a.panes.lyrics.pending.is_some());
    }

    #[test]
    fn panic_finishes_the_lyrics_search() {
        let mut a = app();
        let l = &mut a.panes.lyrics;
        l.note = "Searching…";
        l.pending = Work::start_or(|_| panic!("fixture"), || Err(()));
        a.event(host::EV_LYRICS, 0.);
        assert_eq!(a.panes.lyrics.note, "Lookup failed");
        assert!(a.panes.lyrics.pending.is_none());
    }
}
