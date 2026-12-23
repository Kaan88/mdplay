//! Buttons under a window's taskbar preview (`ITaskbarList3::ThumbBarAddButtons` and
//! `ThumbBarUpdateButtons`). Nothing here knows the application: it is written to move into the
//! shared toolkit beside its `taskbar` overlay (D-264).
//!
//! The shell takes a window's buttons once for each taskbar button it makes, and says it has made
//! one with the registered `TaskbarButtonCreated` message: at the first show, after a hidden
//! window is shown again and after Explorer restarts. [`ThumbBar::add`] belongs to that message,
//! [`ThumbBar::update`] to everything after it. A click comes back as `WM_COMMAND` with
//! `THBN_CLICKED` in the high word of `wParam` and the button's id in the low one.
//!
//! Both calls send messages to the taskbar and wait, and the waiting thread takes messages sent
//! to it meanwhile. Call them from a posted message with nothing borrowed.

use std::ffi::c_void;
use std::io;
use std::ptr::NonNull;

use mdshared_text::image::Image;
use windows_sys::Win32::Foundation::{HWND, RPC_E_CHANGED_MODE};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject,
};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows_sys::Win32::UI::Shell::{THB_FLAGS, THB_ICON, THB_TOOLTIP, THBF_ENABLED, THUMBBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, HICON, ICONINFO,
};
use windows_sys::core::{GUID, HRESULT};

/// The most buttons the shell takes for one window.
pub const MAX_BUTTONS: usize = 7;

/// One button: the id its click comes back with, which of [`ThumbBar::set_icons`]' pictures it
/// shows, and its tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub id: u16,
    pub icon: usize,
    pub tip: String,
}

/// A button as the shell is given it.
pub struct Shown<'a, I> {
    pub id: u16,
    pub icon: &'a I,
    pub tip: &'a str,
}

