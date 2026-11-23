//! Longer jobs and helpers: media library scanning, search queries, file operations,
//! ReplayGain scanning, WAV conversion and global media keys.
use crate::core::{data_dir, is_audio, make_track, Track};
use crate::opusfile;
use rodio::{Decoder, Source};
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

// ---------- search queries ----------

/// Does a track match a search query? Words must all match; `field:value` limits a word to one
/// field (artist, album, title, genre, date/year, path); a leading `-` excludes.
pub fn matches(t: &Track, query: &str) -> bool {
    query.split_whitespace().all(|raw| {
        let (neg, w) = match raw.strip_prefix('-') { Some(r) if !r.is_empty() => (true, r), _ => (false, raw) };
        let w = w.to_lowercase();
        let hit = match w.split_once(':') {
            Some((field, val)) if !val.is_empty() => {
                let f = match field {
                    "artist" => t.artist.clone(),
                    "album" => t.album.clone(),
                    "title" => t.title.clone(),
                    "genre" => t.genre.clone(),
                    "date" | "year" => t.year.clone(),
                    "path" | "file" => t.path.to_string_lossy().to_string(),
                    _ => format!("{} {} {} {}", t.artist, t.album, t.title, t.genre),
                };
                f.to_lowercase().contains(val)
            }
            _ => [&t.artist, &t.album, &t.title, &t.genre, &t.year].iter().any(|s| s.to_lowercase().contains(&w)),
        };
        hit != neg
    })
}

// ---------- media library ----------

fn esc(s: &str) -> String { s.replace(['\t', '\n', '\r'], " ") }

fn rg_str(r: Option<(f32, Option<f32>)>) -> (String, String) {
    match r { Some((g, p)) => (g.to_string(), p.map(|p| p.to_string()).unwrap_or_default()), None => (String::new(), String::new()) }
}

fn rg_parse(g: &str, p: &str) -> Option<(f32, Option<f32>)> {
    g.parse().ok().map(|g| (g, p.parse().ok()))
}

pub fn track_line(t: &Track) -> String {
    let (tg, tp) = rg_str(t.rg_track);
    let (ag, ap) = rg_str(t.rg_album);
    [t.path.to_string_lossy().to_string(), esc(&t.artist), esc(&t.album), t.trackno.map(|n| n.to_string()).unwrap_or_default(),
     esc(&t.title), t.secs.map(|s| s.to_string()).unwrap_or_default(), esc(&t.genre), esc(&t.year), tg, tp, ag, ap].join("\t")
}

pub fn track_from_line(l: &str) -> Option<Track> {
    let f: Vec<&str> = l.split('\t').collect();
    if f.len() < 12 { return None; }
    Some(Track {
        path: PathBuf::from(f[0]), artist: f[1].into(), album: f[2].into(), trackno: f[3].parse().ok(), title: f[4].into(),
        secs: f[5].parse().ok(), genre: f[6].into(), year: f[7].into(), rg_track: rg_parse(f[8], f[9]), rg_album: rg_parse(f[10], f[11]),
    })
}

pub fn load_library() -> Vec<Track> {
    std::fs::read_to_string(data_dir().join("library.txt")).unwrap_or_default().lines().filter_map(track_from_line).collect()
}

pub fn save_library(tracks: &[Track]) {
    let out: String = tracks.iter().map(|t| track_line(t) + "\n").collect();
    let _ = std::fs::write(data_dir().join("library.txt"), out);
}

fn walk(d: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    if depth > 16 { return; }
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out, depth + 1) } else if is_audio(&p) { out.push(p) }
        }
    }
}

/// Scan the music folders: files already known keep their cached details, new files are read.
/// `progress(done, total)` is called now and then.
pub fn scan_library(folders: &[PathBuf], known: &[Track], mut progress: impl FnMut(usize, usize)) -> Vec<Track> {
    let mut files = Vec::new();
    for f in folders { walk(f, &mut files, 0); }
    files.sort();
    files.dedup();
    let cache: HashMap<&Path, &Track> = known.iter().map(|t| (t.path.as_path(), t)).collect();
    let total = files.len();
    files.into_iter().enumerate().map(|(i, p)| {
        if i % 50 == 0 { progress(i, total); }
        cache.get(p.as_path()).map(|t| (*t).clone()).unwrap_or_else(|| make_track(&p))
    }).collect()
}

/// Album list rows: artists (sorted, case-insensitive) with their albums.
pub struct AlbumNode {
    pub artist: String,
    pub albums: Vec<String>,
}

