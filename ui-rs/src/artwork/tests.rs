use super::*;
use crate::art::fixtures;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
};

fn album() -> Album {
    Album {
        artist: "Лунный  Дом".into(),
        title: "雨・空".into(),
    }
}
fn folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("mdplay-art-{name}-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn strict_image_authorities() {
    assert!(Deezer.allows("https://cdn-images.dzcdn.net/p.jpg"));
    for url in [
        "http://dzcdn.net/x",
        "https://dzcdn.net:443/x",
        "https://dzcdn.net@else.org/x",
        "https://other@dzcdn.net/x",
        "https://baddzcdn.net/x",
        "https://dzcdn.net.example/x",
        "https://bad\\.dzcdn.net/x",
        "https://%2e.dzcdn.net/x",
        "https://dzcdn.net/x\r\n",
        "https://theaudiodb.com/x",
    ] {
        assert!(!Deezer.allows(url));
    }
    assert!(!Audio.allows("https://dzcdn.net/x"));
    assert!(!Brainz.allows("https://else.org/x"));
    assert!(!uuid("../../../"));
}

#[test]
fn copies_keep_the_larger_original_and_different_covers_survive() {
    let mut gallery = vec![];
    let make = |side| {
        mdshared_text::image::encode_png(
            &mdshared_text::image::Image::new(
                side,
                side,
                [18, 44, 88, 255].repeat((side * side) as usize),
            )
            .unwrap(),
        )
    };
    for side in [32, 32, 128, 64] {
        Photo::new(make(side), "Track", false)
            .unwrap()
            .insert(&mut gallery)
    }
    assert_eq!(gallery.len(), 1);
    assert_eq!(gallery[0].pixels, 128 * 128);
    Photo::new(landscape(64), "Test", true)
        .unwrap()
        .insert(&mut gallery);
    Photo::new(fixtures::WIDE.to_vec(), "Track", false)
        .unwrap()
        .insert(&mut gallery);
    assert_eq!(gallery.len(), 3);
    assert!(gallery[2].artist);
    assert!(Photo::new(fixtures::UNSUPPORTED.to_vec(), "", false).is_none());
    assert!(art::artwork(&landscape(1050), 1024).is_some_and(|(_, w, _, _)| w == 1024));
}

