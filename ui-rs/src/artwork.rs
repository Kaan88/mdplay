//! Artwork workers keep originals for saving and tiny comparisons for grouping.
//! Only the picture being shown and its transition partner need display pixels.
use crate::{
    art,
    lyrics::{fingerprint, key, online::encode},
    network::{self, JSON, Rate},
};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const BUDGET: u64 = 200 << 20;
const DAY: Duration = Duration::from_secs(86400);
const AUDIO: &str = "https://www.theaudiodb.com/api/v1/json/123";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Deezer,
    Brainz,
    Audio,
}
use Service::*;

impl Service {
    pub const ALL: [Self; 3] = [Deezer, Brainz, Audio];
    pub fn name(self) -> &'static str {
        match self {
            Deezer => "Deezer",
            Brainz => "Cover Art Archive",
            Audio => "TheAudioDB",
        }
    }
    fn allows(self, url: &str) -> bool {
        network::allowed(
            url,
            match self {
                Deezer => &["dzcdn.net", "deezer.com"],
                Brainz => &["coverartarchive.org", "archive.org"],
                Audio => &["theaudiodb.com"],
            },
        )
    }
    fn get(self, live: &AtomicBool, url: &str, cap: usize) -> Option<Vec<u8>> {
        static DEEZER: Rate = Rate::new();
        static AUDIODB: Rate = Rate::new();
        match self {
            Deezer => DEEZER.get(live, url, cap, 1000),
            Brainz if url.starts_with("https://musicbrainz.org/") => {
                network::BRAINZ.musicbrainz(live, url, cap)
            }
            Brainz => network::BRAINZ.get(live, url, cap, 1000),
            Audio => AUDIODB.get(live, url, cap, 2100),
        }
    }
}

#[derive(Clone)]
pub struct Photo {
    pub original: Arc<Vec<u8>>,
    pub source: &'static str,
    pub artist: bool,
    pub front: bool,
    pixels: u64,
    sample: Vec<u8>,
}
pub fn extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else {
        None
    }
}

impl Photo {
    pub fn new(bytes: Vec<u8>, source: &'static str, artist: bool) -> Option<Self> {
        extension(&bytes)?;
        let (sample, _, _, pixels) = art::artwork(&bytes, 16)?;
        Some(Self {
            original: Arc::new(bytes),
            source,
            artist,
            front: !artist,
            pixels,
            sample,
        })
    }
    fn similar(&self, other: &Self) -> bool {
        self.sample.len() == other.sample.len()
            && self
                .sample
                .iter()
                .zip(&other.sample)
                .map(|(a, b)| u32::from(a.abs_diff(*b)).pow(2))
                .sum::<u32>()
                <= 16 * self.sample.len() as u32
    }
    pub fn insert(self, into: &mut Vec<Self>) {
        if into.iter().any(|p| p.original == self.original) {
            return;
        }
        if let Some(old) = into.iter_mut().find(|p| p.similar(&self)) {
            if self.pixels > old.pixels {
                *old = Self {
                    artist: old.artist,
                    ..self
                }
            }
            return;
        }
        let i = if self.artist {
            into.len()
        } else {
            into.partition_point(|p| !p.artist)
        };
        into.insert(i, self);
    }
}

