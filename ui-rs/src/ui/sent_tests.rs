//! What goes to the window after a paint (D-263).

use super::*;

fn frame() -> Bitmap {
    Bitmap::new(300, 100)
}

fn set(b: &mut Bitmap, x: usize, y: usize, v: u8) {
    let i = (y * b.width as usize + x) * 4;
    b.pixels[i] = v;
}

#[test]
fn the_first_frame_and_a_new_size_go_whole_and_an_unchanged_one_not_at_all() {
    let mut s = Sent::default();
    s.painted();
    assert_eq!(s.changed(&frame(), Keying::default()), [[0, 0, 300, 100]]);
    s.painted();
    assert!(s.changed(&frame(), Keying::default()).is_empty());
    s.painted();
    let bigger = Bitmap::new(301, 100);
    assert_eq!(s.changed(&bigger, Keying::default()), [[0, 0, 301, 100]]);
}

#[test]
fn every_changed_pixel_lies_in_what_is_sent_colour_and_mark_alike() {
    let mut s = Sent::default();
    let mut b = frame();
    s.painted();
    s.changed(&b, Keying::default());
    for (x, y) in [(0, 0), (127, 31), (128, 32), (299, 99), (290, 5), (3, 97)] {
        for byte in 0..4 {
            let i = (y * 300 + x) * 4 + byte;
            b.pixels[i] = b.pixels[i].wrapping_add(1);
            s.painted();
            let sent = s.changed(&b, Keying::default());
            assert_eq!(sent.len(), 1, "one tile");
            let [l, t, w, h] = sent[0];
            let (x, y) = (x as i32, y as i32);
            assert!(
                x >= l && x < l + w && y >= t && y < t + h,
                "{x},{y} in {sent:?}"
            );
            assert!(w <= 128 && h <= 32);
        }
    }
}

#[test]
fn neighbouring_tiles_go_as_one_rectangle() {
    let mut s = Sent::default();
    let mut b = frame();
    s.painted();
    s.changed(&b, Keying::default());
    for y in [5, 40, 70] {
        for x in [5, 140] {
            set(&mut b, x, y, 9);
        }
    }
    s.painted();
    assert_eq!(s.changed(&b, Keying::default()), [[0, 0, 256, 96]]);
}

#[test]
fn a_part_painted_is_all_that_is_looked_at_and_the_next_whole_paint_knows_it_was_sent() {
    let mut s = Sent::default();
    let mut b = frame();
    s.painted();
    s.changed(&b, Keying::default());
    set(&mut b, 20, 10, 9);
    s.painted_part((16, 8, 40, 20));
    assert_eq!(s.changed(&b, Keying::default()), [[16, 8, 24, 12]]);
    s.painted();
    assert!(s.changed(&b, Keying::default()).is_empty());
}

#[test]
fn two_parts_painted_in_one_tile_are_both_sent() {
    let mut s = Sent::default();
    let mut b = frame();
    s.painted();
    s.changed(&b, Keying::default());
    set(&mut b, 10, 10, 9);
    set(&mut b, 10, 20, 9);
    s.painted_part((0, 8, 100, 12));
    s.painted_part((0, 18, 100, 24));
    assert_eq!(
        s.changed(&b, Keying::default()),
        [[0, 8, 100, 4], [0, 18, 100, 6]]
    );
    s.painted();
    assert!(s.changed(&b, Keying::default()).is_empty());
}

#[test]
fn another_key_for_the_backdrop_sends_everything() {
    let mut s = Sent::default();
    s.painted();
    s.changed(&frame(), Keying::default());
    let keyed = Keying {
        keys: [Some(Key::new([1, 2, 3], 150)), None, None],
        ..Default::default()
    };
    assert_eq!(s.changed(&frame(), keyed.clone()), [[0, 0, 300, 100]]);
    assert!(s.changed(&frame(), keyed).is_empty());
}

#[test]
fn a_popups_cut_that_moves_sends_only_the_cuts() {
    let mut s = Sent::default();
    let with = |cuts: &[PxRect]| Keying {
        cuts: cuts.to_vec(),
        ..Default::default()
    };
    s.painted();
    s.changed(&frame(), with(&[]));
    // Unfolding: what it covered and what it covers now, and nothing else of the window.
    s.painted();
    assert_eq!(
        s.changed(&frame(), with(&[[10, 10, 50, 20]])),
        [[10, 10, 50, 20]]
    );
    s.painted();
    assert_eq!(
        s.changed(&frame(), with(&[[10, 10, 50, 40]])),
        [[10, 10, 50, 20], [10, 10, 50, 40]]
    );
    s.painted();
    assert!(s.changed(&frame(), with(&[[10, 10, 50, 40]])).is_empty());
    // Gone, and one that reaches past the window's edges.
    s.painted();
    assert_eq!(
        s.changed(&frame(), with(&[[-5, 90, 20, 30], [400, 0, 9, 9]])),
        [[10, 10, 50, 40], [0, 90, 15, 10]]
    );
}
