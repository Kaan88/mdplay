//! The notification area icon's window side (D-110 to D-112, D-114): the toolkit's `tray` (its
//! own hidden window and thread, `Shell_NotifyIconW`) made while the icon is wanted and dropped
//! when it is not, the window hidden to it and shown again, and what the icon's clicks and menu
//! ask, done on foobar2000's main thread. Nothing runs at rest: the icon's thread waits in its
//! message loop, and the tooltip and menu are set only when they change, which is only after an
//! event.
//!
//! The toolkit bounds creation on mdplay's maker thread. Normal window events never wait for
//! the maker, and hiding can wait briefly for its posted answer. Explorer recovery belongs to
//! the toolkit while it has a tray. A wake reporting icon loss restores a hidden window and
//! starts the same retry delay as a refused creation.

use super::{HWND_MAIN, WINDOW_LOOK, is_visible, offscreen, sync_frame, sync_window, with_app};
use crate::host;
use crate::tray::{self, ClickGate, HidePlan, IconStatus, IconStep, RestartAction, TrayAction};
use mdshared_ui::tray::{Event, Identity, Tray};
use std::cell::{Cell, RefCell};
use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, IsIconic, IsWindowVisible, PostMessageW, SM_CXSMICON, SW_HIDE, SW_MINIMIZE,
    SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE, SetForegroundWindow, ShowWindow, WM_APP,
};

/// The icon's messages to mdplay's window, by `wParam`: [`EVENTS`], [`READY`], [`MADE`],
/// [`MINIMIZED`].
pub(super) const WM_TRAY: u32 = WM_APP + 0x40;
/// The icon's thread has events waiting.
pub(super) const EVENTS: usize = 0;
/// The window is up and the icon may be made (posted once by `init`, so a first icon costs
/// nothing inside it).
pub(super) const READY: usize = 1;
/// The thread making an icon has its answer.
pub(super) const MADE: usize = 2;
/// The window was minimized (`WM_SIZE`), perhaps by Win+M or Win+Down, which send no
/// `SC_MINIMIZE`: posted, so it is hidden after the minimize has finished.
pub(super) const MINIMIZED: usize = 3;

/// How long hiding waits for an icon being made before it minimizes instead.
const HIDE_WAIT: Duration = Duration::from_millis(1000);

/// What the icon was last given, so it is told only of a change.
#[derive(PartialEq)]
struct Given {
    tip: String,
    menu: (bool, bool, bool),
}

/// An icon being made on a thread of its own.
struct Making {
    rx: Receiver<io::Result<Tray>>,
    retry_after_failure: bool,
}

thread_local! {
    static ICON: RefCell<Option<Tray>> = const { RefCell::new(None) };
    static GIVEN: RefCell<Option<Given>> = const { RefCell::new(None) };
    static MAKING: RefCell<Option<Making>> = const { RefCell::new(None) };
    /// When the shell last refused the icon; None after an icon was made or Explorer started.
    static REFUSED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The console heard of a refusal since the last icon was made.
    static LOGGED: Cell<bool> = const { Cell::new(false) };
    static CLICKS: Cell<ClickGate> = Cell::new(ClickGate::default());
    /// The threads that make and drop icons, joined before the window goes.
    static WORKERS: RefCell<Vec<JoinHandle<()>>> = const { RefCell::new(Vec::new()) };
    /// The window is hidden to the icon (by mdplay; Windows may hide it otherwise too).
    static HIDDEN: Cell<bool> = const { Cell::new(false) };
    /// `init` has returned: an icon may be made.
    static IS_READY: Cell<bool> = const { Cell::new(false) };
}

#[cfg(test)]
thread_local! {
    static TEST_FAKE_MAKER: Cell<bool> = const { Cell::new(false) };
    static TEST_HIDE_WAITS: Cell<u32> = const { Cell::new(0) };
    static TEST_TRAY_FACTORY: RefCell<Option<std::sync::mpsc::Sender<&'static str>>> = const { RefCell::new(None) };
}

fn icon_status() -> IconStatus {
    let shown = ICON.with(|i| i.borrow().as_ref().map(Tray::is_shown));
    IconStatus::reported(shown, making())
}

fn making() -> bool {
    MAKING.with(|m| m.borrow().is_some())
}

fn may_try() -> bool {
    tray::may_try(REFUSED.get(), Instant::now())
}

