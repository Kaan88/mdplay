//! Sources and parsing for the Lyrics pane. All filesystem and network work runs on a worker.
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;
use windows_sys::Win32::Globalization::{MultiByteToWideChar, NormalizationKC, NormalizeString};

pub(crate) mod online;
pub use online::Version;
const LIMIT: usize = 1024 * 1024;

#[derive(Default, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Track {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub seconds: u32,
}

// FNV-1a over length-prefixed fields. Persisted keys must not depend on
// Rust's Hash implementations, pointer width or native byte order.
pub(crate) fn fingerprint(fields: &[&[u8]]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for field in fields {
        for b in (field.len() as u64)
            .to_le_bytes()
            .iter()
            .chain(field.iter())
        {
            h = (h ^ u64::from(*b)).wrapping_mul(0x100000001b3);
        }
    }
    h
}
impl Track {
    pub fn id(&self, identity: &str) -> String {
        let hash = fingerprint(&[
            identity.as_bytes(),
            self.artist.as_bytes(),
            self.title.as_bytes(),
            self.album.as_bytes(),
            &self.seconds.to_le_bytes(),
        ]);
        format!("{hash:016x}")
    }
}

fn nfkc(s: &str) -> String {
    let wide: Vec<_> = s.encode_utf16().collect();
    if wide.is_empty() {
        return String::new();
    }
    // SAFETY: explicit UTF-16 lengths, first query the output capacity.
    unsafe {
        let n = NormalizeString(
            NormalizationKC,
            wide.as_ptr(),
            wide.len() as i32,
            std::ptr::null_mut(),
            0,
        );
        if n <= 0 {
            return s.into();
        }
        let mut out = vec![0; n as usize];
        let used = NormalizeString(
            NormalizationKC,
            wide.as_ptr(),
            wide.len() as i32,
            out.as_mut_ptr(),
            n,
        );
        if used <= 0 {
            return s.into();
        }
        String::from_utf16_lossy(&out[..used as usize])
    }
}

