//! Player and playlist logic, independent of the window. Rules are documented in MECHANICS.md.
use crate::dsp::{Dsp, DspShared};
use crate::opusfile;
use std::sync::Arc;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::Duration;

const EXTS: [&str; 7] = ["mp3", "flac", "wav", "ogg", "m4a", "aac", "opus"];
/// Volume slider spans 0 dB down to this (estimated; slider 0 = silence).
pub const MIN_DB: f32 = -60.0;

#[derive(Clone)]
pub struct Track {
    pub path: PathBuf,
    pub artist: String,
    pub album: String,
    pub trackno: Option<u32>,
    pub title: String,
    pub secs: Option<u64>,
    pub genre: String,
    pub year: String,
    /// ReplayGain (gain dB, peak) for the track and its album.
    pub rg_track: Option<(f32, Option<f32>)>,
    pub rg_album: Option<(f32, Option<f32>)>,
}

/// Fields the tag editor can change.
pub struct TagEdit {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub trackno: String,
    pub genre: String,
    pub year: String,
}

/// A track counts as played after this long, or when it ends (estimated).
pub const PLAYED_AFTER_SECS: f64 = 60.0;
const UNDO_DEPTH: usize = 30;

fn parse_num(s: &str) -> Option<f32> {
    s.trim().trim_end_matches("dB").trim_end_matches("db").trim().parse().ok()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub struct Playlist {
    pub name: String,
    pub tracks: Vec<Track>,
}

pub fn fmt_time(s: u64) -> String {
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    let d = base.join("Tunebox");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn is_audio(p: &Path) -> bool {
    p.extension().map(|e| EXTS.contains(&e.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
}

pub fn make_track(p: &Path) -> Track {
    use lofty::prelude::*;
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let (mut artist, mut title) = match stem.split_once(" - ") {
        Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
        None => (p.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), stem.clone()),
    };
    let (mut album, mut trackno, mut secs) = (String::new(), None, None);
    let (mut genre, mut year, mut rg_track, mut rg_album) = (String::new(), String::new(), None, None);
    if let Ok(tf) = lofty::read_from_path(p) {
        use lofty::tag::ItemKey;
        let d = tf.properties().duration().as_secs();
        if d > 0 { secs = Some(d); }
        if let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) {
            if let Some(a) = tag.artist() { artist = a.to_string(); }
            if let Some(t) = tag.title() { title = t.to_string(); }
            if let Some(a) = tag.album() { album = a.to_string(); }
            if let Some(g) = tag.genre() { genre = g.to_string(); }
            if let Some(y) = tag.year() { year = y.to_string(); }
            trackno = tag.track();
            let num = |k: ItemKey| tag.get_string(&k).and_then(parse_num);
            rg_track = num(ItemKey::ReplayGainTrackGain).map(|g| (g, num(ItemKey::ReplayGainTrackPeak)));
            rg_album = num(ItemKey::ReplayGainAlbumGain).map(|g| (g, num(ItemKey::ReplayGainAlbumPeak)));
        }
    }
    if secs.is_none() {
        secs = if opusfile::is_opus(p) {
            opusfile::decode(p).and_then(|b| b.total_duration()).map(|d| d.as_secs())
        } else {
            File::open(p).ok().and_then(|f| Decoder::new(BufReader::new(f)).ok()).and_then(|d| d.total_duration()).map(|d| d.as_secs())
        };
    }
    Track { path: p.to_path_buf(), artist, album, trackno, title, secs, genre, year, rg_track, rg_album }
}

/// Write edited tags to the file (creating a tag if it has none).
pub fn write_tags(p: &Path, e: &TagEdit) -> Result<(), String> {
    use lofty::config::WriteOptions;
    use lofty::prelude::*;
    use lofty::tag::{ItemKey, Tag};
    let mut tf = lofty::read_from_path(p).map_err(|e| e.to_string())?;
    if tf.primary_tag().is_none() {
        let tt = tf.primary_tag_type();
        tf.insert_tag(Tag::new(tt));
    }
    let tag = tf.primary_tag_mut().ok_or("This file can't hold tags.")?;
    let set = |tag: &mut Tag, k: ItemKey, v: &str| { if v.trim().is_empty() { tag.remove_key(&k); } else { tag.insert_text(k, v.trim().to_string()); } };
    set(tag, ItemKey::TrackArtist, &e.artist);
    set(tag, ItemKey::TrackTitle, &e.title);
    set(tag, ItemKey::AlbumTitle, &e.album);
    set(tag, ItemKey::TrackNumber, &e.trackno);
    set(tag, ItemKey::Genre, &e.genre);
    set(tag, ItemKey::RecordingDate, &e.year);
    tag.save_to_path(p, WriteOptions::default()).map_err(|e| e.to_string())
}

/// Cover picture: the first picture in the tags, else cover/folder/front image beside the file.
pub fn cover_bytes(p: &Path) -> Option<Vec<u8>> {
    use lofty::prelude::*;
    if let Ok(tf) = lofty::read_from_path(p) {
        for tag in tf.tags() {
            if let Some(pic) = tag.pictures().first() { return Some(pic.data().to_vec()); }
        }
    }
    let dir = p.parent()?;
    for name in ["cover", "folder", "front", "albumart", "Cover", "Folder", "Front"] {
        for ext in ["jpg", "jpeg", "png"] {
            if let Ok(b) = std::fs::read(dir.join(format!("{}.{}", name, ext))) { return Some(b); }
        }
    }
    None
}

fn walk(d: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    if depth > 8 { return; }
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out, depth + 1) } else { out.push(p) }
        }
    }
}

