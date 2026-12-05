//! Use the toolkit's fast full-strength shadow and interpolate only the visible pixels.

use super::*;
use crate::theme::ShadowScale;
use mdshared_ui::submenu::Cascade;
use mdshared_ui::textfield::FieldInput;

type Clip = (i32, i32, i32, i32);

#[cfg(test)]
thread_local! {
    static COVERED_SHADOW_STRIPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn covered_shadow_strips() -> usize {
    COVERED_SHADOW_STRIPS.get()
}

fn intersect(a: Clip, b: Clip) -> Clip {
    (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3))
}

pub(super) fn opaque_band(p: &Painter, card: Rect, radius: f32) -> Clip {
    let (x0, y0, x1, y1) = p.dev_rect(card);
    // Between the rounded ends, frame() fills the width within the one-device-pixel border.
    let end = (radius / p.px()).ceil() as i32 + 1;
    (x0 + 1, y0 + end, x1 - 1, y1 - end)
}

pub(super) fn outside(clip: Clip, cut: Clip) -> impl Iterator<Item = Clip> {
    let (l, t, r, b) = intersect(clip, cut);
    let strips = if l >= r || t >= b {
        [clip, (0, 0, 0, 0), (0, 0, 0, 0), (0, 0, 0, 0)]
    } else {
        [
            (clip.0, clip.1, clip.2, t),
            (clip.0, b, clip.2, clip.3),
            (clip.0, t, l, b),
            (r, t, clip.2, b),
        ]
    };
    strips.into_iter().filter(|&(l, t, r, b)| l < r && t < b)
}

pub(super) fn fractional(strength: f32) -> bool {
    strength > 0.0 && strength < 1.0
}

/// Draw the shadow before an opaque card. Save each visible strip, use the toolkit's legacy
/// shadow at full scale, and interpolate its result with the original pixels in RGB only.
/// The toolkit's fractional path produces the same pixels by replaying each blend per pixel.
pub(super) fn draw_card(
    p: &mut Painter,
    card: Rect,
    look: menu::Look,
    dark: bool,
    shadow: &ShadowScale,
    strength: f32,
    draw: impl FnOnce(&mut Painter),
) {
    if !fractional(strength) || !look.shadow || look.soft_shadow {
        draw(p);
        return;
    }

    // The same conservative 18 logical px envelope used by toolkit menus and the palette.
    let bounds = card.inset(-18.0);
    let old_clip = p.clip(bounds);
    let bounds = intersect(old_clip, p.dev_rect(bounds));
    let stride = p.bmp.width as usize * 4;
    let mut behind = Vec::new();
    shadow.set(1.0);
    for (l, t, r, b) in outside(bounds, opaque_band(p, card, look.radius)) {
        #[cfg(test)]
        COVERED_SHADOW_STRIPS.set(COVERED_SHADOW_STRIPS.get() + 1);
        let row_bytes = (r - l) as usize * 4;
        let first = t as usize * stride + l as usize * 4;
        let row_starts = (first..first + (b - t) as usize * stride).step_by(stride);
        behind.clear();
        for start in row_starts.clone() {
            behind.extend_from_slice(&p.bmp.pixels[start..start + row_bytes]);
        }
        p.restore((l, t, r, b));
        p.shadow_with(card, look.radius, dark, look.shadow_strength);
        for (start, original) in row_starts.zip(behind.chunks_exact(row_bytes)) {
            let pixels = &mut p.bmp.pixels[start..start + row_bytes];
            for (new, old) in pixels
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(original.as_chunks::<4>().0)
            {
                for c in 0..3 {
                    let base = f32::from(old[c]);
                    new[c] = (base + strength * (f32::from(new[c]) - base)).round() as u8;
                }
            }
        }
    }
    p.restore(old_clip);
    shadow.set(0.0);
    draw(p);
    shadow.set(strength);
}

pub(super) fn draw_menu<T: Clone>(
    menu: &mut Cascade<T>,
    p: &mut Painter,
    pal: &Palette,
    window: Rect,
    shadow: &ShadowScale,
    strength: f32,
) {
    if !fractional(strength) || menu.menu(1).is_some() {
        menu.draw_in(p, pal, window);
        return;
    }
    menu.place_in(p, window);
    let root = menu.menu(0).expect("single-level menu");
    draw_card(
        p,
        root.rect(),
        root.look(),
        pal.dark,
        shadow,
        strength,
        |p| {
            menu.draw_in(p, pal, window);
        },
    );
}

pub(super) fn draw_field_menu(
    field: &mut FieldInput,
    p: &mut Painter,
    pal: &Palette,
    window: Rect,
    shadow: &ShadowScale,
    strength: f32,
) {
    if let Some(menu) = field.edit_menu_mut() {
        draw_menu(menu, p, pal, window, shadow, strength);
    } else if let Some(menu) = field.menu_mut() {
        draw_menu(menu, p, pal, window, shadow, strength);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_shadow_matches_the_fractional_toolkit_blend() {
        let rect = Rect::new(7.3, 32.9, 103.0, 83.0);
        let look = menu::Look::ROUNDED;
        let mut gfx = Gfx::new();
        let shadow = ShadowScale::borrow();
        for (dpi, dark, strength) in [(1.0, false, 0.25), (1.25, true, 0.33), (1.5, true, 0.6)] {
            let mut actual = Bitmap::new(225, 217);
            // Mixed backgrounds expose changes in rounding or in the alpha byte.
            for (i, byte) in actual.pixels.iter_mut().enumerate() {
                *byte = (i % 251) as u8;
            }
            let mut expected = actual.clone();
            let frame = |p: &mut Painter| p.frame(rect, look.radius, [109; 3], [161; 3]);
            for (bmp, fast) in [(&mut actual, true), (&mut expected, false)] {
                let mut p = Painter::new(bmp, &mut gfx, dpi);
                p.clip(Rect::new(2.0, 12.0, 127.0, 111.0));
                p.offset(-2.0, 4.0);
                shadow.set(strength);
                if fast {
                    draw_card(&mut p, rect, look, dark, &shadow, strength, |p| {
                        assert_eq!(mdshared_ui::gfx::shadow_scale(), 0.0);
                        frame(p);
                    });
                    assert_eq!(mdshared_ui::gfx::shadow_scale(), strength);
                } else {
                    p.shadow_with(rect, look.radius, dark, look.shadow_strength);
                    frame(&mut p);
                }
            }
            assert!(
                actual.pixels == expected.pixels,
                "DPI {dpi}, scale {strength}"
            );
        }
    }
}
