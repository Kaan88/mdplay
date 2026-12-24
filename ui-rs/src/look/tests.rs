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
fn maximum_status_script_all_colours_and_escaped_extra_keys_fit_a_saved_look() {
    // Both of these used to fit the unescaped extra-key budget, but together
    // would leave no room for a maximal script (let alone all the palette keys).
    let mut look = Look::parse(&format!(
        "mdplay-look 1\nfuture-one {}\nfuture-two {}\n",
        "%25".repeat(330),
        "%25".repeat(650)
    ));
    assert_eq!(look.extra, [("future-one".into(), "%".repeat(330))]);
    look.colours = COLOURS.iter().map(|&name| (name, [31, 71, 131])).collect();
    for (id, value) in [
        (ID_RADIUS, 10),
        (ID_SHADOW, 100),
        (ID_MENU_ROW, 34),
        (ID_SUBMENU_DELAY, MAX_SUBMENU_DELAY as i32),
        (ID_PANE_FROST, 100),
        (ID_PLAYLIST_FROST, 100),
    ] {
        look.set(id, &Value::Number(value));
    }
    look.set(ID_STATUS_MARKS, &Value::Bool(false));
    look.set(ID_STATUS_FORMAT, &Value::Text("%".repeat(513)));
    let text = look.to_text();
    assert!(text.len() <= MAX_TEXT, "saved look: {} bytes", text.len());
    assert_eq!(look.status.script(), "%".repeat(512));
    assert_eq!(Look::parse(&text), look);

    let dir = std::env::temp_dir().join(format!("mdplay-status-look-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("max.mdlook");
    std::fs::write(&file, &text).unwrap();
    let reopened = Look::read_file(&file).and_then(|text| Look::from_file(&text));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(reopened, Some(look));
}

#[test]
fn hand_written_status_fields_and_percent_literals_survive_import_and_export() {
    let script = "%date% %added% | %da | %41 | %0d | ü";
    let look =
        Look::from_file(&format!("  mdplay-look 1\r\n  status-format {script}\r\n")).unwrap();
    assert_eq!(look.status.script(), script);
    let saved = look.to_text();
    assert!(saved.contains("status-format %25date%25 %25added%25"));
    assert_eq!(Look::from_file(&saved), Some(look));

    let normalized = tidy("mdplay-look 1\nstatus-format x%25y%0Az%0Dw%ab\n");
    let pairs = appearance::parse(&normalized, NAME).unwrap().1;
    assert_eq!(pairs, [("status-format".into(), "x%y\nz\rw%ab".into())]);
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
    assert!(
        f.value(ID_CUSTOM).is_none(),
        "Album art hides the colour field"
    );
    l.base.accent = AccentFrom::Custom(l.custom);
    assert_eq!(
        form(&l).value(ID_CUSTOM),
        Some(Value::Text("#4fa3a5".into()))
    );
}

#[test]
fn draggable_names_every_number_row() {
    let f = form(&Look::default());
    // Every number row the dialog builds is named in DRAGGABLE: a new one left out fails here.
    for r in f.rows() {
        if let Row::Number { id, .. } = r {
            assert!(
                DRAGGABLE.contains(id),
                "number row {id} is not in DRAGGABLE"
            );
        }
    }
    // And each id names a number row: make_draggable answers true when it has one.
    let mut bare = Form::new("Look", f.rows().to_vec());
    for &id in &DRAGGABLE {
        assert!(
            bare.make_draggable(id),
            "make_draggable({id}) returned false"
        );
    }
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
    let _shadow = crate::theme::ShadowScale::borrow();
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

#[test]
fn the_panes_and_the_playlist_let_through_their_own_amounts_saved_and_set_in_the_dialog() {
    use theme::Reach;
    let d = Look::default();
    assert_eq!((d.pane_frost, d.playlist_frost), (35, 35));
    let s = d.skin(None, None);
    assert_eq!((s.pane_frost, s.playlist_frost), (35, 35));
    let l = Look {
        reach: Reach::Window,
        pane_frost: 50,
        playlist_frost: 0,
        ..Look::default()
    };
    let text = l.to_text();
    assert!(
        text.contains("reach window") && text.contains("pane-frost 50"),
        "{text}"
    );
    assert!(text.contains("playlist-frost 0"), "{text}");
    let back = Look::parse(&text);
    assert_eq!(
        (back.reach, back.pane_frost, back.playlist_frost),
        (Reach::Window, 50, 0)
    );
    let s = back.skin(None, None);
    assert_eq!((s.pane_frost, s.playlist_frost), (50, 0));
    // Over 100 is 100; what is not a number keeps the default.
    let odd = Look::parse(&text.replace("playlist-frost 0", "playlist-frost 250"));
    assert_eq!(odd.playlist_frost, 100);
    let odd = Look::parse(&text.replace("playlist-frost 0", "playlist-frost lots"));
    assert_eq!(odd.playlist_frost, 35);
    // The dialog's rows.
    let mut l = Look::default();
    assert!(l.set(ID_REACH, &Value::Choice(2)));
    assert_eq!(l.reach, Reach::Window);
    assert!(l.set(ID_PANE_FROST, &Value::Number(70)));
    assert!(l.set(ID_PLAYLIST_FROST, &Value::Number(120)));
    assert_eq!((l.pane_frost, l.playlist_frost), (70, 100));
    assert!(l.set(ID_PLAYLIST_FROST, &Value::Number(-5)));
    assert_eq!(l.playlist_frost, 0);
    let f = form(&l);
    assert_eq!(f.value(ID_REACH), Some(Value::Choice(2)));
    assert_eq!(f.value(ID_PANE_FROST), Some(Value::Number(70)));
    assert_eq!(f.value(ID_PLAYLIST_FROST), Some(Value::Number(0)));
}

// ---- the look file (D-042) ----

#[test]
fn a_look_files_colours_are_read_drawn_and_written_back_in_order() {
    let text = "mdplay-look 1\nscheme light\ncolour.text #102030\ncolour.page #fafaf0\n\
                colour.page #fefefe\n";
    let l = Look::parse(text);
    // A later pair for the same colour wins, and they are kept in the palette's order.
    assert_eq!(
        l.colours,
        vec![("page", [0xfe, 0xfe, 0xfe]), ("text", [0x10, 0x20, 0x30])]
    );
    let skin = l.skin(None, None);
    assert_eq!(skin.pal.page, [0xfe, 0xfe, 0xfe]);
    assert_eq!(skin.pal.text, [0x10, 0x20, 0x30]);
    assert_eq!(
        skin.pal.bar,
        theme::LIGHT_PALETTE.bar,
        "the rest is the scheme's"
    );
    assert_eq!(
        l.caption().2,
        [0x10, 0x20, 0x30],
        "the title bar's text too"
    );
    let out = l.to_text();
    assert!(
        out.contains("colour.page #fefefe\ncolour.text #102030\n"),
        "{out}"
    );
    assert_eq!(Look::parse(&out), l);
}

#[test]
fn every_colour_a_look_file_names_reaches_the_palette() {
    for name in COLOURS {
        let l = Look::parse(&format!("mdplay-look 1\ncolour.{name} #010203\n"));
        assert_eq!(l.colours, vec![(name, [1, 2, 3])], "{name}");
        // The palette's field of the same name holds it, and no other field changed.
        let pal = format!("{:?}", l.coloured(scheme_palette(Scheme::Dark)));
        assert!(
            pal.contains(&format!(" {name}: [1, 2, 3]")),
            "{name}: {pal}"
        );
        assert_eq!(pal.matches("[1, 2, 3]").count(), 1, "{name}");
    }
}

#[test]
fn a_colour_mdplay_does_not_know_or_a_bad_one_changes_nothing_and_a_new_name_is_kept() {
    let l = Look::parse(
        "mdplay-look 1\ncolour.page nope\ncolour.accent #ff0000\ncolour.glow #00ff00\n",
    );
    assert!(l.colours.is_empty());
    let skin = l.skin(None, None);
    assert_eq!(skin.pal.page, theme::palette().page);
    // The accent has its own key; a name for a later version is written back as it came.
    let out = l.to_text();
    assert!(out.contains("colour.accent #ff0000\n"), "{out}");
    assert!(out.contains("colour.glow #00ff00\n"), "{out}");
    assert!(!out.contains("colour.page"), "{out}");
}

#[test]
fn choosing_another_scheme_in_the_dialog_drops_the_files_colours_and_the_same_one_keeps_them() {
    let mut l = Look::parse("mdplay-look 1\nscheme dark\ncolour.page #111111\n");
    let dark = Scheme::ALL.iter().position(|s| *s == Scheme::Dark).unwrap();
    l.set(ID_SCHEME, &Value::Choice(dark));
    assert_eq!(l.colours.len(), 1, "the same scheme keeps them");
    l.set(ID_SCHEME, &Value::Choice((dark + 1) % Scheme::ALL.len()));
    assert!(l.colours.is_empty());
}

#[test]
fn only_a_look_text_of_a_looks_length_opens_as_a_look_file() {
    assert_eq!(Look::from_file(""), None);
    assert_eq!(Look::from_file("scheme light\n"), None, "no header");
    assert_eq!(
        Look::from_file("mdview-look 1\nscheme light\n"),
        None,
        "another app's"
    );
    let long = format!("mdplay-look 1\n{}", "x y\n".repeat(MAX_TEXT));
    assert_eq!(Look::from_file(&long), None, "longer than a look");
    let l = Look::from_file("mdplay-look 1\nscheme light\n").expect("a look");
    assert_eq!(l.base.scheme, Scheme::Light);
    // What is not in the file is the default, not the look that was there.
    assert_eq!(l.rows, Look::default().rows);
}

#[test]
fn a_look_file_on_disk_is_read_without_its_bom_and_a_long_or_broken_one_is_not() {
    let dir = std::env::temp_dir().join(format!("mdplay-look-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("a.mdlook");
    std::fs::write(&f, b"\xef\xbb\xbfmdplay-look 1\nscheme warm\n").unwrap();
    let text = Look::read_file(&f).expect("read");
    assert!(text.starts_with("mdplay-look"), "{text:?}");
    assert_eq!(Look::from_file(&text).unwrap().base.scheme, Scheme::Warm);
    std::fs::write(&f, vec![b'a'; MAX_TEXT + 1]).unwrap();
    assert_eq!(Look::read_file(&f), None, "too long");
    std::fs::write(&f, vec![b'a'; MAX_TEXT]).unwrap();
    assert!(Look::read_file(&f).is_some(), "a look's length is read");
    std::fs::write(&f, b"mdplay-look 1\nscheme \xff\n").unwrap();
    assert_eq!(Look::read_file(&f), None, "not UTF-8");
    assert_eq!(Look::read_file(&dir.join("missing.mdlook")), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_dialog_has_six_pages_with_the_preset_first() {
    let f = form(&Look::default());
    assert_eq!(
        f.categories(),
        [
            "Theme",
            "Window",
            "Bars",
            "Playlist",
            "Visualizer",
            "Advanced"
        ]
    );
    assert_eq!(f.rows()[1].id(), Some(ID_PRESET));
    assert_eq!(
        f.rows().last().and_then(Row::id),
        Some(ID_HOSTED_PANEL_STYLE)
    );
}

#[test]
fn a_look_file_edited_by_hand_reads_with_indents_windows_line_ends_and_spaces_after_values() {
    let text =
        "  mdplay-look 1\r\n\tscheme light\r\n    colour.page #fdf6e3  \r\n  rows  rounded \r\n";
    let l = Look::from_file(text).expect("a look");
    assert_eq!(l.base.scheme, Scheme::Light);
    assert_eq!(l.colours, vec![("page", [0xfd, 0xf6, 0xe3])]);
    assert_eq!(l.rows, Rows::Rounded);
}

#[test]
fn the_files_selection_colours_hold_over_an_accent_that_rewrites_them() {
    let l =
        Look::parse("mdplay-look 1\naccent #ff8800\ncolour.selection #123456\ncolour.on #234567\n");
    let skin = l.skin(Some([0, 120, 215]), Some([200, 30, 30]));
    assert_eq!(skin.pal.selection, [0x12, 0x34, 0x56]);
    assert_eq!(skin.pal.on, [0x23, 0x45, 0x67]);
    assert_eq!(
        skin.pal.accent,
        [0xff, 0x88, 0x00],
        "the accent is still the file's"
    );
}

#[test]
fn the_accent_is_derived_from_the_files_page_and_panes_not_the_schemes() {
    let l = Look::parse(
        "mdplay-look 1\nscheme light\naccent #ff8800\ncolour.page #202020\ncolour.pane #303030\n",
    );
    let mut base = scheme_palette(Scheme::Light);
    base.page = [0x20, 0x20, 0x20];
    base.pane = [0x30, 0x30, 0x30];
    let want = mdshared_ui::tokens::accented(&base, [0xff, 0x88, 0x00]);
    let p = l.skin(None, None).pal;
    assert_eq!(
        (p.on, p.selection, p.accent),
        (want.on, want.selection, want.accent)
    );
}

#[test]
fn a_key_this_version_does_not_know_keeps_the_spaces_at_the_end_of_its_value() {
    let l = Look::parse("mdplay-look 1\n  later  two words  \n");
    assert!(
        l.to_text().contains("later  two words  \n"),
        "{}",
        l.to_text()
    );
}

/// The surround is styled by default and the WIP's opt-out survives in an existing look.
#[test]
fn hosted_panel_style_defaults_on_and_keeps_the_saved_opt_out() {
    let l = Look::default();
    assert!(l.hosted_panel_style);
    assert!(!l.to_text().contains("hosted-controls"));
    let mut l = Look::default();
    assert!(l.set(ID_HOSTED_PANEL_STYLE, &Value::Bool(false)));
    assert!(!l.hosted_panel_style);
    assert!(l.to_text().contains("hosted-controls off"));
    assert!(!Look::parse(&l.to_text()).hosted_panel_style);
    assert!(
        !l.set(ID_HOSTED_PANEL_STYLE, &Value::Bool(false)),
        "no change"
    );
    let on = Look::parse("mdplay-look 1\nhosted-controls on\n");
    assert!(on.hosted_panel_style);
    let bad = Look::parse("mdplay-look 1\nhosted-controls maybe\n");
    assert!(
        bad.hosted_panel_style,
        "a value it does not know keeps the default"
    );
    let f = form(&l);
    assert_eq!(f.value(ID_HOSTED_PANEL_STYLE), Some(Value::Bool(false)));
}

#[test]
fn the_window_choices_and_scripts_round_trip_and_hand_written_percents_survive() {
    use crate::tray::{TrayShow, WindowClose};
    let look = Look::default();
    assert_eq!(look.window.close, WindowClose::Exits);
    assert_eq!(look.window.tray, TrayShow::WhenHidden);
    assert_eq!(look.window.title_script(), "");
    // The defaults write nothing of their own.
    let text = look.to_text();
    for key in ["window-close", "tray-icon", "title-format", "tray-format"] {
        assert!(!text.contains(key), "{key} in {text}");
    }
    let file = "mdplay-look 1\nwindow-close close-hides\ntray-icon always\n\
                title-format %date% %title%\ntray-format %artist%\n";
    let look = Look::from_file(file).unwrap();
    assert_eq!(look.window.close, WindowClose::CloseHides);
    assert_eq!(look.window.tray, TrayShow::Always);
    assert_eq!(look.window.title_script(), "%date% %title%");
    assert_eq!(look.window.tray_script(), "%artist%");
    assert_eq!(Look::parse(&look.to_text()), look);
    // A value it does not know keeps the default; a script's second line is dropped.
    let mut bad = Look::parse("mdplay-look 1\nwindow-close sometimes\ntray-icon never\n");
    assert_eq!(bad.window, WindowLook::default());
    assert!(bad.set(ID_TITLE_FORMAT, &Value::Text("  %title%\nmore".into())));
    assert_eq!(bad.window.title_script(), "%title%");
    assert!(bad.set(ID_WINDOW_CLOSE, &Value::Choice(1)));
    assert_eq!(bad.window.close, WindowClose::MinimizeHides);
    assert!(bad.set(ID_TRAY_ICON, &Value::Choice(1)));
    assert_eq!(bad.window.tray, TrayShow::Always);
    assert!(!bad.set(ID_TRAY_ICON, &Value::Choice(9)));
    assert!(bad.set(ID_TRAY_FORMAT, &Value::Text("%album%".into())));
    assert_eq!(bad.window.tray_script(), "%album%");
}

#[test]
fn presets_larger_than_four_kib_keep_their_settings() {
    let mut text = Look::default().preset_text();
    text.push_str(&"\n".repeat(5000));
    assert!(Look::preset_from_text(&text, &Look::default()).is_some());
}

#[test]
fn listening_consent_and_name_never_travel_with_looks() {
    let off = Look::default();
    assert!(!off.listenbrainz && !off.biography && off.listen_user.is_empty());
    let mut on = off.clone();
    on.set(ID_LISTEN, &Value::Bool(true));
    on.set(ID_BIO, &Value::Bool(true));
    on.set(ID_LISTEN_USER, &Value::Text("invented-cloud-17".into()));
    assert_eq!(Look::parse(&on.to_text()), on);
    assert_eq!(on.preset_text(), off.preset_text());
    let imported = Look::preset_from_text(&on.to_text(), &off).unwrap();
    assert!(!imported.listenbrainz && !imported.biography && imported.listen_user.is_empty());
    let kept = Look::preset_from_text(&off.preset_text(), &on).unwrap();
    assert!(kept.listenbrainz && kept.biography);
    assert_eq!(kept.listen_user, on.listen_user);
}