#[test]
fn exclusive_and_confirmed_writes() {
    for path in [
        "http://invalid/t.mp3",
        "unpack://zip|file://C:\\x.zip|t.mp3",
        "webdav://host/x",
        "custom://C:/x",
        "file://server/a",
        "\\\\share\\folder\\x",
        "C:foo",
        "C:/abc:stream",
    ] {
        assert!(local_file(path).is_none())
    }
    assert!(local_file("file://C:\\folder\\song.flac").is_some());
    let root = folder("save");
    let song = root.join("song.flac");
    assert!(destination(&song, fixtures::RGB).is_none());
    fs::write(&song, []).unwrap();
    for (bytes, name) in [(fixtures::RGB, "cover.jpg"), (fixtures::ALPHA, "cover.png")] {
        let target = destination(&song, bytes).unwrap();
        assert_eq!(target, root.join(name));
        network::write(&target, bytes, false).unwrap();
        assert!(network::write(&target, b"other", false).is_err());
        assert_eq!(fs::read(&target).unwrap(), bytes);
        network::write(&target, b"other", true).unwrap();
        assert_eq!(fs::read(target).unwrap(), b"other");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn eviction_damage_failure_and_miss_expiry() {
    let root = folder("cap");
    let old = root.join("old.art");
    let recent = root.join("recent.art");
    let set_age = |p: &Path, age| {
        fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - age)
            .unwrap()
    };
    fs::File::create(&old).unwrap().set_len(BUDGET - 4).unwrap();
    set_age(&old, DAY);
    fs::write(&recent, b"bad").unwrap();
    network::store(&root.join("fresh.art"), b"miss", BUDGET).unwrap();
    assert!(!old.exists() && recent.exists());
    assert!(cached(&recent, "", false).is_none());
    let miss = root.join("fresh.art");
    assert!(matches!(cached(&miss, "", false), Some(None)));
    set_age(&miss, DAY + Duration::from_secs(10));
    assert!(cached(&miss, "", false).is_none());
    for service in Service::ALL {
        let calls = std::cell::Cell::new(0);
        for _ in 0..2 {
            assert!(
                lookup(service, &album(), &root, &|_, _| {
                    calls.set(calls.get() + 1);
                    None
                })
                .is_empty()
            );
        }
        assert_eq!(calls.get(), 2);
    }
    fs::remove_dir_all(root).unwrap();
}

// Keep requests real all the way down to the fake GET ABI. Route a validated
// HTTPS request to a fresh loopback connection without trusting any reply URL.
fn local_reply(data: Vec<u8>, cap: usize) -> Option<Vec<u8>> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/art", listener.local_addr().unwrap());
    let task = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let lines = BufReader::new(&s)
            .lines()
            .map_while(Result::ok)
            .take_while(|s| !s.is_empty())
            .collect::<Vec<_>>();
        assert_eq!(lines[0], "GET /art HTTP/1.1");
        write!(
            s,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            data.len()
        )
        .unwrap();
        s.write_all(&data).unwrap();
    });
    let result = crate::host::http_get(&AtomicBool::new(true), &url, cap);
    task.join().unwrap();
    result
}
#[test]
fn a_reply_does_not_keep_its_receive_buffer() {
    use crate::host::{fake, popularity};
    let picture = local_reply(fixtures::RGB.to_vec(), crate::art::MAX_BYTES).unwrap();
    assert_eq!(picture, fixtures::RGB);
    assert!(picture.capacity() < 1 << 20, "{}", picture.capacity());
    fake::reset();
    fake::with(|h| h.popularity = vec![(200, b"[]".to_vec())]);
    let id = "00000000-0000-0000-0000-000000000001";
    let list = popularity(&AtomicBool::new(true), id, 0, "test", &mut [-1; 4]).unwrap();
    assert_eq!(list, b"[]");
    assert!(list.capacity() < 1 << 20, "{}", list.capacity());
}
#[test]
fn services_over_loopback() {
    for service in Service::ALL {
        let root = folder(service.name());
        let good = match service {
            Deezer => {
                r#"{"data":[{"title":"雨・空","artist":{"name":"лунный дом","picture_xl":"https://dzcdn.net/p"},"cover_xl":"https://dzcdn.net/c"}]}"#
            }
            Brainz => {
                r#"{"releases":[{"title":"雨・空","artist-credit":[{"name":"лунный дом"}],"id":"00000000-0000-0000-0000-000000000001"}]}"#
            }
            Audio => {
                r#"{"album":[{"idArtist":"7","strArtist":"лунный дом","strAlbum":"雨・空","strAlbumThumb":"https://www.theaudiodb.com/a"}],"artists":[{"idArtist":"7","strArtist":"лунный дом","strArtistThumb":"https://www.theaudiodb.com/p"}]}"#
            }
        };
        for bad in [b"{".to_vec(), vec![b' '; JSON + 1]] {
            assert!(discover(service, &album(), &|_, n| local_reply(bad.clone(), n)).is_err())
        }
        let empty = r#"{"data":[],"total":0,"releases":[],"album":null,"artists":null}"#;
        for body in [
            good.replace("дом", "дома"),
            good.replace("雨・空", "雨空"),
            empty.into(),
        ] {
            let choices = discover(service, &album(), &|url, n| {
                let text = if url.contains("search/artist") || url.contains("/search.php?") {
                    empty
                } else {
                    &body
                };
                local_reply(text.as_bytes().to_vec(), n)
            })
            .unwrap();
            assert!(choices.iter().all(Vec::is_empty))
        }
        let hits = lookup(service, &album(), &root, &|url, n| {
            assert!(url.starts_with("https://"));
            local_reply(
                if n == JSON {
                    good.as_bytes().to_vec()
                } else {
                    fixtures::RGB.to_vec()
                },
                n,
            )
        });
        assert_eq!(hits.len(), if service == Brainz { 1 } else { 2 });
        assert_eq!(
            lookup(service, &album(), &root, &|_, _| panic!("cache miss")).len(),
            hits.len()
        );
        fs::remove_dir_all(root).unwrap();
    }
}
#[test]
fn random_replies_are_bounded() {
    let mut seed = 0x719085d1_u32;
    for n in 0..2000 {
        let bytes: Vec<u8> = (0..n % 512)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            })
            .collect();
        let _ = discover(Service::ALL[n % 3], &album(), &|_, _| Some(bytes.clone()));
        let _ = Photo::new(bytes, "", false);
    }
}

