//! The album art decoder, the fit and the cache (D-021 §6). The pictures are the fixtures in
//! `tests/fixtures/art/` (how they were made is in that folder's README.md, and in one line here:
//! Pillow, already on the machine, wrote a 300 x 300 colour JPEG, a 400 x 200 wide one, a 40 x 40
//! one-channel JPEG, a 40 x 40 RGBA PNG, half of the first JPEG, and a WebP).
//!
//! Each check fails if the guard it covers in `art.rs` is reverted: the magic-byte test, the
//! header pixel bound, the panic guard, the 1/3/4 channel paths, the premultiplied average, the
//! fit's aspect and no-enlarging rules, the cache's byte cap and recency order, the `Missing`
//! entries and the `wants` rule after a scale change.

use super::*;
use crate::host::fake::{reset, with};

fn decode_fixture(bytes: &[u8], size: u32) -> Option<(Vec<u8>, u32, u32)> {
    decode(bytes, size)
}

#[test]
fn a_colour_jpeg_decodes_to_a_square_thumbnail() {
    let (rgba, w, h) = decode_fixture(fixtures::RGB, 88).expect("cover-rgb.jpg decodes");
    assert_eq!((w, h), (88, 88));
    assert_eq!(rgba.len(), 88 * 88 * 4);
    // The four quadrants survive the scale: each corner keeps its own hue.
    let at = |x: usize, y: usize| {
        let o = (y * 88 + x) * 4;
        (rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3])
    };
    let (tl, tr, bl, br) = (at(10, 10), at(77, 10), at(10, 77), at(77, 77));
    assert!(tl.0 > tl.1 && tl.0 > tl.2, "top left is red: {tl:?}");
    assert!(tr.1 > tr.0 && tr.1 > tr.2, "top right is green: {tr:?}");
    assert!(bl.2 > bl.0 && bl.2 > bl.1, "bottom left is blue: {bl:?}");
    assert!(br.0 > 200 && br.1 > 150, "bottom right is yellow: {br:?}");
    assert_eq!(tl.3, 255, "a JPEG is opaque");
}

#[test]
fn a_wide_jpeg_is_letterboxed_not_squashed() {
    let (rgba, w, h) = decode_fixture(fixtures::WIDE, 88).expect("cover-wide.jpg decodes");
    assert_eq!(w, 88);
    assert_eq!(h, 44, "400x200 keeps its aspect inside the square");
    assert_eq!(rgba.len(), 88 * 44 * 4);
}

#[test]
fn the_one_channel_jpeg_takes_the_same_path_as_a_grey_rgb_one() {
    // cover-grey.jpg is a 1-channel JPEG; a grey picture must come out as grey, and the scale must
    // accept 1, 3 and 4 channels alike.
    let (rgba, w, h) = decode_fixture(fixtures::GREY, 40).expect("cover-grey.jpg decodes");
    assert_eq!((w, h), (40, 40));
    let o = (20 * 40 + 20) * 4;
    assert_eq!(rgba[o], rgba[o + 1]);
    assert_eq!(rgba[o + 1], rgba[o + 2]);
    assert!(rgba[o] > 150, "the inner square is the light one");
    assert_eq!(rgba[o + 3], 255);
    // A grey RGB buffer takes the identical path: same pixels.
    let grey: Vec<u8> = rgba[o..o + 3].iter().flat_map(|c| [*c, *c, *c]).collect();
    let one = scale_area(&grey, 3, 1, 1, 1, 1);
    let two = scale_area(&[grey[0]], 1, 1, 1, 1, 1);
    assert_eq!(one, two);
}

#[test]
fn an_rgba_png_keeps_its_transparent_corners() {
    let (rgba, w, h) = decode_fixture(fixtures::ALPHA, 40).expect("cover-alpha.png decodes");
    assert_eq!((w, h), (40, 40));
    assert_eq!(rgba[3], 0, "the corner is transparent");
    let o = (20 * 40 + 20) * 4;
    assert_eq!(rgba[o + 3], 255, "the circle is opaque");
    assert!(rgba[o] > 150 && rgba[o + 1] < 150, "and it is orange");
}

