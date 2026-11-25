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

#[test]
fn the_looks_menus_cast_the_soft_shadow_with_the_prototypes_separators() {
    for joined in [true, false] {
        let mut l = Look::default();
        l.base.joined = joined;
        let m = l.skin(None, None).menu;
        assert!(m.soft_shadow, "the prototype's popup shadow");
        assert_eq!(m.separator, MENU_SEPARATOR);
        assert_eq!(MENU_SEPARATOR, 11.0, "a 1 px line with 5 px either side");
        // Everything else is the shared appearance's.
        let shared = l.base.menu_look();
        assert_eq!(
            (
                m.radius,
                m.row,
                m.pad,
                m.inset,
                m.hover_radius,
                m.shadow_strength
            ),
            (
                shared.radius,
                shared.row,
                shared.pad,
                shared.inset,
                shared.hover_radius,
                shared.shadow_strength
            )
        );
    }
    // The classic skin keeps the toolkit's shadow.
    assert!(!theme::Skin::classic().menu.soft_shadow);
}

#[test]
fn the_looks_covers_are_soft_and_the_classic_ones_are_not() {
    assert!(Look::default().skin(None, None).soft_covers);
    assert!(!theme::Skin::classic().soft_covers);
}

/// `f` drawn over a 1100 x 700 window of one grey, at 100%.
fn drawn_form(mut f: Form, pal: &Palette) -> Vec<u8> {
    use mdshared_text::Bitmap;
    use mdshared_ui::gfx::{Gfx, Painter, Rect};
    let mut bmp = Bitmap::new(1100, 700);
    bmp.clear([120; 3]);
    let mut gfx = Gfx::new();
    {
        let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
        f.draw(&mut p, pal, Rect::new(0.0, 0.0, 1100.0, 700.0), false);
    }
    bmp.pixels
}

#[test]
fn the_look_dialog_is_drawn_as_the_prototypes_raised_card() {
    let mut l = Look::default();
    l.base.radius = 4.0;
    l.base.shadow = 0.35;
    let s = l.form_style();
    assert_eq!(s.radius, 6.0, "two px rounder than the look's corners");
    assert_eq!(
        s.soft_shadow,
        Some(0.35),
        "the popup shadow at the look's strength"
    );
    assert!(s.neutral_segments && s.caps_headings);
    // The dialog is built in that style, not the classic one.
    let pal = l.skin(None, None).pal;
    let built = drawn_form(form(&l), &pal);
    assert!(built == drawn_form(form(&l).style(s), &pal));
    assert!(built != drawn_form(form(&l).style(Style::CLASSIC), &pal));
}

#[test]
fn the_looks_menus_have_the_prototypes_13_px_text_and_one_lead_column() {
    let skin = Look::default().skin(None, None);
    assert_eq!(skin.menu.text, 13.0);
    assert!(skin.menu.one_lead);
    assert_eq!(
        Look::default().form_style().backdrop,
        crate::look::DIALOG_BACKDROP
    );
    const { assert!(crate::look::DIALOG_BACKDROP > 0.0 && crate::look::DIALOG_BACKDROP < 1.0) };
    // The classic skin keeps the toolkit's menus and the page's highlight.
    let classic = crate::theme::Skin::classic();
    assert_eq!(classic.menu.text, 13.5);
    assert!(!classic.menu.one_lead && !classic.prototype);
    assert_eq!(classic.menu_pal, classic.pal);
}

#[test]
fn the_menu_bar_is_hidden_by_default_and_its_place_is_saved_and_chosen() {
    assert_eq!(Look::default().menubar, MenuBar::Hidden, "the owner's");
    assert_eq!(Look::default().skin(None, None).menubar, MenuBar::Hidden);
    let mut l = Look::default();
    for place in [MenuBar::Row, MenuBar::Toolbar, MenuBar::Hidden] {
        l.menubar = place;
        assert_eq!(Look::parse(&l.to_text()).menubar, place);
        assert_eq!(l.skin(None, None).menubar, place);
    }
    // An unknown place keeps the default.
    let text = Look::default()
        .to_text()
        .replace("menubar hidden", "menubar sideways");
    assert_eq!(Look::parse(&text).menubar, MenuBar::Hidden);
    // The dialog's three choices, in the prototype's order: own row, in the toolbar, hidden.
    let mut l = Look::default();
    assert_eq!(form(&l).value(ID_MENUBAR), Some(Value::Choice(2)));
    assert!(l.set(ID_MENUBAR, &Value::Choice(0)));
    assert_eq!(l.menubar, MenuBar::Row);
    assert!(l.set(ID_MENUBAR, &Value::Choice(1)));
    assert_eq!(l.menubar, MenuBar::Toolbar);
    assert!(!l.set(ID_MENUBAR, &Value::Choice(7)));
    assert_eq!(form(&l).value(ID_MENUBAR), Some(Value::Choice(1)));
    // The classic skin (the Rust mockup's) keeps its bar out of sight.
    assert_eq!(theme::Skin::classic().menubar, MenuBar::Hidden);
}

