use super::*;
use crate::host::fake;

fn app() -> App {
    fake::with(|h| *h = fake::Host::default());
    App::new(1.0, 900, 600)
}

#[test]
fn custom_draft_cancels_or_applies_all_four_scripts_through_the_field_routes() {
    let mut app = app();
    app.set_grouping(Grouping::Album);
    app.set_grouping(Grouping::Custom);
    assert_eq!(app.view.grouping, Grouping::Album);
    assert_eq!(
        app.group_form.as_ref().unwrap().fields[0].text.text(),
        "[%album%]"
    );
    assert!(app.look_key(0x1b, Mods::NONE));
    assert!(!app.modal_form_open());
    assert_eq!(app.view.grouping, Grouping::Album);

    app.set_grouping(Grouping::Custom);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    app.look_key(0x41, ctrl);
    for (i, script) in [
        "[%artist%]",
        "Artist %artist%",
        "[%album%]",
        "%date% %album%",
    ]
    .into_iter()
    .enumerate()
    {
        if i != 0 {
            app.look_key(0x09, Mods::NONE);
        }
        for ch in script.chars() {
            assert!(app.char_in(ch));
        }
    }
    assert_eq!(app.view.grouping, Grouping::Album);
    app.look_key(0x0d, Mods::NONE);
    assert!(!app.modal_form_open());
    let expected = Custom {
        key: "[%artist%]".into(),
        head: "Artist %artist%".into(),
        sub_key: "[%album%]".into(),
        sub_head: "%date% %album%".into(),
    };
    assert_eq!(app.view.custom, expected);
    assert_eq!(app.view.grouping, Grouping::Custom);
    assert_eq!(
        crate::playlist::view::View::parse(&host::view_get()).custom,
        expected
    );
}

#[test]
fn custom_fields_open_edit_menus_and_cancel_edge_drag_on_focus_loss() {
    let mut app = app();
    app.open_group_form();
    let layout = app.group_geometry();
    let r = layout.fields[0];
    app.look_right_press(r.cx(), r.cy());
    assert!(app.group_form.as_ref().unwrap().menu_open());
    app.look_key(0x1b, Mods::NONE);
    assert!(app.modal_form_open());
    assert!(!app.group_form.as_ref().unwrap().menu_open());
    let form = app.group_form.as_mut().unwrap();
    form.fields[0].text.set_text(&"%album%".repeat(400));
    app.group_press((r.cx(), r.cy()), Mods::NONE, false);
    app.group_pointer((r.right() + 100.0, r.cy()));
    assert!(app.group_deadline().is_some());
    app.text_focus_lost();
    assert!(!app.group_form.as_ref().unwrap().dragging());
    assert!(app.group_deadline().is_none());
    assert!(app.look_keyboard_menu());
    assert!(app.group_form.as_ref().unwrap().menu_open());
}

#[test]
fn a_middle_press_in_custom_grouping_closes_the_fields_edit_menu() {
    let mut app = app();
    app.set_grouping(Grouping::Custom);
    app.paint();
    let r = app.group_geometry().fields[0];
    let (x, y) = (r.cx() as i32, r.cy() as i32);
    app.right_down(x, y);
    assert!(app.group_form.as_ref().unwrap().menu_open());
    app.middle_down(x, y);
    app.middle_up(x, y);
    assert!(app.modal_form_open());
    assert!(!app.group_form.as_ref().unwrap().menu_open());
    assert!(app.pending.is_empty());
}

#[test]
fn double_clicking_a_custom_form_button_does_not_play_the_row_behind_it() {
    for apply in [false, true] {
        fake::with(|h| {
            *h = fake::Host::default();
            h.pl = (0..80).map(|i| format!("Track {i}")).collect();
        });
        let mut app = App::new(1.0, 1100, 900);
        app.set_grouping(Grouping::None);
        app.set_grouping(Grouping::Custom);
        app.paint();
        let layout = app.group_geometry();
        let button = if apply { layout.apply } else { layout.cancel };
        let (x, y) = (button.cx() as i32, button.cy() as i32);
        let list = app.playlist_rect().unwrap();
        assert!(app.playlist.row_at(list, x as f32, y as f32).is_some());

        app.mouse_down(x, y);
        app.mouse_up(x, y);
        assert!(!app.modal_form_open());
        app.double_click(x, y);
        app.mouse_up(x, y);
        assert!(
            !app.pending
                .iter()
                .any(|action| matches!(action, crate::ui::Action::PlPlay(_)))
        );

        app.mouse_down(x, y);
        app.mouse_up(x, y);
        app.double_click(x, y);
        assert!(
            app.pending
                .iter()
                .any(|action| matches!(action, crate::ui::Action::PlPlay(_)))
        );
    }
}

#[test]
fn applying_an_oversized_script_leaves_the_complete_draft_and_saved_settings_intact() {
    let mut app = app();
    let saved = host::view_get();
    app.set_grouping(Grouping::Custom);
    app.paint();
    assert!(app.key_down(
        0x41,
        Mods {
            ctrl: true,
            ..Mods::NONE
        }
    ));
    for _ in 0..=SCRIPT_MAX / 2 {
        assert!(app.char_in('é'));
    }
    let form = app.group_form.as_ref().unwrap();
    assert_eq!(form.fields[0].text.text().len(), SCRIPT_MAX + 2);
    let apply = app.group_geometry().apply;
    app.mouse_down(apply.cx() as i32, apply.cy() as i32);
    app.mouse_up(apply.cx() as i32, apply.cy() as i32);
    assert!(app.key_down(0x0d, Mods::NONE));
    let form = app
        .group_form
        .as_ref()
        .expect("Apply keeps the oversized draft open");
    assert_eq!(form.fields[0].text.text().len(), SCRIPT_MAX + 2);
    assert_eq!(host::view_get(), saved);

    assert!(app.key_down(0x08, Mods::NONE));
    assert!(app.key_down(0x0d, Mods::NONE));
    assert!(!app.modal_form_open());
    let saved = crate::playlist::view::View::parse(&host::view_get());
    assert_eq!(saved.grouping, Grouping::Custom);
    assert_eq!(saved.custom.key, "é".repeat(SCRIPT_MAX / 2));
}
