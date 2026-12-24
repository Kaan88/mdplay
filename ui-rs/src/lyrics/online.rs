//! LRCLIB v1. URLs come only from the application. A response cannot cause another
//! request to an address it supplies.
use super::*;
use serde_json::Value;
use std::io::Write;
use std::time::Duration;

const CACHE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Version {
    pub label: String,
    pub song: Song,
    // Keep the returned metadata for a manual choice, including its actual album and length.
    pub(super) record: Option<Value>,
}

impl Version {
    pub fn local(song: Song) -> Self {
        Self {
            song,
            label: String::new(),
            record: None,
        }
    }

    fn remember(&self, root: &Path, track: &Track) {
        if let Some(record) = &self.record {
            cache(root, track, record)
        }
    }
}

pub(super) fn cache_root() -> PathBuf {
    std::env::temp_dir().join("mdplay/lyrics")
}

impl Sources {
    pub fn remember(&mut self, track: &Track, version: &Version) {
        version.remember(&cache_root(), track)
    }
}

fn version(v: &Value, track: &Track) -> Option<Version> {
    let artist = v["artistName"].as_str()?;
    let title = v["trackName"].as_str()?;
    let album = v["albumName"].as_str().unwrap_or_default();
    let duration = v["duration"].as_f64()?;
    if track.seconds == 0
        || (duration - f64::from(track.seconds)).abs() > 3.0
        || key(artist) != key(&track.artist)
        || key(title) != key(&track.title)
    {
        return None;
    }
    let song = ["syncedLyrics", "plainLyrics"]
        .into_iter()
        .find_map(|k| Song::parse(v[k].as_str()?.to_owned(), "LRCLIB"))?;
    let kind = if song.synced { "Synced" } else { "Plain" };
    let label = format!(
        "{artist} · {title} · {album} · {} · {kind}",
        crate::ui::fmt_time(duration)
    );
    Some(Version {
        song,
        label,
        record: None,
    })
}
pub(crate) fn encode(input: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char)
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}
fn file(root: &Path, t: &Track) -> PathBuf {
    root.join(format!("{}.json", t.id("")))
}
fn cache(root: &Path, t: &Track, value: &Value) {
    let Ok(bytes) = serde_json::to_vec(value) else {
        return;
    };
    if bytes.len() > LIMIT || fs::create_dir_all(root).is_err() {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut files = Vec::new();
    let mut size = bytes.len() as u64;
    for e in entries.flatten() {
        if !e.path().extension().is_some_and(|s| s == "json") {
            continue;
        }
        if let Ok(m) = e.metadata() {
            size = size.saturating_add(m.len());
            files.push((m.modified().ok(), m.len(), e.path()));
        }
    }
    files.sort_unstable();
    for (_, n, path) in files {
        if size <= CACHE_BYTES {
            break;
        }
        if fs::remove_file(path).is_ok() {
            size = size.saturating_sub(n)
        }
    }
    if size <= CACHE_BYTES {
        let path = file(root, t);
        if path.exists() {
            let _ = fs::remove_file(&path);
        }
        if let Ok(mut f) = fs::File::create_new(path) {
            let _ = f.write_all(&bytes);
        }
    }
}

pub(super) fn lookup(
    req: &Request,
    base: &str,
    root: &Path,
    live: &AtomicBool,
) -> Result<Vec<Version>, ()> {
    let t = &req.track;
    if !req.online
        || t.artist.trim().is_empty()
        || t.title.trim().is_empty()
        || t.seconds == 0
        || !live.load(Ordering::Acquire)
    {
        return Ok(vec![]);
    }
    if req.mode == Mode::Auto {
        let path = file(root, t);
        if let Some(bytes) = bounded_read(&path)
            && let Ok(v) = serde_json::from_slice::<Value>(&bytes)
        {
            if v.is_null()
                && fs::metadata(path)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|m| m.elapsed().ok())
                    .is_some_and(|age| age < Duration::from_secs(86400))
            {
                return Ok(vec![]);
            }
            if let Some(hit) = version(&v, t) {
                return Ok(vec![hit]);
            }
        }
    }
    let query = format!(
        "artist_name={}&track_name={}",
        encode(&t.artist),
        encode(&t.title)
    );
    let fetch = |url: String| {
        if !live.load(Ordering::Acquire) {
            return None;
        }
        let data = crate::host::http_get(live, &url, LIMIT)?;
        if !live.load(Ordering::Acquire) {
            return None;
        }
        serde_json::from_slice::<Value>(&data).ok()
    };
    if req.mode != Mode::Search && t.seconds <= 3600 {
        let album = if t.album.is_empty() {
            String::new()
        } else {
            format!("&album_name={}", encode(&t.album))
        };
        if let Some(v) = fetch(format!(
            "{base}/api/get?{query}{album}&duration={}",
            t.seconds
        )) && let Some(hit) = version(&v, t)
        {
            cache(root, t, &v);
            return Ok(vec![hit]);
        }
    }
    let Some(v) = fetch(format!("{base}/api/search?{query}")) else {
        return Err(());
    };
    let Some(list) = v.as_array() else {
        return Err(());
    };
    let mut hits = Vec::new();
    for v in list.iter().take(20) {
        if let Some(mut hit) = version(v, t) {
            if req.mode == Mode::Search {
                hit.record = Some(v.clone());
            } else {
                cache(root, t, v)
            }
            hits.push(hit);
            if req.mode != Mode::Search {
                break;
            }
        }
    }
    if hits.is_empty() && req.mode != Mode::Search {
        cache(root, t, &Value::Null)
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    fn request() -> Request {
        Request {
            online: true,
            track: Track {
                artist: "海 & Ç".into(),
                title: "Луна".into(),
                seconds: 123,
                album: "Quartz".into(),
            },
            ..Default::default()
        }
    }
    fn record() -> Value {
        serde_json::json!({"artistName":"海 & ç","trackName":"луна","albumName":"Foam","duration":125,"plainLyrics":"Copper cloud"})
    }
    #[test]
    fn acceptance() {
        let t = request().track;
        let v = record();
        assert!(version(&v, &t).unwrap().label.contains("2:05 · Plain"));
        for (k, bad) in [
            ("artistName", Value::from("風 & Ç")),
            ("trackName", Value::from("Лун")),
            ("duration", Value::from(127)),
        ] {
            let mut r = v.clone();
            r[k] = bad;
            assert!(version(&r, &t).is_none())
        }
    }
    #[test]
    fn eviction() {
        let root = std::env::temp_dir().join(format!("mdplay-cap-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let full = root.join("0123456789abcdef.json");
        fs::File::create(&full)
            .unwrap()
            .set_len(CACHE_BYTES)
            .unwrap();
        let t = request().track;
        cache(&root, &t, &record());
        assert!(!full.exists());
        assert!(file(&root, &t).exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn loopback() {
        let root = std::env::temp_dir().join(format!("mdplay-loopback-{}", std::process::id()));
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.local_addr().unwrap());
        let mut r = request();
        r.online = false;
        assert!(
            lookup(&r, &base, &root, &AtomicBool::new(true))
                .unwrap()
                .is_empty()
        );
        r.mode = Mode::Search;
        assert!(
            lookup(&r, &base, &root, &AtomicBool::new(true))
                .unwrap()
                .is_empty()
        );
        r = request();
        r.track.artist.clear();
        assert!(
            lookup(&r, &base, &root, &AtomicBool::new(true))
                .unwrap()
                .is_empty()
        );
        r = request();
        r.track.title.clear();
        assert!(
            lookup(&r, &base, &root, &AtomicBool::new(true))
                .unwrap()
                .is_empty()
        );
        r = request();
        assert!(
            lookup(&r, &base, &root, &AtomicBool::new(false))
                .unwrap()
                .is_empty()
        );
        server.set_nonblocking(true).unwrap();
        assert_eq!(
            server.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        server.set_nonblocking(false).unwrap();
        let task = std::thread::spawn(move || {
            for (i, (path, body)) in [
                ("get", "{}".into()),
                ("search", Value::Array(vec![record()]).to_string()),
                ("get", record().to_string()),
                ("get", "{}".into()),
                ("search", "[]".into()),
                (
                    "search",
                    Value::Array(vec![
                        record(),
                        serde_json::json!({
                            "artistName":"海 & ç","trackName":"луна","albumName":"Dawn",
                            "duration":123,"syncedLyrics":"[00:02]Paper maps"
                        }),
                    ])
                    .to_string(),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let (mut socket, _) = server.accept().unwrap();
                let headers = BufReader::new(&socket)
                    .lines()
                    .map_while(Result::ok)
                    .take_while(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                assert!(headers.starts_with(&format!(
                    "GET /api/{path}?artist_name=%E6%B5%B7%20%26%20%C3%87&track_name="
                )));
                assert!(headers.contains("User-Agent: mdplay"));
                if path == "get" {
                    let duration = if i == 3 { 113 } else { 123 };
                    assert!(headers.contains(&format!("&album_name=Quartz&duration={duration}")))
                }
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                )
                .unwrap();
            }
        });
        for _ in 0..2 {
            assert_eq!(
                lookup(&r, &base, &root, &AtomicBool::new(true))
                    .unwrap()
                    .len(),
                1
            )
        }
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            lookup(&r, &base, &root, &AtomicBool::new(true))
                .unwrap()
                .len(),
            1
        );
        r.track.seconds = 113;
        for _ in 0..2 {
            assert!(
                lookup(&r, &base, &root, &AtomicBool::new(true))
                    .unwrap()
                    .is_empty()
            )
        }
        assert!(
            serde_json::from_slice::<Value>(&bounded_read(&file(&root, &r.track)).unwrap())
                .unwrap()
                .is_null()
        );
        r.track.seconds = 123;
        r.mode = Mode::Search;
        let choices = lookup(&r, &base, &root, &AtomicBool::new(true)).unwrap();
        task.join().unwrap();
        assert_eq!(choices.len(), 2);
        assert!(choices[1].label.ends_with("Dawn · 2:03 · Synced"));
        choices[1].remember(&root, &r.track);
        r.mode = Mode::Auto;
        let replay = lookup(&r, &base, &root, &AtomicBool::new(true)).unwrap();
        assert_eq!(replay[0].song.raw, "[00:02]Paper maps");
        fs::remove_dir_all(root).unwrap();
    }
}