fn hidden(hwnd: HWND) -> bool {
    HIDDEN.get() && unsafe { IsWindowVisible(hwnd) } == 0
}

fn keep_worker(t: JoinHandle<()>) {
    WORKERS.with(|w| {
        let mut w = w.borrow_mut();
        // Finished ones are joined at once (they have nothing left to wait for).
        let (done, running): (Vec<_>, Vec<_>) = w.drain(..).partition(|t| t.is_finished());
        for t in done {
            _ = t.join();
        }
        *w = running;
        w.push(t);
    });
}

/// Takes the icon away. Its drop posts its window a quit and waits for its thread, which tells
/// the shell; a hung shell would hold the main thread, so that wait is on a thread of its own.
fn let_go() {
    GIVEN.with(|g| *g.borrow_mut() = None);
    let Some(t) = ICON.with(|i| i.borrow_mut().take()) else {
        return;
    };
    // With no thread, the drop is done here: the closure, and the icon in it, are dropped.
    if let Ok(h) = std::thread::Builder::new()
        .name("mdplay-tray-drop".into())
        .spawn(move || drop(t))
    {
        keep_worker(h);
    }
}

fn icon_budget(elapsed: Duration) -> io::Result<Duration> {
    HIDE_WAIT
        .checked_sub(elapsed)
        .filter(|d| !d.is_zero())
        .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "tray deadline"))
}

fn make_with_fallback<T>(
    native: Option<impl FnOnce() -> io::Result<T>>,
    fallback: impl FnOnce() -> io::Result<T>,
) -> io::Result<T> {
    match native {
        Some(make) => match make() {
            Err(e) if e.kind() != io::ErrorKind::TimedOut => fallback(),
            result => result,
        },
        None => fallback(),
    }
}

/// Starts making the icon on a thread of its own; its answer comes as `WM_TRAY` [`MADE`].
fn start_make(hwnd: HWND) {
    #[cfg(test)]
    if TEST_FAKE_MAKER.get() {
        return;
    }
    if making() {
        return;
    }
    let started = Instant::now();
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 256) as u32;
    // foobar2000's icon is read here, on the main thread, as the shim needs.
    let icon = host::main_icon(size);
    #[cfg(test)]
    let test_factory = TEST_TRAY_FACTORY.with(|f| f.borrow_mut().take());
    let target = hwnd as isize;
    let (tx, rx) = std::sync::mpsc::channel();
    let made = std::thread::Builder::new()
        .name("mdplay-tray-make".into())
        .spawn(move || {
            let wake = move || unsafe {
                // From the icon's thread: the main thread takes the events in its own turn.
                PostMessageW(target as HWND, WM_TRAY, EVENTS, 0);
            };
            let identity = Identity {
                name: "mdplay",
                id: "mdplay",
            };
            let have_native = icon.is_some();
            #[cfg(test)]
            let have_native = have_native || test_factory.is_some();
            let tray = make_with_fallback(
                have_native.then_some(|| {
                    #[cfg(test)]
                    if let Some(factory) = &test_factory {
                        _ = factory.send("native");
                        return Err(io::Error::other("CopyIcon refused"));
                    }
                    match icon.as_ref() {
                        Some(icon) => Tray::from_hicon(
                            &identity,
                            icon.handle(),
                            wake,
                            Some(icon_budget(started.elapsed())?),
                        ),
                        None => Err(io::Error::other("no native icon")),
                    }
                }),
                || {
                    #[cfg(test)]
                    if let Some(factory) = &test_factory {
                        _ = factory.send("fallback");
                        return Err(io::Error::other("test fallback"));
                    }
                    match tray::fallback_icon(size) {
                        Some(image) => Tray::new_within(
                            &identity,
                            &image,
                            wake,
                            icon_budget(started.elapsed())?,
                        ),
                        None => Err(io::Error::other("no picture for it")),
                    }
                },
            );
            // If the window went away, the receiver is gone and the send error drops the icon.
            if tx.send(tray).is_ok() {
                unsafe { PostMessageW(target as HWND, WM_TRAY, MADE, 0) };
            }
        });
    match made {
        Ok(h) => {
            keep_worker(h);
            MAKING.with(|m| {
                *m.borrow_mut() = Some(Making {
                    rx,
                    retry_after_failure: false,
                });
            });
        }
        Err(e) => refused(&e.to_string()),
    }
}

