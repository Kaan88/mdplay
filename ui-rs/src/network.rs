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
    pub fn get(&self, live: &AtomicBool, url: &str, cap: usize, ms: u64) -> Option<Vec<u8>> {
        self.fetch(live, url, cap, ms, None)
    }
    pub fn fetch(
        &self,
        live: &AtomicBool,
        url: &str,
        cap: usize,
        ms: u64,
        mut meta: Option<&mut [i32; 4]>,
    ) -> Option<Vec<u8>> {
        // Pace from completion, so a wait for an HTTP slot cannot bunch requests.
        let mut next = self.0.lock().ok()?;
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
        let data = match meta.as_deref_mut() {
            Some(m) => host::http_reply(live, url, cap, Some(m)),
            None => host::http_get(live, url, cap),
        };
        let pause = meta.map_or(ms, |m| rate_delay(ms, *m));
        *next = Some(Instant::now() + Duration::from_millis(pause));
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
    ms.max(1000 * window.max(retry).max(0) as u64)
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
    if !replace {
        return File::create_new(path)?.write_all(bytes);
    }
    let tmp = path.with_extension(format!("{}.part", std::process::id()));
    let mut f = File::create_new(&tmp)?;
    let result = f.write_all(bytes).and_then(|_| f.flush());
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