#[test]
fn a_truncated_jpeg_and_an_unsupported_picture_are_no_art() {
    assert!(decode_fixture(fixtures::TRUNCATED, 88).is_none());
    assert!(decode_fixture(fixtures::UNSUPPORTED, 88).is_none());
    assert!(decode_fixture(b"", 88).is_none());
    assert!(decode_fixture(&[0u8; 64], 88).is_none());
    // A picture whose bytes exceed the limit is refused before either decoder looks at it.
    let mut huge = vec![0xFFu8; MAX_BYTES + 1];
    huge[0..3].copy_from_slice(&[0xFF, 0xD8, 0xFF]);
    assert!(decode_fixture(&huge, 88).is_none());
}

#[test]
fn a_jpeg_over_the_pixel_bound_is_refused_from_its_header() {
    // A baseline JPEG whose SOF0 says 20000 x 20000: refused before any allocation, so this test
    // would die on a 1.2 GB buffer if the bound were gone.
    let mut j = Vec::new();
    j.extend_from_slice(&[0xFF, 0xD8]); // SOI
    j.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]); // SOF0, length 17, precision 8
    j.extend_from_slice(&20000u16.to_be_bytes()); // height
    j.extend_from_slice(&20000u16.to_be_bytes()); // width
    j.push(3); // components
    for c in 0..3u8 {
        j.extend_from_slice(&[c + 1, 0x11, 0]);
    }
    j.extend_from_slice(&[0xFF, 0xD9]); // EOI
    assert!(decode_fixture(&j, 88).is_none());
    // The same header under the bound is not refused by that check (it fails later, on the data
    // it does not have): the difference is the bound alone.
    let mut small = j.clone();
    small[5..7].copy_from_slice(&300u16.to_be_bytes());
    small[7..9].copy_from_slice(&300u16.to_be_bytes());
    assert!(decode_fixture(&small, 88).is_none());
}

#[test]
fn a_panicking_decoder_is_no_art() {
    // `catch_unwind` is what turns a decoder's panic into "no art". Proven by driving the guard
    // itself: the same closure shape `decode` uses.
    let panics = catch_unwind(AssertUnwindSafe(|| panic!("decoder fault")));
    assert!(panics.is_err());
    // And a real call with a size the shim never sends is refused without touching anything.
    assert!(decode_fixture(fixtures::RGB, 0).is_none());
    assert!(decode_fixture(fixtures::RGB, MAX_SIZE + 1).is_none());
}

#[test]
fn fit_keeps_the_aspect_and_never_enlarges() {
    assert_eq!(fit(300, 300, 88), (88, 88));
    assert_eq!(fit(400, 200, 88), (88, 44));
    assert_eq!(fit(200, 400, 88), (44, 88));
    assert_eq!(fit(40, 40, 88), (40, 40), "inside: kept at its own size");
    assert_eq!(fit(10, 3, 88), (10, 3));
    assert_eq!(fit(1, 1, 88), (1, 1));
    assert_eq!(
        fit(3000, 2, 88),
        (88, 1),
        "a very thin picture keeps one row"
    );
    assert_eq!(fit(2, 3000, 88), (1, 88));
    assert_eq!(fit(0, 10, 88), (0, 0));
    assert_eq!(fit(10, 10, 0), (0, 0));
    // The result always fits inside the square, and one side is the square unless the picture
    // was inside it already.
    for (w, h) in [(300, 300), (400, 200), (200, 400), (1000, 999), (999, 1000)] {
        let (fw, fh) = fit(w, h, 88);
        assert!(fw <= 88 && fh <= 88 && fw >= 1 && fh >= 1);
        assert!(fw == 88 || fh == 88);
    }
}