/// Paths listed in an .m3u/.m3u8 file, relative entries resolved against its folder.
pub fn read_m3u(file: &Path) -> Vec<PathBuf> {
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
    std::fs::read_to_string(file).unwrap_or_default().lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| { let p = PathBuf::from(l); if p.is_absolute() { p } else { dir.join(p) } })
        .collect()
}

pub struct Player {
    pub lists: Vec<Playlist>,
    pub active: usize,
    pub play_list: usize,
    pub current: Option<usize>,
    /// Track indices of the shown playlist that pass the search filter, in display order.
    pub view: Vec<usize>,
    pub filter: String,
    pub selected: BTreeSet<usize>,
    pub focus: Option<usize>,
    anchor: Option<usize>,
    pub paused: bool,
    audio: Option<(OutputStream, OutputStreamHandle)>,
    sink: Option<Sink>,
    rng: u64,
    perm: Vec<usize>,
    perm_pos: Option<usize>,
    pub order: usize,
    pub stop_after: bool,
    pub follow_cursor: bool,
    pub cursor_follows: bool,
    pub muted: bool,
    /// Volume slider 0..=100.
    pub volume: f32,
    sort_col: i32,
    sort_desc: bool,
    pub message: Option<String>,
    /// Playback queue: (playlist, file) played before the playback order continues.
    pub queue: Vec<(usize, PathBuf)>,
    undo: Vec<(usize, Vec<Track>)>,
    redo: Vec<(usize, Vec<Track>)>,
    clip: Vec<Track>,
    /// 0 off, 1 track, 2 album.
    pub rg_mode: usize,
    /// Play count and last-played time (unix seconds) per file.
    pub stats: HashMap<String, (u32, u64)>,
    counted: bool,
    /// Equalizer settings and the visualizer's sample tap, shared with the audio thread.
    pub dsp: Arc<DspShared>,
    pub library: Vec<Track>,
    pub folders: Vec<PathBuf>,
    pub dark: bool,
    pub resume: bool,
    /// Preamp (dB) for files with ReplayGain info and for files without it.
    pub rg_preamp: f32,
    pub norg_preamp: f32,
    pub show_panel: bool,
    pub show_genre: bool,
    pub show_date: bool,
    pub show_plays: bool,
    pub group: bool,
    pub rename_pattern: String,
}

fn stat_key(p: &Path) -> String { p.to_string_lossy().to_lowercase() }

impl Player {
    pub fn new() -> Self {
        let mut p = Player {
            lists: Self::load_lists(), active: 0, play_list: 0, current: None, view: Vec::new(), filter: String::new(),
            selected: BTreeSet::new(), focus: None, anchor: None, paused: false,
            audio: OutputStream::try_default().ok(), sink: None,
            rng: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1,
            perm: Vec::new(), perm_pos: None, order: 0, stop_after: false, follow_cursor: false, cursor_follows: true,
            muted: false, volume: 100.0, sort_col: -1, sort_desc: false, message: None,
            queue: Vec::new(), undo: Vec::new(), redo: Vec::new(), clip: Vec::new(), rg_mode: 1,
            stats: Self::load_stats(), counted: false,
            dsp: DspShared::new(), library: crate::tools::load_library(), folders: Vec::new(), dark: true, resume: true,
            rg_preamp: 0.0, norg_preamp: 0.0, show_panel: true, show_genre: false, show_date: false, show_plays: false, group: true,
            rename_pattern: "%tracknumber% - %artist% - %title%".into(),
        };
        p.rebuild_view();
        p
    }

    fn load_stats() -> HashMap<String, (u32, u64)> {
        std::fs::read_to_string(data_dir().join("stats.txt")).unwrap_or_default().lines().filter_map(|l| {
            let mut it = l.splitn(3, '\t');
            let c = it.next()?.parse().ok()?;
            let t = it.next()?.parse().ok()?;
            Some((it.next()?.to_string(), (c, t)))
        }).collect()
    }

    fn save_stats(&self) {
        let out: String = self.stats.iter().map(|(k, (c, t))| format!("{}\t{}\t{}\n", c, t, k)).collect();
        let _ = std::fs::write(data_dir().join("stats.txt"), out);
    }

    /// Settings and what was playing, saved on exit: key=value lines.
    pub fn save_session(&self) {
        let cur = self.playing().map(|t| t.path.to_string_lossy().to_string()).unwrap_or_default();
        let out = format!("volume={}\norder={}\nrg={}\nfollow={}\ncursor={}\nactive={}\nplay_list={}\nplaying={}\nposition={}\npaused={}\n",
            self.volume, self.order, self.rg_mode, self.follow_cursor as u8, self.cursor_follows as u8, self.active, self.play_list,
            cur, self.position(), self.paused as u8);
        let g = self.dsp.gains();
        let mut out = out;
        out += &format!("eq_on={}\neq_pre={}\neq={}\ntheme={}\nresume={}\nrg_pre={}\nnorg_pre={}\npanel={}\ncol_genre={}\ncol_date={}\ncol_plays={}\ngroup={}\nrename={}\n",
            self.dsp.enabled.load(std::sync::atomic::Ordering::Relaxed) as u8, self.dsp.preamp(),
            g.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(","), if self.dark { "dark" } else { "light" }, self.resume as u8,
            self.rg_preamp, self.norg_preamp, self.show_panel as u8, self.show_genre as u8, self.show_date as u8, self.show_plays as u8, self.group as u8,
            self.rename_pattern);
        for f in &self.folders { out += &format!("folder={}\n", f.display()); }
        let _ = std::fs::write(data_dir().join("session.txt"), out);
    }