pub fn album_tree(lib: &[Track], filter: &str) -> Vec<AlbumNode> {
    let mut map: std::collections::BTreeMap<String, (String, std::collections::BTreeMap<String, String>)> = Default::default();
    for t in lib.iter().filter(|t| filter.is_empty() || matches(t, filter)) {
        let artist = if t.artist.is_empty() { "?".to_string() } else { t.artist.clone() };
        let album = if t.album.is_empty() { "?".to_string() } else { t.album.clone() };
        let e = map.entry(artist.to_lowercase()).or_insert_with(|| (artist.clone(), Default::default()));
        e.1.entry(album.to_lowercase()).or_insert(album);
    }
    map.into_values().map(|(artist, albums)| AlbumNode { artist, albums: albums.into_values().collect() }).collect()
}

/// Library tracks of an artist (and album), sorted by album then track number.
pub fn tracks_of(lib: &[Track], artist: &str, album: Option<&str>) -> Vec<Track> {
    let norm = |s: &str| if s.is_empty() { "?".to_string() } else { s.to_lowercase() };
    let mut v: Vec<Track> = lib.iter().filter(|t| norm(&t.artist) == artist.to_lowercase() && album.map(|a| norm(&t.album) == a.to_lowercase()).unwrap_or(true)).cloned().collect();
    v.sort_by(|a, b| (a.album.to_lowercase(), a.trackno.unwrap_or(0), a.path.clone()).cmp(&(b.album.to_lowercase(), b.trackno.unwrap_or(0), b.path.clone())));
    v
}

// ---------- decoding ----------

/// Whole file as interleaved f32 samples: (channels, sample rate, samples).
pub fn decode_all(p: &Path) -> Option<(u16, u32, Vec<f32>)> {
    if opusfile::is_opus(p) {
        let b = opusfile::decode(p)?;
        let (c, r) = (b.channels(), b.sample_rate());
        return Some((c, r, b.convert_samples::<f32>().collect()));
    }
    let d = Decoder::new(BufReader::new(File::open(p).ok()?)).ok()?;
    let (c, r) = (d.channels(), d.sample_rate());
    Some((c, r, d.convert_samples::<f32>().collect()))
}

// ---------- ReplayGain scanner ----------

pub struct RgResult {
    pub path: PathBuf,
    pub track: (f32, f32),
    pub album: Option<(f32, f32)>,
}

/// ReplayGain 2.0 reference loudness (LUFS).
pub const RG_REFERENCE_LUFS: f64 = -18.0;

/// Scan files with EBU R128; tracks sharing an album tag also get album gain.
pub fn scan_replaygain(tracks: &[Track], mut progress: impl FnMut(usize, usize)) -> Vec<RgResult> {
    use ebur128::{EbuR128, Mode};
    let mut out = Vec::new();
    let mut meters: Vec<(String, EbuR128, f32, usize)> = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        progress(i, tracks.len());
        let Some((ch, rate, samples)) = decode_all(&t.path) else { continue };
        let Ok(mut m) = EbuR128::new(ch as u32, rate, Mode::I | Mode::SAMPLE_PEAK) else { continue };
        if m.add_frames_f32(&samples).is_err() { continue; }
        let Ok(l) = m.loudness_global() else { continue };
        let peak = (0..ch as u32).filter_map(|c| m.sample_peak(c).ok()).fold(0.0f64, f64::max) as f32;
        out.push(RgResult { path: t.path.clone(), track: ((RG_REFERENCE_LUFS - l) as f32, peak), album: None });
        meters.push((t.album.to_lowercase(), m, peak, out.len() - 1));
    }
    let mut albums: HashMap<String, Vec<usize>> = HashMap::new();
    for (k, (album, _, _, _)) in meters.iter().enumerate() { if !album.is_empty() { albums.entry(album.clone()).or_default().push(k); } }
    for idx in albums.values() {
        let ms: Vec<&EbuR128> = idx.iter().map(|&k| &meters[k].1).collect();
        if let Ok(l) = EbuR128::loudness_global_multiple(ms.into_iter()) {
            let peak = idx.iter().map(|&k| meters[k].2).fold(0.0f32, f32::max);
            for &k in idx { out[meters[k].3].album = Some(((RG_REFERENCE_LUFS - l) as f32, peak)); }
        }
    }
    progress(tracks.len(), tracks.len());
    out
}