#[derive(Clone, Default)]
pub struct Album {
    pub artist: String,
    pub title: String,
}
pub(crate) fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
fn list<'a>(v: &'a Value, k: &str) -> Result<&'a [Value], ()> {
    match v.get(k) {
        Some(Value::Array(a)) => Ok(a),
        Some(Value::Null) if matches!(k, "album" | "artists") => Ok(&[]),
        _ => Err(()),
    }
}
fn matches_name(v: &Value, target: &str) -> bool {
    v.as_str()
        .is_some_and(|s| !target.is_empty() && key(s) == target)
}
fn urls(v: &Value, fields: &[&str]) -> Vec<String> {
    fields
        .iter()
        .filter_map(|f| v[*f].as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}
type Fetch<'a> = dyn Fn(&str, usize) -> Option<Vec<u8>> + 'a;

fn discover(service: Service, a: &Album, fetch: &Fetch<'_>) -> Result<[Vec<String>; 2], ()> {
    let json = |url: String| -> Result<Value, ()> {
        let data = fetch(&url, JSON).ok_or(())?;
        if data.len() > JSON {
            return Err(());
        }
        serde_json::from_slice(&data).map_err(|_| ())
    };
    let (artist, album) = (key(&a.artist), key(&a.title));
    let (s, t) = (encode(&a.artist), encode(&a.title));
    let mut cover = vec![];
    let mut portrait = vec![];
    match service {
        Deezer => {
            let v = json(format!(
                "https://api.deezer.com/search/album?q={s}%20{t}&limit=50"
            ))?;
            let named = |v: &Value| matches_name(&v["name"], &artist);
            let fields = ["picture_xl", "picture_big", "picture_medium", "picture"];
            if let Some(row) = list(&v, "data")?
                .iter()
                .find(|r| matches_name(&r["title"], &album) && named(&r["artist"]))
            {
                cover = urls(row, &["cover_xl", "cover_big", "cover_medium", "cover"]);
                portrait = urls(&row["artist"], &fields);
            } else {
                let v = json(format!(
                    "https://api.deezer.com/search/artist?q={s}&limit=100"
                ))?;
                let rows = list(&v, "data")?;
                if v["total"].as_u64() == Some(rows.len() as u64)
                    && let [one] = rows
                        .iter()
                        .filter(|r| named(r))
                        .collect::<Vec<_>>()
                        .as_slice()
                {
                    portrait = urls(one, &fields);
                }
            }
        }
        Brainz => {
            let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
            let q = encode(&format!(
                "artist:\"{}\" AND release:\"{}\"",
                quote(&a.artist),
                quote(&a.title)
            ));
            let v = json(format!(
                "https://musicbrainz.org/ws/2/release/?fmt=json&limit=50&query={q}"
            ))?;
            for row in list(&v, "releases")? {
                if !matches_name(&row["title"], &album) {
                    continue;
                }
                let credits = list(row, "artist-credit")?;
                let mut name = String::new();
                for c in credits {
                    name.push_str(
                        c["name"]
                            .as_str()
                            .or_else(|| c["artist"]["name"].as_str())
                            .ok_or(())?,
                    );
                    name.push_str(c["joinphrase"].as_str().unwrap_or(""));
                }
                if key(&name) != artist {
                    continue;
                }
                let id = row["id"].as_str().filter(|s| uuid(s)).ok_or(())?;
                let base = format!("https://coverartarchive.org/release/{id}/front");
                cover = vec![format!("{base}-1200"), base.clone(), format!("{base}-500")];
                break;
            }
        }
        Audio => {
            let v = json(format!("{AUDIO}/searchalbum.php?s={s}&a={t}"))?;
            let named = |v: &Value| matches_name(&v["strArtist"], &artist);
            let matched = list(&v, "album")?
                .iter()
                .find(|r| named(r) && matches_name(&r["strAlbum"], &album));
            let artist_url = if let Some(row) = matched {
                cover = urls(row, &["strAlbumThumb"]);
                let id = row["idArtist"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                    .ok_or(())?;
                format!("{AUDIO}/artist.php?i={id}")
            } else {
                format!("{AUDIO}/search.php?s={s}")
            };
            let v = json(artist_url)?;
            let rows = list(&v, "artists")?;
            if let [one] = rows
                .iter()
                .filter(|r| named(r))
                .collect::<Vec<_>>()
                .as_slice()
                && matched.is_none_or(|m| m["idArtist"] == one["idArtist"])
            {
                portrait = urls(one, &["strArtistThumb", "strArtistFanart"]);
            }
        }
    }
    Ok([cover, portrait])
}

fn cached(path: &Path, source: &'static str, artist: bool) -> Option<Option<Photo>> {
    let bytes = network::read(path, art::MAX_BYTES + 8)?;
    if bytes == b"miss" {
        return (path.metadata().ok()?.modified().ok()?.elapsed().ok()? < DAY).then_some(None);
    }
    let (sum, body) = bytes.split_at_checked(8)?;
    if sum != fingerprint(&[body]).to_le_bytes() {
        return None;
    }
    Photo::new(body.to_vec(), source, artist).map(Some)
}

#[cfg(test)]
fn lookup(service: Service, album: &Album, root: &Path, fetch: &Fetch<'_>) -> Vec<Photo> {
    lookup_live(service, album, root, fetch, &AtomicBool::new(true))
}
fn lookup_live(
    service: Service,
    album: &Album,
    root: &Path,
    fetch: &Fetch<'_>,
    live: &AtomicBool,
) -> Vec<Photo> {
    let tag = fingerprint(&[
        service.name().as_bytes(),
        key(&album.artist).as_bytes(),
        key(&album.title).as_bytes(),
    ]);
    let path = |artist: bool| root.join(format!("{tag:016x}-{artist}.art"));
    let mut found = vec![];
    let mut remote = None;
    for artist in [false, true] {
        let file = path(artist);
        if let Some(hit) = cached(&file, service.name(), artist) {
            found.extend(hit);
            continue;
        }
        let Ok(choices) = remote.get_or_insert_with(|| discover(service, album, fetch)) else {
            continue;
        };
        let candidates = &choices[usize::from(artist)];
        let mut all_missing = true;
        for url in candidates {
            let data = service
                .allows(url)
                .then(|| fetch(url, art::MAX_BYTES))
                .flatten();
            // The transport reserves an empty vector for a completed HTTP 404.
            if matches!(&data,Some(bytes) if bytes.is_empty()) {
                continue;
            }
            all_missing = false;
            if let Some(photo) = data.and_then(|data| Photo::new(data, service.name(), artist)) {
                let mut bytes = fingerprint(&[&photo.original]).to_le_bytes().to_vec();
                bytes.extend_from_slice(&photo.original);
                let _ = network::store(&file, &bytes, BUDGET);
                found.push(photo);
                break;
            }
        }
        if all_missing && live.load(Ordering::Acquire) {
            let _ = network::store(&file, b"miss", BUDGET);
        }
    }
    found
}

pub fn online(service: Service, album: &Album, live: &AtomicBool) -> Vec<Photo> {
    if album.artist.trim().is_empty()
        || album.title.trim().is_empty()
        || !live.load(Ordering::Acquire)
    {
        return vec![];
    }
    lookup_live(
        service,
        album,
        &std::env::temp_dir().join("mdplay/artwork"),
        &|url, cap| service.get(live, url, cap),
        live,
    )
}

// Only an absolute drive path supplied by the playing handle. No URL,
// archive, device namespace, UNC path or alternate data stream.
pub fn local_file(raw: &str) -> Option<PathBuf> {
    let s = raw.strip_prefix("file://").unwrap_or(raw);
    let [drive, b':', b'\\' | b'/', ..] = s.as_bytes() else {
        return None;
    };
    (drive.is_ascii_alphabetic() && !s[2..].contains([':', '|', '\0']) && !s.ends_with(['/', '\\']))
        .then(|| PathBuf::from(s))
}
pub fn destination(file: &Path, bytes: &[u8]) -> Option<PathBuf> {
    if !file.is_file() {
        return None;
    }
    Some(file.with_file_name(format!("cover.{}", extension(bytes)?)))
}

#[cfg(test)]
pub fn landscape(side: u32) -> Vec<u8> {
    use mdshared_text::image::{Image, encode_png};
    let mut pixels = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let (x, y) = (x as f32 / side as f32, y as f32 / side as f32);
            let mut c = [
                (246. - y * 37.) as u8,
                (118. + y * 142.) as u8,
                (97. + y * 23.) as u8,
            ];
            if (x - 0.67).powi(2) + (y - 0.33).powi(2) < 0.031 {
                c = [255, 233, 165]
            }
            if y > 0.48 + 0.06 * (x * 10.).sin() {
                c = [178, 84, 94]
            }
            if y > 0.55 + 0.09 * (x * 7. + 1.).sin() {
                c = [98, 70, 106]
            }
            if y > 0.63 {
                c = [49, 117, 136]
            }
            if y > 0.63 && (x - 0.67).abs() < 0.16 * (1. - y) + (y * 175.).sin() * 0.025 {
                c = [255, 192, 124]
            }
            if y > 0.84 - 0.14 * (x * 5. + 1.).cos() {
                c = [26, 54, 79]
            }
            pixels.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    encode_png(&Image::new(side, side, pixels).unwrap())
}
#[cfg(test)]
mod tests;