fn refused(why: &str) {
    REFUSED.set(Some(Instant::now()));
    if !LOGGED.replace(true) {
        host::log(&format!(
            "mdplay: no notification area icon: {why} (asked again when Explorer starts, or in {} s)",
            tray::RETRY_AFTER.as_secs()
        ));
    }
}

fn took(answer: io::Result<Tray>) {
    let retry_after_failure =
        MAKING.with(|m| m.borrow_mut().take().is_some_and(|m| m.retry_after_failure));
    match answer {
        Ok(t) => {
            ICON.with(|i| *i.borrow_mut() = Some(t));
            GIVEN.with(|g| *g.borrow_mut() = None);
            REFUSED.set(None);
            LOGGED.set(false);
        }
        Err(_) if retry_after_failure => {
            REFUSED.set(None);
        }
        Err(e) => {
            refused(&e.to_string());
        }
    }
}

/// Takes the icon being made, if its answer has come (waiting up to `wait`).
fn take_made(wait: Duration) {
    #[cfg(test)]
    if !wait.is_zero() && TEST_FAKE_MAKER.get() {
        TEST_HIDE_WAITS.set(TEST_HIDE_WAITS.get() + 1);
        return;
    }
    let answer = MAKING.with(|m| {
        let m = m.borrow();
        let m = m.as_ref()?;
        Some(if wait.is_zero() {
            m.rx.try_recv().map_err(|e| e == TryRecvError::Disconnected)
        } else {
            m.rx.recv_timeout(wait)
                .map_err(|e| e == RecvTimeoutError::Disconnected)
        })
    });
    match answer {
        None | Some(Err(false)) => {}
        Some(Ok(a)) => took(a),
        Some(Err(true)) => took(Err(io::Error::other("the icon's thread ended"))),
    }
}

/// Puts the icon up or takes it down as the look and the window want it, and gives it a changed
/// tooltip or menu. Called from every `sync_window`: a comparison when nothing changed.
pub(super) fn sync(hwnd: HWND) {
    if !IS_READY.get() {
        return;
    }
    let show = WINDOW_LOOK.get().1;
    match tray::icon_step(show, hidden(hwnd), icon_status(), may_try()) {
        IconStep::Nothing => return,
        IconStep::Make => {
            start_make(hwnd);
            return;
        }
        IconStep::Drop => {
            let_go();
            return;
        }
        IconStep::DropLost => {
            discard_lost_icon();
            if hidden(hwnd) {
                restore(hwnd);
            }
            return;
        }
        IconStep::Restore => {
            restore(hwnd);
            return;
        }
        IconStep::Give => {}
    }
    let Some((tip_same, play)) = with_app(|a| {
        let same = GIVEN.with(|g| g.borrow().as_ref().is_some_and(|g| g.tip == a.tray_tip));
        (same, a.play_state())
    }) else {
        return;
    };
    let menu = (play.playing, play.paused, is_visible());
    let menu_same = GIVEN.with(|g| g.borrow().as_ref().is_some_and(|g| g.menu == menu));
    if tip_same && menu_same {
        return;
    }
    let Some(tip) = with_app(|a| a.tray_tip.clone()) else {
        return;
    };
    ICON.with(|i| {
        if let Some(t) = i.borrow_mut().as_mut() {
            if !tip_same {
                _ = t.set_tooltip(&tip);
            }
            if !menu_same {
                _ = t.set_menu(&tray::menu(play, menu.2));
            }
        }
    });
    GIVEN.with(|g| *g.borrow_mut() = Some(Given { tip, menu }));
}

/// The window hidden to the icon (D-110): the icon first, so a window is never hidden with
/// nothing to bring it back from; when the shell refuses one (or does not answer in a second),
/// minimized instead.
pub(super) fn hide_to_tray(hwnd: HWND) {
    IS_READY.set(true);
    take_made(Duration::ZERO);
    if icon_status() == IconStatus::Lost {
        discard_lost_icon();
    }
    let mut plan = tray::hide_plan(icon_status() == IconStatus::Shown, making(), may_try());
    if plan == HidePlan::MakeAndWait {
        start_make(hwnd);
        take_made(HIDE_WAIT);
        plan = tray::hide_plan(icon_status() == IconStatus::Shown, false, false);
    }
    if plan != HidePlan::Hide {
        unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
        return;
    }
    HIDDEN.set(true);
    unsafe { ShowWindow(hwnd, SW_HIDE) };
    // As a minimize: no frames, no seek bar tick (sync_timer reads the window hidden).
    sync_frame(hwnd, None);
    sync_window();
}

