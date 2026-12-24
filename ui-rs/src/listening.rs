//! Read-only ListenBrainz data. The only identifiers taken from replies and
//! reused in requests are validated IDs and percent-encoded Wikipedia titles.
use crate::{
    artwork::uuid,
    host::LIST_LIMIT,
    lyrics::{fingerprint, key, online::encode},
    network::{self, JSON, Rate},
};
use serde_json::Value;
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
const LB: &str = "https://api.listenbrainz.org/1";
const MB: &str = "https://musicbrainz.org/ws/2";
const WD: &str = "https://www.wikidata.org/w/api.php";
const WP: &str = "https://en.wikipedia.org";
static LISTENS: Rate = Rate::new();
static WIKI: Rate = Rate::new();
const BUDGET: u64 = 8 << 20;
pub const RANGES: [&str; 4] = ["week", "month", "year", "all_time"];
pub const PAGES: [&str; 4] = ["listens", "artists", "releases", "recordings"];
pub const EMPTY: &str = "No data yet";
pub const OFFLINE: &str = "Offline or service unavailable";
pub const UNKNOWN: &str = "Unknown user";

#[derive(Default, Clone, Debug)]
pub struct Page {
    pub title: String,
    pub rows: Vec<String>,
    pub bio: String,
    pub link: Option<String>,
    pub note: String,
}
impl Page {
    pub fn note(msg: &str) -> Self {
        Self {
            note: msg.into(),
            ..Self::default()
        }
    }
}
#[derive(Clone)]
pub enum Query {
    Profile(String, usize, usize),
    Playing {
        artist: String,
        id: String,
        album: String,
        title: String,
        bio: bool,
        access: Option<std::sync::Arc<Access>>,
    },
}

impl Query {
    pub fn local_page(&self) -> Page {
        match self {
            Self::Playing {
                artist,
                album,
                title,
                ..
            } => Page {
                title: artist.clone(),
                rows: [title, album]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .collect(),
                ..Page::default()
            },
            Self::Profile(..) => Page::default(),
        }
    }
}

// No Debug, no look or preset text and no credential-derived keys. The shim keeps the value,
// encrypted for the Windows user (D-282).
// A replacement gets an independent rejection flag, even if the old job finishes late.
pub struct Access {
    value: String,
    rejected: AtomicBool,
    failures: std::sync::Mutex<Vec<(String, std::time::Instant)>>,
}

impl Access {
    pub fn new(value: &str) -> Option<std::sync::Arc<Self>> {
        // A pasted token often brings a space or a line end along.
        let value = value.trim();
        if value.is_empty() {
            return None;
        }
        Some(std::sync::Arc::new(Self {
            value: value.to_owned(),
            rejected: AtomicBool::new(false),
            failures: Default::default(),
        }))
    }
    pub fn value(&self) -> &str {
        &self.value
    }
}

pub const DENIED: &str = "ListenBrainz did not accept the token";
fn route(url: &str) -> Option<(&str, i32)> {
    let path = url.strip_prefix("https://api.listenbrainz.org/1/popularity/")?;
    let (list, id) = path.split_once('/')?;
    if !uuid(id) {
        return None;
    }
    match list {
        "top-recordings-for-artist" => Some((id, 0)),
        "top-release-groups-for-artist" => Some((id, 1)),
        _ => None,
    }
}

fn popular_row(row: &Value) -> Option<(&str, u64)> {
    Some((
        text(row, "recording_name").or_else(|| text(&row["release_group"], "name"))?,
        row["total_listen_count"].as_u64()?,
    ))
}

// Parse the large reply once off the UI thread. Never persist the response,
// only a projection of the fields in the three rows we display.
fn compact(v: &Value) -> Result<Value> {
    let list = v.as_array().ok_or(OFFLINE)?;
    let rows: Vec<_> = list
        .iter()
        .filter_map(popular_row)
        .take(3)
        .map(|(name, n)| serde_json::json!({"recording_name":clean(name),"total_listen_count":n}))
        .collect();
    if rows.is_empty() && !list.is_empty() {
        return Err(OFFLINE);
    }
    Ok(Value::Array(rows))
}