#[test]
fn the_transport_and_the_seek_bar_are_the_owners_by_default_and_saved_and_chosen() {
    use crate::theme::{SeekBar, Transport};
    let d = Look::default();
    assert_eq!(
        (d.transport, d.seek),
        (Transport::Toggle, SeekBar::Row),
        "the prototype's"
    );
    let mut l = Look::default();
    for t in [Transport::Separate, Transport::Toggle] {
        for s in [SeekBar::Row, SeekBar::Toolbar, SeekBar::NowPlaying] {
            l.transport = t;
            l.seek = s;
            let back = Look::parse(&l.to_text());
            assert_eq!((back.transport, back.seek), (t, s));
            let skin = l.skin(None, None);
            assert_eq!((skin.transport, skin.seek), (t, s));
        }
    }
    // Unknown values keep the defaults.
    let text = Look::default()
        .to_text()
        .replace("transport toggle", "transport three")
        .replace("seek row", "seek sideways");
    let back = Look::parse(&text);
    assert_eq!(
        (back.transport, back.seek),
        (Transport::Toggle, SeekBar::Row)
    );
    // The dialog's choices, in the prototype's order.
    let mut l = Look::default();
    assert_eq!(form(&l).value(ID_TRANSPORT), Some(Value::Choice(1)));
    assert_eq!(form(&l).value(ID_SEEK), Some(Value::Choice(0)));
    assert!(l.set(ID_TRANSPORT, &Value::Choice(0)));
    assert_eq!(l.transport, Transport::Separate);
    assert!(l.set(ID_SEEK, &Value::Choice(2)));
    assert_eq!(l.seek, SeekBar::NowPlaying);
    assert!(l.set(ID_SEEK, &Value::Choice(1)));
    assert_eq!(l.seek, SeekBar::Toolbar);
    assert!(!l.set(ID_SEEK, &Value::Choice(9)));
}

#[test]
fn motion_is_the_owners_by_default_and_saved_and_chosen() {
    use crate::theme::Entrance;
    use mdshared_ui::appearance::Speed;
    let d = Look::default();
    assert_eq!(
        (d.base.motion, d.entrance, d.base.submenu_delay_ms),
        (Speed::Fluent, Entrance::Unfold, 200),
        "the prototype's"
    );
    let mut l = Look::default();
    for e in [Entrance::Unfold, Entrance::Drop] {
        for s in Speed::ALL {
            l.entrance = e;
            l.base.motion = s;
            l.base.submenu_delay_ms = 350;
            let back = Look::parse(&l.to_text());
            assert_eq!((back.entrance, back.base.motion), (e, s));
            assert_eq!(back.base.submenu_delay_ms, 350);
            let skin = l.skin(None, None);
            assert_eq!(
                (skin.entrance, skin.motion, skin.submenu_delay_ms),
                (e, s, 350)
            );
        }
    }
    // An unknown entrance keeps the default.
    let text = Look::default()
        .to_text()
        .replace("entrance unfold", "entrance spin");
    assert_eq!(Look::parse(&text).entrance, Entrance::Unfold);
    // The dialog's Motion rows, as the prototype's panel has them.
    let mut l = Look::default();
    assert_eq!(form(&l).value(ID_MOTION), Some(Value::Choice(2)));
    assert_eq!(form(&l).value(ID_ENTRANCE), Some(Value::Choice(0)));
    assert_eq!(form(&l).value(ID_SUBMENU_DELAY), Some(Value::Number(200)));
    assert!(l.set(ID_MOTION, &Value::Choice(0)));
    assert_eq!(l.base.motion, Speed::Off);
    assert!(l.set(ID_ENTRANCE, &Value::Choice(1)));
    assert_eq!(l.entrance, Entrance::Drop);
    assert!(l.set(ID_SUBMENU_DELAY, &Value::Number(450)));
    assert_eq!(l.base.submenu_delay_ms, 450);
    assert!(l.set(ID_SUBMENU_DELAY, &Value::Number(9000)));
    assert_eq!(l.base.submenu_delay_ms, 600, "the dialog's longest");
    assert!(!l.set(ID_MOTION, &Value::Choice(9)));
    // A longer delay saved by hand is shown at the dialog's longest, and kept.
    l.base.submenu_delay_ms = 1500;
    let back = Look::parse(&l.to_text());
    assert_eq!(back.base.submenu_delay_ms, 1500);
    assert_eq!(
        form(&back).value(ID_SUBMENU_DELAY),
        Some(Value::Number(600))
    );
}

