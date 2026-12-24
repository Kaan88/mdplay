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
    #[cfg(test)]
    pub fn hold(&self, wait: Option<Duration>) {
        *self.0.lock().unwrap() = wait.map(|d| Instant::now() + d);
    }
    pub fn musicbrainz(&self, live: &AtomicBool, url: &str, cap: usize) -> Option<Vec<u8>> {
        // Keep busy responses separate from persistent negative results.
        static BUSY: Mutex<Vec<(u64, Instant)>> = Mutex::new(Vec::new());
        let key = crate::lyrics::fingerprint(&[url.as_bytes()]);
        {
            let mut busy = BUSY.lock().ok()?;
            busy.retain(|(_, until)| *until > Instant::now());
            if busy.iter().any(|(k, _)| *k == key) {
                return None;
            }
        }
        for attempt in 0..2 {
            let mut info = [-1; 4];
            let data = self.fetch(live, url, cap, 1000, Some(&mut info))?;
            if !live.load(Ordering::Acquire) {
                return None;
            }
            match info[0] {
                200 => return Some(data),
                503 if attempt == 0 => continue,
                503 => {
                    let mut busy = BUSY.lock().ok()?;
                    if busy.len() >= 128 {
                        busy.remove(0);
                    }
                    busy.push((key, Instant::now() + Duration::from_secs(300)));
                }
                _ => {}
            }
            break;
        }
        None
    }

    // Only a completed 404 may become an empty candidate. A damaged 200
    // or an interrupted request must leave the candidate eligible for retry.
    pub fn get(&self, live: &AtomicBool, url: &str, cap: usize, ms: u64) -> Option<Vec<u8>> {
        let mut info = [-1; 4];
        let bytes = self.fetch(live, url, cap, ms, Some(&mut info))?;
        if !live.load(Ordering::Acquire) {
            return None;
        }
        match info[0] {
            200 if !bytes.is_empty() => Some(bytes),
            404 => Some(Vec::new()),
            _ => None,
        }
    }
    pub fn fetch(
        &self,
        live: &AtomicBool,
        url: &str,
        cap: usize,
        ms: u64,
        meta: Option<&mut [i32; 4]>,
    ) -> Option<Vec<u8>> {
        self.paced(live, ms, meta.unwrap_or(&mut [-1; 4]), |info| {
            host::http_reply(live, url, cap, Some(info))
        })
    }
    pub fn paced(
        &self,
        live: &AtomicBool,
        ms: u64,
        meta: &mut [i32; 4],
        run: impl FnOnce(&mut [i32; 4]) -> Option<Vec<u8>>,
    ) -> Option<Vec<u8>> {
        // Pace from completion, so a wait for an HTTP slot cannot bunch requests.
        let mut next = loop {
            if !live.load(Ordering::Acquire) {
                return None;
            }
            match self.0.try_lock() {
                Ok(slot) => break slot,
                Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    std::thread::sleep(Duration::from_millis(50))
                }
            }
        };
        while let Some(at) = *next {
            let wait = at.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                break;
            }
            // Preserve long server deadlines, but release the worker promptly.
            // A later user refresh can try again after the window expires.
            if wait > Duration::from_secs(5) || !live.load(Ordering::Acquire) {
                return None;
            }
            std::thread::sleep(wait.min(Duration::from_millis(50)));
        }
        if !live.load(Ordering::Acquire) {
            return None;
        }
        let data = run(meta);
        *next = Some(Instant::now() + Duration::from_millis(rate_delay(ms, *meta)));
        data
    }
}

// ListenBrainz asks for both a one-per-second floor and server window
// handling. A missing reset on a throttle gets a conservative minute.
pub fn rate_delay(ms: u64, [status, left, reset, retry]: [i32; 4]) -> u64 {
    let window = if left == 0 || status == 429 {
        if reset > 0 { reset } else { 60 }
    } else {
        0
    };
    ms.max(1000 * window.max(retry).max(0) as u64).min(600_000)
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
    struct Incomplete<'a>(Option<&'a Path>);
    impl Drop for Incomplete<'_> {
        fn drop(&mut self) {
            if let Some(path) = self.0 {
                let _ = fs::remove_file(path);
            }
        }
    }
    let tmp = path.with_extension(format!("{}.part", std::process::id()));
    let dest = if replace { &tmp } else { path };
    let file = File::create_new(dest)?;
    let mut guard = Incomplete(Some(dest));
    // This binding closes before the cleanup guard runs, even on unwind.
    let mut f = file;
    put(&mut f)?;
    f.flush()?;
    drop(f);
    if replace {
        fs::rename(dest, path)?;
    }
    guard.0 = None;
    Ok(())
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
        if e.path() == path
            || !e.file_type()?.is_file()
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
    let mut count = files.len();
    for (_, old, len) in files {
        if total <= budget && count < 512 {
            break;
        }
        if fs::remove_file(old).is_ok() {
            count -= 1;
            total = total.saturating_sub(len)
        }
    }
    if total <= budget && count < 512 {
        write(path, bytes, true)?
    }
    Ok(())
}

/// Each generation owns its flag and reply. A notification for a retired
/// generation can only drain a completed reply from the current one.
pub struct Work<T> {
    pub(crate) live: std::sync::Arc<AtomicBool>,
    reply: std::sync::Arc<Mutex<Option<T>>>,
}
impl<T: Send + 'static> Work<T> {
    pub fn start(run: impl FnOnce(&AtomicBool) -> T + Send + 'static) -> Option<Self>
    where
        T: Default,
    {
        Self::start_or(run, T::default)
    }
    pub fn start_or(
        run: impl FnOnce(&AtomicBool) -> T + Send + 'static,
        failure: impl FnOnce() -> T + Send + 'static,
    ) -> Option<Self> {
        use std::sync::Arc;
        let live = Arc::new(AtomicBool::new(true));
        let reply = Arc::new(Mutex::new(None));
        let work = Self {
            live: live.clone(),
            reply: reply.clone(),
        };
        host::start_work(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&live)))
                .unwrap_or_else(|_| failure());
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
        fs::remove_file(&p).unwrap();
        fs::create_dir(&p).unwrap();
        assert!(write(&p, b"other", true).is_err());
        assert!(
            !p.with_extension(format!("{}.part", std::process::id()))
                .exists()
        );
        fs::remove_dir(p).unwrap();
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

    #[test]
    fn cancellation_interrupts_a_service_deadline() {
        let r = Rate::new();
        *r.0.lock().unwrap() = Some(Instant::now() + Duration::from_secs(5));
        let live = std::sync::Arc::new(AtomicBool::new(true));
        let stop = live.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            stop.store(false, Ordering::Release);
        });
        assert!(
            r.musicbrainz(&live, "http://127.0.0.1:1/cancel", JSON)
                .is_none()
        );
        t.join().unwrap();
        assert!(crate::host::fake::with(|h| h.agents.is_empty()));
    }

    #[test]
    fn server_delays_cannot_overflow_or_run_forever() {
        assert_eq!(rate_delay(1000, [429, 0, i32::MAX, i32::MAX]), 600_000);
        assert_eq!(rate_delay(1000, [200, 2, i32::MIN, i32::MIN]), 1000);
        assert_eq!(rate_delay(1000, [429, 0, -2, -3]), 60_000);
    }
}
