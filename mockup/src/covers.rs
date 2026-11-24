//! Made-up covers: each album's two colours painted as a simple picture (a gradient, a disc and a
//! band), encoded as PNG so the shim hands mdplay's art path real picture bytes, as foobar2000
//! would. Made once at start, 300 px square.

use crate::data::ALBUMS;
use mdshared_text::image::{Image, encode_png};

pub const SIDE: u32 = 300;

fn rgb(c: u32) -> [f32; 3] {
    [
        ((c >> 16) & 0xff) as f32,
        ((c >> 8) & 0xff) as f32,
        (c & 0xff) as f32,
    ]
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// The RGBA pixels of album `index`'s cover.
pub fn pixels(index: usize) -> Vec<u8> {
    let (c1, c2) = ALBUMS.get(index).map_or((0x333333, 0x999999), |a| a.colors);
    let (a, b) = (rgb(c1), rgb(c2));
    let n = SIDE as usize;
    let mut px = vec![0u8; n * n * 4];
    // A different arrangement per album, so they do not all look alike.
    let (cx, cy) = match index % 4 {
        0 => (0.68, 0.36),
        1 => (0.30, 0.62),
        2 => (0.50, 0.50),
        _ => (0.72, 0.70),
    };
    let radius = 0.18 + 0.04 * (index % 3) as f32;
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 / n as f32, y as f32 / n as f32);
            let mut c = mix(a, mix(a, b, 0.35), fy);
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            if d < radius {
                c = mix(b, a, (d / radius).powi(3) * 0.5);
            } else if d < radius + 0.012 {
                c = mix(c, b, 0.5);
            }
            if (fy - 0.82).abs() < 0.025 + 0.01 * (index % 2) as f32 {
                c = mix(c, [235.0, 235.0, 235.0], 0.55);
            }
            let k = (y * n + x) * 4;
            px[k] = c[0] as u8;
            px[k + 1] = c[1] as u8;
            px[k + 2] = c[2] as u8;
            px[k + 3] = 255;
        }
    }
    px
}

/// Album `index`'s cover as PNG bytes.
pub fn png(index: usize) -> Vec<u8> {
    Image::new(SIDE, SIDE, pixels(index))
        .map(|img| encode_png(&img))
        .unwrap_or_default()
}