/// The taskbar, as [`ThumbBar`] needs it. [`TaskbarList`] is the real one.
pub trait Shell {
    /// A picture made for the shell, freed when dropped.
    type Icon;
    fn icon(&mut self, image: &Image) -> io::Result<Self::Icon>;
    fn add(&mut self, hwnd: HWND, buttons: &[Shown<'_, Self::Icon>]) -> io::Result<()>;
    fn update(&mut self, hwnd: HWND, buttons: &[Shown<'_, Self::Icon>]) -> io::Result<()>;
}

/// One window's buttons, with their pictures and what the shell was last given.
pub struct ThumbBar<S: Shell> {
    /// Dropped before `shell`, as fields drop in this order.
    icons: Vec<S::Icon>,
    given: Vec<Button>,
    shell: S,
}

impl<S: Shell> ThumbBar<S> {
    pub fn new(shell: S) -> ThumbBar<S> {
        ThumbBar {
            icons: Vec::new(),
            given: Vec::new(),
            shell,
        }
    }

    /// Replaces the pictures [`Button::icon`] counts through; the next [`ThumbBar::update`]
    /// gives them to the shell. When one cannot be made the old ones stay.
    pub fn set_icons(&mut self, images: &[Image]) -> io::Result<()> {
        let icons = images
            .iter()
            .map(|i| self.shell.icon(i))
            .collect::<io::Result<Vec<_>>>()?;
        self.icons = icons;
        self.given.clear();
        Ok(())
    }

    /// Gives a taskbar button just made its buttons. The number of them is fixed from here on.
    pub fn add(&mut self, hwnd: HWND, buttons: &[Button]) -> io::Result<()> {
        let shown = shown(&self.icons, buttons)?;
        // A taskbar button that still has buttons (the message came again) ignores a second add,
        // and Windows 11 answers S_OK to it all the same: the change after it is what reaches it.
        let added = self.shell.add(hwnd, &shown);
        let changed = self.shell.update(hwnd, &shown);
        added.or(changed)?;
        self.given = buttons.to_vec();
        Ok(())
    }

    /// Gives the shell `buttons` if they are not the ones it has; answers whether it was asked.
    /// A refused change is not asked again until the buttons differ once more.
    pub fn update(&mut self, hwnd: HWND, buttons: &[Button]) -> io::Result<bool> {
        if self.given == buttons {
            return Ok(false);
        }
        let shown = shown(&self.icons, buttons)?;
        self.given = buttons.to_vec();
        self.shell.update(hwnd, &shown)?;
        Ok(true)
    }
}

fn shown<'a, I>(icons: &'a [I], buttons: &'a [Button]) -> io::Result<Vec<Shown<'a, I>>> {
    if buttons.len() > MAX_BUTTONS {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    buttons
        .iter()
        .map(|b| {
            Ok(Shown {
                id: b.id,
                icon: icons
                    .get(b.icon)
                    .ok_or(io::Error::from(io::ErrorKind::InvalidInput))?,
                tip: &b.tip,
            })
        })
        .collect()
}

const CLSID_TASKBAR_LIST: GUID = GUID::from_u128(0x56FDF344_FD6D_11D0_958A_006097C9A090);
const IID_ITASKBAR_LIST3: GUID = GUID::from_u128(0xEA1AFB91_9E28_4B86_90E9_9E9F8A5EEFAF);

type Buttons = unsafe extern "system" fn(*mut c_void, HWND, u32, *const THUMBBUTTON) -> HRESULT;

/// The start of `ITaskbarList3`'s table, in the order of ShObjIdl_core.h: IUnknown's three,
/// ITaskbarList's five, ITaskbarList2's one, then ITaskbarList3's up to `ThumbBarUpdateButtons`.
#[repr(C)]
struct Vtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    hr_init: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    _list: [usize; 4],
    _list2: [usize; 1],
    _list3: [usize; 6],
    add_buttons: Buttons,
    update_buttons: Buttons,
}

/// COM made ready on this thread, undone when dropped if this was what made it ready.
struct Com {
    uninit: bool,
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.uninit {
            // SAFETY: pairs the CoInitializeEx in `TaskbarList::new` that succeeded, on the same
            // thread (`TaskbarList` holds a raw pointer, so it is not Send).
            unsafe { CoUninitialize() };
        }
    }
}

/// The shell's `ITaskbarList3`, made and used on one thread.
pub struct TaskbarList {
    /// Never null: made only from an interface pointer that was checked.
    this: NonNull<c_void>,
    /// Dropped after `this` is released, as fields drop after `Drop::drop`.
    _com: Com,
}

fn check(hr: HRESULT) -> io::Result<()> {
    if hr < 0 {
        Err(io::Error::from_raw_os_error(hr))
    } else {
        Ok(())
    }
}

impl TaskbarList {
    /// An error when the shell has no such object or refuses it.
    pub fn new() -> io::Result<TaskbarList> {
        // SAFETY: COM is made ready on this thread; a thread already in another apartment
        // (RPC_E_CHANGED_MODE) can still make the object, and then nothing is undone.
        let hr = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        let com = Com { uninit: hr >= 0 };
        if hr != RPC_E_CHANGED_MODE {
            check(hr)?;
        }
        let mut this: *mut c_void = std::ptr::null_mut();
        // SAFETY: the GUIDs are the shell's; `this` receives an interface pointer or stays null.
        check(unsafe {
            CoCreateInstance(
                &CLSID_TASKBAR_LIST,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBAR_LIST3,
                &mut this,
            )
        })?;
        let this = NonNull::new(this).ok_or(io::Error::from(io::ErrorKind::NotFound))?;
        let list = TaskbarList { this, _com: com };
        // SAFETY: a live ITaskbarList3; HrInit is called once before the other methods.
        check(unsafe { (list.vtbl().hr_init)(list.this.as_ptr()) })?;
        Ok(list)
    }

    fn vtbl(&self) -> &Vtbl {
        // SAFETY: a COM object starts with a pointer to its table, which lives as long as it.
        unsafe { &**self.this.as_ptr().cast::<*const Vtbl>() }
    }

    fn give(&self, call: Buttons, hwnd: HWND, buttons: &[Shown<'_, Icon>]) -> io::Result<()> {
        let raw: Vec<THUMBBUTTON> = buttons.iter().map(raw).collect();
        // SAFETY: a live ITaskbarList3, and `raw` holds as many buttons as it is said to. The
        // icons outlive the call, and the shell keeps copies of its own.
        check(unsafe { call(self.this.as_ptr(), hwnd, raw.len() as u32, raw.as_ptr()) })
    }
}

impl Drop for TaskbarList {
    fn drop(&mut self) {
        // SAFETY: the reference CoCreateInstance gave, released once; `_com` drops after.
        unsafe { (self.vtbl().release)(self.this.as_ptr()) };
    }
}

impl Shell for TaskbarList {
    type Icon = Icon;

    fn icon(&mut self, image: &Image) -> io::Result<Icon> {
        Icon::new(image)
    }

    fn add(&mut self, hwnd: HWND, buttons: &[Shown<'_, Icon>]) -> io::Result<()> {
        self.give(self.vtbl().add_buttons, hwnd, buttons)
    }

    fn update(&mut self, hwnd: HWND, buttons: &[Shown<'_, Icon>]) -> io::Result<()> {
        self.give(self.vtbl().update_buttons, hwnd, buttons)
    }
}

fn raw(b: &Shown<'_, Icon>) -> THUMBBUTTON {
    let mut out = THUMBBUTTON {
        dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
        iId: b.id.into(),
        hIcon: b.icon.0,
        dwFlags: THBF_ENABLED,
        ..Default::default()
    };
    // The last unit stays the NUL.
    let room = out.szTip.len() - 1;
    for (to, from) in out.szTip[..room].iter_mut().zip(b.tip.encode_utf16()) {
        *to = from;
    }
    out
}

/// An `HICON` of this process, destroyed once when dropped.
pub struct Icon(HICON);

impl Icon {
    /// A 32-bit icon of `image`'s size with its alpha.
    pub fn new(image: &Image) -> io::Result<Icon> {
        let (w, h) = (image.width as i32, image.height as i32);
        // SAFETY: an all-zero BITMAPINFO is valid; the header is filled below.
        let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            // Negative: the rows top down, as the image's.
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..info.bmiHeader
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: no DC is needed for DIB_RGB_COLORS; the section's bits are written within its
        // w * h * 4 bytes; both bitmaps are deleted once the icon holds copies of its own.
        let icon = unsafe {
            let color = CreateDIBSection(
                std::ptr::null_mut(),
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if color.is_null() || bits.is_null() {
                return Err(io::Error::last_os_error());
            }
            let out = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (w * h * 4) as usize);
            let (out, pixels) = (out.as_chunks_mut::<4>().0, image.rgba.as_chunks::<4>().0);
            for (o, i) in out.iter_mut().zip(pixels) {
                *o = [i[2], i[1], i[0], i[3]];
            }
            let mask = CreateBitmap(w, h, 1, 1, std::ptr::null());
            let icon = CreateIconIndirect(&ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask,
                hbmColor: color,
            });
            DeleteObject(color);
            DeleteObject(mask);
            icon
        };
        if icon.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Icon(icon))
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: made by `Icon::new`, never null, and destroyed only here.
        unsafe { DestroyIcon(self.0) };
    }
}

#[cfg(test)]
mod tests;