    /// Restore settings; when `resume`, start the track that was playing at its saved position.
    pub fn load_session(&mut self, resume: bool) {
        let text = std::fs::read_to_string(data_dir().join("session.txt")).unwrap_or_default();
        let kv: HashMap<&str, &str> = text.lines().filter_map(|l| l.split_once('=')).collect();
        let num = |k: &str| kv.get(k).and_then(|v| v.parse::<f64>().ok());
        if let Some(v) = num("volume") { self.volume = (v as f32).clamp(0.0, 100.0); }
        if let Some(v) = num("order") { self.order = (v as usize).min(3); }
        if let Some(v) = num("rg") { self.rg_mode = (v as usize).min(2); }
        if let Some(v) = num("follow") { self.follow_cursor = v != 0.0; }
        if let Some(v) = num("cursor") { self.cursor_follows = v != 0.0; }
        let flag = |k: &str, d: bool| num(k).map(|v| v != 0.0).unwrap_or(d);
        self.dsp.set_enabled(flag("eq_on", false));
        if let Some(v) = num("eq_pre") { self.dsp.set_preamp(v as f32); }
        if let Some(eq) = kv.get("eq") { for (i, v) in eq.split(',').enumerate() { if let Ok(v) = v.parse::<f32>() { self.dsp.set_gain(i, v); } } }
        self.dark = kv.get("theme").map(|v| v.trim() != "light").unwrap_or(true);
        self.group = flag("group", true);
        self.resume = flag("resume", true);
        if let Some(v) = num("rg_pre") { self.rg_preamp = v as f32; }
        if let Some(v) = num("norg_pre") { self.norg_preamp = v as f32; }
        self.show_panel = flag("panel", true);
        self.show_genre = flag("col_genre", false);
        self.show_date = flag("col_date", false);
        self.show_plays = flag("col_plays", false);
        if let Some(r) = kv.get("rename") { if !r.trim().is_empty() { self.rename_pattern = r.to_string(); } }
        self.folders = text.lines().filter_map(|l| l.strip_prefix("folder=")).map(PathBuf::from).collect();
        let resume = resume && self.resume;
        if let Some(v) = num("active") { let a = v as usize; if a < self.lists.len() { self.active = usize::MAX; self.switch_to(a); } }
        let pl = num("play_list").map(|v| v as usize).filter(|&l| l < self.lists.len());
        let path = kv.get("playing").copied().unwrap_or("");
        if let (Some(l), false) = (pl, path.is_empty()) {
            if let Some(i) = self.lists[l].tracks.iter().position(|t| t.path.to_string_lossy() == path) {
                if resume {
                    self.start(l, i);
                    if let Some(pos) = num("position") { if let Some(s) = &self.sink { let _ = s.try_seek(Duration::from_secs_f64(pos)); } }
                    if num("paused") == Some(1.0) { self.pause(); }
                } else if l == self.active {
                    self.select_only(i);
                }
            }
        }
    }

    fn rnd(&mut self) -> u64 {
        self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17;
        self.rng
    }

    pub fn playing(&self) -> Option<&Track> {
        self.current.and_then(|c| self.lists.get(self.play_list).and_then(|l| l.tracks.get(c)))
    }

    pub fn tracks(&self) -> &Vec<Track> { &self.lists[self.active].tracks }

    /// playlists.txt: "#PLAYLIST name" lines followed by file paths. The older single-list file is read too.
    fn load_lists() -> Vec<Playlist> {
        let mut lists: Vec<Playlist> = Vec::new();
        let dir = data_dir();
        let text = std::fs::read_to_string(dir.join("playlists.txt"))
            .or_else(|_| std::fs::read_to_string(dir.join("playlist.txt")))
            .unwrap_or_default();
        for l in text.lines().filter(|l| !l.is_empty()) {
            if let Some(name) = l.strip_prefix("#PLAYLIST ") {
                lists.push(Playlist { name: name.to_string(), tracks: Vec::new() });
            } else {
                if lists.is_empty() { lists.push(Playlist { name: "Default Playlist".into(), tracks: Vec::new() }); }
                let p = PathBuf::from(l);
                if p.exists() { lists.last_mut().unwrap().tracks.push(make_track(&p)); }
            }
        }
        if lists.is_empty() { lists.push(Playlist { name: "Default Playlist".into(), tracks: Vec::new() }); }
        lists
    }

    pub fn save(&self) {
        let mut out = String::new();
        for pl in &self.lists {
            out += &format!("#PLAYLIST {}\n", pl.name);
            for t in &pl.tracks { out += &format!("{}\n", t.path.to_string_lossy()); }
        }
        let _ = std::fs::write(data_dir().join("playlists.txt"), out);
    }

    pub fn rebuild_view(&mut self) {
        let f = self.filter.trim().to_string();
        let pl = &self.lists[self.active];
        self.view = (0..pl.tracks.len()).filter(|&i| f.is_empty() || crate::tools::matches(&pl.tracks[i], &f)).collect();
        let n = pl.tracks.len();
        self.selected.retain(|&i| i < n);
        if self.focus.map(|f| f >= n).unwrap_or(false) { self.focus = None; }
    }

    fn after_edit(&mut self) {
        self.rebuild_view();
        self.save();
    }

    // ---- selection ----

    /// Click on a shown row: plain click selects it alone, Ctrl toggles, Shift selects a range.
    pub fn click_row(&mut self, row: usize, ctrl: bool, shift: bool) {
        let Some(&idx) = self.view.get(row) else { return };
        if shift {
            let a = self.anchor.and_then(|a| self.view.iter().position(|&i| i == a)).unwrap_or(row);
            if !ctrl { self.selected.clear(); }
            for r in a.min(row)..=a.max(row) { self.selected.insert(self.view[r]); }
        } else if ctrl {
            if !self.selected.remove(&idx) { self.selected.insert(idx); }
            self.anchor = Some(idx);
        } else {
            self.selected.clear();
            self.selected.insert(idx);
            self.anchor = Some(idx);
        }
        self.focus = Some(idx);
    }