fn popularity(url: &str, access: &Access, root: &Path, live: &AtomicBool) -> Result<Value> {
    use std::time::Instant;
    let (artist, list) = route(url).ok_or(OFFLINE)?;
    if access.rejected.load(Ordering::Acquire) {
        return Err(DENIED);
    }
    if !live.load(Ordering::Acquire) {
        return Err(OFFLINE);
    }
    let path = root.join(format!("top-{artist}-{list}.json"));
    if let Some(age) = path
        .metadata()
        .ok()
        .and_then(|m| m.modified().ok()?.elapsed().ok())
        && age < Duration::from_secs(86400)
        && let Some(record) = network::read(&path, 16384)
        && let Some((sum, data)) = record.split_at_checked(8)
        && sum == fingerprint(&[data]).to_le_bytes()
        && let Some(v) = parse(data)
        && let Ok(rows) = compact(&v)
    {
        return Ok(rows);
    }
    {
        let mut failures = access.failures.lock().map_err(|_| OFFLINE)?;
        failures.retain(|(_, until)| *until > Instant::now());
        if failures.iter().any(|(key, _)| key == url) {
            return Err(OFFLINE);
        }
    }
    let mut info = [-1; 4];
    let data = LISTENS.paced(live, 1000, &mut info, |info| {
        if access.rejected.load(Ordering::Acquire) {
            return None;
        }
        let data = crate::host::popularity(live, artist, list, &access.value, info);
        if info[0] == 401 {
            access.rejected.store(true, Ordering::Release);
        }
        data
    });
    if access.rejected.load(Ordering::Acquire) {
        return Err(DENIED);
    }
    if !live.load(Ordering::Acquire) {
        return Err(OFFLINE);
    }
    let answer = data
        .ok_or(OFFLINE)
        .and_then(|body| response(url, info[0], &body))
        .and_then(|v| compact(&v))
        .and_then(|v| {
            // Reject even a reflected credential in a display field.
            if v.as_array().is_some_and(|rows| {
                rows.iter()
                    .filter_map(popular_row)
                    .any(|(name, _)| name.contains(access.value()))
            }) {
                Err(OFFLINE)
            } else {
                Ok(v)
            }
        });
    match &answer {
        Ok(v) => {
            if let Ok(bytes) = serde_json::to_vec(v)
                && !bytes
                    .windows(access.value.len())
                    .any(|s| s == access.value.as_bytes())
            {
                let mut record = fingerprint(&[&bytes]).to_le_bytes().to_vec();
                record.extend(bytes);
                let _ = network::store(&path, &record, BUDGET);
            }
        }
        Err(_) => {
            if let Ok(mut failures) = access.failures.lock() {
                if failures.len() >= 128 {
                    failures.remove(0);
                }
                failures.push((url.into(), Instant::now() + Duration::from_secs(600)));
            }
        }
    }
    answer
}