pub fn write_replaygain(r: &RgResult) -> Result<(), String> {
    use lofty::config::WriteOptions;
    use lofty::prelude::*;
    use lofty::tag::{ItemKey, Tag};
    let mut tf = lofty::read_from_path(&r.path).map_err(|e| e.to_string())?;
    if tf.primary_tag().is_none() { let tt = tf.primary_tag_type(); tf.insert_tag(Tag::new(tt)); }
    let tag = tf.primary_tag_mut().ok_or("no tag")?;
    tag.insert_text(ItemKey::ReplayGainTrackGain, format!("{:.2} dB", r.track.0));
    tag.insert_text(ItemKey::ReplayGainTrackPeak, format!("{:.6}", r.track.1));
    if let Some((g, p)) = r.album {
        tag.insert_text(ItemKey::ReplayGainAlbumGain, format!("{:.2} dB", g));
        tag.insert_text(ItemKey::ReplayGainAlbumPeak, format!("{:.6}", p));
    }
    tag.save_to_path(&r.path, WriteOptions::default()).map_err(|e| e.to_string())
}

// ---------- converter ----------

/// Decode to a 16-bit WAV file in `dir`; returns the written path.
pub fn convert_to_wav(t: &Track, dir: &Path) -> Result<PathBuf, String> {
    let (ch, rate, samples) = decode_all(&t.path).ok_or("could not decode")?;
    let stem = t.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "track".into());
    let mut out = dir.join(format!("{}.wav", stem));
    let mut n = 2;
    while out.exists() { out = dir.join(format!("{} ({}).wav", stem, n)); n += 1; }
    let spec = hound::WavSpec { channels: ch, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(&out, spec).map_err(|e| e.to_string())?;
    for s in samples { w.write_sample((s.clamp(-1.0, 1.0) * 32767.0) as i16).map_err(|e| e.to_string())?; }
    w.finalize().map_err(|e| e.to_string())?;
    Ok(out)
}

// ---------- file operations ----------

/// Title formatting for file names: %artist% %title% %album% %tracknumber% %date% %genre% %filename%.
pub fn format_name(t: &Track, pattern: &str) -> String {
    let stem = t.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let s = pattern
        .replace("%artist%", &t.artist).replace("%title%", &t.title).replace("%album%", &t.album)
        .replace("%tracknumber%", &t.trackno.map(|n| format!("{:02}", n)).unwrap_or_default())
        .replace("%date%", &t.year).replace("%genre%", &t.genre).replace("%filename%", &stem);
    let clean: String = s.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    clean.trim().trim_end_matches('.').to_string()
}

/// Rename a file by pattern beside itself; returns the new path.
pub fn rename_by_pattern(t: &Track, pattern: &str) -> Result<PathBuf, String> {
    let name = format_name(t, pattern);
    if name.is_empty() { return Err("empty name".into()); }
    let ext = t.path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
    let target = t.path.with_file_name(if ext.is_empty() { name } else { format!("{}.{}", name, ext) });
    if target == t.path { return Ok(target); }
    if target.exists() { return Err(format!("{} already exists", target.display())); }
    std::fs::rename(&t.path, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

/// Move a file into a folder (copy and delete across drives); returns the new path.
pub fn move_to(p: &Path, dir: &Path) -> Result<PathBuf, String> {
    let target = dir.join(p.file_name().ok_or("no file name")?);
    if target.exists() { return Err(format!("{} already exists", target.display())); }
    if std::fs::rename(p, &target).is_err() {
        std::fs::copy(p, &target).map_err(|e| e.to_string())?;
        std::fs::remove_file(p).map_err(|e| e.to_string())?;
    }
    Ok(target)
}

// ---------- global media keys ----------

/// Listen for the keyboard's media keys anywhere in Windows and pass them on as action names.
#[cfg(windows)]
pub fn media_keys(send: impl Fn(&'static str) + Send + 'static) {
    std::thread::spawn(move || unsafe {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::RegisterHotKey;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};
        let keys: [(i32, u32, &'static str); 4] = [(1, 0xB3, "pause-or-play"), (2, 0xB0, "next"), (3, 0xB1, "prev"), (4, 0xB2, "stop")];
        let mut any = false;
        for (id, vk, _) in keys { any |= RegisterHotKey(0, id, 0, vk) != 0; }
        if !any { return; }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                if let Some((_, _, a)) = keys.iter().find(|(id, _, _)| *id as usize == msg.wParam) { send(a); }
            }
        }
    });
}

#[cfg(not(windows))]
pub fn media_keys(_send: impl Fn(&'static str) + Send + 'static) {}
