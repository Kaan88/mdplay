//! Worker-only helpers. No cache names, errors or requests go to the console.
use crate::host;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

pub const JSON: usize = 1024 * 1024;
pub struct Rate(Mutex<Option<Instant>>);
pub static BRAINZ: Rate = Rate::new();
impl Rate {
    pub const fn new() -> Self {
        Self(Mutex::new(None))
    }
    pub fn musicbrainz(&self, live: &AtomicBool, url: &str, cap: usize) -> Option<Vec<u8>> {
        self.get(live, url, cap, 1000)
    }
    pub fn get(&self, live: &AtomicBool, url: &str, cap: usize, ms: u64) -> Option<Vec<u8>> {
        // Pace from completion, so a wait for an HTTP slot cannot bunch requests.
        let mut next = self.0.lock().ok()?;
        while let Some(at) = *next {
            let wait = at.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                break;
            }
            if !live.load(Ordering::Acquire) {
                return None;
            }
            std::thread::sleep(wait.min(Duration::from_millis(50)));
        }
        if !live.load(Ordering::Acquire) {
            return None;
        }
        let data = host::http_get(live, url, cap);
        *next = Some(Instant::now() + Duration::from_millis(ms));
        data
    }
}

// Accept only unambiguous DNS authorities. No userinfo, ports, escapes,
// backslashes, fragments or empty labels. The path never becomes a file name.
pub fn allowed(url: &str, domains: &[&str]) -> bool {
    let Some((host, path)) = url.strip_prefix("https://").and_then(|s| s.split_once('/')) else {
        return false;
    };
    !path.is_empty()
        && url.len() <= 8192
        && url
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'#'))
        && host.len() <= 253
        && host.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && domains.iter().any(|suffix| {
            host == *suffix || host.strip_suffix(suffix).is_some_and(|p| p.ends_with('.'))
        })
}

pub fn read(path: &Path, cap: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(cap as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= cap).then_some(bytes)
}
pub fn write(path: &Path, bytes: &[u8], replace: bool) -> std::io::Result<()> {
    write_with(path, replace, |f| f.write_all(bytes))
}
fn write_with(
    path: &Path,
    replace: bool,
    put: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    if !replace {
        return put(&mut File::create_new(path)?);
    }
    let tmp = path.with_extension(format!("{}.part", std::process::id()));
    let mut f = File::create_new(&tmp)?;
    let result = put(&mut f).and_then(|_| f.flush());
    drop(f);
    let result = result.and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn store(path: &Path, bytes: &[u8], budget: u64) -> std::io::Result<()> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(root) = path.parent() else {
        return Ok(());
    };
    fs::create_dir_all(root)?;
    let mut files = Vec::new();
    let mut total = bytes.len() as u64;
    for e in fs::read_dir(root)? {
        let e = e?;
        if !e.file_type()?.is_file()
            || !matches!(
                e.path().extension().and_then(|v| v.to_str()),
                Some("art" | "part" | "json")
            )
        {
            continue;
        }
        let m = e.metadata()?;
        total = total.saturating_add(m.len());
        files.push((m.modified()?, e.path(), m.len()));
    }
    files.sort_unstable();
    for (_, old, len) in files {
        if total <= budget {
            break;
        }
        if fs::remove_file(old).is_ok() {
            total = total.saturating_sub(len)
        }
    }
    if total <= budget {
        write(path, bytes, true)?
    }
    Ok(())
}

/// Each generation owns its flag and reply. A notification for a retired
/// generation can only drain a completed reply from the current one.
pub struct Work<T> {
    live: std::sync::Arc<AtomicBool>,
    reply: std::sync::Arc<Mutex<Option<T>>>,
}
impl<T: Send + 'static> Work<T> {
    pub fn start(run: impl FnOnce(&AtomicBool) -> T + Send + 'static) -> Option<Self> {
        use std::sync::Arc;
        let live = Arc::new(AtomicBool::new(true));
        let reply = Arc::new(Mutex::new(None));
        let work = Self {
            live: live.clone(),
            reply: reply.clone(),
        };
        host::start_work(move || {
            let result = run(&live);
            if live.load(Ordering::Acquire)
                && let Ok(mut slot) = reply.lock()
            {
                *slot = Some(result)
            }
        })
        .then_some(work)
    }
    pub fn take(&self) -> Option<T> {
        self.reply.lock().ok()?.take()
    }
}
impl<T> Drop for Work<T> {
    fn drop(&mut self) {
        host::cancel_http(&self.live)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_exclusive_creation_cleans_its_own_file() {
        let p = std::env::temp_dir().join(format!("mdplay-write-{}", std::process::id()));
        assert!(
            write_with(&p, false, |f| {
                f.write_all(b"partial")?;
                Err(std::io::Error::other("fixture"))
            })
            .is_err()
        );
        assert!(!p.exists());
        fs::write(&p, b"before").unwrap();
        assert!(write(&p, b"other", false).is_err());
        assert!(
            write_with(&p, true, |f| {
                f.write_all(b"partial")?;
                Err(std::io::Error::other("fixture"))
            })
            .is_err()
        );
        assert_eq!(fs::read(&p).unwrap(), b"before");
        assert!(
            !p.with_extension(format!("{}.part", std::process::id()))
                .exists()
        );
        fs::remove_file(p).unwrap();
    }
    #[test]
    fn miss_files_are_counted() {
        let p = std::env::temp_dir().join(format!("mdplay-miss-count-{}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        for i in 0..512 {
            fs::write(p.join(format!("{i}.art")), b"miss").unwrap();
        }
        store(&p.join("next.art"), b"miss", 8 << 20).unwrap();
        assert_eq!(fs::read_dir(&p).unwrap().count(), 512);
        assert!(p.join("next.art").exists());
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn panic_completes_the_worker_slot() {
        let w = Work::<bool>::start(|_| panic!("worker fixture")).unwrap();
        assert_eq!(w.take(), Some(false));
    }

    #[test]
    fn busy_musicbrainz_retries_once_then_cools_down() {
        use std::{
            io::{BufRead, BufReader},
            net::TcpListener,
        };
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/busy", server.local_addr().unwrap());
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let n = count.clone();
        let worker = std::thread::spawn(move || {
            for socket in server.incoming().take(2) {
                let mut socket = socket.unwrap();
                for line in BufReader::new(&socket).lines() {
                    if line.unwrap().is_empty() {
                        break;
                    }
                }
                n.fetch_add(1, Ordering::Relaxed);
                socket
                    .write_all(b"HTTP/1.1 503 Busy\r\nRetry-After: 1\r\nContent-Length: 0\r\n\r\n")
                    .unwrap();
            }
        });
        let r = Rate::new();
        let start = Instant::now();
        let live = AtomicBool::new(true);
        assert!(r.musicbrainz(&live, &url, JSON).is_none());
        assert_eq!(count.load(Ordering::Relaxed), 2);
        assert!(start.elapsed() >= Duration::from_secs(1));
        worker.join().unwrap();
        assert!(r.musicbrainz(&live, &url, JSON).is_none());
    }
}