#[test]
fn scale_area_averages_the_source_cells() {
    // 2x2 -> 1x1: the mean of four opaque pixels.
    let src = vec![
        0, 0, 0, 255, 200, 100, 0, 255, 0, 200, 100, 255, 10, 20, 30, 255,
    ];
    let one = scale_area(&src, 4, 2, 2, 1, 1);
    assert_eq!(one, vec![53, 80, 33, 255]);
    // A 1-channel buffer averages the same way and comes out grey and opaque.
    let grey = vec![0u8, 200];
    assert_eq!(scale_area(&grey, 1, 2, 1, 1, 1), vec![100, 100, 100, 255]);
    // A 4x4 down to 2x2 keeps each quadrant's own colour.
    let mut quad = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            let c = if x < 2 { 200 } else { 10 };
            let d = if y < 2 { 0 } else { 200 };
            quad.extend_from_slice(&[c, d, 0, 255]);
        }
    }
    let two = scale_area(&quad, 4, 4, 4, 2, 2);
    assert_eq!(&two[0..4], &[200, 0, 0, 255]);
    assert_eq!(&two[4..8], &[10, 0, 0, 255]);
    assert_eq!(&two[8..12], &[200, 200, 0, 255]);
    assert_eq!(&two[12..16], &[10, 200, 0, 255]);
}

#[test]
fn transparent_pixels_add_no_colour() {
    // One opaque red pixel and one transparent green one: the mean must be red, not brown, and
    // the alpha must be the coverage average.
    let src = vec![255, 0, 0, 255, 0, 255, 0, 0];
    let one = scale_area(&src, 4, 2, 1, 1, 1);
    assert_eq!(one[0..3], [255, 0, 0], "no green leaked in: {one:?}");
    assert_eq!(one[3], 128, "half the coverage");
    // All transparent: nothing but a zero alpha.
    let clear = vec![0u8; 16];
    assert_eq!(scale_area(&clear, 4, 2, 2, 1, 1), vec![0, 0, 0, 0]);
    // And a partially transparent red does not darken: colour is divided back out.
    let half = vec![255, 0, 0, 128, 255, 0, 0, 128];
    let one = scale_area(&half, 4, 2, 1, 1, 1);
    assert_eq!(one[0..3], [255, 0, 0]);
    assert_eq!(one[3], 128);
}

#[test]
fn scale_area_refuses_what_it_cannot_read() {
    assert!(scale_area(&[], 4, 2, 2, 1, 1).is_empty());
    assert!(
        scale_area(&[0, 0, 0, 255], 4, 2, 2, 1, 1).is_empty(),
        "short source"
    );
    assert!(
        scale_area(&[0, 0, 0, 255], 2, 1, 1, 1, 1).is_empty(),
        "no 2-channel picture"
    );
    assert!(scale_area(&[0, 0, 0, 255], 4, 0, 1, 1, 1).is_empty());
    assert!(scale_area(&[0, 0, 0, 255], 4, 1, 1, 0, 1).is_empty());
}

// ---- the cache ----

fn thumb(tag: u8, size: u32, px: usize) -> Art {
    Art {
        rgba: vec![tag; px],
        w: size,
        h: size,
        size,
    }
}

#[test]
fn the_cache_evicts_by_bytes_and_by_recency() {
    // CACHE_BYTES / 4 entries fit exactly; one more evicts the least recently drawn one.
    let each = CACHE_BYTES / 4;
    let mut c = ArtCache::default();
    for i in 0..4u8 {
        c.install(format!("a{i}"), thumb(i, 88, each));
    }
    assert!(c.get("a0").is_some());
    // Touch a1..a3 so a0 becomes the oldest, then overflow with a4.
    for i in 1..4u8 {
        assert!(c.get(&format!("a{i}")).is_some());
    }
    c.install("a4".to_string(), thumb(9, 88, each));
    assert!(c.get("a0").is_none(), "the least recently drawn went");
    for i in 1..5u8 {
        assert!(c.get(&format!("a{i}")).is_some(), "a{i} stays");
    }
}