type Result<T> = std::result::Result<T, &'static str>;
type Fetch<'a> = dyn Fn(&str) -> Result<Value> + 'a;
fn parse(body: &[u8]) -> Option<Value> {
    if body.len() > JSON {
        return None;
    }
    serde_json::from_slice::<Value>(body)
        .ok()
        .filter(|v| v.is_array() || v.is_object())
}
fn request(url: &str, rate: &Rate, live: &AtomicBool) -> Result<Value> {
    if std::ptr::eq(rate, &network::BRAINZ) {
        return rate
            .musicbrainz(live, url, JSON)
            .and_then(|bytes| parse(&bytes))
            .ok_or(OFFLINE);
    }
    let mut info = [-1; 4];
    let data = rate
        .fetch(live, url, JSON, 1000, Some(&mut info))
        .ok_or(OFFLINE)?;
    response(url, info[0], &data)
}
fn response(url: &str, status: i32, data: &[u8]) -> Result<Value> {
    if route(url).is_some() {
        return match status {
            401 => Err(DENIED),
            204 => Ok(Value::Array(Vec::new())),
            200 if data.len() <= LIST_LIMIT => serde_json::from_slice::<Value>(data)
                .ok()
                .filter(Value::is_array)
                .ok_or(OFFLINE),
            _ => Err(OFFLINE),
        };
    }
    match status {
        200 => parse(data).ok_or(OFFLINE),
        204 => Err(EMPTY),
        404 if url.starts_with(&format!("{LB}/user/"))
            || url.starts_with(&format!("{LB}/stats/user/")) =>
        {
            Err(UNKNOWN)
        }
        404 => Err(EMPTY),
        _ => Err(OFFLINE),
    }
}
fn cached(url: &str, root: &Path, refresh: bool, live: &AtomicBool) -> Result<Value> {
    let rate = if url.starts_with(LB) {
        &LISTENS
    } else if url.starts_with(MB) {
        &network::BRAINZ
    } else {
        &WIKI
    };
    let path = root.join(format!("{:016x}.json", fingerprint(&[url.as_bytes()])));
    if !live.load(Ordering::Acquire) {
        return Err(OFFLINE);
    }
    if !refresh
        && let Some(age) = path
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok()?.elapsed().ok())
        && let Some(data) = network::read(&path, JSON + 8)
    {
        if data == b"empty" && age < Duration::from_secs(86400) {
            return Err(EMPTY);
        }
        if age < Duration::from_secs(900)
            && let Some((sum, body)) = data.split_at_checked(8)
            && sum == fingerprint(&[body]).to_le_bytes()
            && let Some(value) = parse(body)
            && check_reply(url, &value).is_ok()
        {
            return Ok(value);
        }
    }
    let value = request(url, rate, live).and_then(|v| {
        check_reply(url, &v)?;
        Ok(v)
    });
    if live.load(Ordering::Acquire) {
        match &value {
            Ok(v) => {
                if let Ok(data) = serde_json::to_vec(v)
                    && data.len() <= JSON
                {
                    let mut record = fingerprint(&[&data]).to_le_bytes().to_vec();
                    record.extend(data);
                    let _ = network::store(&path, &record, BUDGET);
                }
            }
            Err(msg) if *msg == EMPTY => {
                let _ = network::store(&path, b"empty", BUDGET);
            }
            _ => {}
        }
    }
    value
}
fn valid_row(row: &Value, kind: &str) -> bool {
    if kind == "listens" {
        let v = &row["track_metadata"];
        return text(v, "artist_name").is_some() && text(v, "track_name").is_some();
    }
    text(row, "artist_name").is_some()
        && row["listen_count"].is_u64()
        && match kind {
            "artists" => true,
            "releases" => text(row, "release_name").is_some(),
            "recordings" => text(row, "track_name")
                .or_else(|| text(row, "recording_name"))
                .is_some(),
            _ => false,
        }
}
fn check_reply(url: &str, v: &Value) -> Result<()> {
    if v.get("error").is_some() {
        return Err(OFFLINE);
    }
    if url.starts_with(LB) {
        if url.ends_with("/listen-count") {
            return v["payload"]["count"].as_u64().map(|_| ()).ok_or(OFFLINE);
        }
        let kind = *PAGES
            .iter()
            .find(|p| url.contains(&format!("/{p}?")))
            .ok_or(OFFLINE)?;
        let rows = v["payload"][kind].as_array().ok_or(OFFLINE)?;
        if rows.is_empty() {
            return Err(EMPTY);
        }
        return rows
            .iter()
            .any(|row| valid_row(row, kind))
            .then_some(())
            .ok_or(OFFLINE);
    }
    let valid = if url.starts_with(MB) {
        if url.contains("?query=") {
            let field = if url.contains("/release?") {
                "releases"
            } else if url.contains("/recording?") {
                "recordings"
            } else {
                "artists"
            };
            v["count"].is_u64() && v[field].is_array()
        } else {
            text(v, "id").is_some_and(|id| uuid(id) && url.contains(id))
                && v["relations"].is_array()
        }
    } else if url.starts_with(WD) {
        v["entities"].as_object().is_some_and(|e| {
            e.iter()
                .any(|(k, o)| url.contains(&format!("ids={k}&")) && o["sitelinks"].is_object())
        })
    } else {
        v["query"]["pages"][0].is_object()
    };
    valid.then_some(()).ok_or(OFFLINE)
}
pub fn load(q: Query, refresh: bool, live: &AtomicBool) -> Page {
    let root = std::env::temp_dir().join("mdplay/listenbrainz");
    let access = match &q {
        Query::Playing { access, .. } => access.clone(),
        _ => None,
    };
    query(q, &|url| {
        if route(url).is_some() {
            popularity(url, access.as_deref().ok_or(OFFLINE)?, &root, live)
        } else {
            cached(url, &root, refresh, live)
        }
    })
    .unwrap_or_else(Page::note)
}
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(200).collect()
}
fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k)?.as_str().filter(|s| !s.trim().is_empty())
}
fn query(q: Query, get: &Fetch<'_>) -> Result<Page> {
    let local = q.local_page();
    match q {
        Query::Profile(name, page, span) => {
            let name = name.trim();
            if name.is_empty() {
                return Err("Enter a user name in Look > Advanced");
            }
            if matches!(name, "." | "..") {
                return Err(UNKNOWN);
            }
            let user = encode(name);
            let kind = *PAGES.get(page).ok_or(EMPTY)?;
            let range = *RANGES.get(span).ok_or(EMPTY)?;
            let count = get(&format!("{LB}/user/{user}/listen-count"))?["payload"]["count"]
                .as_u64()
                .ok_or(OFFLINE)?;
            let mut result = Page {
                title: format!("{name}   ·   {count} listens"),
                ..Page::default()
            };
            let path = if page == 0 {
                format!("{LB}/user/{user}/listens?count=20")
            } else {
                format!("{LB}/stats/user/{user}/{kind}?range={range}&count=20")
            };
            let stats = match get(&path) {
                Err(EMPTY) => {
                    result.note = EMPTY.into();
                    return Ok(result);
                }
                other => other?,
            };
            let list = stats["payload"][kind].as_array().ok_or(OFFLINE)?;
            for row in list.iter().filter(|row| valid_row(row, kind)).take(20) {
                let v = if page == 0 {
                    &row["track_metadata"]
                } else {
                    row
                };
                let Some(artist) = text(v, "artist_name") else {
                    continue;
                };
                let label = match page {
                    0 => text(v, "track_name"),
                    2 => text(v, "release_name"),
                    3 => text(v, "track_name").or_else(|| text(v, "recording_name")),
                    _ => None,
                };
                let mut line = clean(artist);
                if let Some(title) = label {
                    line.push_str(&format!("  ·  {}", clean(title)));
                }
                if let Some(n) = v["listen_count"].as_u64() {
                    line = format!("{n}   {line}");
                }
                result.rows.push(line);
            }
            if result.rows.is_empty() {
                result.note = if list.is_empty() { EMPTY } else { OFFLINE }.into();
            }
            Ok(result)
        }
        Query::Playing {
            artist,
            id,
            title,
            album,
            bio,
            access,
        } => {
            let mut result = local;
            let rejected = access
                .as_ref()
                .is_some_and(|a| a.rejected.load(Ordering::Acquire));
            if rejected {
                result.note = DENIED.into();
            }
            if !bio && (access.is_none() || rejected) {
                return Ok(result);
            }
            let id = if uuid(&id) {
                id
            } else if artist.trim().is_empty() {
                if !rejected {
                    result.note = "No playing artist".into();
                }
                return Ok(result);
            } else {
                match resolve(&artist, &album, &title, get) {
                    Ok(id) => id,
                    Err(reason) => {
                        if !rejected {
                            result.note = reason.into();
                        }
                        return Ok(result);
                    }
                }
            };
            if access.is_some() && !rejected {
                let mut added = false;
                for (path, label) in [
                    ("recordings", "Top tracks"),
                    ("release-groups", "Top albums"),
                ] {
                    match get(&format!("{LB}/popularity/top-{path}-for-artist/{id}")) {
                        Ok(data) => {
                            let Some(rows) = data.as_array() else {
                                result.note = OFFLINE.into();
                                continue;
                            };
                            for (i, (name, n)) in
                                rows.iter().filter_map(popular_row).take(3).enumerate()
                            {
                                if i == 0 {
                                    result.rows.push(label.into());
                                }
                                result
                                    .rows
                                    .push(format!("{}   ·   {n} listens", clean(name)));
                                added = true;
                            }
                        }
                        Err(DENIED) => {
                            result.note = DENIED.into();
                            break;
                        }
                        Err(EMPTY) => {}
                        Err(msg) => result.note = msg.into(),
                    }
                }
                if !added && result.note.is_empty() {
                    result.note = EMPTY.into();
                }
            }
            if bio {
                match biography(&id, get) {
                    Ok((s, url)) => {
                        result.bio = s;
                        result.link = Some(url);
                    }
                    Err(EMPTY) => result.bio = "No linked biography".into(),
                    Err(_) => result.bio = "Biography unavailable".into(),
                }
            }
            Ok(result)
        }
    }
}

