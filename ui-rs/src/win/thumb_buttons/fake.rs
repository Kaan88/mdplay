//! A taskbar for the tests: it writes down what it is asked, counts what is alive, and can refuse
//! or let a message in during a call as the real one does.

use crate::thumbbar::Shown;
use mdshared_text::image::Image;
use std::cell::{Cell, RefCell};
use std::io;
use windows_sys::Win32::Foundation::HWND;

thread_local! {
    pub static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    pub static SHELLS: Cell<i32> = const { Cell::new(0) };
    pub static ICONS: Cell<i32> = const { Cell::new(0) };
    /// There is no taskbar (COM or the shell's object is missing).
    pub static NO_TASKBAR: Cell<bool> = const { Cell::new(false) };
    /// Every add and update is refused.
    pub static REFUSE: Cell<bool> = const { Cell::new(false) };
    /// Run once inside the next call, as a message sent to the thread would be.
    pub static DURING: Cell<Option<fn()>> = const { Cell::new(None) };
}

pub fn reset() {
    CALLS.with(|c| c.borrow_mut().clear());
    NO_TASKBAR.set(false);
    REFUSE.set(false);
    DURING.set(None);
}

pub fn take() -> Vec<String> {
    CALLS.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

pub struct Shell;

impl Shell {
    pub fn new() -> io::Result<Shell> {
        if NO_TASKBAR.get() {
            CALLS.with(|c| c.borrow_mut().push("none".into()));
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        SHELLS.set(SHELLS.get() + 1);
        Ok(Shell)
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        assert_eq!(ICONS.get(), 0, "the pictures go before the shell's object");
        SHELLS.set(SHELLS.get() - 1);
    }
}

/// A picture, known by its side.
pub struct Icon(u32);

impl Drop for Icon {
    fn drop(&mut self) {
        ICONS.set(ICONS.get() - 1);
    }
}

fn note(what: &str, buttons: &[Shown<'_, Icon>]) -> io::Result<()> {
    let list: Vec<String> = buttons
        .iter()
        .map(|b| format!("{}:{}@{}", b.id, b.tip, b.icon.0))
        .collect();
    CALLS.with(|c| c.borrow_mut().push(format!("{what} {}", list.join(" "))));
    if let Some(f) = DURING.take() {
        f();
    }
    if REFUSE.get() {
        return Err(io::Error::from(io::ErrorKind::Unsupported));
    }
    Ok(())
}

impl crate::thumbbar::Shell for Shell {
    type Icon = Icon;

    fn icon(&mut self, image: &Image) -> io::Result<Icon> {
        ICONS.set(ICONS.get() + 1);
        Ok(Icon(image.width))
    }

    fn add(&mut self, _: HWND, buttons: &[Shown<'_, Icon>]) -> io::Result<()> {
        note("add", buttons)
    }

    fn update(&mut self, _: HWND, buttons: &[Shown<'_, Icon>]) -> io::Result<()> {
        note("update", buttons)
    }
}
