use super::*;
use crate::theme;

#[test]
fn an_empty_text_is_the_owners_default() {
    let l = Look::parse("");
    assert_eq!(l, Look::default());
    assert_eq!(l.base.scheme, Scheme::Dark);
    assert_eq!(l.base.accent, AccentFrom::Cover);
    assert_eq!(l.rows, Rows::Bar);
    assert_eq!(l.depth, Depth::TonesShadows);
    assert!(l.base.joined);
}

#[test]
fn a_look_round_trips_through_its_text() {
    let mut l = Look::default();
    l.base.scheme = Scheme::Warm;
    l.base.accent = AccentFrom::Custom([0x12, 0x34, 0x56]);
    l.base.radius = 3.0;
    l.base.shadow = 0.35;
    l.base.menu_row = 30.0;
    l.base.joined = false;
    l.rows = Rows::Rounded;
    l.scroll = Scrollbars::Full;
    l.depth = Depth::Tones;
    l.custom = [0x12, 0x34, 0x56];
    assert_eq!(Look::parse(&l.to_text()), l);
}

#[test]
fn keys_it_does_not_know_survive_a_save() {
    let mut text = Look::default().to_text();
    text.push_str("\nfuture-key some value\n");
    let l = Look::parse(&text);
    assert!(l.to_text().contains("future-key some value"));
}

#[test]
fn bad_values_keep_the_default_and_garbage_never_panics() {
    let text = Look::default()
        .to_text()
        .replace("rows bar", "rows sideways")
        .replace("depth tones-shadows", "depth ???");
    let l = Look::parse(&text);
    assert_eq!(l.rows, Rows::Bar);
    assert_eq!(l.depth, Depth::TonesShadows);
    for garbage in [
        "\u{0}\u{1}\u{2}",
        "mdplay-look 1\nrows",
        "mdplay-look 99999999999999999999\n",
        "mdplay-look 1\ncustom #zzzzzz\n",
        "not a look at all",
    ] {
        let _ = Look::parse(garbage);
    }
    let huge = "mdplay-look 1\n".to_string() + &"x y\n".repeat(100_000);
    let l = Look::parse(&huge);
    assert!(l.to_text().len() <= MAX_TEXT * 2);
}

#[test]
fn a_long_text_is_cut_at_a_character() {
    let s = "é".repeat(MAX_TEXT);
    let c = cut(&s, MAX_TEXT + 1);
    assert!(c.len() <= MAX_TEXT + 1);
    assert!(s.is_char_boundary(c.len()));
}

#[test]
fn hex_colours_parse_strictly() {
    assert_eq!(parse_hex("#4fa3a5"), Some([0x4f, 0xa3, 0xa5]));
    assert_eq!(parse_hex("4FA3A5"), Some([0x4f, 0xa3, 0xa5]));
    assert_eq!(parse_hex("#4fa3a"), None);
    assert_eq!(parse_hex("#4fa3a5ff"), None);
    assert_eq!(parse_hex("#ggggggg"), None);
    assert_eq!(parse_hex("+4fa3a"), None);
}

#[test]
fn dark_with_no_cover_draws_the_classic_colours() {
    // The default follows the cover; with none yet it is mdplay's own dark and teal, pixel for
    // pixel, including the playing row's own colour.
    let s = Look::default().skin(None, None);
    assert_eq!(s.pal, theme::palette());
    assert_eq!(s.playing, theme::PLAYING);
}

#[test]
fn a_cover_accent_colours_the_skin() {
    let s = Look::default().skin(Some([0, 0, 255]), Some([0xd0, 0x40, 0x30]));
    assert_ne!(s.pal.accent, theme::ACCENT);
    assert_ne!(s.playing, theme::PLAYING);
    // The desktop's accent is not used when the cover is the source.
    let t = Look::default().skin(Some([0, 0, 255]), Some([0xd0, 0x40, 0x30]));
    assert_eq!(s, t);
}

#[test]
fn the_system_accent_is_used_only_when_chosen() {
    let mut l = Look::default();
    l.base.accent = AccentFrom::System;
    let s = l.skin(Some([0x20, 0x60, 0xe0]), Some([0xd0, 0x40, 0x30]));
    assert_ne!(s.pal.accent, theme::ACCENT);
    assert_eq!(l.skin(None, None).pal, theme::palette());
}

#[test]
fn each_scheme_gives_its_own_palette_and_caption() {
    let mut l = Look::default();
    for (s, page, dark) in [
        (Scheme::Dark, theme::BG, true),
        (Scheme::Light, theme::LIGHT_PALETTE.page, false),
        (Scheme::Warm, theme::WARM_PALETTE.page, false),
        (Scheme::Cool, theme::COOL_PALETTE.page, false),
    ] {
        l.base.scheme = s;
        assert_eq!(l.skin(None, None).pal.page, page);
        assert_eq!(l.caption().0, dark);
    }
}

#[test]
fn the_dialog_changes_the_look_and_says_when_it_did() {
    let mut l = Look::default();
    assert!(l.set(ID_SCHEME, &Value::Choice(2)));
    assert_eq!(l.base.scheme, Scheme::Warm);
    assert!(!l.set(ID_SCHEME, &Value::Choice(2)));
    assert!(!l.set(ID_SCHEME, &Value::Choice(9)));
    assert!(l.set(ID_ROWS, &Value::Choice(2)));
    assert_eq!(l.rows, Rows::Rounded);
    assert!(l.set(ID_SHADOW, &Value::Number(35)));
    assert!((l.base.shadow - 0.35).abs() < 1e-6);
    // A wrong kind of value for a row is refused.
    assert!(!l.set(ID_RADIUS, &Value::Bool(true)));
}

#[test]
fn the_custom_accent_is_kept_while_another_is_chosen() {
    let mut l = Look::default();
    assert!(l.set(ID_CUSTOM, &Value::Text("#102030".into())));
    assert_eq!(l.base.accent, AccentFrom::Cover);
    assert!(!l.set(ID_CUSTOM, &Value::Text("#1020".into())));
    assert!(l.set(ID_ACCENT, &Value::Choice(3)));
    assert_eq!(l.base.accent, AccentFrom::Custom([0x10, 0x20, 0x30]));
    assert!(l.set(ID_CUSTOM, &Value::Text("#405060".into())));
    assert_eq!(l.base.accent, AccentFrom::Custom([0x40, 0x50, 0x60]));
}

#[test]
fn the_form_shows_the_look_as_it_is() {
    let mut l = Look::default();
    l.base.scheme = Scheme::Cool;
    l.rows = Rows::Tint;
    let f = form(&l);
    assert_eq!(f.value(ID_SCHEME), Some(Value::Choice(3)));
    assert_eq!(f.value(ID_ACCENT), Some(Value::Choice(2)));
    assert_eq!(f.value(ID_ROWS), Some(Value::Choice(0)));
    assert_eq!(f.value(ID_SHADOW), Some(Value::Number(60)));
    assert_eq!(f.value(ID_CUSTOM), Some(Value::Text("#4fa3a5".into())));
}

#[test]
fn others_keys_are_kept_only_so_far_that_a_save_still_fits() {
    // Only others' keys, as much as is read: mdplay's own are added on saving.
    let mut text = "mdplay-look 1".to_string();
    for i in 0..200 {
        text.push_str(&format!("\nkey-{i} {}", "v".repeat(60)));
    }
    let l = Look::parse(&text);
    assert!(l.to_text().len() <= MAX_TEXT, "{}", l.to_text().len());
    assert!(l.to_text().contains("key-0 "), "the first ones are kept");
}