// Default (non-Turkic) full fold. Upper then lower expands ligatures, sharp s and
// unifies final sigma. Preserve the dotless i and fold Cherokee to uppercase.
pub(crate) fn key(s: &str) -> String {
    let mut folded = String::new();
    for c in nfkc(s).chars() {
        match c {
            'ı' => folded.push(c),
            'ẞ' => folded.push_str("ss"),
            '\u{13a0}'..='\u{13ff}' | '\u{ab70}'..='\u{abbf}' => folded.extend(c.to_uppercase()),
            _ => folded.extend(c.to_uppercase().flat_map(char::to_lowercase)),
        }
    }
    nfkc(&folded)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode(bytes: &[u8]) -> String {
    if bytes.starts_with(&[255, 254])
        || bytes
            .as_chunks::<2>()
            .0
            .iter()
            .take(64)
            .filter(|b| b[1] == 0)
            .count()
            >= 2
    {
        let bytes = bytes.strip_prefix(&[255, 254]).unwrap_or(bytes);
        return char::decode_utf16(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_le_bytes([p[0], p[1]])),
        )
        .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    }
    let bytes = bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes);
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.into();
    }
    let mut wide = vec![0; bytes.len()];
    // SAFETY: both buffers have bytes.len() elements. CP_ACP uses the system legacy code page.
    let used = unsafe {
        MultiByteToWideChar(
            0,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            wide.as_mut_ptr(),
            wide.len() as i32,
        )
    };
    if used > 0 {
        String::from_utf16_lossy(&wide[..used as usize])
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn stamp(tag: &str) -> Option<i64> {
    fn digits(s: &str) -> Option<i64> {
        if s.is_empty() || s.len() > 6 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    }
    let (left, sec) = tag.rsplit_once(':')?;
    let minutes = if let Some((h, m)) = left.split_once(':') {
        let m = digits(m)?;
        if m >= 60 {
            return None;
        }
        digits(h)? * 60 + m
    } else {
        digits(left)?
    };
    let (sec, frac) = if let Some((s, f)) = sec.split_once('.') {
        (
            s,
            digits(f)?
                * match f.len() {
                    1 => 100,
                    2 => 10,
                    3 => 1,
                    _ => return None,
                },
        )
    } else {
        (sec, 0)
    };
    if sec.len() != 2 {
        return None;
    }
    let sec = digits(sec)?;
    (sec < 60).then_some((minutes * 60 + sec) * 1000 + frac)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub source: &'static str,
    pub local: Option<PathBuf>,
    pub raw: String,
    pub lines: Vec<(Option<i64>, String)>,
    pub synced: bool,
}
impl Song {
    pub fn parse(raw: String, source: &'static str) -> Option<Self> {
        let mut lines = Vec::new();
        let mut offset = 0i32;
        let mut synced = false;
        let mut expanded = 0usize;
        for row in raw.trim_start_matches('\u{feff}').lines() {
            let mut text = row.trim();
            let mut times = Vec::new();
            let mut tags = false;
            while let Some((tag, rest)) = text.strip_prefix('[').and_then(|s| s.split_once(']')) {
                if let Some(ms) = stamp(tag) {
                    times.push(ms)
                } else if let Some((name, value)) = tag.split_once(':') {
                    if name.eq_ignore_ascii_case("offset")
                        && let Ok(v) = value.trim().parse()
                    {
                        offset = v
                    }
                } else if !tag.starts_with(|c: char| c.is_ascii_digit()) {
                    break;
                }
                tags = true;
                text = rest.trim_start();
            }
            if times.is_empty() && tags && text.is_empty() {
                continue;
            }
            synced |= !times.is_empty();
            let count = times.len().max(1);
            expanded = expanded.saturating_add(count.saturating_mul(text.len()));
            if expanded > LIMIT * 2 || lines.len() + count > 20000 {
                return None;
            }
            if times.is_empty() {
                lines.push((None, text.to_string()))
            } else {
                lines.extend(times.into_iter().map(|t| (Some(t), text.to_string())))
            }
        }
        if !lines.iter().any(|(_, s)| !s.is_empty()) {
            return None;
        }
        // A malformed or unstamped verse travels with its preceding cue. It
        // remains readable, but never becomes a seek target or a timed pause.
        if synced {
            let mut previous = i64::MIN;
            let mut order = Vec::with_capacity(lines.len());
            for (t, _) in &mut lines {
                if let Some(t) = t {
                    *t -= i64::from(offset);
                    previous = *t
                }
                order.push(previous);
            }
            let mut ordered: Vec<_> = order.into_iter().zip(lines).collect();
            ordered.sort_by_key(|(t, _)| *t);
            lines = ordered.into_iter().map(|(_, line)| line).collect();
        }
        Some(Self {
            raw,
            local: None,
            source,
            lines,
            synced,
        })
    }
}

#[derive(Default)]
struct Index {
    folder: PathBuf,
    modified: Option<SystemTime>,
    files: Vec<(String, String, PathBuf)>,
}
impl Index {
    fn scan(&mut self, dir: &Path, modified: Option<SystemTime>) {
        self.folder = dir.to_owned();
        self.modified = modified;
        self.files.clear();
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("lrc") && !ext.eq_ignore_ascii_case("txt") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let stem = key(stem);
            for (i, c) in stem.match_indices(['-', '–', '—']) {
                let a = stem[..i].trim();
                let t = stem[i + c.len()..].trim();
                if !a.is_empty() && !t.is_empty() {
                    self.files.push((a.into(), t.into(), path.clone()))
                }
            }
        }
    }
    fn find(&self, a: &str, t: &str) -> Option<Song> {
        for ext in ["lrc", "txt"] {
            let mut matches = self.files.iter().filter(|(artist, title, p)| {
                artist == a
                    && title == t
                    && p.extension().is_some_and(|v| v.eq_ignore_ascii_case(ext))
            });
            if let Some((_, _, path)) = matches.next() {
                if matches.next().is_some() {
                    return None;
                }
                if let Some(bytes) = bounded_read(path)
                    && let Some(mut song) = Song::parse(decode(&bytes), "Lyrics folder")
                {
                    song.local = Some(path.clone());
                    return Some(song);
                }
            }
        }
        None
    }
    fn local(&mut self, dir: &Path, track: &Track) -> Option<Song> {
        let (a, t) = (key(&track.artist), key(&track.title));
        if a.is_empty() || t.is_empty() {
            return None;
        }
        let find = |index: &Self| {
            index.find(&a, &t).or_else(|| {
                let safe = (key(&clean(&track.artist)), key(&clean(&track.title)));
                if a == safe.0 && t == safe.1 {
                    None
                } else {
                    index.find(&safe.0, &safe.1)
                }
            })
        };
        let modified = fs::metadata(dir).and_then(|m| m.modified()).ok();
        if self.folder == dir
            && modified.is_some()
            && self.modified == modified
            && let Some(song) = find(self)
        {
            return Some(song);
        }
        self.scan(dir, modified);
        find(self)
    }
}
fn bounded_read(path: &Path) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() <= LIMIT).then_some(data)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Auto,
    Retry,
    Search,
}
#[derive(Default)]
pub struct Request {
    pub track: Track,
    pub tags: Vec<String>,
    pub dir: Option<PathBuf>,
    pub online: bool,
    pub mode: Mode,
}
#[derive(Default)]
pub struct Sources {
    index: Index,
}
impl Sources {
    pub fn load(&mut self, req: &Request, live: &AtomicBool) -> Result<Vec<Version>, ()> {
        if req.mode != Mode::Search {
            let local = req
                .dir
                .as_ref()
                .and_then(|dir| self.index.local(dir, &req.track));
            if let Some(song) = local.or_else(|| {
                req.tags
                    .iter()
                    .find_map(|text| Song::parse(text.clone(), "Track tags"))
            }) {
                return Ok(vec![Version::local(song)]);
            }
        }
        online::lookup(req, "https://lrclib.net", &online::cache_root(), live)
    }
}
fn clean(s: &str) -> String {
    s.trim()
        .replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), "_")
}
pub fn destination(dir: &Path, t: &Track, synced: bool) -> Option<PathBuf> {
    if t.artist.trim().is_empty() || t.title.trim().is_empty() {
        return None;
    }
    let ext = if synced { "lrc" } else { "txt" };
    Some(dir.join(format!("{} - {}.{ext}", clean(&t.artist), clean(&t.title))))
}
pub fn save(path: &Path, raw: &str, replace: bool) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?
    }
    crate::network::write(path, raw.as_bytes(), replace)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lrc() {
        let song = Song::parse(
            "[ar:invented]\n[00:05.12][00:02]Amber\n[00:03.004]\n[01:02:03.40]Glass\n[offset:+200]"
                .into(),
            "",
        )
        .unwrap();
        assert_eq!(
            song.lines,
            [
                (Some(1800), "Amber".into()),
                (Some(2804), "".into()),
                (Some(4920), "Amber".into()),
                (Some(3723200), "Glass".into())
            ]
        );
        assert_eq!(
            Song::parse("[offset:-200]\n[00:00]A".into(), "")
                .unwrap()
                .lines[0]
                .0,
            Some(200)
        );
    }
    #[test]
    fn damaged() {
        let s = "[03:12.-10]Still\n[01:-5.20]the\n[01.02.03]roof";
        let song = Song::parse(s.into(), "").unwrap();
        assert!(!song.synced);
        assert_eq!(
            song.lines.iter().map(|l| l.1.as_str()).collect::<Vec<_>>(),
            ["Still", "the", "roof"]
        );
        let mixed = Song::parse(format!("[00:01]Hold\n{s}\n[00:04]Light"), "").unwrap();
        assert_eq!(mixed.lines[3], (None, "roof".into()));
        assert_eq!(mixed.lines[4].0, Some(4000));
    }
    #[test]
    fn encoding() {
        for bytes in [b"Z".as_slice(), b"\xef\xbb\xbfZ", b"\xff\xfeZ\0"] {
            assert_eq!(decode(bytes), "Z")
        }
        assert_eq!(decode(b"A\0B\0"), "AB");
        assert_eq!(decode(b"\xff\xfe\0\xd8"), "�");
        // ASCII followed by a non-UTF-8 byte. Its character depends on the Windows ACP.
        assert_eq!(decode(b"Z\xfc").chars().count(), 2);
    }
    #[test]
    fn scripts() {
        for (a, b) in [
            ("İzmir", "i\u{307}ZMIR"),
            ("IŞIK", "işik"),
            ("ПОЛЕ", "поле"),
            ("ｶﾅ Ａ", "カナ a"),
            ("Straße", "STRASSE"),
            ("Σς", "σσ"),
        ] {
            assert_eq!(key(a), key(b))
        }
        assert_ne!(key("波"), key("風"));
        assert_ne!(key("ı"), key("i"));
    }
    #[test]
    fn priority_and_save() {
        let dir = std::env::temp_dir().join(format!("mdplay-save-{}", std::process::id()));
        let mut req = Request {
            dir: Some(dir.clone()),
            track: Track {
                artist: "Cloud".into(),
                title: "Map".into(),
                ..Default::default()
            },
            tags: vec!["[00:01]tag".into(), "plain".into()],
            ..Default::default()
        };
        let mut s = Sources::default();
        let path = destination(&dir, &req.track, true).unwrap();
        assert!(s.load(&req, &AtomicBool::new(true)).unwrap()[0].song.synced);
        req.tags.remove(0);
        assert_eq!(
            s.load(&req, &AtomicBool::new(true)).unwrap()[0].song.raw,
            "plain"
        );
        assert!(!path.exists());
        save(&path, "local", false).unwrap();
        assert!(save(&path, "other", false).is_err());
        assert_eq!(
            s.load(&req, &AtomicBool::new(true)).unwrap()[0].song.raw,
            "local"
        );
        save(&path, "other", true).unwrap();
        assert_eq!(
            s.load(&req, &AtomicBool::new(true)).unwrap()[0].song.raw,
            "other"
        );
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn index() {
        let root = std::env::temp_dir().join(format!("mdplay-index-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let mut index = Index::default();
        let mut track = Track {
            artist: "Soft-Dot".into(),
            title: "Rain".into(),
            ..Default::default()
        };
        fs::write(root.join("Soft-Dot -Rain.txt"), "Slate").unwrap();
        let first = index.local(&root, &track).unwrap();
        assert_eq!(first.raw, "Slate");
        assert_eq!(first.local, Some(root.join("Soft-Dot -Rain.txt")));
        fs::write(root.join("Soft-Dot - Rain.lrc"), "[00:01]Bell").unwrap();
        index.modified = None;
        assert!(index.local(&root, &track).unwrap().synced);
        fs::write(root.join("Soft-Dot -Rain.lrc"), "[00:03]Twin").unwrap();
        index.modified = None;
        assert!(index.local(&root, &track).is_none());
        track.title = "Ra".into();
        assert!(index.local(&root, &track).is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn saved_windows_names_load_in_a_fresh_index() {
        let dir = std::env::temp_dir().join(format!("mdplay-safe-name-{}", std::process::id()));
        let req = Request {
            dir: Some(dir.clone()),
            track: Track {
                artist: "AC/DC".into(),
                title: "Why?".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(!req.online);
        let p = destination(&dir, &req.track, true).unwrap();
        save(&p, "[00:01]invented", false).unwrap();
        let answer = Sources::default()
            .load(&req, &AtomicBool::new(true))
            .unwrap();
        assert_eq!(answer[0].song.local.as_ref(), Some(&p));
        fs::remove_dir_all(dir).unwrap();
    }
}