#[test]
fn cards_are_a_depth_saved_and_chosen_in_the_dialog() {
    let l = Look {
        depth: Depth::Cards,
        ..Look::default()
    };
    assert!(l.to_text().contains("depth cards"));
    assert_eq!(Look::parse(&l.to_text()).depth, Depth::Cards);
    let mut l = Look::default();
    l.set(ID_DEPTH, &Value::Choice(2));
    assert_eq!(l.depth, Depth::Cards);
}

#[test]
fn the_title_bar_is_mdplays_by_default_saved_and_chosen_in_the_dialog() {
    assert_eq!(Look::default().titlebar, TitleBar::Custom);
    assert_eq!(Look::default().skin(None, None).titlebar, TitleBar::Custom);
    assert_eq!(theme::Skin::classic().titlebar, TitleBar::Windows);
    let l = Look {
        titlebar: TitleBar::Windows,
        ..Look::default()
    };
    assert!(l.to_text().contains("titlebar windows"));
    assert_eq!(Look::parse(&l.to_text()).titlebar, TitleBar::Windows);
    // A value it does not know keeps the default.
    let odd = l.to_text().replace("titlebar windows", "titlebar sideways");
    assert_eq!(Look::parse(&odd).titlebar, TitleBar::Custom);
    let mut l = Look::default();
    assert!(l.set(ID_TITLEBAR, &Value::Choice(0)));
    assert_eq!(l.titlebar, TitleBar::Windows);
    assert!(l.set(ID_TITLEBAR, &Value::Choice(1)));
    assert_eq!(l.titlebar, TitleBar::Custom);
    assert!(
        !l.set(ID_TITLEBAR, &Value::Choice(9)),
        "out of range changes nothing"
    );
    // The dialog shows the choice as it is.
    assert_eq!(form(&l).value(ID_TITLEBAR), Some(Value::Choice(1)));
    l.titlebar = TitleBar::Windows;
    assert_eq!(form(&l).value(ID_TITLEBAR), Some(Value::Choice(0)));
}

#[test]
fn a_caption_buttons_hover_is_the_prototypes_caphover_on_each_scheme() {
    for (scheme, ink, a) in [
        (Scheme::Dark, [255, 255, 255], 0.08),
        (Scheme::Light, [0, 0, 0], 0.06),
        (Scheme::Warm, [60, 40, 20], 0.07),
        (Scheme::Cool, [20, 40, 70], 0.07),
    ] {
        let mut l = Look::default();
        l.base.scheme = scheme;
        let s = l.skin(None, None);
        assert_eq!(s.cap_hover, mix(s.pal.bar, ink, a), "{scheme:?}");
    }
}

#[test]
fn the_backdrop_is_acrylic_to_the_art_pane_by_default_saved_and_chosen_in_the_dialog() {
    use mdshared_app::backdrop::Backdrop;
    use theme::Reach;
    let d = Look::default();
    assert_eq!((d.backdrop, d.reach), (Backdrop::Acrylic, Reach::Side));
    let s = d.skin(None, None);
    assert_eq!((s.backdrop, s.reach), (Backdrop::Acrylic, Reach::Side));
    assert_eq!(theme::Skin::classic().backdrop, Backdrop::Off);
    let l = Look {
        backdrop: Backdrop::Mica,
        reach: Reach::Bars,
        ..Look::default()
    };
    let text = l.to_text();
    assert!(
        text.contains("backdrop mica") && text.contains("reach chrome"),
        "{text}"
    );
    let back = Look::parse(&text);
    assert_eq!((back.backdrop, back.reach), (Backdrop::Mica, Reach::Bars));
    // Values it does not know keep the defaults.
    let odd = text
        .replace("backdrop mica", "backdrop glass")
        .replace("reach chrome", "reach far");
    let odd = Look::parse(&odd);
    assert_eq!((odd.backdrop, odd.reach), (Backdrop::Acrylic, Reach::Side));
    // The dialog's rows.
    let mut l = Look::default();
    assert!(l.set(ID_BACKDROP, &Value::Choice(0)));
    assert_eq!(l.backdrop, Backdrop::Off);
    assert!(l.set(ID_BACKDROP, &Value::Choice(1)));
    assert_eq!(l.backdrop, Backdrop::Mica);
    assert!(!l.set(ID_BACKDROP, &Value::Choice(9)), "out of range");
    assert!(l.set(ID_REACH, &Value::Choice(0)));
    assert_eq!(l.reach, Reach::Bars);
    assert!(!l.set(ID_REACH, &Value::Choice(5)));
    assert_eq!(form(&l).value(ID_BACKDROP), Some(Value::Choice(1)));
    assert_eq!(form(&l).value(ID_REACH), Some(Value::Choice(0)));
}
