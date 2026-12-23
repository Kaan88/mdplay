use super::*;

/// Notes what it is asked; `full` refuses an add.
#[derive(Default)]
struct Fake {
    calls: Vec<String>,
    full: bool,
}

impl Shell for Fake {
    type Icon = u32;

    fn icon(&mut self, image: &Image) -> io::Result<u32> {
        Ok(image.width)
    }

    fn add(&mut self, _: HWND, buttons: &[Shown<'_, u32>]) -> io::Result<()> {
        self.calls.push(format!("add {}", list(buttons)));
        if self.full {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        Ok(())
    }

    fn update(&mut self, _: HWND, buttons: &[Shown<'_, u32>]) -> io::Result<()> {
        self.calls.push(format!("update {}", list(buttons)));
        Ok(())
    }
}

fn list(buttons: &[Shown<'_, u32>]) -> String {
    let all: Vec<String> = buttons
        .iter()
        .map(|b| format!("{}:{}@{}", b.id, b.tip, b.icon))
        .collect();
    all.join(" ")
}

fn image(side: u32) -> Image {
    Image::new(side, side, vec![200; (side * side * 4) as usize]).unwrap()
}

fn button(id: u16, icon: usize, tip: &str) -> Button {
    Button {
        id,
        icon,
        tip: tip.into(),
    }
}

const HWND0: HWND = std::ptr::null_mut();

#[test]
fn the_shell_is_asked_only_when_the_buttons_or_their_pictures_change() {
    let mut bar = ThumbBar::new(Fake::default());
    bar.set_icons(&[image(16), image(17)]).unwrap();
    bar.add(HWND0, &[button(1, 0, "Play")]).unwrap();
    assert!(!bar.update(HWND0, &[button(1, 0, "Play")]).unwrap());
    assert!(bar.update(HWND0, &[button(1, 1, "Pause")]).unwrap());
    assert!(!bar.update(HWND0, &[button(1, 1, "Pause")]).unwrap());
    bar.set_icons(&[image(24), image(25)]).unwrap();
    assert!(bar.update(HWND0, &[button(1, 1, "Pause")]).unwrap());
    assert_eq!(
        bar.shell.calls,
        [
            "add 1:Play@16",
            "update 1:Play@16",
            "update 1:Pause@17",
            "update 1:Pause@25"
        ]
    );
}

#[test]
fn a_taskbar_button_that_has_its_buttons_takes_an_add_as_a_change() {
    // Whether the shell says so or not.
    for full in [false, true] {
        let mut bar = ThumbBar::new(Fake {
            full,
            ..Fake::default()
        });
        bar.set_icons(&[image(16)]).unwrap();
        bar.add(HWND0, &[button(1, 0, "Play")]).unwrap();
        assert_eq!(bar.shell.calls, ["add 1:Play@16", "update 1:Play@16"]);
    }
}

#[test]
fn a_missing_picture_and_too_many_buttons_are_refused_before_the_shell_is_asked() {
    let mut bar = ThumbBar::new(Fake::default());
    bar.set_icons(&[image(16)]).unwrap();
    assert!(bar.add(HWND0, &[button(1, 1, "Play")]).is_err());
    let many: Vec<Button> = (0..=MAX_BUTTONS as u16).map(|i| button(i, 0, "")).collect();
    assert!(bar.add(HWND0, &many).is_err());
    assert!(bar.shell.calls.is_empty());
}

#[test]
fn a_button_carries_its_id_its_icon_and_a_tooltip_cut_to_the_shells_room() {
    let icon = Icon::new(&image(16)).unwrap();
    let tip = "x".repeat(400);
    let b = raw(&Shown {
        id: 4,
        icon: &icon,
        tip: &tip,
    });
    // Copied out: the struct may be packed.
    let (id, mask, handle, text) = (b.iId, b.dwMask, b.hIcon, b.szTip);
    assert_eq!(id, 4);
    assert_eq!(mask, THB_ICON | THB_TOOLTIP | THB_FLAGS);
    assert_eq!(handle, icon.0);
    assert_eq!(text[258], u16::from(b'x'));
    assert_eq!(text[259], 0, "the tooltip ends inside its field");
}

thread_local! {
    static SLOTS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn slot(what: String) {
    SLOTS.with(|s| s.borrow_mut().push(what));
}

unsafe extern "system" fn other(_: *mut c_void) -> HRESULT {
    slot("another method".into());
    0
}

unsafe extern "system" fn released(_: *mut c_void) -> u32 {
    slot("release".into());
    0
}

unsafe extern "system" fn add_refused(
    _: *mut c_void,
    _: HWND,
    count: u32,
    b: *const THUMBBUTTON,
) -> HRESULT {
    slot(format!("add {count} {}", unsafe { (*b).iId }));
    -1
}

unsafe extern "system" fn updated(
    _: *mut c_void,
    _: HWND,
    count: u32,
    b: *const THUMBBUTTON,
) -> HRESULT {
    slot(format!("update {count} {}", unsafe { (*b.add(1)).iId }));
    0
}

#[test]
fn the_shells_methods_are_called_by_their_places_in_its_table_and_it_is_released_once() {
    // ITaskbarList3 as ShObjIdl_core.h orders it: Release is the third, ThumbBarAddButtons the
    // sixteenth and ThumbBarUpdateButtons the one after it.
    let mut table = [other as *const () as usize; 21];
    table[2] = released as *const () as usize;
    table[15] = add_refused as *const () as usize;
    table[16] = updated as *const () as usize;
    let mut object: *const usize = table.as_ptr();
    let mut list = TaskbarList {
        this: NonNull::from(&mut object).cast(),
        _com: Com { uninit: false },
    };
    let icon = list.icon(&image(16)).unwrap();
    let two = [5, 6].map(|id| Shown {
        id,
        icon: &icon,
        tip: "",
    });
    assert!(list.add(HWND0, &two).is_err(), "a refusal is an error");
    list.update(HWND0, &two).unwrap();
    drop(list);
    let calls = SLOTS.with(|s| std::mem::take(&mut *s.borrow_mut()));
    assert_eq!(calls, ["add 2 5", "update 2 6", "release"]);
}

#[test]
fn the_shells_own_object_is_made_or_refused_without_a_window() {
    // No taskbar is needed for it, and a system without one answers an error.
    if let Ok(list) = TaskbarList::new() {
        drop(list);
    }
}