/// Whether the window is hidden to the icon now.
pub(super) fn is_hidden() -> bool {
    let hwnd = HWND_MAIN.get() as HWND;
    !hwnd.is_null() && hidden(hwnd)
}

/// The window shown again from the icon or minimized, and brought forward (off screen in a test,
/// shown without being activated and never brought forward).
pub(super) fn restore(hwnd: HWND) {
    HIDDEN.set(false);
    unsafe {
        if offscreen() {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        } else {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            } else {
                ShowWindow(hwnd, SW_SHOW);
            }
            SetForegroundWindow(hwnd);
        }
    }
    sync_window();
}

/// Handle the broadcast when there is no toolkit tray to do the re-add.
pub(super) fn taskbar_created(hwnd: HWND) {
    match icon_status().on_restart() {
        RestartAction::RetryNow => {
            REFUSED.set(None);
            sync(hwnd);
        }
        RestartAction::RetryOnFailure => MAKING.with(|m| {
            if let Some(pending) = m.borrow_mut().as_mut() {
                pending.retry_after_failure = true;
            }
        }),
        RestartAction::Toolkit => {}
    }
}

fn discard_lost_icon() {
    refused("Explorer could not put the icon back");
    let_go();
}

/// `WM_TRAY`: what the person did with the icon is done, the icon may be made (after `init`), an
/// icon has been made, or the window was minimized.
pub(super) fn message(hwnd: HWND, what: usize) {
    match what {
        READY => {
            IS_READY.set(true);
            sync(hwnd);
            return;
        }
        MADE => {
            take_made(Duration::ZERO);
            sync_window();
            return;
        }
        MINIMIZED => {
            let close = WINDOW_LOOK.get().0;
            let plan = tray::hide_plan(icon_status() == IconStatus::Shown, making(), may_try());
            if unsafe { IsIconic(hwnd) } != 0
                && !hidden(hwnd)
                && tray::minimized_hides(close, plan, making())
            {
                hide_to_tray(hwnd);
            }
            return;
        }
        _ => {}
    }
    // Wake also reports a change in visibility, even when no click is queued.
    if icon_status() == IconStatus::Lost {
        sync(hwnd);
        return;
    }
    let events = ICON.with(|i| i.borrow().as_ref().map(Tray::events).unwrap_or_default());
    let within = Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
    for e in events {
        let play = host::pb_state();
        let shown = is_visible();
        let action = match e {
            Event::Clicked => {
                let mut gate = CLICKS.get();
                let pass = gate.pass(Instant::now(), within);
                CLICKS.set(gate);
                pass.then(|| tray::click(shown))
            }
            Event::MiddleClicked => Some(tray::middle_click(play)),
            Event::Chosen(id) => tray::chosen(id, play, shown),
        };
        match action {
            Some(TrayAction::Restore) => restore(hwnd),
            Some(TrayAction::Hide) => hide_to_tray(hwnd),
            Some(TrayAction::Playback(cmd)) => host::pb_command(cmd),
            Some(TrayAction::Exit) => host::cmd(host::CMD_EXIT),
            None => {}
        }
    }
    sync_window();
}