fn quoted(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
fn resolve(artist: &str, album: &str, title: &str, get: &Fetch<'_>) -> Result<String> {
    use std::collections::BTreeSet;
    let name = key(artist);
    let escaped = quoted(artist);
    let query = encode(&format!("artist:\"{escaped}\""));
    let data = get(&format!("{MB}/artist?query={query}&limit=100&fmt=json"))?;
    let rows = data["artists"].as_array().ok_or(OFFLINE)?;
    let exact: Vec<_> = rows
        .iter()
        .filter(|v| text(v, "name").is_some_and(|s| key(s) == name))
        .filter_map(|v| text(v, "id").filter(|id| uuid(id)))
        .collect();
    if let [id] = exact.as_slice() {
        return Ok((*id).into());
    }
    // Hit count includes partial names. For a tie or a missing page, use
    // exact credits on the playing release or recording, never result rank.
    let mut evidence: Option<BTreeSet<String>> = None;
    let mut failed = false;
    for (kind, field, value) in [
        ("release", "releases", album),
        ("recording", "recordings", title),
    ] {
        if value.trim().is_empty() {
            continue;
        }
        let query = encode(&format!(
            "artist:\"{escaped}\" AND {kind}:\"{}\"",
            quoted(value)
        ));
        let data = match get(&format!("{MB}/{kind}?query={query}&limit=100&fmt=json")) {
            Ok(v) => v,
            Err(EMPTY) => continue,
            Err(_) => {
                failed = true;
                continue;
            }
        };
        let mut ids = BTreeSet::new();
        let target = key(value);
        for row in data[field].as_array().ok_or(OFFLINE)? {
            if !text(row, "title").is_some_and(|v| key(v) == target) {
                continue;
            }
            let Some(credits) = row["artist-credit"].as_array() else {
                continue;
            };
            for credit in credits {
                let who = &credit["artist"];
                if text(who, "name")
                    .or_else(|| text(credit, "name"))
                    .is_some_and(|s| key(s) == name)
                    && let Some(id) = text(who, "id").filter(|s| uuid(s))
                {
                    ids.insert(id.to_owned());
                }
            }
        }
        if !ids.is_empty() {
            evidence = Some(match evidence {
                Some(old) => old.intersection(&ids).cloned().collect(),
                None => ids,
            });
        }
    }
    if let Some(mut ids) = evidence
        && ids.len() == 1
        && (exact.is_empty() || ids.iter().all(|id| exact.contains(&id.as_str())))
    {
        return ids.pop_first().ok_or(EMPTY);
    }
    Err(if failed { OFFLINE } else { EMPTY })
}

pub fn article(url: &str) -> bool {
    network::allowed(url, &["en.wikipedia.org"])
        && url
            .strip_prefix("https://en.wikipedia.org/wiki/")
            .is_some_and(|s| {
                !s.is_empty()
                    && !s.split('/').any(|p| matches!(p, "." | ".."))
                    && !s.contains(['?', '&', '"', '<', '>', '|'])
            })
}

fn biography(id: &str, get: &Fetch<'_>) -> Result<(String, String)> {
    let v = get(&format!("{MB}/artist/{id}?inc=url-rels&fmt=json"))?;
    if text(&v, "id") != Some(id) {
        return Err(EMPTY);
    }
    let rels = v["relations"].as_array().ok_or(EMPTY)?;
    let linked = |kind: &str| {
        rels.iter()
            .find(|r| text(r, "type") == Some(kind))
            .and_then(|r| text(&r["url"], "resource"))
    };
    let title = if let Some(q) = linked("wikidata")
        .and_then(|s| s.strip_prefix("https://www.wikidata.org/wiki/"))
        .filter(|s| {
            s.len() <= 20
                && s.strip_prefix('Q')
                    .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
        }) {
        let data = get(&format!(
            "{WD}?action=wbgetentities&ids={q}&props=sitelinks&sitefilter=enwiki&format=json"
        ))?;
        encode(text(&data["entities"][q]["sitelinks"]["enwiki"], "title").ok_or(EMPTY)?)
    } else {
        linked("wikipedia")
            .and_then(|s| s.strip_prefix("https://en.wikipedia.org/wiki/"))
            .filter(|s| !s.contains(['?', '#', '&', '\\']) && !s.is_empty())
            .ok_or(EMPTY)?
            .to_owned()
    };
    let link = format!("{WP}/wiki/{title}");
    if !article(&link) {
        return Err(EMPTY);
    }
    let url = format!(
        "{WP}/w/api.php?action=query&format=json&formatversion=2&prop=extracts&exintro=1&explaintext=1&redirects=1&titles={title}"
    );
    let v = get(&url)?;
    let excerpt = text(&v["query"]["pages"][0], "extract").ok_or(EMPTY)?;
    Ok((excerpt.chars().take(1000).collect(), link))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    const ID: &str = "00112233-4455-6677-8899-aabbccddeeff";
    fn serve(status: u32, body: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut request = [0; 1024];
            // Windows resets a socket closed with unread request bytes. A GET
            // can span several packets even on the loopback adapter.
            s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut used = 0;
            while !request[..used].ends_with(b"\r\n\r\n") {
                let n = s.read(&mut request[used..]).unwrap();
                assert!(n > 0, "incomplete fixture request");
                used += n;
            }
            assert!(request.starts_with(b"GET /fixture HTTP/1.1\r\n"));
            let _ = write!(
                s,
                "HTTP/1.1 {status} Fixture\r\nX-RateLimit-Remaining: 0\r\nX-RateLimit-Reset-In: 3\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(&body);
        });
        format!("http://{addr}/fixture")
    }
    fn fixture(v: Value) -> Result<Value> {
        request(
            &serve(200, v.to_string().into_bytes()),
            &Rate::new(),
            &AtomicBool::new(true),
        )
    }
    #[test]
    fn public_history_and_each_top_range_use_only_public_gets() {
        for (page, kind) in PAGES.iter().enumerate() {
            let p=query(Query::Profile("invented cloud".into(),page,2),&|url|{
            assert!(url.contains("invented%20cloud"));
            if url.ends_with("listen-count"){return fixture(json!({"payload":{"count":123}}));}
            if page!=0 {assert!(url.contains("range=year"));}
            let item=json!({"artist_name":"Лунный сад","track_name":"春の雲","release_name":"虹","listen_count":7});
            let item=if page==0{json!({"track_metadata":item})}else{item};
            fixture(json!({"payload":{(*kind):[item]}}))
        }).unwrap();
            assert!(p.title.contains("123"));
            assert!(p.rows[0].contains("Лунный сад"));
            if page == 0 {
                assert!(p.rows[0].contains("春の雲"));
            }
        }
        assert_eq!(
            query(Query::Profile("".into(), 0, 0), &|_| panic!()).unwrap_err(),
            "Enter a user name in Look > Advanced"
        );
        assert_eq!(
            query(Query::Profile("invented".into(), 0, 0), &|_| Err(UNKNOWN)).unwrap_err(),
            UNKNOWN
        );
    }
    #[test]
    fn biography_follows_only_the_verified_artist_and_language_link() {
        let get = |url: &str| {
            if url.starts_with(WD) {
                return fixture(
                    json!({"entities":{"Q17":{"sitelinks":{"enwiki":{"title":"Paper Fog"}}}}}),
                );
            }
            if url.starts_with(WP) {
                assert!(url.ends_with("Paper%20Fog"));
                return fixture(json!({"query":{"pages":[{"extract":"Invented biography."}]}}));
            }
            if url.starts_with(MB) {
                assert!(url.contains(ID));
                return fixture(
                    json!({"id":ID,"relations":[{"type":"wikidata","url":{"resource":"https://www.wikidata.org/wiki/Q17"}}]}),
                );
            }
            assert!(url.starts_with(LB));
            fixture(json!([{"recording_name":"夜","total_listen_count":70}]))
        };
        let q = |bio| Query::Playing {
            access: Access::new("OBVIOUSLY-FAKE"),
            artist: "Paper Fog".into(),
            id: ID.into(),
            title: "夜".into(),
            album: "Fog".into(),
            bio,
        };
        let page = query(q(true), &get).unwrap();
        assert_eq!(
            page.link.as_deref(),
            Some("https://en.wikipedia.org/wiki/Paper%20Fog")
        );
        assert_eq!(page.bio, "Invented biography.");
        assert!(page.rows.iter().any(|r| r.contains("70 listens")));
        assert!(
            query(q(false), &|url| {
                assert!(url.starts_with(LB));
                get(url)
            })
            .unwrap()
            .link
            .is_none()
        );
        for link in [
            "https://en.wikipedia.org.evil/wiki/Wrong",
            "http://en.wikipedia.org/wiki/Unsafe",
            "https://x@en.wikipedia.org/wiki/X",
            "https://en.wikipedia.org:80/wiki/X",
        ] {
            assert_eq!(
                biography(ID, &|url| {
                    assert!(url.starts_with(MB));
                    fixture(
                        json!({"id":ID,"relations":[{"type":"wikipedia","url":{"resource":link}}]}),
                    )
                }),
                Err(EMPTY)
            );
        }
        assert_eq!(
            resolve("名", "", "", &|_| fixture(
                json!({"count":2,"artists":[{"name":"名","id":ID},{"name":"名","id":ID}]})
            )),
            Err(EMPTY)
        );
        assert_eq!(
            resolve("名", "", "", &|_| fixture(
                json!({"count":1,"artists":[{"name":"別","id":ID}]})
            )),
            Err(EMPTY)
        );
    }
    #[test]
    fn malformed_results_are_not_misses_or_cached_answers() {
        let url = format!("{LB}/user/invented/listens?count=20");
        assert_eq!(
            check_reply(&url, &json!({"payload":{"listens":[]}})),
            Err(EMPTY)
        );
        for v in [
            json!({"payload":{"listens":[{}]}}),
            json!({"error":"bad"}),
            json!([]),
        ] {
            assert_eq!(check_reply(&url, &v), Err(OFFLINE));
        }
        assert!(check_reply(&url,&json!({"payload":{"listens":[{"track_metadata":{"artist_name":"Fold","track_name":"North"}}]}})).is_ok());
        assert!(!article("https://sub.en.wikipedia.org/wiki/Fold"));
        assert!(!article("https://en.wikipedia.org/wiki/Fold?other"));
        assert!(!article("https://en.wikipedia.org/wiki/../"));
    }
    #[test]
    fn transport_bounds_status_windows_and_cancel() {
        let live = AtomicBool::new(true);
        for (code, body, msg) in [
            (204, vec![], EMPTY),
            (404, vec![], EMPTY),
            (429, vec![], OFFLINE),
            (200, b"{broken".to_vec(), OFFLINE),
            (200, vec![b'x'; JSON + 1], OFFLINE),
        ] {
            assert_eq!(request(&serve(code, body), &Rate::new(), &live), Err(msg));
        }
        let mut info = [-1; 4];
        let url = serve(200, b"{}".to_vec());
        assert!(
            Rate::new()
                .fetch(&live, &url, JSON, 1000, Some(&mut info))
                .is_some()
        );
        assert_eq!(network::rate_delay(1000, info), 3000);
        assert_eq!(network::rate_delay(1000, [429, -1, -1, 80]), 80000);
        assert_eq!(network::rate_delay(1000, [200, 4, 30, -1]), 1000);
        live.store(false, Ordering::Release);
        assert_eq!(
            request("http://127.0.0.1:1/cancel", &Rate::new(), &live),
            Err(OFFLINE)
        );
    }
    #[test]
    fn bounded_parser_random_input_and_disk_budget() {
        let mut seed = 6732_u32;
        for n in 0..2000 {
            let bytes = (0..n % 512)
                .map(|_| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    (seed >> 24) as u8
                })
                .collect::<Vec<_>>();
            let _ = parse(&bytes);
        }
        let root = std::env::temp_dir().join(format!("mdplay-listen-cap-{}", std::process::id()));
        for i in 0..10 {
            network::store(&root.join(format!("{i}.json")), &vec![7; JSON], BUDGET).unwrap();
        }
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 8);
        std::fs::remove_dir_all(root).unwrap();
    }

    fn local_artist(id: &str, bio: bool) -> Query {
        Query::Playing {
            artist: "Signal Paper".into(),
            access: None,
            id: id.into(),
            title: "North".into(),
            album: "Map".into(),
            bio,
        }
    }
    #[test]
    fn no_credential_does_not_request_popularity() {
        let page = query(local_artist(ID, false), &|_| panic!("unexpected request")).unwrap();
        assert!(page.note.is_empty());
        assert_eq!(page.rows, ["North", "Map"]);
    }
    #[test]
    fn artist_lookup_failure_keeps_local_fields() {
        for failure in [EMPTY, OFFLINE] {
            let p = query(local_artist("", true), &|_| Err(failure)).unwrap();
            assert_eq!(p.title, "Signal Paper");
            assert_eq!(p.rows, ["North", "Map"]);
        }
    }
    #[test]
    fn artist_evidence_narrows_a_large_result() {
        let page=query(local_artist("",true),&|url|{
            if url.contains("/artist?") {return Ok(json!({"count":831,"artists":[{"name":"Signal Paper","id":ID},{"name":"Signal Paper","id":"abcd1234-1234-1234-1234-123456789012"}]}));}
            if url.contains("/release?") {return Ok(json!({"releases":[{"title":"Map","artist-credit":[{"artist":{"name":"Signal Paper","id":ID}}]}]}));}
            if url.contains("/recording?"){return Err(EMPTY);}
            if url.contains("/artist/"){assert!(url.contains(ID));return Ok(json!({"id":ID,"relations":[{"type":"wikipedia","url":{"resource":"https://en.wikipedia.org/wiki/Signal_Paper"}}]}));}
            if url.starts_with(WP) {return Ok(json!({"query":{"pages":[{"extract":"Invented."}]}}));}
            Err(EMPTY)
        }).unwrap();
        assert_eq!(page.bio, "Invented.");
    }
    #[test]
    fn mixed_profile_rows_retain_good_data() {
        let url = format!("{LB}/user/invented/listens?count=20");
        let data = json!({"payload":{"listens":[{},{"track_metadata":{"artist_name":"Fold","track_name":"Cloud"}}]}});
        assert_eq!(check_reply(&url, &data), Ok(()));
        let page = query(Query::Profile("invented".into(), 0, 0), &|path| {
            if path == url {
                Ok(data.clone())
            } else {
                Ok(json!({"payload":{"count":2}}))
            }
        })
        .unwrap();
        assert_eq!(page.rows, ["Fold  ·  Cloud"]);
    }
    #[test]
    fn popularity_limit_is_scoped_to_the_two_routes() {
        let mut bytes = br#"[{"recording_name":"North","total_listen_count":17}]"#.to_vec();
        bytes.resize(JSON + 1, b' ');
        assert!(parse(&bytes).is_none());
        for kind in ["recordings", "release-groups"] {
            let path = format!("{LB}/popularity/top-{kind}-for-artist/{ID}");
            assert!(response(&path, 200, &bytes).is_ok());
            assert!(response(&path, 200, &vec![b' '; 4 * JSON + 1]).is_err());
        }
    }
    #[test]
    fn unauthorized_is_distinct_from_offline() {
        let path = format!("{LB}/popularity/top-recordings-for-artist/{ID}");
        assert_eq!(
            response(&path, 401, &[]),
            Err("ListenBrainz did not accept the token")
        );
    }

    #[test]
    fn biography_transport_recovers_from_a_busy_musicbrainz() {
        use std::io::{BufRead, BufReader};
        // A long deadline ends the lookup at once. It must not hold "Loading…" and a worker.
        let live = std::sync::Arc::new(AtomicBool::new(true));
        let stop = live.clone();
        network::BRAINZ.hold(Some(Duration::from_secs(300)));
        let guard = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            stop.store(false, Ordering::Release);
        });
        let start = std::time::Instant::now();
        let held = request("http://127.0.0.1:1/held", &network::BRAINZ, &live);
        let waited = start.elapsed();
        network::BRAINZ.hold(None);
        guard.join().unwrap();
        assert_eq!(held, Err(OFFLINE));
        assert!(waited < Duration::from_secs(2), "{waited:?}");
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/artist", server.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            for (socket, status) in server.incoming().take(2).zip([503, 200]) {
                let mut socket = socket.unwrap();
                for line in BufReader::new(&socket).lines() {
                    if line.unwrap().is_empty() {
                        break;
                    }
                }
                write!(
                    socket,
                    "HTTP/1.1 {status} Fixture\r\nContent-Length: 2\r\n\r\n{{}}"
                )
                .unwrap();
            }
        });
        assert_eq!(
            request(&url, &network::BRAINZ, &AtomicBool::new(true)),
            Ok(json!({}))
        );
        worker.join().unwrap();
    }

    #[test]
    fn tied_or_contradictory_credits_are_not_guesses() {
        let other = "12345678-1234-1234-1234-123456789012";
        let search =
            |id| json!({"count":831,"artists":[{"name":"Fold","id":ID},{"name":id,"id":other}]});
        assert_eq!(
            resolve("Fold", "", "", &|_| Ok(search("Folded"))),
            Ok(ID.into())
        );
        let credit = |id: &str| json!({"artist":{"name":"Fold","id":id}});
        assert_eq!(
            resolve("Fold", "Map", "North", &|url| {
                if url.contains("/artist?") {
                    return Ok(search("Fold"));
                }
                if url.contains("/release?") {
                    return Ok(json!({"releases":[{"title":"Map","artist-credit":[credit(ID)]}]}));
                }
                Ok(json!({"recordings":[{"title":"North","artist-credit":[credit(other)]}]}))
            }),
            Err(EMPTY)
        );
        for tie in [true, false] {
            let credits = if tie {
                vec![credit(ID), credit(other)]
            } else {
                vec![credit(other)]
            };
            assert_eq!(
                resolve("Fold", "", "North", &|url| {
                    if url.contains("/artist?") {
                        return Ok(search("Fold"));
                    }
                    Ok(json!({"recordings":[{"title":"North","artist-credit":credits}]}))
                }),
                if tie { Err(EMPTY) } else { Ok(other.into()) }
            );
        }
    }
    #[test]
    fn private_lists_reject_once_and_cache_only_displayed_data() {
        use crate::host::{fake, popularity as send};
        fake::reset();
        let live = AtomicBool::new(true);
        let root = std::env::temp_dir().join(format!("mdplay-list-fixture-{}", std::process::id()));
        let path = format!("{LB}/popularity/top-recordings-for-artist/{ID}");
        let album = path.replace("recordings", "release-groups");
        let rejected = Access::new("OBVIOUSLY-FAKE").unwrap();
        let access = Access::new("SECOND-FAKE").unwrap();
        let row = json!({"recording_name":"North","total_listen_count":1,"ignored":access.value()});
        let data = json!([{},row,row,row,{"recording_name":"Gone","total_listen_count":3}]);
        fake::with(|h| {
            h.popularity = vec![
                (500, vec![]),
                (200, data.to_string().into_bytes()),
                (401, vec![]),
            ]
        });
        let get = |url: &str, a: &Access| popularity(url, a, &root, &live);
        for invalid in [
            format!("{path}?x"),
            path.replace("api.", "other."),
            path.replace("recordings", "tracks"),
        ] {
            assert_eq!(get(&invalid, &access), Err(OFFLINE));
        }
        assert!(send(&live, ID, 0, "FAKE\r\n", &mut [-1; 4]).is_none());
        assert_eq!(get(&path, &rejected), Err(DENIED));
        assert_eq!(get(&album, &rejected), Err(DENIED));
        let mut q = local_artist("", false);
        if let Query::Playing { access, .. } = &mut q {
            *access = Some(rejected);
        }
        let page = query(q, &|_| panic!("unexpected request for rejected access")).unwrap();
        assert_eq!(page.note, DENIED);
        assert_eq!(page.rows, ["North", "Map"]);
        let answer = get(&path, &access).unwrap();
        assert_eq!(answer.as_array().unwrap().len(), 3);
        assert_eq!(get(&path, &access), Ok(answer));
        assert_eq!(get(&album, &access), Err(OFFLINE));
        assert_eq!(get(&album, &access), Err(OFFLINE));
        fake::with(|h| assert_eq!(h.lists, [0, 0, 1]));
        let file = root.join(format!("top-{ID}-0.json"));
        let bytes = std::fs::read(&file).unwrap();
        let raw = String::from_utf8_lossy(&bytes);
        for field in ["Gone", "ignored", access.value()] {
            assert!(!raw.contains(field));
        }
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn conflicting_artist_outside_the_tie_is_not_a_match() {
        let other = "12345678-1234-1234-1234-123456789012";
        let third = "abcdef12-1234-1234-1234-123456789012";
        assert_eq!(
            resolve("Fold", "", "North", &|url| {
                if url.contains("/artist?") {
                    return Ok(
                        json!({"artists":[{"name":"Fold","id":ID},{"name":"Fold","id":other}]}),
                    );
                }
                Ok(
                    json!({"recordings":[{"title":"North","artist-credit":[{"artist":{"id":third,"name":"Fold"}}]}]}),
                )
            }),
            Err(EMPTY)
        );
    }
}
