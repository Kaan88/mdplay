"""One-off edit of src/core.rs for the third feature batch."""
import sys
p = sys.argv[1]
s = open(p, encoding="utf8").read()


def rep(old, new):
    global s
    if old not in s:
        sys.exit("missing: " + old[:70])
    s = s.replace(old, new, 1)


rep("fn data_dir() -> PathBuf {", "pub fn data_dir() -> PathBuf {")
rep("use crate::opusfile;", "use crate::dsp::{Dsp, DspShared};\nuse crate::opusfile;\nuse std::sync::Arc;")

rep("""    counted: bool,
}""", """    counted: bool,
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
    pub rename_pattern: String,
}""")
rep("""            stats: Self::load_stats(), counted: false,""", """            stats: Self::load_stats(), counted: false,
            dsp: DspShared::new(), library: crate::tools::load_library(), folders: Vec::new(), dark: false, resume: true,
            rg_preamp: 0.0, norg_preamp: 0.0, show_panel: true, show_genre: false, show_date: false, show_plays: false,
            rename_pattern: "%tracknumber% - %artist% - %title%".into(),""")

rep("""        let _ = std::fs::write(data_dir().join("session.txt"), out);
    }""", """        let g = self.dsp.gains();
        let mut out = out;
        out += &format!("eq_on={}\\neq_pre={}\\neq={}\\ndark={}\\nresume={}\\nrg_pre={}\\nnorg_pre={}\\npanel={}\\ncol_genre={}\\ncol_date={}\\ncol_plays={}\\nrename={}\\n",
            self.dsp.enabled.load(std::sync::atomic::Ordering::Relaxed) as u8, self.dsp.preamp(),
            g.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(","), self.dark as u8, self.resume as u8,
            self.rg_preamp, self.norg_preamp, self.show_panel as u8, self.show_genre as u8, self.show_date as u8, self.show_plays as u8,
            self.rename_pattern);
        for f in &self.folders { out += &format!("folder={}\\n", f.display()); }
        let _ = std::fs::write(data_dir().join("session.txt"), out);
    }""")
rep("""        if let Some(v) = num("cursor") { self.cursor_follows = v != 0.0; }""", """        if let Some(v) = num("cursor") { self.cursor_follows = v != 0.0; }
        let flag = |k: &str, d: bool| num(k).map(|v| v != 0.0).unwrap_or(d);
        self.dsp.set_enabled(flag("eq_on", false));
        if let Some(v) = num("eq_pre") { self.dsp.set_preamp(v as f32); }
        if let Some(eq) = kv.get("eq") { for (i, v) in eq.split(',').enumerate() { if let Ok(v) = v.parse::<f32>() { self.dsp.set_gain(i, v); } } }
        self.dark = flag("dark", false);
        self.resume = flag("resume", true);
        if let Some(v) = num("rg_pre") { self.rg_preamp = v as f32; }
        if let Some(v) = num("norg_pre") { self.norg_preamp = v as f32; }
        self.show_panel = flag("panel", true);
        self.show_genre = flag("col_genre", false);
        self.show_date = flag("col_date", false);
        self.show_plays = flag("col_plays", false);
        if let Some(r) = kv.get("rename") { if !r.trim().is_empty() { self.rename_pattern = r.to_string(); } }
        self.folders = text.lines().filter_map(|l| l.strip_prefix("folder=")).map(PathBuf::from).collect();
        let resume = resume && self.resume;""")

rep("""        let f = self.filter.to_lowercase();
        let pl = &self.lists[self.active];
        self.view = (0..pl.tracks.len()).filter(|&i| {
            if f.is_empty() { return true; }
            let t = &pl.tracks[i];
            f.split_whitespace().all(|w| t.artist.to_lowercase().contains(w) || t.album.to_lowercase().contains(w) || t.title.to_lowercase().contains(w))
        }).collect();""", """        let f = self.filter.trim().to_string();
        let pl = &self.lists[self.active];
        self.view = (0..pl.tracks.len()).filter(|&i| f.is_empty() || crate::tools::matches(&pl.tracks[i], &f)).collect();""")

rep("""                5 => (t.path.to_string_lossy().to_lowercase(), 0, String::new()),""", """                5 => (t.path.to_string_lossy().to_lowercase(), 0, String::new()),
                6 => (t.genre.to_lowercase(), 0, t.title.to_lowercase()),
                7 => (t.year.clone(), t.trackno.unwrap_or(0) as u64, t.title.to_lowercase()),
                8 => (String::new(), plays.get(&stat_key(&t.path)).map(|e| e.0 as u64).unwrap_or(0), t.title.to_lowercase()),""")
rep("""    pub fn sort_by(&mut self, col: i32, desc: bool) {
        self.edit_active(|tracks, _| {""", """    pub fn sort_by(&mut self, col: i32, desc: bool) {
        let plays = self.stats.clone();
        self.edit_active(move |tracks, _| {""")

rep("""            None => 1.0,
        }
    }""", """            None => 10f32.powf(self.norg_preamp / 20.0),
        }
    }""")
rep("""                let f = 10f32.powf(g / 20.0);""", """                let f = 10f32.powf((g + self.rg_preamp) / 20.0);""")
rep("""        let Some(t) = self.playing() else { return 1.0 };
        let pick = match self.rg_mode { 1 => t.rg_track.or(t.rg_album), 2 => t.rg_album.or(t.rg_track), _ => None };""",
    """        let Some(t) = self.playing() else { return 1.0 };
        if self.rg_mode == 0 { return 1.0; }
        let pick = match self.rg_mode { 1 => t.rg_track.or(t.rg_album), _ => t.rg_album.or(t.rg_track) };""")
rep("""    pub fn set_rg_mode(&mut self, m: usize) {
        self.rg_mode = m.min(2);
        if let Some(s) = &self.sink { s.set_volume(self.gain()); }
    }""", """    pub fn set_rg_mode(&mut self, m: usize) {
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
    }""")

rep("""        let ok = if opusfile::is_opus(&path) {
            opusfile::decode(&path).map(|b| sink.append(b)).is_some()
        } else {
            File::open(&path).ok().and_then(|f| Decoder::new(BufReader::new(f)).ok()).map(|d| sink.append(d)).is_some()
        };""", """        // Decoder -> equalizer and visualizer tap -> output.
        let dsp = self.dsp.clone();
        let ok = if opusfile::is_opus(&path) {
            opusfile::decode(&path).map(|b| sink.append(Dsp::new(b.convert_samples::<f32>(), dsp))).is_some()
        } else {
            File::open(&path).ok().and_then(|f| Decoder::new(BufReader::new(f)).ok()).map(|d| sink.append(Dsp::new(d.convert_samples::<f32>(), dsp))).is_some()
        };""")
open(p, "w", encoding="utf8").write(s)
print("ok")