    /// Up/down arrow: move the focus one row and select it.
    pub fn move_focus(&mut self, delta: i32) {
        if self.view.is_empty() { return; }
        let row = self.focus.and_then(|f| self.view.iter().position(|&i| i == f)).map(|r| r as i32 + delta).unwrap_or(0);
        let row = row.clamp(0, self.view.len() as i32 - 1) as usize;
        self.click_row(row, false, false);
    }

    pub fn select_all(&mut self) {
        self.selected = self.view.iter().copied().collect();
    }

    pub fn focus_row(&self) -> Option<usize> {
        self.focus.and_then(|f| self.view.iter().position(|&i| i == f))
    }

    fn select_only(&mut self, idx: usize) {
        self.selected.clear();
        self.selected.insert(idx);
        self.focus = Some(idx);
        self.anchor = Some(idx);
    }

    // ---- playlists ----

    pub fn add_paths(&mut self, paths: Vec<PathBuf>) {
        let mut files = Vec::new();
        for p in paths {
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if p.is_dir() { let mut v = Vec::new(); walk(&p, &mut v, 0); v.sort(); files.extend(v); }
            else if ext == "m3u" || ext == "m3u8" { files.extend(read_m3u(&p)); }
            else { files.push(p); }
        }
        let new: Vec<Track> = files.into_iter().filter(|p| p.exists() && is_audio(p)).map(|p| make_track(&p)).collect();
        if new.is_empty() { return; }
        self.edit_active(|t, _| t.extend(new));
    }

    pub fn switch_to(&mut self, i: usize) {
        if i < self.lists.len() && i != self.active {
            self.active = i;
            self.selected.clear();
            self.focus = None;
            self.anchor = None;
            self.filter.clear();
            self.rebuild_view();
        }
    }

    pub fn new_playlist(&mut self) {
        let n = self.lists.len() + 1;
        self.lists.push(Playlist { name: format!("New Playlist ({})", n), tracks: Vec::new() });
        let i = self.lists.len() - 1;
        self.switch_to(i);
        self.save();
    }

    pub fn rename(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() { return; }
        let a = self.active;
        self.lists[a].name = name.to_string();
        self.save();
    }

    pub fn remove_playlist(&mut self) {
        let a = self.active;
        if self.current.is_some() && self.play_list == a { self.stop(); }
        self.lists.remove(a);
        if self.lists.is_empty() { self.lists.push(Playlist { name: "Default Playlist".into(), tracks: Vec::new() }); }
        if self.play_list > a { self.play_list -= 1; }
        self.queue.retain(|(l, _)| *l != a);
        for (l, _) in self.queue.iter_mut() { if *l > a { *l -= 1; } }
        self.undo.clear();
        self.redo.clear();
        self.active = usize::MAX;
        self.switch_to(a.min(self.lists.len() - 1));
        self.save();
    }

    pub fn load_m3u(&mut self, f: &Path) {
        let name = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Playlist".into());
        let tracks = read_m3u(f).into_iter().filter(|p| p.exists() && is_audio(p)).map(|p| make_track(&p)).collect();
        self.lists.push(Playlist { name, tracks });
        let i = self.lists.len() - 1;
        self.switch_to(i);
        self.save();
    }

    pub fn save_m3u(&self, f: &Path) -> bool {
        let mut f = f.to_path_buf();
        if f.extension().is_none() { f.set_extension("m3u8"); }
        let mut out = String::from("#EXTM3U\n");
        for t in self.tracks() {
            out += &format!("#EXTINF:{},{} - {}\n{}\n", t.secs.map(|s| s as i64).unwrap_or(-1), t.artist, t.title, t.path.to_string_lossy());
        }
        std::fs::write(&f, out).is_ok()
    }

    pub fn clear(&mut self) {
        self.edit_active(|t, _| t.clear());
    }

    fn snapshot(&self) -> (usize, Vec<Track>) { (self.active, self.tracks().clone()) }

    /// Put back a saved playlist state, keeping the playing track if it is still there.
    fn restore(&mut self, (l, tracks): (usize, Vec<Track>)) {
        if l >= self.lists.len() { return; }
        self.switch_to(l);
        let cur = if self.play_list == l { self.playing().map(|t| t.path.clone()) } else { None };
        self.lists[l].tracks = tracks;
        self.selected.clear();
        self.focus = None;
        if self.play_list == l { self.perm.clear(); }
        if let Some(p) = cur {
            match self.lists[l].tracks.iter().position(|t| t.path == p) { Some(n) => self.current = Some(n), None => self.stop() }
        }
        self.after_edit();
    }