/// The window goes: the icon with it, and every thread that made or dropped one is waited for,
/// so none outlives the component.
pub(super) fn shutdown() {
    ICON.with(|i| i.borrow_mut().take());
    GIVEN.with(|g| *g.borrow_mut() = None);
    let pending = MAKING.with(|m| m.borrow_mut().take());
    let workers = WORKERS.with(|w| std::mem::take(&mut *w.borrow_mut()));
    for t in workers {
        _ = t.join();
    }
    // An icon made while the window went: dropped here, after its maker ended.
    if let Some(m) = pending {
        drop(m.rx.try_recv());
    }
    HIDDEN.set(false);
    IS_READY.set(false);
    REFUSED.set(None);
    LOGGED.set(false);
    CLICKS.set(ClickGate::default());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tray::TrayShow;

    #[test]
    fn maker_tries_accent_when_native_copy_is_refused() {
        shutdown();
        let (tx, rx) = std::sync::mpsc::channel();
        TEST_TRAY_FACTORY.with(|factory| *factory.borrow_mut() = Some(tx));
        start_make(std::ptr::null_mut());
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), "native");
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), "fallback");
        shutdown();
    }

    #[test]
    fn later_hide_waits_after_a_restart_failure_delivered_outside_hide() {
        shutdown();
        TEST_FAKE_MAKER.set(true);
        TEST_HIDE_WAITS.set(0);
        let (tx, rx) = std::sync::mpsc::channel();
        MAKING.with(|m| {
            *m.borrow_mut() = Some(Making {
                rx,
                retry_after_failure: false,
            })
        });
        let hwnd = std::ptr::null_mut();
        hide_to_tray(hwnd);
        assert_eq!(TEST_HIDE_WAITS.get(), 1, "the initial hide waited");
        taskbar_created(hwnd);
        tx.send(Err(io::Error::from(io::ErrorKind::TimedOut)))
            .unwrap();
        message(hwnd, MADE);
        hide_to_tray(hwnd);
        assert_eq!(
            TEST_HIDE_WAITS.get(),
            2,
            "a later hide must wait for its own attempt"
        );
        TEST_FAKE_MAKER.set(false);
        shutdown();
    }

    #[test]
    fn a_slow_refusal_leaves_only_the_rest_of_the_second() {
        assert_eq!(
            icon_budget(Duration::from_millis(930)).unwrap(),
            Duration::from_millis(70)
        );
        for elapsed in [1000, 1010] {
            assert_eq!(
                icon_budget(Duration::from_millis(elapsed))
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::TimedOut
            );
        }
    }

    #[test]
    fn refused_native_icon_uses_accent_fallback() {
        let used = Cell::new(false);
        let result = make_with_fallback(
            Some(|| Err::<u8, _>(io::Error::other("CopyIcon refused"))),
            || {
                used.set(true);
                Ok(7)
            },
        );
        assert_eq!(result.unwrap(), 7);
        assert!(used.get());
        used.set(false);
        let result = make_with_fallback(
            Some(|| Err::<u8, _>(io::Error::from(io::ErrorKind::TimedOut))),
            || {
                used.set(true);
                Ok(7)
            },
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(
            !used.get(),
            "a hung shell must not start another tray worker"
        );
    }

    #[test]
    fn hide_consuming_restart_failure_waits_for_its_retry() {
        shutdown();
        TEST_FAKE_MAKER.set(true);
        TEST_HIDE_WAITS.set(0);
        let (tx, rx) = std::sync::mpsc::channel();
        MAKING.with(|m| {
            *m.borrow_mut() = Some(Making {
                rx,
                retry_after_failure: false,
            })
        });
        taskbar_created(std::ptr::null_mut());
        tx.send(Err(io::Error::from(io::ErrorKind::TimedOut)))
            .unwrap();
        hide_to_tray(std::ptr::null_mut());
        assert_eq!(
            TEST_HIDE_WAITS.get(),
            1,
            "the consuming hide waits for the retry"
        );
        TEST_FAKE_MAKER.set(false);
        shutdown();
    }

    #[test]
    fn broadcast_during_creation_lets_a_failed_attempt_retry_exactly_once() {
        fn pending() -> std::sync::mpsc::Sender<io::Result<Tray>> {
            let (tx, rx) = std::sync::mpsc::channel();
            MAKING.with(|m| {
                *m.borrow_mut() = Some(Making {
                    rx,
                    retry_after_failure: false,
                });
            });
            tx
        }

        let hwnd = std::ptr::null_mut();
        for kind in [io::ErrorKind::Other, io::ErrorKind::TimedOut] {
            let first = pending();
            taskbar_created(hwnd);
            taskbar_created(hwnd);
            assert_eq!(icon_status(), IconStatus::Making);
            first.send(Err(io::Error::from(kind))).unwrap();
            take_made(Duration::ZERO);
            assert_eq!(
                tray::icon_step(TrayShow::Always, false, icon_status(), may_try()),
                IconStep::Make,
                "a refusal after TaskbarCreated must retry without waiting"
            );

            let retry = pending();
            retry.send(Err(io::Error::from(kind))).unwrap();
            take_made(Duration::ZERO);
            assert_eq!(
                tray::icon_step(TrayShow::Always, false, icon_status(), may_try()),
                IconStep::Nothing,
                "the broadcast was already consumed by the first attempt"
            );
        }
        shutdown();
    }
}
