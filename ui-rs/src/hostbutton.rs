//! A hosted element's push button drawn as mdplay's own (D-160). The shim subclasses each push
//! button of a hosted Default UI element and, at its `WM_PAINT`, asks here for the button's face:
//! the toolkit's secondary push button (`controls::button::draw`) in mdplay's palette, with the
//! states Windows keeps for it (under the pointer, pressed, the keyboard on it after a key,
//! disabled, the default button), into a bitmap the shim blits. Nothing here touches a window or
//! the app: the palette and the scale are copied in by `App::send_theme`, and the fonts are a
//! `Gfx` of this module's own, made at the first button drawn (none is made while no element
//! shows a push button), because a button may paint while the app is in the middle of a call.

use mdshared_text::Bitmap;
use mdshared_ui::controls::button::{self, Kind, Look};
use mdshared_ui::gfx::{Gfx, Painter, Rect};
use mdshared_ui::theme::Palette;
use std::cell::RefCell;

/// The button's state bits, as `mdplay_abi.h`'s `MDP_BTN_*`.
pub const HOT: u32 = 1;
pub const PRESSED: u32 = 2;
pub const FOCUSED: u32 = 4;
pub const DISABLED: u32 = 8;
pub const DEFAULT: u32 = 16;

/// The room kept round the face inside the button's window (logical px): the focus ring reaches
/// three px outside the face, and it must not be cut off.
const MARGIN: f32 = 3.0;

/// The largest button drawn, in pixels a side: anything larger is not a button, and is left to
/// Windows.
pub const MAX_SIDE: i32 = 4096;

struct State {
    pal: Palette,
    scale: f32,
    gfx: Option<Gfx>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// The palette and scale the next button is drawn with (each frame's theme send; one copy).
pub fn set_look(pal: Palette, scale: f32) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match s.as_mut() {
            Some(st) => {
                st.pal = pal;
                st.scale = scale;
            }
            None => {
                *s = Some(State {
                    pal,
                    scale,
                    gfx: None,
                })
            }
        }
    });
}

/// The face's rectangle in a `w` by `h` logical button: inset by the ring's room, less on a
/// button too small to spare it.
pub fn face(w: f32, h: f32) -> Rect {
    let m = MARGIN.min(w / 4.0).min(h / 4.0).max(0.0);
    Rect::new(m, m, w - 2.0 * m, h - 2.0 * m)
}

/// The toolkit's flags for the shim's state bits. The focus ring and the default mark are left
/// out while disabled, as the toolkit draws a disabled button.
pub fn look(state: u32) -> Look {
    Look {
        hovered: state & HOT != 0,
        pressed: state & PRESSED != 0,
        focused: state & FOCUSED != 0,
        disabled: state & DISABLED != 0,
        default: state & DEFAULT != 0,
        ..Look::default()
    }
}

/// Paints a `w` by `h` pixel button showing `label` in `state` over `out` (`w * h * 4` bytes,
/// BGRA, top row first, opaque), which holds what is behind the button: the rounded face's
/// corners and the ring's room keep it. False, and `out` untouched, when there is no look yet or
/// the sizes are out of reason: the shim then lets Windows draw the button.
pub fn paint(out: &mut [u8], w: i32, h: i32, label: &str, state: u32) -> bool {
    if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
        return false;
    }
    let len = w as usize * h as usize * 4;
    if out.len() < len {
        return false;
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(st) = s.as_mut() else {
            return false;
        };
        let scale = if st.scale.is_finite() && st.scale > 0.0 {
            st.scale
        } else {
            1.0
        };
        let mut bmp = Bitmap {
            width: w as u32,
            height: h as u32,
            pixels: out[..len].to_vec(),
        };
        let gfx = st.gfx.get_or_insert_with(Gfx::new);
        let mut p = Painter::new(&mut bmp, gfx, scale);
        let r = face(w as f32 / scale, h as f32 / scale);
        button::draw(&mut p, &st.pal, r, label, Kind::Secondary, look(state));
        drop(p);
        out[..len].copy_from_slice(&bmp.pixels[..len]);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(w: i32, h: i32, state: u32) -> Vec<u8> {
        let mut out = [0x20, 0x20, 0x20, 0xff].repeat((w * h) as usize);
        assert!(paint(&mut out, w, h, "Refresh", state));
        out
    }

    #[test]
    fn nothing_is_painted_before_a_look_or_out_of_reason() {
        STATE.with(|s| *s.borrow_mut() = None);
        let mut out = vec![7u8; 80 * 24 * 4];
        assert!(!paint(&mut out, 80, 24, "x", 0), "no look yet");
        assert!(out.iter().all(|b| *b == 7), "untouched");
        set_look(crate::theme::palette(), 1.0);
        assert!(!paint(&mut out, 0, 24, "x", 0));
        assert!(!paint(&mut out, 80, MAX_SIDE + 1, "x", 0));
        assert!(!paint(&mut out[..10], 80, 24, "x", 0), "a buffer too small");
        assert!(paint(&mut out, 80, 24, "x", 0));
    }

    /// Each state the shim reports is its own picture, and the corners keep what was behind the
    /// button (the face is inset for the ring).
    #[test]
    fn each_state_draws_differently_over_what_is_behind() {
        set_look(crate::theme::palette(), 1.0);
        let states = [0, HOT, HOT | PRESSED, FOCUSED, DISABLED];
        let pics: Vec<Vec<u8>> = states.iter().map(|s| painted(80, 26, *s)).collect();
        for (i, a) in pics.iter().enumerate() {
            for (j, b) in pics.iter().enumerate().skip(i + 1) {
                assert!(
                    a != b,
                    "states {} and {} look the same",
                    states[i],
                    states[j]
                );
            }
            assert_eq!(
                &a[..4],
                &[0x20, 0x20, 0x20, 0xff],
                "corner is what was behind"
            );
        }
        // Disabled ignores the ring and the hover: the one quiet drawing.
        assert_eq!(
            painted(80, 26, DISABLED),
            painted(80, 26, DISABLED | FOCUSED | HOT)
        );
    }

    #[test]
    fn the_face_leaves_room_for_the_ring_and_shrinks_it_on_a_small_button() {
        assert_eq!(face(80.0, 26.0), Rect::new(3.0, 3.0, 74.0, 20.0));
        assert_eq!(face(8.0, 8.0), Rect::new(2.0, 2.0, 4.0, 4.0));
    }
}