    pub fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            let now = (s.0, self.lists.get(s.0).map(|l| l.tracks.clone()).unwrap_or_default());
            self.redo.push(now);
            self.restore(s);
        }
    }

    pub fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            let now = (s.0, self.lists.get(s.0).map(|l| l.tracks.clone()).unwrap_or_default());
            self.undo.push(now);
            self.restore(s);
        }
    }

    fn selected_tracks(&self) -> Vec<Track> {
        self.selected.iter().filter_map(|&i| self.tracks().get(i).cloned()).collect()
    }

    pub fn copy(&mut self) { let c = self.selected_tracks(); if !c.is_empty() { self.clip = c; } }

    pub fn cut(&mut self) {
        let c = self.selected_tracks();
        if c.is_empty() { return; }
        self.clip = c;
        self.remove_selected();
    }

    /// Paste after the focused row (or at the end) and select what was pasted.
    pub fn paste(&mut self) {
        if self.clip.is_empty() { return; }
        let clip = self.clip.clone();
        let at = self.focus.map(|f| f + 1).unwrap_or(self.tracks().len()).min(self.tracks().len());
        let n = clip.len();
        self.edit_active(|t, _| { for (k, tr) in clip.into_iter().enumerate() { t.insert(at + k, tr); } });
        self.selected = (at..at + n).collect();
        self.focus = Some(at);
    }

    /// Move the selected rows one step up (-1) or down (+1).
    pub fn move_selected(&mut self, dir: i32) {
        let sel: Vec<usize> = self.selected.iter().copied().collect();
        if sel.is_empty() { return; }
        let n = self.tracks().len();
        if (dir < 0 && sel[0] == 0) || (dir > 0 && *sel.last().unwrap() + 1 >= n) { return; }
        self.edit_active(|t, _| {
            if dir < 0 { for &i in &sel { t.swap(i, i - 1); } } else { for &i in sel.iter().rev() { t.swap(i, i + 1); } }
        });
    }

    pub fn duplicate_playlist(&mut self) {
        let src = &self.lists[self.active];
        let pl = Playlist { name: format!("{} (copy)", src.name), tracks: src.tracks.clone() };
        self.lists.push(pl);
        let i = self.lists.len() - 1;
        self.switch_to(i);
        self.save();
    }

    /// Add the selected rows to the playback queue (in order).
    pub fn enqueue_selected(&mut self) {
        let a = self.active;
        let paths: Vec<PathBuf> = self.selected_tracks().into_iter().map(|t| t.path).collect();
        for p in paths { self.queue.push((a, p)); }
    }

    pub fn dequeue_selected(&mut self) {
        let a = self.active;
        let paths: Vec<PathBuf> = self.selected_tracks().into_iter().map(|t| t.path).collect();
        self.queue.retain(|(l, p)| !(*l == a && paths.contains(p)));
    }

    /// Queue positions (1-based) of a track in the shown playlist.
    pub fn queue_marks(&self, idx: usize) -> Vec<usize> {
        let Some(t) = self.tracks().get(idx) else { return Vec::new() };
        self.queue.iter().enumerate().filter(|(_, (l, p))| *l == self.active && *p == t.path).map(|(k, _)| k + 1).collect()
    }

    pub fn play_count(&self, p: &Path) -> (u32, u64) {
        self.stats.get(&stat_key(p)).copied().unwrap_or((0, 0))
    }

    /// Re-read tags of a file everywhere it appears.
    pub fn reload_file(&mut self, path: &Path) {
        let t = make_track(path);
        for l in self.lists.iter_mut() { for tr in l.tracks.iter_mut() { if tr.path == path { *tr = t.clone(); } } }
        self.save();
    }

    pub fn focused_track(&self) -> Option<&Track> { self.focus.and_then(|i| self.tracks().get(i)) }

    pub fn save_tags(&mut self, e: &TagEdit) -> Result<(), String> {
        let path = self.focused_path().ok_or("Nothing selected.")?;
        write_tags(&path, e)?;
        self.reload_file(&path);
        self.rebuild_view();
        Ok(())
    }

    /// Change the shown playlist's order or contents, keeping the playing track and selection.
    fn edit_active(&mut self, f: impl FnOnce(&mut Vec<Track>, &mut Player)) {
        let snap = self.snapshot();
        self.undo.push(snap);
        if self.undo.len() > UNDO_DEPTH { self.undo.remove(0); }
        self.redo.clear();
        let a = self.active;
        let here = self.play_list == a;
        let cur = if here { self.playing().map(|t| t.path.clone()) } else { None };
        let sel: Vec<PathBuf> = self.selected.iter().filter_map(|&i| self.tracks().get(i).map(|t| t.path.clone())).collect();
        let foc = self.focus.and_then(|i| self.tracks().get(i).map(|t| t.path.clone()));
        let mut tracks = std::mem::take(&mut self.lists[a].tracks);
        f(&mut tracks, self);
        self.lists[a].tracks = tracks;
        let find = |p: &PathBuf, ts: &Vec<Track>| ts.iter().position(|t| &t.path == p);
        self.selected = sel.iter().filter_map(|p| find(p, &self.lists[a].tracks)).collect();
        self.focus = foc.as_ref().and_then(|p| find(p, &self.lists[a].tracks));
        if here { self.perm.clear(); }
        if let Some(p) = cur {
            match find(&p, &self.lists[a].tracks) { Some(n) => self.current = Some(n), None => self.stop() }
        }
        self.after_edit();
    }

    pub fn sort_by(&mut self, col: i32, desc: bool) {
        let plays = self.stats.clone();
        self.edit_active(move |tracks, _| {
            let key = |t: &Track| -> (String, u64, String) { match col {
                1 => (format!("{}\u{1}{}", t.artist.to_lowercase(), t.album.to_lowercase()), t.trackno.unwrap_or(0) as u64, t.title.to_lowercase()),
                2 => (String::new(), t.trackno.unwrap_or(0) as u64, t.title.to_lowercase()),
                4 => (String::new(), t.secs.unwrap_or(0), String::new()),
                5 => (t.path.to_string_lossy().to_lowercase(), 0, String::new()),
                6 => (t.genre.to_lowercase(), 0, t.title.to_lowercase()),
                7 => (t.year.clone(), t.trackno.unwrap_or(0) as u64, t.title.to_lowercase()),
                8 => (String::new(), plays.get(&stat_key(&t.path)).map(|e| e.0 as u64).unwrap_or(0), t.title.to_lowercase()),
                _ => (t.title.to_lowercase(), 0, String::new()),
            }};
            tracks.sort_by(|a, b| key(a).cmp(&key(b)));
            if desc { tracks.reverse(); }
        });
    }

    /// Header click: sort by that column, a second click on it reverses.
    pub fn header_click(&mut self, col: i32) {
        if col == 0 { return; }
        self.sort_desc = self.sort_col == col && !self.sort_desc;
        self.sort_col = col;
        self.sort_by(col, self.sort_desc);
    }

    pub fn randomize(&mut self) {
        self.edit_active(|tracks, p| {
            for i in (1..tracks.len()).rev() { let j = (p.rnd() % (i as u64 + 1)) as usize; tracks.swap(i, j); }
        });
    }

    pub fn remove_selected(&mut self) {
        let sel: Vec<usize> = self.selected.iter().copied().collect();
        if sel.is_empty() { return; }
        self.edit_active(|tracks, _| { for &i in sel.iter().rev() { if i < tracks.len() { tracks.remove(i); } } });
        self.selected.clear();
    }

    pub fn crop(&mut self) {
        let sel: Vec<usize> = self.selected.iter().copied().collect();
        if sel.is_empty() { return; }
        self.edit_active(|tracks, _| { *tracks = sel.iter().filter_map(|&i| tracks.get(i).cloned()).collect(); });
    }

    pub fn remove_dupes(&mut self) {
        self.edit_active(|tracks, _| {
            let mut seen = std::collections::HashSet::new();
            tracks.retain(|t| seen.insert(t.path.to_string_lossy().to_lowercase()));
        });
    }

    pub fn remove_dead(&mut self) {
        self.edit_active(|tracks, _| tracks.retain(|t| t.path.exists()));
    }

    // ---- playback ----

    pub fn gain(&self) -> f32 {
        if self.muted || self.volume <= 0.0 { 0.0 } else { 10f32.powf(self.db() / 20.0) * self.rg_factor() }
    }

    /// ReplayGain scale for the playing track: album mode falls back to track gain and vice versa;
    /// the peak caps the scale so the loudest sample stays at full scale.
    pub fn rg_factor(&self) -> f32 {
        let Some(t) = self.playing() else { return 1.0 };
        if self.rg_mode == 0 { return 1.0; }
        let pick = match self.rg_mode { 1 => t.rg_track.or(t.rg_album), _ => t.rg_album.or(t.rg_track) };
        match pick {
            Some((g, peak)) => {
                let f = 10f32.powf((g + self.rg_preamp) / 20.0);
                match peak { Some(pk) if pk > 0.0 => f.min(1.0 / pk), _ => f }
            }
            None => 10f32.powf(self.norg_preamp / 20.0),
        }
    }

    pub fn set_rg_mode(&mut self, m: usize) {
        self.rg_mode = m.min(2);
        self.apply_gain();
    }

    pub fn apply_gain(&self) {
        if let Some(s) = &self.sink { s.set_volume(self.gain()); }
    }

    // ---- library and file operations ----

    /// Put tracks into the "Library Selection" playlist (made if missing) and show it.
    pub fn send_to_playlist(&mut self, tracks: Vec<Track>, name: &str) {
        let i = match self.lists.iter().position(|l| l.name == name) {
            Some(i) => i,
            None => { self.lists.push(Playlist { name: name.into(), tracks: Vec::new() }); self.lists.len() - 1 }
        };
        self.switch_to(i);
        self.active = i;
        self.edit_active(|t, _| *t = tracks);
        self.selected.clear();
        self.focus = None;
    }

    /// A file moved or was renamed: follow it everywhere.
    pub fn replace_path(&mut self, old: &Path, new: &Path) {
        for l in self.lists.iter_mut() { for t in l.tracks.iter_mut() { if t.path == old { t.path = new.to_path_buf(); } } }
        for t in self.library.iter_mut() { if t.path == old { t.path = new.to_path_buf(); } }
        for q in self.queue.iter_mut() { if q.1 == old { q.1 = new.to_path_buf(); } }
        if let Some(v) = self.stats.remove(&stat_key(old)) { self.stats.insert(stat_key(new), v); self.save_stats(); }
    }

    /// Files are gone: drop them from every playlist, the library and the queue.
    pub fn forget_paths(&mut self, gone: &[PathBuf]) {
        if self.playing().map(|t| gone.contains(&t.path)).unwrap_or(false) { self.stop(); }
        let cur = self.playing().map(|t| t.path.clone());
        for l in self.lists.iter_mut() { l.tracks.retain(|t| !gone.contains(&t.path)); }
        self.library.retain(|t| !gone.contains(&t.path));
        self.queue.retain(|q| !gone.contains(&q.1));
        if let Some(p) = cur { self.current = self.lists[self.play_list].tracks.iter().position(|t| t.path == p); }
        self.selected.clear();
        self.focus = None;
        self.perm.clear();
        self.after_edit();
        crate::tools::save_library(&self.library);
    }

    pub fn selected_list(&self) -> Vec<Track> { self.selected_tracks() }

    /// Release the playing file if it is one of these (so it can be renamed, moved or deleted).
    pub fn release_if_playing(&mut self, paths: &[PathBuf]) {
        if self.playing().map(|t| paths.contains(&t.path)).unwrap_or(false) { self.stop(); }
    }

    pub fn db(&self) -> f32 { MIN_DB * (100.0 - self.volume) / 100.0 }

    pub fn volume_text(&self) -> String {
        if self.muted { "muted".into() } else if self.volume <= 0.0 { "-∞ dB".into() } else { format!("{:.1} dB", self.db() + 0.0).replace("-0.0", "0.0") }
    }

    pub fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 100.0);
        if let Some(s) = &self.sink { s.set_volume(self.gain()); }
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if let Some(s) = &self.sink { s.set_volume(self.gain()); }
    }

    pub fn start(&mut self, list: usize, idx: usize) {
        if let Some(s) = self.sink.take() { s.stop(); }
        self.current = None;
        self.paused = false;
        let Some(t) = self.lists.get(list).and_then(|l| l.tracks.get(idx)) else { return };
        let path = t.path.clone();
        let Some((_, h)) = self.audio.as_ref() else { self.message = Some("No audio device.".into()); return };
        let Ok(sink) = Sink::try_new(h) else { return };
        // Decoder -> equalizer and visualizer tap -> output.
        let dsp = self.dsp.clone();
        let ok = if opusfile::is_opus(&path) {
            opusfile::decode(&path).map(|b| sink.append(Dsp::new(b.convert_samples::<f32>(), dsp))).is_some()
        } else {
            File::open(&path).ok().and_then(|f| Decoder::new(BufReader::new(f)).ok()).map(|d| sink.append(Dsp::new(d.convert_samples::<f32>(), dsp))).is_some()
        };
        if !ok { self.message = Some(format!("Could not open {}", path.display())); return; }
        self.sink = Some(sink);
        if self.play_list != list { self.perm.clear(); }
        self.play_list = list;
        self.current = Some(idx);
        self.counted = false;
        if let Some(s) = &self.sink { s.set_volume(self.gain()); }
        // Starting a queued track takes it off the queue.
        if let Some(k) = self.queue.iter().position(|(l, p)| *l == list && *p == path) { self.queue.remove(k); }
        if self.cursor_follows {
            if self.active != list { self.switch_to(list); }
            self.select_only(idx);
        }
    }

    pub fn play_focused(&mut self) {
        if let Some(i) = self.focus { let a = self.active; self.start(a, i); }
    }

    pub fn play(&mut self) {
        if self.paused {
            if let Some(s) = &self.sink { s.play(); }
            self.paused = false;
        } else if self.current.is_none() {
            let a = self.active;
            if let Some(i) = self.focus.or_else(|| self.view.first().copied()) { self.start(a, i); }
        }
    }

    pub fn pause(&mut self) {
        if self.current.is_none() { return; }
        self.paused = !self.paused;
        if let Some(s) = &self.sink { if self.paused { s.pause() } else { s.play() } }
    }

    pub fn stop(&mut self) {
        if let Some(s) = self.sink.take() { s.stop(); }
        self.current = None;
        self.paused = false;
    }

    /// (playlist, track) to play next by the playback order.
    /// dir: +1 next, -1 previous. auto: the track ended by itself.
    fn following(&mut self, dir: i32, auto: bool) -> Option<(usize, usize)> {
        // The playback queue comes first when moving forward; entries whose file is gone are skipped.
        if dir > 0 {
            while let Some((l, p)) = self.queue.first().cloned() {
                if let Some(i) = self.lists.get(l).and_then(|pl| pl.tracks.iter().position(|t| t.path == p)) { return Some((l, i)); }
                self.queue.remove(0);
            }
        }
        // Playback follows cursor (flag of 0x549156/0x549251/0x549336): a focused item other than
        // the playing one is played instead of stepping.
        if self.follow_cursor {
            if let Some(f) = self.focus {
                if self.play_list != self.active || Some(f) != self.current { return Some((self.active, f)); }
            }
        }
        let list = if self.current.is_some() { self.play_list } else { self.active };
        let n = self.lists[list].tracks.len();
        if n == 0 { return None; }
        let cur = if list == self.play_list { self.current.filter(|&c| c < n) } else { None };
        if self.order == 3 { return self.shuffle_step(list, dir).map(|i| (list, i)); }
        // Default 0x549156: no current track -> first (next) or last (previous).
        let Some(c) = cur else { return Some((list, if dir > 0 { 0 } else { n - 1 })) };
        // Repeat (track) 0x549336: only a manual next/previous moves on.
        if self.order == 2 && auto { return Some((list, c)); }
        // Repeat (playlist) 0x549251 (and manual moves in Repeat (track)) wrap; Default stops at the ends.
        let wrap = self.order == 1 || self.order == 2;
        let next = if dir > 0 {
            if c + 1 < n { Some(c + 1) } else if wrap { Some(0) } else { None }
        } else if c > 0 { Some(c - 1) } else if wrap { Some(n - 1) } else { None };
        next.map(|i| (list, i))
    }

    /// Shuffle: walk a random permutation so every track plays once before repeating.
    fn shuffle_step(&mut self, list: usize, dir: i32) -> Option<usize> {
        let n = self.lists[list].tracks.len();
        if n == 0 { return None; }
        if self.perm.len() != n {
            let mut p: Vec<usize> = (0..n).collect();
            for i in (1..n).rev() { let j = (self.rnd() % (i as u64 + 1)) as usize; p.swap(i, j); }
            self.perm = p;
            self.perm_pos = None;
        }
        if let Some(c) = self.current.filter(|_| self.play_list == list) { self.perm_pos = self.perm.iter().position(|&x| x == c); }
        let pos = match self.perm_pos {
            None => if dir > 0 { 0 } else { n - 1 },
            Some(p) => if dir > 0 { (p + 1) % n } else { (p + n - 1) % n },
        };
        self.perm_pos = Some(pos);
        Some(self.perm[pos])
    }

    pub fn next(&mut self) { if let Some((l, i)) = self.following(1, false) { self.start(l, i) } }
    pub fn prev(&mut self) { if let Some((l, i)) = self.following(-1, false) { self.start(l, i) } }

    pub fn random(&mut self) {
        let a = self.active;
        let n = self.lists[a].tracks.len();
        if n == 0 { return; }
        let mut r = (self.rnd() % n as u64) as usize;
        if n > 1 && self.play_list == a && Some(r) == self.current { r = (r + 1) % n; }
        self.start(a, r);
    }

    pub fn position(&self) -> f64 {
        self.sink.as_ref().map(|s| s.get_pos().as_secs_f64()).unwrap_or(0.0)
    }

    pub fn fraction(&self) -> f32 {
        match self.playing().and_then(|t| t.secs) {
            Some(len) if len > 0 => (self.position() / len as f64).min(1.0) as f32,
            _ => 0.0,
        }
    }

    pub fn seek_fraction(&mut self, f: f32) {
        if let (Some(s), Some(len)) = (&self.sink, self.playing().and_then(|t| t.secs)) {
            let want = f.clamp(0.0, 1.0) as f64 * len as f64;
            if (want - s.get_pos().as_secs_f64()).abs() > 1.0 { let _ = s.try_seek(Duration::from_secs_f64(want)); }
        }
    }

    pub fn seek_by(&mut self, delta: f64) {
        if let Some(s) = &self.sink {
            let len = self.playing().and_then(|t| t.secs).unwrap_or(u64::MAX) as f64;
            let to = (s.get_pos().as_secs_f64() + delta).clamp(0.0, (len - 1.0).max(0.0));
            let _ = s.try_seek(Duration::from_secs_f64(to));
        }
    }

    /// Called a few times a second: moves on when the track has ended. Returns true if the track changed.
    pub fn tick(&mut self) -> bool {
        let ended = self.current.is_some() && self.sink.as_ref().map(|s| s.empty()).unwrap_or(false);
        // Playback statistics: count a play after a minute (or at the end of shorter tracks).
        if !self.counted && self.current.is_some() && (ended || self.position() >= PLAYED_AFTER_SECS) {
            self.counted = true;
            if let Some(p) = self.playing().map(|t| stat_key(&t.path)) {
                let e = self.stats.entry(p).or_insert((0, 0));
                e.0 += 1;
                e.1 = now_secs();
                self.save_stats();
            }
        }
        if !ended { return false; }
        if std::mem::take(&mut self.stop_after) { self.stop(); return true; }
        match self.following(1, true) { Some((l, i)) => self.start(l, i), None => self.stop() }
        true
    }

    pub fn status_text(&self) -> String {
        if let Some(m) = &self.message { return m.clone(); }
        match self.playing() {
            Some(t) => {
                let ext = t.path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
                format!("{} | {} | {} - {} | {}", if self.paused { "Paused" } else { "Playing" }, ext, t.artist, t.title, self.lists[self.play_list].name)
            }
            None => {
                let ts = self.tracks();
                let (n, total, what) = if self.selected.len() > 1 {
                    (self.selected.len(), self.selected.iter().filter_map(|&i| ts.get(i).and_then(|t| t.secs)).sum::<u64>(), "selected")
                } else {
                    (ts.len(), ts.iter().filter_map(|t| t.secs).sum::<u64>(), "in playlist")
                };
                format!("Stopped. {} item{} {}, total length {}", n, if n == 1 { "" } else { "s" }, what, fmt_time(total))
            }
        }
    }

    pub fn time_text(&self) -> String {
        match self.playing() {
            Some(t) => format!("{} / {}", fmt_time(self.position() as u64), t.secs.map(fmt_time).unwrap_or("?".into())),
            None => String::new(),
        }
    }

    /// Technical details and statistics of the focused track (the editable tags are shown separately).
    pub fn properties_text(&self) -> Option<String> {
        let t = self.focused_track()?.clone();
        let mut info = format!("Length: {}\n", t.secs.map(fmt_time).unwrap_or("?".into()));
        if let Ok(tf) = lofty::read_from_path(&t.path) {
            use lofty::prelude::*;
            let p = tf.properties();
            if let Some(b) = p.audio_bitrate() { info += &format!("Bitrate: {} kbps\n", b); }
            if let Some(r) = p.sample_rate() { info += &format!("Sample rate: {} Hz\n", r); }
            if let Some(c) = p.channels() { info += &format!("Channels: {}\n", c); }
            if let Some(b) = p.bit_depth() { info += &format!("Bits per sample: {}\n", b); }
        }
        let fmt_rg = |r: Option<(f32, Option<f32>)>| r.map(|(g, pk)| format!("{:+.2} dB{}", g, pk.map(|p| format!(", peak {:.6}", p)).unwrap_or_default())).unwrap_or("none".into());
        info += &format!("ReplayGain track: {}\nReplayGain album: {}\n", fmt_rg(t.rg_track), fmt_rg(t.rg_album));
        let (count, last) = self.play_count(&t.path);
        info += &format!("Play count: {}\n", count);
        if last > 0 { info += &format!("Last played: {} days ago\n", (now_secs().saturating_sub(last)) / 86400); }
        let size = std::fs::metadata(&t.path).map(|m| m.len()).unwrap_or(0);
        info += &format!("File size: {:.1} MB\nPath: {}", size as f64 / 1_048_576.0, t.path.display());
        Some(info)
    }

    /// Track whose details the side panel shows: the playing one, else the focused one.
    pub fn panel_track(&self) -> Option<&Track> {
        self.playing().or_else(|| self.focused_track())
    }

    pub fn focused_path(&self) -> Option<PathBuf> {
        self.focus.and_then(|i| self.tracks().get(i)).map(|t| t.path.clone())
    }
}
