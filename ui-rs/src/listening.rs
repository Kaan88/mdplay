//! Read-only ListenBrainz data. The only identifiers taken from replies and
//! reused in requests are validated IDs and percent-encoded Wikipedia titles.
use crate::{
    artwork::uuid,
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
    },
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
    let mut info = [-1; 4];
    let data = rate
        .fetch(live, url, JSON, 1000, Some(&mut info))
        .ok_or(OFFLINE)?;
    response(url, info[0], &data)
}
fn response(url: &str, status: i32, data: &[u8]) -> Result<Value> {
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
fn check_reply(url: &str, v: &Value) -> Result<()> {
    if v.get("error").is_some() {
        return Err(OFFLINE);
    }
    if url.starts_with(LB) {
        if url.ends_with("/listen-count") {
            return v["payload"]["count"].as_u64().map(|_| ()).ok_or(OFFLINE);
        }
        let rows = if url.contains("/popularity/") {
            v.as_array()
        } else {
            let kind = PAGES
                .iter()
                .find(|p| url.contains(&format!("/{p}?")))
                .ok_or(OFFLINE)?;
            v["payload"][*kind].as_array()
        }
        .ok_or(OFFLINE)?;
        if rows.is_empty() {
            return Err(EMPTY);
        }
        return rows
            .iter()
            .all(|row| {
                if url.contains("/popularity/") {
                    row["total_listen_count"].is_u64()
                        && (text(row, "recording_name").is_some()
                            || text(&row["release_group"], "name").is_some())
                } else if url.contains("/listens?") {
                    text(&row["track_metadata"], "artist_name").is_some()
                        && text(&row["track_metadata"], "track_name").is_some()
                } else {
                    text(row, "artist_name").is_some() && row["listen_count"].is_u64()
                }
            })
            .then_some(())
            .ok_or(OFFLINE);
    }
    let valid = if url.starts_with(MB) {
        if url.contains("?query=") {
            v["count"].is_u64() && v["artists"].is_array()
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
    query(q, &|url| cached(url, &root, refresh, live)).unwrap_or_else(Page::note)
}
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(200).collect()
}
fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k)?.as_str().filter(|s| !s.trim().is_empty())
}
fn query(q: Query, get: &Fetch<'_>) -> Result<Page> {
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
            for row in list.iter().take(20) {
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
        } => {
            if artist.trim().is_empty() {
                return Err("No playing artist");
            }
            let id = if uuid(&id) {
                id
            } else {
                resolve(&artist, get)?
            };
            let mut result = Page {
                title: artist,
                rows: vec![title, album],
                ..Page::default()
            };
            result.rows.retain(|s| !s.is_empty());
            for (path, label) in [
                ("recordings", "Top tracks"),
                ("release-groups", "Top albums"),
            ] {
                match get(&format!("{LB}/popularity/top-{path}-for-artist/{id}")) {
                    Ok(data) => {
                        let list = data.as_array().ok_or(OFFLINE)?;
                        for (i, row) in list.iter().take(3).enumerate() {
                            let Some(name) = text(row, "recording_name")
                                .or_else(|| text(&row["release_group"], "name"))
                            else {
                                continue;
                            };
                            let Some(n) = row["total_listen_count"].as_u64() else {
                                continue;
                            };
                            if i == 0 {
                                result.rows.push(label.into());
                            }
                            result
                                .rows
                                .push(format!("{}   ·   {n} listens", clean(name)));
                        }
                    }
                    Err(msg) => result.note = msg.into(),
                }
            }
            if !result
                .rows
                .iter()
                .any(|s| matches!(s.as_str(), "Top albums" | "Top tracks"))
                && result.note.is_empty()
            {
                result.note = EMPTY.into();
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

fn resolve(artist: &str, get: &Fetch<'_>) -> Result<String> {
    let escaped = artist.replace('\\', "\\\\").replace('"', "\\\"");
    let query = encode(&format!("artist:\"{escaped}\""));
    let data = get(&format!("{MB}/artist?query={query}&limit=10&fmt=json"))?;
    let rows = data["artists"].as_array().ok_or(OFFLINE)?;
    if data["count"].as_u64() != Some(rows.len() as u64) {
        return Err(EMPTY);
    }
    let mut matches = rows
        .iter()
        .filter(|v| text(v, "name").is_some_and(|s| key(s) == key(artist)));
    let id = text(matches.next().ok_or(EMPTY)?, "id")
        .filter(|s| uuid(s))
        .ok_or(EMPTY)?;
    if matches.next().is_some() {
        return Err(EMPTY);
    }
    Ok(id.into())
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
            resolve("名", &|_| fixture(
                json!({"count":2,"artists":[{"name":"名","id":ID},{"name":"名","id":ID}]})
            )),
            Err(EMPTY)
        );
        assert_eq!(
            resolve("名", &|_| fixture(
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
}