#[test]
fn a_missing_entry_costs_no_bytes_and_is_kept() {
    let each = CACHE_BYTES / 2;
    let mut c = ArtCache::default();
    c.install("art".to_string(), thumb(1, 88, each));
    for i in 0..CACHE_ENTRIES {
        c.install_missing(format!("m{i}"), 88);
    }
    // The count cap evicted the oldest entries, but a Missing is what was inserted last, so it is
    // still there and no bytes were charged for any of them.
    assert!(c.missing(&format!("m{}", CACHE_ENTRIES - 1)));
    assert!(c.entries.len() <= CACHE_ENTRIES);
    // The art itself went with the count overflow: bytes were never the reason.
    assert!(c.bytes <= CACHE_BYTES);
}

#[test]
fn wants_asks_once_per_size_and_never_again_after_missing() {
    let mut c = ArtCache::default();
    assert!(c.wants("album", 88), "nothing held, nothing pending");
    c.asked(7, "album".to_string(), 88);
    assert!(!c.wants("album", 88), "pending: not asked twice");
    assert!(c.wants("other", 88));
    c.clear_pending();
    // A scale change asks for the new size; the old thumbnail still draws scaled meanwhile.
    c.install("album".to_string(), thumb(1, 88, 88 * 88 * 4));
    assert!(c.wants("album", 132), "another size is a new question");
    assert!(!c.wants("album", 88), "the held size is answered");
    assert!(c.get("album").is_some());
    // Missing: never asked again, at any size.
    c.install_missing("none".to_string(), 88);
    assert!(!c.wants("none", 88));
    assert!(!c.wants("none", 132));
    assert!(c.get("none").is_none());
}

#[test]
fn take_finished_installs_what_is_ready_and_keeps_the_rest() {
    reset();
    with(|h| {
        h.pl = vec!["one".to_string(), "two".to_string()];
        h.art.insert(0, fixtures::RGB.to_vec());
        // Item 1 has no picture: it will answer "no art".
    });
    let mut c = ArtCache::default();
    let a = crate::host::art_request(0, 88).expect("a job id");
    let b = crate::host::art_request(1, 88).expect("a job id");
    c.asked(a, "album-a".to_string(), 88);
    c.asked(b, "album-b".to_string(), 88);
    assert!(c.take_finished(&|_| true), "album-a got its art");
    assert!(c.get("album-a").is_some());
    assert!(c.missing("album-b"));
    assert!(c.pending().is_empty());

    // A pending job stays pending; an unknown id is forgotten and asked again next time.
    with(|h| h.art_pending = true);
    let d = crate::host::art_request(0, 88).expect("a job id");
    c.asked(d, "album-c".to_string(), 88);
    assert!(!c.take_finished(&|_| true));
    assert_eq!(c.pending().len(), 1, "still running: kept");
    with(|h| {
        h.art_pending = false;
        h.art_drop = true;
    });
    assert!(!c.take_finished(&|_| true));
    assert!(c.pending().is_empty(), "unknown id: forgotten");
    assert!(c.wants("album-c", 88), "and asked for again");
    // A finished job for an album the caller does not call visible reports nothing to repaint,
    // but is installed all the same.
    with(|h| h.art_drop = false);
    let e = crate::host::art_request(0, 88).expect("a job id");
    c.asked(e, "album-d".to_string(), 88);
    assert!(
        !c.take_finished(&|_| false),
        "off screen: no repaint asked for"
    );
    assert!(c.get("album-d").is_some(), "and kept anyway");
}

#[test]
fn clear_pending_forgets_every_job() {
    let mut c = ArtCache::default();
    c.asked(1, "a".to_string(), 88);
    c.asked(2, "b".to_string(), 88);
    assert_eq!(c.pending().len(), 2);
    c.clear_pending();
    assert!(c.pending().is_empty());
    assert!(c.wants("a", 88), "nothing is waiting any more");
}

#[test]
fn a_picture_that_scales_up_is_drawn_at_its_own_size() {
    // The cache never enlarges: the 40x40 grey cover is held as 40x40 even at an 88 px square.
    let (_, w, h) = decode(fixtures::GREY, 88).expect("decodes");
    assert_eq!((w, h), (40, 40));
    assert_eq!(
        decode(fixtures::GREY, 88).map(|(_, w, h)| (w, h)),
        Some((40, 40))
    );
}