#[test]
fn simultaneous_lyrics_and_artwork_requests_have_separate_lifetimes() {
    use crate::lyrics::{Mode, Request, Track, online};
    use std::sync::atomic::AtomicBool;
    let root = folder("overlap");
    let lyrics = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", lyrics.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let req = Request {
            online: true,
            mode: Mode::Search,
            track: Track {
                artist: "Rain Dial".into(),
                title: "Colour".into(),
                seconds: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        online::lookup(&req, &base, &root, &AtomicBool::new(true)).unwrap()
    });
    let (mut socket, _) = lyrics.accept().unwrap();
    let request = BufReader::new(&socket)
        .lines()
        .map_while(Result::ok)
        .take_while(|s| !s.is_empty())
        .collect::<Vec<_>>();
    assert!(request[0].starts_with("GET /api/search?"));
    let live = AtomicBool::new(true);
    let result = discover(Brainz, &album(), &|_, n| {
        local_reply(br#"{"releases":[]}"#.to_vec(), n)
    });
    assert!(result.is_ok());
    crate::host::cancel_http(&live);
    assert!(!live.load(Ordering::Acquire));
    assert!(crate::host::http_get(&live, "http://127.0.0.1:1/cancelled", JSON).is_none());
    write!(
        socket,
        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]"
    )
    .unwrap();
    drop(socket);
    assert!(worker.join().unwrap().is_empty());
    fs::remove_dir_all(folder("overlap")).unwrap();
}

const RELEASE: &str = r#"{"releases":[{"title":"雨・空","artist-credit":[{"name":"лунный дом"}],"id":"00000000-0000-0000-0000-000000000001"}]}"#;
#[test]
fn archive_asks_for_1200_first() {
    let choices = discover(Brainz, &album(), &|_, _| Some(RELEASE.as_bytes().to_vec())).unwrap();
    assert!(choices[0][0].ends_with("/front-1200"));
}
#[test]
fn only_complete_image_misses_are_remembered() {
    for miss in [false, true] {
        let root = folder(if miss { "all404" } else { "failed" });
        let calls = std::cell::Cell::new(0);
        for _ in 0..2 {
            lookup(Brainz, &album(), &root, &|url, _| {
                if url.starts_with("https://musicbrainz.org/") {
                    return Some(RELEASE.as_bytes().to_vec());
                }
                calls.set(calls.get() + 1);
                miss.then(Vec::new)
            });
        }
        assert_eq!(calls.get(), if miss { 3 } else { 6 });
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn cancelled_candidate_cannot_publish_a_miss() {
    let root = folder("cancelled-miss");
    let live = AtomicBool::new(true);
    lookup_live(
        Brainz,
        &album(),
        &root,
        &|_, n| {
            if n == JSON {
                Some(RELEASE.as_bytes().to_vec())
            } else {
                live.store(false, Ordering::Release);
                Some(Vec::new())
            }
        },
        &live,
    );
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    fs::remove_dir_all(root).unwrap();
}
